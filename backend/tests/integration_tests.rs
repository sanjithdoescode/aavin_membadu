use std::{
    future::Future,
    io::Cursor,
    panic::{resume_unwind, AssertUnwindSafe},
    sync::atomic::{AtomicU64, Ordering},
};

use axum::{
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode},
    Router,
};
use calamine::{open_workbook_auto_from_rs, Reader};
use futures_util::FutureExt;
use http_body_util::BodyExt;
use rust_xlsxwriter::Workbook;
use serde_json::{json, Value};
use tower::ServiceExt;

use aavin_membadu_backend::{build_router, config::AppConfig, init_app_state_with_config};

static TEST_DB_SEQ: AtomicU64 = AtomicU64::new(1);

fn admin_seed_password() -> String {
    std::env::var("ADMIN_DEFAULT_PASSWORD")
        .ok()
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| "Aavin@Admin2026".to_string())
}

struct TestCtx {
    app: Router,
    db: aavin_membadu_backend::db::Db,
    state: std::sync::Arc<aavin_membadu_backend::AppState>,
}

async fn with_test_app<F, Fut>(login_max_attempts: u32, f: F)
where
    F: FnOnce(TestCtx) -> Fut,
    Fut: Future<Output = ()>,
{
    let seq = TEST_DB_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let db_name = format!("aavin_membadu_it_{pid}_{seq}");
    let mongodb_uri =
        std::env::var("MONGODB_URI").unwrap_or_else(|_| "mongodb://127.0.0.1:27017".to_string());

    let config = AppConfig {
        port: 0,
        mongodb_uri,
        mongodb_db: db_name,
        jwt_secret: "integration-test-jwt-secret-key-32bytes".to_string(),
        cors_origins: vec!["http://127.0.0.1:5173".to_string()],
        login_max_attempts,
        login_window_secs: 60,
        max_concurrent_heavy_jobs: aavin_membadu_backend::config::default_max_concurrent_heavy_jobs(),
    };

    let state = init_app_state_with_config(config)
        .await
        .expect("Failed to connect & seed isolated MongoDB test database (is mongod running?)");
    let app = build_router(state.clone());

    let drop_db = state.db.database.clone();
    let res = AssertUnwindSafe(f(TestCtx {
        app,
        db: state.db.clone(),
        state: state.clone(),
    }))
    .catch_unwind()
    .await;

    let _ = drop_db.drop().await;
    if let Err(err) = res {
        resume_unwind(err);
    }
}

async fn send_raw(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    content_type: Option<&str>,
    body: Vec<u8>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        builder = builder.header("authorization", format!("Bearer {t}"));
    }
    if let Some(ct) = content_type {
        builder = builder.header("content-type", ct);
    }
    let req = builder.body(Body::from(body)).expect("valid test request");
    let res = app
        .clone()
        .oneshot(req)
        .await
        .expect("router oneshot call failed");
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = res
        .into_body()
        .collect()
        .await
        .expect("collect response body")
        .to_bytes()
        .to_vec();
    (status, headers, bytes)
}

async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    payload: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    let (ct, body) = match payload {
        Some(val) => (
            Some("application/json"),
            serde_json::to_vec(&val).expect("serialize json"),
        ),
        None => (None, Vec::new()),
    };
    let (status, headers, bytes) = send_raw(app, method, uri, token, ct, body).await;
    let parsed = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            Value::String(String::from_utf8_lossy(&bytes).to_string())
        })
    };
    (status, headers, parsed)
}

async fn login_as(app: &Router, username: &str, password: &str) -> (String, Value) {
    let (status, headers, body) = send_json(
        app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({ "username": username, "password": password })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login failed for {username}: {body}");
    assert_eq!(
        headers
            .get("cache-control")
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    let token = body["token"].as_str().expect("token string").to_string();
    (token, body["user"].clone())
}

fn build_multipart_body(field_name: &str, filename: &str, file_bytes: &[u8]) -> (String, Vec<u8>) {
    build_multipart_with_fields(&[], field_name, filename, file_bytes)
}

fn build_multipart_with_fields(
    fields: &[(&str, &str)],
    file_field: &str,
    filename: &str,
    file_bytes: &[u8],
) -> (String, Vec<u8>) {
    let boundary = "----AavinMembaduIntegrationBoundary7f3a";
    let mut out = Vec::new();
    for (name, value) in fields {
        out.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    out.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{file_field}\"; filename=\"{filename}\"\r\nContent-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(file_bytes);
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), out)
}

#[tokio::test]
async fn test_health_schema_and_security_headers() {
    with_test_app(5, |ctx| async move {
        let (status, headers, body) =
            send_json(&ctx.app, Method::GET, "/api/health", None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], "ok");
        assert_eq!(body["mongodb"], "connected");
        assert!(body["latency_ms"].is_u64(), "missing latency_ms in health response");
        assert!(
            headers.contains_key("x-request-id"),
            "missing x-request-id header"
        );

        for required in [
            "x-content-type-options",
            "x-frame-options",
            "referrer-policy",
            "permissions-policy",
            "cross-origin-opener-policy",
            "strict-transport-security",
            "content-security-policy",
        ] {
            assert!(
                headers.contains_key(required),
                "missing security header: {required}"
            );
        }
        assert_eq!(headers["x-content-type-options"], "nosniff");
        assert_eq!(headers["x-frame-options"], "DENY");

        let (schema_status, _, schema) =
            send_json(&ctx.app, Method::GET, "/api/schema", None, None).await;
        assert_eq!(schema_status, StatusCode::OK);
        assert_eq!(schema["districts"].as_array().unwrap().len(), 1);
        assert_eq!(schema["unions"].as_array().unwrap().len(), 1);
        assert_eq!(schema["bmcs"].as_array().unwrap().len(), 5);
        assert_eq!(schema["villages"].as_array().unwrap().len(), 5);
        assert_eq!(schema["milk_societies"].as_array().unwrap().len(), 15);
        assert_eq!(schema["core_columns"].as_array().unwrap().len(), 6);
        assert_eq!(schema["service_columns"].as_array().unwrap().len(), 24);
        assert_eq!(schema["custom_schemes"].as_array().unwrap().len(), 2);
    })
    .await;
}

#[tokio::test]
async fn test_login_rate_limiting_and_password_token_revocation() {
    with_test_app(3, |ctx| async move {
        let admin_pass = admin_seed_password();
        let (admin_token, admin_user) = login_as(&ctx.app, "admin", &admin_pass).await;
        assert_eq!(admin_user["role"], "admin");
        assert_eq!(admin_user["village_id"], "all");

        let (thm_token, thm_user) = login_as(&ctx.app, "thirumanagalam", "Aavin@Thm2026").await;
        assert_eq!(thm_user["role"], "village_user");
        assert_eq!(thm_user["village_id"], "thirumanagalam");

        // Trigger login rate limiter on Melur account
        for _ in 0..3 {
            let (st, _, _) = send_json(
                &ctx.app,
                Method::POST,
                "/api/auth/login",
                None,
                Some(json!({ "username": "melur", "password": "WrongPassword123" })),
            )
            .await;
            assert_eq!(st, StatusCode::UNAUTHORIZED);
        }

        let (limited_st, limited_headers, limited_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/auth/login",
            None,
            Some(json!({ "username": "melur", "password": "Aavin@Mlr2026" })),
        )
        .await;
        assert_eq!(limited_st, StatusCode::TOO_MANY_REQUESTS, "{limited_body}");
        assert!(limited_headers.contains_key("retry-after"));

        // Changing password issues a new token and immediately revokes the prior token
        let (pw_st, _, pw_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/auth/change-password",
            Some(&thm_token),
            Some(json!({
                "current_password": "Aavin@Thm2026",
                "new_password": "NewThmPassword@2026"
            })),
        )
        .await;
        assert_eq!(pw_st, StatusCode::OK, "{pw_body}");
        let rotated_token = pw_body["token"].as_str().expect("rotated token");

        let (old_me_st, _, _) =
            send_json(&ctx.app, Method::GET, "/api/auth/me", Some(&thm_token), None).await;
        assert_eq!(old_me_st, StatusCode::UNAUTHORIZED);

        let (new_me_st, _, new_me_body) =
            send_json(&ctx.app, Method::GET, "/api/auth/me", Some(rotated_token), None).await;
        assert_eq!(new_me_st, StatusCode::OK);
        assert_eq!(new_me_body["username"], "thirumanagalam");

        let (relogin_token, _) = login_as(&ctx.app, "thirumanagalam", "NewThmPassword@2026").await;
        assert!(!relogin_token.is_empty());
        assert!(!admin_token.is_empty());
    })
    .await;
}

#[tokio::test]
async fn test_org_hierarchy_societies_and_rbac() {
    with_test_app(5, |ctx| async move {
        let admin_pass = admin_seed_password();
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_pass).await;
        let (thm_token, _) = login_as(&ctx.app, "thirumanagalam", "Aavin@Thm2026").await;

        // Village user cannot create global district master
        let (forbid_dist, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/districts",
            Some(&thm_token),
            Some(json!({ "code": "DGL", "name": "Dindigul", "tamil_name": "திண்டுக்கல்" })),
        )
        .await;
        assert_eq!(forbid_dist, StatusCode::FORBIDDEN);

        // Village user cannot create a milk society in another village
        let (forbid_cross_soc, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/societies",
            Some(&thm_token),
            Some(json!({
                "village_id": "melur",
                "code": "MLR-NEW-99",
                "name": "Melur Cross Village Test",
                "tamil_name": ""
            })),
        )
        .await;
        assert_eq!(forbid_cross_soc, StatusCode::FORBIDDEN);

        // Village user CAN create and remove an empty milk society in their own village
        let (own_soc_st, _, own_soc_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/societies",
            Some(&thm_token),
            Some(json!({
                "village_id": "thirumanagalam",
                "code": "THM-EXTRA-09",
                "name": "Alampatti MPCS",
                "tamil_name": "ஆலம்பட்டி சங்கம்"
            })),
        )
        .await;
        assert_eq!(own_soc_st, StatusCode::CREATED, "{own_soc_body}");
        assert_eq!(own_soc_body["village_id"], "thirumanagalam");
        let created_soc_id = own_soc_body["society_id"].as_str().unwrap().to_string();

        // Deleting a seeded society that holds members must return 409 Conflict
        let (hier_st, _, hier_body) =
            send_json(&ctx.app, Method::GET, "/api/org/hierarchy", Some(&thm_token), None).await;
        assert_eq!(hier_st, StatusCode::OK);
        let seeded_soc_id = hier_body["milk_societies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["members_count"].as_u64().unwrap_or(0) > 0)
            .expect("at least one seeded society has members")["society_id"]
            .as_str()
            .unwrap()
            .to_string();
        let (conflict_del, _, _) = send_json(
            &ctx.app,
            Method::DELETE,
            &format!("/api/org/societies/{seeded_soc_id}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(conflict_del, StatusCode::CONFLICT);

        // Empty custom society deletes cleanly
        let (ok_del, _, _) = send_json(
            &ctx.app,
            Method::DELETE,
            &format!("/api/org/societies/{created_soc_id}"),
            Some(&thm_token),
            None,
        )
        .await;
        assert_eq!(ok_del, StatusCode::OK);

        // Admin creates full District -> Union -> BMC -> Village -> Society chain
        assert_eq!(
            send_json(
                &ctx.app,
                Method::POST,
                "/api/org/districts",
                Some(&admin_token),
                Some(json!({ "code": "DGL", "name": "Dindigul", "tamil_name": "திண்டுக்கல்" })),
            )
            .await
            .0,
            StatusCode::CREATED
        );
        assert_eq!(
            send_json(
                &ctx.app,
                Method::POST,
                "/api/org/unions",
                Some(&admin_token),
                Some(json!({ "code": "DGLMPU", "name": "Dindigul Milk Union", "district_codes": ["DGL"] })),
            )
            .await
            .0,
            StatusCode::CREATED
        );
        assert_eq!(
            send_json(
                &ctx.app,
                Method::POST,
                "/api/org/bmcs",
                Some(&admin_token),
                Some(json!({
                    "code": "BMC-ODD",
                    "name": "Oddanchatram BMC",
                    "district_code": "DGL",
                    "union_code": "DGLMPU"
                })),
            )
            .await
            .0,
            StatusCode::CREATED
        );
        assert_eq!(
            send_json(
                &ctx.app,
                Method::POST,
                "/api/org/villages",
                Some(&admin_token),
                Some(json!({
                    "name": "Oddanchatram",
                    "tamil_name": "ஒட்டன்சத்திரம்",
                    "society_code": "DGL-ODD-01",
                    "district_code": "DGL",
                    "union_code": "DGLMPU",
                    "bmc_code": "BMC-ODD"
                })),
            )
            .await
            .0,
            StatusCode::CREATED
        );
        let (odd_soc_st, _, odd_soc) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/societies",
            Some(&admin_token),
            Some(json!({
                "village_id": "oddanchatram",
                "code": "ODD-SOC-01",
                "name": "Oddanchatram East MPCS"
            })),
        )
        .await;
        assert_eq!(odd_soc_st, StatusCode::CREATED, "{odd_soc}");
        assert_eq!(odd_soc["bmc_code"], "BMC-ODD");
    })
    .await;
}

#[tokio::test]
async fn test_server_pagination_society_filtering_and_record_crud() {
    with_test_app(5, |ctx| async move {
        let (thm_token, _) = login_as(&ctx.app, "thirumanagalam", "Aavin@Thm2026").await;

        // Cross-village read isolation
        let (cross_st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=melur",
            Some(&thm_token),
            None,
        )
        .await;
        assert_eq!(cross_st, StatusCode::FORBIDDEN);

        // Server-side pagination page 1 & page 2
        let (p1_st, _, p1) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?page=1&limit=4&sort=sl_no&order=asc",
            Some(&thm_token),
            None,
        )
        .await;
        assert_eq!(p1_st, StatusCode::OK);
        assert_eq!(p1["records"].as_array().unwrap().len(), 4);
        assert_eq!(p1["pagination"]["page"], 1);
        assert_eq!(p1["pagination"]["limit"], 4);
        assert_eq!(p1["pagination"]["has_prev"], false);
        assert_eq!(p1["pagination"]["has_next"], true);
        assert!(p1["pagination"]["total_items"].as_u64().unwrap() >= 10);
        assert_eq!(p1["summary"]["societies"].as_array().unwrap().len(), 3);

        let (p2_st, _, p2) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?page=2&limit=4&sort=sl_no&order=asc",
            Some(&thm_token),
            None,
        )
        .await;
        assert_eq!(p2_st, StatusCode::OK);
        assert_eq!(p2["pagination"]["page"], 2);
        assert_eq!(p2["pagination"]["has_prev"], true);

        let p1_ids: Vec<&str> = p1["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect();
        for r in p2["records"].as_array().unwrap() {
            let id = r["id"].as_str().unwrap();
            assert!(!p1_ids.contains(&id), "duplicate record across pages: {id}");
        }

        // Filter by specific society
        let target_society_id = p1["summary"]["societies"][1]["society_id"]
            .as_str()
            .unwrap()
            .to_string();
        let (soc_st, _, soc_res) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records?society_id={target_society_id}"),
            Some(&thm_token),
            None,
        )
        .await;
        assert_eq!(soc_st, StatusCode::OK);
        for rec in soc_res["records"].as_array().unwrap() {
            assert_eq!(rec["society_id"].as_str().unwrap(), target_society_id);
        }

        // Record CRUD lifecycle + validation
        let (bad_st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&thm_token),
            Some(json!({
                "sl_no": 900,
                "member_number": "THM-NEG-01",
                "member_name": "Invalid Milk Producer",
                "milk_quantity_liters": -5.0,
                "milch_animals_in_milk": 1,
                "milch_animals_dry": 0
            })),
        )
        .await;
        assert_eq!(bad_st, StatusCode::BAD_REQUEST);

        let (create_st, _, created) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&thm_token),
            Some(json!({
                "sl_no": 901,
                "member_number": "THM-IT-901",
                "member_name": "Kannagi Devi",
                "milk_quantity_liters": 88.5,
                "milch_animals_in_milk": 3,
                "milch_animals_dry": 1,
                "society_id": target_society_id,
                "services": {
                    "kcc_loan": { "received": true, "detail": "Rs 75000" },
                    "bonus": { "received": true, "detail": "Annual" }
                },
                "source_sheet": "Integration Test",
                "remarks": "Verified member"
            })),
        )
        .await;
        assert_eq!(create_st, StatusCode::CREATED, "{created}");
        let rec_id = created["id"].as_str().unwrap().to_string();
        assert_eq!(created["society_id"], target_society_id);
        assert_eq!(created["services_count"], 2);

        let (upd_st, _, updated) = send_json(
            &ctx.app,
            Method::PUT,
            &format!("/api/records/{rec_id}"),
            Some(&thm_token),
            Some(json!({
                "sl_no": 901,
                "member_number": "THM-IT-901",
                "member_name": "Kannagi Devi Updated",
                "milk_quantity_liters": 95.0,
                "milch_animals_in_milk": 4,
                "milch_animals_dry": 1,
                "society_id": target_society_id,
                "services": {
                    "kcc_loan": { "received": true, "detail": "Rs 80000" },
                    "bonus": { "received": true, "detail": "Annual" },
                    "mineral_mixture": { "received": true, "detail": "15 kg" }
                }
            })),
        )
        .await;
        assert_eq!(upd_st, StatusCode::OK, "{updated}");
        assert_eq!(updated["member_name"], "Kannagi Devi Updated");
        assert_eq!(updated["services_count"], 3);

        let (del_st, _, _) = send_json(
            &ctx.app,
            Method::DELETE,
            &format!("/api/records/{rec_id}"),
            Some(&thm_token),
            None,
        )
        .await;
        assert_eq!(del_st, StatusCode::OK);

        let (gone_st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{rec_id}"),
            Some(&thm_token),
            None,
        )
        .await;
        assert_eq!(gone_st, StatusCode::NOT_FOUND);
    })
    .await;
}

#[tokio::test]
async fn test_dynamic_custom_schemes_records_and_analytics() {
    with_test_app(5, |ctx| async move {
        let admin_pass = admin_seed_password();
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_pass).await;
        let (thm_token, _) = login_as(&ctx.app, "thirumanagalam", "Aavin@Thm2026").await;

        // Only admin can create custom schemes
        let (forbid_st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/schemes",
            Some(&thm_token),
            Some(json!({ "code": "BIM26", "label": "Bypass Protein Supplement" })),
        )
        .await;
        assert_eq!(forbid_st, StatusCode::FORBIDDEN);

        let (create_st, _, scheme) = send_json(
            &ctx.app,
            Method::POST,
            "/api/schemes",
            Some(&admin_token),
            Some(json!({
                "code": "BIM26",
                "label": "Bypass Protein Supplement",
                "tamil_label": "புரதச்சத்து தீவனம்",
                "category": "Feed & Fodder",
                "description": "High protein supplement scheme",
                "effective_from": "2026-06-01"
            })),
        )
        .await;
        assert_eq!(create_st, StatusCode::CREATED, "{scheme}");
        let scheme_id = scheme["id"].as_str().unwrap().to_string();
        let scheme_key = scheme["key"].as_str().unwrap().to_string();
        assert_eq!(scheme_key, "custom_bypass_protein_supplement");

        // Record uses the newly created dynamic scheme
        let (rec_st, _, rec) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&thm_token),
            Some(json!({
                "sl_no": 910,
                "member_number": "THM-BIM-910",
                "member_name": "Pandiammal",
                "milk_quantity_liters": 64.0,
                "milch_animals_in_milk": 2,
                "milch_animals_dry": 0,
                "services": {
                    scheme_key.clone(): { "received": true, "detail": "10 kg pack" }
                }
            })),
        )
        .await;
        assert_eq!(rec_st, StatusCode::CREATED, "{rec}");
        assert_eq!(rec["services"][&scheme_key]["received"], true);

        // Analytics exposes custom scheme adoption & society breakdown
        let (ana_st, _, analytics) = send_json(
            &ctx.app,
            Method::GET,
            "/api/analytics?village_id=thirumanagalam",
            Some(&thm_token),
            None,
        )
        .await;
        assert_eq!(ana_st, StatusCode::OK, "{analytics}");
        assert_eq!(
            analytics["society_breakdown"].as_array().unwrap().len(),
            3
        );
        let custom_stat = analytics["service_adoption"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["key"].as_str() == Some(scheme_key.as_str()))
            .expect("custom scheme present in analytics service_adoption");
        assert_eq!(custom_stat["is_custom"], true);
        assert_eq!(custom_stat["count"], 1);

        // Toggle scheme inactive and delete cleanly
        let (upd_st, _, upd_scheme) = send_json(
            &ctx.app,
            Method::PUT,
            &format!("/api/schemes/{scheme_id}"),
            Some(&admin_token),
            Some(json!({
                "label": "Bypass Protein Supplement",
                "tamil_label": "புரதச்சத்து தீவனம்",
                "category": "Feed & Fodder",
                "description": "Paused",
                "effective_from": "2026-06-01",
                "active": false
            })),
        )
        .await;
        assert_eq!(upd_st, StatusCode::OK);
        assert_eq!(upd_scheme["active"], false);

        let (del_st, _, _) = send_json(
            &ctx.app,
            Method::DELETE,
            &format!("/api/schemes/{scheme_id}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(del_st, StatusCode::OK);
    })
    .await;
}

#[tokio::test]
async fn test_excel_import_and_csv_xlsx_pdf_exports() {
    with_test_app(5, |ctx| async move {
        let (thm_token, _) = login_as(&ctx.app, "thirumanagalam", "Aavin@Thm2026").await;

        // Build real Excel workbook including society code + seeded custom scheme + formula payload row
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        let headers = [
            "Sl. No.",
            "Member Number",
            "Member Name",
            "Milk Society",
            "Quantity of Milk Poured",
            "Milch Animals - In Milk",
            "Milch Animals - Dry",
            "KCC Loan",
            "Special Calf Nutrition Grant",
        ];
        for (c, h) in headers.iter().enumerate() {
            ws.write_string(0, c as u16, *h).unwrap();
        }
        // Row 1: regular producer
        ws.write_number(1, 0, 801.0).unwrap();
        ws.write_string(1, 1, "THM-IMP-801").unwrap();
        ws.write_string(1, 2, "Muthuvel Raj").unwrap();
        ws.write_string(1, 3, "THM-SOC-02").unwrap();
        ws.write_number(1, 4, 72.5).unwrap();
        ws.write_number(1, 5, 2.0).unwrap();
        ws.write_number(1, 6, 1.0).unwrap();
        ws.write_string(1, 7, "Yes - Rs 50000").unwrap();
        ws.write_string(1, 8, "Yes").unwrap();
        // Row 2: spreadsheet formula-injection payload test
        ws.write_number(2, 0, 802.0).unwrap();
        ws.write_string(2, 1, "THM-IMP-802").unwrap();
        ws.write_string(2, 2, "=CMD|'/C calc'!A0").unwrap();
        ws.write_string(2, 3, "THM-SOC-02").unwrap();
        ws.write_number(2, 4, 40.0).unwrap();
        ws.write_number(2, 5, 1.0).unwrap();
        ws.write_number(2, 6, 0.0).unwrap();
        ws.write_string(2, 7, "No").unwrap();
        ws.write_string(2, 8, "Yes").unwrap();

        let xlsx_bytes = wb.save_to_buffer().expect("write test xlsx");
        let (ct, body) = build_multipart_body("file", "societies_batch.xlsx", &xlsx_bytes);

        let (prev_st, _, prev_raw) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/preview?village_id=thirumanagalam",
            Some(&thm_token),
            Some(&ct),
            body,
        )
        .await;
        assert_eq!(prev_st, StatusCode::OK, "{}", String::from_utf8_lossy(&prev_raw));
        let preview: Value = serde_json::from_slice(&prev_raw).unwrap();
        assert_eq!(preview["total_rows"], 2);
        assert_eq!(preview["preview_limit"], 200);
        assert_eq!(preview["new_count"], 2);
        let rows = preview["rows"].as_array().unwrap();
        assert_eq!(rows[0]["society_id"], "thm-soc-02");
        assert_eq!(rows[0]["services"]["custom_calf_nutrition"]["received"], true);
        // Preview rows must be sparse (omit received=false service keys)
        let row0_svcs = rows[0]["services"].as_object().unwrap();
        assert_eq!(row0_svcs.len(), 2);
        assert!(row0_svcs.values().all(|v| v["received"] == true));
        let row1_svcs = rows[1]["services"].as_object().unwrap();
        assert_eq!(row1_svcs.len(), 1);
        assert!(!row1_svcs.contains_key("kcc_loan"));

        let (commit_ct, commit_raw_req) = build_multipart_with_fields(
            &[("mode", "upsert"), ("village_id", "thirumanagalam")],
            "file",
            "societies_batch.xlsx",
            &xlsx_bytes,
        );
        let (commit_st, _, commit_raw_res) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/commit",
            Some(&thm_token),
            Some(&commit_ct),
            commit_raw_req,
        )
        .await;
        assert_eq!(
            commit_st,
            StatusCode::OK,
            "{}",
            String::from_utf8_lossy(&commit_raw_res)
        );
        let commit_body: Value = serde_json::from_slice(&commit_raw_res).unwrap();
        assert_eq!(commit_body["inserted"], 2);

        // Verify persisted MongoDB document stores only received service keys (sparse)
        let persisted_doc = ctx
            .db
            .records_collection("thirumanagalam")
            .find_one(mongodb::bson::doc! { "member_number": "THM-IMP-801" })
            .await
            .unwrap()
            .expect("THM-IMP-801 persisted in MongoDB");
        assert_eq!(persisted_doc.services.len(), 2);
        assert!(persisted_doc.services.values().all(|e| e.received));
        assert!(persisted_doc.services["kcc_loan"].received);
        assert_eq!(
            persisted_doc.services["kcc_loan"].detail.as_deref(),
            Some("Yes - Rs 50000")
        );
        assert!(persisted_doc.services["custom_calf_nutrition"].received);
        assert!(!persisted_doc.services.contains_key("milk_testing"));
        assert_eq!(
            aavin_membadu_backend::models::count_received_services(&persisted_doc.services),
            2
        );

        // CSV export neutralizes dangerous formula prefix while preserving UTF-8 BOM
        let (csv_st, csv_headers, csv_bytes) = send_raw(
            &ctx.app,
            Method::GET,
            "/api/records/export/csv?search=CMD",
            Some(&thm_token),
            None,
            Vec::new(),
        )
        .await;
        assert_eq!(csv_st, StatusCode::OK);
        assert!(csv_headers["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/csv"));
        assert!(csv_bytes.starts_with(b"\xEF\xBB\xBF"));
        let csv_text = String::from_utf8(csv_bytes).unwrap();
        assert!(
            csv_text.contains("'=CMD|'/C calc'!A0"),
            "CSV must prefix leading formula sign: {csv_text}"
        );

        // XLSX export produces valid OOXML archive with sanitized cell value
        let (xlsx_st, xlsx_headers, export_xlsx) = send_raw(
            &ctx.app,
            Method::GET,
            "/api/records/export/xlsx?search=THM-IMP-802",
            Some(&thm_token),
            None,
            Vec::new(),
        )
        .await;
        assert_eq!(xlsx_st, StatusCode::OK);
        assert!(xlsx_headers["content-type"]
            .to_str()
            .unwrap()
            .contains("spreadsheetml"));
        assert!(export_xlsx.starts_with(b"PK\x03\x04"));
        let mut parsed_wb = open_workbook_auto_from_rs(Cursor::new(export_xlsx)).unwrap();
        let sheet_name = parsed_wb.sheet_names()[0].clone();
        let range = parsed_wb.worksheet_range(&sheet_name).unwrap();
        let exported_name = range.rows().nth(2).unwrap()[2].to_string();
        assert_eq!(exported_name, "'=CMD|'/C calc'!A0");

        // PDF export produces valid %PDF-1.x ... %%EOF document
        let (pdf_st, pdf_headers, pdf_bytes) = send_raw(
            &ctx.app,
            Method::GET,
            "/api/records/export/pdf",
            Some(&thm_token),
            None,
            Vec::new(),
        )
        .await;
        assert_eq!(pdf_st, StatusCode::OK);
        assert_eq!(pdf_headers["content-type"], "application/pdf");
        let pdf_text = String::from_utf8_lossy(&pdf_bytes);
        assert!(pdf_text.starts_with("%PDF-"), "missing PDF header");
        assert!(pdf_text.trim_end().ends_with("%%EOF"), "missing PDF EOF trailer");
    })
    .await;
}

