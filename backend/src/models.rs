use std::{cell::Cell, collections::BTreeMap, future::Future};

use chrono::{DateTime, Utc};
use mongodb::bson::oid::ObjectId;
use serde::{Deserialize, Serialize};

use crate::schema::SERVICE_COLUMNS;

tokio::task_local! {
    static DTO_NORMALIZATION_COUNT: Cell<usize>;
}

/// Runs an async block while counting how many times `MemberRecordDto::from_doc`
/// is invoked within the current task. Useful for regression tests asserting
/// that pagination only normalizes at most `limit` rows.
pub async fn with_dto_normalization_counter<F, Fut, T>(f: F) -> (T, usize)
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = T>,
{
    DTO_NORMALIZATION_COUNT
        .scope(Cell::new(0), async move {
            let res = f().await;
            let count = DTO_NORMALIZATION_COUNT.with(|c| c.get());
            (res, count)
        })
        .await
}

/// Counts received services on a raw `MemberRecordDoc::services` map using the
/// exact same semantics as `normalize_services_with_custom` without allocating.
pub fn count_received_services(services: &BTreeMap<String, ServiceEntry>) -> usize {
    services
        .values()
        .filter(|entry| {
            entry.received
                || entry
                    .detail
                    .as_deref()
                    .is_some_and(|d| !d.trim().is_empty())
        })
        .count()
}

