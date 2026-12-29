use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use futures_util::TryStreamExt;
use mongodb::bson::{doc, oid::ObjectId};
use serde::Deserialize;

use crate::{
    auth::{hash_password_async, AuthUser},
    error::AppError,
    models::{VillageUserDoc, VillageUserPublic},
    schema::{DEFAULT_DISTRICT_CODE, DEFAULT_UNION_CODE},
    AppState,
};

#[derive(Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    pub role: String, // "admin" | "village_user" | "society_user"
    #[serde(default)]
    pub village_id: Option<String>,
    #[serde(default)]
    pub society_id: Option<String>,
}

#[derive(Deserialize)]
pub struct UpdateUserStatusRequest {
    pub active: bool,
}

pub async fn list_users(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<VillageUserPublic>>, AppError> {
    auth.require_admin()?;
    let mut cur = state.db.users_collection().find(doc! {}).await?;
    let mut users = Vec::new();
    while let Some(u) = cur.try_next().await? {
        users.push(VillageUserPublic::from(&u));
    }
    users.sort_by(|a, b| a.role.cmp(&b.role).then(a.username.cmp(&b.username)));
    Ok(Json(users))
}

pub async fn create_user(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateUserRequest>,
) -> Result<(StatusCode, Json<VillageUserPublic>), AppError> {
    auth.require_admin()?;
    let username = payload.username.trim().to_lowercase();
    if username.is_empty() || username.len() < 3 {
        return Err(AppError::BadRequest(
            "Username must be at least 3 characters".to_string(),
        ));
    }
    if payload.password.trim().len() < 8 {
        return Err(AppError::BadRequest(
            "Password must be at least 8 characters".to_string(),
        ));
    }

    let role = payload.role.trim().to_string();
    if !matches!(role.as_str(), "admin" | "village_user" | "society_user") {
        return Err(AppError::BadRequest(
            "Role must be 'admin', 'village_user', or 'society_user'".to_string(),
        ));
    }

    let users_col = state.db.users_collection();
    if users_col
        .find_one(doc! { "username": &username })
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(format!(
            "Username '{username}' already exists"
        )));
    }

    let (village_id, village_name, village_name_tamil, society_code, society_id, society_name, district_code, union_code) =
        if role == "admin" {
            (
                "all".to_string(),
                "Madurai Union (All Villages)".to_string(),
                "மதுரை பால் உற்பத்தியாளர் ஒன்றியம்".to_string(),
                DEFAULT_UNION_CODE.to_string(),
                None,
                None,
                Some(DEFAULT_DISTRICT_CODE.to_string()),
                Some(DEFAULT_UNION_CODE.to_string()),
            )
        } else {
            let vid = payload
                .village_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::BadRequest("Village selection is required".to_string()))?;

            let village = state
                .db
                .villages_collection()
                .find_one(doc! { "id": vid })
                .await?
                .ok_or_else(|| AppError::BadRequest(format!("Unknown village '{vid}'")))?;

            if role == "society_user" {
                let sid = payload
                    .society_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        AppError::BadRequest(
                            "Milk society selection is required for society users".to_string(),
                        )
                    })?;
                let soc = state
                    .db
                    .milk_societies_collection()
                    .find_one(doc! { "society_id": sid, "village_id": vid })
                    .await?
                    .ok_or_else(|| {
                        AppError::BadRequest(
                            "Selected milk society was not found under this village".to_string(),
                        )
                    })?;
                (
                    village.id,
                    village.name,
                    village.tamil_name,
                    soc.code,
                    Some(soc.society_id),
                    Some(soc.name),
                    Some(village.district_code),
                    Some(village.union_code),
                )
            } else {
                (
                    village.id,
                    village.name,
                    village.tamil_name,
                    village.society_code,
                    None,
                    None,
                    Some(village.district_code),
                    Some(village.union_code),
                )
            }
        };

    let now = Utc::now();
    let password_hash = hash_password_async(payload.password).await?;
    let doc = VillageUserDoc {
        id: ObjectId::new(),
        username,
        password_hash,
        role,
        village_id,
        village_name,
        village_name_tamil,
        society_code,
        society_id,
        society_name,
        district_code,
        union_code,
        active: true,
        token_version: 0,
        created_at: now,
        updated_at: now,
    };

    users_col.insert_one(&doc).await?;
    state.cache.invalidate_auth_user(&doc.username);
    Ok((StatusCode::CREATED, Json(VillageUserPublic::from(&doc))))
}

pub async fn update_user_status(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateUserStatusRequest>,
) -> Result<Json<VillageUserPublic>, AppError> {
    auth.require_admin()?;
    let oid = ObjectId::parse_str(&id)
        .map_err(|_| AppError::BadRequest("Invalid user ID".to_string()))?;

    let col = state.db.users_collection();
    let mut target = col
        .find_one(doc! { "_id": oid })
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    if target.username == auth.username && !payload.active {
        return Err(AppError::BadRequest(
            "You cannot deactivate your own active administrator session".to_string(),
        ));
    }

    target.active = payload.active;
    if !payload.active {
        target.token_version = target.token_version.saturating_add(1);
    }
    target.updated_at = Utc::now();

    col.replace_one(doc! { "_id": oid }, &target).await?;
    state.cache.invalidate_auth_user(&target.username);
    Ok(Json(VillageUserPublic::from(&target)))
}

pub async fn delete_user(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    auth.require_admin()?;
    let oid = ObjectId::parse_str(&id)
        .map_err(|_| AppError::BadRequest("Invalid user ID".to_string()))?;

    let col = state.db.users_collection();
    let target = col
        .find_one(doc! { "_id": oid })
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    if target.username == auth.username {
        return Err(AppError::BadRequest(
            "Cannot delete your own administrator account".to_string(),
        ));
    }

    col.delete_one(doc! { "_id": oid }).await?;
    state.cache.invalidate_auth_user(&target.username);
    Ok(Json(serde_json::json!({ "deleted": true, "id": id })))
}
