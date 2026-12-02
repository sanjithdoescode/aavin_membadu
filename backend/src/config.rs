use std::env;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub port: u16,
    pub mongodb_uri: String,
    pub mongodb_db: String,
    pub jwt_secret: String,
    pub cors_origins: Vec<String>,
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

        let jwt_secret = env::var("JWT_SECRET")
            .unwrap_or_else(|_| "aavin-madurai-membadu-local-dev-secret-2026-change-in-prod".to_string());

        let cors_origins = env::var("CORS_ORIGINS")
            .unwrap_or_else(|_| "http://localhost:5173,http://127.0.0.1:5173,http://localhost:3090,http://127.0.0.1:3090".to_string())
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        Self {
            port,
            mongodb_uri,
            mongodb_db,
            jwt_secret,
            cors_origins,
        }
    }
}