fn default_role() -> String {
    "village_user".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ServiceEntry {
    pub received: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Normalizes service entries into a sparse map containing only received entries.
/// Trims `detail`, promotes `received = entry.received || detail.is_some()`, and
/// retains only received entries across canonical, active custom, and legacy custom keys.
pub fn normalize_services_sparse(
    input: Option<BTreeMap<String, ServiceEntry>>,
) -> BTreeMap<String, ServiceEntry> {
    let mut map = BTreeMap::new();
    let src = input.unwrap_or_default();

    for (k, entry) in src {
        let detail = entry
            .detail
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());
        let received = entry.received || detail.is_some();
        if received {
            map.insert(
                k,
                ServiceEntry {
                    received: true,
                    detail,
                },
            );
        }
    }

    map
}

/// Ensures every record always contains all 24 canonical service keys (Cols 7–30).
pub fn normalize_services(
    input: Option<BTreeMap<String, ServiceEntry>>,
) -> BTreeMap<String, ServiceEntry> {
    normalize_services_with_custom(input, &[])
}

/// Normalizes all 24 core service keys (Cols 7–30) plus any dynamic custom scheme keys.
pub fn normalize_services_with_custom(
    input: Option<BTreeMap<String, ServiceEntry>>,
    custom_schemes: &[CustomSchemeDoc],
) -> BTreeMap<String, ServiceEntry> {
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

    for scheme in custom_schemes {
        let entry = src.get(&scheme.key).cloned().unwrap_or_default();
        let detail = entry
            .detail
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());
        let received = entry.received || detail.is_some();
        if scheme.active || received {
            map.insert(scheme.key.clone(), ServiceEntry { received, detail });
        }
    }

    // Preserve any other existing custom keys on older records if already present
    for (k, entry) in &src {
        if !map.contains_key(k) {
            let detail = entry
                .detail
                .as_ref()
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty());
            let received = entry.received || detail.is_some();
            if received {
                map.insert(k.clone(), ServiceEntry { received, detail });
            }
        }
    }

    map
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VillageUserDoc {
    #[serde(rename = "_id")]
    pub id: ObjectId,
    pub username: String,
    pub password_hash: String,
    #[serde(default = "default_role")]
    pub role: String, // "admin" | "village_user" | "society_user"
    pub village_id: String,
    pub village_name: String,
    pub village_name_tamil: String,
    pub society_code: String,
    #[serde(default)]
    pub society_id: Option<String>,
    #[serde(default)]
    pub society_name: Option<String>,
    #[serde(default)]
    pub district_code: Option<String>,
    #[serde(default)]
    pub union_code: Option<String>,
    #[serde(default = "default_true")]
    pub active: bool,
    #[serde(default)]
    pub token_version: u64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VillageUserPublic {
    pub id: String,
    pub username: String,
    pub role: String,
    pub village_id: String,
    pub village_name: String,
    pub village_name_tamil: String,
    pub society_code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub society_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub society_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub union_code: Option<String>,
    pub active: bool,
    pub created_at: DateTime<Utc>,
}

impl From<&VillageUserDoc> for VillageUserPublic {
    fn from(doc: &VillageUserDoc) -> Self {
        Self {
            id: doc.id.to_hex(),
            username: doc.username.clone(),
            role: doc.role.clone(),
            village_id: doc.village_id.clone(),
            village_name: doc.village_name.clone(),
            village_name_tamil: doc.village_name_tamil.clone(),
            society_code: doc.society_code.clone(),
            society_id: doc.society_id.clone(),
            society_name: doc.society_name.clone(),
            district_code: doc.district_code.clone(),
            union_code: doc.union_code.clone(),
            active: doc.active,
            created_at: doc.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistrictDoc {
    #[serde(rename = "_id")]
    pub id: ObjectId,
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub tamil_name: String,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnionDoc {
    #[serde(rename = "_id")]
    pub id: ObjectId,
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub district_codes: Vec<String>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BmcDoc {
    #[serde(rename = "_id")]
    pub id: ObjectId,
    pub code: String,
    pub name: String,
    pub district_code: String,
    pub union_code: String,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VillageDoc {
    #[serde(rename = "_id")]
    pub id_oid: ObjectId,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tamil_name: String,
    pub society_code: String,
    pub district: String,
    pub district_code: String,
    pub union_code: String,
    pub bmc_code: String,
    pub default_username: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MilkSocietyDoc {
    #[serde(rename = "_id")]
    pub id: ObjectId,
    pub society_id: String,
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub tamil_name: String,
    pub village_id: String,
    pub village_name: String,
    pub bmc_code: String,
    pub union_code: String,
    pub district_code: String,
    #[serde(default = "default_true")]
    pub active: bool,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomSchemeDoc {
    #[serde(rename = "_id")]
    pub id: ObjectId,
    pub key: String,
    pub code: String,
    pub label: String,
    #[serde(default)]
    pub tamil_label: String,
    pub category: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub effective_from: String,
    #[serde(default = "default_true")]
    pub active: bool,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CustomSchemeDto {
    pub id: String,
    pub key: String,
    pub code: String,
    pub label: String,
    pub tamil_label: String,
    pub category: String,
    pub description: String,
    pub effective_from: String,
    pub active: bool,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<CustomSchemeDoc> for CustomSchemeDto {
    fn from(doc: CustomSchemeDoc) -> Self {
        Self {
            id: doc.id.to_hex(),
            key: doc.key,
            code: doc.code,
            label: doc.label,
            tamil_label: doc.tamil_label,
            category: doc.category,
            description: doc.description,
            effective_from: doc.effective_from,
            active: doc.active,
            created_by: doc.created_by,
            created_at: doc.created_at,
            updated_at: doc.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemberRecordDoc {
    #[serde(rename = "_id")]
    pub id: ObjectId,
    pub village_id: String,
    #[serde(default)]
    pub society_id: String,
    #[serde(default)]
    pub society_name: String,
    #[serde(default)]
    pub society_code: String,
    pub sl_no: i64,
    pub member_number: String,
    pub member_name: String,
    pub milk_quantity_liters: f64,
    pub milch_animals_in_milk: u32,
    pub milch_animals_dry: u32,
    #[serde(default)]
    pub services_count: u32,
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
    pub society_id: String,
    pub society_name: String,
    pub society_code: String,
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

impl MemberRecordDto {
    pub fn from_doc(doc: MemberRecordDoc, _custom_schemes: &[CustomSchemeDoc]) -> Self {
        let _ = DTO_NORMALIZATION_COUNT.try_with(|c| c.set(c.get() + 1));
        let services = normalize_services_sparse(Some(doc.services));
        let services_count = services.len();
        let total_milch_animals = doc.milch_animals_in_milk + doc.milch_animals_dry;
        Self {
            id: doc.id.to_hex(),
            village_id: doc.village_id,
            society_id: doc.society_id,
            society_name: doc.society_name,
            society_code: doc.society_code,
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

impl From<MemberRecordDoc> for MemberRecordDto {
    fn from(doc: MemberRecordDoc) -> Self {
        Self::from_doc(doc, &[])
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PaginationMeta {
    pub page: usize,
    pub limit: usize,
    pub total_items: usize,
    pub total_pages: usize,
    pub has_prev: bool,
    pub has_next: bool,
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
    pub village_id: Option<String>,
    #[serde(default)]
    pub society_id: Option<String>,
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
    #[serde(default)]
    pub village_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ImportRowCandidate {
    pub row_number: usize,
    pub sheet_name: String,
    #[serde(default)]
    pub society_id: Option<String>,
    #[serde(default)]
    pub society_name: Option<String>,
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
    pub total_rows: usize,
    pub preview_limit: usize,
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

#[derive(Debug, Serialize)]
pub struct ImportCommitResponse {
    pub inserted: usize,
    pub updated: usize,
    pub skipped: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_services_sparse_strips_false_and_promotes_non_empty_detail() {
        let mut input = BTreeMap::new();
        // Canonical received with trimmed detail
        input.insert(
            "kcc_loan".to_string(),
            ServiceEntry {
                received: true,
                detail: Some("  Rs 50000  ".to_string()),
            },
        );
        // Canonical unreceived with non-empty detail -> promoted to received: true
        input.insert(
            "cattle_feed".to_string(),
            ServiceEntry {
                received: false,
                detail: Some("  50kg  ".to_string()),
            },
        );
        // Canonical received with whitespace-only detail -> kept with detail: None
        input.insert(
            "milk_testing".to_string(),
            ServiceEntry {
                received: true,
                detail: Some("   ".to_string()),
            },
        );
        // Canonical unreceived with whitespace-only detail -> dropped
        input.insert(
            "mineral_mixture".to_string(),
            ServiceEntry {
                received: false,
                detail: Some("   ".to_string()),
            },
        );
        // Canonical unreceived with None -> dropped
        input.insert(
            "fodder_seed".to_string(),
            ServiceEntry {
                received: false,
                detail: None,
            },
        );
        // Legacy / custom scheme received -> kept
        input.insert(
            "custom_legacy_scheme".to_string(),
            ServiceEntry {
                received: true,
                detail: Some("Issued".to_string()),
            },
        );
        // Custom scheme unreceived -> dropped
        input.insert(
            "custom_inactive_scheme".to_string(),
            ServiceEntry {
                received: false,
                detail: None,
            },
        );

        let sparse = normalize_services_sparse(Some(input));
        assert_eq!(sparse.len(), 4);
        assert!(sparse.values().all(|e| e.received));
        assert_eq!(sparse["kcc_loan"].detail.as_deref(), Some("Rs 50000"));
        assert!(sparse["cattle_feed"].received);
        assert_eq!(sparse["cattle_feed"].detail.as_deref(), Some("50kg"));
        assert!(sparse["milk_testing"].received);
        assert_eq!(sparse["milk_testing"].detail, None);
        assert_eq!(
            sparse["custom_legacy_scheme"].detail.as_deref(),
            Some("Issued")
        );
        assert!(!sparse.contains_key("mineral_mixture"));
        assert!(!sparse.contains_key("fodder_seed"));
        assert!(!sparse.contains_key("custom_inactive_scheme"));

        let json = serde_json::to_string(&sparse).unwrap();
        assert!(!json.contains("\"received\":false"));
    }

    #[test]
    fn member_record_dto_from_doc_emits_sparse_services_from_legacy_dense_doc() {
        let now = Utc::now();
        let mut dense_input = BTreeMap::new();
        dense_input.insert(
            "kcc_loan".to_string(),
            ServiceEntry {
                received: true,
                detail: Some("Rs 25000".to_string()),
            },
        );
        dense_input.insert(
            "cattle_feed".to_string(),
            ServiceEntry {
                received: false,
                detail: Some("  10kg ".to_string()),
            },
        );
        let dense_services = normalize_services(Some(dense_input));
        assert_eq!(dense_services.len(), SERVICE_COLUMNS.len());

        let doc = MemberRecordDoc {
            id: ObjectId::new(),
            village_id: "thirumanagalam".to_string(),
            society_id: "soc-1".to_string(),
            society_name: "Society 1".to_string(),
            society_code: "SC-1".to_string(),
            sl_no: 1,
            member_number: "THM-0001".to_string(),
            member_name: "Test Member".to_string(),
            milk_quantity_liters: 12.5,
            milch_animals_in_milk: 2,
            milch_animals_dry: 1,
            services_count: 2,
            services: dense_services,
            source_sheet: "Sheet1".to_string(),
            remarks: None,
            created_by: "admin".to_string(),
            created_at: now,
            updated_at: now,
        };

        let dto = MemberRecordDto::from_doc(doc, &[]);
        assert_eq!(dto.services.len(), 2);
        assert_eq!(dto.services_count, 2);
        assert!(dto.services.values().all(|e| e.received));
        assert_eq!(dto.services["kcc_loan"].detail.as_deref(), Some("Rs 25000"));
        assert_eq!(dto.services["cattle_feed"].detail.as_deref(), Some("10kg"));
        let json = serde_json::to_string(&dto).unwrap();
        assert!(!json.contains("\"received\":false"));
    }
}
