use std::{collections::BTreeMap, sync::Arc};

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use futures_util::{stream, StreamExt, TryStreamExt};
use mongodb::bson::{doc, oid::ObjectId, Document};
use serde::{Deserialize, Serialize};

use crate::{
    auth::AuthUser,
    cache::{record_bmcs_db_query, record_districts_db_query, record_unions_db_query},
    db::society_id_existence_projection,
    error::AppError,
    models::{BmcDoc, DistrictDoc, MilkSocietyDoc, UnionDoc, VillageDoc},
    routes::records::{
        bson_f64, bson_u64, load_all_villages, load_societies_for_villages,
        MULTI_VILLAGE_CONCURRENCY,
    },
    schema::{slugify_key, validate_slug_id},
    AppState,
};

#[derive(Serialize)]
pub struct DistrictDto {
    pub id: String,
    pub code: String,
    pub name: String,
    pub tamil_name: String,
    pub unions_count: usize,
    pub bmcs_count: usize,
    pub villages_count: usize,
    pub societies_count: usize,
}

#[derive(Serialize)]
pub struct UnionDto {
    pub id: String,
    pub code: String,
    pub name: String,
    pub district_codes: Vec<String>,
    pub bmcs_count: usize,
    pub societies_count: usize,
}

#[derive(Serialize)]
pub struct BmcDto {
    pub id: String,
    pub code: String,
    pub name: String,
    pub district_code: String,
    pub union_code: String,
    pub villages_count: usize,
    pub societies_count: usize,
}

#[derive(Serialize)]
pub struct VillageOrgDto {
    pub id: String,
    pub name: String,
    pub tamil_name: String,
    pub society_code: String,
    pub district: String,
    pub district_code: String,
    pub union_code: String,
    pub bmc_code: String,
    pub societies_count: usize,
    pub members_count: usize,
    pub total_milk_liters: f64,
}

#[derive(Serialize)]
pub struct MilkSocietyDto {
    pub id: String,
    pub society_id: String,
    pub code: String,
    pub name: String,
    pub tamil_name: String,
    pub village_id: String,
    pub village_name: String,
    pub bmc_code: String,
    pub union_code: String,
    pub district_code: String,
    pub active: bool,
    pub members_count: usize,
    pub total_milk_liters: f64,
    pub in_milk_animals: u64,
    pub dry_animals: u64,
    pub services_availed: usize,
}

#[derive(Serialize)]
pub struct OrgHierarchyResponse {
    pub districts: Vec<DistrictDto>,
    pub unions: Vec<UnionDto>,
    pub bmcs: Vec<BmcDto>,
    pub villages: Vec<VillageOrgDto>,
    pub milk_societies: Vec<MilkSocietyDto>,
}

#[derive(Deserialize)]
pub struct SocietyQuery {
    pub village_id: Option<String>,
}

async fn compute_society_stats(
    state: &AppState,
    village_ids: &[String],
    society_filter: Option<&str>,
) -> Result<BTreeMap<String, (usize, f64, u64, u64, usize)>, AppError> {
    let mut base_pipeline = Vec::with_capacity(2);
    if let Some(sf) = society_filter {
        base_pipeline.push(doc! { "$match": { "society_id": sf } });
    }
    base_pipeline.push(doc! {
        "$group": {
            "_id": { "$ifNull": ["$society_id", ""] },
            "members": { "$sum": 1 },
            "total_milk": { "$sum": "$milk_quantity_liters" },
            "in_milk": { "$sum": "$milch_animals_in_milk" },
            "dry": { "$sum": "$milch_animals_dry" },
            "services_count": { "$sum": "$services_count" },
        }
    });

    let per_village: Vec<Vec<Document>> = stream::iter(village_ids.iter().cloned())
        .map(|vid| {
            let db = state.db.database.clone();
            let pipeline = base_pipeline.clone();
            async move {
                let col = db.collection::<Document>(&format!("records_{vid}"));
                let mut cur = col.aggregate(pipeline).await?;
                let mut rows = Vec::new();
                while let Some(doc) = cur.try_next().await? {
                    rows.push(doc);
                }
                Ok::<_, AppError>(rows)
            }
        })
        .buffered(MULTI_VILLAGE_CONCURRENCY)
        .try_collect()
        .await?;

    let mut stats: BTreeMap<String, (usize, f64, u64, u64, usize)> = BTreeMap::new();
    for rows in per_village {
        for row in rows {
            let sid = row.get_str("_id").unwrap_or_default().to_string();
            let entry = stats.entry(sid).or_insert((0, 0.0, 0, 0, 0));
            entry.0 += bson_u64(&row, "members") as usize;
            entry.1 += bson_f64(&row, "total_milk");
            entry.2 += bson_u64(&row, "in_milk");
            entry.3 += bson_u64(&row, "dry");
            entry.4 += bson_u64(&row, "services_count") as usize;
        }
    }
    Ok(stats)
}

