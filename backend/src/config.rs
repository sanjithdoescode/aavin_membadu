use std::env;

use rand_core::{OsRng, RngCore};

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub port: u16,
    pub mongodb_uri: String,
    pub mongodb_db: String,
    pub jwt_secret: String,
    pub cors_origins: Vec<String>,
    pub login_max_attempts: u32,
    pub login_window_secs: u64,
    pub max_concurrent_heavy_jobs: usize,
}

pub fn default_max_concurrent_heavy_jobs() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 8))
        .unwrap_or(4)
}

fn generate_ephemeral_secret() -> String {
    let mut bytes = [0_u8; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl AppConfig {
    pub fn from_env() -> Self {
        let port = env::var("PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8090);

        let mongodb_uri = env::var("MONGODB_URI")
            .unwrap_or_else(|_| "mongodb://127.0.0.1:27017".to_string());

        let mongodb_db = env::var("MONGODB_DB")
            .unwrap_or_else(|_| "aavin_membadu".to_string());

        let jwt_secret = match env::var("JWT_SECRET") {
            Ok(val) if !val.trim().is_empty() => val.trim().to_string(),
            _ => {
                tracing::warn!(
                    "JWT_SECRET is not set; using an ephemeral per-process secret (set JWT_SECRET in production)"
                );
                generate_ephemeral_secret()
            }
        };

        let mut cors_origins: Vec<String> = env::var("CORS_ORIGINS")
            .unwrap_or_else(|_| {
                "http://localhost:5173,http://127.0.0.1:5173,http://localhost:3090,http://127.0.0.1:3090".to_string()
            })
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        for var_name in ["VERCEL_URL", "VERCEL_BRANCH_URL", "VERCEL_PROJECT_PRODUCTION_URL"] {
            if let Ok(host) = env::var(var_name) {
                let host = host.trim();
                if !host.is_empty() {
                    let origin = if host.starts_with("http://") || host.starts_with("https://") {
                        host.to_string()
                    } else {
                        format!("https://{host}")
                    };
                    if !cors_origins.contains(&origin) {
                        cors_origins.push(origin);
                    }
                }
            }
        }

        let login_max_attempts = env::var("LOGIN_MAX_ATTEMPTS")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(5);

        let login_window_secs = env::var("LOGIN_WINDOW_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(60);

        let max_concurrent_heavy_jobs = env::var("MAX_CONCURRENT_HEAVY_JOBS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|&v| v > 0)
            .unwrap_or_else(default_max_concurrent_heavy_jobs);

        Self {
            port,
            mongodb_uri,
            mongodb_db,
            jwt_secret,
            cors_origins,
            login_max_attempts,
            login_window_secs,
            max_concurrent_heavy_jobs,
        }
    }
}
