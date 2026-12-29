use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet},
    future::Future,
    io::Cursor,
    sync::Arc,
};

use axum::{
    extract::{Multipart, Path, Query, State},
    http::{
        header::{CONTENT_DISPOSITION, CONTENT_TYPE},
        HeaderMap, HeaderValue, StatusCode,
    },
    response::IntoResponse,
    Json,
};
use calamine::{open_workbook_auto_from_rs, Data, Reader};
use chrono::Utc;
use futures_util::{stream, StreamExt, TryStreamExt};
use mongodb::bson::{doc, oid::ObjectId, Bson, Document};
use rust_xlsxwriter::{Color, Format, Workbook};
use serde::{Deserialize, Serialize};

use crate::{
    auth::AuthUser,
    cache::{
        record_custom_schemes_db_query, record_milk_societies_db_query,
        record_village_ids_db_query, record_villages_db_query,
    },
    db::{
        case_insensitive_collation, member_number_existence_projection, record_read_projection, Db,
    },
    error::AppError,
    models::{
        extract_query_search_tokens, normalize_services_sparse, BulkDeleteRequest, CustomSchemeDoc,
        ImportCommitResponse, ImportPreviewResponse, ImportRowCandidate, MatchedColumnInfo,
        MemberRecordDoc, MemberRecordDto, MilkSocietyDoc, PaginationMeta, ServiceEntry,
        UpsertMemberRequest, VillageDoc,
    },
    pdf::build_records_pdf,
    schema::{
        all_columns, is_society_header, match_column_by_header, CORE_COLUMNS, SERVICE_COLUMNS,
    },
    AppState,
};

tokio::task_local! {
    static VILLAGE_SUMMARY_AGG_COUNT: Cell<usize>;
    static MULTI_VILLAGE_SORT_METRICS: Cell<MultiVillageSortMetrics>;
}

/// Metrics recorded during multi-village non-default sorted pagination.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MultiVillageSortMetrics {
    pub projected_keys_fetched: usize,
    pub full_docs_hydrated: usize,
}

/// Runs an async block while counting projected sort-key candidates fetched and
/// full `MemberRecordDoc` payloads hydrated in multi-village non-default sorts.
pub async fn with_multi_village_sort_metrics<F, Fut, T>(f: F) -> (T, MultiVillageSortMetrics)
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = T>,
{
    MULTI_VILLAGE_SORT_METRICS
        .scope(Cell::new(MultiVillageSortMetrics::default()), async move {
            let res = f().await;
            let metrics = MULTI_VILLAGE_SORT_METRICS.with(|c| c.get());
            (res, metrics)
        })
        .await
}

/// Runs an async block while counting how many times `fetch_village_summary`
/// is invoked within the current task. Useful for regression tests asserting
/// that `include_summary=false` skips full-collection summary aggregations.
pub async fn with_village_summary_counter<F, Fut, T>(f: F) -> (T, usize)
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = T>,
{
    VILLAGE_SUMMARY_AGG_COUNT
        .scope(Cell::new(0), async move {
            let res = f().await;
            let count = VILLAGE_SUMMARY_AGG_COUNT.with(|c| c.get());
            (res, count)
        })
        .await
}