#[tokio::test]
async fn test_society_user_rbac_and_deactivation() {
    with_test_app(5, |ctx| async move {
        let admin_pass = admin_seed_password();
        let (admin_token, admin_me) = login_as(&ctx.app, "admin", &admin_pass).await;

        // Fetch seeded Thirumanagalam societies via schema
        let (_, _, schema) = send_json(&ctx.app, Method::GET, "/api/schema", None, None).await;
        let thm_societies: Vec<&Value> = schema["milk_societies"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["village_id"].as_str() == Some("thirumanagalam"))
            .collect();
        assert_eq!(thm_societies.len(), 3);
        let assigned_soc = thm_societies[0]["society_id"].as_str().unwrap().to_string();
        let other_soc = thm_societies[1]["society_id"].as_str().unwrap().to_string();

        // Admin creates a society_user assigned to thm_societies[0]
        let (user_st, _, created_user) = send_json(
            &ctx.app,
            Method::POST,
            "/api/users",
            Some(&admin_token),
            Some(json!({
                "username": "thm_soc1_op",
                "password": "SocietyUser@2026",
                "role": "society_user",
                "village_id": "thirumanagalam",
                "society_id": assigned_soc
            })),
        )
        .await;
        assert_eq!(user_st, StatusCode::CREATED, "{created_user}");
        let created_user_id = created_user["id"].as_str().unwrap().to_string();

        let (soc_token, soc_me) = login_as(&ctx.app, "thm_soc1_op", "SocietyUser@2026").await;
        assert_eq!(soc_me["role"], "society_user");
        assert_eq!(soc_me["society_id"], assigned_soc);

        // Records query returns only records in assigned_soc
        let (list_st, _, list_res) =
            send_json(&ctx.app, Method::GET, "/api/records", Some(&soc_token), None).await;
        assert_eq!(list_st, StatusCode::OK);
        for r in list_res["records"].as_array().unwrap() {
            assert_eq!(r["society_id"].as_str().unwrap(), assigned_soc);
        }

        // Requesting another society's records or creating into another society -> 403 Forbidden
        let (forbid_list, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records?society_id={other_soc}"),
            Some(&soc_token),
            None,
        )
        .await;
        assert_eq!(forbid_list, StatusCode::FORBIDDEN);

        let (forbid_create, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&soc_token),
            Some(json!({
                "sl_no": 950,
                "member_number": "THM-SOC2-950",
                "member_name": "Unauthorized Cross Society",
                "milk_quantity_liters": 25.0,
                "milch_animals_in_milk": 1,
                "milch_animals_dry": 0,
                "village_id": "thirumanagalam",
                "society_id": other_soc
            })),
        )
        .await;
        assert_eq!(forbid_create, StatusCode::FORBIDDEN);

        // Deactivating the user immediately blocks their existing JWT and future logins
        let (deact_st, _, _) = send_json(
            &ctx.app,
            Method::PUT,
            &format!("/api/users/{created_user_id}/status"),
            Some(&admin_token),
            Some(json!({ "active": false })),
        )
        .await;
        assert_eq!(deact_st, StatusCode::OK);

        let (blocked_me, _, _) =
            send_json(&ctx.app, Method::GET, "/api/auth/me", Some(&soc_token), None).await;
        assert_eq!(blocked_me, StatusCode::UNAUTHORIZED);

        // Admin cannot delete themselves, but can delete created operator
        let admin_id = admin_me["id"].as_str().unwrap();
        let (self_del_st, _, _) = send_json(
            &ctx.app,
            Method::DELETE,
            &format!("/api/users/{admin_id}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(self_del_st, StatusCode::BAD_REQUEST);

        let (del_user_st, _, _) = send_json(
            &ctx.app,
            Method::DELETE,
            &format!("/api/users/{created_user_id}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(del_user_st, StatusCode::OK);
    })
    .await;
}

#[tokio::test]
async fn test_schema_etag_and_conditional_304() {
    with_test_app(5, |ctx| async move {
        let (status1, headers1, body1) =
            send_raw(&ctx.app, Method::GET, "/api/schema", None, None, Vec::new()).await;
        assert_eq!(status1, StatusCode::OK);
        assert!(!body1.is_empty());

        let etag = headers1
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .expect("missing ETag header on /api/schema")
            .to_string();
        assert_eq!(
            headers1.get("cache-control").and_then(|v| v.to_str().ok()),
            Some("no-cache")
        );

        // Conditional request with matching ETag returns 304 Not Modified and empty body
        let req_304 = Request::builder()
            .method(Method::GET)
            .uri("/api/schema")
            .header("if-none-match", etag.as_str())
            .body(Body::empty())
            .expect("valid conditional request");
        let res_304 = ctx
            .app
            .clone()
            .oneshot(req_304)
            .await
            .expect("router oneshot call failed");
        assert_eq!(res_304.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(
            res_304.headers().get("etag").and_then(|v| v.to_str().ok()),
            Some(etag.as_str())
        );
        let bytes_304 = res_304
            .into_body()
            .collect()
            .await
            .expect("collect 304 body")
            .to_bytes();
        assert!(bytes_304.is_empty(), "304 response must have empty body");

        // Mismatched ETag returns 200 OK with full payload
        let req_200 = Request::builder()
            .method(Method::GET)
            .uri("/api/schema")
            .header("if-none-match", "\"stale-etag\"")
            .body(Body::empty())
            .expect("valid request with stale etag");
        let res_200 = ctx
            .app
            .clone()
            .oneshot(req_200)
            .await
            .expect("router oneshot call failed");
        assert_eq!(res_200.status(), StatusCode::OK);
    })
    .await;
}

#[tokio::test]
async fn test_list_records_parity_filters_sorts_and_roles() {
    with_test_app(10, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        // Create a zero-record society under thirumanagalam to verify zero-record societies
        // are always preserved in summary.societies.
        let (soc_st, _, empty_soc_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/societies",
            Some(&admin_token),
            Some(json!({
                "village_id": "thirumanagalam",
                "code": "THM-ZERO",
                "name": "Zero Record Society",
                "tamil_name": "பூஜ்யம் சங்கம்"
            })),
        )
        .await;
        assert_eq!(soc_st, StatusCode::CREATED, "create zero-record society: {empty_soc_body}");
        let empty_soc_id = empty_soc_body["society_id"].as_str().unwrap().to_string();

        // Create a custom scheme in a unique category so category filtering tests both core & custom.
        let (cs_st, _, cs_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/schemes",
            Some(&admin_token),
            Some(json!({
                "code": "CS-PAR",
                "label": "Parity Solar Subsidy",
                "tamil_label": "சோலார்",
                "category": "ParityCategory",
                "description": "Custom scheme for parity test"
            })),
        )
        .await;
        assert_eq!(cs_st, StatusCode::CREATED, "create custom scheme: {cs_body}");
        let custom_key = cs_body["key"].as_str().unwrap().to_string();

        // Fetch a society in thirumanagalam to create a record with regex metacharacters in
        // remarks & service detail and >= 5 services (multi_service tab) + high yield.
        let (_, _, init_res) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&limit=200",
            Some(&admin_token),
            None,
        )
        .await;
        let thm_soc_id = init_res["summary"]["societies"][0]["society_id"]
            .as_str()
            .unwrap()
            .to_string();

        let mut services_map = serde_json::Map::new();
        for key in [
            "clean_milk_production",
            "mineral_mixture",
            "cattle_feed",
            "fodder_seeds",
            "artificial_insemination",
        ] {
            services_map.insert(key.to_string(), json!({ "received": true }));
        }
        services_map.insert(
            custom_key.clone(),
            json!({ "received": true, "detail": "Bonus (100%)+[A-Z].*?^$" }),
        );

        let (cr_st, _, created_rec) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&admin_token),
            Some(json!({
                "village_id": "thirumanagalam",
                "society_id": thm_soc_id,
                "sl_no": 999,
                "member_number": "THM-REGEX-999",
                "member_name": "zZz Regex Member",
                "milk_quantity_liters": 125.75,
                "milch_animals_in_milk": 4,
                "milch_animals_dry": 2,
                "source_sheet": "ParitySheet",
                "remarks": "Special [note]+(test)$1",
                "services": Value::Object(services_map)
            })),
        )
        .await;
        assert_eq!(cr_st, StatusCode::CREATED, "create special record: {created_rec}");

        // 1. Verify full scope summary is independent of active table filters and preserves zero-record society.
        let (st_unfiltered, _, unfiltered) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&limit=200",
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st_unfiltered, StatusCode::OK);
        let summary_unfiltered = &unfiltered["summary"];
        assert!(
            summary_unfiltered["societies"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["society_id"] == empty_soc_id && s["records"] == 0),
            "zero-record society must be preserved in summary.societies"
        );

        // Apply narrow table filters (society_id + tab + source_sheet + search with regex metacharacters)
        let (st_filtered, _, filtered) = send_json(
            &ctx.app,
            Method::GET,
            &format!(
                "/api/records?village_id=thirumanagalam&society_id={thm_soc_id}&tab=multi_service&source_sheet=ParitySheet&category=ParityCategory&service={custom_key}&search=%5Bnote%5D%2B%28test%29%241"
            ),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st_filtered, StatusCode::OK, "filtered query failed: {filtered}");
        assert_eq!(filtered["pagination"]["total_items"], 1);
        assert_eq!(filtered["records"][0]["member_number"], "THM-REGEX-999");
        // Summary MUST remain identical to unfiltered scope summary
        assert_eq!(filtered["summary"], *summary_unfiltered);

        // Search matching services.*.detail with regex metacharacters
        let (st_detail, _, detail_res) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&search=%28100%25%29%2B%5BA-Z%5D.%2A%3F%5E%24",
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st_detail, StatusCode::OK);
        assert_eq!(detail_res["pagination"]["total_items"], 1);
        assert_eq!(detail_res["records"][0]["member_number"], "THM-REGEX-999");

        // Search matching sl_no string
        let (st_sl, _, sl_res) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&search=999",
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st_sl, StatusCode::OK);
        assert!(
            sl_res["records"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["member_number"] == "THM-REGEX-999")
        );

        // 2. Verify all sort keys (asc and desc) for both single-village and all-village admin queries.
        for scope_param in ["village_id=thirumanagalam", "village_id=all"] {
            for sort_key in [
                "sl_no",
                "name",
                "member_number",
                "society",
                "milk",
                "in_milk",
                "dry",
                "services",
                "updated",
            ] {
                for order in ["asc", "desc"] {
                    let uri = format!(
                        "/api/records?{scope_param}&sort={sort_key}&order={order}&page=1&limit=200"
                    );
                    let (st, _, body) =
                        send_json(&ctx.app, Method::GET, &uri, Some(&admin_token), None).await;
                    assert_eq!(st, StatusCode::OK, "failed for {uri}: {body}");
                    let recs = body["records"].as_array().unwrap();
                    assert!(!recs.is_empty());

                    let desc = order == "desc";
                    for win in recs.windows(2) {
                        let a = &win[0];
                        let b = &win[1];
                        let ord = match sort_key {
                            "name" => a["member_name"]
                                .as_str()
                                .unwrap()
                                .to_lowercase()
                                .cmp(&b["member_name"].as_str().unwrap().to_lowercase()),
                            "member_number" => a["member_number"]
                                .as_str()
                                .unwrap()
                                .to_lowercase()
                                .cmp(&b["member_number"].as_str().unwrap().to_lowercase()),
                            "society" => a["society_name"]
                                .as_str()
                                .unwrap()
                                .to_lowercase()
                                .cmp(&b["society_name"].as_str().unwrap().to_lowercase())
                                .then(
                                    a["sl_no"]
                                        .as_i64()
                                        .unwrap()
                                        .cmp(&b["sl_no"].as_i64().unwrap()),
                                ),
                            "milk" => a["milk_quantity_liters"]
                                .as_f64()
                                .unwrap()
                                .partial_cmp(&b["milk_quantity_liters"].as_f64().unwrap())
                                .unwrap_or(std::cmp::Ordering::Equal),
                            "in_milk" => a["milch_animals_in_milk"]
                                .as_u64()
                                .unwrap()
                                .cmp(&b["milch_animals_in_milk"].as_u64().unwrap()),
                            "dry" => a["milch_animals_dry"]
                                .as_u64()
                                .unwrap()
                                .cmp(&b["milch_animals_dry"].as_u64().unwrap()),
                            "services" => a["services_count"]
                                .as_u64()
                                .unwrap()
                                .cmp(&b["services_count"].as_u64().unwrap()),
                            "updated" => a["updated_at"]
                                .as_str()
                                .unwrap()
                                .cmp(b["updated_at"].as_str().unwrap()),
                            _ => a["village_id"]
                                .as_str()
                                .unwrap()
                                .cmp(b["village_id"].as_str().unwrap())
                                .then(
                                    a["sl_no"]
                                        .as_i64()
                                        .unwrap()
                                        .cmp(&b["sl_no"].as_i64().unwrap()),
                                ),
                        };
                        let directed = if desc { ord.reverse() } else { ord };
                        assert_ne!(
                            directed,
                            std::cmp::Ordering::Greater,
                            "sort order violated for {uri}: {:?} before {:?}",
                            a,
                            b
                        );
                    }
                }
            }
        }

        // 3. Verify pagination clamping (page=999 clamps to last page and returns records)
        let (st_clamp, _, clamped) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&page=999&limit=5",
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st_clamp, StatusCode::OK);
        let total_pages = clamped["pagination"]["total_pages"].as_u64().unwrap();
        assert_eq!(clamped["pagination"]["page"].as_u64().unwrap(), total_pages);
        assert!(!clamped["records"].as_array().unwrap().is_empty());

        // 4. Verify village_user and society_user roles preserve exact scope & summary rules
        let (vu_token, _) = login_as(&ctx.app, "thirumanagalam", "Aavin@Thm2026").await;
        let (st_vu, _, vu_res) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?tab=high_yield&limit=50",
            Some(&vu_token),
            None,
        )
        .await;
        assert_eq!(st_vu, StatusCode::OK);
        assert_eq!(vu_res["summary"], *summary_unfiltered);
        for rec in vu_res["records"].as_array().unwrap() {
            assert!(rec["milk_quantity_liters"].as_f64().unwrap() >= 80.0);
        }

        // Create a society_user for thm_soc_id and verify summary is restricted to that society only
        let (su_create_st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/users",
            Some(&admin_token),
            Some(json!({
                "username": "parity_soc_op",
                "password": "ParitySoc@2026",
                "role": "society_user",
                "village_id": "thirumanagalam",
                "society_id": thm_soc_id
            })),
        )
        .await;
        assert_eq!(su_create_st, StatusCode::CREATED);
        let (su_token, _) = login_as(&ctx.app, "parity_soc_op", "ParitySoc@2026").await;
        let (st_su, _, su_res) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?tab=in_milk&limit=50",
            Some(&su_token),
            None,
        )
        .await;
        assert_eq!(st_su, StatusCode::OK);
        assert_eq!(su_res["summary"]["societies"].as_array().unwrap().len(), 1);
        assert_eq!(su_res["summary"]["societies"][0]["society_id"], thm_soc_id);
        for rec in su_res["records"].as_array().unwrap() {
            assert_eq!(rec["society_id"], thm_soc_id);
            assert!(rec["milch_animals_in_milk"].as_u64().unwrap() > 0);
        }
    })
    .await;
}

#[tokio::test]
async fn test_import_preview_indexed_status_and_sl_no_parity() {
    with_test_app(10, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        // Grab existing records in thirumanagalam to know max(sl_no) and an existing member_number.
        let (_, _, list_body) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&limit=200",
            Some(&admin_token),
            None,
        )
        .await;
        let existing_member = list_body["records"][0]["member_number"]
            .as_str()
            .unwrap()
            .to_string();
        let expected_next_sl = list_body["summary"]["next_sl_no"].as_i64().unwrap();

        let csv_content = format!(
            "Sl. No.,Member Number,Member Name,Quantity of Milk Poured (Ltrs),In Milk,Dry\n\
             1,{existing_member},Existing Producer,55.5,2,1\n\
             ,NEW-PARITY-001,New Producer One,40.0,1,0\n\
             ,NEW-PARITY-002,New Producer Two,30.25,1,1\n"
        );
        let (ct, body) = build_multipart_body("file", "parity.csv", csv_content.as_bytes());
        let (st, _, raw) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/preview?village_id=thirumanagalam",
            Some(&admin_token),
            Some(&ct),
            body,
        )
        .await;
        assert_eq!(st, StatusCode::OK, "import preview failed: {}", String::from_utf8_lossy(&raw));
        let preview: Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(preview["existing_count"], 1);
        assert_eq!(preview["new_count"], 2);
        let rows = preview["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["member_number"], existing_member);
        assert_eq!(rows[0]["status"], "existing");
        assert_eq!(rows[0]["sl_no"], 1);
        assert_eq!(rows[1]["member_number"], "NEW-PARITY-001");
        assert_eq!(rows[1]["status"], "new");
        assert_eq!(rows[1]["sl_no"], expected_next_sl);
        assert_eq!(rows[2]["member_number"], "NEW-PARITY-002");
        assert_eq!(rows[2]["status"], "new");
        assert_eq!(rows[2]["sl_no"], expected_next_sl + 1);
    })
    .await;
}

#[tokio::test]
async fn test_list_records_single_village_normalizes_at_most_limit_rows_and_has_indexes() {
    with_test_app(10, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        // Verify all 8 record indexes exist (5 original + 3 new compound/updated_at indexes).
        let index_names = ctx
            .db
            .records_collection("thirumanagalam")
            .list_index_names()
            .await
            .expect("list_index_names");
        for expected in [
            "member_number_1",
            "sl_no_1",
            "society_id_1",
            "milk_quantity_liters_-1",
            "source_sheet_1",
            "society_id_1_sl_no_1",
            "society_id_1_milk_quantity_liters_-1",
            "updated_at_-1",
        ] {
            assert!(
                index_names.iter().any(|n| n == expected),
                "missing expected index '{expected}' in {index_names:?}"
            );
        }

        // Insert 40 additional records into thirumanagalam so it has 50+ records total.
        let (_, _, init_body) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&limit=1",
            Some(&admin_token),
            None,
        )
        .await;
        let soc_id = init_body["summary"]["societies"][0]["society_id"]
            .as_str()
            .unwrap()
            .to_string();
        let start_sl = init_body["summary"]["next_sl_no"].as_i64().unwrap();

        for i in 0..40 {
            let (st, _, body) = send_json(
                &ctx.app,
                Method::POST,
                "/api/records",
                Some(&admin_token),
                Some(json!({
                    "village_id": "thirumanagalam",
                    "society_id": soc_id,
                    "sl_no": start_sl + i,
                    "member_number": format!("NORM-TEST-{i:03}"),
                    "member_name": format!("Norm Producer {i:03}"),
                    "milk_quantity_liters": 20.0 + (i as f64),
                    "milch_animals_in_milk": 1,
                    "milch_animals_dry": 0
                })),
            )
            .await;
            assert_eq!(st, StatusCode::CREATED, "insert record {i}: {body}");
        }

        // Request limit=10 on a village with 52+ records and assert MemberRecordDto::from_doc
        // was called at most 10 times (never once per scanned village document).
        let ((st, _, body), norm_count) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_json(
                    &ctx.app,
                    Method::GET,
                    "/api/records?village_id=thirumanagalam&page=1&limit=10&sort=milk&order=desc",
                    Some(&admin_token),
                    None,
                )
            })
            .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(body["records"].as_array().unwrap().len(), 10);
        assert!(body["summary"]["total_records"].as_u64().unwrap() >= 52);
        assert!(
            norm_count <= 10,
            "expected at most 10 MemberRecordDto normalizations for limit=10, got {norm_count}"
        );

        // Also test multi-village admin query with limit=7 normalizes at most 7 rows.
        let ((st_all, _, body_all), norm_count_all) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_json(
                    &ctx.app,
                    Method::GET,
                    "/api/records?village_id=all&page=1&limit=7&sort=milk&order=desc",
                    Some(&admin_token),
                    None,
                )
            })
            .await;
        assert_eq!(st_all, StatusCode::OK);
        assert_eq!(body_all["records"].as_array().unwrap().len(), 7);
        assert!(
            norm_count_all <= 7,
            "expected at most 7 MemberRecordDto normalizations for all-village limit=7, got {norm_count_all}"
        );
    })
    .await;
}

