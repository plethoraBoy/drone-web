//! API Gateway: single entry point. Validates JWTs, enforces rate limits,
//! assigns correlation IDs, strips untrusted identity headers, removes
//! /api/v1 and routes to microservices. WebSocket fleet traffic connects
//! directly to telemetry-service (authenticated there with a short-lived
//! single-use ticket) — see NEXT_PUBLIC_WS_URL.

use axum::{
    body::Body,
    extract::{ConnectInfo, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::any,
    Json, Router,
};
use platform_core::{decode_token, session, Config};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tower_http::cors::{AllowOrigin, CorsLayer};

#[derive(Clone)]
struct Gw {
    cfg: Arc<Config>,
    client: reqwest::Client,
    started: Instant,
    rate: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
    redis: Option<redis::Client>,
}

const RATE_LIMIT_PER_MIN: i64 = 600;

fn upstream(env: &str, default: &str) -> String {
    std::env::var(env).unwrap_or_else(|_| default.to_string())
}

fn route_for(path: &str) -> Option<String> {
    // Order matters: specific telemetry/mission sub-paths before generic /drones.
    if path.starts_with("/drones/")
        && (path.contains("/telemetry")
            || path.contains("/positions")
            || path.contains("/sensors")
            || path.contains("/mavlink"))
    {
        return Some(upstream("TELEMETRY_URL", "http://telemetry-service:8013"));
    }
    if path.starts_with("/drones/") && path.contains("/commands") {
        return Some(upstream("MISSION_URL", "http://mission-service:8014"));
    }
    if path.starts_with("/tracking/") || path.starts_with("/ws/") {
        return Some(upstream("TELEMETRY_URL", "http://telemetry-service:8013"));
    }
    if path.starts_with("/missions")
        || path.starts_with("/commands")
        || path.starts_with("/geofences")
    {
        return Some(upstream("MISSION_URL", "http://mission-service:8014"));
    }
    if path.starts_with("/auth")
        || path.starts_with("/organizations")
        || path.starts_with("/users")
        || path.starts_with("/teams")
        || path.starts_with("/roles")
    {
        return Some(upstream("AUTH_URL", "http://auth-service:8011"));
    }
    if path.starts_with("/drones") {
        return Some(upstream("FLEET_URL", "http://fleet-service:8012"));
    }
    // ops domain
    Some(upstream("OPS_URL", "http://ops-service:8015"))
}

const PUBLIC: &[&str] = &[
    "/auth/login",
    "/auth/register",
    "/auth/refresh",
    "/auth/logout",
    "/auth/api-key",
    "/health",
];

/// Correlation IDs are echoed to clients; only accept a bounded, safe charset.
fn correlation_id(headers: &HeaderMap) -> String {
    headers
        .get("x-correlation-id")
        .and_then(|v| v.to_str().ok())
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
        .map(|s| s.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
}

impl Gw {
    /// Returns true when the request is within the per-IP budget. Uses Redis
    /// when available so limits hold across gateway instances, with an
    /// in-process fallback.
    async fn allow_request(&self, ip: &str) -> bool {
        if let Some(c) = &self.redis {
            if let Ok(mut conn) = c.get_multiplexed_async_connection().await {
                let key = format!("ratelimit:gateway:{ip}");
                let n: Result<i64, _> = redis::cmd("INCR").arg(&key).query_async(&mut conn).await;
                if let Ok(n) = n {
                    if n == 1 {
                        let _: Result<i64, _> = redis::cmd("EXPIRE")
                            .arg(&key)
                            .arg(60)
                            .query_async(&mut conn)
                            .await;
                    }
                    return n <= RATE_LIMIT_PER_MIN;
                }
            }
        }
        let mut m = self.rate.lock().unwrap();
        let e = m.entry(ip.to_string()).or_insert((0, Instant::now()));
        if e.1.elapsed() > Duration::from_secs(60) {
            *e = (0, Instant::now());
        }
        e.0 += 1;
        (e.0 as i64) <= RATE_LIMIT_PER_MIN
    }
}

fn allowed_origins() -> Vec<String> {
    std::env::var("CORS_ALLOWED_ORIGINS")
        .unwrap_or_else(|_| "http://localhost:3010,http://localhost:3000".into())
        .split(',')
        .map(|o| o.trim().trim_end_matches('/').to_string())
        .filter(|o| !o.is_empty())
        .collect()
}

/// Cookie-authenticated state changes must come from an allow-listed origin:
/// SameSite=Strict already blocks cross-site sends, this is defence in depth.
fn origin_allowed(headers: &HeaderMap) -> bool {
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|o| o.trim_end_matches('/'));
    match origin {
        Some(o) => allowed_origins().iter().any(|a| a == o),
        None => false,
    }
}

fn cors_layer() -> CorsLayer {
    let origins: Vec<HeaderValue> = allowed_origins()
        .iter()
        .filter_map(|o| o.parse().ok())
        .collect();
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ACCEPT,
            header::ORIGIN,
            header::CACHE_CONTROL,
            header::HeaderName::from_static("x-ingest-key"),
            header::HeaderName::from_static("x-correlation-id"),
            header::HeaderName::from_static("idempotency-key"),
            header::HeaderName::from_static(session::SESSION_MODE_HEADER),
        ])
        .max_age(Duration::from_secs(600))
}

