use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use mongodb::bson::oid::ObjectId;
use serde::{Deserialize, Serialize};

use crate::schema::SERVICE_COLUMNS;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ServiceEntry {
    pub received: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Ensures every record always contains all 24 canonical service keys (Cols 7–30).
pub fn normalize_services(input: Option<BTreeMap<String, ServiceEntry>>) -> BTreeMap<String, ServiceEntry> {
    let mut map = BTreeMap::new();
    let src = input.unwrap_or_default();
    for col in SERVICE_COLUMNS {
        let entry = src.get(col.key).cloned().unwrap_or_default();
        let detail = entry
            .detail
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());
        let received = entry.received || detail.is_some();
        map.insert(col.key.to_string(), ServiceEntry { received, detail });
    }
    map
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VillageUserDoc {
    #[serde(rename = "_id")]
    pub id: ObjectId,
    pub username: String,
    pub password_hash: String,
    pub village_id: String,
    pub village_name: String,
    pub village_name_tamil: String,
    pub society_code: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VillageUserPublic {
    pub id: String,
    pub username: String,
    pub village_id: String,
    pub village_name: String,
    pub village_name_tamil: String,
    pub society_code: String,
}

impl From<&VillageUserDoc> for VillageUserPublic {
    fn from(doc: &VillageUserDoc) -> Self {
        Self {
            id: doc.id.to_hex(),
            username: doc.username.clone(),
            village_id: doc.village_id.clone(),
            village_name: doc.village_name.clone(),
            village_name_tamil: doc.village_name_tamil.clone(),
            society_code: doc.society_code.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemberRecordDoc {
    #[serde(rename = "_id")]
    pub id: ObjectId,
    pub village_id: String,
    pub sl_no: i64,
    pub member_number: String,
    pub member_name: String,
    pub milk_quantity_liters: f64,
    pub milch_animals_in_milk: u32,
    pub milch_animals_dry: u32,
    pub services: BTreeMap<String, ServiceEntry>,
    pub source_sheet: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remarks: Option<String>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemberRecordDto {
    pub id: String,
    pub village_id: String,
    pub sl_no: i64,
    pub member_number: String,
    pub member_name: String,
    pub milk_quantity_liters: f64,
    pub milch_animals_in_milk: u32,
    pub milch_animals_dry: u32,
    pub total_milch_animals: u32,
    pub services_count: usize,
    pub services: BTreeMap<String, ServiceEntry>,
    pub source_sheet: String,
    pub remarks: Option<String>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<MemberRecordDoc> for MemberRecordDto {
    fn from(doc: MemberRecordDoc) -> Self {
        let services = normalize_services(Some(doc.services));
        let services_count = services.values().filter(|s| s.received).count();
        let total_milch_animals = doc.milch_animals_in_milk + doc.milch_animals_dry;
        Self {
            id: doc.id.to_hex(),
            village_id: doc.village_id,
            sl_no: doc.sl_no,
            member_number: doc.member_number,
            member_name: doc.member_name,
            milk_quantity_liters: doc.milk_quantity_liters,
            milch_animals_in_milk: doc.milch_animals_in_milk,
            milch_animals_dry: doc.milch_animals_dry,
            total_milch_animals,
            services_count,
            services,
            source_sheet: doc.source_sheet,
            remarks: doc.remarks,
            created_by: doc.created_by,
            created_at: doc.created_at,
            updated_at: doc.updated_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct UpsertMemberRequest {
    pub sl_no: i64,
    pub member_number: String,
    pub member_name: String,
    pub milk_quantity_liters: f64,
    pub milch_animals_in_milk: u32,
    pub milch_animals_dry: u32,
    #[serde(default)]
    pub services: Option<BTreeMap<String, ServiceEntry>>,
    #[serde(default)]
    pub source_sheet: Option<String>,
    #[serde(default)]
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BulkDeleteRequest {
    pub ids: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ImportRowCandidate {
    pub row_number: usize,
    pub sheet_name: String,
    pub sl_no: i64,
    pub member_number: String,
    pub member_name: String,
    pub milk_quantity_liters: f64,
    pub milch_animals_in_milk: u32,
    pub milch_animals_dry: u32,
    pub services: BTreeMap<String, ServiceEntry>,
    pub status: String, // "new" | "existing"
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ImportPreviewResponse {
    pub filename: String,
    pub sheets_detected: Vec<String>,
    pub matched_columns: Vec<MatchedColumnInfo>,
    pub rows: Vec<ImportRowCandidate>,
    pub new_count: usize,
    pub existing_count: usize,
    pub skipped_rows: usize,
}

#[derive(Debug, Serialize)]
pub struct MatchedColumnInfo {
    pub sheet_name: String,
    pub source_header: String,
    pub source_col_index: usize,
    pub mapped_key: String,
    pub mapped_label: String,
    pub column_no: u8,
}

#[derive(Debug, Deserialize)]
pub struct ImportCommitRequest {
    pub mode: String, // "upsert" | "skip_existing"
    pub rows: Vec<ImportRowCandidate>,
}

#[derive(Debug, Serialize)]
pub struct ImportCommitResponse {
    pub inserted: usize,
    pub updated: usize,
    pub skipped: usize,
}