#[derive(Debug, Deserialize)]
pub struct RecordsQuery {
    pub village_id: Option<String>,
    pub society_id: Option<String>,
    pub search: Option<String>,
    pub service: Option<String>,
    pub category: Option<String>,
    pub source_sheet: Option<String>,
    pub tab: Option<String>,
    pub sort: Option<String>,
    pub order: Option<String>,
    pub page: Option<usize>,
    pub limit: Option<usize>,
    pub include_summary: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct SocietySummaryItem {
    pub society_id: String,
    pub code: String,
    pub name: String,
    pub tamil_name: String,
    pub village_id: String,
    pub village_name: String,
    pub records: usize,
    pub total_milk_liters: f64,
    pub in_milk: u64,
    pub dry: u64,
    pub services_availed: usize,
}

#[derive(Debug, Serialize)]
pub struct RecordsSummary {
    pub total_records: usize,
    pub total_milk_liters: f64,
    pub total_in_milk: u64,
    pub total_dry: u64,
    pub total_services_availed: usize,
    pub next_sl_no: i64,
    pub source_sheets: Vec<String>,
    pub societies: Vec<SocietySummaryItem>,
}

#[derive(Debug, Serialize)]
pub struct RecordsListResponse {
    pub records: Vec<MemberRecordDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<RecordsSummary>,
    pub pagination: PaginationMeta,
}

#[derive(Debug, Deserialize)]
pub struct ExportQuery {
    pub ids: Option<String>,
    pub template: Option<bool>,
    pub village_id: Option<String>,
    pub society_id: Option<String>,
    pub search: Option<String>,
    pub service: Option<String>,
    pub category: Option<String>,
    pub source_sheet: Option<String>,
    pub tab: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SingleRecordQuery {
    pub village_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImportPreviewQuery {
    pub village_id: Option<String>,
    pub society_id: Option<String>,
}

fn sanitize_spreadsheet_text(value: &str) -> String {
    let trimmed_start = value.trim_start();
    if trimmed_start.starts_with('=')
        || trimmed_start.starts_with('+')
        || trimmed_start.starts_with('-')
        || trimmed_start.starts_with('@')
        || value.starts_with('\t')
        || value.starts_with('\r')
    {
        format!("'{value}")
    } else {
        value.to_string()
    }
}

pub async fn load_custom_schemes(state: &AppState) -> Result<Vec<CustomSchemeDoc>, AppError> {
    if let Some(cached) = state.cache.get_custom_schemes() {
        return Ok(cached);
    }
    record_custom_schemes_db_query();
    let mut cur = state.db.custom_schemes_collection().find(doc! {}).await?;
    let mut schemes = Vec::new();
    while let Some(s) = cur.try_next().await? {
        schemes.push(s);
    }
    schemes.sort_by(|a, b| a.code.cmp(&b.code));
    state.cache.set_custom_schemes(schemes.clone());
    Ok(schemes)
}

pub async fn load_all_villages(state: &AppState) -> Result<Vec<VillageDoc>, AppError> {
    if let Some(cached) = state.cache.get_villages() {
        return Ok(cached);
    }
    record_villages_db_query();
    let mut cur = state.db.villages_collection().find(doc! {}).await?;
    let mut villages = Vec::new();
    while let Some(v) = cur.try_next().await? {
        villages.push(v);
    }
    state.cache.set_villages(villages.clone());
    Ok(villages)
}

pub async fn load_all_village_ids(state: &AppState) -> Result<Vec<String>, AppError> {
    if let Some(cached) = state.cache.get_village_ids() {
        return Ok(cached);
    }
    record_village_ids_db_query();
    let mut cur = state.db.villages_collection().find(doc! {}).await?;
    let mut villages = Vec::new();
    while let Some(v) = cur.try_next().await? {
        villages.push(v);
    }
    let ids: Vec<String> = villages.iter().map(|v| v.id.clone()).collect();
    state.cache.set_villages(villages);
    Ok(ids)
}

pub async fn load_societies_for_villages(
    state: &AppState,
    village_ids: &[String],
) -> Result<Vec<MilkSocietyDoc>, AppError> {
    if village_ids.is_empty() {
        return Ok(Vec::new());
    }

    let unique_vids: Vec<String> = village_ids
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let (mut out, missing_vids) = state.cache.get_societies_for_villages(&unique_vids);
    if !missing_vids.is_empty() {
        record_milk_societies_db_query();
        let mut grouped: HashMap<String, Vec<MilkSocietyDoc>> = missing_vids
            .iter()
            .map(|vid| (vid.clone(), Vec::new()))
            .collect();
        let mut cur = state
            .db
            .milk_societies_collection()
            .find(doc! { "village_id": { "$in": &missing_vids } })
            .await?;
        while let Some(s) = cur.try_next().await? {
            if let Some(bucket) = grouped.get_mut(&s.village_id) {
                bucket.push(s.clone());
            }
            out.push(s);
        }
        state.cache.set_societies_for_villages(grouped);
    }

    out.sort_by(|a, b| a.village_id.cmp(&b.village_id).then(a.code.cmp(&b.code)));
    Ok(out)
}

fn resolve_society_from_list(
    societies: &[MilkSocietyDoc],
    village_id: &str,
    requested_society_id: Option<&str>,
    auth: &AuthUser,
) -> Result<MilkSocietyDoc, AppError> {
    if societies.is_empty() {
        return Err(AppError::BadRequest(format!(
            "No milk societies exist under village '{village_id}'. Create a milk society first."
        )));
    }

    let wanted: String = if auth.is_society_user() {
        let assigned = auth.society_id.as_deref().ok_or_else(|| {
            AppError::Forbidden("Society operator is missing an assigned society".to_string())
        })?;
        if let Some(req) = requested_society_id.map(str::trim).filter(|s| !s.is_empty())
            && req != assigned
        {
            return Err(AppError::Forbidden(
                "Cannot create or move records to another milk society".to_string(),
            ));
        }
        assigned.to_string()
    } else {
        requested_society_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| societies[0].society_id.clone())
    };

    societies
        .iter()
        .find(|s| s.society_id == wanted || s.code.eq_ignore_ascii_case(&wanted))
        .cloned()
        .ok_or_else(|| {
            AppError::BadRequest(format!(
                "Milk society '{wanted}' was not found under village '{village_id}'"
            ))
        })
}

async fn resolve_village_society(
    state: &AppState,
    village_id: &str,
    requested_society_id: Option<&str>,
    auth: &AuthUser,
) -> Result<MilkSocietyDoc, AppError> {
    let societies = load_societies_for_villages(state, &[village_id.to_string()]).await?;
    resolve_society_from_list(&societies, village_id, requested_society_id, auth)
}

pub(crate) const MULTI_VILLAGE_CONCURRENCY: usize = 8;
const IMPORT_PREVIEW_IN_CHUNK_SIZE: usize = 5_000;
const IMPORT_COMMIT_LOOKUP_CHUNK_SIZE: usize = 1_000;
const IMPORT_COMMIT_INSERT_BATCH_SIZE: usize = 500;
const IMPORT_COMMIT_REPLACE_BATCH_SIZE: usize = 500;

fn escape_regex(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        if matches!(
            ch,
            '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$'
        ) {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

pub(crate) fn bson_i64(doc: &Document, key: &str) -> i64 {
    match doc.get(key) {
        Some(Bson::Int64(v)) => *v,
        Some(Bson::Int32(v)) => i64::from(*v),
        Some(Bson::Double(v)) => *v as i64,
        _ => 0,
    }
}

pub(crate) fn bson_u64(doc: &Document, key: &str) -> u64 {
    match doc.get(key) {
        Some(Bson::Int64(v)) => (*v).max(0) as u64,
        Some(Bson::Int32(v)) => (*v).max(0) as u64,
        Some(Bson::Double(v)) => (*v).max(0.0) as u64,
        _ => 0,
    }
}

pub(crate) fn bson_f64(doc: &Document, key: &str) -> f64 {
    match doc.get(key) {
        Some(Bson::Double(v)) => *v,
        Some(Bson::Int64(v)) => *v as f64,
        Some(Bson::Int32(v)) => f64::from(*v),
        _ => 0.0,
    }
}

/// MongoDB aggregation expression matching `count_received_services` / `normalize_services_with_custom`.
pub(crate) fn services_count_expr() -> Document {
    doc! {
        "$size": {
            "$filter": {
                "input": { "$objectToArray": { "$ifNull": ["$services", {}] } },
                "as": "s",
                "cond": {
                    "$or": [
                        { "$eq": ["$$s.v.received", true] },
                        {
                            "$and": [
                                { "$eq": [{ "$type": "$$s.v.detail" }, "string"] },
                                { "$ne": [{ "$trim": { "input": "$$s.v.detail" } }, ""] }
                            ]
                        }
                    ]
                }
            }
        }
    }
}

/// MongoDB aggregation expression matching `extract_received_services` / `normalize_services_sparse`.
pub(crate) fn received_services_expr() -> Document {
    doc! {
        "$map": {
            "input": {
                "$filter": {
                    "input": { "$objectToArray": { "$ifNull": ["$services", {}] } },
                    "as": "s",
                    "cond": {
                        "$or": [
                            { "$eq": ["$$s.v.received", true] },
                            {
                                "$and": [
                                    { "$eq": [{ "$type": "$$s.v.detail" }, "string"] },
                                    { "$ne": [{ "$trim": { "input": "$$s.v.detail" } }, ""] }
                                ]
                            }
                        ]
                    }
                }
            },
            "as": "s",
            "in": "$$s.k"
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_record_filter_doc(
    custom_schemes: &[CustomSchemeDoc],
    society_filter: Option<&str>,
    tab: Option<&str>,
    service: Option<&str>,
    category: Option<&str>,
    source_sheet: Option<&str>,
    search: Option<&str>,
) -> Document {
    let mut conditions: Vec<Document> = Vec::new();

    if let Some(soc) = society_filter {
        conditions.push(doc! { "society_id": soc });
    }

    match tab.unwrap_or("all") {
        "high_yield" => conditions.push(doc! { "milk_quantity_liters": { "$gte": 80.0 } }),
        "in_milk" => conditions.push(doc! { "milch_animals_in_milk": { "$gt": 0 } }),
        "multi_service" => conditions.push(doc! { "services_count": { "$gte": 5 } }),
        _ => {}
    }

    if let Some(svc) = service.filter(|s| !s.is_empty() && *s != "all") {
        conditions.push(doc! { "received_services": svc });
    }

    if let Some(cat) = category.filter(|s| !s.is_empty() && *s != "all") {
        let mut keys: Vec<&str> = SERVICE_COLUMNS
            .iter()
            .filter(|c| c.category == cat)
            .map(|c| c.key)
            .collect();
        for cs in custom_schemes {
            if cs.category == cat && !keys.contains(&cs.key.as_str()) {
                keys.push(cs.key.as_str());
            }
        }
        if keys.is_empty() {
            conditions.push(doc! { "_id": { "$exists": false } });
        } else if keys.len() == 1 {
            conditions.push(doc! { "received_services": keys[0] });
        } else {
            conditions.push(doc! { "received_services": { "$in": keys } });
        }
    }

    if let Some(sheet) = source_sheet.filter(|s| !s.is_empty() && *s != "all") {
        conditions.push(doc! { "source_sheet": sheet });
    }

    if let Some(q) = search.map(str::trim).filter(|s| !s.is_empty()) {
        let query_tokens = extract_query_search_tokens(q);
        match query_tokens.len() {
            0 => {}
            1 => conditions.push(doc! { "search_tokens": &query_tokens[0] }),
            _ => conditions.push(doc! { "search_tokens": { "$all": query_tokens } }),
        }

        let escaped = escape_regex(q);
        conditions.push(doc! {
            "$or": [
                { "member_name": { "$regex": &escaped, "$options": "i" } },
                { "member_number": { "$regex": &escaped, "$options": "i" } },
                { "society_name": { "$regex": &escaped, "$options": "i" } },
                { "society_code": { "$regex": &escaped, "$options": "i" } },
                { "village_id": { "$regex": &escaped, "$options": "i" } },
                {
                    "$expr": {
                        "$regexMatch": {
                            "input": { "$toString": "$sl_no" },
                            "regex": &escaped,
                            "options": "i"
                        }
                    }
                },
                { "source_sheet": { "$regex": &escaped, "$options": "i" } },
                { "remarks": { "$regex": &escaped, "$options": "i" } },
                {
                    "$expr": {
                        "$gt": [
                            {
                                "$size": {
                                    "$filter": {
                                        "input": { "$objectToArray": { "$ifNull": ["$services", {}] } },
                                        "as": "s",
                                        "cond": {
                                            "$and": [
                                                { "$eq": [{ "$type": "$$s.v.detail" }, "string"] },
                                                {
                                                    "$regexMatch": {
                                                        "input": "$$s.v.detail",
                                                        "regex": &escaped,
                                                        "options": "i"
                                                    }
                                                }
                                            ]
                                        }
                                    }
                                }
                            },
                            0
                        ]
                    }
                }
            ]
        });
    }

    match conditions.len() {
        0 => doc! {},
        1 => conditions.pop().unwrap(),
        _ => doc! { "$and": conditions },
    }
}

fn is_default_sort_key(sort_key: &str) -> bool {
    !matches!(
        sort_key,
        "name" | "member_number" | "society" | "milk" | "in_milk" | "dry" | "services" | "updated"
    )
}

fn needs_case_insensitive_collation(sort_key: &str) -> bool {
    matches!(sort_key, "name" | "member_number" | "society")
}

fn build_sort_stages(sort_key: &str, desc: bool) -> Vec<Document> {
    let dir = if desc { -1 } else { 1 };
    match sort_key {
        "name" => vec![doc! { "$sort": { "member_name": dir } }],
        "member_number" => vec![doc! { "$sort": { "member_number": dir } }],
        "society" => vec![doc! { "$sort": { "society_name": dir, "sl_no": dir } }],
        "milk" => vec![doc! { "$sort": { "milk_quantity_liters": dir } }],
        "in_milk" => vec![doc! { "$sort": { "milch_animals_in_milk": dir } }],
        "dry" => vec![doc! { "$sort": { "milch_animals_dry": dir } }],
        "services" => vec![doc! { "$sort": { "services_count": dir } }],
        "updated" => vec![doc! { "$sort": { "updated_at": dir } }],
        _ => vec![doc! { "$sort": { "sl_no": dir } }],
    }
}

fn build_sort_key_projection(sort_key: &str) -> Document {
    match sort_key {
        "name" => doc! { "_id": 1, "member_name": 1 },
        "member_number" => doc! { "_id": 1, "member_number": 1 },
        "society" => doc! { "_id": 1, "society_name": 1, "sl_no": 1 },
        "milk" => doc! { "_id": 1, "milk_quantity_liters": 1 },
        "in_milk" => doc! { "_id": 1, "milch_animals_in_milk": 1 },
        "dry" => doc! { "_id": 1, "milch_animals_dry": 1 },
        "services" => doc! { "_id": 1, "services_count": 1 },
        "updated" => doc! { "_id": 1, "updated_at": 1 },
        _ => doc! { "_id": 1, "sl_no": 1 },
    }
}

#[derive(Debug, Deserialize)]
struct ProjectedSortKeyDoc {
    #[serde(rename = "_id")]
    id: ObjectId,
    #[serde(default)]
    member_name: Option<String>,
    #[serde(default)]
    member_number: Option<String>,
    #[serde(default)]
    society_name: Option<String>,
    #[serde(default)]
    sl_no: Option<i64>,
    #[serde(default)]
    milk_quantity_liters: Option<f64>,
    #[serde(default)]
    milch_animals_in_milk: Option<u32>,
    #[serde(default)]
    milch_animals_dry: Option<u32>,
    #[serde(default)]
    services_count: Option<u32>,
    #[serde(default)]
    updated_at: Option<chrono::DateTime<Utc>>,
}

#[derive(Debug, Clone)]
enum SortKeyValue {
    Text(String),
    Society { name_lower: String, sl_no: i64 },
    Float(f64),
    U32(u32),
    DateTime(chrono::DateTime<Utc>),
}

#[derive(Debug, Clone)]
struct SortKeyCandidate {
    id: ObjectId,
    village_idx: usize,
    key: SortKeyValue,
}

fn compare_sort_key_values(
    a: &SortKeyValue,
    b: &SortKeyValue,
    desc: bool,
) -> std::cmp::Ordering {
    let ord = match (a, b) {
        (SortKeyValue::Text(a), SortKeyValue::Text(b)) => a.cmp(b),
        (
            SortKeyValue::Society {
                name_lower: a_name,
                sl_no: a_sl,
            },
            SortKeyValue::Society {
                name_lower: b_name,
                sl_no: b_sl,
            },
        ) => a_name.cmp(b_name).then(a_sl.cmp(b_sl)),
        (SortKeyValue::Float(a), SortKeyValue::Float(b)) => {
            a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)
        }
        (SortKeyValue::U32(a), SortKeyValue::U32(b)) => a.cmp(b),
        (SortKeyValue::DateTime(a), SortKeyValue::DateTime(b)) => a.cmp(b),
        _ => std::cmp::Ordering::Equal,
    };
    if desc {
        ord.reverse()
    } else {
        ord
    }
}

/// Verifies that a collated per-village batch is non-decreasing under
/// `compare_sort_key_values`. MongoDB uses English secondary collation
/// (`locale: "en"`, `strength: 2`), which can differ from lowercase Unicode
/// code-point order on diacritics or punctuation. If any adjacent pair is out
/// of order, stably sorts only this batch and returns `true`.
fn repair_collated_batch_order(candidates: &mut [SortKeyCandidate], desc: bool) -> bool {
    let out_of_order = candidates
        .windows(2)
        .any(|w| compare_sort_key_values(&w[0].key, &w[1].key, desc) == std::cmp::Ordering::Greater);
    if out_of_order {
        candidates.sort_by(|a, b| compare_sort_key_values(&a.key, &b.key, desc));
    }
    out_of_order
}

#[cfg(test)]
thread_local! {
    static MERGE_KEY_COMPARISONS: Cell<usize> = const { Cell::new(0) };
}

struct MergeHeapEntry {
    candidate: SortKeyCandidate,
    batch_slot: usize,
    pos_in_batch: usize,
    desc: bool,
}

impl Ord for MergeHeapEntry {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        #[cfg(test)]
        MERGE_KEY_COMPARISONS.with(|c| c.set(c.get() + 1));

        // BinaryHeap is a max-heap, so reverse the winner order to pop the
        // smallest (best) entry first while preserving ascending village_idx
        // and pos_in_batch tie-breaking even when `desc == true`.
        compare_sort_key_values(&self.candidate.key, &other.candidate.key, self.desc)
            .then_with(|| self.candidate.village_idx.cmp(&other.candidate.village_idx))
            .then_with(|| self.pos_in_batch.cmp(&other.pos_in_batch))
            .reverse()
    }
}

impl PartialOrd for MergeHeapEntry {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for MergeHeapEntry {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}

impl Eq for MergeHeapEntry {}

/// Merges pre-sorted per-village candidate batches using an early-stopping
/// k-way min-heap, popping at most `offset.saturating_add(limit)` entries.
fn merge_sorted_candidate_batches(
    candidate_batches: Vec<(usize, Vec<SortKeyCandidate>)>,
    offset: usize,
    limit: usize,
    desc: bool,
) -> Vec<(usize, ObjectId)> {
    if limit == 0 {
        return Vec::new();
    }

    let mut non_empty_batches: Vec<Vec<SortKeyCandidate>> = candidate_batches
        .into_iter()
        .filter_map(|(_, batch)| (!batch.is_empty()).then_some(batch))
        .collect();

    if non_empty_batches.is_empty() {
        return Vec::new();
    }

    let total_candidates: usize = non_empty_batches.iter().map(Vec::len).sum();
    if offset >= total_candidates {
        return Vec::new();
    }

    if non_empty_batches.len() == 1 {
        return non_empty_batches
            .pop()
            .unwrap()
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|c| (c.village_idx, c.id))
            .collect();
    }

    let mut batch_iters: Vec<std::vec::IntoIter<SortKeyCandidate>> =
        non_empty_batches.into_iter().map(Vec::into_iter).collect();

    let mut heap = BinaryHeap::with_capacity(batch_iters.len());
    for (batch_slot, iter) in batch_iters.iter_mut().enumerate() {
        if let Some(candidate) = iter.next() {
            heap.push(MergeHeapEntry {
                candidate,
                batch_slot,
                pos_in_batch: 0,
                desc,
            });
        }
    }

    let target_pops = offset.saturating_add(limit);
    let mut winners = Vec::with_capacity(limit.min(total_candidates - offset));
    let mut popped = 0usize;

    while popped < target_pops {
        let Some(entry) = heap.pop() else {
            break;
        };
        if popped >= offset {
            winners.push((entry.candidate.village_idx, entry.candidate.id));
        }
        popped += 1;

        if popped < target_pops
            && let Some(next_candidate) = batch_iters[entry.batch_slot].next()
        {
            heap.push(MergeHeapEntry {
                candidate: next_candidate,
                batch_slot: entry.batch_slot,
                pos_in_batch: entry.pos_in_batch + 1,
                desc,
            });
        }
    }

    winners
}

#[derive(Debug, Default)]
struct SocietyAgg {
    records: usize,
    total_milk_liters: f64,
    in_milk: u64,
    dry: u64,
    services_availed: usize,
}

#[derive(Debug, Default)]
struct VillageSummaryAgg {
    total_records: usize,
    total_milk_liters: f64,
    total_in_milk: u64,
    total_dry: u64,
    total_services_availed: usize,
    max_sl: i64,
    source_sheets: Vec<String>,
    by_society: HashMap<String, SocietyAgg>,
}

async fn fetch_village_summary(
    db: &Db,
    village_id: &str,
    scope_match: &Document,
) -> Result<VillageSummaryAgg, AppError> {
    let _ = VILLAGE_SUMMARY_AGG_COUNT.try_with(|c| c.set(c.get() + 1));
    let col = db.records_collection(village_id);

    let mut pipeline = Vec::with_capacity(3);
    if !scope_match.is_empty() {
        pipeline.push(doc! { "$match": scope_match });
    }
    // Group once per society using persisted services_count, then roll up overview + per-society via $facet.
    pipeline.push(doc! {
        "$group": {
            "_id": { "$ifNull": ["$society_id", ""] },
            "records": { "$sum": 1 },
            "total_milk_liters": { "$sum": "$milk_quantity_liters" },
            "in_milk": { "$sum": "$milch_animals_in_milk" },
            "dry": { "$sum": "$milch_animals_dry" },
            "services_availed": { "$sum": "$services_count" },
            "max_sl": { "$max": "$sl_no" },
            "source_sheets": { "$addToSet": "$source_sheet" }
        }
    });
    pipeline.push(doc! {
        "$facet": {
            "overview": [
                {
                    "$group": {
                        "_id": Bson::Null,
                        "total_records": { "$sum": "$records" },
                        "total_milk_liters": { "$sum": "$total_milk_liters" },
                        "total_in_milk": { "$sum": "$in_milk" },
                        "total_dry": { "$sum": "$dry" },
                        "total_services_availed": { "$sum": "$services_availed" },
                        "max_sl": { "$max": "$max_sl" },
                        "source_sheets_nested": { "$push": "$source_sheets" }
                    }
                },
                {
                    "$project": {
                        "total_records": 1,
                        "total_milk_liters": 1,
                        "total_in_milk": 1,
                        "total_dry": 1,
                        "total_services_availed": 1,
                        "max_sl": 1,
                        "source_sheets": {
                            "$reduce": {
                                "input": "$source_sheets_nested",
                                "initialValue": [],
                                "in": { "$setUnion": ["$$value", "$$this"] }
                            }
                        }
                    }
                }
            ],
            "by_society": [
                {
                    "$project": {
                        "records": 1,
                        "total_milk_liters": 1,
                        "in_milk": 1,
                        "dry": 1,
                        "services_availed": 1
                    }
                }
            ]
        }
    });

    let mut cursor = col.aggregate(pipeline).await?;
    let mut agg = VillageSummaryAgg::default();

    if let Some(root) = cursor.try_next().await? {
        if let Ok(overview_arr) = root.get_array("overview")
            && let Some(Bson::Document(ov)) = overview_arr.first()
        {
            agg.total_records = bson_u64(ov, "total_records") as usize;
            agg.total_milk_liters = bson_f64(ov, "total_milk_liters");
            agg.total_in_milk = bson_u64(ov, "total_in_milk");
            agg.total_dry = bson_u64(ov, "total_dry");
            agg.total_services_availed = bson_u64(ov, "total_services_availed") as usize;
            agg.max_sl = bson_i64(ov, "max_sl").max(0);
            if let Ok(sheets) = ov.get_array("source_sheets") {
                for item in sheets {
                    if let Bson::String(s) = item
                        && !s.trim().is_empty()
                    {
                        agg.source_sheets.push(s.clone());
                    }
                }
            }
        }

        if let Ok(soc_arr) = root.get_array("by_society") {
            for item in soc_arr {
                if let Bson::Document(sd) = item {
                    let sid = sd.get_str("_id").unwrap_or("").to_string();
                    agg.by_society.insert(
                        sid,
                        SocietyAgg {
                            records: bson_u64(sd, "records") as usize,
                            total_milk_liters: bson_f64(sd, "total_milk_liters"),
                            in_milk: bson_u64(sd, "in_milk"),
                            dry: bson_u64(sd, "dry"),
                            services_availed: bson_u64(sd, "services_availed") as usize,
                        },
                    );
                }
            }
        }
    }

    Ok(agg)
}

fn build_village_page_pipeline(
    filter: &Document,
    sort_key: &str,
    desc: bool,
    skip: usize,
    limit: usize,
) -> Vec<Document> {
    let sort_stages = build_sort_stages(sort_key, desc);
    let mut pipeline = Vec::with_capacity(sort_stages.len() + 4);

    if !filter.is_empty() {
        pipeline.push(doc! { "$match": filter });
    }
    pipeline.extend(sort_stages);
    if skip > 0 {
        pipeline.push(doc! { "$skip": skip as i64 });
    }
    pipeline.push(doc! { "$limit": limit as i64 });
    pipeline.push(doc! { "$project": record_read_projection() });
    pipeline
}

async fn fetch_village_page_docs(
    db: &Db,
    village_id: &str,
    filter: &Document,
    sort_key: &str,
    desc: bool,
    skip: usize,
    limit: usize,
) -> Result<Vec<MemberRecordDoc>, AppError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let col = db.records_collection(village_id);
    let pipeline = build_village_page_pipeline(filter, sort_key, desc, skip, limit);

    let mut agg = col.aggregate(pipeline);
    if needs_case_insensitive_collation(sort_key) {
        agg = agg.collation(case_insensitive_collation());
    }
    let mut cursor = agg.with_type::<MemberRecordDoc>().await?;
    let mut docs = Vec::with_capacity(limit.min(200));
    while let Some(doc) = cursor.try_next().await? {
        docs.push(doc);
    }
    Ok(docs)
}

async fn fetch_village_sort_keys(
    db: &Db,
    village_id: &str,
    village_idx: usize,
    filter: &Document,
    sort_key: &str,
    desc: bool,
    limit: usize,
) -> Result<Vec<SortKeyCandidate>, AppError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let col = db.records_collection(village_id);
    let sort_stages = build_sort_stages(sort_key, desc);
    let mut pipeline = Vec::with_capacity(sort_stages.len() + 3);

    if !filter.is_empty() {
        pipeline.push(doc! { "$match": filter });
    }
    pipeline.extend(sort_stages);
    pipeline.push(doc! { "$limit": limit as i64 });
    pipeline.push(doc! { "$project": build_sort_key_projection(sort_key) });

    let use_collation = needs_case_insensitive_collation(sort_key);
    let mut agg = col.aggregate(pipeline);
    if use_collation {
        agg = agg.collation(case_insensitive_collation());
    }
    let mut cursor = agg.with_type::<ProjectedSortKeyDoc>().await?;
    let mut candidates = Vec::with_capacity(limit.min(1024));
    while let Some(raw) = cursor.try_next().await? {
        let key = match sort_key {
            "name" => SortKeyValue::Text(raw.member_name.unwrap_or_default().to_lowercase()),
            "member_number" => {
                SortKeyValue::Text(raw.member_number.unwrap_or_default().to_lowercase())
            }
            "society" => SortKeyValue::Society {
                name_lower: raw.society_name.unwrap_or_default().to_lowercase(),
                sl_no: raw.sl_no.unwrap_or(0),
            },
            "milk" => SortKeyValue::Float(raw.milk_quantity_liters.unwrap_or(0.0)),
            "in_milk" => SortKeyValue::U32(raw.milch_animals_in_milk.unwrap_or(0)),
            "dry" => SortKeyValue::U32(raw.milch_animals_dry.unwrap_or(0)),
            "services" => SortKeyValue::U32(raw.services_count.unwrap_or(0)),
            "updated" => {
                SortKeyValue::DateTime(raw.updated_at.unwrap_or(chrono::DateTime::<Utc>::UNIX_EPOCH))
            }
            _ => SortKeyValue::U32(0),
        };
        candidates.push(SortKeyCandidate {
            id: raw.id,
            village_idx,
            key,
        });
    }
    if use_collation {
        repair_collated_batch_order(&mut candidates, desc);
    }
    let fetched = candidates.len();
    let _ = MULTI_VILLAGE_SORT_METRICS.try_with(|m| {
        let mut cur = m.get();
        cur.projected_keys_fetched += fetched;
        m.set(cur);
    });
    Ok(candidates)
}

async fn hydrate_village_docs(
    db: &Db,
    village_id: &str,
    ids: Vec<ObjectId>,
) -> Result<Vec<MemberRecordDoc>, AppError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let expected = ids.len();
    let col = db.records_collection(village_id);
    let mut cursor = col
        .find(doc! { "_id": { "$in": ids } })
        .projection(record_read_projection())
        .await?;
    let mut docs = Vec::with_capacity(expected);
    while let Some(doc) = cursor.try_next().await? {
        docs.push(doc);
    }
    let hydrated = docs.len();
    let _ = MULTI_VILLAGE_SORT_METRICS.try_with(|m| {
        let mut cur = m.get();
        cur.full_docs_hydrated += hydrated;
        m.set(cur);
    });
    Ok(docs)
}

/// Hydrates full `MemberRecordDoc` records for an ordered list of `(village_id, _id)` winners.
/// Queries are grouped by village, bounded by `MULTI_VILLAGE_CONCURRENCY`, reassembled in the
/// input order, and resilient to records deleted between the sort-key phase and hydration.
pub async fn hydrate_ordered_records(
    db: &Db,
    winners: &[(String, ObjectId)],
) -> Result<Vec<MemberRecordDoc>, AppError> {
    if winners.is_empty() {
        return Ok(Vec::new());
    }
    let mut ids_by_village: HashMap<String, Vec<ObjectId>> = HashMap::new();
    for (vid, oid) in winners {
        ids_by_village.entry(vid.clone()).or_default().push(*oid);
    }

    let village_batches: Vec<(String, Vec<MemberRecordDoc>)> = stream::iter(ids_by_village)
        .map(|(vid, ids)| {
            let db = db.clone();
            async move {
                let docs = hydrate_village_docs(&db, &vid, ids).await?;
                Ok::<(String, Vec<MemberRecordDoc>), AppError>((vid, docs))
            }
        })
        .buffer_unordered(MULTI_VILLAGE_CONCURRENCY)
        .try_collect()
        .await?;

    let mut hydrated_map: HashMap<(String, ObjectId), MemberRecordDoc> =
        HashMap::with_capacity(winners.len());
    for (vid, docs) in village_batches {
        for doc in docs {
            hydrated_map.insert((vid.clone(), doc.id), doc);
        }
    }

    Ok(winners
        .iter()
        .filter_map(|(vid, oid)| hydrated_map.remove(&(vid.clone(), *oid)))
        .collect())
}

fn finalize_summary(
    village_aggs: Vec<VillageSummaryAgg>,
    societies: &[MilkSocietyDoc],
) -> RecordsSummary {
    let mut total_records = 0_usize;
    let mut total_milk = 0.0_f64;
    let mut total_in_milk = 0_u64;
    let mut total_dry = 0_u64;
    let mut total_services_availed = 0_usize;
    let mut max_sl = 0_i64;
    let mut sheets = HashSet::new();
    let mut soc_agg: HashMap<String, SocietyAgg> = HashMap::new();

    for v in village_aggs {
        total_records += v.total_records;
        total_milk += v.total_milk_liters;
        total_in_milk += v.total_in_milk;
        total_dry += v.total_dry;
        total_services_availed += v.total_services_availed;
        if v.max_sl > max_sl {
            max_sl = v.max_sl;
        }
        for s in v.source_sheets {
            sheets.insert(s);
        }
        for (sid, sa) in v.by_society {
            let entry = soc_agg.entry(sid).or_default();
            entry.records += sa.records;
            entry.total_milk_liters += sa.total_milk_liters;
            entry.in_milk += sa.in_milk;
            entry.dry += sa.dry;
            entry.services_availed += sa.services_availed;
        }
    }

    let mut source_sheets: Vec<String> = sheets.into_iter().collect();
    source_sheets.sort();

    let societies_summary = societies
        .iter()
        .map(|s| {
            let sa = soc_agg.get(s.society_id.as_str());
            let (cnt, milk, im, dry, svcs) = sa
                .map(|a| {
                    (
                        a.records,
                        a.total_milk_liters,
                        a.in_milk,
                        a.dry,
                        a.services_availed,
                    )
                })
                .unwrap_or((0, 0.0, 0, 0, 0));
            SocietySummaryItem {
                society_id: s.society_id.clone(),
                code: s.code.clone(),
                name: s.name.clone(),
                tamil_name: s.tamil_name.clone(),
                village_id: s.village_id.clone(),
                village_name: s.village_name.clone(),
                records: cnt,
                total_milk_liters: (milk * 100.0).round() / 100.0,
                in_milk: im,
                dry,
                services_availed: svcs,
            }
        })
        .collect();

    RecordsSummary {
        total_records,
        total_milk_liters: (total_milk * 100.0).round() / 100.0,
        total_in_milk,
        total_dry,
        total_services_availed,
        next_sl_no: max_sl + 1,
        source_sheets,
        societies: societies_summary,
    }
}

pub async fn list_records(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<RecordsQuery>,
) -> Result<Json<RecordsListResponse>, AppError> {
    let all_village_ids = load_all_village_ids(&state).await?;
    let scoped_villages = auth.resolve_scope_villages(query.village_id.as_deref(), &all_village_ids)?;
    let society_filter = auth.resolve_society_filter(query.society_id.as_deref())?;

    let include_summary = query.include_summary.unwrap_or(true);
    let needs_custom_schemes = query
        .category
        .as_deref()
        .is_some_and(|s| !s.is_empty() && s != "all");

    let schemes_fut = async {
        if needs_custom_schemes {
            load_custom_schemes(&state).await
        } else {
            Ok(Vec::new())
        }
    };
    let societies_fut = async {
        if include_summary {
            let list = load_societies_for_villages(&state, &scoped_villages).await?;
            Ok::<Vec<MilkSocietyDoc>, AppError>(
                list.into_iter()
                    .filter(|s| {
                        !auth.is_society_user()
                            || auth.society_id.as_deref() == Some(s.society_id.as_str())
                    })
                    .collect(),
            )
        } else {
            Ok(Vec::new())
        }
    };
    let (custom_schemes, visible_societies) = tokio::try_join!(schemes_fut, societies_fut)?;

    let sort_key = query.sort.as_deref().unwrap_or("sl_no");
    let desc = query.order.as_deref().unwrap_or("asc") == "desc";
    let limit = query.limit.unwrap_or(25).clamp(1, 200);
    let requested_page = query.page.unwrap_or(1).max(1);

    if scoped_villages.is_empty() {
        return Ok(Json(RecordsListResponse {
            records: Vec::new(),
            summary: include_summary.then(|| finalize_summary(Vec::new(), &visible_societies)),
            pagination: PaginationMeta {
                page: 1,
                limit,
                total_items: 0,
                total_pages: 0,
                has_prev: false,
                has_next: false,
            },
        }));
    }

    // Scope match applies only to society_user (summary is over full authorized scope).
    let scope_match = if auth.is_society_user() {
        let assigned = auth.society_id.as_deref().unwrap_or("");
        doc! { "society_id": assigned }
    } else {
        doc! {}
    };

    let full_filter = build_record_filter_doc(
        &custom_schemes,
        society_filter,
        query.tab.as_deref(),
        query.service.as_deref(),
        query.category.as_deref(),
        query.source_sheet.as_deref(),
        query.search.as_deref(),
    );
    let has_extra_table_filters = full_filter != scope_match;

    if scoped_villages.len() == 1 {
        let vid = &scoped_villages[0];
        let optimistic_offset = (requested_page - 1) * limit;

        let page_fut = fetch_village_page_docs(
            &state.db,
            vid,
            &full_filter,
            sort_key,
            desc,
            optimistic_offset,
            limit,
        );

        let (village_summary_opt, total_items, mut page_docs) = if include_summary {
            let summary_fut = fetch_village_summary(&state.db, vid, &scope_match);
            let count_fut = async {
                if has_extra_table_filters {
                    let c = state
                        .db
                        .records_collection(vid)
                        .count_documents(full_filter.clone())
                        .await?;
                    Ok::<Option<usize>, AppError>(Some(c as usize))
                } else {
                    Ok(None)
                }
            };
            let (village_summary, filtered_count_opt, page_docs) =
                tokio::try_join!(summary_fut, count_fut, page_fut)?;
            let total_items = filtered_count_opt.unwrap_or(village_summary.total_records);
            (Some(village_summary), total_items, page_docs)
        } else {
            let count_fut = async {
                let c = state
                    .db
                    .records_collection(vid)
                    .count_documents(full_filter.clone())
                    .await?;
                Ok::<usize, AppError>(c as usize)
            };
            let (total_items, page_docs) = tokio::try_join!(count_fut, page_fut)?;
            (None, total_items, page_docs)
        };

        let total_pages = total_items.div_ceil(limit);
        let effective_pages = total_pages.max(1);
        let page = requested_page.clamp(1, effective_pages);

        if page != requested_page && total_items > 0 {
            let clamped_offset = (page - 1) * limit;
            page_docs = fetch_village_page_docs(
                &state.db,
                vid,
                &full_filter,
                sort_key,
                desc,
                clamped_offset,
                limit,
            )
            .await?;
        }

        let summary =
            village_summary_opt.map(|vs| finalize_summary(vec![vs], &visible_societies));
        let records = page_docs
            .into_iter()
            .map(|d| MemberRecordDto::from_doc(d, &custom_schemes))
            .collect();

        return Ok(Json(RecordsListResponse {
            records,
            summary,
            pagination: PaginationMeta {
                page,
                limit,
                total_items,
                total_pages,
                has_prev: page > 1,
                has_next: total_pages > 0 && page < total_pages,
            },
        }));
    }

    // Multi-village admin query path with bounded concurrency.
    let mut ordered_villages = scoped_villages;
    ordered_villages.sort();
    if desc && is_default_sort_key(sort_key) {
        ordered_villages.reverse();
    }

    // Phase 1: concurrently gather per-village filtered count (and summary $facet when requested).
    let phase1_results: Vec<(String, Option<VillageSummaryAgg>, usize)> =
        stream::iter(ordered_villages.iter().cloned())
            .map(|vid| {
                let db = state.db.clone();
                let scope_m = scope_match.clone();
                let filter_m = full_filter.clone();
                async move {
                    if include_summary {
                        let summary_fut = fetch_village_summary(&db, &vid, &scope_m);
                        let count_fut = async {
                            if has_extra_table_filters {
                                let c = db
                                    .records_collection(&vid)
                                    .count_documents(filter_m)
                                    .await?;
                                Ok::<Option<usize>, AppError>(Some(c as usize))
                            } else {
                                Ok(None)
                            }
                        };
                        let (v_summary, count_opt) = tokio::try_join!(summary_fut, count_fut)?;
                        let v_filtered = count_opt.unwrap_or(v_summary.total_records);
                        Ok::<(String, Option<VillageSummaryAgg>, usize), AppError>((
                            vid,
                            Some(v_summary),
                            v_filtered,
                        ))
                    } else {
                        let c = db
                            .records_collection(&vid)
                            .count_documents(filter_m)
                            .await?;
                        Ok::<(String, Option<VillageSummaryAgg>, usize), AppError>((
                            vid,
                            None,
                            c as usize,
                        ))
                    }
                }
            })
            .buffer_unordered(MULTI_VILLAGE_CONCURRENCY)
            .try_collect()
            .await?;

    let mut counts_by_village: HashMap<String, usize> =
        HashMap::with_capacity(phase1_results.len());
    let mut village_summaries = if include_summary {
        Vec::with_capacity(phase1_results.len())
    } else {
        Vec::new()
    };
    let mut total_items = 0_usize;

    for (vid, v_summary_opt, v_filtered) in phase1_results {
        total_items += v_filtered;
        counts_by_village.insert(vid, v_filtered);
        if let Some(v_summary) = v_summary_opt {
            village_summaries.push(v_summary);
        }
    }

    let summary = include_summary.then(|| finalize_summary(village_summaries, &visible_societies));
    let total_pages = total_items.div_ceil(limit);
    let effective_pages = total_pages.max(1);
    let page = requested_page.clamp(1, effective_pages);
    let offset = (page - 1) * limit;

    let page_docs: Vec<MemberRecordDoc> = if total_items == 0 {
        Vec::new()
    } else if is_default_sort_key(sort_key) {
        // Default (village_id, sl_no) ordering: skip non-overlapping villages completely.
        let mut cumulative = 0_usize;
        let mut needed = limit;
        let mut slice_tasks: Vec<(usize, String, usize, usize)> = Vec::new();

        for (order_idx, vid) in ordered_villages.iter().enumerate() {
            let v_count = counts_by_village.get(vid).copied().unwrap_or(0);
            if v_count == 0 {
                continue;
            }
            let v_end = cumulative + v_count;
            if v_end > offset && needed > 0 {
                let local_skip = offset.saturating_sub(cumulative);
                let local_take = needed.min(v_count - local_skip);
                slice_tasks.push((order_idx, vid.clone(), local_skip, local_take));
                needed -= local_take;
            }
            cumulative = v_end;
            if needed == 0 {
                break;
            }
        }

        let mut fetched: Vec<(usize, Vec<MemberRecordDoc>)> = stream::iter(slice_tasks)
            .map(|(order_idx, vid, local_skip, local_take)| {
                let db = state.db.clone();
                let filter_m = full_filter.clone();
                async move {
                    let docs = fetch_village_page_docs(
                        &db,
                        &vid,
                        &filter_m,
                        sort_key,
                        desc,
                        local_skip,
                        local_take,
                    )
                    .await?;
                    Ok::<(usize, Vec<MemberRecordDoc>), AppError>((order_idx, docs))
                }
            })
            .buffer_unordered(MULTI_VILLAGE_CONCURRENCY)
            .try_collect()
            .await?;

        fetched.sort_by_key(|(idx, _)| *idx);
        fetched.into_iter().flat_map(|(_, docs)| docs).collect()
    } else {
        // Non-default sort across villages: two-phase projected sort-key merge + bounded hydration.
        let per_village_cap = offset.saturating_add(limit);
        let non_empty_villages: Vec<(usize, String, usize)> = ordered_villages
            .into_iter()
            .filter_map(|vid| {
                let v_count = counts_by_village.get(&vid).copied().unwrap_or(0);
                (v_count > 0).then_some((vid, per_village_cap.min(v_count)))
            })
            .enumerate()
            .map(|(village_idx, (vid, cap))| (village_idx, vid, cap))
            .collect();

        let village_ids: Vec<String> = non_empty_villages
            .iter()
            .map(|(_, vid, _)| vid.clone())
            .collect();

        // Phase 2a: fetch only (_id, precomputed sort key) per non-empty village.
        let candidate_batches: Vec<(usize, Vec<SortKeyCandidate>)> =
            stream::iter(non_empty_villages)
                .map(|(village_idx, vid, cap)| {
                    let db = state.db.clone();
                    let filter_m = full_filter.clone();
                    async move {
                        let keys = fetch_village_sort_keys(
                            &db,
                            &vid,
                            village_idx,
                            &filter_m,
                            sort_key,
                            desc,
                            cap,
                        )
                        .await?;
                        Ok::<(usize, Vec<SortKeyCandidate>), AppError>((village_idx, keys))
                    }
                })
                .buffer_unordered(MULTI_VILLAGE_CONCURRENCY)
                .try_collect()
                .await?;

        let winners: Vec<(String, ObjectId)> =
            merge_sorted_candidate_batches(candidate_batches, offset, limit, desc)
                .into_iter()
                .map(|(village_idx, id)| (village_ids[village_idx].clone(), id))
                .collect();

        // Phase 2b: hydrate only the winning <= limit full documents, grouped by village.
        hydrate_ordered_records(&state.db, &winners).await?
    };

    let records = page_docs
        .into_iter()
        .map(|d| MemberRecordDto::from_doc(d, &custom_schemes))
        .collect();

    Ok(Json(RecordsListResponse {
        records,
        summary,
        pagination: PaginationMeta {
            page,
            limit,
            total_items,
            total_pages,
            has_prev: page > 1,
            has_next: total_pages > 0 && page < total_pages,
        },
    }))
}

async fn find_record_across_scope(
    state: &AppState,
    auth: &AuthUser,
    oid: ObjectId,
    requested_village: Option<&str>,
) -> Result<(String, MemberRecordDoc), AppError> {
    let all_village_ids = load_all_village_ids(state).await?;
    let scoped_villages = auth.resolve_scope_villages(requested_village, &all_village_ids)?;

    let mut scans = stream::iter(scoped_villages)
        .map(|vid| {
            let db = state.db.clone();
            async move {
                let col = db.records_collection(&vid);
                let doc = col
                    .find_one(doc! { "_id": oid, "village_id": &vid })
                    .projection(record_read_projection())
                    .await?;
                Ok::<(String, Option<MemberRecordDoc>), AppError>((vid, doc))
            }
        })
        .buffered(MULTI_VILLAGE_CONCURRENCY);

    while let Some((vid, doc_opt)) = scans.try_next().await? {
        if let Some(doc) = doc_opt {
            if auth.is_society_user()
                && auth.society_id.as_deref() != Some(doc.society_id.as_str())
            {
                return Err(AppError::Forbidden(
                    "Record belongs to another milk society".to_string(),
                ));
            }
            return Ok((vid, doc));
        }
    }

    Err(AppError::NotFound(
        "Record not found in your accessible scope".to_string(),
    ))
}

pub async fn get_record(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(query): Query<SingleRecordQuery>,
) -> Result<Json<MemberRecordDto>, AppError> {
    let oid = ObjectId::parse_str(&id)
        .map_err(|_| AppError::BadRequest("Invalid record ID".to_string()))?;
    let (_, doc) = find_record_across_scope(&state, &auth, oid, query.village_id.as_deref()).await?;
    Ok(Json(MemberRecordDto::from_doc(doc, &[])))
}

fn validate_upsert(payload: &UpsertMemberRequest) -> Result<(String, String), AppError> {
    if payload.sl_no < 1 {
        return Err(AppError::BadRequest("Sl. No. must be 1 or greater".to_string()));
    }
    let member_number = payload.member_number.trim().to_string();
    if member_number.is_empty() {
        return Err(AppError::BadRequest("Member Number is required".to_string()));
    }
    let member_name = payload.member_name.trim().to_string();
    if member_name.is_empty() {
        return Err(AppError::BadRequest("Member Name is required".to_string()));
    }
    if payload.milk_quantity_liters < 0.0 || !payload.milk_quantity_liters.is_finite() {
        return Err(AppError::BadRequest(
            "Quantity of Milk Poured must be zero or positive".to_string(),
        ));
    }
    Ok((member_number, member_name))
}

pub async fn create_record(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpsertMemberRequest>,
) -> Result<(StatusCode, Json<MemberRecordDto>), AppError> {
    let (member_number, member_name) = validate_upsert(&payload)?;
    let all_village_ids = load_all_village_ids(&state).await?;
    let target_village_id =
        auth.resolve_target_village(payload.village_id.as_deref(), &all_village_ids)?;
    let society = resolve_village_society(
        &state,
        &target_village_id,
        payload.society_id.as_deref(),
        &auth,
    )
    .await?;

    let col = state.db.records_collection(&target_village_id);
    if col
        .clone_with_type::<Document>()
        .find_one(doc! { "member_number": &member_number })
        .projection(member_number_existence_projection())
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(format!(
            "Member Number '{member_number}' already exists in {target_village_id}"
        )));
    }

