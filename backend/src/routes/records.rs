use std::{
    collections::{BTreeMap, HashSet},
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
use futures_util::TryStreamExt;
use mongodb::bson::{doc, oid::ObjectId};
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

async fn load_village_records(state: &AppState, village_id: &str) -> Result<Vec<MemberRecordDto>, AppError> {
    let col = state.db.records_collection(village_id);
    let mut cursor = col.find(doc! {}).await?;
    let mut docs = Vec::new();
    while let Some(doc) = cursor.try_next().await? {
        docs.push(MemberRecordDto::from(doc));
    }
    Ok(docs)
}

fn build_summary(all_records: &[MemberRecordDto]) -> RecordsSummary {
    let mut total_milk = 0.0;
    let mut total_in_milk = 0_u64;
    let mut total_dry = 0_u64;
    let mut total_services_availed = 0_usize;
    let mut max_sl = 0_i64;
    let mut sheets = HashSet::new();

    for r in all_records {
        total_milk += r.milk_quantity_liters;
        total_in_milk += r.milch_animals_in_milk as u64;
        total_dry += r.milch_animals_dry as u64;
        total_services_availed += r.services_count;
        if r.sl_no > max_sl {
            max_sl = r.sl_no;
        }
        if !r.source_sheet.trim().is_empty() {
            sheets.insert(r.source_sheet.clone());
        }
    }

    let mut source_sheets: Vec<String> = sheets.into_iter().collect();
    source_sheets.sort();

    RecordsSummary {
        total_records: all_records.len(),
        total_milk_liters: (total_milk * 100.0).round() / 100.0,
        total_in_milk,
        total_dry,
        total_services_availed,
        next_sl_no: max_sl + 1,
        source_sheets,
    }
}

pub async fn list_records(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<RecordsQuery>,
) -> Result<Json<RecordsListResponse>, AppError> {
    let all_records = load_village_records(&state, &auth.village_id).await?;
    let summary = build_summary(&all_records);

    let search_q = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    let service_filter = query
        .service
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "all");

    let category_filter = query
        .category
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "all");

    let sheet_filter = query
        .source_sheet
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "all");

    let tab_filter = query.tab.as_deref().unwrap_or("all");

    let mut filtered: Vec<MemberRecordDto> = all_records
        .into_iter()
        .filter(|r| match tab_filter {
            "high_yield" => r.milk_quantity_liters >= 80.0,
            "in_milk" => r.milch_animals_in_milk > 0,
            "multi_service" => r.services_count >= 5,
            _ => true,
        })
        .filter(|r| {
            if let Some(svc) = service_filter {
                r.services.get(svc).is_some_and(|e| e.received)
            } else {
                true
            }
        })
        .filter(|r| {
            if let Some(cat) = category_filter {
                SERVICE_COLUMNS
                    .iter()
                    .filter(|c| c.category == cat)
                    .any(|c| r.services.get(c.key).is_some_and(|e| e.received))
            } else {
                true
            }
        })
        .filter(|r| {
            if let Some(sheet) = sheet_filter {
                r.source_sheet == sheet
            } else {
                true
            }
        })
        .filter(|r| {
            if let Some(ref q) = search_q {
                r.member_name.to_lowercase().contains(q)
                    || r.member_number.to_lowercase().contains(q)
                    || r.sl_no.to_string().contains(q)
                    || r.source_sheet.to_lowercase().contains(q)
                    || r.remarks
                        .as_deref()
                        .is_some_and(|rem| rem.to_lowercase().contains(q))
                    || r.services.values().any(|s| {
                        s.detail
                            .as_deref()
                            .is_some_and(|d| d.to_lowercase().contains(q))
                    })
            } else {
                true
            }
        })
        .collect();

    let sort_key = query.sort.as_deref().unwrap_or("sl_no");
    let desc = query.order.as_deref().unwrap_or("asc") == "desc";

    filtered.sort_by(|a, b| {
        let ord = match sort_key {
            "name" => a
                .member_name
                .to_lowercase()
                .cmp(&b.member_name.to_lowercase()),
            "member_number" => a
                .member_number
                .to_lowercase()
                .cmp(&b.member_number.to_lowercase()),
            "milk" => a
                .milk_quantity_liters
                .partial_cmp(&b.milk_quantity_liters)
                .unwrap_or(std::cmp::Ordering::Equal),
            "in_milk" => a.milch_animals_in_milk.cmp(&b.milch_animals_in_milk),
            "dry" => a.milch_animals_dry.cmp(&b.milch_animals_dry),
            "services" => a.services_count.cmp(&b.services_count),
            "updated" => a.updated_at.cmp(&b.updated_at),
            _ => a.sl_no.cmp(&b.sl_no),
        };
        if desc {
            ord.reverse()
        } else {
            ord
        }
    });

    Ok(Json(RecordsListResponse {
        records: filtered,
        summary,
    }))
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

    let existing_records = load_village_records(&state, &auth.village_id).await?;
    let existing_member_numbers: HashSet<String> = existing_records
        .iter()
        .map(|r| r.member_number.clone())
        .collect();
    let mut next_sl = existing_records.iter().map(|r| r.sl_no).max().unwrap_or(0) + 1;

    let mut sheets_detected = Vec::new();
    let mut matched_columns = Vec::new();
    let mut all_rows = Vec::new();
    let mut skipped_rows = 0_usize;

    let lower_name = filename.to_lowercase();
    if lower_name.ends_with(".csv") {
        let sheet_name = filename.clone();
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

                let label = format!("{filename} · {sheet_name}");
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

    let mut inserted = 0_usize;
    let mut updated = 0_usize;
    let mut skipped = 0_usize;

    for row in payload.rows {
        let member_number = row.member_number.trim().to_string();
        let member_name = row.member_name.trim().to_string();
        if member_number.is_empty() || member_name.is_empty() {
            skipped += 1;
            continue;
        }

        let existing = col
            .find_one(doc! { "member_number": &member_number })
            .await?;

        if let Some(prev) = existing {
            if !upsert_existing {
                skipped += 1;
                continue;
            }
            let updated_doc = MemberRecordDoc {
                id: prev.id,
                village_id: prev.village_id,
                sl_no: row.sl_no,
                member_number,
                member_name,
                milk_quantity_liters: (row.milk_quantity_liters * 100.0).round() / 100.0,
                milch_animals_in_milk: row.milch_animals_in_milk,
                milch_animals_dry: row.milch_animals_dry,
                services: normalize_services(Some(row.services)),
                source_sheet: row.sheet_name,
                remarks: prev.remarks,
                created_by: prev.created_by,
                created_at: prev.created_at,
                updated_at: now,
            };
            col.replace_one(doc! { "_id": prev.id }, &updated_doc).await?;
            updated += 1;
        } else {
            let new_doc = MemberRecordDoc {
                id: ObjectId::new(),
                village_id: auth.village_id.clone(),
                sl_no: row.sl_no,
                member_number,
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
            col.insert_one(new_doc).await?;
            inserted += 1;
        }
    }

    Ok(Json(ImportCommitResponse {
        inserted,
        updated,
        skipped,
    }))
}

fn filter_for_export(mut records: Vec<MemberRecordDto>, query: &ExportQuery) -> Vec<MemberRecordDto> {
    if let Some(ref ids_raw) = query.ids {
        let wanted: HashSet<&str> = ids_raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if !wanted.is_empty() {
            records.retain(|r| wanted.contains(r.id.as_str()));
        }
    }
    records.sort_by_key(|r| r.sl_no);
    records
}

pub async fn export_csv(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<ExportQuery>,
) -> Result<impl IntoResponse, AppError> {
    let records = filter_for_export(load_village_records(&state, &auth.village_id).await?, &query);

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
    let records = if query.template.unwrap_or(false) {
        Vec::new()
    } else {
        filter_for_export(load_village_records(&state, &auth.village_id).await?, &query)
    };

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
    ws.set_name(&auth.village_name)
        .map_err(|e| AppError::Internal(format!("Excel worksheet naming failed: {e}")))?;

    ws.merge_range(
        0,
        0,
        0,
        31,
        &format!(
            "Aavin Madurai – Membadu Database | {} ({}) | 30-Parameter Society Register",
            auth.village_name, auth.society_code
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

    let bytes = workbook
        .save_to_buffer()
        .map_err(|e| AppError::Internal(format!("Excel generation failed: {e}")))?;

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
}
