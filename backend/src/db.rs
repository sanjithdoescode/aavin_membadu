use std::{collections::BTreeSet, time::Duration};

use futures_util::TryStreamExt;
use mongodb::{
    bson::{doc, Bson, Document},
    options::{ClientOptions, Collation, CollationStrength, IndexOptions},
    Client, Collection, Database, IndexModel,
};

use crate::{
    error::AppError,
    models::{
        extract_search_tokens_from_parts, BmcDoc, CustomSchemeDoc, DistrictDoc, MemberRecordDoc,
        MilkSocietyDoc, UnionDoc, VillageDoc, VillageUserDoc,
    },
    routes::records::{received_services_expr, services_count_expr},
    schema::VILLAGES,
};

/// Case-insensitive English collation (`locale: "en"`, `strength: 2`) shared by
/// string sort indexes and collated sort queries.
pub fn case_insensitive_collation() -> Collation {
    Collation::builder()
        .locale("en")
        .strength(CollationStrength::Secondary)
        .build()
}

/// Shared exclusion projection for all `MemberRecordDoc` read queries.
///
/// Excludes index-only materialized arrays (`search_tokens` and `received_services`)
/// that are never exposed in API DTOs or read on read/update/import paths.
pub fn record_read_projection() -> Document {
    doc! {
        "search_tokens": 0,
        "received_services": 0,
    }
}

/// Index-covered projection for duplicate `member_number` existence checks
/// backed by the unique `{ "member_number": 1 }` index.
pub fn member_number_existence_projection() -> Document {
    doc! {
        "_id": 0,
        "member_number": 1,
    }
}

/// Index-covered projection for society-record existence checks
/// backed by the `{ "society_id": 1 }` index.
pub fn society_id_existence_projection() -> Document {
    doc! {
        "_id": 0,
        "society_id": 1,
    }
}

#[derive(Clone)]
pub struct Db {
    pub client: Client,
    pub database: Database,
}

impl Db {
    pub async fn connect(uri: &str, db_name: &str) -> Result<Self, AppError> {
        let mut opts = ClientOptions::parse(uri).await?;
        opts.app_name = Some("aavin-membadu-backend".to_string());
        opts.connect_timeout = Some(Duration::from_secs(10));
        opts.server_selection_timeout = Some(Duration::from_secs(10));
        opts.max_pool_size = Some(40);
        opts.min_pool_size = Some(2);

        let client = Client::with_options(opts)?;
        let database = client.database(db_name);

        // Verify connection early
        database.run_command(doc! { "ping": 1 }).await?;

        let db = Self { client, database };
        db.ensure_indexes().await?;
        db.backfill_services_count().await?;
        db.backfill_received_services().await?;
        db.backfill_search_tokens().await?;
        Ok(db)
    }

    pub fn users_collection(&self) -> Collection<VillageUserDoc> {
        self.database.collection("village_users")
    }

    pub fn districts_collection(&self) -> Collection<DistrictDoc> {
        self.database.collection("districts")
    }

    pub fn unions_collection(&self) -> Collection<UnionDoc> {
        self.database.collection("unions")
    }

    pub fn bmcs_collection(&self) -> Collection<BmcDoc> {
        self.database.collection("bmcs")
    }

    pub fn villages_collection(&self) -> Collection<VillageDoc> {
        self.database.collection("villages")
    }

    pub fn milk_societies_collection(&self) -> Collection<MilkSocietyDoc> {
        self.database.collection("milk_societies")
    }

    pub fn custom_schemes_collection(&self) -> Collection<CustomSchemeDoc> {
        self.database.collection("custom_schemes")
    }

    /// Physical per-village collection so every village's database records stay strictly isolated.
    pub fn records_collection(&self, village_id: &str) -> Collection<MemberRecordDoc> {
        self.database.collection(&format!("records_{village_id}"))
    }

    /// Raw BSON `Document` view of a village's records collection for index-covered existence checks.
    pub fn records_raw_collection(&self, village_id: &str) -> Collection<Document> {
        self.database.collection(&format!("records_{village_id}"))
    }

    async fn all_village_ids(&self) -> Result<Vec<String>, AppError> {
        let mut ids: BTreeSet<String> = VILLAGES.iter().map(|v| v.id.to_string()).collect();
        let mut cursor = self.villages_collection().find(doc! {}).await?;
        while let Some(v) = cursor.try_next().await? {
            if !v.id.is_empty() {
                ids.insert(v.id);
            }
        }
        Ok(ids.into_iter().collect())
    }

