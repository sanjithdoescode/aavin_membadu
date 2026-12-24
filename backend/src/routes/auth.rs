use std::{cell::Cell, future::Future, sync::Arc, time::Instant};

use axum::{
    body::Body,
    extract::State,
    http::{
        header::{CACHE_CONTROL, CONTENT_TYPE, ETAG, IF_NONE_MATCH, VARY},
        HeaderMap, HeaderValue, StatusCode,
    },
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use futures_util::TryStreamExt;
use mongodb::{
    bson::{doc, Bson, Document},
    Collection,
};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{create_token, extract_client_ip, hash_password_async, verify_password_async, AuthUser},
    error::AppError,
    models::{
        BmcDoc, CustomSchemeDto, DistrictDoc, MilkSocietyDoc, UnionDoc, VillageDoc,
        VillageUserPublic,
    },
    schema::{CORE_COLUMNS, SERVICE_COLUMNS, VILLAGES},
    AppState,
};

tokio::task_local! {
    static SCHEMA_FULL_SCAN_COUNT: Cell<usize>;
}

/// Runs an async block while counting how many times `get_schema` performs a full
/// metadata collection scan (cache miss). Useful for regression tests asserting
/// that matching `If-None-Match` requests return `304 Not Modified` with 0 full scans.
pub async fn with_schema_full_scan_counter<F, Fut, T>(f: F) -> (T, usize)
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = T>,
{
    SCHEMA_FULL_SCAN_COUNT
        .scope(Cell::new(0), async move {
            let res = f().await;
            let count = SCHEMA_FULL_SCAN_COUNT.with(|c| c.get());
            (res, count)
        })
        .await
}

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub service: &'static str,
    pub mongodb: &'static str,
    pub latency_ms: u64,
}

pub async fn health(State(state): State<Arc<AppState>>) -> Result<Json<HealthResponse>, AppError> {
    let started = Instant::now();
    state
        .db
        .database
        .run_command(doc! { "ping": 1 })
        .await?;
    let latency_ms = started.elapsed().as_millis() as u64;

    Ok(Json(HealthResponse {
        status: "ok",
        service: "aavin-membadu",
        mongodb: "connected",
        latency_ms,
    }))
}

#[derive(Serialize)]
pub struct SchemaVillageItem {
    pub id: String,
    pub name: String,
    pub tamil_name: String,
    pub society_code: String,
    pub district: String,
    pub district_code: String,
    pub union_code: String,
    pub bmc_code: String,
    pub default_username: String,
}

#[derive(Serialize)]
pub struct SchemaSocietyItem {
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
}

#[derive(Serialize)]
pub struct SchemaResponse {
    pub districts: Vec<DistrictDoc>,
    pub unions: Vec<UnionDoc>,
    pub bmcs: Vec<BmcDoc>,
    pub villages: Vec<SchemaVillageItem>,
    pub milk_societies: Vec<SchemaSocietyItem>,
    pub core_columns: &'static [crate::schema::ColumnMeta],
    pub service_columns: &'static [crate::schema::ColumnMeta],
    pub custom_schemes: Vec<CustomSchemeDto>,
}

/// Compute deterministic 64-bit FNV-1a digest for conditional ETag generation.
fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf29ce484222325;
    const PRIME: u64 = 0x100000001b3;
    let mut hash = OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

fn etag_matches(if_none_match: Option<&HeaderValue>, current_etag: &str) -> bool {
    let Some(raw) = if_none_match.and_then(|v| v.to_str().ok()) else {
        return false;
    };
    raw.split(',')
        .map(str::trim)
        .any(|candidate| candidate == "*" || candidate.strip_prefix("W/").unwrap_or(candidate) == current_etag)
}

