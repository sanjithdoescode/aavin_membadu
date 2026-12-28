use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    future::Future,
};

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

/// Extracts the sorted, deduplicated list of received service keys from a
/// `MemberRecordDoc::services` map using the exact same semantics as
/// `normalize_services_sparse` (received == true OR non-whitespace detail).
pub fn extract_received_services(services: &BTreeMap<String, ServiceEntry>) -> Vec<String> {
    services
        .iter()
        .filter(|(_, entry)| {
            entry.received
                || entry
                    .detail
                    .as_deref()
                    .is_some_and(|d| !d.trim().is_empty())
        })
        .map(|(k, _)| k.clone())
        .collect()
}

/// Maximum number of Unicode characters tokenized per free-text field
/// (`remarks` or each individual service `detail`) to keep index growth bounded.
pub const MAX_FREE_TEXT_CHARS: usize = 160;
/// Maximum number of deduplicated search tokens persisted per member record.
pub const MAX_SEARCH_TOKENS_PER_RECORD: usize = 256;
/// Maximum number of search tokens emitted in a MongoDB `$all` query predicate.
pub const MAX_QUERY_SEARCH_TOKENS: usize = 8;

fn push_text_ngrams(
    text: &str,
    max_chars: Option<usize>,
    tokens: &mut BTreeSet<String>,
    cap: usize,
) {
    if tokens.len() >= cap {
        return;
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let bounded: String = match max_chars {
        Some(limit) => trimmed.chars().take(limit).collect(),
        None => trimmed.to_string(),
    };
    let lower = bounded.to_lowercase();

    for word in lower.split_whitespace() {
        let chars: Vec<char> = word.chars().collect();
        if chars.len() < 3 {
            continue;
        }
        for win in chars.windows(3) {
            if tokens.len() >= cap {
                return;
            }
            let tok: String = win.iter().collect();
            tokens.insert(tok);
        }
    }
}

/// Builds deduplicated, bounded normalized search tokens from all 9 searchable
/// fields: `member_name`, `member_number`, `society_name`, `society_code`,
/// `village_id`, `sl_no`, `source_sheet`, `remarks`, and received service details.
#[allow(clippy::too_many_arguments)]
pub fn extract_search_tokens_from_parts<'a>(
    member_name: &str,
    member_number: &str,
    society_name: &str,
    society_code: &str,
    village_id: &str,
    sl_no: i64,
    source_sheet: &str,
    remarks: Option<&str>,
    service_details: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let mut tokens = BTreeSet::new();
    let sl_no_str = sl_no.to_string();

    // Prioritize structured identity fields first (uncapped per field).
    for field in [
        member_name,
        member_number,
        society_name,
        society_code,
        village_id,
        sl_no_str.as_str(),
        source_sheet,
    ] {
        push_text_ngrams(field, None, &mut tokens, MAX_SEARCH_TOKENS_PER_RECORD);
    }

    // Free-text remarks and received service details are length-capped per field.
    if let Some(rem) = remarks {
        push_text_ngrams(
            rem,
            Some(MAX_FREE_TEXT_CHARS),
            &mut tokens,
            MAX_SEARCH_TOKENS_PER_RECORD,
        );
    }

    for detail in service_details {
        if tokens.len() >= MAX_SEARCH_TOKENS_PER_RECORD {
            break;
        }
        push_text_ngrams(
            detail,
            Some(MAX_FREE_TEXT_CHARS),
            &mut tokens,
            MAX_SEARCH_TOKENS_PER_RECORD,
        );
    }

    tokens.into_iter().collect()
}

/// Convenience wrapper over `extract_search_tokens_from_parts` taking a
/// `BTreeMap<String, ServiceEntry>`.
#[allow(clippy::too_many_arguments)]
pub fn extract_search_tokens(
    member_name: &str,
    member_number: &str,
    society_name: &str,
    society_code: &str,
    village_id: &str,
    sl_no: i64,
    source_sheet: &str,
    remarks: Option<&str>,
    services: &BTreeMap<String, ServiceEntry>,
) -> Vec<String> {
    let details = services
        .values()
        .filter_map(|entry| entry.detail.as_deref())
        .filter(|d| !d.trim().is_empty());
    extract_search_tokens_from_parts(
        member_name,
        member_number,
        society_name,
        society_code,
        village_id,
        sl_no,
        source_sheet,
        remarks,
        details,
    )
}

