//! API Gateway: single entry point. Validates JWTs, enforces rate limits,
//! assigns correlation IDs, strips /api/v1 and routes to microservices.
//! WebSocket fleet traffic connects directly to telemetry-service (authenticated
//! there with the same JWT) — see NEXT_PUBLIC_WS_URL.

use axum::{
    body::Body,
    extract::{Request, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::any,
    Json, Router,
};
use platform_core::{decode_token, Config};
use std::{collections::HashMap, sync::{Arc, Mutex}, time::{Duration, Instant}};
use tower_http::cors::{Any, CorsLayer};

#[derive(Clone)]
struct Gw {
    cfg: Arc<Config>,
    client: reqwest::Client,
    started: Instant,
    rate: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
}

fn upstream(env: &str, default: &str) -> String {
    std::env::var(env).unwrap_or_else(|_| default.to_string())
}

fn route_for(path: &str) -> Option<String> {
    // Order matters: specific telemetry/mission sub-paths before generic /drones.
    if path.starts_with("/drones/") && (path.contains("/telemetry") || path.contains("/positions") || path.contains("/sensors") || path.contains("/mavlink")) {
        return Some(upstream("TELEMETRY_URL", "http://telemetry-service:8013"));
    }
    if path.starts_with("/drones/") && path.contains("/commands") {
        return Some(upstream("MISSION_URL", "http://mission-service:8014"));
    }
    if path.starts_with("/tracking/") {
        return Some(upstream("TELEMETRY_URL", "http://telemetry-service:8013"));
    }
    if path.starts_with("/missions") || path.starts_with("/commands") || path.starts_with("/geofences") {
        return Some(upstream("MISSION_URL", "http://mission-service:8014"));
    }
    if path.starts_with("/auth") || path.starts_with("/organizations") || path.starts_with("/users") || path.starts_with("/teams") || path.starts_with("/roles") {
        return Some(upstream("AUTH_URL", "http://auth-service:8011"));
    }
    if path.starts_with("/drones") {
        return Some(upstream("FLEET_URL", "http://fleet-service:8012"));
    }
    // ops domain
    Some(upstream("OPS_URL", "http://ops-service:8015"))
}

const PUBLIC: &[&str] = &["/auth/login", "/auth/register", "/auth/refresh", "/health"];

async fn proxy(State(gw): State<Gw>, req: Request<Body>) -> Response {
    let started = Instant::now();
    let full_path = req.uri().path().to_string();
    let path = full_path.strip_prefix("/api/v1").map(|p| if p.is_empty() { "/".to_string() } else { p.to_string() }).unwrap_or(full_path);
    let query = req.uri().query().unwrap_or("").to_string();
    let method = req.method().clone();
    let correlation = req.headers().get("x-correlation-id")
        .and_then(|v| v.to_str().ok()).map(|s| s.to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    // rate limit: 600 req / minute per IP (simple in-memory token bucket window)
    let ip = req.headers().get("x-forwarded-for").and_then(|v| v.to_str().ok())
        .unwrap_or("unknown").to_string();
    {
        let mut m = gw.rate.lock().unwrap();
        let e = m.entry(ip.clone()).or_insert((0, Instant::now()));
        if e.1.elapsed() > Duration::from_secs(60) { *e = (0, Instant::now()); }
        e.0 += 1;
        if e.0 > 600 {
            return (StatusCode::TOO_MANY_REQUESTS, Json(serde_json::json!({"error":{"code":"rate_limited","message":"too many requests"}}))).into_response();
        }
    }

    let is_public = PUBLIC.contains(&path.as_str()) || path == "/health";
    let mut user_headers: Vec<(String, String)> = vec![];
    if !is_public {
        let token = req.headers().get("authorization").and_then(|v| v.to_str().ok())
            .map(|v| v.strip_prefix("Bearer ").unwrap_or(v).trim().to_string());
        // allow device ingest key for telemetry POST
        let ingest_ok = req.headers().get("x-ingest-key").map(|v| v.to_str().unwrap_or("") == gw.cfg.ingest_key).unwrap_or(false);
        match token {
            Some(t) if !t.is_empty() => match decode_token(&gw.cfg, &t) {
                Ok(c) if c.typ == "access" => {
                    user_headers = vec![
                        ("x-user-id".into(), c.sub),
                        ("x-organization-id".into(), c.org_id.clone()),
                        ("x-user-role".into(), c.role),
                        ("x-user-email".into(), c.email),
                    ];
                }
                _ => return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error":{"code":"unauthorized","message":"invalid or expired token"}}))).into_response(),
            },
            _ if ingest_ok => {}
            _ => return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error":{"code":"unauthorized","message":"authentication required"}}))).into_response(),
        }
    }

    let base = match route_for(&path) {
        Some(b) => b,
        None => return (StatusCode::NOT_FOUND, Json(serde_json::json!({"error":{"code":"not_found","message":"no route"}}))).into_response(),
    };
    let mut url = format!("{base}{path}");
    if !query.is_empty() { url.push('?'); url.push_str(&query); }

    let (parts, body) = req.into_parts();
    let bytes = axum::body::to_bytes(body, 64 * 1024 * 1024).await.unwrap_or_default();
    let mut rb = gw.client.request(method.clone(), &url).body(bytes);
    for (k, v) in parts.headers.iter() {
        if k.as_str().eq_ignore_ascii_case("host") { continue; }
        if let Ok(s) = v.to_str() { rb = rb.header(k.as_str(), s); }
    }
    for (k, v) in &user_headers { rb = rb.header(k, v); }
    rb = rb.header("x-correlation-id", &correlation);

    match rb.send().await {
        Ok(resp) => {
            let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let mut headers = HeaderMap::new();
            for (k, v) in resp.headers() { headers.insert(k.clone(), v.clone()); }
            headers.insert("x-correlation-id", correlation.parse().unwrap_or_else(|_| "unknown".parse().unwrap()));
            headers.insert("x-gateway-ms", started.elapsed().as_millis().to_string().parse().unwrap_or_else(|_| "0".parse().unwrap()));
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
    let port = cfg.port;
    let gw = Gw { cfg: Arc::new(cfg), client: reqwest::Client::new(), started: Instant::now(), rate: Arc::new(Mutex::new(HashMap::new())) };
    let cors = CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers(Any);
    let app = Router::new()
        .route("/health", any(|State(g): State<Gw>| async move {
            Json(serde_json::json!({"status":"ok","service":"gateway","uptime_secs": g.started.elapsed().as_secs()}))
        }))
        .route("/api/v1/{*rest}", any(proxy))
        .route("/api/v1", any(proxy))
        .layer(cors)
        .with_state(gw);
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}")).await?;
    tracing::info!(port, "gateway listening");
    axum::serve(listener, app).await?;
    Ok(())
}
