use std::{
    cell::Cell,
    collections::HashMap,
    future::Future,
    sync::RwLock,
    time::{Duration, Instant},
};

use axum::body::Bytes;

use crate::models::{
    BmcDoc, CustomSchemeDoc, DistrictDoc, MilkSocietyDoc, UnionDoc, VillageDoc, VillageUserDoc,
};

/// Default TTL for cached authenticated users (within the 15–30s guardrail).
pub const DEFAULT_AUTH_USER_TTL: Duration = Duration::from_secs(20);
/// Default TTL for cached metadata and `/api/schema` snapshots (within the 30–60s guardrail).
pub const DEFAULT_METADATA_TTL: Duration = Duration::from_secs(45);

const MAX_AUTH_USER_CACHE_ENTRIES: usize = 2048;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CacheQueryMetrics {
    pub auth_user_db_queries: usize,
    pub village_ids_db_queries: usize,
    pub villages_db_queries: usize,
    pub milk_societies_db_queries: usize,
    pub custom_schemes_db_queries: usize,
    pub bmcs_db_queries: usize,
    pub unions_db_queries: usize,
    pub districts_db_queries: usize,
    pub schema_db_queries: usize,
}

tokio::task_local! {
    static CACHE_QUERY_METRICS: Cell<CacheQueryMetrics>;
}

/// Runs an async block while counting MongoDB queries executed on cache misses for
/// auth users, village IDs, milk societies, custom schemes, and `/api/schema`.
pub async fn with_cache_query_metrics<F, Fut, T>(f: F) -> (T, CacheQueryMetrics)
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = T>,
{
    CACHE_QUERY_METRICS
        .scope(Cell::new(CacheQueryMetrics::default()), async move {
            let res = f().await;
            let metrics = CACHE_QUERY_METRICS.with(|m| m.get());
            (res, metrics)
        })
        .await
}

pub(crate) fn record_auth_user_db_query() {
    let _ = CACHE_QUERY_METRICS.try_with(|m| {
        let mut cur = m.get();
        cur.auth_user_db_queries += 1;
        m.set(cur);
    });
}

pub(crate) fn record_village_ids_db_query() {
    let _ = CACHE_QUERY_METRICS.try_with(|m| {
        let mut cur = m.get();
        cur.village_ids_db_queries += 1;
        m.set(cur);
    });
}

pub(crate) fn record_villages_db_query() {
    let _ = CACHE_QUERY_METRICS.try_with(|m| {
        let mut cur = m.get();
        cur.villages_db_queries += 1;
        m.set(cur);
    });
}

pub(crate) fn record_milk_societies_db_query() {
    let _ = CACHE_QUERY_METRICS.try_with(|m| {
        let mut cur = m.get();
        cur.milk_societies_db_queries += 1;
        m.set(cur);
    });
}

pub(crate) fn record_custom_schemes_db_query() {
    let _ = CACHE_QUERY_METRICS.try_with(|m| {
        let mut cur = m.get();
        cur.custom_schemes_db_queries += 1;
        m.set(cur);
    });
}

pub(crate) fn record_bmcs_db_query() {
    let _ = CACHE_QUERY_METRICS.try_with(|m| {
        let mut cur = m.get();
        cur.bmcs_db_queries += 1;
        m.set(cur);
    });
}

pub(crate) fn record_unions_db_query() {
    let _ = CACHE_QUERY_METRICS.try_with(|m| {
        let mut cur = m.get();
        cur.unions_db_queries += 1;
        m.set(cur);
    });
}

pub(crate) fn record_districts_db_query() {
    let _ = CACHE_QUERY_METRICS.try_with(|m| {
        let mut cur = m.get();
        cur.districts_db_queries += 1;
        m.set(cur);
    });
}

pub(crate) fn record_schema_db_queries(count: usize) {
    let _ = CACHE_QUERY_METRICS.try_with(|m| {
        let mut cur = m.get();
        cur.schema_db_queries += count;
        m.set(cur);
    });
}

#[derive(Debug, Clone)]
struct CachedEntry<T> {
    value: T,
    expires_at: Instant,
}

impl<T> CachedEntry<T> {
    fn new(value: T, ttl: Duration) -> Self {
        Self {
            value,
            expires_at: Instant::now() + ttl,
        }
    }

