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
    };

    let state = init_app_state_with_config(config)
        .await
        .expect("Failed to connect & seed isolated MongoDB test database (is mongod running?)");
    let app = build_router(state.clone());

    let drop_db = state.db.database.clone();
    let res = AssertUnwindSafe(f(TestCtx {
        app,
        db: state.db.clone(),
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
    let boundary = "----AavinMembaduIntegrationBoundary7f3a";
    let mut out = Vec::new();
    out.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{field_name}\"; filename=\"{filename}\"\r\nContent-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet\r\n\r\n"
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
        assert_eq!(preview["new_count"], 2);
        let rows = preview["rows"].as_array().unwrap();
        assert_eq!(rows[0]["society_id"], "thm-soc-02");
        assert_eq!(rows[0]["services"]["custom_calf_nutrition"]["received"], true);

        let (commit_st, _, commit_body) = send_json(
            &ctx.app,
            Method::POST,
            "/api/records/import/commit",
            Some(&thm_token),
            Some(json!({
                "mode": "upsert",
                "village_id": "thirumanagalam",
                "rows": preview["rows"]
            })),
        )
        .await;
        assert_eq!(commit_st, StatusCode::OK, "{commit_body}");
        assert_eq!(commit_body["inserted"], 2);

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