    let now = Utc::now();
    let services = normalize_services_sparse(payload.services);
    let mut doc = MemberRecordDoc {
        id: ObjectId::new(),
        village_id: target_village_id,
        society_id: society.society_id,
        society_name: society.name,
        society_code: society.code,
        sl_no: payload.sl_no,
        member_number,
        member_name,
        milk_quantity_liters: (payload.milk_quantity_liters * 100.0).round() / 100.0,
        milch_animals_in_milk: payload.milch_animals_in_milk,
        milch_animals_dry: payload.milch_animals_dry,
        services_count: 0,
        received_services: Vec::new(),
        search_tokens: Vec::new(),
        services,
        source_sheet: payload
            .source_sheet
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Manual Entry".to_string()),
        remarks: payload
            .remarks
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        created_by: auth.username,
        created_at: now,
        updated_at: now,
    };
    doc.refresh_materialized_fields();

    col.insert_one(&doc).await?;
    Ok((
        StatusCode::CREATED,
        Json(MemberRecordDto::from_doc(doc, &[])),
    ))
}

pub async fn update_record(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<UpsertMemberRequest>,
) -> Result<Json<MemberRecordDto>, AppError> {
    let oid = ObjectId::parse_str(&id)
        .map_err(|_| AppError::BadRequest("Invalid record ID".to_string()))?;
    let (member_number, member_name) = validate_upsert(&payload)?;

    let (village_id, existing) =
        find_record_across_scope(&state, &auth, oid, payload.village_id.as_deref()).await?;

    let society = resolve_village_society(
        &state,
        &village_id,
        payload
            .society_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or(Some(existing.society_id.as_str()).filter(|s| !s.is_empty())),
        &auth,
    )
    .await?;

    let col = state.db.records_collection(&village_id);
    if existing.member_number != member_number
        && col
            .clone_with_type::<Document>()
            .find_one(doc! { "member_number": &member_number })
            .projection(member_number_existence_projection())
            .await?
            .is_some()
    {
        return Err(AppError::Conflict(format!(
            "Member Number '{member_number}' already exists in {village_id}"
        )));
    }

    let services = normalize_services_sparse(payload.services);
    let mut updated = MemberRecordDoc {
        id: existing.id,
        village_id: existing.village_id,
        society_id: society.society_id,
        society_name: society.name,
        society_code: society.code,
        sl_no: payload.sl_no,
        member_number,
        member_name,
        milk_quantity_liters: (payload.milk_quantity_liters * 100.0).round() / 100.0,
        milch_animals_in_milk: payload.milch_animals_in_milk,
        milch_animals_dry: payload.milch_animals_dry,
        services_count: 0,
        received_services: Vec::new(),
        search_tokens: Vec::new(),
        services,
        source_sheet: payload
            .source_sheet
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or(existing.source_sheet),
        remarks: payload
            .remarks
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        created_by: existing.created_by,
        created_at: existing.created_at,
        updated_at: Utc::now(),
    };
    updated.refresh_materialized_fields();

    col.replace_one(doc! { "_id": oid }, &updated).await?;
    Ok(Json(MemberRecordDto::from_doc(updated, &[])))
}

