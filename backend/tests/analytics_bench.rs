use std::{
    collections::BTreeMap,
    time::Instant,
};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
    Router,
};
use chrono::Utc;
use futures_util::TryStreamExt;
use http_body_util::BodyExt;
use mongodb::bson::{doc, oid::ObjectId};
use serde_json::{json, Value};
use tower::ServiceExt;

use aavin_membadu_backend::{
    build_router,
    config::AppConfig,
    init_app_state_with_config,
    models::{CustomSchemeDoc, MemberRecordDoc, ServiceEntry},
    schema::SERVICE_COLUMNS,
};

async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    payload: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        builder = builder.header("authorization", format!("Bearer {t}"));
    }
    let body_bytes = if let Some(val) = payload {
        builder = builder.header("content-type", "application/json");
        serde_json::to_vec(&val).expect("serialize json")
    } else {
        Vec::new()
    };
    let req = builder
        .body(Body::from(body_bytes))
        .expect("valid request");
    let res = app.clone().oneshot(req).await.expect("oneshot failed");
    let status = res.status();
    let bytes = res
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes();
    let parsed = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("valid json")
    };
    (status, parsed)
}

fn summarize_ms(mut samples: Vec<f64>) -> (f64, f64, f64, f64) {
    samples.sort_by(|a, b| a.total_cmp(b));
    let n = samples.len();
    let min = samples[0];
    let median = if n.is_multiple_of(2) {
        (samples[n / 2 - 1] + samples[n / 2]) / 2.0
    } else {
        samples[n / 2]
    };
    let mean = samples.iter().sum::<f64>() / n as f64;
    let p95_idx = ((n as f64 * 0.95).ceil() as usize).saturating_sub(1).min(n - 1);
    let p95 = samples[p95_idx];
    (min, median, mean, p95)
}

