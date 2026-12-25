use std::{collections::BTreeMap, sync::Arc};

use axum::{
    extract::{Query, State},
    Json,
};
use futures_util::{stream, StreamExt, TryStreamExt};
use mongodb::bson::{doc, Bson, Document};
use serde::{Deserialize, Serialize};

use crate::{
    auth::AuthUser,
    error::AppError,
    models::{CustomSchemeDoc, MilkSocietyDoc, VillageDoc},
    routes::records::{
        bson_f64, bson_i64, bson_u64, is_safe_dot_key, MULTI_VILLAGE_CONCURRENCY,
    },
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

/// MongoDB aggregation boolean expression matching `normalize_services_with_custom`:
/// a service is received iff `received == true` or trimmed `detail` is non-empty.
fn service_received_cond(key: &str) -> Document {
    let entry_expr = if is_safe_dot_key(key) {
        Bson::String(format!("$services.{key}"))
    } else {
        Bson::Document(doc! {
            "$getField": {
                "field": { "$literal": key },
                "input": { "$ifNull": ["$services", {}] }
            }
        })
    };
    doc! {
        "$let": {
            "vars": { "e": entry_expr },
            "in": {
                "$or": [
                    { "$eq": ["$$e.received", true] },
                    {
                        "$and": [
                            { "$eq": [{ "$type": "$$e.detail" }, "string"] },
                            { "$ne": [{ "$trim": { "input": "$$e.detail" } }, ""] }
                        ]
                    }
                ]
            }
        }
    }
}

async fn load_all_villages(state: &AppState) -> Result<Vec<VillageDoc>, AppError> {
    let mut cur = state.db.villages_collection().find(doc! {}).await?;
    let mut villages = Vec::new();
    while let Some(v) = cur.try_next().await? {
        villages.push(v);
    }
    Ok(villages)
}

async fn load_active_custom_schemes(state: &AppState) -> Result<Vec<CustomSchemeDoc>, AppError> {
    let mut cur = state
        .db
        .custom_schemes_collection()
        .find(doc! { "active": true })
        .await?;
    let mut schemes = Vec::new();
    while let Some(cs) = cur.try_next().await? {
        schemes.push(cs);
    }
    schemes.sort_by(|a, b| a.code.cmp(&b.code));
    Ok(schemes)
}

async fn load_scoped_societies(
    state: &AppState,
    auth: &AuthUser,
    requested_village: Option<&str>,
    requested_society: Option<&str>,
) -> Result<Vec<MilkSocietyDoc>, AppError> {
    let mut filter = Document::new();
    if !auth.is_admin() {
        filter.insert("village_id", &auth.village_id);
    } else if let Some(v) = requested_village
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
    {
        filter.insert("village_id", v);
    }

    if auth.is_society_user() {
        let Some(sid) = auth.society_id.as_deref() else {
            return Ok(Vec::new());
        };
        filter.insert("society_id", sid);
    } else if let Some(sf) = requested_society
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
    {
        filter.insert("society_id", sf);
    }

    let mut cur = state.db.milk_societies_collection().find(filter).await?;
    let mut societies = Vec::new();
    while let Some(s) = cur.try_next().await? {
        societies.push(s);
    }
    Ok(societies)
}

fn build_top_producers_pipeline(society_filter: Option<&str>) -> Vec<Document> {
    let mut pipeline = Vec::with_capacity(4);
    if let Some(sf) = society_filter {
        pipeline.push(doc! { "$match": { "society_id": sf } });
    }
    pipeline.push(doc! { "$sort": { "milk_quantity_liters": -1 } });
    pipeline.push(doc! { "$limit": 10 });
    pipeline.push(doc! {
        "$project": {
            "_id": 1,
            "sl_no": 1,
            "member_number": 1,
            "member_name": 1,
            "village_id": 1,
            "society_id": 1,
            "society_name": 1,
            "milk_quantity_liters": 1,
            "milch_animals_in_milk": 1,
            "milch_animals_dry": 1,
            "services_count": { "$ifNull": ["$services_count", 0] },
        }
    });
    pipeline
}

fn build_analytics_pipeline(society_filter: Option<&str>, service_keys: &[&str]) -> Vec<Document> {
    let mut pipeline = Vec::with_capacity(3);
    if let Some(sf) = society_filter {
        pipeline.push(doc! { "$match": { "society_id": sf } });
    }

    pipeline.push(doc! {
        "$addFields": {
            "_total_animals": {
                "$add": [
                    { "$ifNull": ["$milch_animals_in_milk", 0] },
                    { "$ifNull": ["$milch_animals_dry", 0] }
                ]
            },
        }
    });

    let mut adoption_group = doc! { "_id": Bson::Null };
    for (idx, key) in service_keys.iter().enumerate() {
        adoption_group.insert(
            format!("s_{idx}"),
            doc! { "$sum": { "$cond": [service_received_cond(key), 1, 0] } },
        );
    }

    pipeline.push(doc! {
        "$facet": {
            "totals": [
                {
                    "$group": {
                        "_id": Bson::Null,
                        "total_members": { "$sum": 1 },
                        "total_milk_liters": { "$sum": "$milk_quantity_liters" },
                        "max_milk_liters": { "$max": "$milk_quantity_liters" },
                        "total_in_milk": { "$sum": "$milch_animals_in_milk" },
                        "total_dry": { "$sum": "$milch_animals_dry" },
                    }
                }
            ],
            "service_adoption": [
                { "$group": adoption_group }
            ],
            "milk_distribution": [
                {
                    "$group": {
                        "_id": {
                            "$switch": {
                                "branches": [
                                    {
                                        "case": {
                                            "$and": [
                                                { "$gte": ["$milk_quantity_liters", 0.0] },
                                                { "$lt": ["$milk_quantity_liters", 35.0] }
                                            ]
                                        },
                                        "then": 0
                                    },
                                    {
                                        "case": {
                                            "$and": [
                                                { "$gte": ["$milk_quantity_liters", 35.0] },
                                                { "$lt": ["$milk_quantity_liters", 70.0] }
                                            ]
                                        },
                                        "then": 1
                                    },
                                    {
                                        "case": {
                                            "$and": [
                                                { "$gte": ["$milk_quantity_liters", 70.0] },
                                                { "$lt": ["$milk_quantity_liters", 105.0] }
                                            ]
                                        },
                                        "then": 2
                                    },
                                    {
                                        "case": {
                                            "$and": [
                                                { "$gte": ["$milk_quantity_liters", 105.0] },
                                                { "$lt": ["$milk_quantity_liters", 140.0] }
                                            ]
                                        },
                                        "then": 3
                                    },
                                    {
                                        "case": { "$gte": ["$milk_quantity_liters", 140.0] },
                                        "then": 4
                                    }
                                ],
                                "default": -1
                            }
                        },
                        "members": { "$sum": 1 },
                        "total_milk": { "$sum": "$milk_quantity_liters" },
                    }
                }
            ],
            "herd_buckets": [
                {
                    "$group": {
                        "_id": {
                            "$switch": {
                                "branches": [
                                    {
                                        "case": {
                                            "$and": [
                                                { "$gte": ["$_total_animals", 0] },
                                                { "$lte": ["$_total_animals", 2] }
                                            ]
                                        },
                                        "then": 0
                                    },
                                    {
                                        "case": {
                                            "$and": [
                                                { "$gte": ["$_total_animals", 3] },
                                                { "$lte": ["$_total_animals", 4] }
                                            ]
                                        },
                                        "then": 1
                                    },
                                    {
                                        "case": {
                                            "$and": [
                                                { "$gte": ["$_total_animals", 5] },
                                                { "$lte": ["$_total_animals", 6] }
                                            ]
                                        },
                                        "then": 2
                                    },
                                    {
                                        "case": { "$gte": ["$_total_animals", 7] },
                                        "then": 3
                                    }
                                ],
                                "default": -1
                            }
                        },
                        "members": { "$sum": 1 },
                        "milk_sum": { "$sum": "$milk_quantity_liters" },
                        "anim_sum": { "$sum": "$_total_animals" },
                    }
                }
            ],
            "source_sheets": [
                {
                    "$group": {
                        "_id": { "$ifNull": ["$source_sheet", ""] },
                        "records": { "$sum": 1 },
                        "total_milk": { "$sum": "$milk_quantity_liters" },
                    }
                }
            ],
            "society_breakdown": [
                {
                    "$group": {
                        "_id": { "$ifNull": ["$society_id", ""] },
                        "members": { "$sum": 1 },
                        "total_milk": { "$sum": "$milk_quantity_liters" },
                        "in_milk": { "$sum": "$milch_animals_in_milk" },
                        "dry": { "$sum": "$milch_animals_dry" },
                        "services_count": { "$sum": "$services_count" },
                    }
                }
            ]
        }
    });

    pipeline
}

fn bson_array_docs<'a>(doc: &'a Document, key: &str) -> Vec<&'a Document> {
    doc.get_array(key)
        .map(|arr| arr.iter().filter_map(Bson::as_document).collect())
        .unwrap_or_default()
}