async fn load_scoped_milk_societies(
    state: &AppState,
    scoped_village_ids: &[String],
    auth: &AuthUser,
) -> Result<Vec<MilkSocietyDoc>, AppError> {
    if scoped_village_ids.is_empty() {
        return Ok(Vec::new());
    }
    let society_filter = if auth.is_society_user() {
        let Some(sid) = auth.society_id.as_deref() else {
            return Ok(Vec::new());
        };
        Some(sid)
    } else {
        None
    };

    let societies = load_societies_for_villages(state, scoped_village_ids).await?;
    Ok(societies
        .into_iter()
        .filter(|s| society_filter.is_none_or(|sid| s.society_id == sid))
        .collect())
}

async fn load_all_bmcs(state: &AppState) -> Result<Vec<BmcDoc>, AppError> {
    if let Some(cached) = state.cache.get_bmcs() {
        return Ok(cached);
    }
    record_bmcs_db_query();
    let mut bmcs = Vec::new();
    let mut b_cur = state.db.bmcs_collection().find(doc! {}).await?;
    while let Some(b) = b_cur.try_next().await? {
        bmcs.push(b);
    }
    state.cache.set_bmcs(bmcs.clone());
    Ok(bmcs)
}

async fn load_all_unions(state: &AppState) -> Result<Vec<UnionDoc>, AppError> {
    if let Some(cached) = state.cache.get_unions() {
        return Ok(cached);
    }
    record_unions_db_query();
    let mut unions = Vec::new();
    let mut u_cur = state.db.unions_collection().find(doc! {}).await?;
    while let Some(u) = u_cur.try_next().await? {
        unions.push(u);
    }
    state.cache.set_unions(unions.clone());
    Ok(unions)
}

async fn load_all_districts(state: &AppState) -> Result<Vec<DistrictDoc>, AppError> {
    if let Some(cached) = state.cache.get_districts() {
        return Ok(cached);
    }
    record_districts_db_query();
    let mut districts = Vec::new();
    let mut d_cur = state.db.districts_collection().find(doc! {}).await?;
    while let Some(d) = d_cur.try_next().await? {
        districts.push(d);
    }
    state.cache.set_districts(districts.clone());
    Ok(districts)
}