pub async fn delete_record(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(query): Query<SingleRecordQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let oid = ObjectId::parse_str(&id)
        .map_err(|_| AppError::BadRequest("Invalid record ID".to_string()))?;

    let (village_id, _) =
        find_record_across_scope(&state, &auth, oid, query.village_id.as_deref()).await?;
    let col = state.db.records_collection(&village_id);
    col.delete_one(doc! { "_id": oid }).await?;

    Ok(Json(serde_json::json!({ "deleted": true, "id": id })))
}

pub async fn bulk_delete_records(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<BulkDeleteRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let village_targets: Vec<(String, Arc<Vec<ObjectId>>)> = if let Some(batches) = payload.batches
    {
        if batches.is_empty() {
            return Err(AppError::BadRequest(
                "No valid record IDs provided".to_string(),
            ));
        }

        let all_village_ids = load_all_village_ids(&state).await?;
        let mut merged_order: Vec<String> = Vec::new();
        let mut merged_by_village: HashMap<String, (Vec<ObjectId>, HashSet<ObjectId>)> =
            HashMap::new();

        // Validate every requested village scope before running any database write.
        for batch in batches {
            let trimmed_village = batch.village_id.trim();
            if trimmed_village.is_empty() {
                return Err(AppError::BadRequest(
                    "Batch village_id is required".to_string(),
                ));
            }
            let resolved_villages =
                auth.resolve_scope_villages(Some(trimmed_village), &all_village_ids)?;
            let batch_oids: Vec<ObjectId> = batch
                .ids
                .iter()
                .filter_map(|s| ObjectId::parse_str(s).ok())
                .collect();

            for vid in resolved_villages {
                let entry = merged_by_village.entry(vid.clone()).or_insert_with(|| {
                    merged_order.push(vid);
                    (Vec::new(), HashSet::new())
                });
                for oid in &batch_oids {
                    if entry.1.insert(*oid) {
                        entry.0.push(*oid);
                    }
                }
            }
        }

        let targets: Vec<(String, Arc<Vec<ObjectId>>)> = merged_order
            .into_iter()
            .filter_map(|vid| {
                let (oids, _) = merged_by_village.remove(&vid)?;
                if oids.is_empty() {
                    None
                } else {
                    Some((vid, Arc::new(oids)))
                }
            })
            .collect();

        if targets.is_empty() {
            return Err(AppError::BadRequest(
                "No valid record IDs provided".to_string(),
            ));
        }

        targets
    } else {
        let oids: Vec<ObjectId> = payload
            .ids
            .iter()
            .filter_map(|s| ObjectId::parse_str(s).ok())
            .collect();

        if oids.is_empty() {
            return Err(AppError::BadRequest(
                "No valid record IDs provided".to_string(),
            ));
        }

        let all_village_ids = load_all_village_ids(&state).await?;
        let scoped_villages =
            auth.resolve_scope_villages(payload.village_id.as_deref(), &all_village_ids)?;
        let shared_oids = Arc::new(oids);
        scoped_villages
            .into_iter()
            .map(|vid| (vid, Arc::clone(&shared_oids)))
            .collect()
    };

    let society_filter: Option<String> = if auth.is_society_user() {
        Some(auth.society_id.clone().unwrap_or_default())
    } else {
        None
    };

    let deleted_counts: Vec<u64> = stream::iter(village_targets)
        .map(|(vid, oids)| {
            let db = state.db.clone();
            let society_filter = society_filter.clone();
            async move {
                let col = db.records_collection(&vid);
                let filter = if let Some(sid) = society_filter {
                    doc! {
                        "_id": { "$in": oids.as_slice() },
                        "village_id": &vid,
                        "society_id": sid,
                    }
                } else {
                    doc! {
                        "_id": { "$in": oids.as_slice() },
                        "village_id": &vid,
                    }
                };
                let res = col.delete_many(filter).await?;
                Ok::<u64, AppError>(res.deleted_count)
            }
        })
        .buffered(MULTI_VILLAGE_CONCURRENCY)
        .try_collect()
        .await?;

    let total_deleted: u64 = deleted_counts.into_iter().sum();

    Ok(Json(serde_json::json!({ "deleted_count": total_deleted })))
}

fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(v) => v.to_string(),
        Data::Float(v) => {
            if (v.fract()).abs() < f64::EPSILON {
                format!("{:.0}", v)
            } else {
                format!("{:.2}", v)
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_string()
            }
        }
        Data::Bool(b) => if *b { "Yes" } else { "No" }.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_string(),
        Data::Error(_) => String::new(),
    }
}

fn parse_service_cell(raw: &str) -> ServiceEntry {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ServiceEntry::default();
    }
    let lc = trimmed.to_lowercase();
    if matches!(
        lc.as_str(),
        "0" | "no" | "n" | "nil" | "none" | "na" | "n/a" | "false" | "-" | "--" | "not availed" | "no service"
    ) {
        return ServiceEntry::default();
    }
    if matches!(
        lc.as_str(),
        "yes" | "y" | "true" | "1" | "✓" | "✔" | "received" | "provided" | "availed" | "ok"
    ) {
        return ServiceEntry {
            received: true,
            detail: None,
        };
    }
    ServiceEntry {
        received: true,
        detail: Some(trimmed.to_string()),
    }
}

fn match_custom_scheme_by_header<'a>(
    header: &str,
    custom_schemes: &'a [CustomSchemeDoc],
) -> Option<&'a CustomSchemeDoc> {
    let norm = header.trim().to_lowercase();
    if norm.is_empty() {
        return None;
    }
    custom_schemes.iter().find(|cs| {
        norm == cs.key.to_lowercase()
            || norm == cs.code.to_lowercase()
            || norm == cs.label.to_lowercase()
            || (!cs.tamil_label.is_empty() && norm == cs.tamil_label.to_lowercase())
            || norm.contains(&cs.label.to_lowercase())
    })
}

fn find_matching_society<'a>(
    raw_val: &str,
    societies: &'a [MilkSocietyDoc],
) -> Option<&'a MilkSocietyDoc> {
    let q = raw_val.trim();
    if q.is_empty() {
        return None;
    }
    let q_lc = q.to_lowercase();
    societies.iter().find(|s| {
        s.society_id.eq_ignore_ascii_case(q)
            || s.code.eq_ignore_ascii_case(q)
            || s.name.eq_ignore_ascii_case(q)
            || (!s.tamil_name.is_empty() && s.tamil_name == q)
            || s.name.to_lowercase().contains(&q_lc)
    })
}

pub const IMPORT_PREVIEW_LIMIT: usize = 200;

struct ParsedSpreadsheet {
    sheets_detected: Vec<String>,
    matched_columns: Vec<MatchedColumnInfo>,
    rows: Vec<ImportRowCandidate>,
    skipped_rows: usize,
}

async fn fetch_next_sl_no(col_raw: &mongodb::Collection<Document>) -> Result<i64, AppError> {
    let max_sl_doc = col_raw
        .find_one(doc! {})
        .sort(doc! { "sl_no": -1 })
        .projection(doc! { "_id": 0, "sl_no": 1 })
        .await?;
    let max_sl = max_sl_doc
        .as_ref()
        .map(|d| bson_i64(d, "sl_no"))
        .unwrap_or(0);
    Ok(max_sl.max(0) + 1)
}

#[allow(clippy::too_many_arguments)]
fn parse_sheet_rows(
    sheet_name: &str,
    raw_rows: &[Vec<String>],
    societies: &[MilkSocietyDoc],
    default_society: &MilkSocietyDoc,
    custom_schemes: &[CustomSchemeDoc],
    matched_columns: &mut Vec<MatchedColumnInfo>,
    next_fallback_sl: &mut i64,
    skipped_rows: &mut usize,
) -> Vec<ImportRowCandidate> {
    if raw_rows.is_empty() {
        return Vec::new();
    }

    let scan_limit = raw_rows.len().min(12);
    let mut best_header_idx: Option<usize> = None;
    let mut best_score = 0_usize;

    for (idx, row) in raw_rows.iter().take(scan_limit).enumerate() {
        let mut hits = 0_usize;
        let mut used_keys = HashSet::new();
        for (col_idx, cell) in row.iter().enumerate() {
            if !cell.trim().is_empty() {
                if is_society_header(cell) {
                    if used_keys.insert("__society__".to_string()) {
                        hits += 1;
                    }
                } else if let Some(meta) = match_column_by_header(cell, col_idx + 1) {
                    if used_keys.insert(meta.key.to_string()) {
                        hits += 1;
                    }
                } else if let Some(cs) = match_custom_scheme_by_header(cell, custom_schemes)
                    && used_keys.insert(cs.key.clone())
                {
                    hits += 1;
                }
            }
        }
        if hits > best_score {
            best_score = hits;
            best_header_idx = Some(idx);
        }
    }

    let (header_row_idx, col_map, society_col_idx): (
        Option<usize>,
        BTreeMap<usize, String>,
        Option<usize>,
    ) = if best_score >= 3 {
        let h_idx = best_header_idx.unwrap();
        let header_row = &raw_rows[h_idx];
        let mut map = BTreeMap::new();
        let mut used = HashSet::new();
        let mut soc_idx = None;

        for (col_idx, cell) in header_row.iter().enumerate() {
            if is_society_header(cell) && soc_idx.is_none() {
                soc_idx = Some(col_idx);
                continue;
            }
            if let Some(meta) = match_column_by_header(cell, col_idx + 1) {
                if used.insert(meta.key.to_string()) {
                    map.insert(col_idx, meta.key.to_string());
                    matched_columns.push(MatchedColumnInfo {
                        sheet_name: sheet_name.to_string(),
                        source_header: if cell.trim().is_empty() {
                            format!("Column {}", col_idx + 1)
                        } else {
                            cell.trim().to_string()
                        },
                        source_col_index: col_idx + 1,
                        mapped_key: meta.key.to_string(),
                        mapped_label: meta.label.to_string(),
                        column_no: meta.column_no,
                    });
                }
            } else if let Some(cs) = match_custom_scheme_by_header(cell, custom_schemes)
                && used.insert(cs.key.clone())
            {
                map.insert(col_idx, cs.key.clone());
                matched_columns.push(MatchedColumnInfo {
                    sheet_name: sheet_name.to_string(),
                    source_header: cell.trim().to_string(),
                    source_col_index: col_idx + 1,
                    mapped_key: cs.key.clone(),
                    mapped_label: cs.label.clone(),
                    column_no: 31,
                });
            }
        }
        (Some(h_idx), map, soc_idx)
    } else {
        let mut map = BTreeMap::new();
        for col in all_columns() {
            map.insert((col.column_no - 1) as usize, col.key.to_string());
        }
        (None, map, None)
    };

    let data_start = header_row_idx.map(|i| i + 1).unwrap_or(0);
    let mut parsed = Vec::new();

    for (offset, row) in raw_rows.iter().skip(data_start).enumerate() {
        let row_num = data_start + offset + 1;
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }

        let mut sl_no: Option<i64> = None;
        let mut member_number = String::new();
        let mut member_name = String::new();
        let mut milk_qty = 0.0_f64;
        let mut in_milk = 0_u32;
        let mut dry = 0_u32;
        let mut svc_map = BTreeMap::new();
        let mut warnings = Vec::new();

        let matched_society = society_col_idx
            .and_then(|idx| row.get(idx))
            .and_then(|val| find_matching_society(val, societies))
            .unwrap_or(default_society);

        for (col_idx, key) in &col_map {
            let val = row.get(*col_idx).map(|s| s.trim()).unwrap_or("");
            match key.as_str() {
                "sl_no" => {
                    sl_no = val.parse::<f64>().ok().map(|v| v.round() as i64);
                }
                "member_number" => {
                    member_number = val.to_string();
                }
                "member_name" => {
                    member_name = val.to_string();
                }
                "milk_quantity_liters" => {
                    let clean = val.replace(',', "");
                    milk_qty = clean.parse::<f64>().unwrap_or(0.0).max(0.0);
                }
                "milch_animals_in_milk" => {
                    in_milk = val
                        .parse::<f64>()
                        .ok()
                        .map(|v| v.max(0.0).round() as u32)
                        .unwrap_or(0);
                }
                "milch_animals_dry" => {
                    dry = val
                        .parse::<f64>()
                        .ok()
                        .map(|v| v.max(0.0).round() as u32)
                        .unwrap_or(0);
                }
                service_key => {
                    let entry = parse_service_cell(val);
                    if entry.received {
                        svc_map.insert(service_key.to_string(), entry);
                    }
                }
            }
        }

        let name_lc = member_name.to_lowercase();
        let num_lc = member_number.to_lowercase();
        if name_lc == "total"
            || num_lc == "total"
            || (member_name.is_empty() && member_number.is_empty())
        {
            *skipped_rows += 1;
            continue;
        }

        if member_number.is_empty() {
            warnings.push("Missing Member Number; generated temporary ID".to_string());
            member_number = format!("IMP-{row_num:04}");
        }
        if member_name.is_empty() {
            warnings.push("Missing Member Name".to_string());
            member_name = format!("Member {member_number}");
        }

        let resolved_sl = sl_no.filter(|&v| v > 0).unwrap_or_else(|| {
            let cur = *next_fallback_sl;
            *next_fallback_sl += 1;
            cur
        });

        parsed.push(ImportRowCandidate {
            row_number: row_num,
            sheet_name: sheet_name.to_string(),
            society_id: Some(matched_society.society_id.clone()),
            society_name: Some(matched_society.name.clone()),
            sl_no: resolved_sl,
            member_number,
            member_name,
            milk_quantity_liters: (milk_qty * 100.0).round() / 100.0,
            milch_animals_in_milk: in_milk,
            milch_animals_dry: dry,
            services: svc_map,
            status: "new".to_string(),
            warnings,
        });
    }

    parsed
}

fn parse_spreadsheet_bytes(
    filename: &str,
    file_bytes: &[u8],
    societies: &[MilkSocietyDoc],
    default_society: &MilkSocietyDoc,
    custom_schemes: &[CustomSchemeDoc],
    initial_next_sl: i64,
) -> Result<ParsedSpreadsheet, AppError> {
    let mut next_sl = initial_next_sl;
    let mut sheets_detected = Vec::new();
    let mut matched_columns = Vec::new();
    let mut all_rows = Vec::new();
    let mut skipped_rows = 0_usize;

    let lower_name = filename.to_lowercase();
    if lower_name.ends_with(".csv") {
        let sheet_name = filename.to_string();
        sheets_detected.push(sheet_name.clone());
        let mut rdr = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_reader(Cursor::new(file_bytes));

        let mut matrix = Vec::new();
        for record in rdr.records() {
            let rec = record.map_err(|e| AppError::BadRequest(format!("CSV parse error: {e}")))?;
            matrix.push(rec.iter().map(|s| s.trim().to_string()).collect());
        }

        all_rows.extend(parse_sheet_rows(
            &sheet_name,
            &matrix,
            societies,
            default_society,
            custom_schemes,
            &mut matched_columns,
            &mut next_sl,
            &mut skipped_rows,
        ));
    } else {
        let mut workbook = open_workbook_auto_from_rs(Cursor::new(file_bytes))
            .map_err(|e| AppError::BadRequest(format!("Could not read spreadsheet: {e}")))?;

        let sheet_names = workbook.sheet_names().to_owned();
        for sheet_name in sheet_names {
            if let Ok(range) = workbook.worksheet_range(&sheet_name) {
                sheets_detected.push(sheet_name.clone());
                let matrix: Vec<Vec<String>> = range
                    .rows()
                    .map(|row| row.iter().map(cell_to_string).collect())
                    .collect();

                let label = format!("{filename} · {sheet_name}");
                all_rows.extend(parse_sheet_rows(
                    &label,
                    &matrix,
                    societies,
                    default_society,
                    custom_schemes,
                    &mut matched_columns,
                    &mut next_sl,
                    &mut skipped_rows,
                ));
            }
        }
    }

    Ok(ParsedSpreadsheet {
        sheets_detected,
        matched_columns,
        rows: all_rows,
        skipped_rows,
    })
}

pub async fn import_preview(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<ImportPreviewQuery>,
    mut multipart: Multipart,
) -> Result<Json<ImportPreviewResponse>, AppError> {
    let all_village_ids = load_all_village_ids(&state).await?;
    let target_village =
        auth.resolve_target_village(query.village_id.as_deref(), &all_village_ids)?;
    let (societies, custom_schemes) = tokio::try_join!(
        load_societies_for_villages(&state, std::slice::from_ref(&target_village)),
        load_custom_schemes(&state),
    )?;
    let default_society =
        resolve_society_from_list(&societies, &target_village, query.society_id.as_deref(), &auth)?;

    let mut filename = String::new();
    let mut file_bytes = Vec::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid multipart upload: {e}")))?
    {
        if field.name() == Some("file") {
            filename = field.file_name().unwrap_or("upload.xlsx").to_string();
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Failed reading uploaded file: {e}")))?;
            file_bytes = bytes.to_vec();
            break;
        }
    }

    if file_bytes.is_empty() {
        return Err(AppError::BadRequest(
            "Please attach an .xlsx, .xls, .ods, or .csv file".to_string(),
        ));
    }

    let col_raw = state
        .db
        .database
        .collection::<Document>(&format!("records_{target_village}"));
    let next_sl = fetch_next_sl_no(&col_raw).await?;

    let parse_filename = filename.clone();
    let parsed = state
        .run_heavy_blocking("import_preview", move || {
            parse_spreadsheet_bytes(
                &parse_filename,
                &file_bytes,
                &societies,
                &default_society,
                &custom_schemes,
                next_sl,
            )
        })
        .await?;

    let candidate_numbers: Vec<String> = parsed
        .rows
        .iter()
        .map(|r| r.member_number.clone())
        .collect::<HashSet<String>>()
        .into_iter()
        .collect();

    let mut existing_member_numbers: HashSet<String> = HashSet::new();
    for chunk in candidate_numbers.chunks(IMPORT_PREVIEW_IN_CHUNK_SIZE) {
        let mut cursor = col_raw
            .find(doc! { "member_number": { "$in": chunk } })
            .projection(doc! { "_id": 0, "member_number": 1 })
            .await?;
        while let Some(doc) = cursor.try_next().await? {
            if let Ok(mn) = doc.get_str("member_number") {
                existing_member_numbers.insert(mn.to_string());
            }
        }
    }

    let total_rows = parsed.rows.len();
    let existing_count = parsed
        .rows
        .iter()
        .filter(|r| existing_member_numbers.contains(&r.member_number))
        .count();
    let new_count = total_rows - existing_count;

    let mut preview_rows = parsed.rows;
    preview_rows.truncate(IMPORT_PREVIEW_LIMIT);
    for row in &mut preview_rows {
        if existing_member_numbers.contains(&row.member_number) {
            row.status = "existing".to_string();
        }
    }

    Ok(Json(ImportPreviewResponse {
        filename,
        sheets_detected: parsed.sheets_detected,
        matched_columns: parsed.matched_columns,
        rows: preview_rows,
        total_rows,
        preview_limit: IMPORT_PREVIEW_LIMIT,
        new_count,
        existing_count,
        skipped_rows: parsed.skipped_rows,
    }))
}