fn bson_fingerprint_part(val: Option<&Bson>) -> String {
    match val {
        Some(Bson::String(s)) => s.clone(),
        Some(Bson::DateTime(dt)) => dt.timestamp_millis().to_string(),
        Some(Bson::ObjectId(oid)) => oid.to_hex(),
        Some(Bson::Int64(v)) => v.to_string(),
        Some(Bson::Int32(v)) => v.to_string(),
        _ => String::new(),
    }
}

async fn collection_fingerprint(col: Collection<Document>) -> Result<(i64, String, String), AppError> {
    let pipeline = vec![doc! {
        "$group": {
            "_id": Bson::Null,
            "count": { "$sum": 1 },
            "max_updated_at": { "$max": "$updated_at" },
            "max_id": { "$max": "$_id" },
        }
    }];
    let mut cur = col.aggregate(pipeline).await?;
    if let Some(doc) = cur.try_next().await? {
        let count = match doc.get("count") {
            Some(Bson::Int64(v)) => *v,
            Some(Bson::Int32(v)) => i64::from(*v),
            _ => 0,
        };
        let max_updated_at = bson_fingerprint_part(doc.get("max_updated_at"));
        let max_id = bson_fingerprint_part(doc.get("max_id"));
        Ok((count, max_updated_at, max_id))
    } else {
        Ok((0, String::new(), String::new()))
    }
}