pub async fn get_hierarchy(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<Json<OrgHierarchyResponse>, AppError> {
    let all_villages = load_all_villages(&state).await?;
    let all_village_ids: Vec<String> = all_villages.iter().map(|v| v.id.clone()).collect();
    let scoped_village_ids = auth.resolve_scope_villages(None, &all_village_ids)?;
    let society_filter = if auth.is_society_user() {
        auth.society_id.as_deref()
    } else {
        None
    };

    let (soc_stats, societies_raw, bmcs_raw, unions_raw, districts_raw) = tokio::try_join!(
        compute_society_stats(&state, &scoped_village_ids, society_filter),
        load_scoped_milk_societies(&state, &scoped_village_ids, &auth),
        load_all_bmcs(&state),
        load_all_unions(&state),
        load_all_districts(&state),
    )?;

    let milk_societies: Vec<MilkSocietyDto> = societies_raw
        .into_iter()
        .map(|s| {
            let (members, milk, im, dry, svcs) = soc_stats
                .get(&s.society_id)
                .copied()
                .unwrap_or((0, 0.0, 0, 0, 0));
            MilkSocietyDto {
                id: s.id.to_hex(),
                society_id: s.society_id,
                code: s.code,
                name: s.name,
                tamil_name: s.tamil_name,
                village_id: s.village_id,
                village_name: s.village_name,
                bmc_code: s.bmc_code,
                union_code: s.union_code,
                district_code: s.district_code,
                active: s.active,
                members_count: members,
                total_milk_liters: (milk * 100.0).round() / 100.0,
                in_milk_animals: im,
                dry_animals: dry,
                services_availed: svcs,
            }
        })
        .collect();

    let villages: Vec<VillageOrgDto> = all_villages
        .into_iter()
        .filter(|v| auth.is_admin() || v.id == auth.village_id)
        .map(|v| {
            let matching: Vec<&MilkSocietyDto> = milk_societies
                .iter()
                .filter(|s| s.village_id == v.id)
                .collect();
            let members_count = matching.iter().map(|s| s.members_count).sum();
            let total_milk_liters: f64 = matching.iter().map(|s| s.total_milk_liters).sum();
            VillageOrgDto {
                id: v.id,
                name: v.name,
                tamil_name: v.tamil_name,
                society_code: v.society_code,
                district: v.district,
                district_code: v.district_code,
                union_code: v.union_code,
                bmc_code: v.bmc_code,
                societies_count: matching.len(),
                members_count,
                total_milk_liters: (total_milk_liters * 100.0).round() / 100.0,
            }
        })
        .collect();

    let bmcs: Vec<BmcDto> = bmcs_raw
        .into_iter()
        .map(|b| {
            let v_cnt = villages.iter().filter(|v| v.bmc_code == b.code).count();
            let s_cnt = milk_societies.iter().filter(|s| s.bmc_code == b.code).count();
            BmcDto {
                id: b.id.to_hex(),
                code: b.code,
                name: b.name,
                district_code: b.district_code,
                union_code: b.union_code,
                villages_count: v_cnt,
                societies_count: s_cnt,
            }
        })
        .collect();

    let unions: Vec<UnionDto> = unions_raw
        .into_iter()
        .map(|u| {
            let b_cnt = bmcs.iter().filter(|b| b.union_code == u.code).count();
            let s_cnt = milk_societies.iter().filter(|s| s.union_code == u.code).count();
            UnionDto {
                id: u.id.to_hex(),
                code: u.code,
                name: u.name,
                district_codes: u.district_codes,
                bmcs_count: b_cnt,
                societies_count: s_cnt,
            }
        })
        .collect();

    let districts: Vec<DistrictDto> = districts_raw
        .into_iter()
        .map(|d| {
            let u_cnt = unions
                .iter()
                .filter(|u| u.district_codes.contains(&d.code))
                .count();
            let b_cnt = bmcs.iter().filter(|b| b.district_code == d.code).count();
            let v_cnt = villages.iter().filter(|v| v.district_code == d.code).count();
            let s_cnt = milk_societies
                .iter()
                .filter(|s| s.district_code == d.code)
                .count();
            DistrictDto {
                id: d.id.to_hex(),
                code: d.code,
                name: d.name,
                tamil_name: d.tamil_name,
                unions_count: u_cnt,
                bmcs_count: b_cnt,
                villages_count: v_cnt,
                societies_count: s_cnt,
            }
        })
        .collect();

    Ok(Json(OrgHierarchyResponse {
        districts,
        unions,
        bmcs,
        villages,
        milk_societies,
    }))
}

#[derive(Deserialize)]
pub struct CreateDistrictRequest {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub tamil_name: String,
}

pub async fn create_district(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateDistrictRequest>,
) -> Result<(StatusCode, Json<DistrictDoc>), AppError> {
    auth.require_admin()?;
    let code = payload.code.trim().to_uppercase();
    let name = payload.name.trim().to_string();
    if code.is_empty() || name.is_empty() {
        return Err(AppError::BadRequest(
            "District code and name are required".to_string(),
        ));
    }
    let col = state.db.districts_collection();
    if col.find_one(doc! { "code": &code }).await?.is_some() {
        return Err(AppError::Conflict(format!("District code '{code}' already exists")));
    }
    let now = Utc::now();
    let doc = DistrictDoc {
        id: ObjectId::new(),
        code,
        name,
        tamil_name: payload.tamil_name.trim().to_string(),
        created_by: auth.username,
        created_at: now,
        updated_at: now,
    };
    col.insert_one(&doc).await?;
    state.cache.invalidate_metadata_and_schema();
    Ok((StatusCode::CREATED, Json(doc)))
}

pub async fn delete_district(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    auth.require_admin()?;
    let code = code.trim().to_uppercase();
    if state
        .db
        .villages_collection()
        .find_one(doc! { "district_code": &code })
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(
            "Cannot delete district that still has villages assigned".to_string(),
        ));
    }
    let res = state
        .db
        .districts_collection()
        .delete_one(doc! { "code": &code })
        .await?;
    if res.deleted_count == 0 {
        return Err(AppError::NotFound("District not found".to_string()));
    }
    state.cache.invalidate_metadata_and_schema();
    Ok(Json(serde_json::json!({ "deleted": true, "code": code })))
}