struct ValidatedImportRow {
    row: ImportRowCandidate,
    member_number: String,
    member_name: String,
}

enum ExistingImportMembers {
    Upsert(HashMap<String, MemberRecordDoc>),
    Skip(HashSet<String>),
}

enum StagedImportRecord {
    ExistingSkipped,
    ExistingUnchanged(MemberRecordDoc),
    Replace(MemberRecordDoc),
    Insert(MemberRecordDoc),
}

struct StagedImportPlan {
    to_insert: Vec<MemberRecordDoc>,
    to_replace: Vec<MemberRecordDoc>,
    inserted: usize,
    updated: usize,
    skipped: usize,
}

fn validate_import_rows(
    rows: Vec<ImportRowCandidate>,
) -> (Vec<ValidatedImportRow>, Vec<String>, usize) {
    let mut valid_rows = Vec::with_capacity(rows.len());
    let mut seen_numbers = HashSet::with_capacity(rows.len());
    let mut distinct_numbers = Vec::new();
    let mut invalid_skipped = 0_usize;

    for row in rows {
        let member_number = row.member_number.trim().to_string();
        let member_name = row.member_name.trim().to_string();
        if member_number.is_empty()
            || member_name.is_empty()
            || row.sl_no < 1
            || !row.milk_quantity_liters.is_finite()
            || row.milk_quantity_liters < 0.0
        {
            invalid_skipped += 1;
            continue;
        }
        if seen_numbers.insert(member_number.clone()) {
            distinct_numbers.push(member_number.clone());
        }
        valid_rows.push(ValidatedImportRow {
            row,
            member_number,
            member_name,
        });
    }

    (valid_rows, distinct_numbers, invalid_skipped)
}

#[allow(clippy::too_many_arguments)]
fn stage_import_commit_rows(
    valid_rows: Vec<ValidatedImportRow>,
    existing_members: ExistingImportMembers,
    auth: &AuthUser,
    target_village: &str,
    societies: &[MilkSocietyDoc],
    default_society: &MilkSocietyDoc,
    now: chrono::DateTime<Utc>,
    initial_skipped: usize,
) -> StagedImportPlan {
    let (upsert_existing, mut staged): (bool, HashMap<String, StagedImportRecord>) =
        match existing_members {
            ExistingImportMembers::Upsert(existing_by_member) => (
                true,
                existing_by_member
                    .into_iter()
                    .map(|(k, v)| (k, StagedImportRecord::ExistingUnchanged(v)))
                    .collect(),
            ),
            ExistingImportMembers::Skip(existing_numbers) => (
                false,
                existing_numbers
                    .into_iter()
                    .map(|k| (k, StagedImportRecord::ExistingSkipped))
                    .collect(),
            ),
        };

    let mut inserted = 0_usize;
    let mut updated = 0_usize;
    let mut skipped = initial_skipped;

    for ValidatedImportRow {
        row,
        member_number,
        member_name,
    } in valid_rows
    {
        let resolved_soc = if auth.is_society_user() {
            default_society
        } else {
            row.society_id
                .as_deref()
                .and_then(|id| societies.iter().find(|s| s.society_id == id))
                .unwrap_or(default_society)
        };

        if let Some(entry) = staged.get_mut(&member_number) {
            if !upsert_existing {
                skipped += 1;
                continue;
            }
            let prev = match entry {
                StagedImportRecord::ExistingUnchanged(doc)
                | StagedImportRecord::Replace(doc)
                | StagedImportRecord::Insert(doc) => doc,
                StagedImportRecord::ExistingSkipped => {
                    skipped += 1;
                    continue;
                }
            };
            if auth.is_society_user()
                && auth.society_id.as_deref() != Some(prev.society_id.as_str())
            {
                skipped += 1;
                continue;
            }

            let services = normalize_services_sparse(Some(row.services));
            let mut updated_doc = MemberRecordDoc {
                id: prev.id,
                village_id: prev.village_id.clone(),
                society_id: resolved_soc.society_id.clone(),
                society_name: resolved_soc.name.clone(),
                society_code: resolved_soc.code.clone(),
                sl_no: row.sl_no,
                member_number,
                member_name,
                milk_quantity_liters: (row.milk_quantity_liters * 100.0).round() / 100.0,
                milch_animals_in_milk: row.milch_animals_in_milk,
                milch_animals_dry: row.milch_animals_dry,
                services_count: 0,
                received_services: Vec::new(),
                search_tokens: Vec::new(),
                services,
                source_sheet: row.sheet_name,
                remarks: prev.remarks.clone(),
                created_by: prev.created_by.clone(),
                created_at: prev.created_at,
                updated_at: now,
            };
            updated_doc.refresh_materialized_fields();
            match entry {
                StagedImportRecord::Insert(doc) => *doc = updated_doc,
                StagedImportRecord::ExistingUnchanged(_)
                | StagedImportRecord::Replace(_)
                | StagedImportRecord::ExistingSkipped => {
                    *entry = StagedImportRecord::Replace(updated_doc);
                }
            }
            updated += 1;
        } else {
            let services = normalize_services_sparse(Some(row.services));
            let mut new_doc = MemberRecordDoc {
                id: ObjectId::new(),
                village_id: target_village.to_string(),
                society_id: resolved_soc.society_id.clone(),
                society_name: resolved_soc.name.clone(),
                society_code: resolved_soc.code.clone(),
                sl_no: row.sl_no,
                member_number: member_number.clone(),
                member_name,
                milk_quantity_liters: (row.milk_quantity_liters * 100.0).round() / 100.0,
                milch_animals_in_milk: row.milch_animals_in_milk,
                milch_animals_dry: row.milch_animals_dry,
                services_count: 0,
                received_services: Vec::new(),
                search_tokens: Vec::new(),
                services,
                source_sheet: row.sheet_name,
                remarks: None,
                created_by: auth.username.clone(),
                created_at: now,
                updated_at: now,
            };
            new_doc.refresh_materialized_fields();
            staged.insert(member_number, StagedImportRecord::Insert(new_doc));
            inserted += 1;
        }
    }

    let mut to_insert = Vec::new();
    let mut to_replace = Vec::new();
    for entry in staged.into_values() {
        match entry {
            StagedImportRecord::Insert(doc) => to_insert.push(doc),
            StagedImportRecord::Replace(doc) => to_replace.push(doc),
            StagedImportRecord::ExistingUnchanged(_) | StagedImportRecord::ExistingSkipped => {}
        }
    }

    StagedImportPlan {
        to_insert,
        to_replace,
        inserted,
        updated,
        skipped,
    }
}

fn build_replace_update_command(
    collection_name: &str,
    docs: &[MemberRecordDoc],
) -> Result<Document, AppError> {
    let mut updates = Vec::with_capacity(docs.len());
    for updated_doc in docs {
        let serialized_doc = mongodb::bson::to_document(updated_doc).map_err(|e| {
            AppError::Internal(format!(
                "Failed to serialize replacement record for member '{}': {e}",
                updated_doc.member_number
            ))
        })?;
        updates.push(doc! {
            "q": { "_id": updated_doc.id },
            "u": serialized_doc,
            "upsert": false,
            "multi": false,
        });
    }
    Ok(doc! {
        "update": collection_name,
        "updates": updates,
        "ordered": false,
    })
}

fn check_update_command_response(
    response: &Document,
    collection_name: &str,
) -> Result<(), AppError> {
    if let Ok(write_errors) = response.get_array("writeErrors")
        && !write_errors.is_empty()
    {
        return Err(AppError::Internal(format!(
            "Batched update on '{collection_name}' reported {} write error(s): {write_errors:?}",
            write_errors.len()
        )));
    }
    if let Some(write_concern_error) = response.get("writeConcernError") {
        let is_empty = matches!(write_concern_error, Bson::Null)
            || matches!(write_concern_error, Bson::Document(d) if d.is_empty());
        if !is_empty {
            return Err(AppError::Internal(format!(
                "Batched update on '{collection_name}' reported writeConcernError: {write_concern_error:?}"
            )));
        }
    }
    Ok(())
}

pub async fn import_commit(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> Result<Json<ImportCommitResponse>, AppError> {
    let mut filename = String::new();
    let mut file_bytes = Vec::new();
    let mut mode = "upsert".to_string();
    let mut village_id: Option<String> = None;
    let mut default_society_id: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid multipart upload: {e}")))?
    {
        match field.name() {
            Some("file") => {
                filename = field.file_name().unwrap_or("upload.xlsx").to_string();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("Failed reading uploaded file: {e}")))?;
                file_bytes = bytes.to_vec();
            }
            Some("mode") => {
                let text = field
                    .text()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("Invalid mode field: {e}")))?;
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    mode = trimmed.to_string();
                }
            }
            Some("village_id") => {
                let text = field
                    .text()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("Invalid village_id field: {e}")))?;
                let trimmed = text.trim();
                if !trimmed.is_empty() && trimmed != "all" {
                    village_id = Some(trimmed.to_string());
                }
            }
            Some("default_society_id") => {
                let text = field.text().await.map_err(|e| {
                    AppError::BadRequest(format!("Invalid default_society_id field: {e}"))
                })?;
                let trimmed = text.trim();
                if !trimmed.is_empty() && trimmed != "all" {
                    default_society_id = Some(trimmed.to_string());
                }
            }
            _ => {}
        }
    }

    if file_bytes.is_empty() {
        return Err(AppError::BadRequest(
            "Please attach an .xlsx, .xls, .ods, or .csv file".to_string(),
        ));
    }

    let all_village_ids = load_all_village_ids(&state).await?;
    let target_village =
        auth.resolve_target_village(village_id.as_deref(), &all_village_ids)?;
    let (societies, custom_schemes) = tokio::try_join!(
        load_societies_for_villages(&state, std::slice::from_ref(&target_village)),
        load_custom_schemes(&state),
    )?;
    let default_society = resolve_society_from_list(
        &societies,
        &target_village,
        default_society_id.as_deref(),
        &auth,
    )?;

    let col_raw = state
        .db
        .database
        .collection::<Document>(&format!("records_{target_village}"));
    let next_sl = fetch_next_sl_no(&col_raw).await?;

    let parse_societies = societies.clone();
    let parse_default_society = default_society.clone();
    let parsed = state
        .run_heavy_blocking("import_commit", move || {
            parse_spreadsheet_bytes(
                &filename,
                &file_bytes,
                &parse_societies,
                &parse_default_society,
                &custom_schemes,
                next_sl,
            )
        })
        .await?;

    let col = state.db.records_collection(&target_village);
    let upsert_existing = mode == "upsert";
    let now = Utc::now();

    let (valid_rows, distinct_member_numbers, invalid_skipped) = validate_import_rows(parsed.rows);

    let existing_members = if upsert_existing {
        let mut existing_by_member: HashMap<String, MemberRecordDoc> = HashMap::new();
        for chunk in distinct_member_numbers.chunks(IMPORT_COMMIT_LOOKUP_CHUNK_SIZE) {
            let mut cursor = col
                .find(doc! { "member_number": { "$in": chunk } })
                .projection(record_read_projection())
                .await?;
            while let Some(existing_doc) = cursor.try_next().await? {
                existing_by_member.insert(existing_doc.member_number.clone(), existing_doc);
            }
        }
        ExistingImportMembers::Upsert(existing_by_member)
    } else {
        let mut existing_numbers: HashSet<String> = HashSet::new();
        for chunk in distinct_member_numbers.chunks(IMPORT_COMMIT_LOOKUP_CHUNK_SIZE) {
            let mut cursor = col_raw
                .find(doc! { "member_number": { "$in": chunk } })
                .projection(member_number_existence_projection())
                .await?;
            while let Some(doc) = cursor.try_next().await? {
                if let Ok(mn) = doc.get_str("member_number") {
                    existing_numbers.insert(mn.to_string());
                }
            }
        }
        ExistingImportMembers::Skip(existing_numbers)
    };

    let plan = stage_import_commit_rows(
        valid_rows,
        existing_members,
        &auth,
        &target_village,
        &societies,
        &default_society,
        now,
        invalid_skipped,
    );

    for chunk in plan.to_insert.chunks(IMPORT_COMMIT_INSERT_BATCH_SIZE) {
        col.insert_many(chunk).await?;
    }

    for chunk in plan.to_replace.chunks(IMPORT_COMMIT_REPLACE_BATCH_SIZE) {
        let cmd = build_replace_update_command(col.name(), chunk)?;
        let resp = state.db.database.run_command(cmd).await?;
        check_update_command_response(&resp, col.name())?;
    }

    Ok(Json(ImportCommitResponse {
        inserted: plan.inserted,
        updated: plan.updated,
        skipped: plan.skipped,
    }))
}

async fn load_records_for_export(
    state: &AppState,
    auth: &AuthUser,
    query: &ExportQuery,
    custom_schemes: &[CustomSchemeDoc],
) -> Result<(Vec<MemberRecordDto>, String), AppError> {
    let all_village_ids = load_all_village_ids(state).await?;
    let mut scoped_villages =
        auth.resolve_scope_villages(query.village_id.as_deref(), &all_village_ids)?;
    let society_filter = auth.resolve_society_filter(query.society_id.as_deref())?;

    let scope_slug = if let Some(soc) = society_filter {
        soc.to_string()
    } else if scoped_villages.len() == 1 {
        scoped_villages[0].clone()
    } else {
        "madurai-union".to_string()
    };

    if scoped_villages.is_empty() {
        return Ok((Vec::new(), scope_slug));
    }

    let ids_filter = if let Some(ref ids_raw) = query.ids {
        let tokens: Vec<&str> = ids_raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if tokens.is_empty() {
            None
        } else {
            let parsed_oids: Vec<ObjectId> = tokens
                .into_iter()
                .filter_map(|token| ObjectId::parse_str(token).ok())
                .collect();
            if parsed_oids.is_empty() {
                return Ok((Vec::new(), scope_slug));
            }
            Some(doc! { "_id": { "$in": parsed_oids } })
        }
    } else {
        None
    };

    let base_filter = build_record_filter_doc(
        custom_schemes,
        society_filter,
        query.tab.as_deref(),
        query.service.as_deref(),
        query.category.as_deref(),
        query.source_sheet.as_deref(),
        query.search.as_deref(),
    );

    let filter = match ids_filter {
        None => base_filter,
        Some(id_doc) if base_filter.is_empty() => id_doc,
        Some(id_doc) => doc! { "$and": [base_filter, id_doc] },
    };

    scoped_villages.sort();

    let village_chunks: Vec<Vec<MemberRecordDto>> = stream::iter(scoped_villages)
        .map(|vid| {
            let db = state.db.clone();
            let filter_doc = filter.clone();
            async move {
                let col = db.records_collection(&vid);
                let mut cursor = col
                    .find(filter_doc)
                    .sort(doc! { "sl_no": 1 })
                    .projection(record_read_projection())
                    .await?;
                let mut chunk = Vec::new();
                while let Some(doc) = cursor.try_next().await? {
                    chunk.push(MemberRecordDto::from_doc(doc, custom_schemes));
                }
                Ok::<Vec<MemberRecordDto>, AppError>(chunk)
            }
        })
        .buffered(MULTI_VILLAGE_CONCURRENCY)
        .try_collect()
        .await?;

    let records: Vec<MemberRecordDto> = village_chunks.into_iter().flatten().collect();

    Ok((records, scope_slug))
}

fn build_records_csv(
    records: &[MemberRecordDto],
    custom_schemes: &[CustomSchemeDoc],
) -> Result<Vec<u8>, AppError> {
    let active_custom: Vec<&CustomSchemeDoc> = custom_schemes.iter().filter(|c| c.active).collect();

    let mut wtr = csv::Writer::from_writer(Vec::new());
    let mut headers: Vec<String> = Vec::with_capacity(35 + active_custom.len());
    for col in CORE_COLUMNS {
        headers.push(format!("{}. {} ({})", col.column_no, col.label, col.tamil_label));
    }
    headers.push("Milk Society".to_string());
    headers.push("Society Code".to_string());
    for col in SERVICE_COLUMNS {
        headers.push(format!("{}. {}", col.column_no, col.label));
    }
    for cs in &active_custom {
        headers.push(format!("{}. {}", cs.code, cs.label));
    }
    headers.push("Source Sheet".to_string());
    headers.push("Remarks".to_string());

    wtr.write_record(&headers)
        .map_err(|e| AppError::Internal(format!("CSV header write failed: {e}")))?;

    for r in records {
        let mut row: Vec<String> = Vec::with_capacity(headers.len());
        row.push(r.sl_no.to_string());
        row.push(sanitize_spreadsheet_text(&r.member_number));
        row.push(sanitize_spreadsheet_text(&r.member_name));
        row.push(format!("{:.2}", r.milk_quantity_liters));
        row.push(r.milch_animals_in_milk.to_string());
        row.push(r.milch_animals_dry.to_string());
        row.push(sanitize_spreadsheet_text(&r.society_name));
        row.push(sanitize_spreadsheet_text(&r.society_code));
        for col in SERVICE_COLUMNS {
            let cell = match r.services.get(col.key) {
                Some(entry) if entry.received => sanitize_spreadsheet_text(
                    entry.detail.as_deref().unwrap_or("Yes"),
                ),
                _ => String::new(),
            };
            row.push(cell);
        }
        for cs in &active_custom {
            let cell = match r.services.get(&cs.key) {
                Some(entry) if entry.received => sanitize_spreadsheet_text(
                    entry.detail.as_deref().unwrap_or("Yes"),
                ),
                _ => String::new(),
            };
            row.push(cell);
        }
        row.push(sanitize_spreadsheet_text(&r.source_sheet));
        row.push(sanitize_spreadsheet_text(r.remarks.as_deref().unwrap_or("")));

        wtr.write_record(&row)
            .map_err(|e| AppError::Internal(format!("CSV row write failed: {e}")))?;
    }

    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    let inner = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(format!("CSV flush failed: {e}")))?;
    bytes.extend(inner);
    Ok(bytes)
}