/// Reference baseline computation for `/api/analytics` using in-memory `MemberRecordDto::from_doc`
/// over the live MongoDB collections, used to verify exact JSON parity of the MongoDB `$facet` pipeline.
async fn reference_analytics_json(
    db: &aavin_membadu_backend::db::Db,
    scoped_villages: &[String],
    society_filter: Option<&str>,
    auth_society_code: &str,
) -> Value {
    use aavin_membadu_backend::{
        models::{CustomSchemeDoc, MemberRecordDto, MilkSocietyDoc},
        schema::SERVICE_COLUMNS,
    };
    use futures_util::TryStreamExt;
    use mongodb::bson::doc;
    use std::collections::BTreeMap;

    let round1 = |v: f64| (v * 10.0).round() / 10.0;
    let round2 = |v: f64| (v * 100.0).round() / 100.0;

    let mut cs_cur = db.custom_schemes_collection().find(doc! {}).await.unwrap();
    let mut custom_schemes: Vec<CustomSchemeDoc> = Vec::new();
    while let Some(c) = cs_cur.try_next().await.unwrap() {
        if c.active {
            custom_schemes.push(c);
        }
    }
    custom_schemes.sort_by(|a, b| a.code.cmp(&b.code));

    let mut soc_cur = db.milk_societies_collection().find(doc! {}).await.unwrap();
    let mut societies: Vec<MilkSocietyDoc> = Vec::new();
    while let Some(s) = soc_cur.try_next().await.unwrap() {
        if scoped_villages.contains(&s.village_id)
            && society_filter.is_none_or(|sf| s.society_id == sf)
        {
            societies.push(s);
        }
    }

    let mut records: Vec<MemberRecordDto> = Vec::new();
    for vid in scoped_villages {
        let mut cur = db.records_collection(vid).find(doc! {}).await.unwrap();
        while let Some(doc) = cur.try_next().await.unwrap() {
            let dto = MemberRecordDto::from_doc(doc, &custom_schemes);
            if society_filter.is_none_or(|sf| dto.society_id == sf) {
                records.push(dto);
            }
        }
    }

    let total_members = records.len();
    let total_milk_liters: f64 = records.iter().map(|r| r.milk_quantity_liters).sum();
    let avg_milk_liters = if total_members > 0 {
        total_milk_liters / total_members as f64
    } else {
        0.0
    };
    let max_milk_liters = records
        .iter()
        .map(|r| r.milk_quantity_liters)
        .fold(0.0_f64, f64::max);
    let total_in_milk: u64 = records.iter().map(|r| r.milch_animals_in_milk as u64).sum();
    let total_dry: u64 = records.iter().map(|r| r.milch_animals_dry as u64).sum();
    let total_animals = total_in_milk + total_dry;
    let lactating_ratio_pct = if total_animals > 0 {
        (total_in_milk as f64 / total_animals as f64) * 100.0
    } else {
        0.0
    };

    let mut total_service_allocations = 0_usize;
    let mut service_adoption = Vec::new();
    let mut cat_map: BTreeMap<String, (usize, usize)> = BTreeMap::new();

    for svc in SERVICE_COLUMNS {
        let count = records
            .iter()
            .filter(|r| r.services.get(svc.key).is_some_and(|e| e.received))
            .count();
        total_service_allocations += count;
        let pct = if total_members > 0 {
            (count as f64 / total_members as f64) * 100.0
        } else {
            0.0
        };
        service_adoption.push(json!({
            "column_no": svc.column_no,
            "key": svc.key,
            "label": svc.label,
            "tamil_label": svc.tamil_label,
            "category": svc.category,
            "is_custom": false,
            "count": count,
            "percentage": round1(pct),
        }));
        let e = cat_map.entry(svc.category.to_string()).or_insert((0, 0));
        e.0 += 1;
        e.1 += count;
    }

    for (idx, cs) in custom_schemes.iter().enumerate() {
        let count = records
            .iter()
            .filter(|r| r.services.get(&cs.key).is_some_and(|e| e.received))
            .count();
        total_service_allocations += count;
        let pct = if total_members > 0 {
            (count as f64 / total_members as f64) * 100.0
        } else {
            0.0
        };
        service_adoption.push(json!({
            "column_no": (31 + idx) as u8,
            "key": cs.key,
            "label": cs.label,
            "tamil_label": cs.tamil_label,
            "category": cs.category,
            "is_custom": true,
            "count": count,
            "percentage": round1(pct),
        }));
        let e = cat_map.entry(cs.category.clone()).or_insert((0, 0));
        e.0 += 1;
        e.1 += count;
    }

    let category_breakdown: Vec<Value> = cat_map
        .into_iter()
        .map(|(cat, (svc_cnt, allocs))| {
            let max_possible = total_members * svc_cnt;
            let cov = if max_possible > 0 {
                (allocs as f64 / max_possible as f64) * 100.0
            } else {
                0.0
            };
            json!({
                "category": cat,
                "service_count": svc_cnt,
                "total_allocations": allocs,
                "coverage_pct": round1(cov),
            })
        })
        .collect();

    let bucket_ranges: [(&str, f64, f64); 5] = [
        ("0–35 L", 0.0, 35.0),
        ("35–70 L", 35.0, 70.0),
        ("70–105 L", 70.0, 105.0),
        ("105–140 L", 105.0, 140.0),
        ("140+ L", 140.0, f64::INFINITY),
    ];
    let milk_distribution: Vec<Value> = bucket_ranges
        .iter()
        .map(|(label, lo, hi)| {
            let m: Vec<&MemberRecordDto> = records
                .iter()
                .filter(|r| r.milk_quantity_liters >= *lo && r.milk_quantity_liters < *hi)
                .collect();
            let sum: f64 = m.iter().map(|r| r.milk_quantity_liters).sum();
            json!({ "label": label, "members": m.len(), "total_milk": round2(sum) })
        })
        .collect();

    let herd_ranges: [(&str, u32, u32); 4] = [
        ("0–2 Animals", 0, 2),
        ("3–4 Animals", 3, 4),
        ("5–6 Animals", 5, 6),
        ("7+ Animals", 7, u32::MAX),
    ];
    let herd_buckets: Vec<Value> = herd_ranges
        .iter()
        .map(|(label, lo, hi)| {
            let m: Vec<&MemberRecordDto> = records
                .iter()
                .filter(|r| r.total_milch_animals >= *lo && r.total_milch_animals <= *hi)
                .collect();
            let cnt = m.len();
            let milk_sum: f64 = m.iter().map(|r| r.milk_quantity_liters).sum();
            let anim_sum: u64 = m.iter().map(|r| r.total_milch_animals as u64).sum();
            json!({
                "label": label,
                "members": cnt,
                "avg_milk_liters": if cnt > 0 { round1(milk_sum / cnt as f64) } else { 0.0 },
                "total_animals": anim_sum,
            })
        })
        .collect();

    let mut sorted = records.clone();
    sorted.sort_by(|a, b| {
        b.milk_quantity_liters
            .partial_cmp(&a.milk_quantity_liters)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let top_producers: Vec<Value> = sorted
        .into_iter()
        .take(10)
        .map(|r| {
            json!({
                "id": r.id,
                "sl_no": r.sl_no,
                "member_number": r.member_number,
                "member_name": r.member_name,
                "village_id": r.village_id,
                "society_id": r.society_id,
                "society_name": r.society_name,
                "milk_quantity_liters": r.milk_quantity_liters,
                "milch_animals_in_milk": r.milch_animals_in_milk,
                "milch_animals_dry": r.milch_animals_dry,
                "services_count": r.services_count,
            })
        })
        .collect();

    let mut sheet_map: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    for r in &records {
        let e = sheet_map.entry(r.source_sheet.clone()).or_insert((0, 0.0));
        e.0 += 1;
        e.1 += r.milk_quantity_liters;
    }
    let source_sheets: Vec<Value> = sheet_map
        .into_iter()
        .map(|(name, (cnt, milk))| json!({ "sheet_name": name, "records": cnt, "total_milk": round2(milk) }))
        .collect();

    let mut soc_stats: BTreeMap<String, (usize, f64, u64, u64, usize)> = BTreeMap::new();
    for r in &records {
        let e = soc_stats.entry(r.society_id.clone()).or_insert((0, 0.0, 0, 0, 0));
        e.0 += 1;
        e.1 += r.milk_quantity_liters;
        e.2 += r.milch_animals_in_milk as u64;
        e.3 += r.milch_animals_dry as u64;
        e.4 += r.services_count;
    }
    let society_breakdown: Vec<Value> = societies
        .iter()
        .map(|s| {
            let (cnt, milk, im, dry, svcs) = soc_stats
                .get(&s.society_id)
                .copied()
                .unwrap_or((0, 0.0, 0, 0, 0));
            json!({
                "society_id": s.society_id,
                "code": s.code,
                "name": s.name,
                "tamil_name": s.tamil_name,
                "village_id": s.village_id,
                "village_name": s.village_name,
                "members": cnt,
                "total_milk": round2(milk),
                "in_milk": im,
                "dry": dry,
                "services_count": svcs,
            })
        })
        .collect();

    let mut v_cur = db.villages_collection().find(doc! {}).await.unwrap();
    let mut v_names: BTreeMap<String, String> = BTreeMap::new();
    while let Some(v) = v_cur.try_next().await.unwrap() {
        v_names.insert(v.id, v.name);
    }
    let village_breakdown: Vec<Value> = scoped_villages
        .iter()
        .map(|vid| {
            let v_socs: Vec<&Value> = society_breakdown
                .iter()
                .filter(|s| s["village_id"].as_str() == Some(vid.as_str()))
                .collect();
            let members: u64 = v_socs.iter().map(|s| s["members"].as_u64().unwrap()).sum();
            let total_milk: f64 = v_socs.iter().map(|s| s["total_milk"].as_f64().unwrap()).sum();
            let in_milk: u64 = v_socs.iter().map(|s| s["in_milk"].as_u64().unwrap()).sum();
            let dry: u64 = v_socs.iter().map(|s| s["dry"].as_u64().unwrap()).sum();
            let svcs: u64 = v_socs
                .iter()
                .map(|s| s["services_count"].as_u64().unwrap())
                .sum();
            json!({
                "village_id": vid,
                "village_name": v_names.get(vid).cloned().unwrap_or_else(|| vid.clone()),
                "societies": v_socs.len(),
                "members": members,
                "total_milk": round2(total_milk),
                "in_milk": in_milk,
                "dry": dry,
                "services_count": svcs,
            })
        })
        .collect();

    let avg_services_per_member = if total_members > 0 {
        total_service_allocations as f64 / total_members as f64
    } else {
        0.0
    };
    let (resp_vid, resp_vname, resp_code) = if scoped_villages.len() == 1 {
        let vid = scoped_villages[0].clone();
        let vname = v_names.get(&vid).cloned().unwrap_or_else(|| vid.clone());
        (vid, vname, auth_society_code.to_string())
    } else {
        (
            "all".to_string(),
            "Madurai Union (All Villages)".to_string(),
            "MDMPU".to_string(),
        )
    };

    json!({
        "village_id": resp_vid,
        "village_name": resp_vname,
        "society_code": resp_code,
        "total_members": total_members,
        "total_milk_liters": round2(total_milk_liters),
        "avg_milk_liters": round1(avg_milk_liters),
        "max_milk_liters": round2(max_milk_liters),
        "total_in_milk": total_in_milk,
        "total_dry": total_dry,
        "total_animals": total_animals,
        "lactating_ratio_pct": round1(lactating_ratio_pct),
        "total_service_allocations": total_service_allocations,
        "avg_services_per_member": round1(avg_services_per_member),
        "service_adoption": service_adoption,
        "category_breakdown": category_breakdown,
        "milk_distribution": milk_distribution,
        "herd_buckets": herd_buckets,
        "top_producers": top_producers,
        "source_sheets": source_sheets,
        "society_breakdown": society_breakdown,
        "village_breakdown": village_breakdown,
    })
}

#[tokio::test]
async fn test_analytics_org_and_schema_parity_edge_cases_and_regression() {
    use aavin_membadu_backend::models::{count_received_services, MemberRecordDoc, ServiceEntry};
    use chrono::Utc;
    use futures_util::TryStreamExt;
    use mongodb::bson::{doc, oid::ObjectId};
    use std::collections::BTreeMap;

    with_test_app(15, |ctx| async move {
        let (admin_token, admin_user) = login_as(&ctx.app, "admin", &admin_seed_password()).await;
        let (village_token, village_user) =
            login_as(&ctx.app, "thirumanagalam", "Aavin@Thm2026").await;

        // Grab a society under thirumanagalam and create a society_user for it
        let (_, _, soc_list) = send_json(
            &ctx.app,
            Method::GET,
            "/api/org/societies?village_id=thirumanagalam",
            Some(&admin_token),
            None,
        )
        .await;
        let thm_soc_id = soc_list[0]["society_id"].as_str().unwrap().to_string();
        let thm_soc_name = soc_list[0]["name"].as_str().unwrap().to_string();
        let thm_soc_code = soc_list[0]["code"].as_str().unwrap().to_string();

        let (su_st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/users",
            Some(&admin_token),
            Some(json!({
                "username": "agg_parity_soc",
                "password": "AggParity@2026",
                "role": "society_user",
                "village_id": "thirumanagalam",
                "society_id": thm_soc_id
            })),
        )
        .await;
        assert_eq!(su_st, StatusCode::CREATED);
        let (soc_token, soc_user) = login_as(&ctx.app, "agg_parity_soc", "AggParity@2026").await;

        // Edge case 1: Create an empty village with 0 records
        let (ev_st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/villages",
            Some(&admin_token),
            Some(json!({
                "id": "empty_parity_village",
                "name": "Empty Parity Village",
                "tamil_name": "காலி கிராமம்",
                "society_code": "MD-EMP-99",
                "district_code": "MDU",
                "union_code": "MDMPU",
                "bmc_code": "THM-BMC"
            })),
        )
        .await;
        assert_eq!(ev_st, StatusCode::CREATED);

        // Edge case 2: Insert a raw record directly in MongoDB with:
        // - received=false + non-empty whitespace-trimmed detail ("  50 kg feed  ") -> MUST count as received
        // - received=false + whitespace-only detail ("   \t  ") -> MUST NOT count as received
        // - legacy/unregistered custom service key ("legacy_old_scheme") with received=true -> MUST count in
        //   per-record services_count (top_producers, society_breakdown, org services_availed)
        //   but NOT in total_service_allocations (which only sums SERVICE_COLUMNS + active custom_schemes)
        // - distinct highest milk_quantity_liters (999.75) so it is guaranteed #1 in top_producers
        let now = Utc::now();
        let mut edge_services = BTreeMap::new();
        edge_services.insert(
            "cattle_feed".to_string(),
            ServiceEntry {
                received: false,
                detail: Some("  50 kg feed  ".to_string()),
            },
        );
        edge_services.insert(
            "mineral_mixture".to_string(),
            ServiceEntry {
                received: false,
                detail: Some("   \t\n  ".to_string()),
            },
        );
        edge_services.insert(
            "legacy_old_scheme".to_string(),
            ServiceEntry {
                received: true,
                detail: Some("2024 grant".to_string()),
            },
        );
        let edge_services_count = count_received_services(&edge_services) as u32;
        let mut edge_doc = MemberRecordDoc {
            id: ObjectId::new(),
            village_id: "thirumanagalam".to_string(),
            society_id: thm_soc_id.clone(),
            society_name: thm_soc_name,
            society_code: thm_soc_code,
            sl_no: 9999,
            member_number: "EDGE-PARITY-9999".to_string(),
            member_name: "Edge Parity Producer".to_string(),
            milk_quantity_liters: 999.75,
            milch_animals_in_milk: 6,
            milch_animals_dry: 2,
            services_count: edge_services_count,
            received_services: Vec::new(),
            search_tokens: Vec::new(),
            services: edge_services,
            source_sheet: "EdgeSheet".to_string(),
            remarks: None,
            created_by: "test".to_string(),
            created_at: now,
            updated_at: now,
        };
        edge_doc.refresh_materialized_fields();
        ctx.db
            .records_collection("thirumanagalam")
            .insert_one(edge_doc)
            .await
            .unwrap();

        // Collect all village IDs in DB order
        let mut v_cur = ctx.db.villages_collection().find(doc! {}).await.unwrap();
        let mut all_vids = Vec::new();
        while let Some(v) = v_cur.try_next().await.unwrap() {
            all_vids.push(v.id);
        }

        // 1. Parity + zero-DTO-normalization regression for /api/analytics across all scopes & roles
        let soc_analytics_uri =
            format!("/api/analytics?village_id=thirumanagalam&society_id={thm_soc_id}");
        let analytics_cases = [
            (
                "/api/analytics",
                &admin_token,
                all_vids.clone(),
                None,
                admin_user["society_code"].as_str().unwrap(),
            ),
            (
                "/api/analytics?village_id=thirumanagalam",
                &admin_token,
                vec!["thirumanagalam".to_string()],
                None,
                admin_user["society_code"].as_str().unwrap(),
            ),
            (
                "/api/analytics?village_id=empty_parity_village",
                &admin_token,
                vec!["empty_parity_village".to_string()],
                None,
                admin_user["society_code"].as_str().unwrap(),
            ),
            (
                soc_analytics_uri.as_str(),
                &admin_token,
                vec!["thirumanagalam".to_string()],
                Some(thm_soc_id.as_str()),
                admin_user["society_code"].as_str().unwrap(),
            ),
            (
                "/api/analytics",
                &village_token,
                vec!["thirumanagalam".to_string()],
                None,
                village_user["society_code"].as_str().unwrap(),
            ),
            (
                "/api/analytics",
                &soc_token,
                vec!["thirumanagalam".to_string()],
                Some(thm_soc_id.as_str()),
                soc_user["society_code"].as_str().unwrap(),
            ),
        ];

        for (uri, tok, scoped, soc_f, scode) in &analytics_cases {
            let expected = reference_analytics_json(&ctx.db, scoped, *soc_f, scode).await;
            let ((st, _, actual), norm_count) =
                aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                    send_json(&ctx.app, Method::GET, uri, Some(tok), None)
                })
                .await;
            assert_eq!(st, StatusCode::OK, "analytics failed for {uri}");
            assert_eq!(
                norm_count, 0,
                "get_analytics ({uri}) must not call MemberRecordDto::from_doc, got {norm_count}"
            );
            assert_eq!(actual, expected, "analytics JSON parity mismatch for {uri}");
        }

        // Verify the edge-case producer is #1 in top_producers with services_count == 2
        // (cattle_feed via trimmed detail + legacy_old_scheme; mineral_mixture whitespace-only excluded)
        let (_, _, soc_analytics) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/analytics?village_id=thirumanagalam&society_id={thm_soc_id}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(soc_analytics["top_producers"][0]["member_number"], "EDGE-PARITY-9999");
        assert_eq!(soc_analytics["top_producers"][0]["services_count"], 2);
        // Verify society_breakdown services_count > total_service_allocations because of legacy_old_scheme
        let soc_bd_svcs = soc_analytics["society_breakdown"][0]["services_count"]
            .as_u64()
            .unwrap();
        let total_allocs = soc_analytics["total_service_allocations"].as_u64().unwrap();
        assert_eq!(
            soc_bd_svcs,
            total_allocs + 1,
            "society_breakdown.services_count must include legacy_old_scheme while total_service_allocations excludes it"
        );

        // 2. Regression + parity for /api/org/hierarchy and /api/org/societies across all 3 roles
        for (role_label, tok) in [
            ("admin", admin_token.as_str()),
            ("village_user", village_token.as_str()),
            ("society_user", soc_token.as_str()),
        ] {
            let ((h_st, _, hierarchy), h_norms) =
                aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                    send_json(&ctx.app, Method::GET, "/api/org/hierarchy", Some(tok), None)
                })
                .await;
            assert_eq!(h_st, StatusCode::OK, "hierarchy failed for {role_label}");
            assert_eq!(
                h_norms, 0,
                "get_hierarchy ({role_label}) must not call MemberRecordDto::from_doc, got {h_norms}"
            );

            let ((s_st, _, societies), s_norms) =
                aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                    send_json(&ctx.app, Method::GET, "/api/org/societies", Some(tok), None)
                })
                .await;
            assert_eq!(s_st, StatusCode::OK, "list_societies failed for {role_label}");
            assert_eq!(
                s_norms, 0,
                "list_societies ({role_label}) must not call MemberRecordDto::from_doc, got {s_norms}"
            );

            // milk_societies in /api/org/hierarchy must match /api/org/societies identically
            assert_eq!(
                hierarchy["milk_societies"], societies,
                "hierarchy.milk_societies != list_societies for {role_label}"
            );

            // Cross-check thm_soc_id stats against analytics society_breakdown
            let soc_entry = societies
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["society_id"] == thm_soc_id)
                .expect("thm_soc_id present in societies");
            assert_eq!(
                soc_entry["services_availed"].as_u64().unwrap(),
                soc_bd_svcs,
                "org services_availed must match analytics society_breakdown.services_count for {role_label}"
            );
            assert_eq!(
                soc_entry["members_count"],
                soc_analytics["society_breakdown"][0]["members"]
            );
            assert_eq!(
                soc_entry["total_milk_liters"],
                soc_analytics["society_breakdown"][0]["total_milk"]
            );
        }

        // 3. Regression + mutation invalidation for /api/schema ETag short-circuit
        let ((st_cold, headers_cold, body_cold), cold_scans) =
            aavin_membadu_backend::routes::auth::with_schema_full_scan_counter(|| {
                send_raw(&ctx.app, Method::GET, "/api/schema", None, None, Vec::new())
            })
            .await;
        assert_eq!(st_cold, StatusCode::OK);
        assert_eq!(cold_scans, 1, "cold /api/schema should perform 1 full scan");
        assert!(!body_cold.is_empty());
        let etag1 = headers_cold
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .expect("etag on cold /api/schema")
            .to_string();
        assert_eq!(
            headers_cold.get("cache-control").and_then(|v| v.to_str().ok()),
            Some("no-cache")
        );
        assert_eq!(
            headers_cold.get("vary").and_then(|v| v.to_str().ok()),
            Some("Accept-Encoding")
        );

        // Matching If-None-Match must return 304 Not Modified with 0 full scans!
        let (res_304, scans_304) =
            aavin_membadu_backend::routes::auth::with_schema_full_scan_counter(|| async {
                let req = Request::builder()
                    .method(Method::GET)
                    .uri("/api/schema")
                    .header("if-none-match", etag1.as_str())
                    .body(Body::empty())
                    .unwrap();
                ctx.app.clone().oneshot(req).await.unwrap()
            })
            .await;
        assert_eq!(res_304.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(
            scans_304, 0,
            "304 Not Modified on /api/schema must skip full collection scans"
        );
        assert_eq!(
            res_304.headers().get("etag").and_then(|v| v.to_str().ok()),
            Some(etag1.as_str())
        );

        // Mutate metadata (create a new milk society) -> same If-None-Match must now return 200 OK with a new ETag!
        let (mut_st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/societies",
            Some(&admin_token),
            Some(json!({
                "village_id": "empty_parity_village",
                "code": "EMP-S01",
                "name": "Empty Village Society 1",
                "tamil_name": "காலி சங்கம் 1"
            })),
        )
        .await;
        assert_eq!(mut_st, StatusCode::CREATED);

        let (res_after_mut, scans_after_mut) =
            aavin_membadu_backend::routes::auth::with_schema_full_scan_counter(|| async {
                let req = Request::builder()
                    .method(Method::GET)
                    .uri("/api/schema")
                    .header("if-none-match", etag1.as_str())
                    .body(Body::empty())
                    .unwrap();
                ctx.app.clone().oneshot(req).await.unwrap()
            })
            .await;
        assert_eq!(
            res_after_mut.status(),
            StatusCode::OK,
            "stale ETag after metadata mutation must return 200 OK"
        );
        assert_eq!(scans_after_mut, 1);
        let etag2 = res_after_mut
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .expect("new etag")
            .to_string();
        assert_ne!(etag1, etag2, "ETag must change after metadata mutation");
    })
    .await;
}

#[tokio::test]
async fn test_export_filter_sort_pushdown_ids_and_ordering() {
    with_test_app(5, |ctx| async move {
        let admin_pass = admin_seed_password();
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_pass).await;

        let (_, _, schema) = send_json(&ctx.app, Method::GET, "/api/schema", None, None).await;
        let societies = schema["milk_societies"].as_array().unwrap();
        let melur_soc_id = societies
            .iter()
            .find(|s| s["village_id"] == "melur")
            .expect("melur society")
            ["society_id"]
            .as_str()
            .unwrap()
            .to_string();
        let thm_soc_id = societies
            .iter()
            .find(|s| s["village_id"] == "thirumanagalam")
            .expect("thirumanagalam society")
            ["society_id"]
            .as_str()
            .unwrap()
            .to_string();

        let sheet = "EXPORT_PUSHDOWN_SHEET";
        let insert_rec = |village_id: &'static str,
                          society_id: String,
                          sl_no: i64,
                          member_number: &'static str,
                          member_name: &'static str,
                          milk: f64,
                          services: Value| {
            let app = ctx.app.clone();
            let token = admin_token.clone();
            async move {
                let (st, _, body) = send_json(
                    &app,
                    Method::POST,
                    "/api/records",
                    Some(&token),
                    Some(json!({
                        "village_id": village_id,
                        "society_id": society_id,
                        "sl_no": sl_no,
                        "member_number": member_number,
                        "member_name": member_name,
                        "milk_quantity_liters": milk,
                        "milch_animals_in_milk": 2,
                        "milch_animals_dry": 0,
                        "services": services,
                        "source_sheet": sheet
                    })),
                )
                .await;
                assert_eq!(st, StatusCode::CREATED, "insert {member_number}: {body}");
                body["id"].as_str().expect("record id").to_string()
            }
        };

        // Insert intentionally out of (village_id, sl_no) order to verify MongoDB sort + village ordering.
        let id_thm_20 = insert_rec(
            "thirumanagalam",
            thm_soc_id.clone(),
            9020,
            "EXP-THM-20",
            "Exp Thm Twenty",
            120.0,
            json!({ "cattle_feed": { "received": true, "detail": "50kg" } }),
        )
        .await;
        let id_thm_10 = insert_rec(
            "thirumanagalam",
            thm_soc_id.clone(),
            9010,
            "EXP-THM-10",
            "Exp Thm Ten",
            40.0,
            json!({ "mineral_mixture": { "received": true } }),
        )
        .await;
        let id_mlr_30 = insert_rec(
            "melur",
            melur_soc_id.clone(),
            9030,
            "EXP-MLR-30",
            "Exp Mlr Thirty",
            95.0,
            json!({ "cattle_feed": { "received": true, "detail": "25kg" } }),
        )
        .await;
        let _id_mlr_05 = insert_rec(
            "melur",
            melur_soc_id.clone(),
            9005,
            "EXP-MLR-05",
            "Exp Mlr Five",
            85.0,
            json!({ "mineral_mixture": { "received": true } }),
        )
        .await;

        let parse_csv_member_numbers = |bytes: &[u8]| -> Vec<String> {
            assert!(bytes.starts_with(b"\xEF\xBB\xBF"), "CSV must start with UTF-8 BOM");
            let mut rdr = csv::Reader::from_reader(&bytes[3..]);
            rdr.records()
                .map(|r| r.expect("valid csv row")[1].to_string())
                .collect()
        };

        // 1. Multi-village filtered export: preserves (village_id, sl_no) ascending order
        //    and only normalizes the 4 matched records (not all seeded records across villages).
        let uri_all = format!("/api/records/export/csv?village_id=all&source_sheet={sheet}");
        let ((st, headers, bytes), norm_count) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_raw(&ctx.app, Method::GET, &uri_all, Some(&admin_token), None, Vec::new())
            })
            .await;
        assert_eq!(st, StatusCode::OK);
        assert!(
            headers["content-disposition"]
                .to_str()
                .unwrap()
                .contains("aavin-membadu-madurai-union.csv")
        );
        assert_eq!(norm_count, 4, "should only normalize 4 matched records");
        assert_eq!(
            parse_csv_member_numbers(&bytes),
            vec!["EXP-MLR-05", "EXP-MLR-30", "EXP-THM-10", "EXP-THM-20"]
        );

        // 2. Compound filters across CSV, XLSX, and PDF only normalize matched rows (2 rows).
        let compound_qs =
            format!("village_id=all&source_sheet={sheet}&tab=high_yield&service=cattle_feed");
        let uri_csv = format!("/api/records/export/csv?{compound_qs}");
        let uri_xlsx = format!("/api/records/export/xlsx?{compound_qs}");
        let uri_pdf = format!("/api/records/export/pdf?{compound_qs}");

        let ((csv_st, _, csv_bytes), csv_norms) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_raw(&ctx.app, Method::GET, &uri_csv, Some(&admin_token), None, Vec::new())
            })
            .await;
        assert_eq!(csv_st, StatusCode::OK);
        assert_eq!(csv_norms, 2);
        assert_eq!(
            parse_csv_member_numbers(&csv_bytes),
            vec!["EXP-MLR-30", "EXP-THM-20"]
        );

        let ((xlsx_st, _, xlsx_bytes), xlsx_norms) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_raw(&ctx.app, Method::GET, &uri_xlsx, Some(&admin_token), None, Vec::new())
            })
            .await;
        assert_eq!(xlsx_st, StatusCode::OK);
        assert_eq!(xlsx_norms, 2);
        let mut wb = open_workbook_auto_from_rs(Cursor::new(xlsx_bytes)).unwrap();
        let sheet_name = wb.sheet_names()[0].clone();
        let range = wb.worksheet_range(&sheet_name).unwrap();
        let xlsx_members: Vec<String> = range
            .rows()
            .skip(2)
            .map(|row| row[1].to_string())
            .collect();
        assert_eq!(xlsx_members, vec!["EXP-MLR-30", "EXP-THM-20"]);

        let ((pdf_st, _, pdf_bytes), pdf_norms) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_raw(&ctx.app, Method::GET, &uri_pdf, Some(&admin_token), None, Vec::new())
            })
            .await;
        assert_eq!(pdf_st, StatusCode::OK);
        assert_eq!(pdf_norms, 2);
        let pdf_text = String::from_utf8_lossy(&pdf_bytes);
        assert!(pdf_text.starts_with("%PDF-"));
        assert!(pdf_text.trim_end().ends_with("%%EOF"));

        // 3. query.ids edge cases:
        // 3a. Valid + invalid mixed tokens, reverse order in query, whitespace around commas.
        let uri_ids = format!(
            "/api/records/export/csv?village_id=all&ids=%20{id_thm_20}%20,not-an-oid,%20{id_mlr_30}%20"
        );
        let ((ids_st, _, ids_bytes), ids_norms) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_raw(&ctx.app, Method::GET, &uri_ids, Some(&admin_token), None, Vec::new())
            })
            .await;
        assert_eq!(ids_st, StatusCode::OK);
        assert_eq!(ids_norms, 2);
        assert_eq!(
            parse_csv_member_numbers(&ids_bytes),
            vec!["EXP-MLR-30", "EXP-THM-20"]
        );

        // 3b. Combined ids + other filter ($and intersection).
        let uri_and = format!(
            "/api/records/export/csv?village_id=all&ids={id_thm_20},{id_thm_10}&tab=high_yield"
        );
        let ((and_st, _, and_bytes), and_norms) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_raw(&ctx.app, Method::GET, &uri_and, Some(&admin_token), None, Vec::new())
            })
            .await;
        assert_eq!(and_st, StatusCode::OK);
        assert_eq!(and_norms, 1);
        assert_eq!(parse_csv_member_numbers(&and_bytes), vec!["EXP-THM-20"]);

        // 3c. All-invalid ids -> short-circuit empty export with 0 normalizations.
        let ((bad_st, _, bad_bytes), bad_norms) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_raw(
                    &ctx.app,
                    Method::GET,
                    "/api/records/export/csv?village_id=all&ids=invalid-one,invalid-two",
                    Some(&admin_token),
                    None,
                    Vec::new(),
                )
            })
            .await;
        assert_eq!(bad_st, StatusCode::OK);
        assert_eq!(bad_norms, 0);
        assert!(parse_csv_member_numbers(&bad_bytes).is_empty());

        // 3d. Empty / whitespace-only ids -> omit _id filter and export full filtered scope.
        let uri_ws = format!(
            "/api/records/export/csv?village_id=all&ids=%20,%20&source_sheet={sheet}"
        );
        let ((ws_st, _, ws_bytes), ws_norms) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_raw(&ctx.app, Method::GET, &uri_ws, Some(&admin_token), None, Vec::new())
            })
            .await;
        assert_eq!(ws_st, StatusCode::OK);
        assert_eq!(ws_norms, 4);
        assert_eq!(
            parse_csv_member_numbers(&ws_bytes),
            vec!["EXP-MLR-05", "EXP-MLR-30", "EXP-THM-10", "EXP-THM-20"]
        );

        // 4. Single-village and society scope_slug naming preserved.
        let uri_vil = format!("/api/records/export/csv?village_id=melur&source_sheet={sheet}");
        let ((vil_st, vil_headers, vil_bytes), vil_norms) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_raw(&ctx.app, Method::GET, &uri_vil, Some(&admin_token), None, Vec::new())
            })
            .await;
        assert_eq!(vil_st, StatusCode::OK);
        assert_eq!(vil_norms, 2);
        assert!(
            vil_headers["content-disposition"]
                .to_str()
                .unwrap()
                .contains("aavin-membadu-melur.csv")
        );
        assert_eq!(
            parse_csv_member_numbers(&vil_bytes),
            vec!["EXP-MLR-05", "EXP-MLR-30"]
        );

        let uri_soc = format!(
            "/api/records/export/csv?village_id=melur&society_id={melur_soc_id}&source_sheet={sheet}"
        );
        let ((soc_st, soc_headers, _), soc_norms) =
            aavin_membadu_backend::models::with_dto_normalization_counter(|| {
                send_raw(&ctx.app, Method::GET, &uri_soc, Some(&admin_token), None, Vec::new())
            })
            .await;
        assert_eq!(soc_st, StatusCode::OK);
        assert_eq!(soc_norms, 2);
        assert!(
            soc_headers["content-disposition"]
                .to_str()
                .unwrap()
                .contains(&format!("aavin-membadu-{melur_soc_id}.csv"))
        );
    })
    .await;
}