#[derive(Deserialize)]
pub struct CreateUnionRequest {
    pub code: String,
    pub name: String,
    pub district_codes: Vec<String>,
}

pub async fn create_union(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateUnionRequest>,
) -> Result<(StatusCode, Json<UnionDoc>), AppError> {
    auth.require_admin()?;
    let code = payload.code.trim().to_uppercase();
    let name = payload.name.trim().to_string();
    let district_codes: Vec<String> = payload
        .district_codes
        .into_iter()
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .collect();
    if code.is_empty() || name.is_empty() || district_codes.is_empty() {
        return Err(AppError::BadRequest(
            "Union code, name, and at least one district are required".to_string(),
        ));
    }
    let col = state.db.unions_collection();
    if col.find_one(doc! { "code": &code }).await?.is_some() {
        return Err(AppError::Conflict(format!("Union code '{code}' already exists")));
    }
    let now = Utc::now();
    let doc = UnionDoc {
        id: ObjectId::new(),
        code,
        name,
        district_codes,
        created_by: auth.username,
        created_at: now,
        updated_at: now,
    };
    col.insert_one(&doc).await?;
    state.cache.invalidate_metadata_and_schema();
    Ok((StatusCode::CREATED, Json(doc)))
}

pub async fn delete_union(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    auth.require_admin()?;
    let code = code.trim().to_uppercase();
    if state
        .db
        .bmcs_collection()
        .find_one(doc! { "union_code": &code })
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(
            "Cannot delete union that still has BMCs assigned".to_string(),
        ));
    }
    let res = state
        .db
        .unions_collection()
        .delete_one(doc! { "code": &code })
        .await?;
    if res.deleted_count == 0 {
        return Err(AppError::NotFound("Union not found".to_string()));
    }
    state.cache.invalidate_metadata_and_schema();
    Ok(Json(serde_json::json!({ "deleted": true, "code": code })))
}

#[derive(Deserialize)]
pub struct CreateBmcRequest {
    pub code: String,
    pub name: String,
    pub district_code: String,
    pub union_code: String,
}

pub async fn create_bmc(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateBmcRequest>,
) -> Result<(StatusCode, Json<BmcDoc>), AppError> {
    auth.require_admin()?;
    let code = payload.code.trim().to_uppercase();
    let name = payload.name.trim().to_string();
    let district_code = payload.district_code.trim().to_uppercase();
    let union_code = payload.union_code.trim().to_uppercase();
    if code.is_empty() || name.is_empty() || district_code.is_empty() || union_code.is_empty() {
        return Err(AppError::BadRequest(
            "BMC code, name, district, and union are required".to_string(),
        ));
    }
    let col = state.db.bmcs_collection();
    if col.find_one(doc! { "code": &code }).await?.is_some() {
        return Err(AppError::Conflict(format!("BMC code '{code}' already exists")));
    }
    let now = Utc::now();
    let doc = BmcDoc {
        id: ObjectId::new(),
        code,
        name,
        district_code,
        union_code,
        created_by: auth.username,
        created_at: now,
        updated_at: now,
    };
    col.insert_one(&doc).await?;
    state.cache.invalidate_metadata_and_schema();
    Ok((StatusCode::CREATED, Json(doc)))
}

