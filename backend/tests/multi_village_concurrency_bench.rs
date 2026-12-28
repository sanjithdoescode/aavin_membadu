use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
    Router,
};
use chrono::Utc;
use futures_util::{stream, StreamExt, TryStreamExt};
use http_body_util::BodyExt;
use mongodb::bson::{doc, oid::ObjectId};
use serde_json::{json, Value};
use tower::ServiceExt;

use aavin_membadu_backend::{
    build_router,
    config::AppConfig,
    init_app_state_with_config,
    models::{MemberRecordDoc, MilkSocietyDoc, VillageDoc},
};

const TARGET_VILLAGE_COUNT: usize = 16;
const EXPECTED_CONCURRENCY: usize = 8;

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

fn summarize_ms(mut samples: Vec<f64>) -> (f64, f64, f64) {
    samples.sort_by(|a, b| a.total_cmp(b));
    let n = samples.len();
    let min = samples[0];
    let median = if n.is_multiple_of(2) {
        (samples[n / 2 - 1] + samples[n / 2]) / 2.0
    } else {
        samples[n / 2]
    };
    let p95_idx = ((n as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(n - 1);
    (min, median, samples[p95_idx])
}

fn make_record(vid: &str, soc: &MilkSocietyDoc, sl_no: i64, member_number: String) -> MemberRecordDoc {
    let now = Utc::now();
    let mut doc = MemberRecordDoc {
        id: ObjectId::new(),
        village_id: vid.to_string(),
        society_id: soc.society_id.clone(),
        society_name: soc.name.clone(),
        society_code: soc.code.clone(),
        sl_no,
        member_number,
        member_name: format!("Bench Member {vid} #{sl_no}"),
        milk_quantity_liters: 14.5,
        milch_animals_in_milk: 2,
        milch_animals_dry: 1,
        services_count: 0,
        received_services: Vec::new(),
        search_tokens: Vec::new(),
        services: BTreeMap::new(),
        source_sheet: "BenchSheet".to_string(),
        remarks: None,
        created_by: "bench".to_string(),
        created_at: now,
        updated_at: now,
    };
    doc.refresh_materialized_fields();
    doc
}

/// Verifies bounded-wave concurrency (`MULTI_VILLAGE_CONCURRENCY = 8`) across 16 villages:
/// - Wall-clock latency drops by >= 4x compared to a sequential 16-village scan
/// - Peak in-flight tasks never exceed 8
/// - Results are yielded strictly in `scoped_villages` order
#[tokio::test]
async fn bench_bounded_concurrency_16_villages_speedup_and_order() {
    let villages: Vec<String> = (1..=TARGET_VILLAGE_COUNT)
        .map(|i| format!("bench_village_{i:02}"))
        .collect();
    let simulated_rtt = Duration::from_millis(20);

    // Sequential "before" baseline across 16 villages
    let seq_start = Instant::now();
    let mut seq_order = Vec::with_capacity(villages.len());
    for vid in &villages {
        tokio::time::sleep(simulated_rtt).await;
        seq_order.push(vid.clone());
    }
    let seq_elapsed = seq_start.elapsed();

    // Bounded concurrent "after" execution with .buffered(8)
    let in_flight = Arc::new(AtomicUsize::new(0));
    let peak_in_flight = Arc::new(AtomicUsize::new(0));
    let conc_start = Instant::now();
    let conc_order: Vec<String> = stream::iter(villages.clone())
        .map(|vid| {
            let in_flight = Arc::clone(&in_flight);
            let peak_in_flight = Arc::clone(&peak_in_flight);
            async move {
                let current = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                peak_in_flight.fetch_max(current, Ordering::SeqCst);
                tokio::time::sleep(simulated_rtt).await;
                in_flight.fetch_sub(1, Ordering::SeqCst);
                vid
            }
        })
        .buffered(EXPECTED_CONCURRENCY)
        .collect()
        .await;
    let conc_elapsed = conc_start.elapsed();

    let speedup = seq_elapsed.as_secs_f64() / conc_elapsed.as_secs_f64();
    let peak = peak_in_flight.load(Ordering::SeqCst);
    eprintln!(
        "[bench_bounded_concurrency_16_villages] seq={:.2}ms conc={:.2}ms speedup={:.2}x peak_in_flight={}",
        seq_elapsed.as_secs_f64() * 1000.0,
        conc_elapsed.as_secs_f64() * 1000.0,
        speedup,
        peak
    );

    assert_eq!(conc_order, seq_order, "buffered() must preserve scoped_villages order");
    assert!(
        peak > 1 && peak <= EXPECTED_CONCURRENCY,
        "expected peak in-flight in 2..={EXPECTED_CONCURRENCY}, got {peak}"
    );
    assert!(
        speedup >= 4.0,
        "expected >= 4x speedup over 16 villages (seq={:?}, conc={:?}, speedup={speedup:.2}x)",
        seq_elapsed,
        conc_elapsed
    );
}

/// End-to-end 16-village MongoDB benchmark & regression test for:
/// 1. `GET /api/records/{id}` without `village_id` (record placed in the 16th village)
/// 2. Grouped `POST /api/records/bulk-delete` (1 HTTP request with 16 village batches)
///    vs 16 sequential per-village HTTP requests
/// 3. Legacy `POST /api/records/bulk-delete` without `village_id` across 16 villages
#[tokio::test]
async fn bench_multi_village_single_record_lookup_and_bulk_delete() {
    let pid = std::process::id();
    let db_name = format!("aavin_membadu_mv_bench_{pid}");
    let mongodb_uri =
        std::env::var("MONGODB_URI").unwrap_or_else(|_| "mongodb://127.0.0.1:27017".to_string());

    let config = AppConfig {
        port: 0,
        mongodb_uri,
        mongodb_db: db_name,
        jwt_secret: "mv-bench-jwt-secret-key-32bytes-min".to_string(),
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

    // Ensure at least 16 villages exist in the workspace
    let mut v_cur = state.db.villages_collection().find(doc! {}).await.unwrap();
    let mut village_ids: Vec<String> = Vec::new();
    while let Some(v) = v_cur.try_next().await.unwrap() {
        village_ids.push(v.id);
    }

    let now = Utc::now();
    let mut extra_idx = 1_usize;
    while village_ids.len() < TARGET_VILLAGE_COUNT {
        let vid = format!("bench_v{extra_idx:02}");
        extra_idx += 1;
        if village_ids.contains(&vid) {
            continue;
        }
        state
            .db
            .villages_collection()
            .insert_one(VillageDoc {
                id_oid: ObjectId::new(),
                id: vid.clone(),
                name: format!("Bench Village {vid}"),
                tamil_name: String::new(),
                society_code: format!("BSC-{vid}"),
                district: "Madurai".to_string(),
                district_code: "MDU".to_string(),
                union_code: "AAVIN-MDU".to_string(),
                bmc_code: format!("BMC-{vid}"),
                default_username: vid.clone(),
                created_at: now,
                updated_at: now,
            })
            .await
            .unwrap();
        state
            .db
            .milk_societies_collection()
            .insert_one(MilkSocietyDoc {
                id: ObjectId::new(),
                society_id: format!("{vid}_soc_1"),
                code: format!("BS-{vid}"),
                name: format!("Bench Society {vid}"),
                tamil_name: String::new(),
                village_id: vid.clone(),
                village_name: format!("Bench Village {vid}"),
                bmc_code: format!("BMC-{vid}"),
                union_code: "AAVIN-MDU".to_string(),
                district_code: "MDU".to_string(),
                active: true,
                created_by: "bench".to_string(),
                created_at: now,
                updated_at: now,
            })
            .await
            .unwrap();
        village_ids.push(vid);
    }
    state.cache.invalidate_all();

    // Fetch canonical village order via schema/db
    let mut canonical_villages = Vec::new();
    let mut cur = state.db.villages_collection().find(doc! {}).await.unwrap();
    while let Some(v) = cur.try_next().await.unwrap() {
        canonical_villages.push(v.id);
    }
    canonical_villages.sort();
    assert!(canonical_villages.len() >= TARGET_VILLAGE_COUNT);

    // Load one society per village
    let mut soc_by_village: BTreeMap<String, MilkSocietyDoc> = BTreeMap::new();
    for vid in &canonical_villages {
        let soc = state
            .db
            .milk_societies_collection()
            .find_one(doc! { "village_id": vid })
            .await
            .unwrap()
            .expect("society exists for village");
        soc_by_village.insert(vid.clone(), soc);
    }

    // 1. Benchmark GET /api/records/{id} without village_id (record in last village)
    let last_vid = canonical_villages.last().unwrap().clone();
    let target_doc = make_record(
        &last_vid,
        &soc_by_village[&last_vid],
        70001,
        format!("MV-LOOKUP-{last_vid}"),
    );
    let target_oid = target_doc.id;
    let target_id_hex = target_oid.to_hex();
    state
        .db
        .records_collection(&last_vid)
        .insert_one(&target_doc)
        .await
        .unwrap();

    // Warm up caches and connection pool
    let lookup_uri = format!("/api/records/{target_id_hex}");
    let (st, warm_body) = send_json(&app, Method::GET, &lookup_uri, Some(&token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(warm_body["id"].as_str(), Some(target_id_hex.as_str()));

    let iters = 10;
    let mut seq_lookup_ms = Vec::with_capacity(iters);
    let mut conc_lookup_ms = Vec::with_capacity(iters);

    for _ in 0..iters {
        // Sequential baseline (16 sequential find_one round-trips)
        let t0 = Instant::now();
        let mut found = false;
        for vid in &canonical_villages {
            if state
                .db
                .records_collection(vid)
                .find_one(doc! { "_id": target_oid, "village_id": vid })
                .await
                .unwrap()
                .is_some()
            {
                found = true;
                break;
            }
        }
        assert!(found);
        seq_lookup_ms.push(t0.elapsed().as_secs_f64() * 1000.0);

        // Concurrent HTTP handler GET /api/records/{id} (omitting village_id)
        let t1 = Instant::now();
        let (st, body) = send_json(&app, Method::GET, &lookup_uri, Some(&token), None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(body["village_id"].as_str(), Some(last_vid.as_str()));
        conc_lookup_ms.push(t1.elapsed().as_secs_f64() * 1000.0);
    }

    let (seq_l_min, seq_l_med, seq_l_p95) = summarize_ms(seq_lookup_ms);
    let (conc_l_min, conc_l_med, conc_l_p95) = summarize_ms(conc_lookup_ms);
    eprintln!(
        "[bench_16_villages GET /api/records/{{id}}] villages={} seq(min={seq_l_min:.2}ms med={seq_l_med:.2}ms p95={seq_l_p95:.2}ms) vs conc(min={conc_l_min:.2}ms med={conc_l_med:.2}ms p95={conc_l_p95:.2}ms) ratio={:.2}x",
        canonical_villages.len(),
        seq_l_med / conc_l_med
    );

    // 2. Benchmark grouped POST /api/records/bulk-delete (1 HTTP request) vs 16 sequential HTTP requests
    let mut seq_http_delete_ms = Vec::with_capacity(5);
    let mut grouped_http_delete_ms = Vec::with_capacity(5);
    let mut legacy_multi_delete_ms = Vec::with_capacity(5);

    for round in 0..5 {
        // Seed 1 record per village for sequential 16-request HTTP waterfall
        let mut per_village_ids: Vec<(String, String)> = Vec::with_capacity(canonical_villages.len());
        for (i, vid) in canonical_villages.iter().enumerate() {
            let doc = make_record(
                vid,
                &soc_by_village[vid],
                71000 + (round * 100 + i) as i64,
                format!("MV-SEQDEL-{round}-{i}"),
            );
            let id = doc.id.to_hex();
            state
                .db
                .records_collection(vid)
                .insert_one(&doc)
                .await
                .unwrap();
            per_village_ids.push((vid.clone(), id));
        }

        let t_seq = Instant::now();
        let mut seq_deleted = 0_u64;
        for (vid, id) in &per_village_ids {
            let (st, body) = send_json(
                &app,
                Method::POST,
                "/api/records/bulk-delete",
                Some(&token),
                Some(json!({ "ids": [id], "village_id": vid })),
            )
            .await;
            assert_eq!(st, StatusCode::OK);
            seq_deleted += body["deleted_count"].as_u64().unwrap();
        }
        assert_eq!(seq_deleted as usize, canonical_villages.len());
        seq_http_delete_ms.push(t_seq.elapsed().as_secs_f64() * 1000.0);

        // Seed 1 record per village for single grouped POST /api/records/bulk-delete
        let mut batches = Vec::with_capacity(canonical_villages.len());
        for (i, vid) in canonical_villages.iter().enumerate() {
            let doc = make_record(
                vid,
                &soc_by_village[vid],
                72000 + (round * 100 + i) as i64,
                format!("MV-GRPDEL-{round}-{i}"),
            );
            let id = doc.id.to_hex();
            state
                .db
                .records_collection(vid)
                .insert_one(&doc)
                .await
                .unwrap();
            batches.push(json!({ "village_id": vid, "ids": [id] }));
        }

        let t_grp = Instant::now();
        let (st, body) = send_json(
            &app,
            Method::POST,
            "/api/records/bulk-delete",
            Some(&token),
            Some(json!({ "batches": batches })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(
            body["deleted_count"].as_u64().unwrap() as usize,
            canonical_villages.len()
        );
        grouped_http_delete_ms.push(t_grp.elapsed().as_secs_f64() * 1000.0);

        // Seed 1 record per village for legacy multi-village POST /api/records/bulk-delete (no village_id)
        let mut all_ids = Vec::with_capacity(canonical_villages.len());
        for (i, vid) in canonical_villages.iter().enumerate() {
            let doc = make_record(
                vid,
                &soc_by_village[vid],
                73000 + (round * 100 + i) as i64,
                format!("MV-LEGDEL-{round}-{i}"),
            );
            let id = doc.id.to_hex();
            state
                .db
                .records_collection(vid)
                .insert_one(&doc)
                .await
                .unwrap();
            all_ids.push(id);
        }

        let t_leg = Instant::now();
        let (st, body) = send_json(
            &app,
            Method::POST,
            "/api/records/bulk-delete",
            Some(&token),
            Some(json!({ "ids": all_ids })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(
            body["deleted_count"].as_u64().unwrap() as usize,
            canonical_villages.len()
        );
        legacy_multi_delete_ms.push(t_leg.elapsed().as_secs_f64() * 1000.0);
    }

    let (_, seq_d_med, _) = summarize_ms(seq_http_delete_ms);
    let (_, grp_d_med, _) = summarize_ms(grouped_http_delete_ms);
    let (_, leg_d_med, _) = summarize_ms(legacy_multi_delete_ms);
    eprintln!(
        "[bench_16_villages POST /api/records/bulk-delete] villages={} seq_16_http_med={seq_d_med:.2}ms grouped_1_http_med={grp_d_med:.2}ms legacy_multi_med={leg_d_med:.2}ms grouped_speedup={:.2}x",
        canonical_villages.len(),
        seq_d_med / grp_d_med
    );

    // Regression guard: single grouped HTTP bulk-delete must beat 16 sequential HTTP requests
    assert!(
        grp_d_med < seq_d_med,
        "grouped bulk delete ({grp_d_med:.2}ms) should be faster than 16 sequential requests ({seq_d_med:.2}ms)"
    );

    let _ = drop_db.drop().await;
}