/// Repeatable benchmark for `GET /api/analytics` across a multi-village dataset
/// with sparse services and 30 active custom schemes.
///
/// Run with:
/// `MONGODB_URI=mongodb://127.0.0.1:27017 cargo test --release --test analytics_bench -- --ignored --nocapture`
#[tokio::test]
#[ignore]
async fn bench_get_analytics_sparse_services_and_custom_schemes() {
    let pid = std::process::id();
    let db_name = format!("aavin_membadu_bench_{pid}");
    let mongodb_uri =
        std::env::var("MONGODB_URI").unwrap_or_else(|_| "mongodb://127.0.0.1:27017".to_string());

    let config = AppConfig {
        port: 0,
        mongodb_uri,
        mongodb_db: db_name,
        jwt_secret: "bench-jwt-secret-key-32bytes-minimum".to_string(),
        cors_origins: vec!["http://127.0.0.1:5173".to_string()],
        login_max_attempts: 100,
        login_window_secs: 60,
        max_concurrent_heavy_jobs: aavin_membadu_backend::config::default_max_concurrent_heavy_jobs(),
    };

    let state = init_app_state_with_config(config)
        .await
        .expect("Failed to connect to MongoDB");
    let app = build_router(state.clone());
    let drop_db = state.db.database.clone();

    let admin_pw = std::env::var("ADMIN_DEFAULT_PASSWORD")
        .ok()
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| "Aavin@Admin2026".to_string());
    let (st, login_body) = send_json(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({ "username": "admin", "password": admin_pw })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let token = login_body["token"].as_str().unwrap().to_string();

    // Add 30 active custom schemes so total service keys = 24 + 30 = 54.
    let now = Utc::now();
    let custom_schemes: Vec<CustomSchemeDoc> = (1..=30)
        .map(|i| CustomSchemeDoc {
            id: ObjectId::new(),
            code: format!("BENCH-CS-{i:02}"),
            key: format!("bench_scheme_{i:02}"),
            label: format!("Benchmark Scheme {i:02}"),
            tamil_label: format!("திட்டம் {i:02}"),
            category: "Custom Benchmark".to_string(),
            description: String::new(),
            effective_from: String::new(),
            active: true,
            created_by: "bench".to_string(),
            created_at: now,
            updated_at: now,
        })
        .collect();
    state
        .db
        .custom_schemes_collection()
        .insert_many(&custom_schemes)
        .await
        .unwrap();
    state.cache.invalidate_all();

    // Load villages and societies.
    let mut v_cur = state.db.villages_collection().find(doc! {}).await.unwrap();
    let mut village_ids = Vec::new();
    while let Some(v) = v_cur.try_next().await.unwrap() {
        village_ids.push(v.id);
    }

    let records_per_village = 2_000_usize;
    let built_in_keys: Vec<&str> = SERVICE_COLUMNS.iter().map(|c| c.key).collect();

    for vid in &village_ids {
        let mut s_cur = state
            .db
            .milk_societies_collection()
            .find(doc! { "village_id": vid })
            .await
            .unwrap();
        let mut socs = Vec::new();
        while let Some(s) = s_cur.try_next().await.unwrap() {
            socs.push(s);
        }
        if socs.is_empty() {
            continue;
        }

        let mut batch = Vec::with_capacity(records_per_village);
        for idx in 0..records_per_village {
            let soc = &socs[idx % socs.len()];
            // Sparse: 2 or 3 received services out of 54 total keys.
            let mut services = BTreeMap::new();
            let k1 = built_in_keys[idx % built_in_keys.len()];
            services.insert(
                k1.to_string(),
                ServiceEntry {
                    received: true,
                    detail: Some("25 kg".to_string()),
                },
            );
            let k2 = built_in_keys[(idx * 7 + 3) % built_in_keys.len()];
            services.insert(
                k2.to_string(),
                ServiceEntry {
                    received: true,
                    detail: None,
                },
            );
            if idx % 3 == 0 {
                let cs = &custom_schemes[idx % custom_schemes.len()];
                services.insert(
                    cs.key.clone(),
                    ServiceEntry {
                        received: true,
                        detail: Some("eligible".to_string()),
                    },
                );
            }

            let mut doc = MemberRecordDoc {
                id: ObjectId::new(),
                village_id: vid.clone(),
                society_id: soc.society_id.clone(),
                society_name: soc.name.clone(),
                society_code: soc.code.clone(),
                sl_no: 100_000 + idx as i64,
                member_number: format!("BENCH-{vid}-{idx:05}"),
                member_name: format!("Bench Member {idx}"),
                milk_quantity_liters: ((idx % 180) as f64) + 1.5,
                milch_animals_in_milk: (idx % 6) as u32 + 1,
                milch_animals_dry: (idx % 3) as u32,
                services_count: 0,
                received_services: Vec::new(),
                search_tokens: Vec::new(),
                services,
                source_sheet: "BenchSheet".to_string(),
                remarks: None,
                created_by: "bench".to_string(),
                created_at: now,
                updated_at: now,
            };
            doc.refresh_materialized_fields();
            batch.push(doc);
        }

        state
            .db
            .records_collection(vid)
            .insert_many(&batch)
            .await
            .unwrap();
    }

    let warmup = 5;
    let iters = 25;

    for (label, uri) in [
        ("union_all_villages", "/api/analytics"),
        ("single_village", "/api/analytics?village_id=thirumanagalam"),
    ] {
        let mut last_body = Value::Null;
        for _ in 0..warmup {
            let (st, body) = send_json(&app, Method::GET, uri, Some(&token), None).await;
            assert_eq!(st, StatusCode::OK);
            last_body = body;
        }

        let mut samples_ms = Vec::with_capacity(iters);
        for _ in 0..iters {
            let t0 = Instant::now();
            let (st, body) = send_json(&app, Method::GET, uri, Some(&token), None).await;
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(st, StatusCode::OK);
            last_body = body;
            samples_ms.push(elapsed_ms);
        }

        let (min, median, mean, p95) = summarize_ms(samples_ms);
        let total_members = last_body["total_members"].as_u64().unwrap_or(0);
        let service_keys = last_body["service_adoption"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(0);
        let total_allocs = last_body["total_service_allocations"].as_u64().unwrap_or(0);
        println!(
            "[BENCH] {label}: members={total_members} service_keys={service_keys} allocs={total_allocs} | min={min:.2}ms median={median:.2}ms mean={mean:.2}ms p95={p95:.2}ms"
        );
    }

    let _ = drop_db.drop().await;
}
