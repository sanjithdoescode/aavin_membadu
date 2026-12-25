use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use mongodb::bson::{doc, oid::ObjectId};
use serde::{Deserialize, Serialize};

use crate::{
    auth::AuthUser,
    error::AppError,
    models::{CustomSchemeDoc, CustomSchemeDto},
    routes::records::load_custom_schemes,
    schema::{slugify_key, ColumnMeta, SERVICE_COLUMNS},
    AppState,
};

#[derive(Serialize)]
pub struct SchemesListResponse {
    pub core_services: &'static [ColumnMeta],
    pub custom_schemes: Vec<CustomSchemeDto>,
}

#[derive(Deserialize)]
pub struct CreateSchemeRequest {
    pub code: String,
    pub label: String,
    #[serde(default)]
    pub tamil_label: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub effective_from: String,
}

#[derive(Deserialize)]
pub struct UpdateSchemeRequest {
    pub label: String,
    #[serde(default)]
    pub tamil_label: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub effective_from: String,
    pub active: bool,
}

pub async fn list_schemes(
    _auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<Json<SchemesListResponse>, AppError> {
    let custom_schemes = load_custom_schemes(&state)
        .await?
        .into_iter()
        .map(CustomSchemeDto::from)
        .collect();
    Ok(Json(SchemesListResponse {
        core_services: SERVICE_COLUMNS,
        custom_schemes,
    }))
}

pub async fn create_scheme(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateSchemeRequest>,
) -> Result<(StatusCode, Json<CustomSchemeDto>), AppError> {
    auth.require_admin()?;
    let code = payload.code.trim().to_uppercase();
    let label = payload.label.trim().to_string();
    if code.is_empty() || label.is_empty() {
        return Err(AppError::BadRequest(
            "Scheme code and label are required".to_string(),
        ));
    }

    let slug = slugify_key(&label);
    let key = if slug.is_empty() {
        format!("custom_{}", slugify_key(&code))
    } else {
        format!("custom_{slug}")
    };

    if SERVICE_COLUMNS.iter().any(|c| c.key == key) {
        return Err(AppError::Conflict(
            "Key collides with a built-in 30-parameter service".to_string(),
        ));
    }

    let col = state.db.custom_schemes_collection();
    if col
        .find_one(doc! { "$or": [{ "key": &key }, { "code": &code }] })
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(format!(
            "Custom scheme with code '{code}' or similar label already exists"
        )));
    }

    let category = if payload.category.trim().is_empty() {
        "Other / Custom".to_string()
    } else {
        payload.category.trim().to_string()
    };

    let now = Utc::now();
    let doc = CustomSchemeDoc {
        id: ObjectId::new(),
        key,
        code,
        label,
        tamil_label: payload.tamil_label.trim().to_string(),
        category,
        description: payload.description.trim().to_string(),
        effective_from: if payload.effective_from.trim().is_empty() {
            now.format("%Y-%m-%d").to_string()
        } else {
            payload.effective_from.trim().to_string()
        },
        active: true,
        created_by: auth.username,
        created_at: now,
        updated_at: now,
    };

    col.insert_one(&doc).await?;
    state.cache.invalidate_metadata_and_schema();
    Ok((StatusCode::CREATED, Json(CustomSchemeDto::from(doc))))
}

pub async fn update_scheme(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateSchemeRequest>,
) -> Result<Json<CustomSchemeDto>, AppError> {
    auth.require_admin()?;
    let oid = ObjectId::parse_str(&id)
        .map_err(|_| AppError::BadRequest("Invalid scheme ID".to_string()))?;

    let label = payload.label.trim().to_string();
    if label.is_empty() {
        return Err(AppError::BadRequest("Scheme label is required".to_string()));
    }

    let col = state.db.custom_schemes_collection();
    let mut existing = col
        .find_one(doc! { "_id": oid })
        .await?
        .ok_or_else(|| AppError::NotFound("Custom scheme not found".to_string()))?;

    existing.label = label;
    existing.tamil_label = payload.tamil_label.trim().to_string();
    if !payload.category.trim().is_empty() {
        existing.category = payload.category.trim().to_string();
    }
    existing.description = payload.description.trim().to_string();
    if !payload.effective_from.trim().is_empty() {
        existing.effective_from = payload.effective_from.trim().to_string();
    }
    existing.active = payload.active;
    existing.updated_at = Utc::now();

    col.replace_one(doc! { "_id": oid }, &existing).await?;
    state.cache.invalidate_metadata_and_schema();
    Ok(Json(CustomSchemeDto::from(existing)))
}

pub async fn delete_scheme(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    auth.require_admin()?;
    let oid = ObjectId::parse_str(&id)
        .map_err(|_| AppError::BadRequest("Invalid scheme ID".to_string()))?;
    let res = state
        .db
        .custom_schemes_collection()
        .delete_one(doc! { "_id": oid })
        .await?;
    if res.deleted_count == 0 {
        return Err(AppError::NotFound("Custom scheme not found".to_string()));
    }
    state.cache.invalidate_metadata_and_schema();
    Ok(Json(serde_json::json!({ "deleted": true, "id": id })))
}
