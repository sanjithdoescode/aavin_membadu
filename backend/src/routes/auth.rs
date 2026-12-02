use std::sync::Arc;

use axum::{extract::State, Json};
use chrono::Utc;
use mongodb::bson::doc;
use serde::{Deserialize, Serialize};

use crate::{
    auth::{create_token, hash_password_async, verify_password_async, AuthUser},
    error::AppError,
    models::VillageUserPublic,
    schema::{CORE_COLUMNS, SERVICE_COLUMNS, VILLAGES},
    AppState,
};

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub service: &'static str,
    pub mongodb: &'static str,
}

pub async fn health(State(state): State<Arc<AppState>>) -> Result<Json<HealthResponse>, AppError> {
    state
        .db
        .database
        .run_command(doc! { "ping": 1 })
        .await?;

    Ok(Json(HealthResponse {
        status: "ok",
        service: "aavin-membadu",
        mongodb: "connected",
    }))
}

#[derive(Serialize)]
pub struct SchemaResponse {
    pub villages: &'static [crate::schema::VillageInfo],
    pub core_columns: &'static [crate::schema::ColumnMeta],
    pub service_columns: &'static [crate::schema::ColumnMeta],
}

pub async fn get_schema() -> Json<SchemaResponse> {
    Json(SchemaResponse {
        villages: VILLAGES,
        core_columns: CORE_COLUMNS,
        service_columns: SERVICE_COLUMNS,
    })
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
    Json(payload): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    let username = payload.username.trim().to_lowercase();
    if username.is_empty() || payload.password.is_empty() {
        return Err(AppError::BadRequest(
            "Login ID and password are required".to_string(),
        ));
    }

    let user = state
        .db
        .users_collection()
        .find_one(doc! { "username": &username })
        .await?
        .ok_or_else(|| AppError::Unauthorized("Invalid village login ID or password".to_string()))?;

    let valid = verify_password_async(payload.password, user.password_hash.clone()).await?;
    if !valid {
        return Err(AppError::Unauthorized(
            "Invalid village login ID or password".to_string(),
        ));
    }

    let token = create_token(&user, &state.config.jwt_secret)?;
    Ok(Json(LoginResponse {
        token,
        user: VillageUserPublic::from(&user),
    }))
}

pub async fn me(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<Json<VillageUserPublic>, AppError> {
    let user = state
        .db
        .users_collection()
        .find_one(doc! { "village_id": &auth.village_id })
        .await?
        .ok_or_else(|| AppError::Unauthorized("Village account not found".to_string()))?;

    Ok(Json(VillageUserPublic::from(&user)))
}

#[derive(Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Serialize)]
pub struct MessageResponse {
    pub message: String,
}

pub async fn change_password(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ChangePasswordRequest>,
) -> Result<Json<MessageResponse>, AppError> {
    if payload.new_password.trim().len() < 8 {
        return Err(AppError::BadRequest(
            "New password must be at least 8 characters".to_string(),
        ));
    }

    let users = state.db.users_collection();
    let user = users
        .find_one(doc! { "village_id": &auth.village_id })
        .await?
        .ok_or_else(|| AppError::NotFound("Village account not found".to_string()))?;

    if !verify_password_async(payload.current_password, user.password_hash.clone()).await? {
        return Err(AppError::Unauthorized(
            "Current password is incorrect".to_string(),
        ));
    }

    let new_hash = hash_password_async(payload.new_password).await?;
    users
        .update_one(
            doc! { "_id": user.id },
            doc! {
                "$set": {
                    "password_hash": new_hash,
                    "updated_at": Utc::now().to_rfc3339(),
                }
            },
        )
        .await?;

    Ok(Json(MessageResponse {
        message: format!("Password updated for {}", auth.village_name),
    }))
}