    pub async fn ensure_record_indexes(&self, village_id: &str) -> Result<(), AppError> {
        let col = self.records_collection(village_id);
        let ci_collation = case_insensitive_collation();

        col.create_index(
            IndexModel::builder()
                .keys(doc! { "member_number": 1 })
                .options(IndexOptions::builder().unique(true).build())
                .build(),
        )
        .await?;

        col.create_index(IndexModel::builder().keys(doc! { "sl_no": 1 }).build())
            .await?;
        col.create_index(IndexModel::builder().keys(doc! { "society_id": 1 }).build())
            .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "milk_quantity_liters": -1 })
                .build(),
        )
        .await?;
        col.create_index(IndexModel::builder().keys(doc! { "source_sheet": 1 }).build())
            .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "society_id": 1, "sl_no": 1 })
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "society_id": 1, "milk_quantity_liters": -1 })
                .build(),
        )
        .await?;
        col.create_index(IndexModel::builder().keys(doc! { "updated_at": -1 }).build())
            .await?;

        // Materialized services_count and animal count filter/sort indexes
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "services_count": -1 })
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "society_id": 1, "services_count": -1 })
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "milch_animals_in_milk": -1 })
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "society_id": 1, "milch_animals_in_milk": -1 })
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "milch_animals_dry": -1 })
                .build(),
        )
        .await?;

        // Materialized received_services and search_tokens multikey indexes (default collation)
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "received_services": 1 })
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "society_id": 1, "received_services": 1 })
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "search_tokens": 1 })
                .build(),
        )
        .await?;

        // Case-insensitive collation indexes for string sorts and collated filtered queries
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "received_services": 1 })
                .options(
                    IndexOptions::builder()
                        .name("received_services_1_ci".to_string())
                        .collation(ci_collation.clone())
                        .build(),
                )
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "society_id": 1, "received_services": 1 })
                .options(
                    IndexOptions::builder()
                        .name("society_id_1_received_services_1_ci".to_string())
                        .collation(ci_collation.clone())
                        .build(),
                )
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "search_tokens": 1 })
                .options(
                    IndexOptions::builder()
                        .name("search_tokens_1_ci".to_string())
                        .collation(ci_collation.clone())
                        .build(),
                )
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "member_name": 1 })
                .options(
                    IndexOptions::builder()
                        .name("member_name_1_ci".to_string())
                        .collation(ci_collation.clone())
                        .build(),
                )
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "member_number": 1 })
                .options(
                    IndexOptions::builder()
                        .name("member_number_1_ci".to_string())
                        .collation(ci_collation.clone())
                        .build(),
                )
                .build(),
        )
        .await?;
        col.create_index(
            IndexModel::builder()
                .keys(doc! { "society_name": 1, "sl_no": 1 })
                .options(
                    IndexOptions::builder()
                        .name("society_name_1_sl_no_1_ci".to_string())
                        .collation(ci_collation)
                        .build(),
                )
                .build(),
        )
        .await?;

        Ok(())
    }

    /// Idempotently backfills `services_count` on any existing documents where the field
    /// is missing or null across all static and dynamically created village collections.
    pub async fn backfill_services_count(&self) -> Result<u64, AppError> {
        let village_ids = self.all_village_ids().await?;
        let filter = doc! {
            "$or": [
                { "services_count": { "$exists": false } },
                { "services_count": Bson::Null },
            ]
        };
        let update_pipeline = vec![doc! {
            "$set": {
                "services_count": services_count_expr(),
            }
        }];

        let mut total_modified = 0_u64;
        for vid in village_ids {
            let col = self.database.collection::<Document>(&format!("records_{vid}"));
            let res = col.update_many(filter.clone(), update_pipeline.clone()).await?;
            if res.modified_count > 0 {
                tracing::info!(
                    village_id = %vid,
                    modified = res.modified_count,
                    "Backfilled missing services_count on legacy member records"
                );
                total_modified += res.modified_count;
            }
        }
        Ok(total_modified)
    }

    /// Idempotently backfills `received_services` on any existing documents where the field
    /// is missing or null across all static and dynamically created village collections.
    pub async fn backfill_received_services(&self) -> Result<u64, AppError> {
        let village_ids = self.all_village_ids().await?;
        let filter = doc! {
            "$or": [
                { "received_services": { "$exists": false } },
                { "received_services": Bson::Null },
            ]
        };
        let update_pipeline = vec![doc! {
            "$set": {
                "received_services": received_services_expr(),
            }
        }];

        let mut total_modified = 0_u64;
        for vid in village_ids {
            let col = self.database.collection::<Document>(&format!("records_{vid}"));
            let res = col.update_many(filter.clone(), update_pipeline.clone()).await?;
            if res.modified_count > 0 {
                tracing::info!(
                    village_id = %vid,
                    modified = res.modified_count,
                    "Backfilled missing received_services on legacy member records"
                );
                total_modified += res.modified_count;
            }
        }
        Ok(total_modified)
    }

    /// Idempotently backfills `search_tokens` on any existing documents where the field
    /// is missing or null across all static and dynamically created village collections.
    pub async fn backfill_search_tokens(&self) -> Result<u64, AppError> {
        let village_ids = self.all_village_ids().await?;
        let filter = doc! {
            "$or": [
                { "search_tokens": { "$exists": false } },
                { "search_tokens": Bson::Null },
            ]
        };

        let mut total_modified = 0_u64;
        for vid in village_ids {
            let col = self.database.collection::<Document>(&format!("records_{vid}"));
            let mut cursor = col.find(filter.clone()).await?;
            let mut village_modified = 0_u64;
            while let Some(raw) = cursor.try_next().await? {
                let Some(oid) = raw.get("_id").cloned() else {
                    continue;
                };
                let member_name = raw.get_str("member_name").unwrap_or("");
                let member_number = raw.get_str("member_number").unwrap_or("");
                let society_name = raw.get_str("society_name").unwrap_or("");
                let society_code = raw.get_str("society_code").unwrap_or("");
                let village_id = raw.get_str("village_id").unwrap_or(vid.as_str());
                let sl_no = match raw.get("sl_no") {
                    Some(Bson::Int64(v)) => *v,
                    Some(Bson::Int32(v)) => i64::from(*v),
                    Some(Bson::Double(v)) => *v as i64,
                    _ => 0,
                };
                let source_sheet = raw.get_str("source_sheet").unwrap_or("");
                let remarks = raw.get_str("remarks").ok();

                let mut service_details: Vec<&str> = Vec::new();
                if let Ok(svc_doc) = raw.get_document("services") {
                    for (_, val) in svc_doc {
                        if let Bson::Document(entry) = val
                            && let Ok(detail) = entry.get_str("detail")
                            && !detail.trim().is_empty()
                        {
                            service_details.push(detail);
                        }
                    }
                }

                let tokens = extract_search_tokens_from_parts(
                    member_name,
                    member_number,
                    society_name,
                    society_code,
                    village_id,
                    sl_no,
                    source_sheet,
                    remarks,
                    service_details,
                );

                let res = col
                    .update_one(
                        doc! { "_id": oid },
                        doc! { "$set": { "search_tokens": tokens } },
                    )
                    .await?;
                village_modified += res.modified_count;
            }
            if village_modified > 0 {
                tracing::info!(
                    village_id = %vid,
                    modified = village_modified,
                    "Backfilled missing search_tokens on legacy member records"
                );
                total_modified += village_modified;
            }
        }
        Ok(total_modified)
    }

    pub async fn ensure_indexes(&self) -> Result<(), AppError> {
        let users = self.users_collection();
        users
            .create_index(
                IndexModel::builder()
                    .keys(doc! { "username": 1 })
                    .options(IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;

        // Drop legacy unique index on village_id if it exists so multiple society/admin users can coexist.
        if let Ok(existing_indexes) = users.list_index_names().await
            && existing_indexes.iter().any(|n| n == "village_id_1")
        {
            let _ = users.drop_index("village_id_1").await;
        }
        users
            .create_index(IndexModel::builder().keys(doc! { "village_id": 1 }).build())
            .await?;

        self.districts_collection()
            .create_index(
                IndexModel::builder()
                    .keys(doc! { "code": 1 })
                    .options(IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;

        self.unions_collection()
            .create_index(
                IndexModel::builder()
                    .keys(doc! { "code": 1 })
                    .options(IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;

        self.bmcs_collection()
            .create_index(
                IndexModel::builder()
                    .keys(doc! { "code": 1 })
                    .options(IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;

        self.villages_collection()
            .create_index(
                IndexModel::builder()
                    .keys(doc! { "id": 1 })
                    .options(IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;

        let societies = self.milk_societies_collection();
        societies
            .create_index(
                IndexModel::builder()
                    .keys(doc! { "society_id": 1 })
                    .options(IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;
        societies
            .create_index(
                IndexModel::builder()
                    .keys(doc! { "code": 1 })
                    .options(IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;
        societies
            .create_index(IndexModel::builder().keys(doc! { "village_id": 1 }).build())
            .await?;

        self.custom_schemes_collection()
            .create_index(
                IndexModel::builder()
                    .keys(doc! { "key": 1 })
                    .options(IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;

        for village_id in self.all_village_ids().await? {
            self.ensure_record_indexes(&village_id).await?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_read_projection_excludes_index_only_arrays() {
        let proj = record_read_projection();
        assert_eq!(proj.len(), 2);
        assert_eq!(proj.get_i32("search_tokens").ok(), Some(0));
        assert_eq!(proj.get_i32("received_services").ok(), Some(0));
    }

    #[test]
    fn existence_projections_return_single_indexed_field_without_id() {
        let member_proj = member_number_existence_projection();
        assert_eq!(member_proj, doc! { "_id": 0, "member_number": 1 });

        let society_proj = society_id_existence_projection();
        assert_eq!(society_proj, doc! { "_id": 0, "society_id": 1 });
    }
}
