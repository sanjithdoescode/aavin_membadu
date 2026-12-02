use std::{collections::BTreeMap, sync::Arc};

use axum::{extract::State, Json};
use futures_util::TryStreamExt;
use mongodb::bson::doc;
use serde::Serialize;

use crate::{
    auth::AuthUser,
    error::AppError,
    models::MemberRecordDto,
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
    let mut cursor = col.find(doc! {}).await?;
    let mut records = Vec::new();
    while let Some(doc) = cursor.try_next().await? {
        records.push(MemberRecordDto::from(doc));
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
    let mut service_adoption = Vec::with_capacity(SERVICE_COLUMNS.len());
    let mut cat_map: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();

    for svc in SERVICE_COLUMNS {
        let count = records
            .iter()
            .filter(|r| r.services.get(svc.key).is_some_and(|e| e.received))
            .count();
        total_service_allocations += count;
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

    let bucket_ranges: [(&str, f64, f64); 5] = [
        ("0–35 L", 0.0, 35.0),
        ("35–70 L", 35.0, 70.0),
        ("70–105 L", 70.0, 105.0),
        ("105–140 L", 105.0, 140.0),
        ("140+ L", 140.0, f64::INFINITY),
    ];
    let milk_distribution = bucket_ranges
        .iter()
        .map(|(label, lo, hi)| {
            let matching: Vec<&MemberRecordDto> = records
                .iter()
                .filter(|r| r.milk_quantity_liters >= *lo && r.milk_quantity_liters < *hi)
                .collect();
            let sum: f64 = matching.iter().map(|r| r.milk_quantity_liters).sum();
            DistributionBucket {
                label: (*label).to_string(),
                members: matching.len(),
                total_milk: round2(sum),
            }
        })
        .collect();

    let herd_ranges: [(&str, u32, u32); 4] = [
        ("1–2 Animals", 0, 2),
        ("3–4 Animals", 3, 4),
        ("5–6 Animals", 5, 6),
        ("7+ Animals", 7, u32::MAX),
    ];
    let herd_buckets = herd_ranges
        .iter()
        .map(|(label, lo, hi)| {
            let matching: Vec<&MemberRecordDto> = records
                .iter()
                .filter(|r| r.total_milch_animals >= *lo && r.total_milch_animals <= *hi)
                .collect();
            let count = matching.len();
            let milk_sum: f64 = matching.iter().map(|r| r.milk_quantity_liters).sum();
            let anim_sum: u64 = matching.iter().map(|r| r.total_milch_animals as u64).sum();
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

    let mut sorted_by_milk = records.clone();
    sorted_by_milk.sort_by(|a, b| {
        b.milk_quantity_liters
            .partial_cmp(&a.milk_quantity_liters)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let top_producers = sorted_by_milk
        .into_iter()
        .take(10)
        .map(|r| ProducerStat {
            id: r.id,
            sl_no: r.sl_no,
            member_number: r.member_number,
            member_name: r.member_name,
            milk_quantity_liters: r.milk_quantity_liters,
            milch_animals_in_milk: r.milch_animals_in_milk,
            milch_animals_dry: r.milch_animals_dry,
            services_count: r.services_count,
        })
        .collect();

    let mut sheet_map: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    for r in &records {
        let entry = sheet_map.entry(r.source_sheet.clone()).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += r.milk_quantity_liters;
    }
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
