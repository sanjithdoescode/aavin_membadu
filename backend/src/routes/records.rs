use std::{
    collections::{BTreeMap, HashMap, HashSet},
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
use mongodb::{
    bson::{doc, from_document, oid::ObjectId, Bson, Document},
    options::{Collation, CollationStrength, FindOptions},
    Collection,
};
use rust_xlsxwriter::{Color, Format, Workbook};
use serde::{Deserialize, Serialize};

use crate::{
    auth::AuthUser,
    error::AppError,
    models::{
        normalize_services, BulkDeleteRequest, ImportCommitRequest, ImportCommitResponse,
        ImportPreviewResponse, ImportRowCandidate, MatchedColumnInfo, MemberRecordDoc,
        MemberRecordDto, ServiceEntry, UpsertMemberRequest,
    },
    schema::{all_columns, match_column_by_header, CORE_COLUMNS, SERVICE_COLUMNS},
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct RecordsQuery {
    pub search: Option<String>,
    pub service: Option<String>,
    pub category: Option<String>,
    pub source_sheet: Option<String>,
    pub tab: Option<String>,
    pub sort: Option<String>,
    pub order: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<u64>,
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
}

#[derive(Debug, Serialize)]
pub struct RecordsListResponse {
    pub records: Vec<MemberRecordDto>,
    pub summary: RecordsSummary,
}

#[derive(Debug, Deserialize)]
pub struct ExportQuery {
    pub ids: Option<String>,
    pub template: Option<bool>,
}

fn services_count_expr() -> Document {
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
                                { "$ne": ["$$s.v.detail", Bson::Null] },
                                {
                                    "$ne": [
                                        { "$trim": { "input": { "$ifNull": ["$$s.v.detail", ""] } } },
                                        ""
                                    ]
                                }
                            ]
                        }
                    ]
                }
            }
        }
    }
}

fn escape_regex(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if matches!(
            ch,
            '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

async fn fetch_records_summary(col: &Collection<MemberRecordDoc>) -> Result<RecordsSummary, AppError> {
    let pipeline = vec![
        doc! {
            "$project": {
                "sl_no": 1,
                "milk_quantity_liters": 1,
                "milch_animals_in_milk": 1,
                "milch_animals_dry": 1,
                "source_sheet": 1,
                "services_count": services_count_expr(),
            }
        },
        doc! {
            "$group": {
                "_id": Bson::Null,
                "total_records": { "$sum": 1_i64 },
                "total_milk_liters": { "$sum": "$milk_quantity_liters" },
                "total_in_milk": { "$sum": "$milch_animals_in_milk" },
                "total_dry": { "$sum": "$milch_animals_dry" },
                "total_services_availed": { "$sum": "$services_count" },
                "max_sl": { "$max": "$sl_no" },
                "source_sheets": { "$addToSet": "$source_sheet" },
            }
        },
    ];

    let mut cursor = col.aggregate(pipeline).await?;
    let Some(doc) = cursor.try_next().await? else {
        return Ok(RecordsSummary {
            total_records: 0,
            total_milk_liters: 0.0,
            total_in_milk: 0,
            total_dry: 0,
            total_services_availed: 0,
            next_sl_no: 1,
            source_sheets: Vec::new(),
        });
    };

    let get_u64 = |key: &str| -> u64 {
        match doc.get(key) {
            Some(Bson::Int64(v)) => (*v).max(0) as u64,
            Some(Bson::Int32(v)) => (*v).max(0) as u64,
            Some(Bson::Double(v)) => (*v).max(0.0) as u64,
            _ => 0,
        }
    };

    let total_records = get_u64("total_records") as usize;
    let total_milk = doc.get_f64("total_milk_liters").unwrap_or(0.0);
    let total_in_milk = get_u64("total_in_milk");
    let total_dry = get_u64("total_dry");
    let total_services_availed = get_u64("total_services_availed") as usize;
    let max_sl = match doc.get("max_sl") {
        Some(Bson::Int64(v)) => *v,
        Some(Bson::Int32(v)) => *v as i64,
        _ => 0,
    };

    let mut source_sheets: Vec<String> = doc
        .get_array("source_sheets")
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .map(str::to_string)
                .filter(|s| !s.trim().is_empty())
                .collect()
        })
        .unwrap_or_default();
    source_sheets.sort();

    Ok(RecordsSummary {
        total_records,
        total_milk_liters: (total_milk * 100.0).round() / 100.0,
        total_in_milk,
        total_dry,
        total_services_availed,
        next_sl_no: max_sl + 1,
        source_sheets,
    })
}

