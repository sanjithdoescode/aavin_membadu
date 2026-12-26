use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration as StdDuration, Instant},
};

use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts, HeaderMap},
};
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use mongodb::bson::doc;
use rand_core::OsRng;
use serde::{Deserialize, Serialize};

use crate::{
    cache::{record_auth_user_db_query, CachedAuthUser},
    error::AppError,
    models::VillageUserDoc,
    schema::validate_slug_id,
    AppState,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub username: String,
    #[serde(default = "default_claim_role")]
    pub role: String,
    pub village_id: String,
    pub village_name: String,
    pub society_code: String,
    #[serde(default)]
    pub society_id: Option<String>,
    #[serde(default)]
    pub tv: u64,
    pub exp: usize,
    pub iat: usize,
}

fn default_claim_role() -> String {
    "village_user".to_string()
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub _user_id: String,
    pub username: String,
    pub role: String,
    pub village_id: String,
    pub village_name: String,
    pub society_code: String,
    pub society_id: Option<String>,
    pub society_name: Option<String>,
}

impl AuthUser {
    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }

    pub fn is_society_user(&self) -> bool {
        self.role == "society_user"
    }

    pub fn require_admin(&self) -> Result<(), AppError> {
        if self.is_admin() {
            Ok(())
        } else {
            Err(AppError::Forbidden(
                "Administrator access is required for this operation".to_string(),
            ))
        }
    }

    pub fn resolve_target_village(
        &self,
        requested: Option<&str>,
        available_villages: &[String],
    ) -> Result<String, AppError> {
        let req = requested.map(str::trim).filter(|s| !s.is_empty());
        if !self.is_admin() {
            if let Some(v) = req
                && v != self.village_id
            {
                return Err(AppError::Forbidden(
                    "Cannot access records outside your assigned village".to_string(),
                ));
            }
            return Ok(self.village_id.clone());
        }

        match req {
            Some("all") | None => available_villages
                .first()
                .cloned()
                .ok_or_else(|| AppError::BadRequest("No villages available".to_string())),
            Some(v) => {
                if available_villages.iter().any(|x| x == v) {
                    Ok(v.to_string())
                } else {
                    Err(AppError::BadRequest(format!("Unknown village '{v}'")))
                }
            }
        }
    }

    pub fn resolve_scope_villages(
        &self,
        requested: Option<&str>,
        available_villages: &[String],
    ) -> Result<Vec<String>, AppError> {
        let req = requested.map(str::trim).filter(|s| !s.is_empty());
        if !self.is_admin() {
            if let Some(v) = req
                && v != self.village_id
            {
                return Err(AppError::Forbidden(
                    "Cannot query records outside your assigned village".to_string(),
                ));
            }
            return Ok(vec![self.village_id.clone()]);
        }

        match req {
            None | Some("all") => Ok(available_villages.to_vec()),
            Some(v) => {
                if available_villages.iter().any(|x| x == v) {
                    Ok(vec![v.to_string()])
                } else {
                    Err(AppError::BadRequest(format!("Unknown village '{v}'")))
                }
            }
        }
    }

    pub fn resolve_society_filter<'a>(&'a self, requested: Option<&'a str>) -> Result<Option<&'a str>, AppError> {
        let req = requested.map(str::trim).filter(|s| !s.is_empty() && *s != "all");
        if self.is_society_user() {
            let assigned = self
                .society_id
                .as_deref()
                .ok_or_else(|| AppError::Forbidden("Society account lacks an assigned society".to_string()))?;
            if let Some(s) = req
                && s != assigned
            {
                return Err(AppError::Forbidden(
                    "Cannot access records outside your assigned milk society".to_string(),
                ));
            }
            return Ok(Some(assigned));
        }
        Ok(req)
    }
}

#[derive(Debug, Clone)]
struct AttemptWindow {
    failures: u32,
    window_start: Instant,
}

#[derive(Debug)]
pub struct LoginRateLimiter {
    max_attempts: u32,
    window: StdDuration,
    entries: Mutex<HashMap<String, AttemptWindow>>,
}

