pub mod auth;
pub mod cache;
pub mod config;
pub mod db;
pub mod error;
pub mod models;
pub mod pdf;
pub mod routes;
pub mod schema;
pub mod seed;

use std::{sync::Arc, time::Instant};

use axum::{
    body::{to_bytes, Body},
    extract::{DefaultBodyLimit, Request},
    http::{
        header::{CONTENT_LENGTH, CONTENT_TYPE},
        HeaderName, HeaderValue, Method,
    },
    middleware::{self, Next},
    response::Response,
    routing::{delete, get, post, put},
    Router,
};
use mongodb::bson::{doc, oid::ObjectId};
use tower_http::{compression::CompressionLayer, cors::CorsLayer, trace::TraceLayer};
use tracing::Instrument;

use crate::{
    auth::LoginRateLimiter,
    cache::AppCache,
    config::AppConfig,
    db::Db,
    error::AppError,
    schema::VILLAGES,
};

pub struct AppState {
    pub config: AppConfig,
    pub db: Db,
    pub rate_limiter: LoginRateLimiter,
    pub cache: AppCache,
    pub heavy_job_semaphore: Arc<tokio::sync::Semaphore>,
}

/// Runs a CPU-intensive closure on Tokio's blocking thread pool while bounding
/// simultaneous execution via `semaphore`.
///
/// The permit is acquired before spawning and moved into the blocking closure so
/// it stays held for the full lifetime of the CPU task (including across request
/// cancellation) and is always released when the task completes or panics.
pub async fn run_heavy_blocking_with_semaphore<F, T>(
    semaphore: &Arc<tokio::sync::Semaphore>,
    task_name: &'static str,
    f: F,
) -> Result<T, AppError>
where
    F: FnOnce() -> Result<T, AppError> + Send + 'static,
    T: Send + 'static,
{
    let permit = semaphore
        .clone()
        .acquire_owned()
        .await
        .map_err(|e| AppError::Internal(format!("{task_name} semaphore closed: {e}")))?;

    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        f()
    })
    .await
    .map_err(|e| AppError::Internal(format!("{task_name} task failed: {e}")))?
}

impl AppState {
    pub async fn run_heavy_blocking<F, T>(
        &self,
        task_name: &'static str,
        f: F,
    ) -> Result<T, AppError>
    where
        F: FnOnce() -> Result<T, AppError> + Send + 'static,
        T: Send + 'static,
    {
        run_heavy_blocking_with_semaphore(&self.heavy_job_semaphore, task_name, f).await
    }
}

pub async fn init_app_state() -> Result<Arc<AppState>, AppError> {
    let config = AppConfig::from_env();
    init_app_state_with_config(config).await
}