async fn proxy(
    State(gw): State<Gw>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request<Body>,
) -> Response {
    let started = Instant::now();
    let full_path = req.uri().path().to_string();
    let path = full_path
        .strip_prefix("/api/v1")
        .map(|p| {
            if p.is_empty() {
                "/".to_string()
            } else {
                p.to_string()
            }
        })
        .unwrap_or(full_path);
    let query = req.uri().query().unwrap_or("").to_string();
    let method = req.method().clone();
    let correlation = correlation_id(req.headers());

    // Rate limit per real peer address; X-Forwarded-For is client-controlled
    // and is deliberately not trusted.
    let ip = peer.ip().to_string();
    if !gw.allow_request(&ip).await {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(
                serde_json::json!({"error":{"code":"rate_limited","message":"too many requests"}}),
            ),
        )
            .into_response();
    }

    let is_public = PUBLIC.contains(&path.as_str()) || path == "/health";
    // Token the gateway validated, forwarded as a bearer header because every
    // upstream service re-verifies the JWT signature itself.
    let mut upstream_token: Option<String> = None;
    // CSRF defence in depth on top of SameSite=Strict:
    // - any state change carrying a session cookie needs an allow-listed Origin;
    // - browser calls to public auth endpoints (login/register) are rejected
    //   from foreign origins too (login CSRF), while non-browser clients that
    //   send no Origin keep working.
    let has_session_cookie = session::cookie(req.headers(), session::ACCESS_COOKIE).is_some()
        || session::cookie(req.headers(), session::REFRESH_COOKIE).is_some();
    let unsafe_method = !matches!(method, Method::GET | Method::HEAD | Method::OPTIONS);
    if unsafe_method {
        let origin_present = req.headers().contains_key(header::ORIGIN);
        if (has_session_cookie || (is_public && origin_present)) && !origin_allowed(req.headers()) {
            return (StatusCode::FORBIDDEN, Json(serde_json::json!({"error":{"code":"forbidden","message":"origin not allowed for browser request"}}))).into_response();
        }
    }
    let mut user_headers: Vec<(String, String)> = vec![];
    if !is_public {
        let bearer = req
            .headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(|v| v.strip_prefix("Bearer ").unwrap_or(v).trim().to_string())
            .filter(|t| !t.is_empty());
        // Browsers authenticate with the HttpOnly access cookie; API clients
        // keep using bearer tokens.
        let token = bearer.or_else(|| session::cookie(req.headers(), session::ACCESS_COOKIE));
        // allow device ingest key for telemetry POST
        let ingest_ok = req
            .headers()
            .get("x-ingest-key")
            .map(|v| v.to_str().unwrap_or("") == gw.cfg.ingest_key)
            .unwrap_or(false);
        match token {
            Some(t) => {
                match decode_token(&gw.cfg, &t) {
                    Ok(c) if c.typ == "access" => {
                        user_headers = vec![
                            ("x-user-id".into(), c.sub),
                            ("x-organization-id".into(), c.org_id.clone()),
                            ("x-user-role".into(), c.role),
                            ("x-user-email".into(), c.email),
                        ];
                        upstream_token = Some(t);
                    }
                    _ => return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error":{"code":"unauthorized","message":"invalid or expired token"}}))).into_response(),
                }
            }
            _ if ingest_ok => {}
            _ => return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error":{"code":"unauthorized","message":"authentication required"}}))).into_response(),
        }
    }

    let base = match route_for(&path) {
        Some(b) => b,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"error":{"code":"not_found","message":"no route"}})),
            )
                .into_response()
        }
    };
    let mut url = format!("{base}{path}");
    if !query.is_empty() {
        url.push('?');
        url.push_str(&query);
    }

    let max_body: usize = std::env::var("MAX_REQUEST_BYTES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(64 * 1024 * 1024);
    let (parts, body) = req.into_parts();
    let bytes = match axum::body::to_bytes(body, max_body).await {
        Ok(b) => b,
        Err(_) => return (StatusCode::PAYLOAD_TOO_LARGE, Json(serde_json::json!({"error":{"code":"payload_too_large","message":format!("request body exceeds {max_body} bytes")}}))).into_response(),
    };
    let mut rb = gw.client.request(method.clone(), &url).body(bytes);
    for (k, v) in parts.headers.iter() {
        let name = k.as_str();
        // Hop-by-hop headers, and identity headers a client must never set.
        if matches!(
            name,
            "host"
                | "connection"
                | "keep-alive"
                | "proxy-authenticate"
                | "proxy-authorization"
                | "te"
                | "trailer"
                | "transfer-encoding"
                | "upgrade"
                | "content-length"
                | "expect"
        ) || name.starts_with("x-user-")
            || name.starts_with("x-internal")
            || name == "authorization"
            // Least privilege: only the auth service may see session cookies;
            // every other service receives the validated bearer token instead.
            || (name == "cookie" && !path.starts_with("/auth"))
        {
            continue;
        }
        if let Ok(s) = v.to_str() {
            rb = rb.header(name, s);
        }
    }
    if let Some(t) = &upstream_token {
        rb = rb.header("authorization", format!("Bearer {t}"));
    }
    for (k, v) in &user_headers {
        rb = rb.header(k, v);
    }
    rb = rb.header("x-correlation-id", &correlation);

    match rb.send().await {
        Ok(resp) => {
            let status =
                StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let mut headers = HeaderMap::new();
            for (k, v) in resp.headers() {
                if matches!(
                    k.as_str(),
                    "transfer-encoding" | "connection" | "keep-alive"
                ) {
                    continue;
                }
                // Multiple Set-Cookie headers (access + refresh) must survive.
                if k == header::SET_COOKIE {
                    headers.append(k.clone(), v.clone());
                } else {
                    headers.insert(k.clone(), v.clone());
                }
            }
            headers.insert(
                "x-correlation-id",
                correlation
                    .parse()
                    .unwrap_or_else(|_| "unknown".parse().unwrap()),
            );
            headers.insert(
                "x-gateway-ms",
                started
                    .elapsed()
                    .as_millis()
                    .to_string()
                    .parse()
                    .unwrap_or_else(|_| "0".parse().unwrap()),
            );
            let b = resp.bytes().await.unwrap_or_default();
            (status, headers, b).into_response()
        }
        Err(e) => {
            tracing::error!(error = %e, url = %url, "upstream error");
            (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"error":{"code":"bad_gateway","message": format!("upstream unavailable: {e}")}}))).into_response()
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    platform_core::init_tracing("gateway");
    let cfg = Config::from_env("gateway", 8010);
    cfg.assert_safe_for_env()?;
    let port = cfg.port;
    let redis = cfg
        .redis_url
        .as_deref()
        .and_then(|u| redis::Client::open(u).ok());
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(60))
        .build()?;
    let gw = Gw {
        cfg: Arc::new(cfg),
        client,
        started: Instant::now(),
        rate: Arc::new(Mutex::new(HashMap::new())),
        redis,
    };
    let app = Router::new()
        .route("/health", any(|State(g): State<Gw>| async move {
            Json(serde_json::json!({"status":"ok","service":"gateway","uptime_secs": g.started.elapsed().as_secs()}))
        }))
        .route("/api/v1/{*rest}", any(proxy))
        .route("/api/v1", any(proxy))
        .layer(cors_layer())
        .with_state(gw);
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}")).await?;
    tracing::info!(port, "gateway listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