/// Extracts normalized trigram index lookup tokens from a user's free-text search query.
/// Every returned token is guaranteed to appear in `search_tokens` for any
/// non-truncated document matching the case-insensitive substring query.
/// Queries containing only 1-2 character words return an empty list so the
/// caller falls back cleanly to the exact 9-branch verification predicate.
pub fn extract_query_search_tokens(query: &str) -> Vec<String> {
    let lower = query.trim().to_lowercase();
    if lower.is_empty() {
        return Vec::new();
    }

    let mut set = BTreeSet::new();
    for word in lower.split_whitespace() {
        let chars: Vec<char> = word.chars().collect();
        if chars.len() >= 3 {
            for win in chars.windows(3) {
                set.insert(win.iter().collect::<String>());
            }
        }
    }

    // Prefer digit-bearing trigrams first so MongoDB's `$all` index bound
    // selection favours more selective keys.
    let mut tokens: Vec<String> = set.into_iter().collect();
    tokens.sort_by(|a, b| {
        let a_has_digit = a.chars().any(|c| c.is_ascii_digit());
        let b_has_digit = b.chars().any(|c| c.is_ascii_digit());
        b_has_digit.cmp(&a_has_digit).then_with(|| a.cmp(b))
    });
    tokens.truncate(MAX_QUERY_SEARCH_TOKENS);
    tokens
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
    #[serde(default)]
    pub received_services: Vec<String>,
    #[serde(default)]
    pub search_tokens: Vec<String>,
    pub services: BTreeMap<String, ServiceEntry>,
    pub source_sheet: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remarks: Option<String>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl MemberRecordDoc {
    /// Recomputes `services_count`, `received_services`, and `search_tokens`
    /// from the document's current fields so every write path stays in sync.
    pub fn refresh_materialized_fields(&mut self) {
        self.received_services = extract_received_services(&self.services);
        self.services_count = self.received_services.len() as u32;
        self.search_tokens = extract_search_tokens(
            &self.member_name,
            &self.member_number,
            &self.society_name,
            &self.society_code,
            &self.village_id,
            self.sl_no,
            &self.source_sheet,
            self.remarks.as_deref(),
            &self.services,
        );
    }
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
pub struct BulkDeleteBatch {
    pub village_id: String,
    #[serde(default)]
    pub ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct BulkDeleteRequest {
    #[serde(default)]
    pub ids: Vec<String>,
    #[serde(default)]
    pub village_id: Option<String>,
    #[serde(default)]
    pub batches: Option<Vec<BulkDeleteBatch>>,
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

        let mut doc = MemberRecordDoc {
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
            received_services: Vec::new(),
            search_tokens: Vec::new(),
            services: dense_services,
            source_sheet: "Sheet1".to_string(),
            remarks: None,
            created_by: "admin".to_string(),
            created_at: now,
            updated_at: now,
        };
        doc.refresh_materialized_fields();
        assert_eq!(doc.received_services, vec!["cattle_feed", "kcc_loan"]);
        assert!(!doc.search_tokens.is_empty());

        let dto = MemberRecordDto::from_doc(doc, &[]);
        assert_eq!(dto.services.len(), 2);
        assert_eq!(dto.services_count, 2);
        assert!(dto.services.values().all(|e| e.received));
        assert_eq!(dto.services["kcc_loan"].detail.as_deref(), Some("Rs 25000"));
        assert_eq!(dto.services["cattle_feed"].detail.as_deref(), Some("10kg"));
        let json = serde_json::to_string(&dto).unwrap();
        assert!(!json.contains("\"received\":false"));
        assert!(!json.contains("received_services"));
        assert!(!json.contains("search_tokens"));
    }

    #[test]
    fn extract_received_services_matches_sparse_semantics_including_special_keys() {
        let mut map = BTreeMap::new();
        map.insert(
            "kcc_loan".to_string(),
            ServiceEntry {
                received: true,
                detail: None,
            },
        );
        map.insert(
            "cattle_feed".to_string(),
            ServiceEntry {
                received: false,
                detail: Some("  50kg  ".to_string()),
            },
        );
        map.insert(
            "milk_testing".to_string(),
            ServiceEntry {
                received: false,
                detail: Some("   \t ".to_string()),
            },
        );
        map.insert(
            "$custom.scheme.v1".to_string(),
            ServiceEntry {
                received: true,
                detail: Some("Special".to_string()),
            },
        );

        let keys = extract_received_services(&map);
        assert_eq!(keys, vec!["$custom.scheme.v1", "cattle_feed", "kcc_loan"]);
    }

    #[test]
    fn extract_search_tokens_covers_all_fields_tamil_numeric_and_caps_growth() {
        let mut services = BTreeMap::new();
        services.insert(
            "kcc_loan".to_string(),
            ServiceEntry {
                received: true,
                detail: Some("Rs 50000 சிறப்பு மானியம்".to_string()),
            },
        );
        // Very long detail to verify capping
        let long_remark = (0..300)
            .map(|i| format!("word{i:03}"))
            .collect::<Vec<_>>()
            .join(" ");

        let tokens = extract_search_tokens(
            "முருகன் K",
            "THM-1042",
            "Thirumanagalam North MPCS",
            "MD-THM-01",
            "thirumanagalam",
            1042,
            "Sheet-Alpha",
            Some(&long_remark),
            &services,
        );

        // Bounded and deduplicated
        assert!(tokens.len() <= MAX_SEARCH_TOKENS_PER_RECORD);
        let unique: BTreeSet<&String> = tokens.iter().collect();
        assert_eq!(unique.len(), tokens.len());

        // Query tokens for English, Tamil, numeric sl_no, and service detail must all be present
        for query in [
            "முருகன்",
            "1042",
            "MD-THM-01",
            "North MPCS",
            "Alpha",
            "50000",
            "சிறப்பு",
        ] {
            let q_tokens = extract_query_search_tokens(query);
            assert!(!q_tokens.is_empty(), "query {query} must produce tokens");
            for qt in &q_tokens {
                assert!(
                    tokens.contains(qt),
                    "expected token {qt:?} from query {query:?} to be indexed"
                );
            }
        }
        // Short (<3 char) queries return empty token list so caller falls back cleanly
        assert!(extract_query_search_tokens("42").is_empty());
    }
}
