use std::{collections::BTreeMap, sync::Arc};

use axum::{extract::State, Json};
use futures_util::TryStreamExt;
use mongodb::bson::doc;
use serde::Serialize;

use crate::{
    auth::AuthUser,
    error::AppError,
    schema::SERVICE_COLUMNS,
    AppState,
};

#[derive(Serialize)]
pub struct ServiceAdoptionStat {
    pub column_no: u8,
    pub key: &'static str,
    pub label: &'static str,
    pub tamil_label: &'static str,
    pub category: &'static str,
    pub count: usize,
    pub percentage: f64,
}

#[derive(Serialize)]
pub struct CategoryBreakdownStat {
    pub category: String,
    pub service_count: usize,
    pub total_allocations: usize,
    pub coverage_pct: f64,
}

#[derive(Serialize)]
pub struct DistributionBucket {
    pub label: String,
    pub members: usize,
    pub total_milk: f64,
}

#[derive(Serialize)]
pub struct HerdBucketStat {
    pub label: String,
    pub members: usize,
    pub avg_milk_liters: f64,
    pub total_animals: u64,
}

#[derive(Serialize)]
pub struct ProducerStat {
    pub id: String,
    pub sl_no: i64,
    pub member_number: String,
    pub member_name: String,
    pub milk_quantity_liters: f64,
    pub milch_animals_in_milk: u32,
    pub milch_animals_dry: u32,
    pub services_count: usize,
}

#[derive(Serialize)]
pub struct SourceSheetStat {
    pub sheet_name: String,
    pub records: usize,
    pub total_milk: f64,
}

