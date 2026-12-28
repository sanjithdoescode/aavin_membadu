use std::{collections::BTreeMap, hint::black_box, time::Instant};

use chrono::Utc;
use mongodb::bson::{self, doc, oid::ObjectId, Document};

use aavin_membadu_backend::{
    db::{member_number_existence_projection, record_read_projection},
    models::{MemberRecordDoc, MemberRecordDto, ServiceEntry},
    schema::SERVICE_COLUMNS,
};

fn build_profile_doc(profile: &str) -> MemberRecordDoc {
    let now = Utc::now();
    let (service_count, include_details, remarks) = match profile {
        "sparse" => (2, false, None),
        "seed" => (
            8,
            true,
            Some("Regular morning and evening milk pourer".to_string()),
        ),
        "dense" => (
            20,
            true,
            Some(
                "Active cooperative producer receiving welfare loans, feed subsidies, veterinary doorstep medicines, and training support"
                    .to_string(),
            ),
        ),
        other => panic!("unknown profile: {other}"),
    };

    let mut services = BTreeMap::new();
    for (idx, col) in SERVICE_COLUMNS.iter().take(service_count).enumerate() {
        let detail = if include_details {
            Some(format!("Scheme-{} Batch-2026 Ref-{}", idx + 1, 1000 + idx))
        } else {
            None
        };
        services.insert(
            col.key.to_string(),
            ServiceEntry {
                received: true,
                detail,
            },
        );
    }

    let mut doc = MemberRecordDoc {
        id: ObjectId::new(),
        village_id: "thirumanagalam".to_string(),
        society_id: "soc-thm-01".to_string(),
        society_name: "Thirumanagalam Milk Producers Society".to_string(),
        society_code: "MD-THM-01".to_string(),
        sl_no: 101,
        member_number: "THM-0101".to_string(),
        member_name: "Murugan Sundaram".to_string(),
        milk_quantity_liters: 24.5,
        milch_animals_in_milk: 3,
        milch_animals_dry: 1,
        services_count: 0,
        received_services: Vec::new(),
        search_tokens: Vec::new(),
        services,
        source_sheet: "Madurai_2026_Register".to_string(),
        remarks,
        created_by: "admin".to_string(),
        created_at: now,
        updated_at: now,
    };
    doc.refresh_materialized_fields();
    doc
}

fn strip_projection_fields(full_doc: &Document, projection: &Document) -> Document {
    let mut projected = full_doc.clone();
    for (key, val) in projection {
        if val.as_i32() == Some(0) {
            projected.remove(key);
        }
    }
    projected
}

#[test]
fn record_read_projection_reduces_bson_wire_size_across_profiles() {
    let proj = record_read_projection();
    for profile in ["sparse", "seed", "dense"] {
        let doc = build_profile_doc(profile);
        let full_bson_doc = bson::to_document(&doc).expect("serialize full doc");
        let projected_bson_doc = strip_projection_fields(&full_bson_doc, &proj);

        let full_bytes = bson::to_vec(&full_bson_doc).expect("full bson bytes");
        let projected_bytes = bson::to_vec(&projected_bson_doc).expect("projected bson bytes");

        let reduction_pct =
            (1.0 - (projected_bytes.len() as f64 / full_bytes.len() as f64)) * 100.0;
        assert!(
            reduction_pct >= 55.0,
            "profile={profile} expected >=55% BSON wire reduction, got {reduction_pct:.1}% ({} -> {} bytes)",
            full_bytes.len(),
            projected_bytes.len()
        );

        let decoded_full: MemberRecordDoc = bson::from_slice(&full_bytes).unwrap();
        let decoded_proj: MemberRecordDoc = bson::from_slice(&projected_bytes).unwrap();
        assert!(decoded_proj.search_tokens.is_empty());
        assert!(decoded_proj.received_services.is_empty());

        let json_full = serde_json::to_string(&MemberRecordDto::from_doc(decoded_full, &[])).unwrap();
        let json_proj = serde_json::to_string(&MemberRecordDto::from_doc(decoded_proj, &[])).unwrap();
        assert_eq!(json_proj, json_full);
    }
}

