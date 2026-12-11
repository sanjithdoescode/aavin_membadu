use std::{sync::Arc, time::Instant};

use axum::{
    extract::State,
    http::{header::CACHE_CONTROL, HeaderMap, HeaderValue},
    response::IntoResponse,
    Json,
};
use chrono::Utc;
use futures_util::TryStreamExt;
use mongodb::bson::doc;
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

pub async fn get_schema(State(state): State<Arc<AppState>>) -> Result<Json<SchemaResponse>, AppError> {
    let mut districts = Vec::new();
    let mut d_cur = state.db.districts_collection().find(doc! {}).await?;
    while let Some(d) = d_cur.try_next().await? {
        districts.push(d);
    }

    let mut unions = Vec::new();
    let mut u_cur = state.db.unions_collection().find(doc! {}).await?;
    while let Some(u) = u_cur.try_next().await? {
        unions.push(u);
    }

    let mut bmcs = Vec::new();
    let mut b_cur = state.db.bmcs_collection().find(doc! {}).await?;
    while let Some(b) = b_cur.try_next().await? {
        bmcs.push(b);
    }

    let mut villages: Vec<SchemaVillageItem> = Vec::new();
    let mut v_cur = state.db.villages_collection().find(doc! {}).await?;
    while let Some(v) = v_cur.try_next().await? {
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
    let _ = std::marker::PhantomData::<VillageDoc>;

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

    let mut custom_schemes = Vec::new();
    let mut cs_cur = state.db.custom_schemes_collection().find(doc! {}).await?;
    while let Some(cs) = cs_cur.try_next().await? {
        custom_schemes.push(CustomSchemeDto::from(cs));
    }
    custom_schemes.sort_by(|a, b| a.code.cmp(&b.code));

    Ok(Json(SchemaResponse {
        districts,
        unions,
        bmcs,
        villages,
        milk_societies,
        core_columns: CORE_COLUMNS,
        service_columns: SERVICE_COLUMNS,
        custom_schemes,
    }))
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
) -> Result<Json<VillageUserPublic>, AppError> {
    let user = state
        .db
        .users_collection()
        .find_one(doc! { "username": &auth.username })
        .await?
        .ok_or_else(|| AppError::Unauthorized("Account not found".to_string()))?;

    Ok(Json(VillageUserPublic::from(&user)))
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