    fn is_fresh(&self, now: Instant) -> bool {
        now < self.expires_at
    }
}

#[derive(Debug, Clone)]
pub struct CachedAuthUser {
    pub user_id: String,
    pub username: String,
    pub role: String,
    pub village_id: String,
    pub village_name: String,
    pub society_code: String,
    pub society_id: Option<String>,
    pub society_name: Option<String>,
    pub active: bool,
    pub token_version: u64,
}

impl From<&VillageUserDoc> for CachedAuthUser {
    fn from(user: &VillageUserDoc) -> Self {
        Self {
            user_id: user.id.to_hex(),
            username: user.username.clone(),
            role: user.role.clone(),
            village_id: user.village_id.clone(),
            village_name: user.village_name.clone(),
            society_code: user.society_code.clone(),
            society_id: user.society_id.clone(),
            society_name: user.society_name.clone(),
            active: user.active,
            token_version: user.token_version,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CachedSchemaSnapshot {
    pub etag: String,
    pub body: Bytes,
}

/// Shared, short-TTL, write-invalidated in-memory cache attached to `AppState`.
/// Uses `std::sync::RwLock` so locks are never held across async MongoDB I/O calls.
pub struct AppCache {
    auth_user_ttl: Duration,
    metadata_ttl: Duration,
    auth_users: RwLock<HashMap<String, CachedEntry<CachedAuthUser>>>,
    village_ids: RwLock<Option<CachedEntry<Vec<String>>>>,
    villages: RwLock<Option<CachedEntry<Vec<VillageDoc>>>>,
    societies_by_village: RwLock<HashMap<String, CachedEntry<Vec<MilkSocietyDoc>>>>,
    custom_schemes: RwLock<Option<CachedEntry<Vec<CustomSchemeDoc>>>>,
    bmcs: RwLock<Option<CachedEntry<Vec<BmcDoc>>>>,
    unions: RwLock<Option<CachedEntry<Vec<UnionDoc>>>>,
    districts: RwLock<Option<CachedEntry<Vec<DistrictDoc>>>>,
    schema_snapshot: RwLock<Option<CachedEntry<CachedSchemaSnapshot>>>,
}

impl Default for AppCache {
    fn default() -> Self {
        Self::new()
    }
}

impl AppCache {
    pub fn new() -> Self {
        Self::with_ttls(DEFAULT_AUTH_USER_TTL, DEFAULT_METADATA_TTL)
    }

    pub fn with_ttls(auth_user_ttl: Duration, metadata_ttl: Duration) -> Self {
        Self {
            auth_user_ttl,
            metadata_ttl,
            auth_users: RwLock::new(HashMap::new()),
            village_ids: RwLock::new(None),
            villages: RwLock::new(None),
            societies_by_village: RwLock::new(HashMap::new()),
            custom_schemes: RwLock::new(None),
            bmcs: RwLock::new(None),
            unions: RwLock::new(None),
            districts: RwLock::new(None),
            schema_snapshot: RwLock::new(None),
        }
    }

    pub fn get_auth_user(&self, username: &str) -> Option<CachedAuthUser> {
        let now = Instant::now();
        let guard = self.auth_users.read().unwrap_or_else(|e| e.into_inner());
        guard
            .get(username)
            .filter(|entry| entry.is_fresh(now))
            .map(|entry| entry.value.clone())
    }

    pub fn set_auth_user(&self, user: CachedAuthUser) {
        let now = Instant::now();
        let mut guard = self.auth_users.write().unwrap_or_else(|e| e.into_inner());
        if guard.len() >= MAX_AUTH_USER_CACHE_ENTRIES {
            guard.retain(|_, entry| entry.is_fresh(now));
        }
        guard.insert(
            user.username.clone(),
            CachedEntry::new(user, self.auth_user_ttl),
        );
    }

    pub fn invalidate_auth_user(&self, username: &str) {
        let mut guard = self.auth_users.write().unwrap_or_else(|e| e.into_inner());
        guard.remove(username);
    }

    pub fn get_village_ids(&self) -> Option<Vec<String>> {
        let now = Instant::now();
        let guard = self.village_ids.read().unwrap_or_else(|e| e.into_inner());
        if let Some(ids) = guard
            .as_ref()
            .filter(|entry| entry.is_fresh(now))
            .map(|entry| entry.value.clone())
        {
            return Some(ids);
        }
        drop(guard);
        let v_guard = self.villages.read().unwrap_or_else(|e| e.into_inner());
        v_guard
            .as_ref()
            .filter(|entry| entry.is_fresh(now))
            .map(|entry| entry.value.iter().map(|v| v.id.clone()).collect())
    }

    pub fn set_village_ids(&self, ids: Vec<String>) {
        let mut guard = self.village_ids.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some(CachedEntry::new(ids, self.metadata_ttl));
    }

    pub fn get_villages(&self) -> Option<Vec<VillageDoc>> {
        let now = Instant::now();
        let guard = self.villages.read().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .filter(|entry| entry.is_fresh(now))
            .map(|entry| entry.value.clone())
    }

    pub fn set_villages(&self, villages: Vec<VillageDoc>) {
        let ids: Vec<String> = villages.iter().map(|v| v.id.clone()).collect();
        let expires_at = Instant::now() + self.metadata_ttl;
        *self.villages.write().unwrap_or_else(|e| e.into_inner()) = Some(CachedEntry {
            value: villages,
            expires_at,
        });
        *self.village_ids.write().unwrap_or_else(|e| e.into_inner()) = Some(CachedEntry {
            value: ids,
            expires_at,
        });
    }

    pub fn get_bmcs(&self) -> Option<Vec<BmcDoc>> {
        let now = Instant::now();
        let guard = self.bmcs.read().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .filter(|entry| entry.is_fresh(now))
            .map(|entry| entry.value.clone())
    }

    pub fn set_bmcs(&self, bmcs: Vec<BmcDoc>) {
        let mut guard = self.bmcs.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some(CachedEntry::new(bmcs, self.metadata_ttl));
    }

    pub fn get_unions(&self) -> Option<Vec<UnionDoc>> {
        let now = Instant::now();
        let guard = self.unions.read().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .filter(|entry| entry.is_fresh(now))
            .map(|entry| entry.value.clone())
    }

    pub fn set_unions(&self, unions: Vec<UnionDoc>) {
        let mut guard = self.unions.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some(CachedEntry::new(unions, self.metadata_ttl));
    }

    pub fn get_districts(&self) -> Option<Vec<DistrictDoc>> {
        let now = Instant::now();
        let guard = self.districts.read().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .filter(|entry| entry.is_fresh(now))
            .map(|entry| entry.value.clone())
    }

    pub fn set_districts(&self, districts: Vec<DistrictDoc>) {
        let mut guard = self.districts.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some(CachedEntry::new(districts, self.metadata_ttl));
    }

    pub fn get_custom_schemes(&self) -> Option<Vec<CustomSchemeDoc>> {
        let now = Instant::now();
        let guard = self.custom_schemes.read().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .filter(|entry| entry.is_fresh(now))
            .map(|entry| entry.value.clone())
    }

    pub fn set_custom_schemes(&self, schemes: Vec<CustomSchemeDoc>) {
        let mut guard = self.custom_schemes.write().unwrap_or_else(|e| e.into_inner());
        *guard = Some(CachedEntry::new(schemes, self.metadata_ttl));
    }

    /// Returns cached milk societies for all fresh villages in `village_ids`, along with
    /// the list of village IDs that were missing or expired and must be fetched from MongoDB.
    pub fn get_societies_for_villages(
        &self,
        village_ids: &[String],
    ) -> (Vec<MilkSocietyDoc>, Vec<String>) {
        let now = Instant::now();
        let guard = self
            .societies_by_village
            .read()
            .unwrap_or_else(|e| e.into_inner());
        let mut cached = Vec::new();
        let mut missing = Vec::new();
        for vid in village_ids {
            if let Some(entry) = guard.get(vid).filter(|e| e.is_fresh(now)) {
                cached.extend(entry.value.iter().cloned());
            } else {
                missing.push(vid.clone());
            }
        }
        (cached, missing)
    }

    pub fn set_societies_for_villages(&self, grouped: HashMap<String, Vec<MilkSocietyDoc>>) {
        let mut guard = self
            .societies_by_village
            .write()
            .unwrap_or_else(|e| e.into_inner());
        for (vid, societies) in grouped {
            guard.insert(vid, CachedEntry::new(societies, self.metadata_ttl));
        }
    }

    pub fn get_schema(&self) -> Option<CachedSchemaSnapshot> {
        let now = Instant::now();
        let guard = self
            .schema_snapshot
            .read()
            .unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .filter(|entry| entry.is_fresh(now))
            .map(|entry| entry.value.clone())
    }

    pub fn set_schema(&self, snapshot: CachedSchemaSnapshot) {
        let mut guard = self
            .schema_snapshot
            .write()
            .unwrap_or_else(|e| e.into_inner());
        *guard = Some(CachedEntry::new(snapshot, self.metadata_ttl));
    }

    /// Invalidates all metadata caches (villages, village IDs, milk societies, custom schemes,
    /// BMCs, unions, districts) and the cached `/api/schema` snapshot.
    pub fn invalidate_metadata_and_schema(&self) {
        *self.village_ids.write().unwrap_or_else(|e| e.into_inner()) = None;
        *self.villages.write().unwrap_or_else(|e| e.into_inner()) = None;
        self.societies_by_village
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        *self
            .custom_schemes
            .write()
            .unwrap_or_else(|e| e.into_inner()) = None;
        *self.bmcs.write().unwrap_or_else(|e| e.into_inner()) = None;
        *self.unions.write().unwrap_or_else(|e| e.into_inner()) = None;
        *self.districts.write().unwrap_or_else(|e| e.into_inner()) = None;
        *self
            .schema_snapshot
            .write()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Clears every cached entry (auth users, metadata, and schema).
    pub fn invalidate_all(&self) {
        self.auth_users
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.invalidate_metadata_and_schema();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_auth_user(username: &str) -> CachedAuthUser {
        CachedAuthUser {
            user_id: "507f1f77bcf86cd799439011".to_string(),
            username: username.to_string(),
            role: "village_user".to_string(),
            village_id: "melur".to_string(),
            village_name: "Melur".to_string(),
            society_code: "MD-01".to_string(),
            society_id: None,
            society_name: None,
            active: true,
            token_version: 1,
        }
    }

    #[test]
    fn test_auth_user_cache_hit_invalidation_and_ttl_expiry() {
        let cache = AppCache::with_ttls(Duration::from_millis(25), Duration::from_millis(25));
        assert!(cache.get_auth_user("melur").is_none());

        cache.set_auth_user(sample_auth_user("melur"));
        assert_eq!(cache.get_auth_user("melur").unwrap().token_version, 1);

        cache.invalidate_auth_user("melur");
        assert!(cache.get_auth_user("melur").is_none());

        cache.set_auth_user(sample_auth_user("melur"));
        assert!(cache.get_auth_user("melur").is_some());
        std::thread::sleep(Duration::from_millis(40));
        assert!(
            cache.get_auth_user("melur").is_none(),
            "cached auth user must expire after TTL"
        );
    }

    #[test]
    fn test_metadata_and_schema_cache_invalidation_and_ttl_expiry() {
        let cache = AppCache::with_ttls(Duration::from_millis(25), Duration::from_millis(25));
        cache.set_village_ids(vec!["melur".to_string()]);
        cache.set_schema(CachedSchemaSnapshot {
            etag: "\"schema-0000000000000001\"".to_string(),
            body: Bytes::from_static(b"{}"),
        });
        let mut grouped = HashMap::new();
        grouped.insert("melur".to_string(), Vec::new());
        cache.set_societies_for_villages(grouped);

        assert_eq!(cache.get_village_ids().unwrap(), vec!["melur".to_string()]);
        assert!(cache.get_schema().is_some());
        let (_, missing) = cache.get_societies_for_villages(&["melur".to_string()]);
        assert!(missing.is_empty());

        cache.invalidate_metadata_and_schema();
        assert!(cache.get_village_ids().is_none());
        assert!(cache.get_schema().is_none());
        let (_, missing_after_inv) = cache.get_societies_for_villages(&["melur".to_string()]);
        assert_eq!(missing_after_inv, vec!["melur".to_string()]);

        cache.set_schema(CachedSchemaSnapshot {
            etag: "\"schema-0000000000000002\"".to_string(),
            body: Bytes::from_static(b"{}"),
        });
        std::thread::sleep(Duration::from_millis(40));
        assert!(
            cache.get_schema().is_none(),
            "cached schema snapshot must expire after TTL"
        );
    }

    #[test]
    fn test_org_metadata_slots_hit_invalidation_and_ttl_expiry() {
        use chrono::Utc;
        use mongodb::bson::oid::ObjectId;

        let now = Utc::now();
        let sample_village = VillageDoc {
            id_oid: ObjectId::new(),
            id: "melur".to_string(),
            name: "Melur".to_string(),
            tamil_name: "மேலூர்".to_string(),
            society_code: "MD-MLR-02".to_string(),
            district: "Madurai".to_string(),
            district_code: "MDU".to_string(),
            union_code: "MDMPU".to_string(),
            bmc_code: "BMC-MLR".to_string(),
            default_username: "melur".to_string(),
            created_at: now,
            updated_at: now,
        };
        let sample_bmc = BmcDoc {
            id: ObjectId::new(),
            code: "BMC-MLR".to_string(),
            name: "Melur BMC".to_string(),
            district_code: "MDU".to_string(),
            union_code: "MDMPU".to_string(),
            created_by: "admin".to_string(),
            created_at: now,
            updated_at: now,
        };
        let sample_union = UnionDoc {
            id: ObjectId::new(),
            code: "MDMPU".to_string(),
            name: "Madurai Union".to_string(),
            district_codes: vec!["MDU".to_string()],
            created_by: "admin".to_string(),
            created_at: now,
            updated_at: now,
        };
        let sample_district = DistrictDoc {
            id: ObjectId::new(),
            code: "MDU".to_string(),
            name: "Madurai".to_string(),
            tamil_name: "மதுரை".to_string(),
            created_by: "admin".to_string(),
            created_at: now,
            updated_at: now,
        };

        let cache = AppCache::with_ttls(Duration::from_millis(25), Duration::from_millis(25));
        assert!(cache.get_villages().is_none());
        assert!(cache.get_village_ids().is_none());
        assert!(cache.get_bmcs().is_none());
        assert!(cache.get_unions().is_none());
        assert!(cache.get_districts().is_none());

        // Setting villages populates both full villages and village_ids
        cache.set_villages(vec![sample_village.clone()]);
        cache.set_bmcs(vec![sample_bmc.clone()]);
        cache.set_unions(vec![sample_union.clone()]);
        cache.set_districts(vec![sample_district.clone()]);

        assert_eq!(cache.get_villages().unwrap().len(), 1);
        assert_eq!(cache.get_villages().unwrap()[0].id, "melur");
        assert_eq!(cache.get_village_ids().unwrap(), vec!["melur".to_string()]);
        assert_eq!(cache.get_bmcs().unwrap()[0].code, "BMC-MLR");
        assert_eq!(cache.get_unions().unwrap()[0].code, "MDMPU");
        assert_eq!(cache.get_districts().unwrap()[0].code, "MDU");

        // Invalidation clears all four new slots plus village_ids
        cache.invalidate_metadata_and_schema();
        assert!(cache.get_villages().is_none());
        assert!(cache.get_village_ids().is_none());
        assert!(cache.get_bmcs().is_none());
        assert!(cache.get_unions().is_none());
        assert!(cache.get_districts().is_none());

        // TTL expiry clears all four new slots plus village_ids
        cache.set_villages(vec![sample_village]);
        cache.set_bmcs(vec![sample_bmc]);
        cache.set_unions(vec![sample_union]);
        cache.set_districts(vec![sample_district]);
        std::thread::sleep(Duration::from_millis(40));
        assert!(
            cache.get_villages().is_none(),
            "cached villages must expire after TTL"
        );
        assert!(
            cache.get_village_ids().is_none(),
            "cached village_ids must expire after TTL"
        );
        assert!(
            cache.get_bmcs().is_none(),
            "cached bmcs must expire after TTL"
        );
        assert!(
            cache.get_unions().is_none(),
            "cached unions must expire after TTL"
        );
        assert!(
            cache.get_districts().is_none(),
            "cached districts must expire after TTL"
        );
    }
}