#[tokio::test]
async fn test_records_include_summary_skips_aggregation_and_preserves_pagination() {
    with_test_app(20, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        // 1. Multi-village default (omitted include_summary) returns summary and runs fetch_village_summary
        let ((st_default, _, body_default), agg_default) =
            aavin_membadu_backend::routes::records::with_village_summary_counter(|| {
                send_json(
                    &ctx.app,
                    Method::GET,
                    "/api/records?page=1&limit=10&sort=sl_no&order=asc",
                    Some(&admin_token),
                    None,
                )
            })
            .await;
        assert_eq!(st_default, StatusCode::OK);
        assert!(agg_default > 0, "default request should execute summary aggregation");
        assert!(body_default.get("summary").is_some(), "default request must include summary");

        // 2. Multi-village include_summary=false omits summary, runs 0 aggregations, and matches records + pagination
        let ((st_no_sum, _, body_no_sum), agg_no_sum) =
            aavin_membadu_backend::routes::records::with_village_summary_counter(|| {
                send_json(
                    &ctx.app,
                    Method::GET,
                    "/api/records?page=1&limit=10&sort=sl_no&order=asc&include_summary=false",
                    Some(&admin_token),
                    None,
                )
            })
            .await;
        assert_eq!(st_no_sum, StatusCode::OK);
        assert_eq!(agg_no_sum, 0, "include_summary=false must not invoke fetch_village_summary");
        assert!(body_no_sum.get("summary").is_none(), "summary key must be omitted when include_summary=false");
        assert_eq!(body_no_sum["pagination"], body_default["pagination"]);
        assert_eq!(body_no_sum["records"], body_default["records"]);

        // 3. Multi-village filtered + non-default sort with include_summary=false matches include_summary=true
        let ((st_filt_true, _, body_filt_true), agg_filt_true) =
            aavin_membadu_backend::routes::records::with_village_summary_counter(|| {
                send_json(
                    &ctx.app,
                    Method::GET,
                    "/api/records?tab=high_yield&sort=milk&order=desc&page=1&limit=5&include_summary=true",
                    Some(&admin_token),
                    None,
                )
            })
            .await;
        assert_eq!(st_filt_true, StatusCode::OK);
        assert!(agg_filt_true > 0);
        assert!(body_filt_true.get("summary").is_some());

        let ((st_filt_false, _, body_filt_false), agg_filt_false) =
            aavin_membadu_backend::routes::records::with_village_summary_counter(|| {
                send_json(
                    &ctx.app,
                    Method::GET,
                    "/api/records?tab=high_yield&sort=milk&order=desc&page=1&limit=5&include_summary=false",
                    Some(&admin_token),
                    None,
                )
            })
            .await;
        assert_eq!(st_filt_false, StatusCode::OK);
        assert_eq!(agg_filt_false, 0);
        assert!(body_filt_false.get("summary").is_none());
        assert_eq!(body_filt_false["pagination"], body_filt_true["pagination"]);
        assert_eq!(body_filt_false["records"], body_filt_true["records"]);

        // 4. Single-village unfiltered and filtered with include_summary=false
        for qs in [
            "village_id=melur&page=1&limit=5",
            "village_id=melur&tab=high_yield&page=1&limit=5",
        ] {
            let uri_t = format!("/api/records?{qs}&include_summary=true");
            let ((st_t, _, body_t), agg_t) =
                aavin_membadu_backend::routes::records::with_village_summary_counter(|| {
                    send_json(&ctx.app, Method::GET, &uri_t, Some(&admin_token), None)
                })
                .await;
            assert_eq!(st_t, StatusCode::OK);
            assert_eq!(agg_t, 1);
            assert!(body_t.get("summary").is_some());

            let uri_f = format!("/api/records?{qs}&include_summary=false");
            let ((st_f, _, body_f), agg_f) =
                aavin_membadu_backend::routes::records::with_village_summary_counter(|| {
                    send_json(&ctx.app, Method::GET, &uri_f, Some(&admin_token), None)
                })
                .await;
            assert_eq!(st_f, StatusCode::OK);
            assert_eq!(agg_f, 0);
            assert!(body_f.get("summary").is_none());
            assert_eq!(body_f["pagination"], body_t["pagination"]);
            assert_eq!(body_f["records"], body_t["records"]);
        }

        // 5. Village user authorization scope is still enforced when include_summary=false
        let (vil_token, _) = login_as(&ctx.app, "thirumanagalam", "Aavin@Thm2026").await;
        let ((st_forb, _, _), agg_forb) =
            aavin_membadu_backend::routes::records::with_village_summary_counter(|| {
                send_json(
                    &ctx.app,
                    Method::GET,
                    "/api/records?village_id=melur&include_summary=false",
                    Some(&vil_token),
                    None,
                )
            })
            .await;
        assert_eq!(st_forb, StatusCode::FORBIDDEN);
        assert_eq!(agg_forb, 0);
    })
    .await;
}

#[tokio::test]
async fn test_large_30k_xlsx_import_preview_bounded_and_multipart_commit_succeeds() {
    with_test_app(10, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        let headers = [
            "Sl. No.",
            "Member Number",
            "Member Name",
            "Quantity of Milk Poured (Ltrs)",
            "In Milk",
            "Dry",
            "KCC Loan",
        ];
        for (c, h) in headers.iter().enumerate() {
            ws.write_string(0, c as u16, *h).unwrap();
        }
        for i in 1..=30_000_u32 {
            ws.write_number(i, 0, f64::from(i)).unwrap();
            ws.write_string(i, 1, format!("BULK30K-{i:05}")).unwrap();
            ws.write_string(i, 2, format!("Bulk Producer {i}")).unwrap();
            ws.write_number(i, 3, 21.5).unwrap();
            ws.write_number(i, 4, 2.0).unwrap();
            ws.write_number(i, 5, 1.0).unwrap();
            if i % 10 == 0 {
                ws.write_string(i, 6, "Yes").unwrap();
            } else {
                ws.write_string(i, 6, "No").unwrap();
            }
        }
        let xlsx_bytes = wb.save_to_buffer().expect("build 30k xlsx");
        assert!(xlsx_bytes.len() < 25 * 1024 * 1024);

        let (prev_ct, prev_req) = build_multipart_body("file", "bulk_30k.xlsx", &xlsx_bytes);
        let (prev_st, _, prev_raw) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/preview?village_id=thirumanagalam",
            Some(&admin_token),
            Some(&prev_ct),
            prev_req,
        )
        .await;
        assert_eq!(prev_st, StatusCode::OK, "{}", String::from_utf8_lossy(&prev_raw));
        assert!(
            prev_raw.len() < 250 * 1024,
            "preview JSON must stay under 250 KiB, got {} bytes",
            prev_raw.len()
        );
        let preview: Value = serde_json::from_slice(&prev_raw).unwrap();
        assert_eq!(preview["total_rows"], 30_000);
        assert_eq!(preview["preview_limit"], 200);
        assert_eq!(preview["new_count"], 30_000);
        assert_eq!(preview["existing_count"], 0);
        let rows = preview["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 200);
        assert!(rows.iter().all(|r| {
            r["services"]
                .as_object()
                .unwrap()
                .values()
                .all(|v| v["received"] == true)
        }));

        let (commit_ct, commit_req) = build_multipart_with_fields(
            &[("mode", "upsert"), ("village_id", "thirumanagalam")],
            "file",
            "bulk_30k.xlsx",
            &xlsx_bytes,
        );
        let (commit_st, _, commit_raw) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/commit",
            Some(&admin_token),
            Some(&commit_ct),
            commit_req,
        )
        .await;
        assert_eq!(
            commit_st,
            StatusCode::OK,
            "{}",
            String::from_utf8_lossy(&commit_raw)
        );
        let commit_body: Value = serde_json::from_slice(&commit_raw).unwrap();
        assert_eq!(commit_body["inserted"], 30_000);
        assert_eq!(commit_body["updated"], 0);
        assert_eq!(commit_body["skipped"], 0);
    })
    .await;
}

#[tokio::test]
async fn test_materialized_services_count_writes_backfill_and_dynamic_village_indexes() {
    use futures_util::TryStreamExt;
    use mongodb::bson::{doc, oid::ObjectId, Document};

    with_test_app(15, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        let expected_index_names = [
            "member_number_1",
            "sl_no_1",
            "society_id_1",
            "milk_quantity_liters_-1",
            "source_sheet_1",
            "society_id_1_sl_no_1",
            "society_id_1_milk_quantity_liters_-1",
            "updated_at_-1",
            "services_count_-1",
            "society_id_1_services_count_-1",
            "milch_animals_in_milk_-1",
            "society_id_1_milch_animals_in_milk_-1",
            "milch_animals_dry_-1",
            "member_name_1_ci",
            "member_number_1_ci",
            "society_name_1_sl_no_1_ci",
        ];

        // 1. Verify static village has all expected indexes and unique member_number_1 is unchanged
        let thm_col = ctx.db.records_collection("thirumanagalam");
        let thm_indexes: Vec<mongodb::IndexModel> = thm_col
            .list_indexes()
            .await
            .unwrap()
            .try_collect()
            .await
            .unwrap();
        let thm_names: Vec<String> = thm_indexes
            .iter()
            .filter_map(|idx| idx.options.as_ref().and_then(|o| o.name.clone()))
            .collect();
        for name in &expected_index_names {
            assert!(
                thm_names.iter().any(|n| n == name),
                "missing index {name} on records_thirumanagalam; found: {thm_names:?}"
            );
        }
        let unique_member_idx = thm_indexes
            .iter()
            .find(|idx| {
                idx.options
                    .as_ref()
                    .and_then(|o| o.name.as_deref())
                    == Some("member_number_1")
            })
            .expect("member_number_1 index must exist");
        assert_eq!(
            unique_member_idx.options.as_ref().and_then(|o| o.unique),
            Some(true),
            "member_number_1 must remain unique"
        );
        assert!(
            unique_member_idx
                .options
                .as_ref()
                .and_then(|o| o.collation.as_ref())
                .is_none(),
            "member_number_1 must remain non-collated"
        );
        for ci_name in ["member_name_1_ci", "member_number_1_ci", "society_name_1_sl_no_1_ci"] {
            let ci_idx = thm_indexes
                .iter()
                .find(|idx| idx.options.as_ref().and_then(|o| o.name.as_deref()) == Some(ci_name))
                .unwrap();
            let col_opt = ci_idx
                .options
                .as_ref()
                .and_then(|o| o.collation.as_ref())
                .expect("collation must be set on _ci index");
            assert_eq!(col_opt.locale, "en");
            assert!(matches!(
                col_opt.strength,
                Some(mongodb::options::CollationStrength::Secondary)
            ));
        }

        // 2. Verify seeded records all have accurate persisted services_count
        let raw_thm = ctx.db.database.collection::<Document>("records_thirumanagalam");
        let missing_after_seed = raw_thm
            .count_documents(doc! { "services_count": { "$exists": false } })
            .await
            .unwrap();
        assert_eq!(missing_after_seed, 0);
        let mut seeded_cur = thm_col.find(doc! {}).await.unwrap();
        while let Some(rec) = seeded_cur.try_next().await.unwrap() {
            assert_eq!(
                rec.services_count as usize,
                aavin_membadu_backend::models::count_received_services(&rec.services),
                "seeded record {} has mismatched services_count",
                rec.member_number
            );
        }

        // 3. Verify create_record and update_record persist accurate services_count
        let (create_st, _, created) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&admin_token),
            Some(json!({
                "village_id": "thirumanagalam",
                "sl_no": 8801,
                "member_number": "SVC-PERSIST-01",
                "member_name": "Persist Test",
                "milk_quantity_liters": 42.5,
                "milch_animals_in_milk": 3,
                "milch_animals_dry": 1,
                "services": {
                    "cattle_feed": { "received": true, "detail": "50 kg" },
                    "mineral_mixture": { "received": false, "detail": "  10 kg  " },
                    "kcc_loan": { "received": false, "detail": "   " }
                }
            })),
        )
        .await;
        assert_eq!(create_st, StatusCode::CREATED);
        assert_eq!(created["services_count"], 2);
        let created_id = created["id"].as_str().unwrap().to_string();
        let created_raw = raw_thm
            .find_one(doc! { "member_number": "SVC-PERSIST-01" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(created_raw.get_i64("services_count").or_else(|_| created_raw.get_i32("services_count").map(i64::from)).unwrap(), 2);

        let (upd_st, _, updated) = send_json(
            &ctx.app,
            Method::PUT,
            &format!("/api/records/{created_id}"),
            Some(&admin_token),
            Some(json!({
                "village_id": "thirumanagalam",
                "sl_no": 8801,
                "member_number": "SVC-PERSIST-01",
                "member_name": "Persist Test Updated",
                "milk_quantity_liters": 50.0,
                "milch_animals_in_milk": 4,
                "milch_animals_dry": 0,
                "services": {
                    "cattle_feed": { "received": true, "detail": "50 kg" },
                    "mineral_mixture": { "received": true, "detail": "10 kg" },
                    "kcc_loan": { "received": true, "detail": "Approved" },
                    "milk_testing": { "received": true }
                }
            })),
        )
        .await;
        assert_eq!(upd_st, StatusCode::OK);
        assert_eq!(updated["services_count"], 4);
        let updated_raw = raw_thm
            .find_one(doc! { "member_number": "SVC-PERSIST-01" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated_raw.get_i64("services_count").or_else(|_| updated_raw.get_i32("services_count").map(i64::from)).unwrap(), 4);

        // 4. Verify import_commit (insert and upsert update) persists accurate services_count
        let csv_insert = "\
Sl. No.,Member Number,Member Name,Quantity of Milk Poured (Ltrs),In Milk,Dry,KCC Loan,Cattle Feed,Milk Testing\n\
8802,SVC-IMP-01,Import Member,30.0,2,0,Yes,50kg,No\n";
        let (ct1, req1) = build_multipart_with_fields(
            &[("mode", "upsert"), ("village_id", "thirumanagalam")],
            "file",
            "imp1.csv",
            csv_insert.as_bytes(),
        );
        let (st1, _, _) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/commit",
            Some(&admin_token),
            Some(&ct1),
            req1,
        )
        .await;
        assert_eq!(st1, StatusCode::OK);
        let imp_raw1 = raw_thm
            .find_one(doc! { "member_number": "SVC-IMP-01" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(imp_raw1.get_i64("services_count").or_else(|_| imp_raw1.get_i32("services_count").map(i64::from)).unwrap(), 2);

        let csv_update = "\
Sl. No.,Member Number,Member Name,Quantity of Milk Poured (Ltrs),In Milk,Dry,KCC Loan,Cattle Feed,Milk Testing\n\
8802,SVC-IMP-01,Import Member,35.0,2,0,Yes,50kg,Yes\n";
        let (ct2, req2) = build_multipart_with_fields(
            &[("mode", "upsert"), ("village_id", "thirumanagalam")],
            "file",
            "imp2.csv",
            csv_update.as_bytes(),
        );
        let (st2, _, _) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/commit",
            Some(&admin_token),
            Some(&ct2),
            req2,
        )
        .await;
        assert_eq!(st2, StatusCode::OK);
        let imp_raw2 = raw_thm
            .find_one(doc! { "member_number": "SVC-IMP-01" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(imp_raw2.get_i64("services_count").or_else(|_| imp_raw2.get_i32("services_count").map(i64::from)).unwrap(), 3);

        // 5. Create a dynamic village and verify startup backfill + dynamic village index coverage
        let (v_st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/villages",
            Some(&admin_token),
            Some(json!({
                "id": "dyn_backfill_village",
                "name": "Dynamic Backfill Village",
                "tamil_name": "டைனமிக் கிராமம்",
                "society_code": "MD-DYN-01",
                "district_code": "MDU",
                "union_code": "MDMPU",
                "bmc_code": "THM-BMC"
            })),
        )
        .await;
        assert_eq!(v_st, StatusCode::CREATED);

        // Drop one of the new indexes on the dynamic village to verify startup ensure_indexes recreates it
        let dyn_col = ctx.db.records_collection("dyn_backfill_village");
        dyn_col.drop_index("services_count_-1").await.unwrap();

        // Insert legacy docs missing `services_count` into both static and dynamic village collections
        let now = chrono::Utc::now();
        let legacy_services = doc! {
            "cattle_feed": { "received": true, "detail": "50 kg" },
            "mineral_mixture": { "received": false, "detail": "  issued  " },
            "kcc_loan": { "received": false, "detail": "   \t  " },
            "legacy_custom_key": { "received": true }
        };
        for (vid, mem_no) in [
            ("thirumanagalam", "LEGACY-STATIC-01"),
            ("dyn_backfill_village", "LEGACY-DYN-01"),
        ] {
            ctx.db
                .database
                .collection::<Document>(&format!("records_{vid}"))
                .insert_one(doc! {
                    "_id": ObjectId::new(),
                    "village_id": vid,
                    "society_id": "soc-legacy",
                    "society_name": "Legacy Society",
                    "society_code": "LEG-01",
                    "sl_no": 9901_i64,
                    "member_number": mem_no,
                    "member_name": "Legacy Member",
                    "milk_quantity_liters": 25.0,
                    "milch_animals_in_milk": 2_i32,
                    "milch_animals_dry": 1_i32,
                    "services": &legacy_services,
                    "source_sheet": "LegacySheet",
                    "created_by": "legacy",
                    "created_at": now.to_rfc3339(),
                    "updated_at": now.to_rfc3339(),
                })
                .await
                .unwrap();
        }

        // Re-run startup ensure_indexes + backfill_services_count
        ctx.db.ensure_indexes().await.unwrap();
        let modified_first = ctx.db.backfill_services_count().await.unwrap();
        assert_eq!(modified_first, 2, "both static and dynamic legacy docs must be backfilled");

        // Second run must be idempotent (0 modified)
        let modified_second = ctx.db.backfill_services_count().await.unwrap();
        assert_eq!(modified_second, 0, "backfill must be idempotent");

        for (vid, mem_no) in [
            ("thirumanagalam", "LEGACY-STATIC-01"),
            ("dyn_backfill_village", "LEGACY-DYN-01"),
        ] {
            let doc = ctx
                .db
                .database
                .collection::<Document>(&format!("records_{vid}"))
                .find_one(doc! { "member_number": mem_no })
                .await
                .unwrap()
                .unwrap();
            let cnt = doc
                .get_i32("services_count")
                .map(i64::from)
                .or_else(|_| doc.get_i64("services_count"))
                .unwrap();
            assert_eq!(cnt, 3, "backfilled services_count for {mem_no} must equal 3");
        }

        // Verify dynamic village has all expected indexes restored by ensure_indexes()
        let dyn_names = dyn_col.list_index_names().await.unwrap();
        for name in &expected_index_names {
            assert!(
                dyn_names.iter().any(|n| n == name),
                "missing index {name} on records_dyn_backfill_village; found: {dyn_names:?}"
            );
        }
    })
    .await;
}

#[tokio::test]
async fn test_explain_execution_stats_uses_ixscan_for_filters_sorts_and_top_producers() {
    use mongodb::bson::{doc, Bson, Document};

    fn collect_stages(val: &Bson, out: &mut Vec<String>) {
        match val {
            Bson::Document(d) => {
                if let Ok(stage) = d.get_str("stage") {
                    out.push(stage.to_string());
                }
                for (k, v) in d {
                    // Skip candidate plans that MongoDB evaluated and rejected
                    if k == "rejectedPlans" || k == "allPlansExecution" {
                        continue;
                    }
                    collect_stages(v, out);
                }
            }
            Bson::Array(arr) => {
                for item in arr {
                    collect_stages(item, out);
                }
            }
            _ => {}
        }
    }

    with_test_app(15, |ctx| async move {
        let db = &ctx.db.database;

        // Fetch an existing society_id in thirumanagalam for compound index checks
        let sample_doc = db
            .collection::<Document>("records_thirumanagalam")
            .find_one(doc! {})
            .await
            .unwrap()
            .unwrap();
        let society_id = sample_doc.get_str("society_id").unwrap().to_string();

        let ci_collation = doc! { "locale": "en", "strength": 2 };

        let explain_cases: Vec<(&str, Vec<Document>, Option<Document>)> = vec![
            (
                "tab=in_milk",
                vec![doc! { "$match": { "milch_animals_in_milk": { "$gt": 0 } } }],
                None,
            ),
            (
                "tab=multi_service",
                vec![doc! { "$match": { "services_count": { "$gte": 5 } } }],
                None,
            ),
            (
                "sort=in_milk",
                vec![doc! { "$sort": { "milch_animals_in_milk": -1 } }, doc! { "$limit": 10 }],
                None,
            ),
            (
                "sort=dry",
                vec![doc! { "$sort": { "milch_animals_dry": -1 } }, doc! { "$limit": 10 }],
                None,
            ),
            (
                "sort=services",
                vec![doc! { "$sort": { "services_count": -1 } }, doc! { "$limit": 10 }],
                None,
            ),
            (
                "sort=name",
                vec![doc! { "$sort": { "member_name": 1 } }, doc! { "$limit": 10 }],
                Some(ci_collation.clone()),
            ),
            (
                "sort=member_number",
                vec![doc! { "$sort": { "member_number": 1 } }, doc! { "$limit": 10 }],
                Some(ci_collation.clone()),
            ),
            (
                "sort=society",
                vec![
                    doc! { "$sort": { "society_name": 1, "sl_no": 1 } },
                    doc! { "$limit": 10 },
                ],
                Some(ci_collation),
            ),
            (
                "top_producers_village",
                vec![
                    doc! { "$sort": { "milk_quantity_liters": -1 } },
                    doc! { "$limit": 10 },
                ],
                None,
            ),
            (
                "top_producers_society",
                vec![
                    doc! { "$match": { "society_id": &society_id } },
                    doc! { "$sort": { "milk_quantity_liters": -1 } },
                    doc! { "$limit": 10 },
                ],
                None,
            ),
        ];

        for (label, pipeline, collation) in explain_cases {
            let mut aggregate_cmd = doc! {
                "aggregate": "records_thirumanagalam",
                "pipeline": pipeline,
                "cursor": {}
            };
            if let Some(c) = collation {
                aggregate_cmd.insert("collation", c);
            }
            let explain_res = db
                .run_command(doc! {
                    "explain": aggregate_cmd,
                    "verbosity": "executionStats",
                })
                .await
                .unwrap_or_else(|e| panic!("explain failed for {label}: {e}"));

            let mut stages = Vec::new();
            collect_stages(&Bson::Document(explain_res.clone()), &mut stages);
            assert!(
                stages.iter().any(|s| s == "IXSCAN"),
                "expected IXSCAN for {label}, got stages={stages:?}"
            );
            assert!(
                !stages.iter().any(|s| s == "COLLSCAN"),
                "unexpected COLLSCAN for {label}, got stages={stages:?}"
            );
            assert!(
                !stages.iter().any(|s| s == "SORT"),
                "unexpected in-memory SORT for {label}, got stages={stages:?}"
            );
        }
    })
    .await;
}

#[tokio::test]
async fn sparse_services_api_storage_and_legacy_dense_compatibility() {
    use std::collections::BTreeMap;

    use aavin_membadu_backend::models::{
        normalize_services, MemberRecordDoc, ServiceEntry,
    };
    use chrono::Utc;
    use mongodb::bson::{doc, oid::ObjectId};

    with_test_app(20, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        // 1. Seeded documents in MongoDB must store only received service entries (sparse)
        let seeded_doc = ctx
            .db
            .records_collection("thirumanagalam")
            .find_one(doc! {})
            .await
            .unwrap()
            .expect("seeded record exists");
        assert!(
            seeded_doc.services.values().all(|e| e.received),
            "seeded MongoDB document must not store received: false entries"
        );
        assert!(
            seeded_doc.services.len() < aavin_membadu_backend::schema::SERVICE_COLUMNS.len(),
            "seeded MongoDB document must be sparse, got {} keys",
            seeded_doc.services.len()
        );

        // 2. GET /api/records must never emit "received":false
        let (list_st, _, list_raw) = send_raw(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&limit=50",
            Some(&admin_token),
            None,
            Vec::new(),
        )
        .await;
        assert_eq!(list_st, StatusCode::OK);
        let list_text = String::from_utf8(list_raw).unwrap();
        assert!(
            !list_text.contains("\"received\":false"),
            "GET /api/records must not emit received:false"
        );

        // 3. POST /api/records normalizes detail-only entry to received:true and stores sparse doc
        let create_payload = json!({
            "village_id": "thirumanagalam",
            "sl_no": 901,
            "member_number": "THM-SPARSE-901",
            "member_name": "Sparse Producer",
            "milk_quantity_liters": 14.5,
            "milch_animals_in_milk": 2,
            "milch_animals_dry": 1,
            "services": {
                "kcc_loan": { "received": false, "detail": "  Rs 15000  " },
                "cattle_feed": { "received": true, "detail": "   " },
                "milk_testing": { "received": false, "detail": "   " },
                "fodder_seed": { "received": false }
            }
        });
        let (create_st, _, create_raw) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&admin_token),
            Some("application/json"),
            serde_json::to_vec(&create_payload).unwrap(),
        )
        .await;
        assert_eq!(create_st, StatusCode::CREATED);
        let create_text = String::from_utf8(create_raw).unwrap();
        assert!(
            !create_text.contains("\"received\":false"),
            "POST /api/records must not emit received:false"
        );
        let created: Value = serde_json::from_str(&create_text).unwrap();
        let created_id = created["id"].as_str().unwrap().to_string();
        assert_eq!(created["services_count"], 2);
        let created_svcs = created["services"].as_object().unwrap();
        assert_eq!(created_svcs.len(), 2);
        assert_eq!(created_svcs["kcc_loan"]["received"], true);
        assert_eq!(created_svcs["kcc_loan"]["detail"], "Rs 15000");
        assert_eq!(created_svcs["cattle_feed"]["received"], true);
        assert!(created_svcs["cattle_feed"].get("detail").is_none());
        assert!(!created_svcs.contains_key("milk_testing"));
        assert!(!created_svcs.contains_key("fodder_seed"));

        // Verify persisted MongoDB document is sparse
        let stored = ctx
            .db
            .records_collection("thirumanagalam")
            .find_one(doc! { "member_number": "THM-SPARSE-901" })
            .await
            .unwrap()
            .expect("created record persisted");
        assert_eq!(stored.services.len(), 2);
        assert!(stored.services.values().all(|e| e.received));
        assert_eq!(stored.services_count, 2);

        // 4. PUT /api/records/{id} updates sparsely and never emits "received":false
        let update_payload = json!({
            "village_id": "thirumanagalam",
            "sl_no": 901,
            "member_number": "THM-SPARSE-901",
            "member_name": "Sparse Producer Updated",
            "milk_quantity_liters": 16.0,
            "milch_animals_in_milk": 3,
            "milch_animals_dry": 0,
            "services": {
                "kcc_loan": { "received": false },
                "mineral_mixture": { "received": false, "detail": " 2kg " }
            }
        });
        let (put_st, _, put_raw) = send_raw(
            &ctx.app,
            Method::PUT,
            &format!("/api/records/{created_id}"),
            Some(&admin_token),
            Some("application/json"),
            serde_json::to_vec(&update_payload).unwrap(),
        )
        .await;
        assert_eq!(put_st, StatusCode::OK);
        let put_text = String::from_utf8(put_raw).unwrap();
        assert!(!put_text.contains("\"received\":false"));
        let updated: Value = serde_json::from_str(&put_text).unwrap();
        assert_eq!(updated["services_count"], 1);
        assert_eq!(updated["services"].as_object().unwrap().len(), 1);
        assert_eq!(updated["services"]["mineral_mixture"]["detail"], "2kg");

        let stored_updated = ctx
            .db
            .records_collection("thirumanagalam")
            .find_one(doc! { "member_number": "THM-SPARSE-901" })
            .await
            .unwrap()
            .expect("updated record persisted");
        assert_eq!(stored_updated.services.len(), 1);
        assert!(stored_updated.services.contains_key("mineral_mixture"));

        // 5. Legacy dense MongoDB document reads cleanly as sparse via GET /api/records/{id} and filters/exports
        let now = Utc::now();
        let mut dense_seed = BTreeMap::new();
        dense_seed.insert(
            "kcc_loan".to_string(),
            ServiceEntry {
                received: true,
                detail: Some("Legacy Rs 30000".to_string()),
            },
        );
        dense_seed.insert(
            "cattle_feed".to_string(),
            ServiceEntry {
                received: false,
                detail: Some("  Legacy 25kg  ".to_string()),
            },
        );
        let dense_map = normalize_services(Some(dense_seed));
        assert_eq!(dense_map.len(), aavin_membadu_backend::schema::SERVICE_COLUMNS.len());

        let legacy_oid = ObjectId::new();
        let mut legacy_doc = MemberRecordDoc {
            id: legacy_oid,
            village_id: "thirumanagalam".to_string(),
            society_id: seeded_doc.society_id.clone(),
            society_name: seeded_doc.society_name.clone(),
            society_code: seeded_doc.society_code.clone(),
            sl_no: 902,
            member_number: "THM-LEGACY-902".to_string(),
            member_name: "Legacy Dense Producer".to_string(),
            milk_quantity_liters: 20.0,
            milch_animals_in_milk: 2,
            milch_animals_dry: 1,
            services_count: 2,
            received_services: Vec::new(),
            search_tokens: Vec::new(),
            services: dense_map,
            source_sheet: "Legacy".to_string(),
            remarks: None,
            created_by: "admin".to_string(),
            created_at: now,
            updated_at: now,
        };
        legacy_doc.refresh_materialized_fields();
        ctx.db
            .records_collection("thirumanagalam")
            .insert_one(&legacy_doc)
            .await
            .unwrap();

        let (get_st, _, get_raw) = send_raw(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{}?village_id=thirumanagalam", legacy_oid.to_hex()),
            Some(&admin_token),
            None,
            Vec::new(),
        )
        .await;
        assert_eq!(get_st, StatusCode::OK);
        let get_text = String::from_utf8(get_raw).unwrap();
        assert!(!get_text.contains("\"received\":false"));
        let legacy_dto: Value = serde_json::from_str(&get_text).unwrap();
        assert_eq!(legacy_dto["services_count"], 2);
        assert_eq!(legacy_dto["services"].as_object().unwrap().len(), 2);
        assert_eq!(legacy_dto["services"]["kcc_loan"]["detail"], "Legacy Rs 30000");
        assert_eq!(legacy_dto["services"]["cattle_feed"]["detail"], "Legacy 25kg");

        // Service filter matches legacy dense document and returns sparse output
        let (flt_st, _, flt_body) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&service=kcc_loan&search=THM-LEGACY-902",
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(flt_st, StatusCode::OK);
        let flt_records = flt_body["records"].as_array().unwrap();
        assert_eq!(flt_records.len(), 1);
        assert_eq!(flt_records[0]["member_number"], "THM-LEGACY-902");
        assert_eq!(flt_records[0]["services"].as_object().unwrap().len(), 2);
    })
    .await;
}