#[derive(Serialize)]
pub struct VillageAnalyticsResponse {
    pub village_id: String,
    pub village_name: String,
    pub society_code: String,
    pub total_members: usize,
    pub total_milk_liters: f64,
    pub avg_milk_liters: f64,
    pub max_milk_liters: f64,
    pub total_in_milk: u64,
    pub total_dry: u64,
    pub total_animals: u64,
    pub lactating_ratio_pct: f64,
    pub total_service_allocations: usize,
    pub avg_services_per_member: f64,
    pub service_adoption: Vec<ServiceAdoptionStat>,
    pub category_breakdown: Vec<CategoryBreakdownStat>,
    pub milk_distribution: Vec<DistributionBucket>,
    pub herd_buckets: Vec<HerdBucketStat>,
    pub top_producers: Vec<ProducerStat>,
    pub source_sheets: Vec<SourceSheetStat>,
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub async fn get_analytics(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<Json<VillageAnalyticsResponse>, AppError> {
    let col = state.db.records_collection(&auth.village_id);
    // Uses the milk_quantity_liters: -1 index so top_producers are the first 10 docs streamed.
    let mut cursor = col
        .find(doc! {})
        .sort(doc! { "milk_quantity_liters": -1 })
        .await?;

    let mut total_members = 0_usize;
    let mut total_milk_liters = 0.0_f64;
    let mut max_milk_liters = 0.0_f64;
    let mut total_in_milk = 0_u64;
    let mut total_dry = 0_u64;

    let mut service_counts = vec![0_usize; SERVICE_COLUMNS.len()];
    let mut total_service_allocations = 0_usize;

    let bucket_ranges: [(&str, f64, f64); 5] = [
        ("0–35 L", 0.0, 35.0),
        ("35–70 L", 35.0, 70.0),
        ("70–105 L", 70.0, 105.0),
        ("105–140 L", 105.0, 140.0),
        ("140+ L", 140.0, f64::INFINITY),
    ];
    let mut milk_bucket_acc = [(0_usize, 0.0_f64); 5];

    let herd_ranges: [(&str, u32, u32); 4] = [
        ("1–2 Animals", 0, 2),
        ("3–4 Animals", 3, 4),
        ("5–6 Animals", 5, 6),
        ("7+ Animals", 7, u32::MAX),
    ];
    let mut herd_bucket_acc = [(0_usize, 0.0_f64, 0_u64); 4];

    let mut top_producers = Vec::with_capacity(10);
    let mut sheet_map: BTreeMap<String, (usize, f64)> = BTreeMap::new();

    while let Some(doc) = cursor.try_next().await? {
        total_members += 1;
        let milk = doc.milk_quantity_liters;
        total_milk_liters += milk;
        if milk > max_milk_liters {
            max_milk_liters = milk;
        }
        total_in_milk += doc.milch_animals_in_milk as u64;
        total_dry += doc.milch_animals_dry as u64;

        let mut doc_services_count = 0_usize;
        for (idx, svc) in SERVICE_COLUMNS.iter().enumerate() {
            let received = doc.services.get(svc.key).is_some_and(|e| {
                e.received
                    || e.detail
                        .as_deref()
                        .is_some_and(|d| !d.trim().is_empty())
            });
            if received {
                service_counts[idx] += 1;
                doc_services_count += 1;
            }
        }
        total_service_allocations += doc_services_count;

        for (idx, (_, lo, hi)) in bucket_ranges.iter().enumerate() {
            if milk >= *lo && milk < *hi {
                milk_bucket_acc[idx].0 += 1;
                milk_bucket_acc[idx].1 += milk;
                break;
            }
        }

        let total_milch = doc.milch_animals_in_milk + doc.milch_animals_dry;
        for (idx, (_, lo, hi)) in herd_ranges.iter().enumerate() {
            if total_milch >= *lo && total_milch <= *hi {
                herd_bucket_acc[idx].0 += 1;
                herd_bucket_acc[idx].1 += milk;
                herd_bucket_acc[idx].2 += total_milch as u64;
                break;
            }
        }

        if top_producers.len() < 10 {
            top_producers.push(ProducerStat {
                id: doc.id.to_hex(),
                sl_no: doc.sl_no,
                member_number: doc.member_number,
                member_name: doc.member_name,
                milk_quantity_liters: milk,
                milch_animals_in_milk: doc.milch_animals_in_milk,
                milch_animals_dry: doc.milch_animals_dry,
                services_count: doc_services_count,
            });
        }

        let entry = sheet_map.entry(doc.source_sheet).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += milk;
    }

    let avg_milk_liters = if total_members > 0 {
        total_milk_liters / total_members as f64
    } else {
        0.0
    };
    let total_animals = total_in_milk + total_dry;
    let lactating_ratio_pct = if total_animals > 0 {
        (total_in_milk as f64 / total_animals as f64) * 100.0
    } else {
        0.0
    };

    let mut service_adoption = Vec::with_capacity(SERVICE_COLUMNS.len());
    let mut cat_map: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();
    for (idx, svc) in SERVICE_COLUMNS.iter().enumerate() {
        let count = service_counts[idx];
        let percentage = if total_members > 0 {
            (count as f64 / total_members as f64) * 100.0
        } else {
            0.0
        };
        service_adoption.push(ServiceAdoptionStat {
            column_no: svc.column_no,
            key: svc.key,
            label: svc.label,
            tamil_label: svc.tamil_label,
            category: svc.category,
            count,
            percentage: round1(percentage),
        });

        let entry = cat_map.entry(svc.category).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += count;
    }

    let category_breakdown = cat_map
        .into_iter()
        .map(|(cat, (svc_cnt, allocs))| {
            let max_possible = total_members * svc_cnt;
            let coverage_pct = if max_possible > 0 {
                (allocs as f64 / max_possible as f64) * 100.0
            } else {
                0.0
            };
            CategoryBreakdownStat {
                category: cat.to_string(),
                service_count: svc_cnt,
                total_allocations: allocs,
                coverage_pct: round1(coverage_pct),
            }
        })
        .collect();

    let milk_distribution = bucket_ranges
        .iter()
        .enumerate()
        .map(|(idx, (label, _, _))| {
            let (members, sum) = milk_bucket_acc[idx];
            DistributionBucket {
                label: (*label).to_string(),
                members,
                total_milk: round2(sum),
            }
        })
        .collect();

    let herd_buckets = herd_ranges
        .iter()
        .enumerate()
        .map(|(idx, (label, _, _))| {
            let (count, milk_sum, anim_sum) = herd_bucket_acc[idx];
            HerdBucketStat {
                label: (*label).to_string(),
                members: count,
                avg_milk_liters: if count > 0 {
                    round1(milk_sum / count as f64)
                } else {
                    0.0
                },
                total_animals: anim_sum,
            }
        })
        .collect();

    let source_sheets = sheet_map
        .into_iter()
        .map(|(sheet_name, (count, milk))| SourceSheetStat {
            sheet_name,
            records: count,
            total_milk: round2(milk),
        })
        .collect();

    let avg_services_per_member = if total_members > 0 {
        total_service_allocations as f64 / total_members as f64
    } else {
        0.0
    };

    Ok(Json(VillageAnalyticsResponse {
        village_id: auth.village_id,
        village_name: auth.village_name,
        society_code: auth.society_code,
        total_members,
        total_milk_liters: round2(total_milk_liters),
        avg_milk_liters: round1(avg_milk_liters),
        max_milk_liters: round2(max_milk_liters),
        total_in_milk,
        total_dry,
        total_animals,
        lactating_ratio_pct: round1(lactating_ratio_pct),
        total_service_allocations,
        avg_services_per_member: round1(avg_services_per_member),
        service_adoption,
        category_breakdown,
        milk_distribution,
        herd_buckets,
        top_producers,
        source_sheets,
    }))
}
