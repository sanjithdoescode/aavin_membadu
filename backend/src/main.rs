mod auth;
mod config;
mod db;
mod error;
mod models;
mod routes;
mod schema;
mod seed;

use std::{net::SocketAddr, sync::Arc};

use axum::{
    extract::DefaultBodyLimit,
    http::{HeaderValue, Method},
    routing::{get, post},
    Router,
};
use tower_http::{compression::CompressionLayer, cors::CorsLayer, trace::TraceLayer};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::{config::AppConfig, db::Db};

pub struct AppState {
    pub config: AppConfig,
    pub db: Db,
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "aavin_membadu_backend=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = AppConfig::from_env();
    tracing::info!(
        mongodb_uri = %config.mongodb_uri,
        mongodb_db = %config.mongodb_db,
        port = config.port,
        "Starting Aavin Membadu Rust API"
    );

    let db = Db::connect(&config.mongodb_uri, &config.mongodb_db)
        .await
        .expect("Failed to connect to MongoDB");

    seed::run_seed(&db)
        .await
        .expect("Failed to seed Aavin Membadu villages");

    let cors_origins: Vec<HeaderValue> = config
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

    let state = Arc::new(AppState {
        config: config.clone(),
        db,
    });

    let app = Router::new()
        .route("/api/health", get(routes::auth::health))
        .route("/api/schema", get(routes::auth::get_schema))
        .route("/api/auth/login", post(routes::auth::login))
        .route("/api/auth/me", get(routes::auth::me))
        .route("/api/auth/change-password", post(routes::auth::change_password))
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
        .route(
            "/api/records/{id}",
            get(routes::records::get_record)
                .put(routes::records::update_record)
                .delete(routes::records::delete_record),
        )
        .route("/api/analytics", get(routes::analytics::get_analytics))
        .layer(CompressionLayer::new())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    tracing::info!("Listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Failed to bind TCP listener");
    axum::serve(listener, app)
        .await
        .expect("Axum server crashed");
}
