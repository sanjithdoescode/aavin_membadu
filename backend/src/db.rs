use std::time::Duration;

use mongodb::{
    bson::doc,
    options::{ClientOptions, IndexOptions},
    Client, Collection, Database, IndexModel,
};

use crate::{
    error::AppError,
    models::{
        BmcDoc, CustomSchemeDoc, DistrictDoc, MemberRecordDoc, MilkSocietyDoc, UnionDoc,
        VillageDoc, VillageUserDoc,
    },
    schema::VILLAGES,
};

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
        let force_init = std::env::var("FORCE_DB_INIT").is_ok_and(|v| v == "1" || v == "true");
        let existing_users = db.users_collection().count_documents(doc! {}).await?;
        let existing_societies = db.milk_societies_collection().count_documents(doc! {}).await?;
        if force_init
            || existing_users < (VILLAGES.len() as u64 + 1)
            || existing_societies == 0
        {
            db.ensure_indexes().await?;
        }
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

    pub async fn ensure_record_indexes(&self, village_id: &str) -> Result<(), AppError> {
        let col = self.records_collection(village_id);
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

        Ok(())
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

        for village in VILLAGES {
            self.ensure_record_indexes(village.id).await?;
        }

        Ok(())
    }
}
