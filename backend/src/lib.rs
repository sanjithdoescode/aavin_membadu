pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod models;
pub mod pdf;
pub mod routes;
pub mod schema;
pub mod seed;

use std::sync::Arc;

use axum::{
    extract::{DefaultBodyLimit, Request},
    http::{HeaderName, HeaderValue, Method},
    middleware::{self, Next},
    response::Response,
    routing::{delete, get, post, put},
    Router,
};
use mongodb::bson::doc;
use tower_http::{compression::CompressionLayer, cors::CorsLayer, trace::TraceLayer};

use crate::{
    auth::LoginRateLimiter,
    config::AppConfig,
    db::Db,
    error::AppError,
    schema::VILLAGES,
};

pub struct AppState {
    pub config: AppConfig,
    pub db: Db,
    pub rate_limiter: LoginRateLimiter,
}

pub async fn init_app_state() -> Result<Arc<AppState>, AppError> {
    let config = AppConfig::from_env();
    init_app_state_with_config(config).await
}

pub async fn init_app_state_with_config(config: AppConfig) -> Result<Arc<AppState>, AppError> {
    tracing::info!(
        mongodb_db = %config.mongodb_db,
        port = config.port,
        "Initializing Aavin Membadu Rust API"
    );

    let db = Db::connect(&config.mongodb_uri, &config.mongodb_db).await?;

    let force_seed = std::env::var("FORCE_DB_INIT").is_ok_and(|v| v == "1" || v == "true");
    let existing_users = db.users_collection().count_documents(doc! {}).await?;
    let existing_societies = db.milk_societies_collection().count_documents(doc! {}).await?;
    if force_seed
        || existing_users < (VILLAGES.len() as u64 + 1)
        || existing_societies == 0
    {
        seed::run_seed(&db).await?;
    }

    let rate_limiter =
        LoginRateLimiter::new(config.login_max_attempts, config.login_window_secs);

    Ok(Arc::new(AppState {
        config,
        db,
        rate_limiter,
    }))
}

async fn security_headers(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    let static_headers: [(&str, &str); 7] = [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "strict-origin-when-cross-origin"),
        (
            "permissions-policy",
            "camera=(), microphone=(), geolocation=()",
        ),
        ("cross-origin-opener-policy", "same-origin"),
        (
            "strict-transport-security",
            "max-age=31536000; includeSubDomains",
        ),
        (
            "content-security-policy",
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; font-src 'self' https://fonts.gstatic.com; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'",
        ),
    ];
    for (name, val) in static_headers {
        if let (Ok(hn), Ok(hv)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(val),
        ) {
            headers.entry(hn).or_insert(hv);
        }
    }
    res
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let cors_origins: Vec<HeaderValue> = state
        .config
        .cors_origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();

    let cors = CorsLayer::new()
        .allow_origin(cors_origins)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            axum::http::header::AUTHORIZATION,
            axum::http::header::CONTENT_TYPE,
        ]);

    Router::new()
        .route("/api/health", get(routes::auth::health))
        .route("/api/schema", get(routes::auth::get_schema))
        .route("/api/auth/login", post(routes::auth::login))
        .route("/api/auth/me", get(routes::auth::me))
        .route("/api/auth/change-password", post(routes::auth::change_password))
        // Organization Hierarchy & Milk Societies
        .route("/api/org/hierarchy", get(routes::org::get_hierarchy))
        .route("/api/org/districts", post(routes::org::create_district))
        .route("/api/org/districts/{code}", delete(routes::org::delete_district))
        .route("/api/org/unions", post(routes::org::create_union))
        .route("/api/org/unions/{code}", delete(routes::org::delete_union))
        .route("/api/org/bmcs", post(routes::org::create_bmc))
        .route("/api/org/bmcs/{code}", delete(routes::org::delete_bmc))
        .route("/api/org/villages", post(routes::org::create_village))
        .route(
            "/api/org/societies",
            get(routes::org::list_societies).post(routes::org::create_society),
        )
        .route("/api/org/societies/{society_id}", delete(routes::org::delete_society))
        // Dynamic Custom Schemes
        .route(
            "/api/schemes",
            get(routes::schemes::list_schemes).post(routes::schemes::create_scheme),
        )
        .route(
            "/api/schemes/{id}",
            put(routes::schemes::update_scheme).delete(routes::schemes::delete_scheme),
        )
        // User Management (Admin)
        .route(
            "/api/users",
            get(routes::users::list_users).post(routes::users::create_user),
        )
        .route("/api/users/{id}/status", put(routes::users::update_user_status))
        .route("/api/users/{id}", delete(routes::users::delete_user))
        // Member Records, Import, Export (CSV, XLSX, PDF)
        .route(
            "/api/records",
            get(routes::records::list_records).post(routes::records::create_record),
        )
        .route(
            "/api/records/bulk-delete",
            post(routes::records::bulk_delete_records),
        )
        .route(
            "/api/records/import/preview",
            post(routes::records::import_preview).layer(DefaultBodyLimit::max(25 * 1024 * 1024)),
        )
        .route(
            "/api/records/import/commit",
            post(routes::records::import_commit).layer(DefaultBodyLimit::max(25 * 1024 * 1024)),
        )
        .route("/api/records/export/csv", get(routes::records::export_csv))
        .route("/api/records/export/xlsx", get(routes::records::export_xlsx))
        .route("/api/records/export/pdf", get(routes::records::export_pdf))
        .route(
            "/api/records/{id}",
            get(routes::records::get_record)
                .put(routes::records::update_record)
                .delete(routes::records::delete_record),
        )
        .route("/api/analytics", get(routes::analytics::get_analytics))
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn(security_headers))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