#[test]
#[ignore = "Benchmark: run with `cargo test --release --test record_projection_bench -- --ignored --nocapture`"]
fn bench_10k_record_bson_deserialization_projected_vs_unprojected() {
    const ROWS: usize = 10_000;
    let proj = record_read_projection();

    println!("\n=== 10,000-Row MemberRecordDoc BSON Deserialization Benchmark ===");
    for profile in ["sparse", "seed", "dense"] {
        let doc = build_profile_doc(profile);
        let discarded_strings = doc.search_tokens.len() + doc.received_services.len();
        let full_bson_doc = bson::to_document(&doc).expect("serialize full doc");
        let projected_bson_doc = strip_projection_fields(&full_bson_doc, &proj);

        let full_bytes = bson::to_vec(&full_bson_doc).expect("full bson bytes");
        let projected_bytes = bson::to_vec(&projected_bson_doc).expect("projected bson bytes");

        // Warmup
        for _ in 0..500 {
            let d: MemberRecordDoc = bson::from_slice(black_box(&full_bytes)).unwrap();
            black_box(MemberRecordDto::from_doc(d, &[]));
            let d2: MemberRecordDoc = bson::from_slice(black_box(&projected_bytes)).unwrap();
            black_box(MemberRecordDto::from_doc(d2, &[]));
        }

        let t0 = Instant::now();
        for _ in 0..ROWS {
            let d: MemberRecordDoc = bson::from_slice(black_box(&full_bytes)).unwrap();
            black_box(MemberRecordDto::from_doc(d, &[]));
        }
        let unprojected_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = Instant::now();
        for _ in 0..ROWS {
            let d: MemberRecordDoc = bson::from_slice(black_box(&projected_bytes)).unwrap();
            black_box(MemberRecordDto::from_doc(d, &[]));
        }
        let projected_ms = t1.elapsed().as_secs_f64() * 1000.0;

        let wire_saved_mib =
            ((full_bytes.len() - projected_bytes.len()) * ROWS) as f64 / (1024.0 * 1024.0);
        let reduction_pct =
            (1.0 - (projected_bytes.len() as f64 / full_bytes.len() as f64)) * 100.0;
        let speedup = unprojected_ms / projected_ms;
        let avoided_allocs = discarded_strings * ROWS;

        println!(
            "[BENCH] profile={profile:<6} | wire: {:>4}B -> {:>4}B (-{reduction_pct:.1}%, saved {wire_saved_mib:.2} MiB / 10k) | avoided_string_allocs={avoided_allocs} | decode+dto(10k): {unprojected_ms:.2}ms -> {projected_ms:.2}ms ({speedup:.2}x faster)",
            full_bytes.len(),
            projected_bytes.len(),
        );
        assert!(projected_ms < unprojected_ms);
    }

    // Covered existence check benchmark
    let seed_doc = build_profile_doc("seed");
    let full_seed_bytes = bson::to_vec(&seed_doc).unwrap();
    let covered_doc = doc! { "member_number": &seed_doc.member_number };
    let covered_bytes = bson::to_vec(&covered_doc).unwrap();
    assert_eq!(
        member_number_existence_projection(),
        doc! { "_id": 0, "member_number": 1 }
    );

    let t0 = Instant::now();
    for _ in 0..ROWS {
        let d: MemberRecordDoc = bson::from_slice(black_box(&full_seed_bytes)).unwrap();
        black_box(d);
    }
    let full_exist_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    for _ in 0..ROWS {
        let d: Document = bson::from_slice(black_box(&covered_bytes)).unwrap();
        black_box(d);
    }
    let covered_exist_ms = t1.elapsed().as_secs_f64() * 1000.0;
    println!(
        "[BENCH] existence_check(seed) | wire: {}B -> {}B | decode(10k): {full_exist_ms:.2}ms -> {covered_exist_ms:.2}ms ({:.2}x faster)",
        full_seed_bytes.len(),
        covered_bytes.len(),
        full_exist_ms / covered_exist_ms,
    );
    assert!(covered_exist_ms < full_exist_ms);
}