pub async fn delete_bmc(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    auth.require_admin()?;
    let code = code.trim().to_uppercase();
    if state
        .db
        .milk_societies_collection()
        .find_one(doc! { "bmc_code": &code })
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(
            "Cannot delete BMC that still has societies assigned".to_string(),
        ));
    }
    let res = state
        .db
        .bmcs_collection()
        .delete_one(doc! { "code": &code })
        .await?;
    if res.deleted_count == 0 {
        return Err(AppError::NotFound("BMC not found".to_string()));
    }
    state.cache.invalidate_metadata_and_schema();
    Ok(Json(serde_json::json!({ "deleted": true, "code": code })))
}

#[derive(Deserialize)]
pub struct CreateVillageRequest {
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub tamil_name: String,
    pub society_code: String,
    pub district_code: String,
    pub union_code: String,
    pub bmc_code: String,
}

pub async fn create_village(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateVillageRequest>,
) -> Result<(StatusCode, Json<VillageDoc>), AppError> {
    auth.require_admin()?;
    let name = payload.name.trim().to_string();
    let id = payload
        .id
        .as_deref()
        .map(slugify_key)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| slugify_key(&name));

    if name.is_empty() || !validate_slug_id(&id) || id == "all" {
        return Err(AppError::BadRequest(
            "Valid village name and slug ID are required".to_string(),
        ));
    }

    let col = state.db.villages_collection();
    if col.find_one(doc! { "id": &id }).await?.is_some() {
        return Err(AppError::Conflict(format!("Village '{id}' already exists")));
    }

    let district_code = payload.district_code.trim().to_uppercase();
    let district_name = state
        .db
        .districts_collection()
        .find_one(doc! { "code": &district_code })
        .await?
        .map(|d| d.name)
        .unwrap_or_else(|| district_code.clone());

    let now = Utc::now();
    let doc = VillageDoc {
        id_oid: ObjectId::new(),
        id: id.clone(),
        name,
        tamil_name: payload.tamil_name.trim().to_string(),
        society_code: payload.society_code.trim().to_uppercase(),
        district: district_name,
        district_code,
        union_code: payload.union_code.trim().to_uppercase(),
        bmc_code: payload.bmc_code.trim().to_uppercase(),
        default_username: id.clone(),
        created_at: now,
        updated_at: now,
    };
    col.insert_one(&doc).await?;
    state.db.ensure_record_indexes(&id).await?;
    state.cache.invalidate_metadata_and_schema();
    Ok((StatusCode::CREATED, Json(doc)))
}

pub async fn list_societies(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<SocietyQuery>,
) -> Result<Json<Vec<MilkSocietyDto>>, AppError> {
    let all_villages = load_all_villages(&state).await?;
    let all_ids: Vec<String> = all_villages.iter().map(|v| v.id.clone()).collect();
    let scoped = auth.resolve_scope_villages(query.village_id.as_deref(), &all_ids)?;
    let society_filter = if auth.is_society_user() {
        auth.society_id.as_deref()
    } else {
        None
    };

    let (soc_stats, societies_raw) = tokio::try_join!(
        compute_society_stats(&state, &scoped, society_filter),
        load_scoped_milk_societies(&state, &scoped, &auth),
    )?;

    let items: Vec<MilkSocietyDto> = societies_raw
        .into_iter()
        .map(|s| {
            let (members, milk, im, dry, svcs) = soc_stats
                .get(&s.society_id)
                .copied()
                .unwrap_or((0, 0.0, 0, 0, 0));
            MilkSocietyDto {
                id: s.id.to_hex(),
                society_id: s.society_id,
                code: s.code,
                name: s.name,
                tamil_name: s.tamil_name,
                village_id: s.village_id,
                village_name: s.village_name,
                bmc_code: s.bmc_code,
                union_code: s.union_code,
                district_code: s.district_code,
                active: s.active,
                members_count: members,
                total_milk_liters: (milk * 100.0).round() / 100.0,
                in_milk_animals: im,
                dry_animals: dry,
                services_availed: svcs,
            }
        })
        .collect();
    Ok(Json(items))
}