pub async fn get_schema(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let db = &state.db.database;
    let (fp_d, fp_u, fp_b, fp_v, fp_s, fp_c) = tokio::try_join!(
        collection_fingerprint(db.collection::<Document>("districts")),
        collection_fingerprint(db.collection::<Document>("unions")),
        collection_fingerprint(db.collection::<Document>("bmcs")),
        collection_fingerprint(db.collection::<Document>("villages")),
        collection_fingerprint(db.collection::<Document>("milk_societies")),
        collection_fingerprint(db.collection::<Document>("custom_schemes")),
    )?;

    let fingerprint = format!(
        "v1|cc:{}|sc:{}|d:{}:{}:{}|u:{}:{}:{}|b:{}:{}:{}|v:{}:{}:{}|s:{}:{}:{}|c:{}:{}:{}",
        CORE_COLUMNS.len(),
        SERVICE_COLUMNS.len(),
        fp_d.0, fp_d.1, fp_d.2,
        fp_u.0, fp_u.1, fp_u.2,
        fp_b.0, fp_b.1, fp_b.2,
        fp_v.0, fp_v.1, fp_v.2,
        fp_s.0, fp_s.1, fp_s.2,
        fp_c.0, fp_c.1, fp_c.2,
    );
    let etag = format!("\"schema-{:016x}\"", fnv1a_64(fingerprint.as_bytes()));
    let etag_header = HeaderValue::from_str(&etag)
        .map_err(|err| AppError::Internal(format!("Invalid ETag header value: {err}")))?;

    if etag_matches(headers.get(IF_NONE_MATCH), &etag) {
        return Ok((
            StatusCode::NOT_MODIFIED,
            [
                (ETAG, etag_header),
                (CACHE_CONTROL, HeaderValue::from_static("no-cache")),
                (VARY, HeaderValue::from_static("Accept-Encoding")),
            ],
            Body::empty(),
        )
            .into_response());
    }

    let _ = SCHEMA_FULL_SCAN_COUNT.try_with(|c| c.set(c.get() + 1));

    let load_districts = async {
        let mut districts = Vec::new();
        let mut d_cur = state.db.districts_collection().find(doc! {}).await?;
        while let Some(d) = d_cur.try_next().await? {
            districts.push(d);
        }
        districts.sort_by(|a, b| a.code.cmp(&b.code));
        Ok::<_, AppError>(districts)
    };

    let load_unions = async {
        let mut unions = Vec::new();
        let mut u_cur = state.db.unions_collection().find(doc! {}).await?;
        while let Some(u) = u_cur.try_next().await? {
            unions.push(u);
        }
        unions.sort_by(|a, b| a.code.cmp(&b.code));
        Ok::<_, AppError>(unions)
    };

    let load_bmcs = async {
        let mut bmcs = Vec::new();
        let mut b_cur = state.db.bmcs_collection().find(doc! {}).await?;
        while let Some(b) = b_cur.try_next().await? {
            bmcs.push(b);
        }
        bmcs.sort_by(|a, b| a.code.cmp(&b.code));
        Ok::<_, AppError>(bmcs)
    };

    let load_villages = async {
        let mut villages: Vec<SchemaVillageItem> = Vec::new();
        let mut v_cur = state.db.villages_collection().find(doc! {}).await?;
        while let Some(v) = v_cur.try_next().await? {
            let _: &VillageDoc = &v;
            villages.push(SchemaVillageItem {
                id: v.id,
                name: v.name,
                tamil_name: v.tamil_name,
                society_code: v.society_code,
                district: v.district,
                district_code: v.district_code,
                union_code: v.union_code,
                bmc_code: v.bmc_code,
                default_username: v.default_username,
            });
        }
        if villages.is_empty() {
            villages = VILLAGES
                .iter()
                .map(|v| SchemaVillageItem {
                    id: v.id.to_string(),
                    name: v.name.to_string(),
                    tamil_name: v.tamil_name.to_string(),
                    society_code: v.society_code.to_string(),
                    district: v.district.to_string(),
                    district_code: v.district_code.to_string(),
                    union_code: v.union_code.to_string(),
                    bmc_code: v.bmc_code.to_string(),
                    default_username: v.default_username.to_string(),
                })
                .collect();
        }
        villages.sort_by(|a, b| a.id.cmp(&b.id));
        Ok::<_, AppError>(villages)
    };

    let load_milk_societies = async {
        let mut milk_societies: Vec<SchemaSocietyItem> = Vec::new();
        let mut s_cur = state.db.milk_societies_collection().find(doc! {}).await?;
        while let Some(s) = s_cur.try_next().await? {
            let _: &MilkSocietyDoc = &s;
            milk_societies.push(SchemaSocietyItem {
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
            });
        }
        milk_societies.sort_by(|a, b| a.code.cmp(&b.code));
        Ok::<_, AppError>(milk_societies)
    };

    let load_custom_schemes = async {
        let mut custom_schemes = Vec::new();
        let mut cs_cur = state.db.custom_schemes_collection().find(doc! {}).await?;
        while let Some(cs) = cs_cur.try_next().await? {
            custom_schemes.push(CustomSchemeDto::from(cs));
        }
        custom_schemes.sort_by(|a, b| a.code.cmp(&b.code));
        Ok::<_, AppError>(custom_schemes)
    };

    let (districts, unions, bmcs, villages, milk_societies, custom_schemes) = tokio::try_join!(
        load_districts,
        load_unions,
        load_bmcs,
        load_villages,
        load_milk_societies,
        load_custom_schemes,
    )?;

    let payload = SchemaResponse {
        districts,
        unions,
        bmcs,
        villages,
        milk_societies,
        core_columns: CORE_COLUMNS,
        service_columns: SERVICE_COLUMNS,
        custom_schemes,
    };

    let body_bytes = serde_json::to_vec(&payload)
        .map_err(|err| AppError::Internal(format!("Failed to serialize schema response: {err}")))?;

    Ok((
        StatusCode::OK,
        [
            (CONTENT_TYPE, HeaderValue::from_static("application/json")),
            (ETAG, etag_header),
            (CACHE_CONTROL, HeaderValue::from_static("no-cache")),
            (VARY, HeaderValue::from_static("Accept-Encoding")),
        ],
        Body::from(body_bytes),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub user: VillageUserPublic,
}

pub async fn login(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> Result<impl IntoResponse, AppError> {
    let username = payload.username.trim().to_lowercase();
    if username.is_empty() || payload.password.is_empty() {
        return Err(AppError::BadRequest(
            "Login ID and password are required".to_string(),
        ));
    }

    let ip = extract_client_ip(&headers);
    let ip_key = format!("ip:{ip}");
    let user_key = format!("user:{ip}:{username}");

    let ip_limit = state.rate_limiter.max_attempts().saturating_mul(4);
    if let Err(retry) = state.rate_limiter.check_allowed_with_limit(&ip_key, ip_limit) {
        return Err(AppError::TooManyRequests {
            message: format!("Too many failed login attempts. Try again in {retry} seconds."),
            retry_after_secs: retry,
        });
    }
    if let Err(retry) = state.rate_limiter.check_allowed(&user_key) {
        return Err(AppError::TooManyRequests {
            message: format!("Too many failed login attempts for this account. Try again in {retry} seconds."),
            retry_after_secs: retry,
        });
    }

    let user_opt = state
        .db
        .users_collection()
        .find_one(doc! { "username": &username })
        .await?;

    let Some(user) = user_opt else {
        state.rate_limiter.record_failure(&ip_key);
        state.rate_limiter.record_failure(&user_key);
        return Err(AppError::Unauthorized(
            "Invalid login ID or password".to_string(),
        ));
    };

    if !user.active {
        state.rate_limiter.record_failure(&ip_key);
        state.rate_limiter.record_failure(&user_key);
        return Err(AppError::Unauthorized("Account is deactivated".to_string()));
    }

    let valid = verify_password_async(payload.password, user.password_hash.clone()).await?;
    if !valid {
        state.rate_limiter.record_failure(&ip_key);
        state.rate_limiter.record_failure(&user_key);
        return Err(AppError::Unauthorized(
            "Invalid login ID or password".to_string(),
        ));
    }

    state.rate_limiter.reset(&ip_key);
    state.rate_limiter.reset(&user_key);

    let token = create_token(&user, &state.config.jwt_secret)?;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));

    Ok((
        resp_headers,
        Json(LoginResponse {
            token,
            user: VillageUserPublic::from(&user),
        }),
    ))
}

pub async fn me(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, AppError> {
    let user = state
        .db
        .users_collection()
        .find_one(doc! { "username": &auth.username })
        .await?
        .ok_or_else(|| AppError::Unauthorized("Account not found".to_string()))?;

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));

    Ok((resp_headers, Json(VillageUserPublic::from(&user))))
}