fn build_records_filter(query: &RecordsQuery) -> Document {
    let mut and_clauses: Vec<Document> = Vec::new();

    match query.tab.as_deref().unwrap_or("all") {
        "high_yield" => and_clauses.push(doc! { "milk_quantity_liters": { "$gte": 80.0 } }),
        "in_milk" => and_clauses.push(doc! { "milch_animals_in_milk": { "$gt": 0 } }),
        "multi_service" => and_clauses.push(doc! {
            "$expr": { "$gte": [services_count_expr(), 5] }
        }),
        _ => {}
    }

    if let Some(svc) = query
        .service
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "all")
    {
        if SERVICE_COLUMNS.iter().any(|c| c.key == svc) {
            and_clauses.push(doc! { format!("services.{svc}.received"): true });
        } else {
            and_clauses.push(doc! { "_id": { "$exists": false } });
        }
    }

    if let Some(cat) = query
        .category
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "all")
    {
        let cat_or: Vec<Document> = SERVICE_COLUMNS
            .iter()
            .filter(|c| c.category == cat)
            .map(|c| doc! { format!("services.{}.received", c.key): true })
            .collect();
        if cat_or.is_empty() {
            and_clauses.push(doc! { "_id": { "$exists": false } });
        } else {
            and_clauses.push(doc! { "$or": cat_or });
        }
    }

    if let Some(sheet) = query
        .source_sheet
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "all")
    {
        and_clauses.push(doc! { "source_sheet": sheet });
    }

    if let Some(q) = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let escaped = escape_regex(q);
        let mut or_clauses = vec![
            doc! { "member_name": { "$regex": &escaped, "$options": "i" } },
            doc! { "member_number": { "$regex": &escaped, "$options": "i" } },
            doc! { "source_sheet": { "$regex": &escaped, "$options": "i" } },
            doc! { "remarks": { "$regex": &escaped, "$options": "i" } },
        ];
        if q.bytes().all(|b| b.is_ascii_digit()) {
            or_clauses.push(doc! {
                "$expr": {
                    "$regexMatch": {
                        "input": { "$toString": "$sl_no" },
                        "regex": &escaped,
                    }
                }
            });
        }
        for col in SERVICE_COLUMNS {
            or_clauses.push(doc! {
                format!("services.{}.detail", col.key): { "$regex": &escaped, "$options": "i" }
            });
        }
        and_clauses.push(doc! { "$or": or_clauses });
    }

    if and_clauses.is_empty() {
        doc! {}
    } else if and_clauses.len() == 1 {
        and_clauses.into_iter().next().unwrap_or_default()
    } else {
        doc! { "$and": and_clauses }
    }
}