pub async fn get_analytics(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<AnalyticsQuery>,
) -> Result<Json<VillageAnalyticsResponse>, AppError> {
    let (all_villages, custom_schemes, societies_raw) = tokio::try_join!(
        load_all_villages(&state),
        load_active_custom_schemes(&state),
        load_scoped_societies(
            &state,
            &auth,
            query.village_id.as_deref(),
            query.society_id.as_deref(),
        ),
    )?;

    let all_village_ids: Vec<String> = all_villages.iter().map(|v| v.id.clone()).collect();
    let scoped_villages =
        auth.resolve_scope_villages(query.village_id.as_deref(), &all_village_ids)?;
    let society_filter = auth.resolve_society_filter(query.society_id.as_deref())?;

    let v_names: BTreeMap<String, String> = all_villages
        .into_iter()
        .map(|v| (v.id, v.name))
        .collect();

    let societies: Vec<MilkSocietyDoc> = societies_raw
        .into_iter()
        .filter(|s| {
            scoped_villages.contains(&s.village_id)
                && society_filter.is_none_or(|sf| s.society_id == sf)
        })
        .collect();

    let service_keys: Vec<&str> = SERVICE_COLUMNS
        .iter()
        .map(|c| c.key)
        .chain(custom_schemes.iter().map(|c| c.key.as_str()))
        .collect();
    let base_pipeline = build_analytics_pipeline(society_filter, &service_keys);
    let top_producers_pipeline = build_top_producers_pipeline(society_filter);

    let village_results: Vec<(Option<Document>, Vec<Document>)> =
        stream::iter(scoped_villages.iter().cloned())
            .map(|vid| {
                let db = state.db.database.clone();
                let facet_pipeline = base_pipeline.clone();
                let top_pipeline = top_producers_pipeline.clone();
                async move {
                    let col = db.collection::<Document>(&format!("records_{vid}"));
                    let facet_fut = async {
                        let mut cursor = col.aggregate(facet_pipeline).await?;
                        let doc = cursor.try_next().await?;
                        Ok::<Option<Document>, AppError>(doc)
                    };
                    let top_fut = async {
                        let mut cursor = col.aggregate(top_pipeline).await?;
                        let mut docs = Vec::with_capacity(10);
                        while let Some(d) = cursor.try_next().await? {
                            docs.push(d);
                        }
                        Ok::<Vec<Document>, AppError>(docs)
                    };
                    tokio::try_join!(facet_fut, top_fut)
                }
            })
            .buffered(MULTI_VILLAGE_CONCURRENCY)
            .try_collect()
            .await?;

    let mut total_members = 0_usize;
    let mut total_milk_liters = 0.0_f64;
    let mut max_milk_liters = 0.0_f64;
    let mut total_in_milk = 0_u64;
    let mut total_dry = 0_u64;

    let mut adoption_counts = vec![0_usize; service_keys.len()];
    let mut milk_bucket_members = [0_usize; 5];
    let mut milk_bucket_sum = [0.0_f64; 5];
    let mut herd_bucket_members = [0_usize; 4];
    let mut herd_bucket_milk = [0.0_f64; 4];
    let mut herd_bucket_animals = [0_u64; 4];
    let mut producer_candidates: Vec<ProducerStat> =
        Vec::with_capacity(scoped_villages.len().saturating_mul(10));
    let mut sheet_map: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    let mut soc_stats: BTreeMap<String, (usize, f64, u64, u64, usize)> = BTreeMap::new();

    for (facet_opt, top_docs) in village_results {
        for p in &top_docs {
            let id = match p.get("_id") {
                Some(Bson::ObjectId(oid)) => oid.to_hex(),
                Some(Bson::String(s)) => s.clone(),
                _ => String::new(),
            };
            producer_candidates.push(ProducerStat {
                id,
                sl_no: bson_i64(p, "sl_no"),
                member_number: p.get_str("member_number").unwrap_or_default().to_string(),
                member_name: p.get_str("member_name").unwrap_or_default().to_string(),
                village_id: p.get_str("village_id").unwrap_or_default().to_string(),
                society_id: p.get_str("society_id").unwrap_or_default().to_string(),
                society_name: p.get_str("society_name").unwrap_or_default().to_string(),
                milk_quantity_liters: bson_f64(p, "milk_quantity_liters"),
                milch_animals_in_milk: bson_u64(p, "milch_animals_in_milk") as u32,
                milch_animals_dry: bson_u64(p, "milch_animals_dry") as u32,
                services_count: bson_u64(p, "services_count") as usize,
            });
        }

        let Some(facet_doc) = facet_opt else {
            continue;
        };

        if let Some(t) = bson_array_docs(&facet_doc, "totals").into_iter().next() {
            total_members += bson_u64(t, "total_members") as usize;
            total_milk_liters += bson_f64(t, "total_milk_liters");
            max_milk_liters = max_milk_liters.max(bson_f64(t, "max_milk_liters"));
            total_in_milk += bson_u64(t, "total_in_milk");
            total_dry += bson_u64(t, "total_dry");
        }

        if let Some(a) = bson_array_docs(&facet_doc, "service_adoption")
            .into_iter()
            .next()
        {
            for (idx, slot) in adoption_counts.iter_mut().enumerate() {
                *slot += bson_u64(a, &format!("s_{idx}")) as usize;
            }
        }

        for b in bson_array_docs(&facet_doc, "milk_distribution") {
            let idx = bson_i64(b, "_id");
            if (0..5).contains(&idx) {
                let u = idx as usize;
                milk_bucket_members[u] += bson_u64(b, "members") as usize;
                milk_bucket_sum[u] += bson_f64(b, "total_milk");
            }
        }

        for h in bson_array_docs(&facet_doc, "herd_buckets") {
            let idx = bson_i64(h, "_id");
            if (0..4).contains(&idx) {
                let u = idx as usize;
                herd_bucket_members[u] += bson_u64(h, "members") as usize;
                herd_bucket_milk[u] += bson_f64(h, "milk_sum");
                herd_bucket_animals[u] += bson_u64(h, "anim_sum");
            }
        }

        for sh in bson_array_docs(&facet_doc, "source_sheets") {
            let name = sh.get_str("_id").unwrap_or_default().to_string();
            let entry = sheet_map.entry(name).or_insert((0, 0.0));
            entry.0 += bson_u64(sh, "records") as usize;
            entry.1 += bson_f64(sh, "total_milk");
        }

        for sb in bson_array_docs(&facet_doc, "society_breakdown") {
            let sid = sb.get_str("_id").unwrap_or_default().to_string();
            let entry = soc_stats.entry(sid).or_insert((0, 0.0, 0, 0, 0));
            entry.0 += bson_u64(sb, "members") as usize;
            entry.1 += bson_f64(sb, "total_milk");
            entry.2 += bson_u64(sb, "in_milk");
            entry.3 += bson_u64(sb, "dry");
            entry.4 += bson_u64(sb, "services_count") as usize;
        }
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

    let mut total_service_allocations = 0_usize;
    let mut service_adoption = Vec::with_capacity(SERVICE_COLUMNS.len() + custom_schemes.len());
    let mut cat_map: BTreeMap<String, (usize, usize)> = BTreeMap::new();

    for (idx, svc) in SERVICE_COLUMNS.iter().enumerate() {
        let count = adoption_counts[idx];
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

    let core_len = SERVICE_COLUMNS.len();
    for (idx, cs) in custom_schemes.iter().enumerate() {
        let count = adoption_counts[core_len + idx];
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

    let bucket_labels = ["0–35 L", "35–70 L", "70–105 L", "105–140 L", "140+ L"];
    let milk_distribution = bucket_labels
        .iter()
        .enumerate()
        .map(|(idx, label)| DistributionBucket {
            label: (*label).to_string(),
            members: milk_bucket_members[idx],
            total_milk: round2(milk_bucket_sum[idx]),
        })
        .collect();

    let herd_labels = ["0–2 Animals", "3–4 Animals", "5–6 Animals", "7+ Animals"];
    let herd_buckets = herd_labels
        .iter()
        .enumerate()
        .map(|(idx, label)| {
            let count = herd_bucket_members[idx];
            HerdBucketStat {
                label: (*label).to_string(),
                members: count,
                avg_milk_liters: if count > 0 {
                    round1(herd_bucket_milk[idx] / count as f64)
                } else {
                    0.0
                },
                total_animals: herd_bucket_animals[idx],
            }
        })
        .collect();

    producer_candidates.sort_by(|a, b| {
        b.milk_quantity_liters
            .partial_cmp(&a.milk_quantity_liters)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    producer_candidates.truncate(10);
    let top_producers = producer_candidates;

    let source_sheets = sheet_map
        .into_iter()
        .map(|(sheet_name, (count, milk))| SourceSheetStat {
            sheet_name,
            records: count,
            total_milk: round2(milk),
        })
        .collect();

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analytics_pipeline_uses_persisted_services_count_and_separates_top_producers() {
        let facet_pipeline = build_analytics_pipeline(Some("soc-1"), &["cattle_feed", "kcc_loan"]);
        let facet_json = serde_json::to_string(&facet_pipeline).unwrap();
        assert!(!facet_json.contains("$objectToArray"));
        assert!(!facet_json.contains("_services_count"));
        assert!(!facet_json.contains("\"top_producers\""));
        assert!(facet_json.contains("\"$services_count\""));

        let top_unscoped = build_top_producers_pipeline(None);
        assert_eq!(top_unscoped.len(), 3);
        assert_eq!(top_unscoped[0], doc! { "$sort": { "milk_quantity_liters": -1 } });
        assert_eq!(top_unscoped[1], doc! { "$limit": 10 });
        assert!(top_unscoped[2].contains_key("$project"));

        let top_scoped = build_top_producers_pipeline(Some("soc-1"));
        assert_eq!(top_scoped.len(), 4);
        assert_eq!(top_scoped[0], doc! { "$match": { "society_id": "soc-1" } });
        assert_eq!(top_scoped[1], doc! { "$sort": { "milk_quantity_liters": -1 } });
        assert_eq!(top_scoped[2], doc! { "$limit": 10 });
        assert!(top_scoped[3].contains_key("$project"));
    }
}