pub async fn init_app_state_with_config(config: AppConfig) -> Result<Arc<AppState>, AppError> {
    tracing::info!(
        mongodb_db = %config.mongodb_db,
        port = config.port,
        max_concurrent_heavy_jobs = config.max_concurrent_heavy_jobs,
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
    let heavy_job_semaphore = Arc::new(tokio::sync::Semaphore::new(
        config.max_concurrent_heavy_jobs.max(1),
    ));

    Ok(Arc::new(AppState {
        config,
        db,
        rate_limiter,
        cache: AppCache::new(),
        heavy_job_semaphore,
    }))
}

#[derive(Clone, Debug)]
pub struct RequestId(pub String);

const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

fn is_valid_request_id(val: &str) -> bool {
    !val.is_empty()
        && val.len() <= 64
        && val.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

async fn request_id_middleware(mut req: Request, next: Next) -> Response {
    let request_id = req
        .headers()
        .get(&REQUEST_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| is_valid_request_id(v))
        .map(str::to_string)
        .unwrap_or_else(|| ObjectId::new().to_hex());

    req.extensions_mut().insert(RequestId(request_id.clone()));

    let method = req.method().clone();
    let uri = req.uri().to_string();
    let started = Instant::now();
    let span = tracing::info_span!("http_request", request_id = %request_id);

    let mut res = next.run(req).instrument(span).await;

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let status = res.status().as_u16();
    tracing::info!(
        request_id = %request_id,
        method = %method,
        uri = %uri,
        status,
        elapsed_ms,
        "HTTP request completed"
    );

    if let Ok(hv) = HeaderValue::from_str(&request_id) {
        res.headers_mut().insert(REQUEST_ID_HEADER, hv);
    }
    res
}

async fn inject_5xx_request_id(req: Request, next: Next) -> Response {
    let req_id = req.extensions().get::<RequestId>().map(|r| r.0.clone());
    let res = next.run(req).await;

    if !res.status().is_server_error() {
        return res;
    }

    let Some(id) = req_id else {
        return res;
    };

    let is_json = res
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.contains("application/json"));
    if !is_json {
        return res;
    }

    let (mut parts, body) = res.into_parts();
    let Ok(bytes) = to_bytes(body, 64 * 1024).await else {
        return Response::from_parts(
            parts,
            Body::from(format!(
                "{{\"error\":\"Internal server error\",\"code\":500,\"request_id\":\"{id}\"}}"
            )),
        );
    };

    if let Ok(mut json_val) = serde_json::from_slice::<serde_json::Value>(&bytes)
        && let Some(obj) = json_val.as_object_mut()
    {
        obj.entry("request_id")
            .or_insert_with(|| serde_json::Value::String(id));
        if let Ok(updated) = serde_json::to_vec(&json_val) {
            parts.headers.remove(CONTENT_LENGTH);
            return Response::from_parts(parts, Body::from(updated));
        }
    }

    Response::from_parts(parts, Body::from(bytes))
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
            axum::http::header::IF_NONE_MATCH,
            REQUEST_ID_HEADER,
        ])
        .expose_headers([REQUEST_ID_HEADER, axum::http::header::ETAG]);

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
        .layer(middleware::from_fn(inject_5xx_request_id))
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn(security_headers))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn(request_id_middleware))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::{Request, StatusCode}};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn test_router() -> Router {
        Router::new()
            .route("/ok", get(|| async { "ok" }))
            .route(
                "/boom",
                get(|| async { Result::<&'static str, AppError>::Err(AppError::Internal("secret db detail".into())) }),
            )
            .layer(middleware::from_fn(inject_5xx_request_id))
            .layer(middleware::from_fn(request_id_middleware))
    }

    #[tokio::test]
    async fn test_request_id_propagation_and_sanitized_5xx() {
        let app = test_router();

        // 1. Auto-generated X-Request-Id when missing
        let res = app
            .clone()
            .oneshot(Request::builder().uri("/ok").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let generated = res
            .headers()
            .get("x-request-id")
            .and_then(|v| v.to_str().ok())
            .unwrap();
        assert_eq!(generated.len(), 24);

        // 2. Valid caller-supplied X-Request-Id is preserved and attached to 5xx JSON body
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/boom")
                    .header("x-request-id", "trace-abc-123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(res.headers().get("x-request-id").unwrap(), "trace-abc-123");
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["code"], 500);
        assert_eq!(json["error"], "Internal server error");
        assert_eq!(json["request_id"], "trace-abc-123");

        // 3. Invalid caller-supplied X-Request-Id is replaced
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/ok")
                    .header("x-request-id", "bad id with spaces!")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let replaced = res.headers().get("x-request-id").unwrap().to_str().unwrap();
        assert_ne!(replaced, "bad id with spaces!");
        assert_eq!(replaced.len(), 24);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn run_heavy_blocking_bounds_concurrency_and_recovers_from_panic() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;

        let semaphore = Arc::new(tokio::sync::Semaphore::new(2));
        let active = Arc::new(AtomicUsize::new(0));
        let max_seen = Arc::new(AtomicUsize::new(0));

        let mut handles = Vec::new();
        for idx in 0..6 {
            let sem = semaphore.clone();
            let active = active.clone();
            let max_seen = max_seen.clone();
            handles.push(tokio::spawn(async move {
                run_heavy_blocking_with_semaphore(&sem, "test_job", move || {
                    let cur = active.fetch_add(1, Ordering::SeqCst) + 1;
                    max_seen.fetch_max(cur, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(30));
                    active.fetch_sub(1, Ordering::SeqCst);
                    Ok(idx)
                })
                .await
            }));
        }

        let mut results = Vec::new();
        for h in handles {
            results.push(h.await.expect("join handle").expect("heavy job ok"));
        }
        assert_eq!(results, vec![0, 1, 2, 3, 4, 5]);
        assert!(
            max_seen.load(Ordering::SeqCst) <= 2,
            "concurrency exceeded semaphore limit of 2"
        );
        assert_eq!(semaphore.available_permits(), 2);

        // Verify a panic inside spawn_blocking maps to AppError::Internal (500 JSON)
        // and still releases its semaphore permit.
        let panic_res: Result<(), AppError> =
            run_heavy_blocking_with_semaphore(&semaphore, "panic_job", || {
                panic!("simulated blocking panic");
            })
            .await;
        match panic_res {
            Err(AppError::Internal(msg)) => {
                assert!(
                    msg.contains("panic_job task failed"),
                    "unexpected error message: {msg}"
                );
            }
            other => panic!("expected AppError::Internal on panic, got {other:?}"),
        }
        assert_eq!(
            semaphore.available_permits(),
            2,
            "semaphore permit must be released after blocking panic"
        );

        // Subsequent job succeeds normally.
        let after = run_heavy_blocking_with_semaphore(&semaphore, "recovery_job", || Ok(42))
            .await
            .expect("job after panic should succeed");
        assert_eq!(after, 42);
    }
}
