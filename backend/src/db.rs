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
        BmcDoc, CustomSchemeDoc, DistrictDoc, MemberRecordDoc, MilkSocietyDoc, UnionDoc,
        VillageDoc, VillageUserDoc,
    },
    routes::records::services_count_expr,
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

        // Case-insensitive collation indexes for string sorts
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