#[tokio::test]
async fn test_import_commit_batched_modes_duplicates_and_society_isolation() {
    use mongodb::bson::doc;
    use std::time::Instant;

    with_test_app(5, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        // 1. Seed two societies and create a society_user assigned to thm-soc-01
        let (soc_user_st, _, soc_user_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/users",
            Some(&admin_token),
            Some(json!({
                "username": "imp_soc1_user",
                "password": "ImpSociety@2026",
                "role": "society_user",
                "village_id": "thirumanagalam",
                "society_id": "thm-soc-01"
            })),
        )
        .await;
        assert_eq!(soc_user_st, StatusCode::CREATED, "{soc_user_body}");
        let (soc_token, _) = login_as(&ctx.app, "imp_soc1_user", "ImpSociety@2026").await;

        // Create an existing record in thm-soc-01 with remarks so we can verify remarks/created_by/created_at preservation
        let (c1_st, _, c1_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&admin_token),
            Some(json!({
                "village_id": "thirumanagalam",
                "society_id": "thm-soc-01",
                "sl_no": 7001,
                "member_number": "BATCH-EXIST-01",
                "member_name": "Original Soc1 Member",
                "milk_quantity_liters": 25.0,
                "milch_animals_in_milk": 2,
                "milch_animals_dry": 0,
                "remarks": "Keep this remark",
                "services": { "kcc_loan": { "received": true, "detail": "Initial" } }
            })),
        )
        .await;
        assert_eq!(c1_st, StatusCode::CREATED, "{c1_body}");

        // Create an existing record in thm-soc-02 (another society in the same village)
        let (c2_st, _, c2_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&admin_token),
            Some(json!({
                "village_id": "thirumanagalam",
                "society_id": "thm-soc-02",
                "sl_no": 7002,
                "member_number": "BATCH-OTHER-SOC",
                "member_name": "Other Society Member",
                "milk_quantity_liters": 30.0,
                "milch_animals_in_milk": 1,
                "milch_animals_dry": 1,
                "remarks": "Untouched other society"
            })),
        )
        .await;
        assert_eq!(c2_st, StatusCode::CREATED, "{c2_body}");

        let col = ctx.db.records_collection("thirumanagalam");
        let orig_soc1 = col
            .find_one(doc! { "member_number": "BATCH-EXIST-01" })
            .await
            .unwrap()
            .unwrap();

        // 2. Society user commits upsert CSV with:
        //    - existing same-society row (updated, then duplicated again -> updated twice, persisted once with latest)
        //    - existing cross-society row (skipped, untouched)
        //    - new row duplicated in same payload (inserted once + updated once, persisted once with latest)
        //    - blank / total row (filtered by parser)
        let soc_csv = "\
Sl. No.,Member Number,Member Name,Quantity of Milk Poured (Ltrs),In Milk,Dry,KCC Loan,Cattle Feed\n\
7010,BATCH-EXIST-01,Updated Once,40.5,3,1,Yes,No\n\
7011,BATCH-EXIST-01,Updated Twice,45.25,4,0,Yes,50kg\n\
7012,BATCH-OTHER-SOC,Should Be Skipped,99.0,5,0,Yes,Yes\n\
7013,BATCH-NEW-DUP,New First,12.0,1,0,No,No\n\
7014,BATCH-NEW-DUP,New Second,18.75,2,1,Yes,25kg\n\
,,Total,999,99,99,Yes,Yes\n";

        let (ct, req) = build_multipart_with_fields(
            &[("mode", "upsert"), ("village_id", "thirumanagalam")],
            "file",
            "soc_upsert.csv",
            soc_csv.as_bytes(),
        );
        let (st, _, raw) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/commit",
            Some(&soc_token),
            Some(&ct),
            req,
        )
        .await;
        assert_eq!(st, StatusCode::OK, "{}", String::from_utf8_lossy(&raw));
        let body: Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(body["inserted"], 1);
        assert_eq!(body["updated"], 3); // 2 updates on BATCH-EXIST-01 + 1 update on duplicate BATCH-NEW-DUP
        assert_eq!(body["skipped"], 1); // 1 cross-society skip on BATCH-OTHER-SOC

        // Verify persisted documents
        let updated_soc1 = col
            .find_one(doc! { "member_number": "BATCH-EXIST-01" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated_soc1.id, orig_soc1.id);
        assert_eq!(updated_soc1.sl_no, 7011);
        assert_eq!(updated_soc1.member_name, "Updated Twice");
        assert_eq!(updated_soc1.milk_quantity_liters, 45.25);
        assert_eq!(updated_soc1.milch_animals_in_milk, 4);
        assert_eq!(updated_soc1.milch_animals_dry, 0);
        assert_eq!(updated_soc1.services_count, 2);
        assert_eq!(updated_soc1.remarks.as_deref(), Some("Keep this remark"));
        assert_eq!(updated_soc1.created_by, orig_soc1.created_by);
        assert_eq!(updated_soc1.created_at, orig_soc1.created_at);

        let untouched_other = col
            .find_one(doc! { "member_number": "BATCH-OTHER-SOC" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(untouched_other.member_name, "Other Society Member");
        assert_eq!(untouched_other.society_id, "thm-soc-02");
        assert_eq!(untouched_other.milk_quantity_liters, 30.0);

        let new_dup = col
            .find_one(doc! { "member_number": "BATCH-NEW-DUP" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(new_dup.sl_no, 7014);
        assert_eq!(new_dup.member_name, "New Second");
        assert_eq!(new_dup.milk_quantity_liters, 18.75);
        assert_eq!(new_dup.services_count, 2);
        assert_eq!(new_dup.society_id, "thm-soc-01");
        assert_eq!(new_dup.created_by, "imp_soc1_user");

        // 3. skip_existing mode with existing key + duplicate new key in same payload
        //    Enable per-DB profiling to verify the lookup runs as a covered index query
        //    with projection { "_id": 0, "member_number": 1 } and docsExamined == 0.
        ctx.db
            .database
            .run_command(doc! { "profile": 2 })
            .await
            .unwrap();

        let skip_csv = "\
Sl. No.,Member Number,Member Name,Quantity of Milk Poured (Ltrs),In Milk,Dry\n\
7020,BATCH-EXIST-01,Should Not Overwrite,1.0,1,0\n\
7021,BATCH-SKIP-NEW,First Wins,22.5,2,0\n\
7022,BATCH-SKIP-NEW,Second Skipped,88.0,8,0\n";

        let (ct2, req2) = build_multipart_with_fields(
            &[("mode", "skip_existing"), ("village_id", "thirumanagalam")],
            "file",
            "skip_existing.csv",
            skip_csv.as_bytes(),
        );
        let (st2, _, raw2) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/commit",
            Some(&admin_token),
            Some(&ct2),
            req2,
        )
        .await;
        assert_eq!(st2, StatusCode::OK, "{}", String::from_utf8_lossy(&raw2));
        let body2: Value = serde_json::from_slice(&raw2).unwrap();
        assert_eq!(body2["inserted"], 1);
        assert_eq!(body2["updated"], 0);
        assert_eq!(body2["skipped"], 2);

        let profile_col = ctx
            .db
            .database
            .collection::<mongodb::bson::Document>("system.profile");
        let skip_find_profile = profile_col
            .find_one(doc! {
                "op": "query",
                "command.find": "records_thirumanagalam",
                "command.filter.member_number.$in": { "$exists": true }
            })
            .await
            .unwrap()
            .expect("expected profiled skip-mode member_number $in lookup");
        let skip_proj = skip_find_profile
            .get_document("command")
            .unwrap()
            .get_document("projection")
            .expect("skip-mode lookup must specify a projection");
        assert_eq!(skip_proj, &doc! { "_id": 0, "member_number": 1 });
        let docs_examined = skip_find_profile
            .get_i64("docsExamined")
            .or_else(|_| skip_find_profile.get_i32("docsExamined").map(i64::from))
            .unwrap_or(-1);
        assert_eq!(
            docs_examined, 0,
            "skip-mode lookup should be a covered index query with docsExamined == 0, got {skip_find_profile:?}"
        );
        ctx.db.database.run_command(doc! { "profile": 0 }).await.unwrap();

        let skip_new = col
            .find_one(doc! { "member_number": "BATCH-SKIP-NEW" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(skip_new.member_name, "First Wins");
        assert_eq!(skip_new.milk_quantity_liters, 22.5);

        let still_exist = col
            .find_one(doc! { "member_number": "BATCH-EXIST-01" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(still_exist.member_name, "Updated Twice");

        // 4. 1,000-row mixed payload (500 existing + 500 new) in upsert mode
        let mut seed_csv = String::from(
            "Sl. No.,Member Number,Member Name,Quantity of Milk Poured (Ltrs),In Milk,Dry,KCC Loan\n",
        );
        for i in 1..=500 {
            seed_csv.push_str(&format!(
                "{},BENCH-M-{i:04},Seed Producer {i},15.5,2,0,Yes\n",
                8000 + i
            ));
        }
        let (ct_seed, req_seed) = build_multipart_with_fields(
            &[("mode", "upsert"), ("village_id", "thirumanagalam")],
            "file",
            "seed_500.csv",
            seed_csv.as_bytes(),
        );
        let (st_seed, _, raw_seed) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/commit",
            Some(&admin_token),
            Some(&ct_seed),
            req_seed,
        )
        .await;
        assert_eq!(st_seed, StatusCode::OK, "{}", String::from_utf8_lossy(&raw_seed));
        let seed_body: Value = serde_json::from_slice(&raw_seed).unwrap();
        assert_eq!(seed_body["inserted"], 500);

        let mut mixed_csv = String::from(
            "Sl. No.,Member Number,Member Name,Quantity of Milk Poured (Ltrs),In Milk,Dry,KCC Loan,Cattle Feed\n",
        );
        for i in 1..=500 {
            mixed_csv.push_str(&format!(
                "{},BENCH-M-{i:04},Updated Producer {i},25.75,3,1,Yes,50kg\n",
                9000 + i
            ));
        }
        for i in 501..=1000 {
            mixed_csv.push_str(&format!(
                "{},BENCH-M-{i:04},New Producer {i},19.25,2,0,No,25kg\n",
                9000 + i
            ));
        }

        let admin_db = ctx.db.client.database("admin");
        let before_status = admin_db.run_command(doc! { "serverStatus": 1 }).await.unwrap();
        let before_ops = before_status.get_document("opcounters").unwrap();
        let before_query = before_ops.get_i64("query").unwrap_or_else(|_| i64::from(before_ops.get_i32("query").unwrap()));
        let before_insert = before_ops.get_i64("insert").unwrap_or_else(|_| i64::from(before_ops.get_i32("insert").unwrap()));
        let before_update = before_ops.get_i64("update").unwrap_or_else(|_| i64::from(before_ops.get_i32("update").unwrap()));
        let before_insert_cmds = before_status
            .get_document("metrics")
            .and_then(|m| m.get_document("commands"))
            .and_then(|c| c.get_document("insert"))
            .and_then(|i| i.get_i64("total"))
            .unwrap_or(0);
        let before_update_cmds = before_status
            .get_document("metrics")
            .and_then(|m| m.get_document("commands"))
            .and_then(|c| c.get_document("update"))
            .and_then(|u| u.get_i64("total"))
            .unwrap_or(0);

        let (ct_mix, req_mix) = build_multipart_with_fields(
            &[("mode", "upsert"), ("village_id", "thirumanagalam")],
            "file",
            "mixed_1000.csv",
            mixed_csv.as_bytes(),
        );
        let started = Instant::now();
        let (st_mix, _, raw_mix) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/commit",
            Some(&admin_token),
            Some(&ct_mix),
            req_mix,
        )
        .await;
        let elapsed = started.elapsed();

        let after_status = admin_db.run_command(doc! { "serverStatus": 1 }).await.unwrap();
        let after_ops = after_status.get_document("opcounters").unwrap();
        let after_query = after_ops.get_i64("query").unwrap_or_else(|_| i64::from(after_ops.get_i32("query").unwrap()));
        let after_insert = after_ops.get_i64("insert").unwrap_or_else(|_| i64::from(after_ops.get_i32("insert").unwrap()));
        let after_update = after_ops.get_i64("update").unwrap_or_else(|_| i64::from(after_ops.get_i32("update").unwrap()));
        let after_insert_cmds = after_status
            .get_document("metrics")
            .and_then(|m| m.get_document("commands"))
            .and_then(|c| c.get_document("insert"))
            .and_then(|i| i.get_i64("total"))
            .unwrap_or(0);
        let after_update_cmds = after_status
            .get_document("metrics")
            .and_then(|m| m.get_document("commands"))
            .and_then(|c| c.get_document("update"))
            .and_then(|u| u.get_i64("total"))
            .unwrap_or(0);

        assert_eq!(st_mix, StatusCode::OK, "{}", String::from_utf8_lossy(&raw_mix));
        let mix_body: Value = serde_json::from_slice(&raw_mix).unwrap();
        assert_eq!(mix_body["inserted"], 500);
        assert_eq!(mix_body["updated"], 500);
        assert_eq!(mix_body["skipped"], 0);

        let update_cmds = after_update_cmds - before_update_cmds;
        eprintln!(
            "import_commit 1000-row (500 new + 500 existing) elapsed={:?} query_ops={} insert_ops={} insert_cmds={} update_ops={} update_cmds={}",
            elapsed,
            after_query - before_query,
            after_insert - before_insert,
            after_insert_cmds - before_insert_cmds,
            after_update - before_update,
            update_cmds
        );
        assert!(
            (1..50).contains(&update_cmds),
            "expected batched update command (1 in isolation, far below 500), got update_cmds={update_cmds}"
        );

        let sample_updated = col
            .find_one(doc! { "member_number": "BENCH-M-0250" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(sample_updated.member_name, "Updated Producer 250");
        assert_eq!(sample_updated.milk_quantity_liters, 25.75);
        assert_eq!(sample_updated.services_count, 2);

        let sample_inserted = col
            .find_one(doc! { "member_number": "BENCH-M-0750" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(sample_inserted.member_name, "New Producer 750");
        assert_eq!(sample_inserted.milk_quantity_liters, 19.25);
        assert_eq!(sample_inserted.services_count, 1);
    })
    .await;
}

#[tokio::test]
async fn test_import_commit_fails_on_batched_update_write_errors() {
    use mongodb::bson::doc;

    with_test_app(20, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        let (create_st, _, create_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&admin_token),
            Some(json!({
                "village_id": "thirumanagalam",
                "society_id": "thm-soc-01",
                "sl_no": 9501,
                "member_number": "WRITE-ERR-01",
                "member_name": "Initial Member",
                "milk_quantity_liters": 12.0,
                "milch_animals_in_milk": 1,
                "milch_animals_dry": 0
            })),
        )
        .await;
        assert_eq!(create_st, StatusCode::CREATED, "{create_body}");

        // Attach a collection validator so MongoDB returns ok: 1 with a writeErrors entry
        // during the batched update command when member_name is "TRIGGER-WRITE-ERROR".
        ctx.db
            .database
            .run_command(doc! {
                "collMod": "records_thirumanagalam",
                "validator": {
                    "member_name": { "$ne": "TRIGGER-WRITE-ERROR" }
                },
                "validationAction": "error",
                "validationLevel": "strict"
            })
            .await
            .unwrap();

        let csv = "\
Sl. No.,Member Number,Member Name,Quantity of Milk Poured (Ltrs),In Milk,Dry\n\
9501,WRITE-ERR-01,TRIGGER-WRITE-ERROR,20.0,2,0\n";
        let (ct, req) = build_multipart_with_fields(
            &[("mode", "upsert"), ("village_id", "thirumanagalam")],
            "file",
            "write_error.csv",
            csv.as_bytes(),
        );
        let (st, _, raw) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records/import/commit",
            Some(&admin_token),
            Some(&ct),
            req,
        )
        .await;
        assert_eq!(
            st,
            StatusCode::INTERNAL_SERVER_ERROR,
            "writeErrors from batched update must fail the request instead of returning 200: {}",
            String::from_utf8_lossy(&raw)
        );

        let col = ctx.db.records_collection("thirumanagalam");
        let persisted = col
            .find_one(doc! { "member_number": "WRITE-ERR-01" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(persisted.member_name, "Initial Member");
    })
    .await;
}

#[tokio::test]
async fn test_multi_village_two_phase_sort_parity_all_keys_and_directions() {
    use aavin_membadu_backend::models::{MemberRecordDoc, ServiceEntry};
    use aavin_membadu_backend::routes::records::with_multi_village_sort_metrics;
    use chrono::{Duration, Utc};
    use mongodb::bson::{doc, oid::ObjectId};
    use std::collections::BTreeMap;

    with_test_app(5, |ctx| async move {
        let admin_pass = admin_seed_password();
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_pass).await;

        let villages = [
            "thirumanagalam",
            "melur",
            "usilampatti",
            "chelampatti",
            "vadipati",
        ];
        // Clear seeded records so we have a clean, known multi-village dataset.
        for vid in villages {
            ctx.db
                .records_collection(vid)
                .delete_many(doc! {})
                .await
                .unwrap();
        }

        let base_time = Utc::now() - Duration::hours(24);
        // Create 12 records across 5 villages with deliberate mixed-case names/member_numbers/societies,
        // tied society names across villages with distinct sl_no, varied floats, ints, services, timestamps.
        struct SeedRow {
            village: &'static str,
            society_id: &'static str,
            society_name: &'static str,
            sl_no: i64,
            member_number: &'static str,
            member_name: &'static str,
            milk: f64,
            in_milk: u32,
            dry: u32,
            services_count: u32,
            updated_offset_secs: i64,
        }

        let seeds = [
            SeedRow { village: "thirumanagalam", society_id: "thm-soc-01", society_name: "beta Society", sl_no: 5, member_number: "m-010", member_name: "charlie", milk: 15.5, in_milk: 2, dry: 1, services_count: 3, updated_offset_secs: 10 },
            SeedRow { village: "thirumanagalam", society_id: "thm-soc-02", society_name: "Alpha Society", sl_no: 8, member_number: "M-002", member_name: "Anitha", milk: 42.0, in_milk: 5, dry: 0, services_count: 1, updated_offset_secs: 50 },
            SeedRow { village: "thirumanagalam", society_id: "thm-soc-01", society_name: "Gamma Society", sl_no: 2, member_number: "m-005", member_name: "dinesh", milk: 8.25, in_milk: 1, dry: 3, services_count: 6, updated_offset_secs: 90 },
            SeedRow { village: "melur", society_id: "mlr-soc-01", society_name: "alpha society", sl_no: 3, member_number: "M-001", member_name: "bala", milk: 31.75, in_milk: 4, dry: 2, services_count: 4, updated_offset_secs: 20 },
            SeedRow { village: "melur", society_id: "mlr-soc-02", society_name: "BETA SOCIETY", sl_no: 1, member_number: "m-009", member_name: "Eswari", milk: 12.0, in_milk: 0, dry: 4, services_count: 0, updated_offset_secs: 70 },
            SeedRow { village: "melur", society_id: "mlr-soc-01", society_name: "Delta Society", sl_no: 9, member_number: "M-012", member_name: "farooq", milk: 55.5, in_milk: 6, dry: 1, services_count: 7, updated_offset_secs: 30 },
            SeedRow { village: "usilampatti", society_id: "usl-soc-01", society_name: "Alpha Society", sl_no: 6, member_number: "m-003", member_name: "Ganesan", milk: 22.0, in_milk: 3, dry: 0, services_count: 2, updated_offset_secs: 110 },
            SeedRow { village: "usilampatti", society_id: "usl-soc-02", society_name: "gamma society", sl_no: 4, member_number: "M-008", member_name: "harini", milk: 18.25, in_milk: 2, dry: 5, services_count: 5, updated_offset_secs: 40 },
            SeedRow { village: "chelampatti", society_id: "chl-soc-01", society_name: "Beta Society", sl_no: 7, member_number: "m-004", member_name: "Indira", milk: 27.5, in_milk: 3, dry: 2, services_count: 8, updated_offset_secs: 80 },
            SeedRow { village: "chelampatti", society_id: "chl-soc-02", society_name: "Epsilon Society", sl_no: 10, member_number: "M-007", member_name: "jagan", milk: 5.0, in_milk: 1, dry: 6, services_count: 2, updated_offset_secs: 60 },
            SeedRow { village: "vadipati", society_id: "vdp-soc-01", society_name: "alpha Society", sl_no: 12, member_number: "m-006", member_name: "Kavitha", milk: 36.0, in_milk: 4, dry: 1, services_count: 3, updated_offset_secs: 100 },
            SeedRow { village: "vadipati", society_id: "vdp-soc-02", society_name: "Delta Society", sl_no: 11, member_number: "M-011", member_name: "lakshmi", milk: 19.75, in_milk: 2, dry: 3, services_count: 5, updated_offset_secs: 120 },
        ];

        let mut all_docs: Vec<MemberRecordDoc> = Vec::with_capacity(seeds.len());
        let service_keys = [
            "kcc_loan",
            "cattle_feed",
            "milk_testing",
            "ai_service",
            "mineral_mixture",
            "fodder_seeds",
            "insurance",
            "veterinary_care",
        ];

        for row in &seeds {
            let mut services = BTreeMap::new();
            for key in service_keys.iter().take(row.services_count as usize) {
                services.insert(
                    (*key).to_string(),
                    ServiceEntry {
                        received: true,
                        detail: Some(format!("detail-{key}")),
                    },
                );
            }
            let ts = base_time + Duration::seconds(row.updated_offset_secs);
            let mut doc = MemberRecordDoc {
                id: ObjectId::new(),
                village_id: row.village.to_string(),
                society_id: row.society_id.to_string(),
                society_name: row.society_name.to_string(),
                society_code: row.society_id.to_uppercase(),
                sl_no: row.sl_no,
                member_number: row.member_number.to_string(),
                member_name: row.member_name.to_string(),
                milk_quantity_liters: row.milk,
                milch_animals_in_milk: row.in_milk,
                milch_animals_dry: row.dry,
                services_count: row.services_count,
                received_services: Vec::new(),
                search_tokens: Vec::new(),
                services,
                source_sheet: "Sheet1".to_string(),
                remarks: Some(format!("Remark for {}", row.member_number)),
                created_by: "admin".to_string(),
                created_at: ts,
                updated_at: ts,
            };
            doc.refresh_materialized_fields();
            ctx.db
                .records_collection(row.village)
                .insert_one(&doc)
                .await
                .unwrap();
            all_docs.push(doc);
        }

        let sort_keys = [
            "name",
            "member_number",
            "society",
            "milk",
            "in_milk",
            "dry",
            "services",
            "updated",
        ];

        for sort_key in sort_keys {
            for desc in [false, true] {
                let order_str = if desc { "desc" } else { "asc" };

                // Compute expected global ordering using the reference rules.
                let mut expected = all_docs.clone();
                // Deterministic village order matches list_records (`ordered_villages.sort()`)
                expected.sort_by(|a, b| a.village_id.cmp(&b.village_id));
                expected.sort_by(|a, b| {
                    let ord = match sort_key {
                        "name" => a.member_name.to_lowercase().cmp(&b.member_name.to_lowercase()),
                        "member_number" => a.member_number.to_lowercase().cmp(&b.member_number.to_lowercase()),
                        "society" => a
                            .society_name
                            .to_lowercase()
                            .cmp(&b.society_name.to_lowercase())
                            .then(a.sl_no.cmp(&b.sl_no)),
                        "milk" => a
                            .milk_quantity_liters
                            .partial_cmp(&b.milk_quantity_liters)
                            .unwrap_or(std::cmp::Ordering::Equal),
                        "in_milk" => a.milch_animals_in_milk.cmp(&b.milch_animals_in_milk),
                        "dry" => a.milch_animals_dry.cmp(&b.milch_animals_dry),
                        "services" => a.services_count.cmp(&b.services_count),
                        "updated" => a.updated_at.cmp(&b.updated_at),
                        _ => unreachable!(),
                    };
                    if desc { ord.reverse() } else { ord }
                });

                // Paginate across all 3 pages of size 4 and verify exact parity + hydration cap.
                let mut collected_ids: Vec<String> = Vec::new();
                for page in 1..=3 {
                    let uri = format!(
                        "/api/records?sort={sort_key}&order={order_str}&page={page}&limit=4&include_summary=true"
                    );
                    let ((status, _, body), metrics) = with_multi_village_sort_metrics(|| {
                        send_json(&ctx.app, Method::GET, &uri, Some(&admin_token), None)
                    })
                    .await;
                    assert_eq!(status, StatusCode::OK, "failed for {uri}: {body}");
                    assert_eq!(body["pagination"]["page"], page);
                    assert_eq!(body["pagination"]["limit"], 4);
                    assert_eq!(body["pagination"]["total_items"], 12);
                    assert_eq!(body["pagination"]["total_pages"], 3);
                    assert_eq!(body["summary"]["total_records"], 12);
                    assert!(
                        metrics.full_docs_hydrated <= 4,
                        "expected <= 4 hydrated docs for {uri}, got {}",
                        metrics.full_docs_hydrated
                    );

                    for rec in body["records"].as_array().unwrap() {
                        collected_ids.push(rec["id"].as_str().unwrap().to_string());
                    }
                }

                // Compare key values in order (handles any equal-key tie across villages).
                assert_eq!(collected_ids.len(), expected.len());
                let by_id: std::collections::HashMap<String, &MemberRecordDoc> = all_docs
                    .iter()
                    .map(|d| (d.id.to_hex(), d))
                    .collect();

                for (idx, (actual_id, exp_doc)) in
                    collected_ids.iter().zip(expected.iter()).enumerate()
                {
                    let act_doc = by_id[actual_id];
                    match sort_key {
                        "name" => assert_eq!(
                            act_doc.member_name.to_lowercase(),
                            exp_doc.member_name.to_lowercase(),
                            "mismatch at idx={idx} for sort=name order={order_str}"
                        ),
                        "member_number" => assert_eq!(
                            act_doc.member_number.to_lowercase(),
                            exp_doc.member_number.to_lowercase(),
                            "mismatch at idx={idx} for sort=member_number order={order_str}"
                        ),
                        "society" => {
                            assert_eq!(
                                act_doc.society_name.to_lowercase(),
                                exp_doc.society_name.to_lowercase(),
                                "society mismatch at idx={idx} order={order_str}"
                            );
                            assert_eq!(
                                act_doc.sl_no, exp_doc.sl_no,
                                "society sl_no tie-break mismatch at idx={idx} order={order_str}"
                            );
                        }
                        "milk" => assert_eq!(
                            act_doc.milk_quantity_liters, exp_doc.milk_quantity_liters,
                            "mismatch at idx={idx} for sort=milk order={order_str}"
                        ),
                        "in_milk" => assert_eq!(
                            act_doc.milch_animals_in_milk, exp_doc.milch_animals_in_milk,
                            "mismatch at idx={idx} for sort=in_milk order={order_str}"
                        ),
                        "dry" => assert_eq!(
                            act_doc.milch_animals_dry, exp_doc.milch_animals_dry,
                            "mismatch at idx={idx} for sort=dry order={order_str}"
                        ),
                        "services" => assert_eq!(
                            act_doc.services_count, exp_doc.services_count,
                            "mismatch at idx={idx} for sort=services order={order_str}"
                        ),
                        "updated" => assert_eq!(
                            act_doc.updated_at, exp_doc.updated_at,
                            "mismatch at idx={idx} for sort=updated order={order_str}"
                        ),
                        _ => unreachable!(),
                    }
                }
            }
        }
    })
    .await;
}

#[tokio::test]
async fn test_multi_village_deep_page_hydration_bound_and_concurrent_delete() {
    use aavin_membadu_backend::models::{MemberRecordDoc, ServiceEntry};
    use aavin_membadu_backend::routes::records::{
        hydrate_ordered_records, with_multi_village_sort_metrics,
    };
    use chrono::Utc;
    use mongodb::bson::{doc, oid::ObjectId};
    use std::collections::BTreeMap;
    use std::time::Instant;

    with_test_app(5, |ctx| async move {
        let admin_pass = admin_seed_password();
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_pass).await;

        let villages = [
            "thirumanagalam",
            "melur",
            "usilampatti",
            "chelampatti",
            "vadipati",
        ];
        for vid in villages {
            ctx.db
                .records_collection(vid)
                .delete_many(doc! {})
                .await
                .unwrap();
        }

        // Seed 200 records per village (1,000 total) with populated service maps.
        let now = Utc::now();
        let mut sample_winners: Vec<(String, ObjectId)> = Vec::new();
        for (v_idx, vid) in villages.iter().enumerate() {
            let mut batch = Vec::with_capacity(200);
            for i in 1..=200_i64 {
                let mut services = BTreeMap::new();
                for s_idx in 0..((i as usize + v_idx) % 8 + 1) {
                    services.insert(
                        format!("svc_{s_idx:02}"),
                        ServiceEntry {
                            received: true,
                            detail: Some(format!("Beneficiary detail payload for {vid}-{i}-{s_idx}")),
                        },
                    );
                }
                let oid = ObjectId::new();
                if i == 10 || i == 20 {
                    sample_winners.push(((*vid).to_string(), oid));
                }
                let mut doc = MemberRecordDoc {
                    id: oid,
                    village_id: (*vid).to_string(),
                    society_id: format!("soc-{v_idx}"),
                    society_name: format!("Society {}", (i % 5) + 1),
                    society_code: format!("SOC-{v_idx}"),
                    sl_no: i,
                    member_number: format!("MEM-{v_idx}-{i:04}"),
                    member_name: format!("Producer {:03} V{v_idx}", (i * 37 + v_idx as i64) % 200),
                    milk_quantity_liters: ((i * 13 + v_idx as i64 * 7) % 100) as f64 + 0.5,
                    milch_animals_in_milk: ((i + v_idx as i64) % 7) as u32,
                    milch_animals_dry: ((i * 3 + v_idx as i64) % 5) as u32,
                    services_count: services.len() as u32,
                    received_services: Vec::new(),
                    search_tokens: Vec::new(),
                    services,
                    source_sheet: "BulkSheet".to_string(),
                    remarks: Some(format!("Extended remarks text for {vid} record {i}")),
                    created_by: "admin".to_string(),
                    created_at: now,
                    updated_at: now,
                };
                doc.refresh_materialized_fields();
                batch.push(doc);
            }
            ctx.db
                .records_collection(vid)
                .insert_many(batch)
                .await
                .unwrap();
        }

        // Deep sorted page: page=20, limit=25 => offset=475, per_village_cap=500 (capped to 200/village = 1,000 keys)
        for uri in [
            "/api/records?sort=milk&order=desc&page=20&limit=25&include_summary=false",
            "/api/records?sort=name&order=asc&page=20&limit=25&include_summary=false",
            "/api/records?sort=society&order=desc&page=20&limit=25&include_summary=false",
            "/api/records?sort=services&order=desc&page=20&limit=25&include_summary=false",
        ] {
            let started = Instant::now();
            let ((status, _, body), metrics) = with_multi_village_sort_metrics(|| {
                send_json(&ctx.app, Method::GET, uri, Some(&admin_token), None)
            })
            .await;
            let elapsed = started.elapsed();
            assert_eq!(status, StatusCode::OK, "failed for {uri}: {body}");
            assert_eq!(body["records"].as_array().unwrap().len(), 25);
            assert_eq!(body["pagination"]["total_items"], 1000);
            assert_eq!(body["pagination"]["page"], 20);
            // Must hydrate at most `limit` (25) full documents instead of 1,000.
            assert_eq!(
                metrics.full_docs_hydrated, 25,
                "deep page {uri} hydrated {} full docs instead of 25",
                metrics.full_docs_hydrated
            );
            assert_eq!(metrics.projected_keys_fetched, 1000);
            eprintln!(
                "two-phase deep page {uri}: elapsed={elapsed:?} projected_keys={} hydrated_docs={}",
                metrics.projected_keys_fetched, metrics.full_docs_hydrated
            );
        }

        // Concurrent deletion scenario: delete two winners between Phase 2a and Phase 2b.
        let deleted_a = sample_winners[2].clone();
        let deleted_b = sample_winners[7].clone();
        ctx.db
            .records_collection(&deleted_a.0)
            .delete_one(doc! { "_id": deleted_a.1 })
            .await
            .unwrap();
        ctx.db
            .records_collection(&deleted_b.0)
            .delete_one(doc! { "_id": deleted_b.1 })
            .await
            .unwrap();

        let (hydrated, metrics) = with_multi_village_sort_metrics(|| {
            hydrate_ordered_records(&ctx.db, &sample_winners)
        })
        .await;
        let hydrated = hydrated.expect("hydration must succeed even with deleted winners");
        let expected_ids: Vec<ObjectId> = sample_winners
            .iter()
            .filter(|(_, id)| *id != deleted_a.1 && *id != deleted_b.1)
            .map(|(_, id)| *id)
            .collect();
        let actual_ids: Vec<ObjectId> = hydrated.iter().map(|d| d.id).collect();
        assert_eq!(actual_ids, expected_ids);
        assert_eq!(metrics.full_docs_hydrated, expected_ids.len());
    })
    .await;
}

#[tokio::test]
async fn test_societies_in_pushdown_uses_village_id_index_and_caches() {
    use aavin_membadu_backend::{
        cache::with_cache_query_metrics,
        routes::records::load_societies_for_villages,
    };
    use mongodb::bson::doc;

    with_test_app(10, |ctx| async move {
        // 1. Verify MongoDB explain("executionStats") uses IXSCAN on village_id_1 for $in query
        let explain = ctx
            .db
            .database
            .run_command(doc! {
                "explain": {
                    "find": "milk_societies",
                    "filter": { "village_id": { "$in": ["melur", "thirumanagalam"] } }
                },
                "verbosity": "executionStats"
            })
            .await
            .expect("explain milk_societies $in query");
        let explain_str = explain.to_string();
        assert!(
            explain_str.contains("IXSCAN") && explain_str.contains("village_id_1"),
            "expected IXSCAN on village_id_1, got: {explain_str}"
        );
        assert!(
            !explain_str.contains("COLLSCAN"),
            "unexpected COLLSCAN in milk_societies $in query: {explain_str}"
        );

        // 2. Empty village list returns empty with 0 DB queries
        ctx.state.cache.invalidate_all();
        let (empty_res, empty_metrics) =
            with_cache_query_metrics(|| load_societies_for_villages(&ctx.state, &[])).await;
        assert!(empty_res.unwrap().is_empty());
        assert_eq!(empty_metrics.milk_societies_db_queries, 0);

        // 3. Cold query hits MongoDB once and returns sorted (village_id, code)
        let target_villages = vec!["thirumanagalam".to_string(), "melur".to_string()];
        let (cold_res, cold_metrics) = with_cache_query_metrics(|| {
            load_societies_for_villages(&ctx.state, &target_villages)
        })
        .await;
        let cold_societies = cold_res.unwrap();
        assert!(!cold_societies.is_empty());
        assert_eq!(cold_metrics.milk_societies_db_queries, 1);
        assert!(
            cold_societies
                .iter()
                .all(|s| s.village_id == "melur" || s.village_id == "thirumanagalam")
        );
        let mut expected_sorted = cold_societies.clone();
        expected_sorted.sort_by(|a, b| a.village_id.cmp(&b.village_id).then(a.code.cmp(&b.code)));
        let actual_keys: Vec<_> = cold_societies
            .iter()
            .map(|s| (s.village_id.as_str(), s.code.as_str()))
            .collect();
        let expected_keys: Vec<_> = expected_sorted
            .iter()
            .map(|s| (s.village_id.as_str(), s.code.as_str()))
            .collect();
        assert_eq!(actual_keys, expected_keys);

        // 4. Warm query for same villages or subset executes 0 DB queries
        let subset = vec!["melur".to_string()];
        let (warm_res, warm_metrics) = with_cache_query_metrics(|| {
            load_societies_for_villages(&ctx.state, &subset)
        })
        .await;
        assert!(!warm_res.unwrap().is_empty());
        assert_eq!(warm_metrics.milk_societies_db_queries, 0);
    })
    .await;
}

#[tokio::test]
async fn test_records_crud_and_list_skip_unused_schemes_and_use_warm_cache() {
    use aavin_membadu_backend::cache::with_cache_query_metrics;

    with_test_app(10, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        // Cold create_record must NOT query custom_schemes
        ctx.state.cache.invalidate_all();
        let ((st_create, _, created), create_cold_metrics) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::POST,
                "/api/records",
                Some(&admin_token),
                Some(json!({
                    "village_id": "melur",
                    "sl_no": 9001,
                    "member_number": "CACHE-TEST-001",
                    "member_name": "Cache Test Member",
                    "milk_quantity_liters": 42.5,
                    "milch_animals_in_milk": 2,
                    "milch_animals_dry": 1,
                    "services": {}
                })),
            )
        })
        .await;
        assert_eq!(st_create, StatusCode::CREATED);
        assert_eq!(
            create_cold_metrics.custom_schemes_db_queries, 0,
            "cold create_record must not query custom_schemes"
        );
        let record_id = created["id"].as_str().unwrap().to_string();

        let record_get_uri = format!("/api/records/{record_id}?village_id=melur");
        let record_put_uri = format!("/api/records/{record_id}");

        // Cold get_record must NOT query custom_schemes
        ctx.state.cache.invalidate_all();
        let ((st_get, _, _), get_cold_metrics) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                &record_get_uri,
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_get, StatusCode::OK);
        assert_eq!(
            get_cold_metrics.custom_schemes_db_queries, 0,
            "cold get_record must not query custom_schemes"
        );

        // Cold update_record must NOT query custom_schemes
        ctx.state.cache.invalidate_all();
        let ((st_upd, _, _), upd_cold_metrics) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::PUT,
                &record_put_uri,
                Some(&admin_token),
                Some(json!({
                    "village_id": "melur",
                    "sl_no": 9001,
                    "member_number": "CACHE-TEST-001",
                    "member_name": "Cache Test Member Updated",
                    "milk_quantity_liters": 50.0,
                    "milch_animals_in_milk": 3,
                    "milch_animals_dry": 0,
                    "services": {}
                })),
            )
        })
        .await;
        assert_eq!(st_upd, StatusCode::OK);
        assert_eq!(
            upd_cold_metrics.custom_schemes_db_queries, 0,
            "cold update_record must not query custom_schemes"
        );

        // Cold list_records without category and with category=all must NOT query custom_schemes
        ctx.state.cache.invalidate_all();
        let ((st_list1, _, _), list_no_cat_metrics) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/records?village_id=melur",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_list1, StatusCode::OK);
        assert_eq!(list_no_cat_metrics.custom_schemes_db_queries, 0);

        ctx.state.cache.invalidate_all();
        let ((st_list2, _, _), list_all_cat_metrics) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/records?village_id=melur&category=all",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_list2, StatusCode::OK);
        assert_eq!(list_all_cat_metrics.custom_schemes_db_queries, 0);

        // Cold list_records with specific category queries custom_schemes once, then 0 on warm cache
        ctx.state.cache.invalidate_all();
        let ((st_list_cat, _, _), list_cat_cold) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/records?village_id=melur&category=Veterinary",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_list_cat, StatusCode::OK);
        assert_eq!(list_cat_cold.custom_schemes_db_queries, 1);

        // Steady-state warm calls across list, get, create, update execute ZERO auth/metadata queries
        let ((st_warm_list, _, _), warm_list) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/records?village_id=melur&category=Veterinary",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_warm_list, StatusCode::OK);
        assert_eq!(warm_list.auth_user_db_queries, 0);
        assert_eq!(warm_list.village_ids_db_queries, 0);
        assert_eq!(warm_list.milk_societies_db_queries, 0);
        assert_eq!(warm_list.custom_schemes_db_queries, 0);

        let ((st_warm_get, _, _), warm_get) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                &record_get_uri,
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_warm_get, StatusCode::OK);
        assert_eq!(warm_get.auth_user_db_queries, 0);
        assert_eq!(warm_get.village_ids_db_queries, 0);
        assert_eq!(warm_get.milk_societies_db_queries, 0);
        assert_eq!(warm_get.custom_schemes_db_queries, 0);

        let ((st_warm_create, _, _), warm_create) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::POST,
                "/api/records",
                Some(&admin_token),
                Some(json!({
                    "village_id": "melur",
                    "sl_no": 9002,
                    "member_number": "CACHE-TEST-002",
                    "member_name": "Cache Test Member 2",
                    "milk_quantity_liters": 25.0,
                    "milch_animals_in_milk": 1,
                    "milch_animals_dry": 0,
                    "services": {}
                })),
            )
        })
        .await;
        assert_eq!(st_warm_create, StatusCode::CREATED);
        assert_eq!(warm_create.auth_user_db_queries, 0);
        assert_eq!(warm_create.village_ids_db_queries, 0);
        assert_eq!(warm_create.milk_societies_db_queries, 0);
        assert_eq!(warm_create.custom_schemes_db_queries, 0);

        let ((st_warm_upd, _, _), warm_upd) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::PUT,
                &record_put_uri,
                Some(&admin_token),
                Some(json!({
                    "village_id": "melur",
                    "sl_no": 9001,
                    "member_number": "CACHE-TEST-001",
                    "member_name": "Cache Test Member Warm",
                    "milk_quantity_liters": 55.0,
                    "milch_animals_in_milk": 3,
                    "milch_animals_dry": 0,
                    "services": {}
                })),
            )
        })
        .await;
        assert_eq!(st_warm_upd, StatusCode::OK);
        assert_eq!(warm_upd.auth_user_db_queries, 0);
        assert_eq!(warm_upd.village_ids_db_queries, 0);
        assert_eq!(warm_upd.milk_societies_db_queries, 0);
        assert_eq!(warm_upd.custom_schemes_db_queries, 0);
    })
    .await;
}