async fn fetch_filtered_records(
    col: &Collection<MemberRecordDoc>,
    query: &RecordsQuery,
) -> Result<Vec<MemberRecordDto>, AppError> {
    let filter = build_records_filter(query);
    let sort_key = query.sort.as_deref().unwrap_or("sl_no");
    let sort_dir: i32 = if query.order.as_deref().unwrap_or("asc") == "desc" {
        -1
    } else {
        1
    };
    let limit = query.limit.map(|l| l.clamp(1, 5000));
    let offset = query.offset;

    if sort_key == "services" {
        let mut pipeline = Vec::new();
        if !filter.is_empty() {
            pipeline.push(doc! { "$match": filter });
        }
        pipeline.push(doc! { "$addFields": { "_services_count": services_count_expr() } });
        pipeline.push(doc! { "$sort": { "_services_count": sort_dir, "sl_no": 1 } });
        if let Some(off) = offset {
            pipeline.push(doc! { "$skip": off as i64 });
        }
        if let Some(lim) = limit {
            pipeline.push(doc! { "$limit": lim });
        }
        pipeline.push(doc! { "$project": { "_services_count": 0 } });

        let mut cursor = col.aggregate(pipeline).await?;
        let mut records = Vec::new();
        while let Some(raw_doc) = cursor.try_next().await? {
            let doc: MemberRecordDoc = from_document(raw_doc)
                .map_err(|e| AppError::Internal(format!("Record decode failed: {e}")))?;
            records.push(MemberRecordDto::from(doc));
        }
        return Ok(records);
    }

    let sort_doc = match sort_key {
        "name" => doc! { "member_name": sort_dir, "sl_no": 1 },
        "member_number" => doc! { "member_number": sort_dir, "sl_no": 1 },
        "milk" => doc! { "milk_quantity_liters": sort_dir, "sl_no": 1 },
        "in_milk" => doc! { "milch_animals_in_milk": sort_dir, "sl_no": 1 },
        "dry" => doc! { "milch_animals_dry": sort_dir, "sl_no": 1 },
        "updated" => doc! { "updated_at": sort_dir, "sl_no": 1 },
        _ => doc! { "sl_no": sort_dir },
    };

    let mut find = col.find(filter).sort(sort_doc);
    if matches!(sort_key, "name" | "member_number") {
        let collation = Collation::builder()
            .locale("en")
            .strength(CollationStrength::Secondary)
            .build();
        find = find.collation(collation);
    }
    if let Some(off) = offset {
        find = find.skip(off);
    }
    if let Some(lim) = limit {
        find = find.limit(lim);
    }

    let mut cursor = find.await?;
    let mut records = Vec::new();
    while let Some(doc) = cursor.try_next().await? {
        records.push(MemberRecordDto::from(doc));
    }
    Ok(records)
}

pub async fn list_records(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<RecordsQuery>,
) -> Result<Json<RecordsListResponse>, AppError> {
    let col = state.db.records_collection(&auth.village_id);
    let (summary, records) = tokio::try_join!(
        fetch_records_summary(&col),
        fetch_filtered_records(&col, &query),
    )?;

    Ok(Json(RecordsListResponse { records, summary }))
}

