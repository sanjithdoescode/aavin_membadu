use mongodb::{
    bson::doc,
    options::IndexOptions,
    Client, Collection, Database, IndexModel,
};

use crate::{
    error::AppError,
    models::{MemberRecordDoc, VillageUserDoc},
    schema::VILLAGES,
};

#[derive(Clone)]
pub struct Db {
    pub client: Client,
    pub database: Database,
}

impl Db {
    pub async fn connect(uri: &str, db_name: &str) -> Result<Self, AppError> {
        let client = Client::with_uri_str(uri).await?;
        let database = client.database(db_name);

        // Verify connection early
        database.run_command(doc! { "ping": 1 }).await?;

        let db = Self { client, database };
        db.ensure_indexes().await?;
        Ok(db)
    }

    pub fn users_collection(&self) -> Collection<VillageUserDoc> {
        self.database.collection("village_users")
    }

    /// Physical per-village collection so every village's database records stay strictly isolated.
    pub fn records_collection(&self, village_id: &str) -> Collection<MemberRecordDoc> {
        self.database.collection(&format!("records_{village_id}"))
    }

    async fn ensure_indexes(&self) -> Result<(), AppError> {
        let users = self.users_collection();
        users
            .create_index(
                IndexModel::builder()
                    .keys(doc! { "username": 1 })
                    .options(IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;

        users
            .create_index(
                IndexModel::builder()
                    .keys(doc! { "village_id": 1 })
                    .options(IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;

        for village in VILLAGES {
            let col = self.records_collection(village.id);
            col.create_index(
                IndexModel::builder()
                    .keys(doc! { "member_number": 1 })
                    .options(IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await?;

            col.create_index(IndexModel::builder().keys(doc! { "sl_no": 1 }).build())
                .await?;
            col.create_index(
                IndexModel::builder()
                    .keys(doc! { "milk_quantity_liters": -1 })
                    .build(),
            )
            .await?;
            col.create_index(IndexModel::builder().keys(doc! { "source_sheet": 1 }).build())
                .await?;
        }

        Ok(())
    }
}