pub async fn export_csv(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<ExportQuery>,
) -> Result<impl IntoResponse, AppError> {
    let custom_schemes = load_custom_schemes(&state).await?;
    let (records, scope_slug) =
        load_records_for_export(&state, &auth, &query, &custom_schemes).await?;

    let bytes = state
        .run_heavy_blocking("export_csv", move || {
            build_records_csv(&records, &custom_schemes)
        })
        .await?;

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/csv; charset=utf-8"));
    let disp = format!("attachment; filename=\"aavin-membadu-{scope_slug}.csv\"");
    resp_headers.insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_str(&disp).unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );

    Ok((resp_headers, bytes))
}

fn build_records_xlsx(
    scope_slug: &str,
    records: &[MemberRecordDto],
    custom_schemes: &[CustomSchemeDoc],
) -> Result<Vec<u8>, AppError> {
    let active_custom: Vec<&CustomSchemeDoc> = custom_schemes.iter().filter(|c| c.active).collect();

    let mut workbook = Workbook::new();
    let title_fmt = Format::new()
        .set_bold()
        .set_font_size(13)
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x278ECD));

    let header_fmt = Format::new()
        .set_bold()
        .set_font_size(10)
        .set_background_color(Color::RGB(0xE8F4FC))
        .set_border(rust_xlsxwriter::FormatBorder::Thin);

    let num_fmt = Format::new().set_num_format("#,##0.00");

    let ws = workbook.add_worksheet();
    let sheet_title = if scope_slug.len() > 28 {
        &scope_slug[..28]
    } else {
        scope_slug
    };
    ws.set_name(sheet_title)
        .map_err(|e| AppError::Internal(format!("Excel worksheet naming failed: {e}")))?;

    let last_col = (33 + active_custom.len()) as u16;
    ws.merge_range(
        0,
        0,
        0,
        last_col,
        &format!(
            "Aavin Madurai – Membadu Database | Scope: {scope_slug} | 30-Parameter + Custom Schemes Register"
        ),
        &title_fmt,
    )
    .map_err(|e| AppError::Internal(format!("Excel title failed: {e}")))?;

    let mut col_idx = 0_u16;
    for col in CORE_COLUMNS {
        ws.write_string_with_format(
            1,
            col_idx,
            format!("{}. {}\n{}", col.column_no, col.label, col.tamil_label),
            &header_fmt,
        )
        .map_err(|e| AppError::Internal(e.to_string()))?;
        col_idx += 1;
    }
    ws.write_string_with_format(1, col_idx, "Milk Society\nபால் சங்கம்", &header_fmt)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    col_idx += 1;
    ws.write_string_with_format(1, col_idx, "Society Code", &header_fmt)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    col_idx += 1;

    for col in SERVICE_COLUMNS {
        ws.write_string_with_format(
            1,
            col_idx,
            format!("{}. {}", col.column_no, col.label),
            &header_fmt,
        )
        .map_err(|e| AppError::Internal(e.to_string()))?;
        col_idx += 1;
    }
    for cs in &active_custom {
        ws.write_string_with_format(
            1,
            col_idx,
            format!("{}. {}", cs.code, cs.label),
            &header_fmt,
        )
        .map_err(|e| AppError::Internal(e.to_string()))?;
        col_idx += 1;
    }
    ws.write_string_with_format(1, col_idx, "Source Sheet", &header_fmt)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    ws.write_string_with_format(1, col_idx + 1, "Remarks", &header_fmt)
        .map_err(|e| AppError::Internal(e.to_string()))?;

    for (r_idx, r) in records.iter().enumerate() {
        let row = (r_idx + 2) as u32;
        ws.write_number(row, 0, r.sl_no as f64)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        ws.write_string(row, 1, sanitize_spreadsheet_text(&r.member_number))
            .map_err(|e| AppError::Internal(e.to_string()))?;
        ws.write_string(row, 2, sanitize_spreadsheet_text(&r.member_name))
            .map_err(|e| AppError::Internal(e.to_string()))?;
        ws.write_number_with_format(row, 3, r.milk_quantity_liters, &num_fmt)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        ws.write_number(row, 4, r.milch_animals_in_milk as f64)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        ws.write_number(row, 5, r.milch_animals_dry as f64)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        ws.write_string(row, 6, sanitize_spreadsheet_text(&r.society_name))
            .map_err(|e| AppError::Internal(e.to_string()))?;
        ws.write_string(row, 7, sanitize_spreadsheet_text(&r.society_code))
            .map_err(|e| AppError::Internal(e.to_string()))?;

        let mut c = 8_u16;
        for col in SERVICE_COLUMNS {
            if let Some(entry) = r.services.get(col.key)
                && entry.received
            {
                let val = sanitize_spreadsheet_text(entry.detail.as_deref().unwrap_or("Yes"));
                ws.write_string(row, c, val)
                    .map_err(|e| AppError::Internal(e.to_string()))?;
            }
            c += 1;
        }
        for cs in &active_custom {
            if let Some(entry) = r.services.get(&cs.key)
                && entry.received
            {
                let val = sanitize_spreadsheet_text(entry.detail.as_deref().unwrap_or("Yes"));
                ws.write_string(row, c, val)
                    .map_err(|e| AppError::Internal(e.to_string()))?;
            }
            c += 1;
        }

        ws.write_string(row, c, sanitize_spreadsheet_text(&r.source_sheet))
            .map_err(|e| AppError::Internal(e.to_string()))?;
        if let Some(ref rem) = r.remarks {
            ws.write_string(row, c + 1, sanitize_spreadsheet_text(rem))
                .map_err(|e| AppError::Internal(e.to_string()))?;
        }
    }

    let _ = ws.set_freeze_panes(2, 3);
    ws.autofit();

    workbook
        .save_to_buffer()
        .map_err(|e| AppError::Internal(format!("Excel generation failed: {e}")))
}

pub async fn export_xlsx(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<ExportQuery>,
) -> Result<impl IntoResponse, AppError> {
    let custom_schemes = load_custom_schemes(&state).await?;

    let (records, scope_slug) = if query.template.unwrap_or(false) {
        (Vec::new(), auth.village_id.clone())
    } else {
        load_records_for_export(&state, &auth, &query, &custom_schemes).await?
    };

    let xlsx_scope_slug = scope_slug.clone();
    let bytes = state
        .run_heavy_blocking("export_xlsx", move || {
            build_records_xlsx(&xlsx_scope_slug, &records, &custom_schemes)
        })
        .await?;

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static(
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
    );
    let disp = format!("attachment; filename=\"aavin-membadu-{scope_slug}.xlsx\"");
    resp_headers.insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_str(&disp).unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );

    Ok((resp_headers, bytes))
}