#[tokio::test]
async fn test_cold_import_preview_and_commit_scan_milk_societies_once() {
    use aavin_membadu_backend::cache::with_cache_query_metrics;

    with_test_app(10, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        let csv_bytes = b"Sl. No.,Member Number,Member Name,Quantity of Milk Poured (Liters),Milch Animals In Milk,Milch Animals Dry\n1,IMP-SOC-01,Import Society Member,20,1,0\n".to_vec();

        // Cold import_preview must scan milk_societies at most once
        ctx.state.cache.invalidate_all();
        let (ct_prev, body_prev) = build_multipart_body("file", "sample.csv", &csv_bytes);
        let ((st_prev, _, _), prev_cold) = with_cache_query_metrics(|| {
            send_raw(
                &ctx.app,
                Method::POST,
                "/api/records/import/preview?village_id=melur",
                Some(&admin_token),
                Some(&ct_prev),
                body_prev,
            )
        })
        .await;
        assert_eq!(st_prev, StatusCode::OK);
        assert_eq!(
            prev_cold.milk_societies_db_queries, 1,
            "cold import_preview must query milk_societies at most once"
        );

        // Warm import_preview executes 0 auth/metadata queries
        let (ct_prev2, body_prev2) = build_multipart_body("file", "sample.csv", &csv_bytes);
        let ((st_prev2, _, _), prev_warm) = with_cache_query_metrics(|| {
            send_raw(
                &ctx.app,
                Method::POST,
                "/api/records/import/preview?village_id=melur",
                Some(&admin_token),
                Some(&ct_prev2),
                body_prev2,
            )
        })
        .await;
        assert_eq!(st_prev2, StatusCode::OK);
        assert_eq!(prev_warm.auth_user_db_queries, 0);
        assert_eq!(prev_warm.village_ids_db_queries, 0);
        assert_eq!(prev_warm.milk_societies_db_queries, 0);
        assert_eq!(prev_warm.custom_schemes_db_queries, 0);

        // Cold import_commit must scan milk_societies at most once
        ctx.state.cache.invalidate_all();
        let (ct_commit, body_commit) = build_multipart_with_fields(
            &[("village_id", "melur"), ("mode", "upsert")],
            "file",
            "sample.csv",
            &csv_bytes,
        );
        let ((st_commit, _, _), commit_cold) = with_cache_query_metrics(|| {
            send_raw(
                &ctx.app,
                Method::POST,
                "/api/records/import/commit",
                Some(&admin_token),
                Some(&ct_commit),
                body_commit,
            )
        })
        .await;
        assert_eq!(st_commit, StatusCode::OK);
        assert_eq!(
            commit_cold.milk_societies_db_queries, 1,
            "cold import_commit must query milk_societies at most once"
        );
    })
    .await;
}

