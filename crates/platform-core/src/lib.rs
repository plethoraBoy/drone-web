//! Shared building blocks for all platform services: configuration, errors,
//! JWT auth, password hashing, audit logging, pagination and the standard
//! JSON response envelope. Business logic lives in each service binary.

pub use axum::Json;
use axum::{
    extract::{FromRequestParts, Query},
    http::{request::Parts, StatusCode},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub mod adapters;
pub mod ardupilot;
pub mod mavlink;
pub mod pixhawk;
pub mod secrets;
pub mod seed;
pub mod session;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub redis_url: Option<String>,
    pub jwt_secret: String,
    pub port: u16,
    pub service_name: String,
    pub ingest_key: String,
    pub seed_demo: bool,
    pub media_dir: String,
    pub app_env: String,
    /// Key material for reversible credential encryption (see `secrets`).
    pub credential_key: Option<String>,
    /// Explicit `COOKIE_SECURE` override; default is secure unless development.
    pub cookie_secure_override: Option<bool>,
}

impl Config {
    pub fn from_env(service_name: &str, default_port: u16) -> Self {
        Self {
            database_url: std::env::var("DATABASE_URL")
                .unwrap_or_else(|_| "postgres://drone:drone@localhost:5441/drone_ops".into()),
            redis_url: std::env::var("REDIS_URL").ok(),
            jwt_secret: std::env::var("JWT_SECRET")
                .unwrap_or_else(|_| "dev-only-change-me-in-production".into()),
            port: std::env::var("PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(default_port),
            service_name: service_name.to_string(),
            ingest_key: std::env::var("INGEST_KEY").unwrap_or_else(|_| "dev-ingest-key".into()),
            seed_demo: std::env::var("SEED_DEMO")
                .map(|v| v == "true")
                .unwrap_or(false),
            media_dir: std::env::var("MEDIA_DIR").unwrap_or_else(|_| "/data/media".into()),
            app_env: std::env::var("APP_ENV").unwrap_or_else(|_| "development".into()),
            credential_key: std::env::var("CREDENTIAL_ENCRYPTION_KEY")
                .ok()
                .filter(|v| !v.trim().is_empty()),
            cookie_secure_override: std::env::var("COOKIE_SECURE").ok().and_then(|v| {
                match v.trim().to_ascii_lowercase().as_str() {
                    "true" | "1" => Some(true),
                    "false" | "0" => Some(false),
                    _ => None,
                }
            }),
        }
    }

    pub fn is_production(&self) -> bool {
        self.app_env.eq_ignore_ascii_case("production")
    }

    /// `Secure` cookie attribute: on everywhere except plain-HTTP development
    /// (override with `COOKIE_SECURE=true|false`).
    pub fn cookie_secure(&self) -> bool {
        self.cookie_secure_override
            .unwrap_or_else(|| !self.app_env.eq_ignore_ascii_case("development"))
    }

    /// Refuse to boot with development defaults when APP_ENV=production.
    pub fn assert_safe_for_env(&self) -> anyhow::Result<()> {
        if !self.is_production() {
            return Ok(());
        }
        if self.jwt_secret == "dev-only-change-me-in-production" || self.jwt_secret.len() < 32 {
            anyhow::bail!(
                "JWT_SECRET must be a random value of at least 32 characters in production"
            );
        }
        if self.ingest_key == "dev-ingest-key" || self.ingest_key.len() < 16 {
            anyhow::bail!(
                "INGEST_KEY must be a random value of at least 16 characters in production"
            );
        }
        if self.redis_url.is_none() {
            anyhow::bail!("REDIS_URL is required in production");
        }
        if self.seed_demo {
            anyhow::bail!("SEED_DEMO must be false in production");
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub pool: sqlx::PgPool,
    pub redis: Option<redis::Client>,
}

impl AppState {
    pub async fn new(cfg: Config) -> anyhow::Result<Self> {
        cfg.assert_safe_for_env()?;
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(20)
            .connect(&cfg.database_url)
            .await?;
        // Migrations are embedded at compile time. Cargo tracks existing
        // migration files but NOT newly added ones, so after adding a .sql
        // file every service must be rebuilt from a changed source tree.
        sqlx::migrate!("../../database/migrations")
            .run(&pool)
            .await?;
        let redis = match &cfg.redis_url {
            Some(u) => redis::Client::open(u.as_str()).ok(),
            None => None,
        };
        Ok(Self {
            cfg: Arc::new(cfg),
            pool,
            redis,
        })
    }

    pub async fn redis_set(&self, key: &str, value: &str, ttl_secs: u64) {
        let _ = self.redis_set_ex(key, value, ttl_secs).await;
    }

    /// SET key value EX ttl. Returns false when Redis is unavailable.
    pub async fn redis_set_ex(&self, key: &str, value: &str, ttl_secs: u64) -> bool {
        if let Some(c) = &self.redis {
            if let Ok(mut conn) = c.get_multiplexed_async_connection().await {
                use redis::AsyncCommands;
                return conn.set_ex::<_, _, ()>(key, value, ttl_secs).await.is_ok();
            }
        }
        false
    }

    /// Push a binary payload onto a Redis list (used by the MAVLink command
    /// bridge: mission-service LPUSHes frames, the vehicle bridge RPOPs them).
    pub async fn redis_lpush(&self, key: &str, payload: &[u8]) -> bool {
        if let Some(c) = &self.redis {
            if let Ok(mut conn) = c.get_multiplexed_async_connection().await {
                let res: Result<i64, _> = redis::cmd("LPUSH")
                    .arg(key)
                    .arg(payload)
                    .query_async(&mut conn)
                    .await;
                return res.is_ok();
            }
        }
        false
    }

    pub async fn redis_exists(&self, key: &str) -> bool {
        if let Some(c) = &self.redis {
            if let Ok(mut conn) = c.get_multiplexed_async_connection().await {
                let res: Result<i64, _> =
                    redis::cmd("EXISTS").arg(key).query_async(&mut conn).await;
                return res.unwrap_or(0) > 0;
            }
        }
        false
    }

    /// Read a string value from Redis (None when unset or Redis unavailable).
    pub async fn redis_get(&self, key: &str) -> Option<String> {
        if let Some(c) = &self.redis {
            if let Ok(mut conn) = c.get_multiplexed_async_connection().await {
                let res: Result<Option<String>, _> =
                    redis::cmd("GET").arg(key).query_async(&mut conn).await;
                return res.ok().flatten();
            }
        }
        None
    }

    /// Atomically read and delete a key (single-use tickets). Returns the value
    /// that was stored, if any.
    pub async fn redis_take(&self, key: &str) -> Option<String> {
        if let Some(c) = &self.redis {
            if let Ok(mut conn) = c.get_multiplexed_async_connection().await {
                let res: Result<Option<String>, _> =
                    redis::cmd("GETDEL").arg(key).query_async(&mut conn).await;
                return res.ok().flatten();
            }
        }
        None
    }

    /// Increment a counter and set its TTL on first use (rate limiting).
    /// Returns None when Redis is unavailable.
    pub async fn redis_incr(&self, key: &str, ttl_secs: u64) -> Option<i64> {
        if let Some(c) = &self.redis {
            if let Ok(mut conn) = c.get_multiplexed_async_connection().await {
                let n: Result<i64, _> = redis::cmd("INCR").arg(key).query_async(&mut conn).await;
                if let Ok(n) = n {
                    if n == 1 {
                        let _: Result<i64, _> = redis::cmd("EXPIRE")
                            .arg(key)
                            .arg(ttl_secs)
                            .query_async(&mut conn)
                            .await;
                    }
                    return Some(n);
                }
            }
        }
        None
    }

    pub async fn redis_del(&self, key: &str) -> bool {
        if let Some(c) = &self.redis {
            if let Ok(mut conn) = c.get_multiplexed_async_connection().await {
                let n: Result<i64, _> = redis::cmd("DEL").arg(key).query_async(&mut conn).await;
                return n.unwrap_or(0) > 0;
            }
        }
        false
    }
}

pub fn init_tracing(service: &str) {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_span_events(tracing_subscriber::fmt::format::FmtSpan::NONE)
        .init();
    tracing::info!(service = service, "starting");
}

// ---------------------------------------------------------------- errors
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden")]
    Forbidden,
    #[error("not found")]
    NotFound,
    #[error("validation error: {0}")]
    Validation(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("too many requests: {0}")]
    TooManyRequests(String),
    #[error("service unavailable: {0}")]
    Unavailable(String),
    #[error("{0}")]
    Internal(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            ApiError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            ApiError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            ApiError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            ApiError::Validation(_) => (StatusCode::UNPROCESSABLE_ENTITY, "validation_error"),
            ApiError::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            ApiError::TooManyRequests(_) => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            ApiError::Unavailable(_) => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
            ApiError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
        };
        let msg = self.to_string();
        if status == StatusCode::INTERNAL_SERVER_ERROR {
            tracing::error!(error = %msg, "internal error");
        }
        (
            status,
            Json(serde_json::json!({"error": {"code": code, "message": msg}})),
        )
            .into_response()
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

pub fn ok<T: Serialize>(data: T) -> Response {
    Json(serde_json::json!({"data": data})).into_response()
}
pub fn created<T: Serialize>(data: T) -> Response {
    (StatusCode::CREATED, Json(serde_json::json!({"data": data}))).into_response()
}
pub fn no_content() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

// ---------------------------------------------------------------- auth
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub email: String,
    pub org_id: String,
    pub role: String,
    pub typ: String, // access | refresh
    pub jti: String,
    pub exp: usize,
    pub iat: usize,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: uuid::Uuid,
    pub email: String,
    pub org_id: uuid::Uuid,
    pub role: String,
}

pub const ACCESS_TTL_SECS: usize = 60 * 60;
pub const REFRESH_TTL_SECS: usize = 60 * 60 * 24 * 30;

pub fn issue_access(cfg: &Config, u: &AuthUser) -> String {
    sign(cfg, u, "access", ACCESS_TTL_SECS)
}
pub fn issue_refresh(cfg: &Config, u: &AuthUser) -> String {
    sign(cfg, u, "refresh", REFRESH_TTL_SECS)
}

fn sign(cfg: &Config, u: &AuthUser, typ: &str, ttl: usize) -> String {
    let now = chrono::Utc::now().timestamp() as usize;
    let claims = Claims {
        sub: u.user_id.to_string(),
        email: u.email.clone(),
        org_id: u.org_id.to_string(),
        role: u.role.clone(),
        typ: typ.into(),
        jti: uuid::Uuid::new_v4().to_string(),
        exp: now + ttl,
        iat: now,
    };
    jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &claims,
        &jsonwebtoken::EncodingKey::from_secret(cfg.jwt_secret.as_bytes()),
    )
    .unwrap_or_default()
}

pub fn decode_token(cfg: &Config, token: &str) -> ApiResult<Claims> {
    jsonwebtoken::decode::<Claims>(
        token,
        &jsonwebtoken::DecodingKey::from_secret(cfg.jwt_secret.as_bytes()),
        &jsonwebtoken::Validation::default(),
    )
    .map(|d| d.claims)
    .map_err(|_| ApiError::Unauthorized)
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        // Identity comes only from a signature-verified bearer token. Headers
        // such as x-user-id are never trusted: a client could forge them and
        // several services are reachable without the gateway in front.
        let h = parts
            .headers
            .get("authorization")
            .ok_or(ApiError::Unauthorized)?;
        let v = h.to_str().map_err(|_| ApiError::Unauthorized)?;
        let token = v.strip_prefix("Bearer ").unwrap_or(v).trim();
        let c = decode_token(&state.cfg, token)?;
        if c.typ != "access" {
            return Err(ApiError::Unauthorized);
        }
        Ok(AuthUser {
            user_id: uuid::Uuid::parse_str(&c.sub).map_err(|_| ApiError::Unauthorized)?,
            email: c.email,
            org_id: uuid::Uuid::parse_str(&c.org_id).map_err(|_| ApiError::Unauthorized)?,
            role: c.role,
        })
    }
}