pub async fn export_pdf(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<ExportQuery>,
) -> Result<impl IntoResponse, AppError> {
    let custom_schemes = load_custom_schemes(&state).await?;
    let (records, scope_slug) =
        load_records_for_export(&state, &auth, &query, &custom_schemes).await?;

    let scope_title = if auth.is_admin() && query.village_id.as_deref().unwrap_or("all") == "all" {
        "Madurai Union (All Villages & Societies)".to_string()
    } else {
        scope_slug.clone()
    };

    let generated_by = auth.username;
    let bytes = state
        .run_heavy_blocking("export_pdf", move || {
            Ok(build_records_pdf(
                &scope_title,
                &generated_by,
                &records,
                &custom_schemes,
            ))
        })
        .await?;

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/pdf"));
    let disp = format!("attachment; filename=\"aavin-membadu-{scope_slug}.pdf\"");
    resp_headers.insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_str(&disp).unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );

    Ok((resp_headers, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::count_received_services;

    #[test]
    fn service_cell_parsing_handles_booleans_and_details() {
        assert!(!parse_service_cell("").received);
        assert!(!parse_service_cell("No").received);
        assert!(!parse_service_cell("-").received);
        assert!(!parse_service_cell("0").received);

        let yes_entry = parse_service_cell("Yes");
        assert!(yes_entry.received);
        assert_eq!(yes_entry.detail, None);

        let val_entry = parse_service_cell("₹75,000");
        assert!(val_entry.received);
        assert_eq!(val_entry.detail.as_deref(), Some("₹75,000"));
    }

    #[test]
    fn spreadsheet_sanitization_neutralizes_formula_prefixes() {
        assert_eq!(sanitize_spreadsheet_text("=SUM(A1)"), "'=SUM(A1)");
        assert_eq!(sanitize_spreadsheet_text("+cmd"), "'+cmd");
        assert_eq!(sanitize_spreadsheet_text("-1+1"), "'-1+1");
        assert_eq!(sanitize_spreadsheet_text("@evil"), "'@evil");
        assert_eq!(sanitize_spreadsheet_text("M. Karuppasamy"), "M. Karuppasamy");
    }

    #[test]
    fn escape_regex_neutralizes_all_metacharacters() {
        let raw = r"a.b+c*d?e(f)g|h[i]j{k}l^m$n\o";
        let escaped = escape_regex(raw);
        assert_eq!(escaped, r"a\.b\+c\*d\?e\(f\)g\|h\[i\]j\{k\}l\^m\$n\\o");
        assert_eq!(escape_regex("Karuppasamy 123"), "Karuppasamy 123");
    }

    #[test]
    fn build_record_filter_doc_handles_empty_and_compound_filters() {
        let empty = build_record_filter_doc(&[], None, Some("all"), Some("all"), Some("all"), Some("all"), Some("   "));
        assert!(empty.is_empty());

        let single = build_record_filter_doc(&[], Some("soc-1"), None, None, None, None, None);
        assert_eq!(single, doc! { "society_id": "soc-1" });

        let compound = build_record_filter_doc(
            &[],
            Some("soc-1"),
            Some("high_yield"),
            None,
            None,
            Some("Sheet1"),
            Some("a+b"),
        );
        assert!(compound.contains_key("$and"));
    }

    #[test]
    fn records_query_include_summary_deserializes_and_defaults_to_true() {
        let omitted: RecordsQuery =
            axum::extract::Query::<RecordsQuery>::try_from_uri(&"/api/records?page=2".parse().unwrap())
                .unwrap()
                .0;
        assert_eq!(omitted.include_summary, None);
        assert!(omitted.include_summary.unwrap_or(true));

        let explicit_true: RecordsQuery = axum::extract::Query::<RecordsQuery>::try_from_uri(
            &"/api/records?include_summary=true".parse().unwrap(),
        )
        .unwrap()
        .0;
        assert_eq!(explicit_true.include_summary, Some(true));

        let explicit_false: RecordsQuery = axum::extract::Query::<RecordsQuery>::try_from_uri(
            &"/api/records?include_summary=false".parse().unwrap(),
        )
        .unwrap()
        .0;
        assert_eq!(explicit_false.include_summary, Some(false));
    }

    #[test]
    fn records_list_response_omits_summary_key_when_none() {
        let pagination = PaginationMeta {
            page: 1,
            limit: 25,
            total_items: 0,
            total_pages: 0,
            has_prev: false,
            has_next: false,
        };

        let without_summary = RecordsListResponse {
            records: Vec::new(),
            summary: None,
            pagination: pagination.clone(),
        };
        let val_without = serde_json::to_value(&without_summary).unwrap();
        assert!(val_without.get("summary").is_none());
        assert!(val_without.get("records").is_some());
        assert!(val_without.get("pagination").is_some());

        let with_summary = RecordsListResponse {
            records: Vec::new(),
            summary: Some(finalize_summary(Vec::new(), &[])),
            pagination,
        };
        let val_with = serde_json::to_value(&with_summary).unwrap();
        assert!(val_with.get("summary").is_some());
    }

    fn test_society() -> MilkSocietyDoc {
        MilkSocietyDoc {
            id: ObjectId::new(),
            society_id: "thm-soc-01".to_string(),
            code: "THM-SOC-01".to_string(),
            name: "Thirumanagalam Main Society".to_string(),
            tamil_name: "திருமங்கலம்".to_string(),
            village_id: "thirumanagalam".to_string(),
            village_name: "Thirumanagalam".to_string(),
            bmc_code: "BMC-THM".to_string(),
            union_code: "MDMPU".to_string(),
            district_code: "MDU".to_string(),
            active: true,
            created_by: "admin".to_string(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn parse_spreadsheet_bytes_omits_false_services_and_normalizes_identically() {
        let society = test_society();
        let custom_scheme = CustomSchemeDoc {
            id: ObjectId::new(),
            key: "custom_calf_nutrition".to_string(),
            code: "CS-01".to_string(),
            label: "Calf Nutrition Kit".to_string(),
            tamil_label: String::new(),
            category: "Other / Custom".to_string(),
            description: String::new(),
            effective_from: "2026-01-01".to_string(),
            active: true,
            created_by: "admin".to_string(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        let csv_data = "\
Sl. No.,Member Number,Member Name,Quantity of Milk Poured (Ltrs),In Milk,Dry,KCC Loan,Milk Testing,Calf Nutrition Kit\n\
1,M-001,Selvi,25.5,2,1,Yes - Rs 50000,No,Yes\n\
2,M-002,Murugan,12.0,1,0,No,0,\n";

        let parsed = parse_spreadsheet_bytes(
            "sparse_test.csv",
            csv_data.as_bytes(),
            std::slice::from_ref(&society),
            &society,
            std::slice::from_ref(&custom_scheme),
            1,
        )
        .expect("parse csv");

        assert_eq!(parsed.rows.len(), 2);

        // Row 0 should only contain received=true keys: kcc_loan and custom_calf_nutrition
        let row0 = &parsed.rows[0];
        assert_eq!(row0.services.len(), 2);
        assert!(row0.services.values().all(|e| e.received));
        assert_eq!(
            row0.services.get("kcc_loan").and_then(|e| e.detail.as_deref()),
            Some("Yes - Rs 50000")
        );
        assert!(row0.services.get("custom_calf_nutrition").is_some_and(|e| e.received));
        assert!(!row0.services.contains_key("milk_testing"));

        // Row 1 has no received services -> completely empty map
        let row1 = &parsed.rows[1];
        assert!(row1.services.is_empty());

        // Serialized JSON for preview rows must never contain `"received":false`
        let serialized = serde_json::to_string(&parsed.rows).unwrap();
        assert!(!serialized.contains("\"received\":false"));

        // Normalizing sparse services before DB write retains only received keys (sparse)
        let normalized = normalize_services_sparse(Some(row0.services.clone()));
        assert_eq!(normalized.len(), 2);
        assert!(normalized.values().all(|e| e.received));
        assert!(normalized["kcc_loan"].received);
        assert_eq!(normalized["kcc_loan"].detail.as_deref(), Some("Yes - Rs 50000"));
        assert!(normalized["custom_calf_nutrition"].received);
        assert!(!normalized.contains_key("milk_testing"));
        assert_eq!(count_received_services(&normalized), 2);
        assert!(!serde_json::to_string(&normalized)
            .unwrap()
            .contains("\"received\":false"));
    }

    #[test]
    fn import_preview_30k_row_xlsx_is_bounded_and_under_250_kib() {
        let society = test_society();
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        let headers = [
            "Sl. No.",
            "Member Number",
            "Member Name",
            "Quantity of Milk Poured (Ltrs)",
            "In Milk",
            "Dry",
            "KCC Loan",
            "Cattle Feed",
        ];
        for (c, h) in headers.iter().enumerate() {
            ws.write_string(0, c as u16, *h).unwrap();
        }
        for i in 1..=30_000_u32 {
            ws.write_number(i, 0, f64::from(i)).unwrap();
            ws.write_string(i, 1, format!("MEM-{i:05}")).unwrap();
            ws.write_string(i, 2, format!("Producer {i}")).unwrap();
            ws.write_number(i, 3, 18.5).unwrap();
            ws.write_number(i, 4, 2.0).unwrap();
            ws.write_number(i, 5, 1.0).unwrap();
            if i % 5 == 0 {
                ws.write_string(i, 6, "Yes").unwrap();
            } else {
                ws.write_string(i, 6, "No").unwrap();
            }
            if i % 3 == 0 {
                ws.write_string(i, 7, "50kg").unwrap();
            }
        }
        let xlsx_bytes = wb.save_to_buffer().expect("build 30k xlsx");
        assert!(
            xlsx_bytes.len() < 25 * 1024 * 1024,
            "30k xlsx must be under 25 MiB, got {} bytes",
            xlsx_bytes.len()
        );

        let parsed = parse_spreadsheet_bytes(
            "bulk_30k.xlsx",
            &xlsx_bytes,
            std::slice::from_ref(&society),
            &society,
            &[],
            1,
        )
        .expect("parse 30k xlsx");

        let total_rows = parsed.rows.len();
        assert_eq!(total_rows, 30_000);

        let mut preview_rows = parsed.rows;
        preview_rows.truncate(IMPORT_PREVIEW_LIMIT);
        assert_eq!(preview_rows.len(), IMPORT_PREVIEW_LIMIT);
        assert!(preview_rows
            .iter()
            .all(|r| r.services.values().all(|e| e.received)));

        let response = ImportPreviewResponse {
            filename: "bulk_30k.xlsx".to_string(),
            sheets_detected: parsed.sheets_detected,
            matched_columns: parsed.matched_columns,
            rows: preview_rows,
            total_rows,
            preview_limit: IMPORT_PREVIEW_LIMIT,
            new_count: total_rows,
            existing_count: 0,
            skipped_rows: parsed.skipped_rows,
        };

        let json_bytes = serde_json::to_vec(&response).unwrap();
        assert!(
            json_bytes.len() < 250 * 1024,
            "Bounded preview JSON must be under 250 KiB, got {} bytes",
            json_bytes.len()
        );
        let json_str = String::from_utf8(json_bytes).unwrap();
        assert!(!json_str.contains("\"received\":false"));
    }

    #[test]
    fn tab_multi_service_uses_direct_services_count_filter() {
        let filter = build_record_filter_doc(
            &[],
            None,
            Some("multi_service"),
            None,
            None,
            None,
            None,
        );
        assert_eq!(filter, doc! { "services_count": { "$gte": 5 } });
        let json_str = serde_json::to_string(&filter).unwrap();
        assert!(!json_str.contains("$objectToArray"));
        assert!(!json_str.contains("$expr"));
    }

    #[test]
    fn service_and_category_filters_use_direct_received_services_without_regex_or_expr() {
        // Built-in service key
        let svc_filter = build_record_filter_doc(
            &[],
            None,
            None,
            Some("kcc_loan"),
            None,
            None,
            None,
        );
        assert_eq!(svc_filter, doc! { "received_services": "kcc_loan" });

        // Special custom key with leading '$' and dots
        let special_filter = build_record_filter_doc(
            &[],
            None,
            None,
            Some("$custom.scheme.v1"),
            None,
            None,
            None,
        );
        assert_eq!(special_filter, doc! { "received_services": "$custom.scheme.v1" });
        let special_json = serde_json::to_string(&special_filter).unwrap();
        assert!(!special_json.contains("$regex"));
        assert!(!special_json.contains("$expr"));

        // Category filter with custom scheme included
        let custom = CustomSchemeDoc {
            id: ObjectId::new(),
            key: "$loan.bonus".to_string(),
            code: "LB-1".to_string(),
            label: "Loan Bonus".to_string(),
            tamil_label: String::new(),
            category: "Loans & Financial".to_string(),
            description: String::new(),
            effective_from: String::new(),
            active: true,
            created_by: "admin".to_string(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let cat_filter = build_record_filter_doc(
            std::slice::from_ref(&custom),
            None,
            None,
            None,
            Some("Loans & Financial"),
            None,
            None,
        );
        let in_arr = cat_filter
            .get_document("received_services")
            .unwrap()
            .get_array("$in")
            .unwrap();
        assert!(in_arr.iter().any(|b| b.as_str() == Some("kcc_loan")));
        assert!(in_arr.iter().any(|b| b.as_str() == Some("$loan.bonus")));
        let cat_json = serde_json::to_string(&cat_filter).unwrap();
        assert!(!cat_json.contains("$regex"));
        assert!(!cat_json.contains("$expr"));
        assert!(!cat_json.contains("$or"));

        // Search filter combines search_tokens index pre-filter with 9-branch verification
        let search_filter = build_record_filter_doc(
            &[],
            None,
            None,
            None,
            None,
            None,
            Some("Murugan 1001"),
        );
        let and_clauses = search_filter.get_array("$and").unwrap();
        assert_eq!(and_clauses.len(), 2);
        let token_clause = and_clauses[0].as_document().unwrap();
        assert!(token_clause.contains_key("search_tokens"));
        let verify_clause = and_clauses[1].as_document().unwrap();
        assert!(verify_clause.contains_key("$or"));
    }

    #[test]
    fn build_sort_stages_uses_direct_sorts_without_addfields_or_tolower() {
        for sort_key in [
            "name",
            "member_number",
            "society",
            "milk",
            "in_milk",
            "dry",
            "services",
            "updated",
            "sl_no",
        ] {
            for desc in [false, true] {
                let stages = build_sort_stages(sort_key, desc);
                assert_eq!(stages.len(), 1, "sort_key={sort_key} should emit a single $sort stage");
                assert!(stages[0].contains_key("$sort"));
                let json_str = serde_json::to_string(&stages).unwrap();
                assert!(!json_str.contains("$addFields"));
                assert!(!json_str.contains("$toLower"));
                assert!(!json_str.contains("$objectToArray"));
            }
        }

        assert!(needs_case_insensitive_collation("name"));
        assert!(needs_case_insensitive_collation("member_number"));
        assert!(needs_case_insensitive_collation("society"));
        assert!(!needs_case_insensitive_collation("services"));
        assert!(!needs_case_insensitive_collation("in_milk"));
        assert!(!needs_case_insensitive_collation("dry"));
        assert!(!needs_case_insensitive_collation("milk"));
        assert!(!needs_case_insensitive_collation("sl_no"));
    }

    #[test]
    fn validate_and_stage_import_rows_handles_invalid_duplicates_and_modes() {
        let now = Utc::now();
        let default_soc = MilkSocietyDoc {
            id: ObjectId::new(),
            society_id: "soc-1".to_string(),
            code: "SOC-1".to_string(),
            name: "Society One".to_string(),
            tamil_name: String::new(),
            village_id: "v1".to_string(),
            village_name: "Village One".to_string(),
            bmc_code: "BMC-1".to_string(),
            union_code: "U-1".to_string(),
            district_code: "D-1".to_string(),
            active: true,
            created_by: "admin".to_string(),
            created_at: now,
            updated_at: now,
        };
        let auth = AuthUser {
            _user_id: "u-1".to_string(),
            username: "soc_op".to_string(),
            role: "society_user".to_string(),
            village_id: "v1".to_string(),
            village_name: "Village One".to_string(),
            society_code: "SOC-1".to_string(),
            society_id: Some("soc-1".to_string()),
            society_name: Some("Society One".to_string()),
        };

        let make_row = |sl_no: i64, num: &str, name: &str, milk: f64| ImportRowCandidate {
            row_number: 1,
            sheet_name: "Sheet1".to_string(),
            society_id: Some("soc-1".to_string()),
            society_name: Some("Society One".to_string()),
            sl_no,
            member_number: num.to_string(),
            member_name: name.to_string(),
            milk_quantity_liters: milk,
            milch_animals_in_milk: 1,
            milch_animals_dry: 0,
            services: BTreeMap::new(),
            status: "new".to_string(),
            warnings: Vec::new(),
        };

        let rows = vec![
            make_row(1, "  ", "Empty Num", 10.0),
            make_row(2, "M-BAD-NAME", "   ", 10.0),
            make_row(0, "M-BAD-SL", "Zero Sl", 10.0),
            make_row(3, "M-NEG-MILK", "Neg Milk", -5.0),
            make_row(4, "M-NAN-MILK", "NaN Milk", f64::NAN),
            make_row(5, " M-DUP ", "First Dup", 10.0),
            make_row(6, "M-DUP", "Second Dup", 20.0),
        ];

        let (valid_rows, distinct_numbers, invalid_skipped) = validate_import_rows(rows);
        assert_eq!(invalid_skipped, 5);
        assert_eq!(valid_rows.len(), 2);
        assert_eq!(distinct_numbers, vec!["M-DUP".to_string()]);

        let plan = stage_import_commit_rows(
            valid_rows,
            ExistingImportMembers::Upsert(HashMap::new()),
            &auth,
            "v1",
            std::slice::from_ref(&default_soc),
            &default_soc,
            now,
            invalid_skipped,
        );
        assert_eq!(plan.inserted, 1);
        assert_eq!(plan.updated, 1);
        assert_eq!(plan.skipped, 5);
        assert_eq!(plan.to_insert.len(), 1);
        assert!(plan.to_replace.is_empty());
        assert_eq!(plan.to_insert[0].member_name, "Second Dup");
        assert_eq!(plan.to_insert[0].sl_no, 6);
        assert_eq!(plan.to_insert[0].milk_quantity_liters, 20.0);

        // Skip mode with HashSet of existing member numbers (no MemberRecordDoc required)
        let skip_rows = vec![
            make_row(10, "M-EXIST", "Existing Member", 15.0),
            make_row(11, "M-NEW", "First New", 22.0),
            make_row(12, "M-NEW", "Dup New Skipped", 30.0),
        ];
        let (valid_skip_rows, _, skip_invalid) = validate_import_rows(skip_rows);
        let skip_plan = stage_import_commit_rows(
            valid_skip_rows,
            ExistingImportMembers::Skip(HashSet::from(["M-EXIST".to_string()])),
            &auth,
            "v1",
            std::slice::from_ref(&default_soc),
            &default_soc,
            now,
            skip_invalid,
        );
        assert_eq!(skip_plan.inserted, 1);
        assert_eq!(skip_plan.updated, 0);
        assert_eq!(skip_plan.skipped, 2);
        assert_eq!(skip_plan.to_insert.len(), 1);
        assert!(skip_plan.to_replace.is_empty());
        assert_eq!(skip_plan.to_insert[0].member_number, "M-NEW");
        assert_eq!(skip_plan.to_insert[0].member_name, "First New");
    }

    #[test]
    fn build_replace_update_command_formats_full_document_replacement_batch() {
        let now = Utc::now();
        let doc1 = MemberRecordDoc {
            id: ObjectId::new(),
            village_id: "v1".to_string(),
            society_id: "soc-1".to_string(),
            society_name: "Society One".to_string(),
            society_code: "SOC-1".to_string(),
            sl_no: 1,
            member_number: "M-001".to_string(),
            member_name: "Producer One".to_string(),
            milk_quantity_liters: 12.5,
            milch_animals_in_milk: 2,
            milch_animals_dry: 0,
            services_count: 0,
            received_services: Vec::new(),
            search_tokens: Vec::new(),
            services: BTreeMap::new(),
            source_sheet: "Sheet1".to_string(),
            remarks: Some("Keep".to_string()),
            created_by: "admin".to_string(),
            created_at: now,
            updated_at: now,
        };
        let cmd = build_replace_update_command("records_v1", std::slice::from_ref(&doc1)).unwrap();
        assert_eq!(cmd.get_str("update").unwrap(), "records_v1");
        assert!(!cmd.get_bool("ordered").unwrap());
        let updates = cmd.get_array("updates").unwrap();
        assert_eq!(updates.len(), 1);
        let entry = updates[0].as_document().unwrap();
        assert_eq!(
            entry.get_document("q").unwrap().get_object_id("_id").unwrap(),
            doc1.id
        );
        assert!(!entry.get_bool("upsert").unwrap());
        assert!(!entry.get_bool("multi").unwrap());
        let u = entry.get_document("u").unwrap();
        assert_eq!(u.get_object_id("_id").unwrap(), doc1.id);
        assert_eq!(u.get_str("member_number").unwrap(), "M-001");
        assert_eq!(u.get_str("remarks").unwrap(), "Keep");
    }

    #[test]
    fn check_update_command_response_rejects_write_errors_and_write_concern_errors() {
        assert!(check_update_command_response(
            &doc! { "ok": 1, "n": 2, "nModified": 2 },
            "records_v1"
        )
        .is_ok());
        assert!(check_update_command_response(
            &doc! { "ok": 1, "n": 2, "nModified": 2, "writeErrors": [] },
            "records_v1"
        )
        .is_ok());

        let write_err = check_update_command_response(
            &doc! {
                "ok": 1,
                "n": 1,
                "nModified": 1,
                "writeErrors": [
                    { "index": 0, "code": 11000, "errmsg": "E11000 duplicate key error" }
                ]
            },
            "records_v1",
        )
        .unwrap_err();
        match write_err {
            AppError::Internal(msg) => {
                assert!(msg.contains("records_v1"), "unexpected error: {msg}");
                assert!(msg.contains("11000"), "unexpected error: {msg}");
                assert!(msg.contains("write error"), "unexpected error: {msg}");
            }
            other => panic!("expected AppError::Internal, got {other:?}"),
        }

        let wc_err = check_update_command_response(
            &doc! {
                "ok": 1,
                "n": 2,
                "nModified": 2,
                "writeConcernError": { "code": 64, "errmsg": "waiting for replication timed out" }
            },
            "records_v1",
        )
        .unwrap_err();
        match wc_err {
            AppError::Internal(msg) => {
                assert!(msg.contains("records_v1"), "unexpected error: {msg}");
                assert!(msg.contains("writeConcernError"), "unexpected error: {msg}");
            }
            other => panic!("expected AppError::Internal, got {other:?}"),
        }
    }

    #[test]
    fn build_sort_key_projection_only_projects_id_and_sort_fields() {
        let expected: [(&str, &[&str]); 8] = [
            ("name", &["_id", "member_name"]),
            ("member_number", &["_id", "member_number"]),
            ("society", &["_id", "society_name", "sl_no"]),
            ("milk", &["_id", "milk_quantity_liters"]),
            ("in_milk", &["_id", "milch_animals_in_milk"]),
            ("dry", &["_id", "milch_animals_dry"]),
            ("services", &["_id", "services_count"]),
            ("updated", &["_id", "updated_at"]),
        ];

        for (sort_key, fields) in expected {
            let proj = build_sort_key_projection(sort_key);
            assert_eq!(
                proj.len(),
                fields.len(),
                "projection for {sort_key} should only contain {fields:?}, got {proj:?}"
            );
            for field in fields {
                assert_eq!(proj.get_i32(*field).ok(), Some(1));
            }
            assert!(!proj.contains_key("services"));
            assert!(!proj.contains_key("remarks"));
        }
    }

    #[test]
    fn compare_sort_key_values_matches_ordering_and_tie_breaking_for_all_keys() {
        use std::cmp::Ordering;

        // Precomputed lowercase strings (case-insensitive)
        let text_a = SortKeyValue::Text("anitha".to_string());
        let text_b = SortKeyValue::Text("balamurugan".to_string());
        assert_eq!(compare_sort_key_values(&text_a, &text_b, false), Ordering::Less);
        assert_eq!(compare_sort_key_values(&text_a, &text_b, true), Ordering::Greater);
        assert_eq!(compare_sort_key_values(&text_a, &text_a, false), Ordering::Equal);

        // Society tie-breaks by sl_no (and reverses both in desc)
        let soc_1 = SortKeyValue::Society {
            name_lower: "alpha society".to_string(),
            sl_no: 2,
        };
        let soc_2 = SortKeyValue::Society {
            name_lower: "alpha society".to_string(),
            sl_no: 10,
        };
        let soc_3 = SortKeyValue::Society {
            name_lower: "beta society".to_string(),
            sl_no: 1,
        };
        assert_eq!(compare_sort_key_values(&soc_1, &soc_2, false), Ordering::Less);
        assert_eq!(compare_sort_key_values(&soc_1, &soc_2, true), Ordering::Greater);
        assert_eq!(compare_sort_key_values(&soc_2, &soc_3, false), Ordering::Less);
        assert_eq!(compare_sort_key_values(&soc_2, &soc_3, true), Ordering::Greater);

        // Float (milk) including NaN safety
        let f1 = SortKeyValue::Float(12.5);
        let f2 = SortKeyValue::Float(25.0);
        let f_nan = SortKeyValue::Float(f64::NAN);
        assert_eq!(compare_sort_key_values(&f1, &f2, false), Ordering::Less);
        assert_eq!(compare_sort_key_values(&f1, &f2, true), Ordering::Greater);
        assert_eq!(compare_sort_key_values(&f1, &f_nan, false), Ordering::Equal);

        // U32 (in_milk, dry, services)
        let u1 = SortKeyValue::U32(1);
        let u2 = SortKeyValue::U32(5);
        assert_eq!(compare_sort_key_values(&u1, &u2, false), Ordering::Less);
        assert_eq!(compare_sort_key_values(&u1, &u2, true), Ordering::Greater);

        // DateTime (updated)
        let t1 = SortKeyValue::DateTime(chrono::DateTime::<Utc>::UNIX_EPOCH);
        let t2 = SortKeyValue::DateTime(Utc::now());
        assert_eq!(compare_sort_key_values(&t1, &t2, false), Ordering::Less);
        assert_eq!(compare_sort_key_values(&t1, &t2, true), Ordering::Greater);
    }

    #[test]
    fn build_village_page_pipeline_projects_exclusions_after_limit() {
        let expected_proj = record_read_projection();
        assert_eq!(
            expected_proj,
            doc! { "search_tokens": 0, "received_services": 0 }
        );

        // Unfiltered, no skip: [$sort, $limit, $project]
        let simple = build_village_page_pipeline(&Document::new(), "sl_no", false, 0, 25);
        assert_eq!(simple.len(), 3);
        assert!(simple[0].contains_key("$sort"));
        assert_eq!(simple[1], doc! { "$limit": 25_i64 });
        assert_eq!(simple[2], doc! { "$project": expected_proj.clone() });

        // Filtered with skip: [$match, $sort, $skip, $limit, $project]
        let filter = doc! { "received_services": "kcc_loan" };
        let filtered = build_village_page_pipeline(&filter, "name", true, 50, 25);
        assert_eq!(filtered.len(), 5);
        assert_eq!(filtered[0], doc! { "$match": filter });
        assert!(filtered[1].contains_key("$sort"));
        assert_eq!(filtered[2], doc! { "$skip": 50_i64 });
        assert_eq!(filtered[3], doc! { "$limit": 25_i64 });
        assert_eq!(filtered[4], doc! { "$project": expected_proj });
    }

    #[test]
    fn projected_member_record_doc_deserializes_cleanly_and_produces_identical_dto_json() {
        let now = Utc::now();
        let mut services = BTreeMap::new();
        services.insert(
            "kcc_loan".to_string(),
            ServiceEntry {
                received: true,
                detail: Some("Rs. 50000".to_string()),
            },
        );
        services.insert(
            "cattle_feed".to_string(),
            ServiceEntry {
                received: true,
                detail: Some("50kg".to_string()),
            },
        );
        let mut full_doc = MemberRecordDoc {
            id: ObjectId::new(),
            village_id: "thirumanagalam".to_string(),
            society_id: "soc-thm-1".to_string(),
            society_name: "Thirumanagalam Main".to_string(),
            society_code: "MD-THM-01".to_string(),
            sl_no: 42,
            member_number: "THM-0042".to_string(),
            member_name: "Murugan Sundaram".to_string(),
            milk_quantity_liters: 18.75,
            milch_animals_in_milk: 3,
            milch_animals_dry: 1,
            services_count: 0,
            received_services: Vec::new(),
            search_tokens: Vec::new(),
            services,
            source_sheet: "Sheet1".to_string(),
            remarks: Some("Active dairy producer".to_string()),
            created_by: "admin".to_string(),
            created_at: now,
            updated_at: now,
        };
        full_doc.refresh_materialized_fields();
        assert!(!full_doc.search_tokens.is_empty());
        assert!(!full_doc.received_services.is_empty());

        let full_bson_doc = mongodb::bson::to_document(&full_doc).expect("serialize full doc");
        let mut projected_bson_doc = full_bson_doc.clone();
        for excluded_field in record_read_projection().keys() {
            projected_bson_doc.remove(excluded_field);
        }
        assert!(!projected_bson_doc.contains_key("search_tokens"));
        assert!(!projected_bson_doc.contains_key("received_services"));

        let full_bytes = mongodb::bson::to_vec(&full_bson_doc).expect("full bson bytes");
        let projected_bytes =
            mongodb::bson::to_vec(&projected_bson_doc).expect("projected bson bytes");
        assert!(
            projected_bytes.len() < full_bytes.len(),
            "projected BSON ({}) must be smaller than full BSON ({})",
            projected_bytes.len(),
            full_bytes.len()
        );

        let decoded_full: MemberRecordDoc =
            mongodb::bson::from_slice(&full_bytes).expect("decode full doc");
        let decoded_projected: MemberRecordDoc =
            mongodb::bson::from_slice(&projected_bytes).expect("decode projected doc");

        assert!(decoded_projected.search_tokens.is_empty());
        assert_eq!(decoded_projected.search_tokens.capacity(), 0);
        assert!(decoded_projected.received_services.is_empty());
        assert_eq!(decoded_projected.received_services.capacity(), 0);
        assert_eq!(decoded_projected.services_count, decoded_full.services_count);

        let full_dto_json =
            serde_json::to_string(&MemberRecordDto::from_doc(decoded_full, &[])).unwrap();
        let projected_dto_json =
            serde_json::to_string(&MemberRecordDto::from_doc(decoded_projected, &[])).unwrap();
        assert_eq!(projected_dto_json, full_dto_json);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn heavy_import_export_and_password_hash_do_not_starve_single_worker_runtime() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};

        use axum::{body::Body, http::Request, routing::get, Router};
        use tower::ServiceExt;

        let now = Utc::now();
        let society = test_society();
        let societies = vec![society.clone()];

        // Build a substantial dataset (800 records) so XLSX autofit/compression, PDF
        // rendering, CSV generation, and XLSX parsing take measurable CPU time.
        let mut records = Vec::with_capacity(800);
        for i in 1..=800_i64 {
            let mut services = BTreeMap::new();
            services.insert(
                "kcc_loan".to_string(),
                ServiceEntry {
                    received: true,
                    detail: Some("Rs. 50000".to_string()),
                },
            );
            services.insert(
                "cattle_feed".to_string(),
                ServiceEntry {
                    received: true,
                    detail: Some("50kg".to_string()),
                },
            );
            let mut doc = MemberRecordDoc {
                id: ObjectId::new(),
                village_id: "thirumanagalam".to_string(),
                society_id: society.society_id.clone(),
                society_name: society.name.clone(),
                society_code: society.code.clone(),
                sl_no: i,
                member_number: format!("CONC-{i:04}"),
                member_name: format!("Member Producer {i}"),
                milk_quantity_liters: 12.5 + (i % 20) as f64,
                milch_animals_in_milk: 2,
                milch_animals_dry: 1,
                services_count: 0,
                received_services: Vec::new(),
                search_tokens: Vec::new(),
                services,
                source_sheet: "Sheet1".to_string(),
                remarks: Some("Active member".to_string()),
                created_by: "admin".to_string(),
                created_at: now,
                updated_at: now,
            };
            doc.refresh_materialized_fields();
            records.push(MemberRecordDto::from_doc(doc, &[]));
        }

        // Pre-build a valid XLSX buffer to feed into parse_spreadsheet_bytes.
        let sample_xlsx = build_records_xlsx("thirumanagalam", &records, &[])
            .expect("build sample xlsx");
        assert!(sample_xlsx.starts_with(b"PK\x03\x04"));

        let health_app = Router::new().route("/api/health", get(|| async { "ok" }));
        let semaphore = Arc::new(tokio::sync::Semaphore::new(2));
        let heavy_done = Arc::new(AtomicBool::new(false));

        // Spawn all heavy CPU paths concurrently via the semaphore + spawn_blocking helpers.
        let heavy_done_flag = heavy_done.clone();
        let sem_clone = semaphore.clone();
        let records_csv = records.clone();
        let records_xlsx = records.clone();
        let records_pdf = records;
        let heavy_handle = tokio::spawn(async move {
            let sem_parse = sem_clone.clone();
            let sem_csv = sem_clone.clone();
            let sem_xlsx = sem_clone.clone();
            let sem_pdf = sem_clone;

            let parse_fut = crate::run_heavy_blocking_with_semaphore(
                &sem_parse,
                "test_import_parse",
                move || {
                    parse_spreadsheet_bytes(
                        "upload.xlsx",
                        &sample_xlsx,
                        &societies,
                        &society,
                        &[],
                        1,
                    )
                },
            );
            let csv_fut =
                crate::run_heavy_blocking_with_semaphore(&sem_csv, "test_export_csv", move || {
                    build_records_csv(&records_csv, &[])
                });
            let xlsx_fut = crate::run_heavy_blocking_with_semaphore(
                &sem_xlsx,
                "test_export_xlsx",
                move || build_records_xlsx("thirumanagalam", &records_xlsx, &[]),
            );
            let pdf_fut =
                crate::run_heavy_blocking_with_semaphore(&sem_pdf, "test_export_pdf", move || {
                    Ok(build_records_pdf(
                        "Madurai Union",
                        "admin",
                        &records_pdf,
                        &[],
                    ))
                });
            let hash_fut = crate::auth::hash_password_async("StrongPass@2026".to_string());

            let (parsed, csv_bytes, xlsx_bytes, pdf_bytes, pw_hash) =
                tokio::try_join!(parse_fut, csv_fut, xlsx_fut, pdf_fut, hash_fut)
                    .expect("all offloaded heavy jobs must succeed");

            heavy_done_flag.store(true, Ordering::SeqCst);
            (parsed, csv_bytes, xlsx_bytes, pdf_bytes, pw_hash)
        });

        // Probe the single-worker async runtime repeatedly while heavy jobs run.
        let mut health_checks = 0_usize;
        let mut max_health_latency = Duration::ZERO;
        while !heavy_done.load(Ordering::SeqCst) {
            let t0 = Instant::now();
            let res = health_app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri("/api/health")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let elapsed = t0.elapsed();
            assert_eq!(res.status(), StatusCode::OK);
            max_health_latency = max_health_latency.max(elapsed);
            health_checks += 1;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        let (parsed, csv_bytes, xlsx_bytes, pdf_bytes, pw_hash) =
            heavy_handle.await.expect("heavy handle join");

        assert_eq!(parsed.rows.len(), 800);
        assert!(csv_bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert!(xlsx_bytes.starts_with(b"PK\x03\x04"));
        assert!(pdf_bytes.starts_with(b"%PDF-"));
        assert!(pw_hash.starts_with("$argon2"));
        assert!(
            health_checks >= 2,
            "expected multiple health checks to complete while heavy CPU jobs ran, got {health_checks}"
        );
        assert!(
            max_health_latency < Duration::from_millis(250),
            "single-worker health check stalled for {max_health_latency:?} during heavy CPU jobs"
        );
        assert_eq!(semaphore.available_permits(), 2);
    }

    fn reference_flatten_and_sort(
        mut candidate_batches: Vec<(usize, Vec<SortKeyCandidate>)>,
        offset: usize,
        limit: usize,
        desc: bool,
    ) -> (Vec<(usize, ObjectId)>, usize) {
        candidate_batches.sort_by_key(|(village_idx, _)| *village_idx);
        let total: usize = candidate_batches.iter().map(|(_, b)| b.len()).sum();
        let mut flat = Vec::with_capacity(total);
        for (_, batch) in candidate_batches {
            flat.extend(batch);
        }
        let mut comparisons = 0usize;
        flat.sort_by(|a, b| {
            comparisons += 1;
            compare_sort_key_values(&a.key, &b.key, desc)
        });
        let winners = flat
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|c| (c.village_idx, c.id))
            .collect();
        (winners, comparisons)
    }

    fn make_candidate(village_idx: usize, key: SortKeyValue) -> SortKeyCandidate {
        SortKeyCandidate {
            id: ObjectId::new(),
            village_idx,
            key,
        }
    }

    #[test]
    fn merge_sorted_candidate_batches_matches_flatten_and_sort_across_all_sort_keys() {
        use chrono::TimeZone;

        let base_ts = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let sort_keys = [
            "name",
            "member_number",
            "society",
            "milk",
            "in_milk",
            "dry",
            "services",
            "updated",
        ];

        for sort_key in sort_keys {
            for desc in [false, true] {
                // Construct 5 village batches with intentional ties across villages
                // and within the same village, delivered out of village_idx order
                // (simulating buffer_unordered).
                let mut batches: Vec<(usize, Vec<SortKeyCandidate>)> = (0..5usize)
                    .map(|v| {
                        let mut items: Vec<SortKeyCandidate> = (0..12usize)
                            .map(|i| {
                                let bucket = (i * 3 + v) % 7;
                                let key = match sort_key {
                                    "name" => SortKeyValue::Text(format!("member-{bucket:02}")),
                                    "member_number" => {
                                        SortKeyValue::Text(format!("mdu-{bucket:03}"))
                                    }
                                    "society" => SortKeyValue::Society {
                                        name_lower: format!("society-{}", bucket % 3),
                                        sl_no: (i % 4) as i64,
                                    },
                                    "milk" => SortKeyValue::Float((bucket as f64) * 2.5),
                                    "in_milk" => SortKeyValue::U32(bucket as u32),
                                    "dry" => SortKeyValue::U32((bucket % 4) as u32),
                                    "services" => SortKeyValue::U32((bucket * 2) as u32),
                                    "updated" => SortKeyValue::DateTime(
                                        base_ts + chrono::Duration::seconds((bucket as i64) * 60),
                                    ),
                                    _ => unreachable!(),
                                };
                                make_candidate(v, key)
                            })
                            .collect();
                        // Pre-sort each village batch as MongoDB would.
                        items.sort_by(|a, b| compare_sort_key_values(&a.key, &b.key, desc));
                        (v, items)
                    })
                    .collect();

                // Reverse batch arrival order to verify village_idx tie-breaking
                // does not depend on input Vec ordering.
                batches.reverse();

                for (offset, limit) in [(0, 10), (5, 15), (25, 25), (55, 10), (60, 10), (0, 0)] {
                    let (expected, _) =
                        reference_flatten_and_sort(batches.clone(), offset, limit, desc);
                    let actual =
                        merge_sorted_candidate_batches(batches.clone(), offset, limit, desc);
                    assert_eq!(
                        actual, expected,
                        "mismatch for sort_key={sort_key}, desc={desc}, offset={offset}, limit={limit}"
                    );
                }
            }
        }
    }

    #[test]
    fn merge_sorted_candidate_batches_handles_tie_breaking_and_edge_cases() {
        // Explicit tie-breaking: all keys identical across 3 villages and multiple
        // positions within each village. Even when desc == true, village_idx and
        // pos_in_batch must remain ascending to match stable slice::sort_by.
        let mut tied_batches = Vec::new();
        for v in [2usize, 0, 1] {
            let batch = vec![
                make_candidate(v, SortKeyValue::U32(42)),
                make_candidate(v, SortKeyValue::U32(42)),
                make_candidate(v, SortKeyValue::U32(42)),
            ];
            tied_batches.push((v, batch));
        }

        for desc in [false, true] {
            let (expected, _) = reference_flatten_and_sort(tied_batches.clone(), 0, 9, desc);
            let actual = merge_sorted_candidate_batches(tied_batches.clone(), 0, 9, desc);
            assert_eq!(actual, expected);
            let villages_order: Vec<usize> = actual.iter().map(|(v, _)| *v).collect();
            assert_eq!(villages_order, vec![0, 0, 0, 1, 1, 1, 2, 2, 2]);
        }

        // All empty batches
        let all_empty: Vec<(usize, Vec<SortKeyCandidate>)> =
            vec![(0, Vec::new()), (1, Vec::new())];
        assert!(merge_sorted_candidate_batches(all_empty, 0, 10, false).is_empty());

        // Single non-empty batch mixed with empty batches (short-circuit path)
        let single_batch = vec![
            make_candidate(1, SortKeyValue::U32(10)),
            make_candidate(1, SortKeyValue::U32(20)),
            make_candidate(1, SortKeyValue::U32(30)),
        ];
        let mixed = vec![(0, Vec::new()), (1, single_batch), (2, Vec::new())];
        let (expected, _) = reference_flatten_and_sort(mixed.clone(), 1, 2, false);
        let actual = merge_sorted_candidate_batches(mixed.clone(), 1, 2, false);
        assert_eq!(actual, expected);

        // limit == 0
        assert!(merge_sorted_candidate_batches(mixed.clone(), 0, 0, false).is_empty());

        // offset >= total
        assert!(merge_sorted_candidate_batches(mixed.clone(), 3, 5, false).is_empty());
        assert!(merge_sorted_candidate_batches(mixed.clone(), 100, 5, false).is_empty());

        // offset.saturating_add(limit) saturation
        assert!(merge_sorted_candidate_batches(mixed.clone(), usize::MAX, 10, false).is_empty());
        let (expected_sat, _) = reference_flatten_and_sort(mixed.clone(), 0, usize::MAX, false);
        let actual_sat = merge_sorted_candidate_batches(mixed, 0, usize::MAX, false);
        assert_eq!(actual_sat, expected_sat);
    }

    #[test]
    fn repair_collated_batch_order_handles_diacritics_and_punctuation_parity() {
        // Under MongoDB English secondary collation:
        // - "é" sorts before "f" (whereas Unicode code points have 'f' < 'é')
        // - "a-b" sorts before "aa" (whereas ASCII '-' (0x2D) < 'a' (0x61), and
        //   punctuation-weighted variants like "aa" vs "a-b" can invert under ICU)
        for desc in [false, true] {
            // Simulate MongoDB collation order for Text keys that is inverted under
            // Rust's lowercase code-point order.
            let mut batch0 = if !desc {
                vec![
                    make_candidate(0, SortKeyValue::Text("a-b".to_string())),
                    make_candidate(0, SortKeyValue::Text("aa".to_string())),
                    make_candidate(0, SortKeyValue::Text("é".to_string())),
                    make_candidate(0, SortKeyValue::Text("f".to_string())),
                ]
            } else {
                vec![
                    make_candidate(0, SortKeyValue::Text("f".to_string())),
                    make_candidate(0, SortKeyValue::Text("é".to_string())),
                    make_candidate(0, SortKeyValue::Text("aa".to_string())),
                    make_candidate(0, SortKeyValue::Text("a-b".to_string())),
                ]
            };

            let mut batch1 = if !desc {
                vec![
                    make_candidate(1, SortKeyValue::Text("aa".to_string())),
                    make_candidate(1, SortKeyValue::Text("a-b".to_string())),
                    make_candidate(1, SortKeyValue::Text("e".to_string())),
                    make_candidate(1, SortKeyValue::Text("é".to_string())),
                    make_candidate(1, SortKeyValue::Text("f".to_string())),
                ]
            } else {
                vec![
                    make_candidate(1, SortKeyValue::Text("f".to_string())),
                    make_candidate(1, SortKeyValue::Text("é".to_string())),
                    make_candidate(1, SortKeyValue::Text("e".to_string())),
                    make_candidate(1, SortKeyValue::Text("a-b".to_string())),
                    make_candidate(1, SortKeyValue::Text("aa".to_string())),
                ]
            };

            // Reference flatten-and-sort on the raw batches (as the old code did).
            let raw_batches = vec![(0, batch0.clone()), (1, batch1.clone())];
            let (expected, _) = reference_flatten_and_sort(raw_batches, 0, 20, desc);

            // Per-batch collation repair must detect the inversion and fix it.
            assert!(
                repair_collated_batch_order(&mut batch0, desc),
                "expected batch0 to be repaired for desc={desc}"
            );
            assert!(
                repair_collated_batch_order(&mut batch1, desc),
                "expected batch1 to be repaired for desc={desc}"
            );
            // A second pass must find the batch already ordered.
            assert!(!repair_collated_batch_order(&mut batch0, desc));
            assert!(!repair_collated_batch_order(&mut batch1, desc));

            let repaired_batches = vec![(1, batch1), (0, batch0)];
            let actual = merge_sorted_candidate_batches(repaired_batches, 0, 20, desc);
            assert_eq!(actual, expected, "collation parity failed for desc={desc}");
        }

        // Also verify Society collated keys with diacritics and sl_no tie-breaking.
        let mut soc_batch = vec![
            make_candidate(
                0,
                SortKeyValue::Society {
                    name_lower: "école".to_string(),
                    sl_no: 2,
                },
            ),
            make_candidate(
                0,
                SortKeyValue::Society {
                    name_lower: "farm".to_string(),
                    sl_no: 1,
                },
            ),
        ];
        assert!(repair_collated_batch_order(&mut soc_batch, false));
        assert!(!repair_collated_batch_order(&mut soc_batch, false));
        if let SortKeyValue::Society { name_lower, .. } = &soc_batch[0].key {
            assert_eq!(name_lower, "farm");
        } else {
            panic!("expected Society key");
        }
    }

    #[test]
    fn merge_comparison_count_scales_with_offset_plus_limit_times_log_v() {
        let offset = 900usize;
        let limit = 100usize;
        let cap = offset + limit; // 1,000 per village

        let build_batches = |num_villages: usize| -> Vec<(usize, Vec<SortKeyCandidate>)> {
            (0..num_villages)
                .map(|v| {
                    let batch: Vec<SortKeyCandidate> = (0..cap)
                        .map(|i| {
                            // Deterministic interleaved keys across villages.
                            let val = (i * num_villages + ((v * 37) % num_villages)) as u32;
                            make_candidate(v, SortKeyValue::U32(val))
                        })
                        .collect();
                    (v, batch)
                })
                .collect()
        };

        let batches_20 = build_batches(20);
        let batches_100 = build_batches(100);

        MERGE_KEY_COMPARISONS.with(|c| c.set(0));
        let winners_20 = merge_sorted_candidate_batches(batches_20.clone(), offset, limit, false);
        let merge_cmps_20 = MERGE_KEY_COMPARISONS.with(Cell::get);

        let (expected_100, full_sort_cmps_100) =
            reference_flatten_and_sort(batches_100.clone(), offset, limit, false);

        MERGE_KEY_COMPARISONS.with(|c| c.set(0));
        let winners_100 = merge_sorted_candidate_batches(batches_100, offset, limit, false);
        let merge_cmps_100 = MERGE_KEY_COMPARISONS.with(Cell::get);

        assert_eq!(winners_100, expected_100);
        assert_eq!(winners_20.len(), limit);

        // With V=100, cap=1000 (100,000 candidates), k-way merge should do
        // dramatically fewer comparisons than flatten-and-sort (typically >30x fewer).
        assert!(
            merge_cmps_100 * 20 < full_sort_cmps_100,
            "expected k-way merge comparisons ({merge_cmps_100}) to be at least 20x lower than full sort ({full_sort_cmps_100})"
        );

        // Scaling from V=20 to V=100 is 5x more villages, but log2(100)/log2(20)
        // is only ~1.54x. Assert sub-linear scaling (< 2.5x growth).
        assert!(
            merge_cmps_100 * 10 < merge_cmps_20 * 25,
            "expected logarithmic scaling in V: V=20 had {merge_cmps_20} cmps, V=100 had {merge_cmps_100} cmps"
        );
    }
}