#[derive(Deserialize)]
pub struct CreateSocietyRequest {
    pub village_id: Option<String>,
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub tamil_name: String,
}

pub async fn create_society(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateSocietyRequest>,
) -> Result<(StatusCode, Json<MilkSocietyDto>), AppError> {
    if auth.is_society_user() {
        return Err(AppError::Forbidden(
            "Society-scoped operators cannot create new milk societies".to_string(),
        ));
    }

    let all_villages = load_all_villages(&state).await?;
    let all_ids: Vec<String> = all_villages.iter().map(|v| v.id.clone()).collect();
    let target_village_id = auth.resolve_target_village(payload.village_id.as_deref(), &all_ids)?;
    let village = all_villages
        .into_iter()
        .find(|v| v.id == target_village_id)
        .ok_or_else(|| AppError::BadRequest("Village not found".to_string()))?;

    let code = payload.code.trim().to_uppercase();
    let name = payload.name.trim().to_string();
    if code.is_empty() || name.is_empty() {
        return Err(AppError::BadRequest(
            "Milk society code and name are required".to_string(),
        ));
    }

    let society_id = slugify_key(&code).replace('_', "-");
    if !validate_slug_id(&society_id) {
        return Err(AppError::BadRequest("Invalid society code format".to_string()));
    }

    let col = state.db.milk_societies_collection();
    if col
        .find_one(doc! { "$or": [{ "society_id": &society_id }, { "code": &code }] })
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(format!(
            "Milk society '{code}' already exists"
        )));
    }

    let now = Utc::now();
    let doc = MilkSocietyDoc {
        id: ObjectId::new(),
        society_id: society_id.clone(),
        code: code.clone(),
        name: name.clone(),
        tamil_name: payload.tamil_name.trim().to_string(),
        village_id: village.id.clone(),
        village_name: village.name.clone(),
        bmc_code: village.bmc_code,
        union_code: village.union_code,
        district_code: village.district_code,
        active: true,
        created_by: auth.username,
        created_at: now,
        updated_at: now,
    };
    col.insert_one(&doc).await?;
    state.cache.invalidate_metadata_and_schema();

    Ok((
        StatusCode::CREATED,
        Json(MilkSocietyDto {
            id: doc.id.to_hex(),
            society_id: doc.society_id,
            code: doc.code,
            name: doc.name,
            tamil_name: doc.tamil_name,
            village_id: doc.village_id,
            village_name: doc.village_name,
            bmc_code: doc.bmc_code,
            union_code: doc.union_code,
            district_code: doc.district_code,
            active: doc.active,
            members_count: 0,
            total_milk_liters: 0.0,
            in_milk_animals: 0,
            dry_animals: 0,
            services_availed: 0,
        }),
    ))
}

pub async fn delete_society(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(society_id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    if auth.is_society_user() {
        return Err(AppError::Forbidden(
            "Society-scoped operators cannot delete milk societies".to_string(),
        ));
    }

    let col = state.db.milk_societies_collection();
    let soc = col
        .find_one(doc! { "society_id": &society_id })
        .await?
        .ok_or_else(|| AppError::NotFound("Milk society not found".to_string()))?;

    if !auth.is_admin() && soc.village_id != auth.village_id {
        return Err(AppError::Forbidden(
            "Cannot delete a milk society outside your village".to_string(),
        ));
    }

    let rec_col = state.db.records_raw_collection(&soc.village_id);
    if rec_col
        .find_one(doc! { "society_id": &society_id })
        .projection(society_id_existence_projection())
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(
            "Cannot delete milk society that still contains producer records".to_string(),
        ));
    }

    col.delete_one(doc! { "_id": soc.id }).await?;
    state.cache.invalidate_metadata_and_schema();
    Ok(Json(serde_json::json!({ "deleted": true, "society_id": society_id })))
}