#[tokio::test]
async fn test_auth_cache_and_schema_cache_invalidation_and_benchmark() {
    use aavin_membadu_backend::cache::with_cache_query_metrics;
    use std::time::Instant;

    with_test_app(20, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        // --- 1. Auth user cache + immediate invalidation on password change, deactivation, deletion ---
        let (st_cu, _, created_user) = send_json(
            &ctx.app,
            Method::POST,
            "/api/users",
            Some(&admin_token),
            Some(json!({
                "username": "cache_op_user",
                "password": "Password@123",
                "role": "village_user",
                "village_id": "melur"
            })),
        )
        .await;
        assert_eq!(st_cu, StatusCode::CREATED);
        let user_id = created_user["id"].as_str().unwrap().to_string();

        let (op_token1, _) = login_as(&ctx.app, "cache_op_user", "Password@123").await;

        // Cold auth extraction -> 1 DB query; warm -> 0 DB queries
        ctx.state.cache.invalidate_all();
        let ((st1, _, _), m1) = with_cache_query_metrics(|| {
            send_json(&ctx.app, Method::GET, "/api/records", Some(&op_token1), None)
        })
        .await;
        assert_eq!(st1, StatusCode::OK);
        assert_eq!(m1.auth_user_db_queries, 1);

        let ((st2, _, _), m2) = with_cache_query_metrics(|| {
            send_json(&ctx.app, Method::GET, "/api/records", Some(&op_token1), None)
        })
        .await;
        assert_eq!(st2, StatusCode::OK);
        assert_eq!(m2.auth_user_db_queries, 0);

        // Password change immediately invalidates cached user -> old token rejected with 401
        let (st_pw, _, pw_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/auth/change-password",
            Some(&op_token1),
            Some(json!({
                "current_password": "Password@123",
                "new_password": "NewPassword@456"
            })),
        )
        .await;
        assert_eq!(st_pw, StatusCode::OK);
        let op_token2 = pw_body["token"].as_str().unwrap().to_string();

        let (st_old_tok, _, _) =
            send_json(&ctx.app, Method::GET, "/api/records", Some(&op_token1), None).await;
        assert_eq!(
            st_old_tok,
            StatusCode::UNAUTHORIZED,
            "revoked token must be rejected immediately after password change"
        );

        // Warm cache with new token, then deactivate user -> immediately rejected with 401
        let (st_new_ok, _, _) =
            send_json(&ctx.app, Method::GET, "/api/records", Some(&op_token2), None).await;
        assert_eq!(st_new_ok, StatusCode::OK);
        let ((st_new_warm, _, _), m_warm) = with_cache_query_metrics(|| {
            send_json(&ctx.app, Method::GET, "/api/records", Some(&op_token2), None)
        })
        .await;
        assert_eq!(st_new_warm, StatusCode::OK);
        assert_eq!(m_warm.auth_user_db_queries, 0);

        let (st_deact, _, _) = send_json(
            &ctx.app,
            Method::PUT,
            &format!("/api/users/{user_id}/status"),
            Some(&admin_token),
            Some(json!({ "active": false })),
        )
        .await;
        assert_eq!(st_deact, StatusCode::OK);

        let (st_after_deact, _, _) =
            send_json(&ctx.app, Method::GET, "/api/records", Some(&op_token2), None).await;
        assert_eq!(
            st_after_deact,
            StatusCode::UNAUTHORIZED,
            "deactivated user must be rejected immediately"
        );

        // Re-activate, login, warm cache, then delete user -> immediately rejected with 401
        let (st_react, _, _) = send_json(
            &ctx.app,
            Method::PUT,
            &format!("/api/users/{user_id}/status"),
            Some(&admin_token),
            Some(json!({ "active": true })),
        )
        .await;
        assert_eq!(st_react, StatusCode::OK);
        let (op_token3, _) = login_as(&ctx.app, "cache_op_user", "NewPassword@456").await;
        let (st_t3, _, _) =
            send_json(&ctx.app, Method::GET, "/api/records", Some(&op_token3), None).await;
        assert_eq!(st_t3, StatusCode::OK);

        let (st_del, _, _) = send_json(
            &ctx.app,
            Method::DELETE,
            &format!("/api/users/{user_id}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st_del, StatusCode::OK);

        let (st_after_del, _, _) =
            send_json(&ctx.app, Method::GET, "/api/records", Some(&op_token3), None).await;
        assert_eq!(
            st_after_del,
            StatusCode::UNAUTHORIZED,
            "deleted user must be rejected immediately"
        );

        // --- 2. Schema 304 zero-query cache + immediate invalidation on org & scheme writes ---
        ctx.state.cache.invalidate_all();
        let ((st_s_cold, h_s_cold, _), m_s_cold) = with_cache_query_metrics(|| {
            send_raw(&ctx.app, Method::GET, "/api/schema", None, None, Vec::new())
        })
        .await;
        assert_eq!(st_s_cold, StatusCode::OK);
        assert_eq!(m_s_cold.schema_db_queries, 6);
        let etag1 = h_s_cold
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .unwrap()
            .to_string();

        let (res_304, m_s_304) = with_cache_query_metrics(|| async {
            let req = Request::builder()
                .method(Method::GET)
                .uri("/api/schema")
                .header("if-none-match", etag1.as_str())
                .body(Body::empty())
                .unwrap();
            ctx.app.clone().oneshot(req).await.unwrap()
        })
        .await;
        assert_eq!(res_304.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(
            m_s_304.schema_db_queries, 0,
            "warm conditional GET /api/schema 304 must execute 0 MongoDB queries"
        );

        // Mutate a district -> schema cache immediately invalidated
        let (st_d, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/districts",
            Some(&admin_token),
            Some(json!({ "code": "TST-DIST", "name": "Test District" })),
        )
        .await;
        assert_eq!(st_d, StatusCode::CREATED);

        let (res_after_dist, m_after_dist) = with_cache_query_metrics(|| async {
            let req = Request::builder()
                .method(Method::GET)
                .uri("/api/schema")
                .header("if-none-match", etag1.as_str())
                .body(Body::empty())
                .unwrap();
            ctx.app.clone().oneshot(req).await.unwrap()
        })
        .await;
        assert_eq!(res_after_dist.status(), StatusCode::OK);
        assert_eq!(m_after_dist.schema_db_queries, 6);
        let etag2 = res_after_dist
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .unwrap()
            .to_string();
        assert_ne!(etag1, etag2);

        // Mutate a custom scheme -> schema cache immediately invalidated
        let (st_cs, _, cs_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/schemes",
            Some(&admin_token),
            Some(json!({
                "code": "CS-CACHE-01",
                "label": "Cache Test Scheme",
                "category": "Welfare"
            })),
        )
        .await;
        assert_eq!(st_cs, StatusCode::CREATED);
        let cs_id = cs_body["id"].as_str().unwrap().to_string();

        let (res_after_cs, _) = with_cache_query_metrics(|| async {
            let req = Request::builder()
                .method(Method::GET)
                .uri("/api/schema")
                .header("if-none-match", etag2.as_str())
                .body(Body::empty())
                .unwrap();
            ctx.app.clone().oneshot(req).await.unwrap()
        })
        .await;
        assert_eq!(res_after_cs.status(), StatusCode::OK);
        let etag3 = res_after_cs
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .unwrap()
            .to_string();
        assert_ne!(etag2, etag3);

        // Cleanup district and scheme
        let (st_dd, _, _) = send_json(
            &ctx.app,
            Method::DELETE,
            "/api/org/districts/TST-DIST",
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st_dd, StatusCode::OK);
        let (st_dcs, _, _) = send_json(
            &ctx.app,
            Method::DELETE,
            &format!("/api/schemes/{cs_id}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st_dcs, StatusCode::OK);

        // --- 3. Cold vs Warm steady-state benchmark (20 iterations) ---
        let iters = 20_usize;
        let cold_start = Instant::now();
        let mut cold_meta_queries = 0_usize;
        for _ in 0..iters {
            ctx.state.cache.invalidate_all();
            let ((st, _, _), m) = with_cache_query_metrics(|| {
                send_json(
                    &ctx.app,
                    Method::GET,
                    "/api/records?village_id=melur",
                    Some(&admin_token),
                    None,
                )
            })
            .await;
            assert_eq!(st, StatusCode::OK);
            cold_meta_queries += m.auth_user_db_queries
                + m.village_ids_db_queries
                + m.milk_societies_db_queries
                + m.custom_schemes_db_queries;
        }
        let cold_elapsed = cold_start.elapsed();

        // Warm steady state (cache already populated from last iteration)
        let warm_start = Instant::now();
        let mut warm_meta_queries = 0_usize;
        for _ in 0..iters {
            let ((st, _, _), m) = with_cache_query_metrics(|| {
                send_json(
                    &ctx.app,
                    Method::GET,
                    "/api/records?village_id=melur",
                    Some(&admin_token),
                    None,
                )
            })
            .await;
            assert_eq!(st, StatusCode::OK);
            warm_meta_queries += m.auth_user_db_queries
                + m.village_ids_db_queries
                + m.milk_societies_db_queries
                + m.custom_schemes_db_queries;
        }
        let warm_elapsed = warm_start.elapsed();

        assert_eq!(cold_meta_queries, iters * 3);
        assert_eq!(warm_meta_queries, 0);
        eprintln!(
            "list_records benchmark ({iters} iters): cold={cold_elapsed:?} ({cold_meta_queries} auth+meta queries) vs warm={warm_elapsed:?} ({warm_meta_queries} auth+meta queries)"
        );
    })
    .await;
}

#[tokio::test]
async fn test_received_services_and_search_tokens_write_paths_backfill_and_parity() {
    use chrono::Utc;
    use mongodb::bson::{doc, oid::ObjectId, Document};

    with_test_app(30, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        // 1. Verify all 6 new multikey indexes exist on static village
        let expected_new_indexes = [
            "received_services_1",
            "society_id_1_received_services_1",
            "search_tokens_1",
            "received_services_1_ci",
            "society_id_1_received_services_1_ci",
            "search_tokens_1_ci",
        ];
        let thm_col = ctx.db.records_collection("thirumanagalam");
        let thm_names = thm_col.list_index_names().await.unwrap();
        for name in &expected_new_indexes {
            assert!(
                thm_names.iter().any(|n| n == name),
                "missing index {name} on records_thirumanagalam; found: {thm_names:?}"
            );
        }

        // 2. Seeded docs materialize received_services and search_tokens, omitted from DTO JSON
        let seeded = thm_col.find_one(doc! {}).await.unwrap().unwrap();
        assert_eq!(seeded.received_services.len(), seeded.services_count as usize);
        assert!(!seeded.search_tokens.is_empty());

        let (list_st, _, list_raw) = send_raw(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&limit=5",
            Some(&admin_token),
            None,
            Vec::new(),
        )
        .await;
        assert_eq!(list_st, StatusCode::OK);
        let list_text = String::from_utf8(list_raw).unwrap();
        assert!(!list_text.contains("\"received_services\""));
        assert!(!list_text.contains("\"search_tokens\""));

        // 3. POST /api/records and PUT /api/records/:id synchronize materialized fields
        let create_payload = json!({
            "village_id": "thirumanagalam",
            "sl_no": 8842,
            "member_number": "THM-TOK-8842",
            "member_name": "முருகன் Velan",
            "milk_quantity_liters": 24.5,
            "milch_animals_in_milk": 3,
            "milch_animals_dry": 1,
            "remarks": "Special dairy beneficiary",
            "services": {
                "kcc_loan": { "received": false, "detail": "Rs 75000 சிறப்பு" },
                "$custom.scheme.v1": { "received": true, "detail": "DotDollarGrant" },
                "milk_testing": { "received": false, "detail": "   " }
            }
        });
        let (c_st, _, c_raw) = send_raw(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&admin_token),
            Some("application/json"),
            serde_json::to_vec(&create_payload).unwrap(),
        )
        .await;
        assert_eq!(c_st, StatusCode::CREATED);
        let c_text = String::from_utf8(c_raw).unwrap();
        assert!(!c_text.contains("\"received_services\""));
        assert!(!c_text.contains("\"search_tokens\""));
        let created: Value = serde_json::from_str(&c_text).unwrap();
        let created_id = created["id"].as_str().unwrap().to_string();

        let stored = thm_col
            .find_one(doc! { "member_number": "THM-TOK-8842" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.received_services, vec!["$custom.scheme.v1", "kcc_loan"]);
        assert!(!stored.search_tokens.is_empty());

        // Filter by dotted/$ custom key and search by English, Tamil, numeric sl_no, and service detail
        for query_uri in [
            "/api/records?village_id=thirumanagalam&service=$custom.scheme.v1",
            "/api/records?village_id=thirumanagalam&category=Loans%20%26%20Financial&search=THM-TOK-8842",
            "/api/records?village_id=thirumanagalam&search=%E0%AE%AE%E0%AF%81%E0%AE%B0%E0%AF%81%E0%AE%95%E0%AE%A9%E0%AF%8D",
            "/api/records?village_id=thirumanagalam&search=8842",
            "/api/records?village_id=thirumanagalam&search=75000",
            "/api/records?village_id=thirumanagalam&search=%E0%AE%9A%E0%AE%BF%E0%AE%B1%E0%AE%AA%E0%AF%8D%E0%AE%AA%E0%AF%81",
            "/api/records?village_id=thirumanagalam&search=DotDollarGrant",
            "/api/records?village_id=thirumanagalam&search=beneficiary&sort=name&order=asc",
        ] {
            let (st, _, body) = send_json(&ctx.app, Method::GET, query_uri, Some(&admin_token), None).await;
            assert_eq!(st, StatusCode::OK, "failed for {query_uri}");
            let recs = body["records"].as_array().unwrap();
            assert!(
                recs.iter().any(|r| r["member_number"] == "THM-TOK-8842"),
                "expected THM-TOK-8842 for {query_uri}, got {recs:?}"
            );
        }

        // Export CSV uses the exact same indexed filter path
        let (exp_st, _, exp_bytes) = send_raw(
            &ctx.app,
            Method::GET,
            "/api/records/export/csv?village_id=thirumanagalam&service=$custom.scheme.v1&search=DotDollarGrant",
            Some(&admin_token),
            None,
            Vec::new(),
        )
        .await;
        assert_eq!(exp_st, StatusCode::OK);
        let csv_text = String::from_utf8(exp_bytes).unwrap();
        assert!(csv_text.contains("THM-TOK-8842"));

        // PUT /api/records/:id updates materialized fields
        let update_payload = json!({
            "village_id": "thirumanagalam",
            "sl_no": 8842,
            "member_number": "THM-TOK-8842",
            "member_name": "Updated Selvi",
            "milk_quantity_liters": 26.0,
            "milch_animals_in_milk": 3,
            "milch_animals_dry": 1,
            "remarks": "Revised remark",
            "services": {
                "cattle_feed": { "received": true, "detail": "FeedBag99" }
            }
        });
        let (u_st, _, _) = send_json(
            &ctx.app,
            Method::PUT,
            &format!("/api/records/{created_id}"),
            Some(&admin_token),
            Some(update_payload),
        )
        .await;
        assert_eq!(u_st, StatusCode::OK);
        let stored_updated = thm_col
            .find_one(doc! { "member_number": "THM-TOK-8842" })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored_updated.received_services, vec!["cattle_feed"]);

        // Old service no longer matches; new service and detail match
        let (_, _, old_svc) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&service=$custom.scheme.v1",
            Some(&admin_token),
            None,
        )
        .await;
        assert!(old_svc["records"].as_array().unwrap().is_empty());

        let (_, _, new_svc) = send_json(
            &ctx.app,
            Method::GET,
            "/api/records?village_id=thirumanagalam&service=cattle_feed&search=FeedBag99",
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(new_svc["records"].as_array().unwrap().len(), 1);

        // 4. Dynamic village creation creates all new indexes, and backfills are idempotent
        let (dv_st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/villages",
            Some(&admin_token),
            Some(json!({
                "id": "dyn_tokens_village",
                "name": "Dynamic Tokens Village",
                "tamil_name": "கிராமம்",
                "society_code": "MD-DTV-01",
                "district_code": "MDU",
                "union_code": "MDMPU",
                "bmc_code": "THM-BMC"
            })),
        )
        .await;
        assert_eq!(dv_st, StatusCode::CREATED);

        let dyn_col = ctx.db.records_collection("dyn_tokens_village");
        let dyn_names = dyn_col.list_index_names().await.unwrap();
        for name in &expected_new_indexes {
            assert!(
                dyn_names.iter().any(|n| n == name),
                "missing index {name} on records_dyn_tokens_village; found: {dyn_names:?}"
            );
        }

        // Insert raw legacy documents missing received_services & search_tokens on both static & dynamic villages
        let now = Utc::now();
        for (vid, mem_no) in [
            ("thirumanagalam", "LEG-BACKFILL-STATIC"),
            ("dyn_tokens_village", "LEG-BACKFILL-DYN"),
        ] {
            ctx.db
                .database
                .collection::<Document>(&format!("records_{vid}"))
                .insert_one(doc! {
                    "_id": ObjectId::new(),
                    "village_id": vid,
                    "society_id": "soc-legacy",
                    "society_name": "Legacy Society",
                    "society_code": "LEG-01",
                    "sl_no": 7711_i64,
                    "member_number": mem_no,
                    "member_name": "Legacy Tamil பழனி",
                    "milk_quantity_liters": 15.0,
                    "milch_animals_in_milk": 1_i32,
                    "milch_animals_dry": 0_i32,
                    "services_count": 2_i32,
                    "services": {
                        "kcc_loan": { "received": true, "detail": "LegacyLoan55" },
                        "cattle_feed": { "received": false, "detail": "  LegacyFeed  " },
                        "milk_testing": { "received": false, "detail": "   " }
                    },
                    "source_sheet": "LegacySheet",
                    "created_by": "legacy",
                    "created_at": now.to_rfc3339(),
                    "updated_at": now.to_rfc3339(),
                })
                .await
                .unwrap();
        }

        assert_eq!(ctx.db.backfill_received_services().await.unwrap(), 2);
        assert_eq!(ctx.db.backfill_received_services().await.unwrap(), 0);
        assert_eq!(ctx.db.backfill_search_tokens().await.unwrap(), 2);
        assert_eq!(ctx.db.backfill_search_tokens().await.unwrap(), 0);

        for (vid, mem_no) in [
            ("thirumanagalam", "LEG-BACKFILL-STATIC"),
            ("dyn_tokens_village", "LEG-BACKFILL-DYN"),
        ] {
            let (_, _, res) = send_json(
                &ctx.app,
                Method::GET,
                &format!("/api/records?village_id={vid}&service=cattle_feed&search=LegacyLoan55"),
                Some(&admin_token),
                None,
            )
            .await;
            let recs = res["records"].as_array().unwrap();
            assert!(
                recs.iter().any(|r| r["member_number"] == mem_no),
                "backfilled doc {mem_no} in {vid} must match indexed service + search"
            );
        }
    })
    .await;
}

#[tokio::test]
async fn test_explain_ixscan_for_service_category_and_search_filters_and_exports() {
    use std::collections::BTreeMap;

    use aavin_membadu_backend::{
        models::{MemberRecordDoc, ServiceEntry},
        routes::records::build_record_filter_doc,
    };
    use chrono::Utc;
    use mongodb::bson::{doc, oid::ObjectId, Bson, Document};

    fn collect_stages(val: &Bson, out: &mut Vec<String>) {
        match val {
            Bson::Document(d) => {
                if let Ok(stage) = d.get_str("stage") {
                    out.push(stage.to_string());
                }
                for (k, v) in d {
                    if k == "rejectedPlans" || k == "allPlansExecution" {
                        continue;
                    }
                    collect_stages(v, out);
                }
            }
            Bson::Array(arr) => {
                for item in arr {
                    collect_stages(item, out);
                }
            }
            _ => {}
        }
    }

    fn extract_docs_examined(explain: &Document) -> i64 {
        if let Ok(stats) = explain.get_document("executionStats") {
            return stats
                .get_i64("totalDocsExamined")
                .or_else(|_| stats.get_i32("totalDocsExamined").map(i64::from))
                .unwrap_or(-1);
        }
        if let Ok(stages) = explain.get_array("stages") {
            for st in stages {
                if let Some(d) = st.as_document()
                    && let Ok(cursor) = d.get_document("$cursor")
                    && let Ok(stats) = cursor.get_document("executionStats")
                {
                    return stats
                        .get_i64("totalDocsExamined")
                        .or_else(|_| stats.get_i32("totalDocsExamined").map(i64::from))
                        .unwrap_or(-1);
                }
            }
        }
        -1
    }

    with_test_app(30, |ctx| async move {
        let db = &ctx.db.database;
        let col = ctx.db.records_collection("thirumanagalam");
        let sample = col.find_one(doc! {}).await.unwrap().unwrap();
        let society_id = sample.society_id.clone();

        // Seed 250 additional records so collection size (~265) clearly separates IXSCAN from COLLSCAN
        let now = Utc::now();
        let mut batch = Vec::with_capacity(250);
        for i in 1..=250_i64 {
            let mut services = BTreeMap::new();
            if i % 50 == 0 {
                services.insert(
                    "chaff_cutter".to_string(),
                    ServiceEntry {
                        received: true,
                        detail: Some(format!("ChaffSubsidy-{i}")),
                    },
                );
            }
            if i % 40 == 0 {
                services.insert(
                    "kcc_loan".to_string(),
                    ServiceEntry {
                        received: true,
                        detail: Some(format!("LoanGrant-{i}")),
                    },
                );
            }
            let mut doc = MemberRecordDoc {
                id: ObjectId::new(),
                village_id: "thirumanagalam".to_string(),
                society_id: if i % 2 == 0 {
                    society_id.clone()
                } else {
                    "other-soc".to_string()
                },
                society_name: "Test Society".to_string(),
                society_code: "TST-01".to_string(),
                sl_no: 1000 + i,
                member_number: format!("EXPLAIN-{i:04}"),
                member_name: if i == 125 {
                    "UniqueNeedleProducer".to_string()
                } else {
                    format!("Routine Producer {i}")
                },
                milk_quantity_liters: 18.0,
                milch_animals_in_milk: 2,
                milch_animals_dry: 0,
                services_count: 0,
                received_services: Vec::new(),
                search_tokens: Vec::new(),
                services,
                source_sheet: "ExplainSheet".to_string(),
                remarks: None,
                created_by: "admin".to_string(),
                created_at: now,
                updated_at: now,
            };
            doc.refresh_materialized_fields();
            batch.push(doc);
        }
        col.insert_many(batch).await.unwrap();

        let ci_collation = doc! { "locale": "en", "strength": 2 };
        let svc_filter = build_record_filter_doc(&[], None, None, Some("chaff_cutter"), None, None, None);
        let svc_soc_filter = build_record_filter_doc(
            &[],
            Some(&society_id),
            None,
            Some("chaff_cutter"),
            None,
            None,
            None,
        );
        let cat_filter = build_record_filter_doc(
            &[],
            None,
            None,
            None,
            Some("Loans & Financial"),
            None,
            None,
        );
        let search_filter = build_record_filter_doc(
            &[],
            None,
            None,
            None,
            None,
            None,
            Some("UniqueNeedleProducer"),
        );

        let agg_cases: Vec<(&str, Document, Option<Document>, i64)> = vec![
            ("service=chaff_cutter (default)", svc_filter.clone(), None, 30),
            ("service=chaff_cutter (ci sort)", svc_filter.clone(), Some(ci_collation.clone()), 30),
            ("society+service (default)", svc_soc_filter.clone(), None, 20),
            ("society+service (ci sort)", svc_soc_filter, Some(ci_collation.clone()), 20),
            ("category=Loans & Financial (default)", cat_filter.clone(), None, 40),
            ("category=Loans & Financial (ci sort)", cat_filter.clone(), Some(ci_collation.clone()), 40),
            ("search=UniqueNeedleProducer (default)", search_filter.clone(), None, 10),
            ("search=UniqueNeedleProducer (ci sort)", search_filter.clone(), Some(ci_collation), 10),
        ];

        for (label, filter, collation, max_examined) in agg_cases {
            let mut cmd = doc! {
                "aggregate": "records_thirumanagalam",
                "pipeline": [
                    { "$match": filter },
                    { "$limit": 25_i64 }
                ],
                "cursor": {}
            };
            if let Some(c) = collation {
                cmd.insert("collation", c);
            }
            let explain = db
                .run_command(doc! { "explain": cmd, "verbosity": "executionStats" })
                .await
                .unwrap_or_else(|e| panic!("explain failed for {label}: {e}"));
            let mut stages = Vec::new();
            collect_stages(&Bson::Document(explain.clone()), &mut stages);
            assert!(
                stages.iter().any(|s| s == "IXSCAN"),
                "expected IXSCAN for {label}, got stages={stages:?}"
            );
            assert!(
                !stages.iter().any(|s| s == "COLLSCAN"),
                "unexpected COLLSCAN for {label}, got stages={stages:?}"
            );
            let examined = extract_docs_examined(&explain);
            assert!(
                examined >= 0 && examined <= max_examined,
                "expected totalDocsExamined <= {max_examined} for {label}, got {examined}"
            );
        }

        // Export find + sort({ sl_no: 1 }) explain checks
        for (label, filter, max_examined) in [
            ("export service=chaff_cutter", svc_filter, 30),
            ("export category=Loans & Financial", cat_filter, 40),
            ("export search=UniqueNeedleProducer", search_filter, 10),
        ] {
            let explain = db
                .run_command(doc! {
                    "explain": {
                        "find": "records_thirumanagalam",
                        "filter": filter,
                        "sort": { "sl_no": 1 }
                    },
                    "verbosity": "executionStats"
                })
                .await
                .unwrap_or_else(|e| panic!("export explain failed for {label}: {e}"));
            let mut stages = Vec::new();
            collect_stages(&Bson::Document(explain.clone()), &mut stages);
            assert!(
                stages.iter().any(|s| s == "IXSCAN"),
                "expected IXSCAN for {label}, got stages={stages:?}"
            );
            assert!(
                !stages.iter().any(|s| s == "COLLSCAN"),
                "unexpected COLLSCAN for {label}, got stages={stages:?}"
            );
            let examined = extract_docs_examined(&explain);
            assert!(
                examined >= 0 && examined <= max_examined,
                "expected totalDocsExamined <= {max_examined} for {label}, got {examined}"
            );
        }
    })
    .await;
}

#[tokio::test]
async fn test_analytics_and_org_metadata_cache_hits_sharing_and_invalidation() {
    use aavin_membadu_backend::cache::with_cache_query_metrics;

    with_test_app(15, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        // --- 1. GET /api/analytics: cold runs 3 metadata queries, warm runs 0 ---
        ctx.state.cache.invalidate_all();
        let ((st_an_cold, _, an_cold_body), m_an_cold) = with_cache_query_metrics(|| {
            send_json(&ctx.app, Method::GET, "/api/analytics", Some(&admin_token), None)
        })
        .await;
        assert_eq!(st_an_cold, StatusCode::OK);
        assert_eq!(m_an_cold.villages_db_queries, 1);
        assert_eq!(m_an_cold.custom_schemes_db_queries, 1);
        assert_eq!(m_an_cold.milk_societies_db_queries, 1);

        let ((st_an_warm, _, an_warm_body), m_an_warm) = with_cache_query_metrics(|| {
            send_json(&ctx.app, Method::GET, "/api/analytics", Some(&admin_token), None)
        })
        .await;
        assert_eq!(st_an_warm, StatusCode::OK);
        assert_eq!(m_an_warm.villages_db_queries, 0);
        assert_eq!(m_an_warm.village_ids_db_queries, 0);
        assert_eq!(m_an_warm.custom_schemes_db_queries, 0);
        assert_eq!(m_an_warm.milk_societies_db_queries, 0);
        assert_eq!(an_cold_body, an_warm_body);

        // --- 2. GET /api/org/hierarchy: cold runs 5 metadata queries, warm runs 0 ---
        ctx.state.cache.invalidate_all();
        let ((st_h_cold, _, h_cold_body), m_h_cold) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/hierarchy",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_h_cold, StatusCode::OK);
        assert_eq!(m_h_cold.villages_db_queries, 1);
        assert_eq!(m_h_cold.milk_societies_db_queries, 1);
        assert_eq!(m_h_cold.bmcs_db_queries, 1);
        assert_eq!(m_h_cold.unions_db_queries, 1);
        assert_eq!(m_h_cold.districts_db_queries, 1);

        let ((st_h_warm, _, h_warm_body), m_h_warm) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/hierarchy",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_h_warm, StatusCode::OK);
        assert_eq!(m_h_warm.villages_db_queries, 0);
        assert_eq!(m_h_warm.village_ids_db_queries, 0);
        assert_eq!(m_h_warm.milk_societies_db_queries, 0);
        assert_eq!(m_h_warm.bmcs_db_queries, 0);
        assert_eq!(m_h_warm.unions_db_queries, 0);
        assert_eq!(m_h_warm.districts_db_queries, 0);
        assert_eq!(h_cold_body, h_warm_body);

        // --- 3. GET /api/org/societies (cold=2, warm=0) & POST /api/org/societies (warm=0 village scan) ---
        ctx.state.cache.invalidate_all();
        let ((st_s_cold, _, s_cold_body), m_s_cold) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/societies",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_s_cold, StatusCode::OK);
        assert_eq!(m_s_cold.villages_db_queries, 1);
        assert_eq!(m_s_cold.milk_societies_db_queries, 1);

        let ((st_s_warm, _, s_warm_body), m_s_warm) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/societies",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_s_warm, StatusCode::OK);
        assert_eq!(m_s_warm.villages_db_queries, 0);
        assert_eq!(m_s_warm.milk_societies_db_queries, 0);
        assert_eq!(s_cold_body, s_warm_body);

        let ((st_csoc, _, csoc_body), m_csoc) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::POST,
                "/api/org/societies",
                Some(&admin_token),
                Some(json!({
                    "village_id": "melur",
                    "code": "MLR-CACHE-99",
                    "name": "Melur Cache Society"
                })),
            )
        })
        .await;
        assert_eq!(st_csoc, StatusCode::CREATED);
        assert_eq!(
            m_csoc.villages_db_queries, 0,
            "warm POST /api/org/societies must resolve villages from AppCache"
        );
        assert_eq!(m_csoc.village_ids_db_queries, 0);
        let new_soc_id = csoc_body["society_id"].as_str().unwrap().to_string();

        // Next read after society creation reloads fresh data and includes the new society
        let ((st_s_after, _, s_after_body), m_s_after) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/societies?village_id=melur",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_s_after, StatusCode::OK);
        assert_eq!(m_s_after.villages_db_queries, 1);
        assert_eq!(m_s_after.milk_societies_db_queries, 1);
        assert!(
            s_after_body
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["society_id"].as_str() == Some(new_soc_id.as_str())),
            "newly created society must appear immediately after cache invalidation"
        );

        // Delete created society and verify immediate invalidation
        let (st_dsoc, _, _) = send_json(
            &ctx.app,
            Method::DELETE,
            &format!("/api/org/societies/{new_soc_id}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st_dsoc, StatusCode::OK);
        let ((st_s_del, _, s_del_body), m_s_del) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/societies?village_id=melur",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_s_del, StatusCode::OK);
        assert_eq!(m_s_del.villages_db_queries, 1);
        assert_eq!(m_s_del.milk_societies_db_queries, 1);
        assert!(
            !s_del_body
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["society_id"].as_str() == Some(new_soc_id.as_str()))
        );

        // --- 4. Cross-handler village sharing: records.rs <-> analytics.rs <-> org.rs ---
        ctx.state.cache.invalidate_all();
        let ((st_rec, _, _), m_rec) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/records?village_id=melur",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_rec, StatusCode::OK);
        assert_eq!(m_rec.village_ids_db_queries, 1);

        let ((st_an_shared, _, _), m_an_shared) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/analytics?village_id=melur",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_an_shared, StatusCode::OK);
        assert_eq!(
            m_an_shared.villages_db_queries, 0,
            "analytics must reuse villages cached by records.rs"
        );
        assert_eq!(
            m_an_shared.milk_societies_db_queries, 0,
            "analytics must reuse melur societies cached by records.rs"
        );

        let ((st_h_shared, _, _), m_h_shared) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/hierarchy",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_h_shared, StatusCode::OK);
        assert_eq!(
            m_h_shared.villages_db_queries, 0,
            "org hierarchy must reuse villages cached by records.rs"
        );

        // Reverse direction: org hierarchy warms villages & societies -> records.rs hits cache
        ctx.state.cache.invalidate_all();
        let ((st_h2, _, _), m_h2) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/hierarchy",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_h2, StatusCode::OK);
        assert_eq!(m_h2.villages_db_queries, 1);

        let ((st_rec2, _, _), m_rec2) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/records?village_id=melur",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_rec2, StatusCode::OK);
        assert_eq!(
            m_rec2.village_ids_db_queries, 0,
            "records.rs must reuse villages cached by org.rs"
        );
        assert_eq!(
            m_rec2.milk_societies_db_queries, 0,
            "records.rs must reuse societies cached by org.rs"
        );

        // --- 5. Post-write invalidation for district, union, BMC, village, and custom scheme ---
        // District create & delete
        let (st_cd, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/districts",
            Some(&admin_token),
            Some(json!({ "code": "CACHE-D1", "name": "Cache District" })),
        )
        .await;
        assert_eq!(st_cd, StatusCode::CREATED);
        let ((st_hd, _, hd_body), m_hd) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/hierarchy",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_hd, StatusCode::OK);
        assert_eq!(m_hd.districts_db_queries, 1);
        assert!(
            hd_body["districts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["code"].as_str() == Some("CACHE-D1"))
        );

        // Union create & delete
        let (st_cu, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/unions",
            Some(&admin_token),
            Some(json!({
                "code": "CACHE-U1",
                "name": "Cache Union",
                "district_codes": ["CACHE-D1"]
            })),
        )
        .await;
        assert_eq!(st_cu, StatusCode::CREATED);
        let ((st_hu, _, hu_body), m_hu) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/hierarchy",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_hu, StatusCode::OK);
        assert_eq!(m_hu.unions_db_queries, 1);
        assert!(
            hu_body["unions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|u| u["code"].as_str() == Some("CACHE-U1"))
        );

        // BMC create
        let (st_cb, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/bmcs",
            Some(&admin_token),
            Some(json!({
                "code": "CACHE-B1",
                "name": "Cache BMC",
                "district_code": "CACHE-D1",
                "union_code": "CACHE-U1"
            })),
        )
        .await;
        assert_eq!(st_cb, StatusCode::CREATED);
        let ((st_hb, _, hb_body), m_hb) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/hierarchy",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_hb, StatusCode::OK);
        assert_eq!(m_hb.bmcs_db_queries, 1);
        assert!(
            hb_body["bmcs"]
                .as_array()
                .unwrap()
                .iter()
                .any(|b| b["code"].as_str() == Some("CACHE-B1"))
        );

        // Village create
        let (st_cv, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/org/villages",
            Some(&admin_token),
            Some(json!({
                "id": "cache_test_village",
                "name": "Cache Test Village",
                "society_code": "CTV-01",
                "district_code": "CACHE-D1",
                "union_code": "CACHE-U1",
                "bmc_code": "CACHE-B1"
            })),
        )
        .await;
        assert_eq!(st_cv, StatusCode::CREATED);
        let ((st_hv, _, hv_body), m_hv) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/hierarchy",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st_hv, StatusCode::OK);
        assert_eq!(m_hv.villages_db_queries, 1);
        assert!(
            hv_body["villages"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["id"].as_str() == Some("cache_test_village"))
        );

        // Custom scheme create -> analytics sees it -> deactivate -> analytics excludes it -> delete
        let (st_cs, _, cs_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/schemes",
            Some(&admin_token),
            Some(json!({
                "code": "CS-AN-CACHE",
                "label": "Analytics Cache Scheme",
                "category": "Welfare"
            })),
        )
        .await;
        assert_eq!(st_cs, StatusCode::CREATED);
        let cs_id = cs_body["id"].as_str().unwrap().to_string();
        let cs_key = cs_body["key"].as_str().unwrap().to_string();

        let ((st_an_cs, _, an_cs_body), m_an_cs) = with_cache_query_metrics(|| {
            send_json(&ctx.app, Method::GET, "/api/analytics", Some(&admin_token), None)
        })
        .await;
        assert_eq!(st_an_cs, StatusCode::OK);
        assert_eq!(m_an_cs.custom_schemes_db_queries, 1);
        assert!(
            an_cs_body["service_adoption"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["key"].as_str() == Some(cs_key.as_str())),
            "active custom scheme must appear in analytics after invalidation"
        );

        let (st_cs_upd, _, _) = send_json(
            &ctx.app,
            Method::PUT,
            &format!("/api/schemes/{cs_id}"),
            Some(&admin_token),
            Some(json!({
                "label": "Analytics Cache Scheme",
                "category": "Welfare",
                "active": false
            })),
        )
        .await;
        assert_eq!(st_cs_upd, StatusCode::OK);

        let ((st_an_cs_off, _, an_cs_off_body), m_an_cs_off) = with_cache_query_metrics(|| {
            send_json(&ctx.app, Method::GET, "/api/analytics", Some(&admin_token), None)
        })
        .await;
        assert_eq!(st_an_cs_off, StatusCode::OK);
        assert_eq!(m_an_cs_off.custom_schemes_db_queries, 1);
        assert!(
            !an_cs_off_body["service_adoption"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["key"].as_str() == Some(cs_key.as_str())),
            "deactivated custom scheme must be excluded from analytics"
        );

        let (st_cs_del, _, _) = send_json(
            &ctx.app,
            Method::DELETE,
            &format!("/api/schemes/{cs_id}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st_cs_del, StatusCode::OK);

        // --- 6. Role-based scoping parity on warm cache (village_user & society_user) ---
        let (melur_token, _) = login_as(&ctx.app, "melur", "Aavin@Mlr2026").await;
        ctx.state.cache.invalidate_all();
        let ((st_vu_cold, _, vu_an_cold), _) = with_cache_query_metrics(|| {
            send_json(&ctx.app, Method::GET, "/api/analytics", Some(&melur_token), None)
        })
        .await;
        assert_eq!(st_vu_cold, StatusCode::OK);
        let ((st_vu_warm, _, vu_an_warm), m_vu_warm) = with_cache_query_metrics(|| {
            send_json(&ctx.app, Method::GET, "/api/analytics", Some(&melur_token), None)
        })
        .await;
        assert_eq!(st_vu_warm, StatusCode::OK);
        assert_eq!(m_vu_warm.villages_db_queries, 0);
        assert_eq!(m_vu_warm.custom_schemes_db_queries, 0);
        assert_eq!(m_vu_warm.milk_societies_db_queries, 0);
        assert_eq!(vu_an_cold, vu_an_warm);
        assert!(
            vu_an_warm["society_breakdown"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["village_id"].as_str() == Some("melur"))
        );

        // Cross-village request by village_user still forbidden
        let (st_vu_forb, _, _) = send_json(
            &ctx.app,
            Method::GET,
            "/api/analytics?village_id=vadipati",
            Some(&melur_token),
            None,
        )
        .await;
        assert_eq!(st_vu_forb, StatusCode::FORBIDDEN);

        // Create society_user under melur's first society and verify warm cache scoping
        let first_melur_soc = vu_an_warm["society_breakdown"].as_array().unwrap()[0]["society_id"]
            .as_str()
            .unwrap()
            .to_string();
        let (st_csu, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/users",
            Some(&admin_token),
            Some(json!({
                "username": "cache_soc_user",
                "password": "Password@123",
                "role": "society_user",
                "village_id": "melur",
                "society_id": first_melur_soc
            })),
        )
        .await;
        assert_eq!(st_csu, StatusCode::CREATED);
        let (soc_token, _) = login_as(&ctx.app, "cache_soc_user", "Password@123").await;

        let ((st_su_an, _, su_an_body), m_su_an) = with_cache_query_metrics(|| {
            send_json(&ctx.app, Method::GET, "/api/analytics", Some(&soc_token), None)
        })
        .await;
        assert_eq!(st_su_an, StatusCode::OK);
        assert_eq!(m_su_an.villages_db_queries, 0);
        assert_eq!(m_su_an.custom_schemes_db_queries, 0);
        assert_eq!(m_su_an.milk_societies_db_queries, 0);
        let su_socs = su_an_body["society_breakdown"].as_array().unwrap();
        assert_eq!(su_socs.len(), 1);
        assert_eq!(su_socs[0]["society_id"].as_str(), Some(first_melur_soc.as_str()));

        let ((st_su_list, _, su_list_body), m_su_list) = with_cache_query_metrics(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/org/societies",
                Some(&soc_token),
                None,
            )
        })
        .await;
        assert_eq!(st_su_list, StatusCode::OK);
        assert_eq!(m_su_list.villages_db_queries, 0);
        assert_eq!(m_su_list.milk_societies_db_queries, 0);
        let su_list_arr = su_list_body.as_array().unwrap();
        assert_eq!(su_list_arr.len(), 1);
        assert_eq!(
            su_list_arr[0]["society_id"].as_str(),
            Some(first_melur_soc.as_str())
        );
    })
    .await;
}