impl AuthUser {
    pub fn is_platform_admin(&self) -> bool {
        self.role == "platform_super_admin"
    }

    pub fn require_roles(&self, roles: &[&str]) -> ApiResult<()> {
        if self.is_platform_admin() || roles.contains(&self.role.as_str()) {
            Ok(())
        } else {
            Err(ApiError::Forbidden)
        }
    }
}

pub fn hash_password(pw: &str) -> ApiResult<String> {
    use argon2::password_hash::{PasswordHasher, SaltString};
    use argon2::Argon2;
    let salt = SaltString::generate(&mut argon2::password_hash::rand_core::OsRng);
    Argon2::default()
        .hash_password(pw.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| ApiError::Internal(e.to_string()))
}

pub fn verify_password(pw: &str, hash: &str) -> bool {
    use argon2::password_hash::PasswordVerifier;
    use argon2::Argon2;
    if let Ok(parsed) = argon2::password_hash::PasswordHash::new(hash) {
        Argon2::default()
            .verify_password(pw.as_bytes(), &parsed)
            .is_ok()
    } else {
        false
    }
}

pub async fn audit(
    pool: &sqlx::PgPool,
    user: Option<&AuthUser>,
    action: &str,
    entity_type: &str,
    entity_id: Option<uuid::Uuid>,
    detail: serde_json::Value,
) {
    let _ = sqlx::query(
        "INSERT INTO audit_logs (organization_id, actor_id, actor_email, action, entity_type, entity_id, detail) \
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(user.map(|u| u.org_id))
    .bind(user.map(|u| u.user_id))
    .bind(user.map(|u| u.email.clone()))
    .bind(action)
    .bind(entity_type)
    .bind(entity_id)
    .bind(detail)
    .execute(pool)
    .await;
}

#[derive(Debug, Deserialize)]
pub struct PageParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub q: Option<String>,
    pub status: Option<String>,
}