impl LoginRateLimiter {
    pub fn new(max_attempts: u32, window_secs: u64) -> Self {
        Self {
            max_attempts: max_attempts.max(1),
            window: StdDuration::from_secs(window_secs.max(1)),
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub fn max_attempts(&self) -> u32 {
        self.max_attempts
    }

    pub fn check_allowed(&self, key: &str) -> Result<(), u64> {
        self.check_allowed_with_limit(key, self.max_attempts)
    }

    pub fn check_allowed_with_limit(&self, key: &str, max_attempts: u32) -> Result<(), u64> {
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some(entry) = guard.get(key) {
            let elapsed = now.saturating_duration_since(entry.window_start);
            if elapsed >= self.window {
                guard.remove(key);
                return Ok(());
            }
            if entry.failures >= max_attempts.max(1) {
                let remaining = (self.window - elapsed).as_secs().max(1);
                return Err(remaining);
            }
        }
        Ok(())
    }

    pub fn record_failure(&self, key: &str) {
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if guard.len() > 1024 {
            let window = self.window;
            guard.retain(|_, v| now.saturating_duration_since(v.window_start) < window);
        }
        let entry = guard.entry(key.to_string()).or_insert(AttemptWindow {
            failures: 0,
            window_start: now,
        });
        if now.saturating_duration_since(entry.window_start) >= self.window {
            entry.failures = 1;
            entry.window_start = now;
        } else {
            entry.failures = entry.failures.saturating_add(1);
        }
    }

    pub fn reset(&self, key: &str) {
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(key);
    }
}

pub fn extract_client_ip(headers: &HeaderMap) -> String {
    if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
        && let Some(first) = xff.split(',').next().map(str::trim).filter(|s| !s.is_empty())
    {
        return first.to_string();
    }
    if let Some(real_ip) = headers.get("x-real-ip").and_then(|v| v.to_str().ok()) {
        let ip = real_ip.trim();
        if !ip.is_empty() {
            return ip.to_string();
        }
    }
    "direct".to_string()
}

pub fn hash_password(password: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("Password hashing failed: {e}")))
}

pub fn verify_password(password: &str, hash: &str) -> Result<bool, AppError> {
    let parsed_hash = PasswordHash::new(hash)
        .map_err(|e| AppError::Internal(format!("Invalid stored password hash: {e}")))?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok())
}

pub async fn hash_password_async(password: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|e| AppError::Internal(format!("Password hashing task failed: {e}")))?
}

pub async fn verify_password_async(password: String, hash: String) -> Result<bool, AppError> {
    tokio::task::spawn_blocking(move || verify_password(&password, &hash))
        .await
        .map_err(|e| AppError::Internal(format!("Password verification task failed: {e}")))?
}

pub fn create_token(user: &VillageUserDoc, secret: &str) -> Result<String, AppError> {
    let now = Utc::now();
    let exp = now + Duration::days(7);

    let claims = Claims {
        sub: user.id.to_hex(),
        username: user.username.clone(),
        role: user.role.clone(),
        village_id: user.village_id.clone(),
        village_name: user.village_name.clone(),
        society_code: user.society_code.clone(),
        society_id: user.society_id.clone(),
        tv: user.token_version,
        iat: now.timestamp() as usize,
        exp: exp.timestamp() as usize,
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("JWT creation failed: {e}")))
}

pub fn decode_token(token: &str, secret: &str) -> Result<Claims, AppError> {
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .map(|data| data.claims)
    .map_err(|_| AppError::Unauthorized("Invalid or expired session token".to_string()))
}

impl FromRequestParts<Arc<AppState>> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| AppError::Unauthorized("Missing Authorization bearer token".to_string()))?;

        let claims = decode_token(token, &state.config.jwt_secret)?;

        let user = if let Some(cached) = state.cache.get_auth_user(&claims.username) {
            cached
        } else {
            record_auth_user_db_query();
            let doc = state
                .db
                .users_collection()
                .find_one(doc! { "username": &claims.username })
                .await?
                .ok_or_else(|| {
                    AppError::Unauthorized("Session user no longer exists".to_string())
                })?;
            let cached = CachedAuthUser::from(&doc);
            if cached.active {
                state.cache.set_auth_user(cached.clone());
            }
            cached
        };

        if !user.active {
            return Err(AppError::Unauthorized("Account has been deactivated".to_string()));
        }
        if user.token_version != claims.tv {
            return Err(AppError::Unauthorized(
                "Session token has been revoked; please sign in again".to_string(),
            ));
        }

        if user.village_id != "all" && !validate_slug_id(&user.village_id) {
            return Err(AppError::Unauthorized("Invalid village scope".to_string()));
        }

        Ok(AuthUser {
            _user_id: user.user_id,
            username: user.username,
            role: user.role,
            village_id: user.village_id,
            village_name: user.village_name,
            society_code: user.society_code,
            society_id: user.society_id,
            society_name: user.society_name,
        })
    }
}