pub async fn get_record(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<MemberRecordDto>, AppError> {
    let oid = ObjectId::parse_str(&id)
        .map_err(|_| AppError::BadRequest("Invalid record ID".to_string()))?;

    let col = state.db.records_collection(&auth.village_id);
    let doc = col
        .find_one(doc! { "_id": oid, "village_id": &auth.village_id })
        .await?
        .ok_or_else(|| AppError::NotFound("Record not found in this village".to_string()))?;

    Ok(Json(MemberRecordDto::from(doc)))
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
    let col = state.db.records_collection(&auth.village_id);

    if col
        .find_one(doc! { "member_number": &member_number })
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(format!(
            "Member Number '{member_number}' already exists in {}",
            auth.village_name
        )));
    }

    let now = Utc::now();
    let doc = MemberRecordDoc {
        id: ObjectId::new(),
        village_id: auth.village_id.clone(),
        sl_no: payload.sl_no,
        member_number,
        member_name,
        milk_quantity_liters: (payload.milk_quantity_liters * 100.0).round() / 100.0,
        milch_animals_in_milk: payload.milch_animals_in_milk,
        milch_animals_dry: payload.milch_animals_dry,
        services: normalize_services(payload.services),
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

    col.insert_one(&doc).await?;
    Ok((StatusCode::CREATED, Json(MemberRecordDto::from(doc))))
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

    let col = state.db.records_collection(&auth.village_id);
    let existing = col
        .find_one(doc! { "_id": oid, "village_id": &auth.village_id })
        .await?
        .ok_or_else(|| AppError::NotFound("Record not found in this village".to_string()))?;

    if existing.member_number != member_number
        && col
            .find_one(doc! { "member_number": &member_number })
            .await?
            .is_some()
    {
        return Err(AppError::Conflict(format!(
            "Member Number '{member_number}' already exists in {}",
            auth.village_name
        )));
    }

    let updated = MemberRecordDoc {
        id: existing.id,
        village_id: existing.village_id,
        sl_no: payload.sl_no,
        member_number,
        member_name,
        milk_quantity_liters: (payload.milk_quantity_liters * 100.0).round() / 100.0,
        milch_animals_in_milk: payload.milch_animals_in_milk,
        milch_animals_dry: payload.milch_animals_dry,
        services: normalize_services(payload.services),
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

    col.replace_one(doc! { "_id": oid }, &updated).await?;
    Ok(Json(MemberRecordDto::from(updated)))
}

pub async fn delete_record(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let oid = ObjectId::parse_str(&id)
        .map_err(|_| AppError::BadRequest("Invalid record ID".to_string()))?;

    let col = state.db.records_collection(&auth.village_id);
    let res = col
        .delete_one(doc! { "_id": oid, "village_id": &auth.village_id })
        .await?;

    if res.deleted_count == 0 {
        return Err(AppError::NotFound("Record not found in this village".to_string()));
    }

    Ok(Json(serde_json::json!({ "deleted": true, "id": id })))
}

pub async fn bulk_delete_records(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<BulkDeleteRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let oids: Vec<ObjectId> = payload
        .ids
        .iter()
        .filter_map(|s| ObjectId::parse_str(s).ok())
        .collect();

    if oids.is_empty() {
        return Err(AppError::BadRequest("No valid record IDs provided".to_string()));
    }

    let col = state.db.records_collection(&auth.village_id);
    let res = col
        .delete_many(doc! {
            "_id": { "$in": oids },
            "village_id": &auth.village_id,
        })
        .await?;

    Ok(Json(serde_json::json!({ "deleted_count": res.deleted_count })))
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

fn parse_sheet_rows(
    sheet_name: &str,
    raw_rows: &[Vec<String>],
    existing_member_numbers: &HashSet<String>,
    matched_columns: &mut Vec<MatchedColumnInfo>,
    next_fallback_sl: &mut i64,
    skipped_rows: &mut usize,
) -> Vec<ImportRowCandidate> {
    if raw_rows.is_empty() {
        return Vec::new();
    }

    // Find best header row within first 12 rows
    let scan_limit = raw_rows.len().min(12);
    let mut best_header_idx: Option<usize> = None;
    let mut best_score = 0_usize;

    for (idx, row) in raw_rows.iter().take(scan_limit).enumerate() {
        let mut hits = 0_usize;
        let mut used_keys = HashSet::new();
        for (col_idx, cell) in row.iter().enumerate() {
            if !cell.trim().is_empty() {
                if let Some(meta) = match_column_by_header(cell, col_idx + 1) {
                    if used_keys.insert(meta.key) {
                        hits += 1;
                    }
                }
            }
        }
        if hits > best_score {
            best_score = hits;
            best_header_idx = Some(idx);
        }
    }

    let (header_row_idx, col_map): (Option<usize>, BTreeMap<usize, &'static str>) =
        if best_score >= 3 {
            let h_idx = best_header_idx.unwrap();
            let header_row = &raw_rows[h_idx];
            let mut map = BTreeMap::new();
            let mut used = HashSet::new();

            for (col_idx, cell) in header_row.iter().enumerate() {
                if let Some(meta) = match_column_by_header(cell, col_idx + 1) {
                    if !used.contains(meta.key) {
                        used.insert(meta.key);
                        map.insert(col_idx, meta.key);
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
                }
            }
            (Some(h_idx), map)
        } else {
            // Positional 1..=30 fallback when file has no header row
            let mut map = BTreeMap::new();
            for col in all_columns() {
                map.insert((col.column_no - 1) as usize, col.key);
            }
            (None, map)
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

        for (col_idx, key) in &col_map {
            let val = row.get(*col_idx).map(|s| s.trim()).unwrap_or("");
            match *key {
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
                    in_milk = val.parse::<f64>().ok().map(|v| v.max(0.0).round() as u32).unwrap_or(0);
                }
                "milch_animals_dry" => {
                    dry = val.parse::<f64>().ok().map(|v| v.max(0.0).round() as u32).unwrap_or(0);
                }
                service_key => {
                    svc_map.insert(service_key.to_string(), parse_service_cell(val));
                }
            }
        }

        // Skip summary/total rows at bottom of spreadsheets
        let name_lc = member_name.to_lowercase();
        let num_lc = member_number.to_lowercase();
        if name_lc == "total" || num_lc == "total" || (member_name.is_empty() && member_number.is_empty()) {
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

        let status = if existing_member_numbers.contains(&member_number) {
            "existing".to_string()
        } else {
            "new".to_string()
        };

        parsed.push(ImportRowCandidate {
            row_number: row_num,
            sheet_name: sheet_name.to_string(),
            sl_no: resolved_sl,
            member_number,
            member_name,
            milk_quantity_liters: (milk_qty * 100.0).round() / 100.0,
            milch_animals_in_milk: in_milk,
            milch_animals_dry: dry,
            services: normalize_services(Some(svc_map)),
            status,
            warnings,
        });
    }

    parsed
}

pub async fn import_preview(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> Result<Json<ImportPreviewResponse>, AppError> {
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
        return Err(AppError::BadRequest("Please attach an .xlsx, .xls, or .csv file".to_string()));
    }

    let col = state.db.records_collection(&auth.village_id);
    let mut existing_member_numbers = HashSet::new();
    let mut max_sl = 0_i64;
    let mut proj_cursor = col
        .clone_with_type::<Document>()
        .find(doc! {})
        .projection(doc! { "member_number": 1, "sl_no": 1, "_id": 0 })
        .await?;
    while let Some(doc) = proj_cursor.try_next().await? {
        if let Ok(num) = doc.get_str("member_number") {
            existing_member_numbers.insert(num.to_string());
        }
        let sl = match doc.get("sl_no") {
            Some(Bson::Int64(v)) => *v,
            Some(Bson::Int32(v)) => *v as i64,
            _ => 0,
        };
        if sl > max_sl {
            max_sl = sl;
        }
    }
    let next_sl = max_sl + 1;

    let filename_for_task = filename.clone();
    let parsed_result = tokio::task::spawn_blocking(move || -> Result<_, AppError> {
        let mut next_sl = next_sl;
        let mut sheets_detected = Vec::new();
        let mut matched_columns = Vec::new();
        let mut all_rows = Vec::new();
        let mut skipped_rows = 0_usize;

        let lower_name = filename_for_task.to_lowercase();
        if lower_name.ends_with(".csv") {
            let sheet_name = filename_for_task.clone();
            sheets_detected.push(sheet_name.clone());
            let mut rdr = csv::ReaderBuilder::new()
                .has_headers(false)
                .flexible(true)
                .from_reader(Cursor::new(&file_bytes));

            let mut matrix = Vec::new();
            for record in rdr.records() {
                let rec = record
                    .map_err(|e| AppError::BadRequest(format!("CSV parse error: {e}")))?;
                matrix.push(rec.iter().map(|s| s.trim().to_string()).collect());
            }

            all_rows.extend(parse_sheet_rows(
                &sheet_name,
                &matrix,
                &existing_member_numbers,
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

                    let label = format!("{filename_for_task} · {sheet_name}");
                    all_rows.extend(parse_sheet_rows(
                        &label,
                        &matrix,
                        &existing_member_numbers,
                        &mut matched_columns,
                        &mut next_sl,
                        &mut skipped_rows,
                    ));
                }
            }
        }

        let new_count = all_rows.iter().filter(|r| r.status == "new").count();
        let existing_count = all_rows.len() - new_count;

        Ok((
            sheets_detected,
            matched_columns,
            all_rows,
            new_count,
            existing_count,
            skipped_rows,
        ))
    })
    .await
    .map_err(|e| AppError::Internal(format!("Import parsing task failed: {e}")))??;

    let (sheets_detected, matched_columns, all_rows, new_count, existing_count, skipped_rows) =
        parsed_result;

    Ok(Json(ImportPreviewResponse {
        filename,
        sheets_detected,
        matched_columns,
        rows: all_rows,
        new_count,
        existing_count,
        skipped_rows,
    }))
}

pub async fn import_commit(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ImportCommitRequest>,
) -> Result<Json<ImportCommitResponse>, AppError> {
    let col = state.db.records_collection(&auth.village_id);
    let upsert_existing = payload.mode == "upsert";
    let now = Utc::now();

    let mut skipped = 0_usize;
    let mut valid_rows = Vec::with_capacity(payload.rows.len());
    let mut member_numbers_set = HashSet::new();

    for row in payload.rows {
        let member_number = row.member_number.trim().to_string();
        let member_name = row.member_name.trim().to_string();
        if member_number.is_empty() || member_name.is_empty() {
            skipped += 1;
            continue;
        }
        member_numbers_set.insert(member_number.clone());
        valid_rows.push((member_number, member_name, row));
    }

    let mut existing_by_number: HashMap<String, MemberRecordDoc> = HashMap::new();
    if !member_numbers_set.is_empty() {
        let numbers: Vec<String> = member_numbers_set.into_iter().collect();
        let mut cursor = col
            .find(doc! { "member_number": { "$in": numbers } })
            .await?;
        while let Some(doc) = cursor.try_next().await? {
            existing_by_number.insert(doc.member_number.clone(), doc);
        }
    }

    let mut to_insert: Vec<MemberRecordDoc> = Vec::new();
    let mut pending_insert_idx: HashMap<String, usize> = HashMap::new();
    let mut to_replace: Vec<(ObjectId, MemberRecordDoc)> = Vec::new();
    let mut pending_replace_idx: HashMap<String, usize> = HashMap::new();

    let mut updated = 0_usize;

    for (member_number, member_name, row) in valid_rows {
        if let Some(prev) = existing_by_number.get(&member_number) {
            if !upsert_existing {
                skipped += 1;
                continue;
            }
            let updated_doc = MemberRecordDoc {
                id: prev.id,
                village_id: prev.village_id.clone(),
                sl_no: row.sl_no,
                member_number: member_number.clone(),
                member_name,
                milk_quantity_liters: (row.milk_quantity_liters * 100.0).round() / 100.0,
                milch_animals_in_milk: row.milch_animals_in_milk,
                milch_animals_dry: row.milch_animals_dry,
                services: normalize_services(Some(row.services)),
                source_sheet: row.sheet_name,
                remarks: prev.remarks.clone(),
                created_by: prev.created_by.clone(),
                created_at: prev.created_at,
                updated_at: now,
            };
            if let Some(&idx) = pending_replace_idx.get(&member_number) {
                to_replace[idx].1 = updated_doc;
            } else {
                pending_replace_idx.insert(member_number, to_replace.len());
                to_replace.push((prev.id, updated_doc));
            }
            updated += 1;
        } else if let Some(&idx) = pending_insert_idx.get(&member_number) {
            if !upsert_existing {
                skipped += 1;
                continue;
            }
            let prev = &to_insert[idx];
            to_insert[idx] = MemberRecordDoc {
                id: prev.id,
                village_id: prev.village_id.clone(),
                sl_no: row.sl_no,
                member_number,
                member_name,
                milk_quantity_liters: (row.milk_quantity_liters * 100.0).round() / 100.0,
                milch_animals_in_milk: row.milch_animals_in_milk,
                milch_animals_dry: row.milch_animals_dry,
                services: normalize_services(Some(row.services)),
                source_sheet: row.sheet_name,
                remarks: None,
                created_by: prev.created_by.clone(),
                created_at: prev.created_at,
                updated_at: now,
            };
            updated += 1;
        } else {
            let new_doc = MemberRecordDoc {
                id: ObjectId::new(),
                village_id: auth.village_id.clone(),
                sl_no: row.sl_no,
                member_number: member_number.clone(),
                member_name,
                milk_quantity_liters: (row.milk_quantity_liters * 100.0).round() / 100.0,
                milch_animals_in_milk: row.milch_animals_in_milk,
                milch_animals_dry: row.milch_animals_dry,
                services: normalize_services(Some(row.services)),
                source_sheet: row.sheet_name,
                remarks: None,
                created_by: auth.username.clone(),
                created_at: now,
                updated_at: now,
            };
            pending_insert_idx.insert(member_number, to_insert.len());
            to_insert.push(new_doc);
        }
    }

    let inserted = to_insert.len();
    if !to_insert.is_empty() {
        col.insert_many(to_insert).await?;
    }

    if !to_replace.is_empty() {
        stream::iter(to_replace)
            .map(|(oid, doc)| {
                let col = col.clone();
                async move {
                    col.replace_one(doc! { "_id": oid }, doc)
                        .await
                        .map_err(AppError::from)
                }
            })
            .buffer_unordered(32)
            .try_collect::<Vec<_>>()
            .await?;
    }

    Ok(Json(ImportCommitResponse {
        inserted,
        updated,
        skipped,
    }))
}

async fn load_records_for_export(
    col: &Collection<MemberRecordDoc>,
    query: &ExportQuery,
) -> Result<Vec<MemberRecordDto>, AppError> {
    let filter = if let Some(ref ids_raw) = query.ids {
        let oids: Vec<ObjectId> = ids_raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .filter_map(|s| ObjectId::parse_str(s).ok())
            .collect();
        if oids.is_empty() {
            if ids_raw.split(',').any(|s| !s.trim().is_empty()) {
                return Ok(Vec::new());
            }
            doc! {}
        } else {
            doc! { "_id": { "$in": oids } }
        }
    } else {
        doc! {}
    };

    let options = FindOptions::builder().sort(doc! { "sl_no": 1 }).build();
    let mut cursor = col.find(filter).with_options(options).await?;
    let mut records = Vec::new();
    while let Some(doc) = cursor.try_next().await? {
        records.push(MemberRecordDto::from(doc));
    }
    Ok(records)
}

pub async fn export_csv(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<ExportQuery>,
) -> Result<impl IntoResponse, AppError> {
    let col = state.db.records_collection(&auth.village_id);
    let records = load_records_for_export(&col, &query).await?;

    let bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, AppError> {
        let mut wtr = csv::Writer::from_writer(Vec::new());
        let mut headers: Vec<String> = Vec::with_capacity(32);
        for col in CORE_COLUMNS {
            headers.push(format!("{}. {} ({})", col.column_no, col.label, col.tamil_label));
        }
        for col in SERVICE_COLUMNS {
            headers.push(format!("{}. {}", col.column_no, col.label));
        }
        headers.push("Source Sheet".to_string());
        headers.push("Remarks".to_string());

        wtr.write_record(&headers)
            .map_err(|e| AppError::Internal(format!("CSV header write failed: {e}")))?;

        for r in &records {
            let mut row: Vec<String> = Vec::with_capacity(32);
            row.push(r.sl_no.to_string());
            row.push(r.member_number.clone());
            row.push(r.member_name.clone());
            row.push(format!("{:.2}", r.milk_quantity_liters));
            row.push(r.milch_animals_in_milk.to_string());
            row.push(r.milch_animals_dry.to_string());
            for col in SERVICE_COLUMNS {
                let cell = match r.services.get(col.key) {
                    Some(entry) if entry.received => {
                        entry.detail.clone().unwrap_or_else(|| "Yes".to_string())
                    }
                    _ => String::new(),
                };
                row.push(cell);
            }
            row.push(r.source_sheet.clone());
            row.push(r.remarks.clone().unwrap_or_default());

            wtr.write_record(&row)
                .map_err(|e| AppError::Internal(format!("CSV row write failed: {e}")))?;
        }

        let mut bytes = vec![0xEF, 0xBB, 0xBF]; // UTF-8 BOM for clean Tamil rendering in Excel
        let inner = wtr
            .into_inner()
            .map_err(|e| AppError::Internal(format!("CSV flush failed: {e}")))?;
        bytes.extend(inner);
        Ok(bytes)
    })
    .await
    .map_err(|e| AppError::Internal(format!("CSV export task failed: {e}")))??;

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/csv; charset=utf-8"));
    let disp = format!(
        "attachment; filename=\"aavin-membadu-{}.csv\"",
        auth.village_id
    );
    resp_headers.insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_str(&disp).unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );

    Ok((resp_headers, bytes))
}

pub async fn export_xlsx(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<ExportQuery>,
) -> Result<impl IntoResponse, AppError> {
    let col = state.db.records_collection(&auth.village_id);
    let records = if query.template.unwrap_or(false) {
        Vec::new()
    } else {
        load_records_for_export(&col, &query).await?
    };

    let village_name = auth.village_name.clone();
    let society_code = auth.society_code.clone();
    let bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, AppError> {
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
        ws.set_name(&village_name)
            .map_err(|e| AppError::Internal(format!("Excel worksheet naming failed: {e}")))?;

        ws.merge_range(
            0,
            0,
            0,
            31,
            &format!(
                "Aavin Madurai – Membadu Database | {} ({}) | 30-Parameter Society Register",
                village_name, society_code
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
        ws.write_string_with_format(1, col_idx, "Source Sheet", &header_fmt)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        ws.write_string_with_format(1, col_idx + 1, "Remarks", &header_fmt)
            .map_err(|e| AppError::Internal(e.to_string()))?;

        for (r_idx, r) in records.iter().enumerate() {
            let row = (r_idx + 2) as u32;
            ws.write_number(row, 0, r.sl_no as f64)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            ws.write_string(row, 1, &r.member_number)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            ws.write_string(row, 2, &r.member_name)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            ws.write_number_with_format(row, 3, r.milk_quantity_liters, &num_fmt)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            ws.write_number(row, 4, r.milch_animals_in_milk as f64)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            ws.write_number(row, 5, r.milch_animals_dry as f64)
                .map_err(|e| AppError::Internal(e.to_string()))?;

            for (s_idx, col) in SERVICE_COLUMNS.iter().enumerate() {
                let c = (6 + s_idx) as u16;
                if let Some(entry) = r.services.get(col.key) {
                    if entry.received {
                        let val = entry.detail.as_deref().unwrap_or("Yes");
                        ws.write_string(row, c, val)
                            .map_err(|e| AppError::Internal(e.to_string()))?;
                    }
                }
            }

            ws.write_string(row, 30, &r.source_sheet)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            if let Some(ref rem) = r.remarks {
                ws.write_string(row, 31, rem)
                    .map_err(|e| AppError::Internal(e.to_string()))?;
            }
        }

        let _ = ws.set_freeze_panes(2, 3);
        ws.autofit();

        workbook
            .save_to_buffer()
            .map_err(|e| AppError::Internal(format!("Excel generation failed: {e}")))
    })
    .await
    .map_err(|e| AppError::Internal(format!("Excel export task failed: {e}")))??;

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static(
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
    );
    let disp = format!(
        "attachment; filename=\"aavin-membadu-{}.xlsx\"",
        auth.village_id
    );
    resp_headers.insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_str(&disp).unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );

    Ok((resp_headers, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn escape_regex_escapes_metacharacters() {
        assert_eq!(escape_regex("ram(1).xlsx+"), r"ram\(1\)\.xlsx\+");
        assert_eq!(escape_regex("plain_text"), "plain_text");
    }

    #[test]
    fn build_records_filter_translates_tabs_and_unknown_service() {
        let empty_q = RecordsQuery {
            search: None,
            service: None,
            category: None,
            source_sheet: None,
            tab: None,
            sort: None,
            order: None,
            limit: None,
            offset: None,
        };
        assert!(build_records_filter(&empty_q).is_empty());

        let high_yield_q = RecordsQuery {
            tab: Some("high_yield".to_string()),
            source_sheet: Some("Sheet1".to_string()),
            ..empty_q
        };
        let filter = build_records_filter(&high_yield_q);
        assert!(filter.contains_key("$and"));

        let unknown_svc_q = RecordsQuery {
            search: None,
            service: Some("not_a_real_key".to_string()),
            category: None,
            source_sheet: None,
            tab: None,
            sort: None,
            order: None,
            limit: None,
            offset: None,
        };
        let unknown_filter = build_records_filter(&unknown_svc_q);
        assert_eq!(
            unknown_filter,
            doc! { "_id": { "$exists": false } }
        );
    }
}