#[tokio::test]
async fn test_analytics_sparse_pipeline_custom_schemes_and_edge_cases() {
    use aavin_membadu_backend::{
        models::{with_dto_normalization_counter, CustomSchemeDoc},
        routes::analytics::build_analytics_pipeline,
        schema::SERVICE_COLUMNS,
    };
    use chrono::Utc;
    use mongodb::bson::{doc, oid::ObjectId, Bson, Document};

    fn pipeline_shape(pipeline: &[Document]) -> (usize, usize, usize) {
        let facet = pipeline.last().unwrap().get_document("$facet").unwrap();
        let adoption = facet.get_array("service_adoption").unwrap();
        let group_doc = adoption
            .last()
            .unwrap()
            .as_document()
            .unwrap()
            .get_document("$group")
            .unwrap();
        let accumulators = group_doc.keys().filter(|k| k.as_str() != "_id").count();
        (pipeline.len(), adoption.len(), accumulators)
    }

    with_test_app(15, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        let before_unscoped = build_analytics_pipeline(None);
        let before_scoped = build_analytics_pipeline(Some("soc-1"));
        assert_eq!(pipeline_shape(&before_unscoped), (2, 3, 1));
        assert_eq!(pipeline_shape(&before_scoped), (3, 3, 1));

        // Capture baseline analytics for thirumanagalam before inserting custom schemes & raw edge docs.
        let (base_st, _, base_body) = send_json(
            &ctx.app,
            Method::GET,
            "/api/analytics?village_id=thirumanagalam",
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(base_st, StatusCode::OK);
        let base_members = base_body["total_members"].as_u64().unwrap();
        let base_milk = base_body["total_milk_liters"].as_f64().unwrap();
        let base_in_milk = base_body["total_in_milk"].as_u64().unwrap();
        let base_dry = base_body["total_dry"].as_u64().unwrap();
        let base_adoption_by_key = |key: &str| -> u64 {
            base_body["service_adoption"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["key"].as_str() == Some(key))
                .and_then(|s| s["count"].as_u64())
                .unwrap_or(0)
        };
        let base_cattle_feed = base_adoption_by_key("cattle_feed");
        let base_mineral_mixture = base_adoption_by_key("mineral_mixture");
        let base_silage = base_adoption_by_key("silage");
        let base_fodder_slip = base_adoption_by_key("fodder_slip");
        let base_registered_soc_members: u64 = base_body["society_breakdown"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["members"].as_u64().unwrap())
            .sum();

        // Add 25 active custom schemes + 1 inactive custom scheme.
        let now = Utc::now();
        let mut new_schemes: Vec<CustomSchemeDoc> = (1..=25)
            .map(|i| CustomSchemeDoc {
                id: ObjectId::new(),
                code: format!("REG-CS-{i:02}"),
                key: format!("custom_reg_{i:02}"),
                label: format!("Regression Custom Scheme {i:02}"),
                tamil_label: format!("திட்டம் {i:02}"),
                category: "Regression Schemes".to_string(),
                description: String::new(),
                effective_from: String::new(),
                active: true,
                created_by: "test".to_string(),
                created_at: now,
                updated_at: now,
            })
            .collect();
        new_schemes.push(CustomSchemeDoc {
            id: ObjectId::new(),
            code: "REG-CS-INACTIVE".to_string(),
            key: "custom_reg_inactive".to_string(),
            label: "Inactive Regression Scheme".to_string(),
            tamil_label: "செயலற்ற திட்டம்".to_string(),
            category: "Regression Schemes".to_string(),
            description: String::new(),
            effective_from: String::new(),
            active: false,
            created_by: "test".to_string(),
            created_at: now,
            updated_at: now,
        });
        ctx.db
            .custom_schemes_collection()
            .insert_many(&new_schemes)
            .await
            .unwrap();
        ctx.state.cache.invalidate_all();

        // Pipeline BSON stage count and accumulator count must not grow after adding 25+ custom schemes.
        let after_unscoped = build_analytics_pipeline(None);
        let after_scoped = build_analytics_pipeline(Some("soc-1"));
        assert_eq!(after_unscoped, before_unscoped);
        assert_eq!(after_scoped, before_scoped);
        assert_eq!(pipeline_shape(&after_unscoped), (2, 3, 1));
        assert_eq!(pipeline_shape(&after_scoped), (3, 3, 1));

        // Insert raw BSON documents directly into records_thirumanagalam:
        // 1) Missing society_id + non-string detail values (null, bool, int, double) with received=false
        //    + received=true with non-string detail + trimmed string detail + inactive scheme key
        // 2) Unregistered society_id with valid custom scheme
        let raw_col = ctx
            .db
            .database
            .collection::<Document>("records_thirumanagalam");
        raw_col
            .insert_one(doc! {
                "_id": ObjectId::new(),
                "village_id": "thirumanagalam",
                "society_name": "",
                "society_code": "",
                "sl_no": 90001_i64,
                "member_number": "RAW-MISSING-SOC-1",
                "member_name": "Missing Society Member",
                "milk_quantity_liters": 1234.5_f64,
                "milch_animals_in_milk": 5_i32,
                "milch_animals_dry": 3_i32,
                "services_count": 2_i32,
                "services": {
                    "cattle_feed": { "received": false, "detail": Bson::Null },
                    "mineral_mixture": { "received": false, "detail": true },
                    "silage": { "received": false, "detail": 42_i32 },
                    "fodder_slip": { "received": false, "detail": 12.75_f64 },
                    "custom_reg_01": { "received": true, "detail": 99_i32 },
                    "custom_reg_02": { "received": false, "detail": "  valid trimmed detail  " },
                    "custom_reg_inactive": { "received": true, "detail": "should be ignored" },
                },
                "source_sheet": "RawEdgeSheet",
                "created_by": "test",
            })
            .await
            .unwrap();
        raw_col
            .insert_one(doc! {
                "_id": ObjectId::new(),
                "village_id": "thirumanagalam",
                "society_id": "unregistered_soc_999",
                "society_name": "Unregistered Society",
                "society_code": "UNREG-999",
                "sl_no": 90002_i64,
                "member_number": "RAW-UNREG-SOC-2",
                "member_name": "Unregistered Society Member",
                "milk_quantity_liters": 50.25_f64,
                "milch_animals_in_milk": 2_i32,
                "milch_animals_dry": 1_i32,
                "services_count": 1_i32,
                "services": {
                    "custom_reg_01": { "received": true },
                },
                "source_sheet": "RawEdgeSheet",
                "created_by": "test",
            })
            .await
            .unwrap();

        let ((st, _, body), norm_count) = with_dto_normalization_counter(|| {
            send_json(
                &ctx.app,
                Method::GET,
                "/api/analytics?village_id=thirumanagalam",
                Some(&admin_token),
                None,
            )
        })
        .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(norm_count, 0);

        // Totals derived from raw society_breakdown must include missing & unregistered society_id docs.
        assert_eq!(body["total_members"].as_u64().unwrap(), base_members + 2);
        let expected_milk = ((base_milk + 1234.5 + 50.25) * 100.0).round() / 100.0;
        assert_eq!(body["total_milk_liters"].as_f64().unwrap(), expected_milk);
        assert_eq!(body["total_in_milk"].as_u64().unwrap(), base_in_milk + 7);
        assert_eq!(body["total_dry"].as_u64().unwrap(), base_dry + 4);
        assert_eq!(body["max_milk_liters"].as_f64().unwrap(), 1234.5);

        // Registered society_breakdown still excludes missing/unregistered societies.
        let after_registered_soc_members: u64 = body["society_breakdown"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["members"].as_u64().unwrap())
            .sum();
        assert_eq!(after_registered_soc_members, base_registered_soc_members);

        // Service adoption checks:
        let adoption = body["service_adoption"].as_array().unwrap();
        let adoption_count = |key: &str| -> Option<u64> {
            adoption
                .iter()
                .find(|s| s["key"].as_str() == Some(key))
                .and_then(|s| s["count"].as_u64())
        };
        assert!(adoption.len() >= SERVICE_COLUMNS.len() + 25);
        // Non-string detail values with received=false must NOT be counted as received.
        assert_eq!(adoption_count("cattle_feed"), Some(base_cattle_feed));
        assert_eq!(adoption_count("mineral_mixture"), Some(base_mineral_mixture));
        assert_eq!(adoption_count("silage"), Some(base_silage));
        assert_eq!(adoption_count("fodder_slip"), Some(base_fodder_slip));
        // Active custom schemes counted accurately, absent keys default to 0, inactive scheme excluded.
        assert_eq!(adoption_count("custom_reg_01"), Some(2));
        assert_eq!(adoption_count("custom_reg_02"), Some(1));
        assert_eq!(adoption_count("custom_reg_03"), Some(0));
        assert_eq!(adoption_count("custom_reg_25"), Some(0));
        assert_eq!(adoption_count("custom_reg_inactive"), None);
    })
    .await;
}

#[tokio::test]
async fn find_record_across_scope_concurrent_crud_rbac_and_conflict() {
    with_test_app(10, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;
        let (vil_token, _) = login_as(&ctx.app, "thirumanagalam", "Aavin@Thm2026").await;

        let (_, _, schema) = send_json(&ctx.app, Method::GET, "/api/schema", None, None).await;
        let villages: Vec<String> = schema["villages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["id"].as_str().unwrap().to_string())
            .collect();
        assert!(villages.len() >= 2);
        let last_village = villages.last().unwrap().clone();
        let other_village = villages
            .iter()
            .find(|v| v.as_str() != "thirumanagalam")
            .unwrap()
            .clone();

        let thm_societies: Vec<String> = schema["milk_societies"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["village_id"].as_str() == Some("thirumanagalam"))
            .map(|s| s["society_id"].as_str().unwrap().to_string())
            .collect();
        assert!(thm_societies.len() >= 2);
        let soc_a = thm_societies[0].clone();
        let soc_b = thm_societies[1].clone();

        let (st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/users",
            Some(&admin_token),
            Some(json!({
                "username": "scope_soc_a",
                "password": "SocietyUser@2026",
                "role": "society_user",
                "village_id": "thirumanagalam",
                "society_id": soc_a
            })),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED);
        let (soc_token, _) = login_as(&ctx.app, "scope_soc_a", "SocietyUser@2026").await;

        // Create two records in the last village (for admin omitted-village lookup + conflict check)
        let (st, _, rec_last_1) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&admin_token),
            Some(json!({
                "village_id": last_village,
                "sl_no": 8001,
                "member_number": "CONC-LAST-001",
                "member_name": "Concurrent Last One",
                "milk_quantity_liters": 12.5,
                "milch_animals_in_milk": 2,
                "milch_animals_dry": 1
            })),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED, "{rec_last_1}");
        let last_id_1 = rec_last_1["id"].as_str().unwrap().to_string();
        let orig_created_by = rec_last_1["created_by"].as_str().unwrap().to_string();
        let orig_created_at = rec_last_1["created_at"].as_str().unwrap().to_string();

        let (st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&admin_token),
            Some(json!({
                "village_id": last_village,
                "sl_no": 8002,
                "member_number": "CONC-LAST-002",
                "member_name": "Concurrent Last Two",
                "milk_quantity_liters": 10.0,
                "milch_animals_in_milk": 1,
                "milch_animals_dry": 0
            })),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED);

        // Admin GET without village_id finds record in last village
        let (st, _, fetched) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{last_id_1}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(fetched["village_id"].as_str(), Some(last_village.as_str()));
        assert_eq!(fetched["member_number"].as_str(), Some("CONC-LAST-001"));

        // Admin PUT without village_id preserves conflict check on duplicate member_number
        let (st, _, _) = send_json(
            &ctx.app,
            Method::PUT,
            &format!("/api/records/{last_id_1}"),
            Some(&admin_token),
            Some(json!({
                "sl_no": 8001,
                "member_number": "CONC-LAST-002",
                "member_name": "Conflict Attempt",
                "milk_quantity_liters": 15.0,
                "milch_animals_in_milk": 2,
                "milch_animals_dry": 1
            })),
        )
        .await;
        assert_eq!(st, StatusCode::CONFLICT);

        // Admin PUT without village_id succeeds and preserves created_by & created_at
        let (st, _, updated) = send_json(
            &ctx.app,
            Method::PUT,
            &format!("/api/records/{last_id_1}"),
            Some(&admin_token),
            Some(json!({
                "sl_no": 8001,
                "member_number": "CONC-LAST-001",
                "member_name": "Concurrent Last Updated",
                "milk_quantity_liters": 18.75,
                "milch_animals_in_milk": 3,
                "milch_animals_dry": 1
            })),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "{updated}");
        assert_eq!(updated["member_name"].as_str(), Some("Concurrent Last Updated"));
        assert_eq!(updated["created_by"].as_str(), Some(orig_created_by.as_str()));
        assert_eq!(updated["created_at"].as_str(), Some(orig_created_at.as_str()));

        // Create records in thirumanagalam under soc_a and soc_b
        let (st, _, rec_soc_a) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&admin_token),
            Some(json!({
                "village_id": "thirumanagalam",
                "society_id": soc_a,
                "sl_no": 8003,
                "member_number": "CONC-SOCA-001",
                "member_name": "Soc A Member",
                "milk_quantity_liters": 9.0,
                "milch_animals_in_milk": 1,
                "milch_animals_dry": 0
            })),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED);
        let soc_a_id = rec_soc_a["id"].as_str().unwrap().to_string();

        let (st, _, rec_soc_b) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records",
            Some(&admin_token),
            Some(json!({
                "village_id": "thirumanagalam",
                "society_id": soc_b,
                "sl_no": 8004,
                "member_number": "CONC-SOCB-001",
                "member_name": "Soc B Member",
                "milk_quantity_liters": 9.0,
                "milch_animals_in_milk": 1,
                "milch_animals_dry": 0
            })),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED);
        let soc_b_id = rec_soc_b["id"].as_str().unwrap().to_string();

        // Village user: own village OK, explicit other village 403, omitted village for other-village doc 404
        let (st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{soc_a_id}"),
            Some(&vil_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::OK);

        let (st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{last_id_1}?village_id={other_village}"),
            Some(&vil_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);

        if last_village != "thirumanagalam" {
            let (st, _, _) = send_json(
                &ctx.app,
                Method::GET,
                &format!("/api/records/{last_id_1}"),
                Some(&vil_token),
                None,
            )
            .await;
            assert_eq!(st, StatusCode::NOT_FOUND);
        }

        // Society user: own society OK, other society same village 403, other village 403, missing 404
        let (st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{soc_a_id}"),
            Some(&soc_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::OK);

        let (st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{soc_b_id}"),
            Some(&soc_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);

        let (st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{soc_a_id}?village_id={other_village}"),
            Some(&soc_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);

        let missing_oid = mongodb::bson::oid::ObjectId::new().to_hex();
        let (st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{missing_oid}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::NOT_FOUND);

        // Admin DELETE without village_id removes the record in last_village
        let (st, _, del_res) = send_json(
            &ctx.app,
            Method::DELETE,
            &format!("/api/records/{last_id_1}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(del_res["deleted"].as_bool(), Some(true));

        let (st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{last_id_1}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::NOT_FOUND);
    })
    .await;
}

#[tokio::test]
async fn bulk_delete_grouped_batches_rbac_validation_and_legacy_parity() {
    with_test_app(10, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;
        let (vil_token, _) = login_as(&ctx.app, "thirumanagalam", "Aavin@Thm2026").await;

        let (_, _, schema) = send_json(&ctx.app, Method::GET, "/api/schema", None, None).await;
        let villages: Vec<String> = schema["villages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["id"].as_str().unwrap().to_string())
            .collect();
        assert!(villages.len() >= 3);
        let v1 = "thirumanagalam".to_string();
        let v2 = villages.iter().find(|v| **v != v1).unwrap().clone();
        let v3 = villages
            .iter()
            .find(|v| **v != v1 && **v != v2)
            .unwrap()
            .clone();

        let thm_societies: Vec<String> = schema["milk_societies"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["village_id"].as_str() == Some(v1.as_str()))
            .map(|s| s["society_id"].as_str().unwrap().to_string())
            .collect();
        let soc_a = thm_societies[0].clone();
        let soc_b = thm_societies[1].clone();

        let (st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/users",
            Some(&admin_token),
            Some(json!({
                "username": "bulk_soc_a",
                "password": "SocietyUser@2026",
                "role": "society_user",
                "village_id": v1,
                "society_id": soc_a
            })),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED);
        let (soc_token, _) = login_as(&ctx.app, "bulk_soc_a", "SocietyUser@2026").await;

        // Helper to create a record and return its id
        let create_rec = |app: Router,
                          token: String,
                          village: String,
                          society: Option<String>,
                          num: String| async move {
            let mut body = json!({
                "village_id": village,
                "sl_no": 9001,
                "member_number": num,
                "member_name": format!("Bulk Member {num}"),
                "milk_quantity_liters": 11.0,
                "milch_animals_in_milk": 1,
                "milch_animals_dry": 0
            });
            if let Some(s) = society {
                body["society_id"] = Value::String(s);
            }
            let (st, _, created) = send_json(
                &app,
                Method::POST,
                "/api/records",
                Some(&token),
                Some(body),
            )
            .await;
            assert_eq!(st, StatusCode::CREATED, "{created}");
            created["id"].as_str().unwrap().to_string()
        };

        let id_v1_a1 = create_rec(
            ctx.app.clone(),
            admin_token.clone(),
            v1.clone(),
            Some(soc_a.clone()),
            "BD-V1-A1".to_string(),
        )
        .await;
        let id_v1_a2 = create_rec(
            ctx.app.clone(),
            admin_token.clone(),
            v1.clone(),
            Some(soc_a.clone()),
            "BD-V1-A2".to_string(),
        )
        .await;
        let id_v1_b1 = create_rec(
            ctx.app.clone(),
            admin_token.clone(),
            v1.clone(),
            Some(soc_b.clone()),
            "BD-V1-B1".to_string(),
        )
        .await;
        let id_v2_1 = create_rec(
            ctx.app.clone(),
            admin_token.clone(),
            v2.clone(),
            None,
            "BD-V2-1".to_string(),
        )
        .await;
        let id_v2_2 = create_rec(
            ctx.app.clone(),
            admin_token.clone(),
            v2.clone(),
            None,
            "BD-V2-2".to_string(),
        )
        .await;
        let id_v3_1 = create_rec(
            ctx.app.clone(),
            admin_token.clone(),
            v3.clone(),
            None,
            "BD-V3-1".to_string(),
        )
        .await;

        // 1. Admin grouped request with an unknown village rejects with 400 and deletes ZERO records
        let (st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records/bulk-delete",
            Some(&admin_token),
            Some(json!({
                "batches": [
                    { "village_id": v1, "ids": [id_v1_a1] },
                    { "village_id": "nonexistent_village_xyz", "ids": [id_v2_1] }
                ]
            })),
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        let (st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{id_v1_a1}?village_id={v1}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::OK, "valid batch must remain untouched after 400");

        // 2. Village user grouped request including another village rejects with 403 and deletes ZERO records
        let (st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records/bulk-delete",
            Some(&vil_token),
            Some(json!({
                "batches": [
                    { "village_id": v1, "ids": [id_v1_a1] },
                    { "village_id": v2, "ids": [id_v2_1] }
                ]
            })),
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{id_v1_a1}?village_id={v1}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::OK, "own-village batch must remain untouched after 403");

        // 3. Society user grouped request including another village rejects with 403 and deletes ZERO records
        let (st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records/bulk-delete",
            Some(&soc_token),
            Some(json!({
                "batches": [
                    { "village_id": v1, "ids": [id_v1_a1] },
                    { "village_id": v2, "ids": [id_v2_1] }
                ]
            })),
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);

        // 4. Society user grouped request in own village with IDs from both societies deletes ONLY own society
        let (st, _, res) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records/bulk-delete",
            Some(&soc_token),
            Some(json!({
                "batches": [
                    { "village_id": v1, "ids": [id_v1_a1, id_v1_b1] }
                ]
            })),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "{res}");
        assert_eq!(res["deleted_count"].as_u64(), Some(1));

        let (st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{id_v1_a1}?village_id={v1}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::NOT_FOUND);
        let (st, _, _) = send_json(
            &ctx.app,
            Method::GET,
            &format!("/api/records/{id_v1_b1}?village_id={v1}"),
            Some(&admin_token),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::OK, "other society record must not be deleted");

        // 5. Admin grouped request across multiple villages with duplicate village entries merges and deletes all
        let (st, _, res) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records/bulk-delete",
            Some(&admin_token),
            Some(json!({
                "batches": [
                    { "village_id": v1, "ids": [id_v1_a2] },
                    { "village_id": v2, "ids": [id_v2_1] },
                    { "village_id": v1, "ids": [id_v1_b1, id_v1_a2] }
                ]
            })),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "{res}");
        assert_eq!(res["deleted_count"].as_u64(), Some(3));

        // 6. Legacy mode ({ ids, village_id }) without village_id deletes across all scoped villages concurrently
        let (st, _, res) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records/bulk-delete",
            Some(&admin_token),
            Some(json!({
                "ids": [id_v2_2, id_v3_1]
            })),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "{res}");
        assert_eq!(res["deleted_count"].as_u64(), Some(2));

        // 7. Empty batches returns 400 Bad Request
        let (st, _, _) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records/bulk-delete",
            Some(&admin_token),
            Some(json!({ "batches": [] })),
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn concurrent_health_stays_responsive_during_heavy_import_and_exports() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    use std::time::{Duration, Instant};

    with_test_app(20, |ctx| async move {
        let (admin_token, _) = login_as(&ctx.app, "admin", &admin_seed_password()).await;

        // Build a 1,500-row XLSX workbook to exercise import_preview parsing on the blocking pool.
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        let _ = ws.write_string(0, 0, "Sl.No");
        let _ = ws.write_string(0, 1, "Member Number");
        let _ = ws.write_string(0, 2, "Member Name");
        let _ = ws.write_string(0, 3, "Milk Qty");
        let _ = ws.write_string(0, 4, "In Milk");
        let _ = ws.write_string(0, 5, "Dry");
        for i in 1..=1500_u32 {
            let _ = ws.write_number(i, 0, f64::from(i));
            let _ = ws.write_string(i, 1, format!("CONC-IT-{i:04}"));
            let _ = ws.write_string(i, 2, format!("Producer Member {i}"));
            let _ = ws.write_number(i, 3, 14.5);
            let _ = ws.write_number(i, 4, 2.0);
            let _ = ws.write_number(i, 5, 1.0);
        }
        let xlsx_bytes = wb.save_to_buffer().expect("build test xlsx");
        let (mp_ct, mp_body) = build_multipart_body("file", "heavy_preview.xlsx", &xlsx_bytes);

        let done = Arc::new(AtomicBool::new(false));
        let done_flag = done.clone();
        let app_heavy = ctx.app.clone();
        let token_heavy = admin_token.clone();

        let heavy_handle = tokio::spawn(async move {
            let preview_fut = send_raw(
                &app_heavy,
                Method::POST,
                "/api/records/import/preview?village_id=thirumanagalam",
                Some(&token_heavy),
                Some(&mp_ct),
                mp_body,
            );
            let csv_fut = send_raw(
                &app_heavy,
                Method::GET,
                "/api/records/export/csv?village_id=all",
                Some(&token_heavy),
                None,
                Vec::new(),
            );
            let xlsx_fut = send_raw(
                &app_heavy,
                Method::GET,
                "/api/records/export/xlsx?village_id=all",
                Some(&token_heavy),
                None,
                Vec::new(),
            );
            let pdf_fut = send_raw(
                &app_heavy,
                Method::GET,
                "/api/records/export/pdf?village_id=all",
                Some(&token_heavy),
                None,
                Vec::new(),
            );

            let (prev_res, csv_res, xlsx_res, pdf_res) =
                tokio::join!(preview_fut, csv_fut, xlsx_fut, pdf_fut);
            done_flag.store(true, Ordering::SeqCst);
            (prev_res, csv_res, xlsx_res, pdf_res)
        });

        let mut health_ok = 0_usize;
        let mut max_health_latency = Duration::ZERO;
        while !done.load(Ordering::SeqCst) {
            let t0 = Instant::now();
            let (st, _, _) = send_json(&ctx.app, Method::GET, "/api/health", None, None).await;
            let elapsed = t0.elapsed();
            assert_eq!(st, StatusCode::OK);
            max_health_latency = max_health_latency.max(elapsed);
            health_ok += 1;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        let ((prev_st, _, prev_body), (csv_st, _, csv_body), (xlsx_st, _, xlsx_body), (pdf_st, _, pdf_body)) =
            heavy_handle.await.expect("heavy tasks joined");

        assert_eq!(prev_st, StatusCode::OK);
        let prev_json: Value = serde_json::from_slice(&prev_body).expect("preview json");
        assert_eq!(prev_json["total_rows"].as_u64(), Some(1500));

        assert_eq!(csv_st, StatusCode::OK);
        assert!(csv_body.starts_with(&[0xEF, 0xBB, 0xBF]));

        assert_eq!(xlsx_st, StatusCode::OK);
        assert!(xlsx_body.starts_with(b"PK\x03\x04"));

        assert_eq!(pdf_st, StatusCode::OK);
        assert!(pdf_body.starts_with(b"%PDF-"));

        assert!(
            health_ok >= 1,
            "expected at least one concurrent /api/health probe during heavy operations"
        );
        assert!(
            max_health_latency < Duration::from_millis(500),
            "/api/health stalled for {max_health_latency:?} on 1-worker runtime"
        );
    })
    .await;
}




