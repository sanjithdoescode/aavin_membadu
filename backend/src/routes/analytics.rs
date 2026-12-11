use std::{collections::BTreeMap, sync::Arc};

use axum::{
    extract::{Query, State},
    Json,
};
use futures_util::TryStreamExt;
use mongodb::bson::doc;
use serde::{Deserialize, Serialize};

use crate::{
    auth::AuthUser,
    error::AppError,
    models::{CustomSchemeDoc, MemberRecordDto, MilkSocietyDoc},
    routes::records::{load_all_village_ids, load_custom_schemes},
    schema::SERVICE_COLUMNS,
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct AnalyticsQuery {
    pub village_id: Option<String>,
    pub society_id: Option<String>,
}

#[derive(Serialize)]
pub struct ServiceAdoptionStat {
    pub column_no: u8,
    pub key: String,
    pub label: String,
    pub tamil_label: String,
    pub category: String,
    pub is_custom: bool,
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
    pub village_id: String,
    pub society_id: String,
    pub society_name: String,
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
pub struct SocietyBreakdownStat {
    pub society_id: String,
    pub code: String,
    pub name: String,
    pub tamil_name: String,
    pub village_id: String,
    pub village_name: String,
    pub members: usize,
    pub total_milk: f64,
    pub in_milk: u64,
    pub dry: u64,
    pub services_count: usize,
}

#[derive(Serialize)]
pub struct VillageBreakdownStat {
    pub village_id: String,
    pub village_name: String,
    pub societies: usize,
    pub members: usize,
    pub total_milk: f64,
    pub in_milk: u64,
    pub dry: u64,
    pub services_count: usize,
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
    pub society_breakdown: Vec<SocietyBreakdownStat>,
    pub village_breakdown: Vec<VillageBreakdownStat>,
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
    Query(query): Query<AnalyticsQuery>,
) -> Result<Json<VillageAnalyticsResponse>, AppError> {
    let all_village_ids = load_all_village_ids(&state).await?;
    let scoped_villages =
        auth.resolve_scope_villages(query.village_id.as_deref(), &all_village_ids)?;
    let society_filter = auth.resolve_society_filter(query.society_id.as_deref())?;
    let custom_schemes: Vec<CustomSchemeDoc> = load_custom_schemes(&state)
        .await?
        .into_iter()
        .filter(|c| c.active)
        .collect();

    let mut soc_cur = state.db.milk_societies_collection().find(doc! {}).await?;
    let mut societies: Vec<MilkSocietyDoc> = Vec::new();
    while let Some(s) = soc_cur.try_next().await? {
        if scoped_villages.contains(&s.village_id) {
            if let Some(sf) = society_filter {
                if s.society_id == sf {
                    societies.push(s);
                }
            } else {
                societies.push(s);
            }
        }
    }

    let mut records = Vec::new();
    for vid in &scoped_villages {
        let col = state.db.records_collection(vid);
        let mut cursor = col.find(doc! {}).await?;
        while let Some(doc) = cursor.try_next().await? {
            let dto = MemberRecordDto::from_doc(doc, &custom_schemes);
            if let Some(sf) = society_filter {
                if dto.society_id != sf {
                    continue;
                }
            }
            records.push(dto);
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
    let mut service_adoption = Vec::with_capacity(SERVICE_COLUMNS.len() + custom_schemes.len());
    let mut cat_map: BTreeMap<String, (usize, usize)> = BTreeMap::new();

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
            key: svc.key.to_string(),
            label: svc.label.to_string(),
            tamil_label: svc.tamil_label.to_string(),
            category: svc.category.to_string(),
            is_custom: false,
            count,
            percentage: round1(percentage),
        });

        let entry = cat_map.entry(svc.category.to_string()).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += count;
    }

    for (idx, cs) in custom_schemes.iter().enumerate() {
        let count = records
            .iter()
            .filter(|r| r.services.get(&cs.key).is_some_and(|e| e.received))
            .count();
        total_service_allocations += count;
        let percentage = if total_members > 0 {
            (count as f64 / total_members as f64) * 100.0
        } else {
            0.0
        };
        service_adoption.push(ServiceAdoptionStat {
            column_no: (31 + idx) as u8,
            key: cs.key.clone(),
            label: cs.label.clone(),
            tamil_label: cs.tamil_label.clone(),
            category: cs.category.clone(),
            is_custom: true,
            count,
            percentage: round1(percentage),
        });

        let entry = cat_map.entry(cs.category.clone()).or_insert((0, 0));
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
                category: cat,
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
        ("0–2 Animals", 0, 2),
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
            village_id: r.village_id,
            society_id: r.society_id,
            society_name: r.society_name,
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

    // Society Breakdown
    let mut soc_stats: BTreeMap<String, (usize, f64, u64, u64, usize)> = BTreeMap::new();
    for r in &records {
        let e = soc_stats
            .entry(r.society_id.clone())
            .or_insert((0, 0.0, 0, 0, 0));
        e.0 += 1;
        e.1 += r.milk_quantity_liters;
        e.2 += r.milch_animals_in_milk as u64;
        e.3 += r.milch_animals_dry as u64;
        e.4 += r.services_count;
    }
    let society_breakdown: Vec<SocietyBreakdownStat> = societies
        .iter()
        .map(|s| {
            let (cnt, milk, im, dry, svcs) = soc_stats
                .get(&s.society_id)
                .copied()
                .unwrap_or((0, 0.0, 0, 0, 0));
            SocietyBreakdownStat {
                society_id: s.society_id.clone(),
                code: s.code.clone(),
                name: s.name.clone(),
                tamil_name: s.tamil_name.clone(),
                village_id: s.village_id.clone(),
                village_name: s.village_name.clone(),
                members: cnt,
                total_milk: round2(milk),
                in_milk: im,
                dry,
                services_count: svcs,
            }
        })
        .collect();

    // Village Breakdown
    let mut v_cur = state.db.villages_collection().find(doc! {}).await?;
    let mut v_names: BTreeMap<String, String> = BTreeMap::new();
    while let Some(v) = v_cur.try_next().await? {
        v_names.insert(v.id, v.name);
    }
    let village_breakdown: Vec<VillageBreakdownStat> = scoped_villages
        .iter()
        .map(|vid| {
            let v_socs: Vec<&SocietyBreakdownStat> = society_breakdown
                .iter()
                .filter(|s| &s.village_id == vid)
                .collect();
            let members: usize = v_socs.iter().map(|s| s.members).sum();
            let total_milk: f64 = v_socs.iter().map(|s| s.total_milk).sum();
            let in_milk: u64 = v_socs.iter().map(|s| s.in_milk).sum();
            let dry: u64 = v_socs.iter().map(|s| s.dry).sum();
            let services_count: usize = v_socs.iter().map(|s| s.services_count).sum();
            VillageBreakdownStat {
                village_id: vid.clone(),
                village_name: v_names.get(vid).cloned().unwrap_or_else(|| vid.clone()),
                societies: v_socs.len(),
                members,
                total_milk: round2(total_milk),
                in_milk,
                dry,
                services_count,
            }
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
        (vid, vname, auth.society_code)
    } else {
        (
            "all".to_string(),
            "Madurai Union (All Villages)".to_string(),
            "MDMPU".to_string(),
        )
    };

    Ok(Json(VillageAnalyticsResponse {
        village_id: resp_vid,
        village_name: resp_vname,
        society_code: resp_code,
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
        society_breakdown,
        village_breakdown,
    }))
}