impl PageParams {
    pub fn page(&self) -> i64 {
        self.page.unwrap_or(1).max(1)
    }
    pub fn size(&self) -> i64 {
        self.page_size.unwrap_or(25).clamp(1, 200)
    }
    pub fn offset(&self) -> i64 {
        (self.page() - 1) * self.size()
    }
}

pub fn paged<T: Serialize>(items: Vec<T>, total: i64, p: &PageParams) -> Response {
    ok(serde_json::json!({
        "items": items, "total": total, "page": p.page(), "page_size": p.size()
    }))
}

pub async fn health(pool: &sqlx::PgPool) -> Response {
    let db_ok = sqlx::query("SELECT 1").execute(pool).await.is_ok();
    let status = if db_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status,
        Json(serde_json::json!({"status": if db_ok {"ok"} else {"degraded"}, "database": db_ok})),
    )
        .into_response()
}

pub type QueryParams = Query<std::collections::HashMap<String, String>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_roundtrip_and_rejection() {
        let h = hash_password("correct horse battery staple").unwrap();
        assert!(verify_password("correct horse battery staple", &h));
        assert!(!verify_password("wrong password", &h));
    }

    #[test]
    fn jwt_roundtrip_preserves_identity() {
        let cfg = Config::from_env("test", 0);
        let user = AuthUser {
            user_id: uuid::Uuid::new_v4(),
            email: "op@skyline.local".into(),
            org_id: uuid::Uuid::new_v4(),
            role: "operator".into(),
        };
        let token = issue_access(&cfg, &user);
        let claims = decode_token(&cfg, &token).unwrap();
        assert_eq!(claims.sub, user.user_id.to_string());
        assert_eq!(claims.org_id, user.org_id.to_string());
        assert_eq!(claims.role, "operator");
        assert_eq!(claims.typ, "access");
        assert!(decode_token(&cfg, "not-a-token").is_err());
    }

    #[test]
    fn pagination_windows() {
        let p = PageParams {
            page: Some(2),
            page_size: Some(25),
            q: None,
            status: None,
        };
        assert_eq!(p.offset(), 25);
        let d = PageParams {
            page: None,
            page_size: None,
            q: None,
            status: None,
        };
        assert_eq!((d.page(), d.size()), (1, 25));
    }
}