#[derive(Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Serialize)]
pub struct ChangePasswordResponse {
    pub message: String,
    pub token: String,
}

pub async fn change_password(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ChangePasswordRequest>,
) -> Result<impl IntoResponse, AppError> {
    if payload.new_password.trim().len() < 8 {
        return Err(AppError::BadRequest(
            "New password must be at least 8 characters".to_string(),
        ));
    }

    let users = state.db.users_collection();
    let mut user = users
        .find_one(doc! { "username": &auth.username })
        .await?
        .ok_or_else(|| AppError::NotFound("Account not found".to_string()))?;

    if !verify_password_async(payload.current_password, user.password_hash.clone()).await? {
        return Err(AppError::Unauthorized(
            "Current password is incorrect".to_string(),
        ));
    }

    let new_hash = hash_password_async(payload.new_password).await?;
    let new_tv = user.token_version.saturating_add(1);
    let now = Utc::now();
    users
        .update_one(
            doc! { "_id": user.id },
            doc! {
                "$set": {
                    "password_hash": &new_hash,
                    "token_version": new_tv as i64,
                    "updated_at": now.to_rfc3339(),
                }
            },
        )
        .await?;

    user.password_hash = new_hash;
    user.token_version = new_tv;
    user.updated_at = now;

    let token = create_token(&user, &state.config.jwt_secret)?;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));

    Ok((
        resp_headers,
        Json(ChangePasswordResponse {
            message: format!("Password updated for {}", auth.username),
            token,
        }),
    ))
}
