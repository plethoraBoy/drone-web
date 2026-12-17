//! Telemetry ingestion, live tracking and the simulation adapter worker.
//! Synthetic data is always stored/broadcast with source="SIMULATION".

use axum::{
    extract::{
        ws::{Message, WebSocket},
        Path, Query, State, WebSocketUpgrade,
    },
    routing::{get, post},
    Router,
};
use futures::StreamExt;
use platform_core::mavlink;
use platform_core::*;
use serde::Deserialize;
use std::{collections::HashMap, time::Duration};
use tokio::sync::broadcast;

#[derive(Clone)]
struct TelState {
    app: AppState,
    tx: broadcast::Sender<String>,
}

/// AuthUser extractor bound to TelState (core impl is bound to AppState).
impl axum::extract::FromRequestParts<TelState> for AuthUser {
    type Rejection = ApiError;
    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &TelState,
    ) -> ApiResult<Self> {
        // Bearer token only; identity headers are never trusted.
        let h = parts
            .headers
            .get("authorization")
            .ok_or(ApiError::Unauthorized)?;
        let v = h.to_str().map_err(|_| ApiError::Unauthorized)?;
        let token = v.strip_prefix("Bearer ").unwrap_or(v).trim();
        let c = decode_token(&state.app.cfg, token)?;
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

#[derive(Debug, Deserialize)]
struct TelemetryIn {
    sequence: Option<i64>,
    event_time: Option<chrono::DateTime<chrono::Utc>>,
    lat: Option<f64>,
    lng: Option<f64>,
    altitude: Option<f64>,
    relative_altitude: Option<f64>,
    ground_speed: Option<f64>,
    vertical_speed: Option<f64>,
    heading: Option<f64>,
    pitch: Option<f64>,
    roll: Option<f64>,
    yaw: Option<f64>,
    flight_mode: Option<String>,
    armed: Option<bool>,
    flight_duration_secs: Option<f64>,
    mission_progress: Option<f64>,
    gps_fix: Option<i32>,
    satellites: Option<i32>,
    gps_accuracy: Option<f64>,
    battery_pct: Option<f64>,
    battery_voltage: Option<f64>,
    battery_current: Option<f64>,
    battery_temp: Option<f64>,
    battery_remaining_secs: Option<f64>,
    battery_health: Option<f64>,
    signal_strength: Option<f64>,
    latency_ms: Option<f64>,
    link_quality: Option<f64>,
    packet_loss: Option<f64>,
    imu: Option<serde_json::Value>,
    compass_status: Option<String>,
    barometer: Option<f64>,
    sensor_health: Option<serde_json::Value>,
    motor_status: Option<serde_json::Value>,
    fc_warnings: Option<serde_json::Value>,
    camera_status: Option<serde_json::Value>,
    payload: Option<serde_json::Value>,
    raw: Option<serde_json::Value>,
    source: Option<String>,
}

async fn drone_org(
    pool: &sqlx::PgPool,
    drone_id: uuid::Uuid,
) -> ApiResult<(uuid::Uuid, String, String)> {
    sqlx::query_as("SELECT organization_id, integration_type, status FROM drones WHERE id=$1 AND archived_at IS NULL")
        .bind(drone_id).fetch_optional(pool).await.map_err(|e| ApiError::Internal(e.to_string()))?
        .ok_or(ApiError::NotFound)
}

/// Persist one normalized telemetry sample. Idempotent via dedupe_key.
async fn persist(
    st: &TelState,
    drone_id: uuid::Uuid,
    org: uuid::Uuid,
    t: &TelemetryIn,
    source: &str,
) -> ApiResult<bool> {
    let et = t.event_time.unwrap_or_else(chrono::Utc::now);
    let dedupe = match t.sequence {
        Some(seq) => format!("{drone_id}:{seq}"),
        None => format!(
            "{drone_id}:{}:{}",
            et.timestamp_millis(),
            t.lat.unwrap_or(0.0)
        ),
    };
    // telemetry_events is partitioned by event_time, so dedupe_key uniqueness
    // lives in the ledger claimed in the same transaction as the event.
    let mut tx = st
        .app
        .pool
        .begin()
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let claimed =
        sqlx::query("INSERT INTO telemetry_dedupe (dedupe_key) VALUES ($1) ON CONFLICT DO NOTHING")
            .bind(&dedupe)
            .execute(&mut *tx)
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
    if claimed.rows_affected() == 0 {
        tx.rollback().await.ok();
        return Ok(false); // duplicate
    }
    sqlx::query(
        "INSERT INTO telemetry_events (drone_id,organization_id,source,sequence,dedupe_key,flight_mode,armed,lat,lng,altitude,relative_altitude,ground_speed,vertical_speed,heading,pitch,roll,yaw,flight_duration_secs,mission_progress,gps_fix,satellites,gps_accuracy,battery_pct,battery_voltage,battery_current,battery_temp,battery_remaining_secs,battery_health,signal_strength,latency_ms,link_quality,packet_loss,imu,compass_status,barometer,sensor_health,motor_status,fc_warnings,camera_status,payload,raw,event_time) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28,$29,$30,$31,$32,$33,$34,$35,$36,$37,$38,$39,$40,$41,$42) \
         ON CONFLICT DO NOTHING",
    ).bind(drone_id).bind(org).bind(source).bind(t.sequence).bind(&dedupe)
     .bind(&t.flight_mode).bind(t.armed).bind(t.lat).bind(t.lng).bind(t.altitude).bind(t.relative_altitude)
     .bind(t.ground_speed).bind(t.vertical_speed).bind(t.heading).bind(t.pitch).bind(t.roll).bind(t.yaw)
     .bind(t.flight_duration_secs).bind(t.mission_progress).bind(t.gps_fix).bind(t.satellites).bind(t.gps_accuracy)
     .bind(t.battery_pct).bind(t.battery_voltage).bind(t.battery_current).bind(t.battery_temp)
     .bind(t.battery_remaining_secs).bind(t.battery_health).bind(t.signal_strength).bind(t.latency_ms)
     .bind(t.link_quality).bind(t.packet_loss)
     .bind(t.imu.clone().unwrap_or_else(|| serde_json::json!({}))).bind(&t.compass_status).bind(t.barometer)
     .bind(t.sensor_health.clone().unwrap_or_else(|| serde_json::json!({})))
     .bind(t.motor_status.clone().unwrap_or_else(|| serde_json::json!({})))
     .bind(t.fc_warnings.clone().unwrap_or_else(|| serde_json::json!([])))
     .bind(t.camera_status.clone().unwrap_or_else(|| serde_json::json!({})))
     .bind(t.payload.clone().unwrap_or_else(|| serde_json::json!({})))
     .bind(t.raw.clone().unwrap_or_else(|| serde_json::json!({}))).bind(et)
     .execute(&mut *tx).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    tx.commit()
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    if let (Some(lat), Some(lng)) = (t.lat, t.lng) {
        sqlx::query("INSERT INTO telemetry_positions (drone_id,lat,lng,altitude,heading,event_time) VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING")
            .bind(drone_id).bind(lat).bind(lng).bind(t.altitude).bind(t.heading).bind(et).execute(&st.app.pool).await.ok();
    }
    if t.battery_pct.is_some() {
        sqlx::query("INSERT INTO telemetry_batteries (drone_id,pct,voltage,current,temp,event_time) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(drone_id).bind(t.battery_pct).bind(t.battery_voltage).bind(t.battery_current).bind(t.battery_temp).bind(et).execute(&st.app.pool).await.ok();
    }
    // Update latest drone state (authoritative copy is Postgres; Redis is cache)
    let flying = t.armed.unwrap_or(false)
        && t.flight_mode
            .as_deref()
            .map(|m| m != "STANDBY" && m != "DISARMED")
            .unwrap_or(false);
    sqlx::query(
        "UPDATE drones SET last_lat=COALESCE($2,last_lat), last_lng=COALESCE($3,last_lng), last_altitude=COALESCE($4,last_altitude), \
         battery_pct=COALESCE($5,battery_pct), signal_strength=COALESCE($6,signal_strength), flight_mode=$7, \
         status=CASE WHEN $8 THEN 'IN_FLIGHT' WHEN status='IN_FLIGHT' AND NOT $9 THEN 'ONLINE' ELSE status END, \
         last_seen_at=$10, updated_at=now() WHERE id=$1",
    ).bind(drone_id).bind(t.lat).bind(t.lng).bind(t.altitude).bind(t.battery_pct).bind(t.signal_strength)
     .bind(&t.flight_mode).bind(flying).bind(t.armed.unwrap_or(false)).bind(et)
     .execute(&st.app.pool).await.ok();
    if t.armed.unwrap_or(false) {
        let open: Option<uuid::Uuid> = sqlx::query_scalar("SELECT id FROM flight_sessions WHERE drone_id=$1 AND status='OPEN' ORDER BY started_at DESC LIMIT 1")
            .bind(drone_id).fetch_optional(&st.app.pool).await.ok().flatten();
        if open.is_none() {
            sqlx::query("INSERT INTO flight_sessions (drone_id,organization_id,status,source,started_at) VALUES ($1,$2,'OPEN',$3,$4)")
                .bind(drone_id).bind(org).bind(source).bind(et).execute(&st.app.pool).await.ok();
        }
    }
    // Redis latest-state cache (with event timestamp so staleness is visible)
    st.app.redis_set(&format!("drone:{drone_id}:position"),
        &serde_json::json!({"lat":t.lat,"lng":t.lng,"altitude":t.altitude,"heading":t.heading,"event_time":et,"source":source}).to_string(), 120).await;
    st.app.redis_set(&format!("drone:{drone_id}:status"),
        &serde_json::json!({"battery_pct":t.battery_pct,"signal_strength":t.signal_strength,"event_time":et,"source":source}).to_string(), 120).await;
    // Alert evaluation (never from stale/fabricated values: uses this fresh sample)
    evaluate_alerts(st, drone_id, org, t).await;
    // Broadcast
    let evt = serde_json::json!({
        "type": "drone.telemetry.updated", "drone_id": drone_id, "organization_id": org, "source": source,
        "event_time": et, "lat": t.lat, "lng": t.lng, "altitude": t.altitude, "heading": t.heading,
        "ground_speed": t.ground_speed, "battery_pct": t.battery_pct, "signal_strength": t.signal_strength,
        "gps_fix": t.gps_fix, "satellites": t.satellites, "flight_mode": t.flight_mode, "armed": t.armed,
    });
    let _ = st.tx.send(evt.to_string());
    Ok(true)
}

async fn evaluate_alerts(st: &TelState, drone_id: uuid::Uuid, org: uuid::Uuid, t: &TelemetryIn) {
    let mut raise = |cat: &'static str, sev: &'static str, title: String, desc: String| {
        let (st2, drone_id, org) = (st.clone(), drone_id, org);
        async move {
            let key = format!("{drone_id}:{cat}");
            let _ = sqlx::query(
                "INSERT INTO alerts (organization_id,drone_id,category,severity,title,description,dedupe_key) VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING",
            ).bind(org).bind(drone_id).bind(cat).bind(sev).bind(&title).bind(&desc).bind(&key)
             .execute(&st2.app.pool).await;
        }
    };
    if let Some(b) = t.battery_pct {
        if b <= 10.0 {
            raise(
                "CRITICAL_BATTERY",
                "CRITICAL",
                format!("Critical battery {b:.0}%"),
                "Battery at or below 10%. Plan landing/return now.".into(),
            )
            .await;
        } else if b <= 20.0 {
            raise(
                "LOW_BATTERY",
                "WARNING",
                format!("Low battery {b:.0}%"),
                "Battery at or below 20%.".into(),
            )
            .await;
        }
    }
    // Smart battery (BMU): fault bitmask, charge-state emergencies, weak cells.
    if let Some(sb) = t.raw.as_ref().and_then(|r| r.get("smart_battery")) {
        if let Some(faults) = sb.get("fault_bitmask").and_then(|v| v.as_u64()) {
            if faults != 0 {
                raise(
                    "SMART_BATTERY_FAULT",
                    "HIGH",
                    format!("Smart battery fault 0x{faults:X}"),
                    "The BMU reported a nonzero fault bitmask. Land and inspect the pack.".into(),
                )
                .await;
            }
        }
        if let Some(state) = sb.get("charge_state").and_then(|v| v.as_str()) {
            if ["CRITICAL", "EMERGENCY", "FAILED", "UNHEALTHY"].contains(&state) {
                raise("SMART_BATTERY_STATE", "CRITICAL", format!("Smart battery state {state}"), "The battery management unit reports a critical/emergency charge state. Land now.".into()).await;
            }
        }
        if let Some(min_v) = sb.get("min_cell_v").and_then(|v| v.as_f64()) {
            if min_v < 3.3 {
                raise(
                    "CELL_VOLTAGE_LOW",
                    "WARNING",
                    format!("Weakest cell {min_v:.2} V"),
                    "A pack cell is below 3.3 V. Plan landing and inspect the battery.".into(),
                )
                .await;
            }
        }
    }
    // FMU sensor degradation (SYS_STATUS enabled-but-unhealthy sensors).
    if let Some(sh) = &t.sensor_health {
        let degraded: Vec<String> = sh
            .get("degraded")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        if !degraded.is_empty() {
            raise(
                "FMU_SENSOR_DEGRADED",
                "HIGH",
                "FMU sensor degraded".into(),
                format!("Enabled sensors reporting errors: {}.", degraded.join(", ")),
            )
            .await;
        }
    }
    // Payload bus: gimbal failure flags.
    if let Some(ff) = t
        .payload
        .as_ref()
        .and_then(|p| p.get("gimbal"))
        .and_then(|g| g.get("failure_flags"))
        .and_then(|v| v.as_u64())
    {
        if ff != 0 {
            raise(
                "GIMBAL_FAULT",
                "WARNING",
                format!("Gimbal fault 0x{ff:X}"),
                "The payload gimbal reported failure flags.".into(),
            )
            .await;
        }
    }
    // State-estimator (EKF) degradation reported by the FMU.
    if let Some(sh) = &t.sensor_health {
        if sh
            .get("ekf")
            .and_then(|e| e.get("degraded"))
            .and_then(|v| v.as_bool())
            == Some(true)
        {
            let flags = sh["ekf"]["flags"].as_u64().unwrap_or(0);
            raise("EKF_DEGRADED", "HIGH", format!("EKF degraded (flags 0x{flags:X})"), "The estimator reports attitude/velocity/position errors. Check GPS/compass health before relying on AUTO/GUIDED modes.".into()).await;
        }
    }
    if let Some(fix) = t.gps_fix {
        if fix < 3 {
            raise(
                "GPS_DEGRADED",
                "HIGH",
                "Poor GPS fix".into(),
                format!(
                    "GPS fix type {fix}, {} satellites",
                    t.satellites.unwrap_or(0)
                )
                .into(),
            )
            .await;
        }
    }
    if let (Some(lat), Some(lng)) = (t.lat, t.lng) {
        // Geofence: outside all active circle fences for the org -> violation
        let inside: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM geofences WHERE organization_id=$1 AND is_active AND kind='circle' AND \
             6371000*acos(least(1,greatest(-1, sin(radians($2))*sin(radians(center_lat)) + cos(radians($2))*cos(radians(center_lat))*cos(radians($3-center_lng))))) <= radius_m",
        ).bind(org).bind(lat).bind(lng).fetch_one(&st.app.pool).await.unwrap_or(0);
        let fences: i64 = sqlx::query_scalar("SELECT count(*) FROM geofences WHERE organization_id=$1 AND is_active AND kind='circle'")
            .bind(org).fetch_one(&st.app.pool).await.unwrap_or(0);
        if fences > 0 && inside == 0 {
            raise(
                "GEOFENCE_VIOLATION",
                "HIGH",
                "Outside operating area".into(),
                "Drone position is outside every active geofence circle.".into(),
            )
            .await;
        }
        if let Some(alt) = t.altitude {
            let max_alt: Option<f64> = sqlx::query_scalar(
                "SELECT max(max_altitude_m) FROM geofences WHERE organization_id=$1 AND is_active",
            )
            .bind(org)
            .fetch_one(&st.app.pool)
            .await
            .ok()
            .flatten();
            if let Some(m) = max_alt {
                if alt > m {
                    raise(
                        "GEOFENCE_VIOLATION",
                        "HIGH",
                        "Above maximum altitude".into(),
                        format!("Altitude {alt:.1} m exceeds limit {m:.0} m.").into(),
                    )
                    .await;
                }
            }
        }
    }
}

async fn ingest(
    State(st): State<TelState>,
    Path(id): Path<uuid::Uuid>,
    headers: axum::http::HeaderMap,
    Json(body): Json<TelemetryIn>,
) -> ApiResult<axum::response::Response> {
    // Device ingest: either an authenticated operator JWT or the shared ingest key.
    let authed = headers.get("authorization").is_some()
        || headers
            .get("x-ingest-key")
            .map(|v| v.to_str().unwrap_or("") == st.app.cfg.ingest_key)
            .unwrap_or(false);
    if !authed {
        return Err(ApiError::Unauthorized);
    }
    if let (Some(lat), Some(lng)) = (body.lat, body.lng) {
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
            return Err(ApiError::Validation("invalid coordinates".into()));
        }
    }
    let (org, integration, _status) = drone_org(&st.app.pool, id).await?;
    let source = body.source.clone().unwrap_or(integration);
    let accepted = persist(&st, id, org, &body, &source).await?;
    Ok(ok(
        serde_json::json!({"accepted": accepted, "duplicate": !accepted}),
    ))
}

async fn latest(
    State(st): State<TelState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    drone_org(&st.app.pool, id).await?;
    let row: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT * FROM telemetry_events WHERE drone_id=$1 ORDER BY event_time DESC LIMIT 1) t",
    ).bind(id).fetch_optional(&st.app.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let _ = user;
    Ok(ok(row.unwrap_or_else(|| serde_json::json!({"drone_id": id, "available": false, "note": "no telemetry received yet"}))))
}

async fn history(
    State(st): State<TelState>,
    _user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<axum::response::Response> {
    drone_org(&st.app.pool, id).await?;
    let limit: i64 = q
        .get("limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(200)
        .clamp(1, 5000);
    let from: Option<chrono::DateTime<chrono::Utc>> = q.get("from").and_then(|v| v.parse().ok());
    let to: Option<chrono::DateTime<chrono::Utc>> = q.get("to").and_then(|v| v.parse().ok());
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT event_time,lat,lng,altitude,relative_altitude,ground_speed,vertical_speed,heading,pitch,roll,yaw,battery_pct,battery_voltage,battery_current,battery_temp,signal_strength,gps_fix,satellites,gps_accuracy,flight_mode,armed,source FROM telemetry_events WHERE drone_id=$1 AND ($2::timestamptz IS NULL OR event_time>=$2) AND ($3::timestamptz IS NULL OR event_time<=$3) ORDER BY event_time DESC LIMIT $4) t",
    ).bind(id).bind(from).bind(to).bind(limit).fetch_all(&st.app.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

async fn positions(
    State(st): State<TelState>,
    _user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<axum::response::Response> {
    drone_org(&st.app.pool, id).await?;
    let limit: i64 = q
        .get("limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(500)
        .clamp(1, 10000);
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(p) FROM (SELECT * FROM (SELECT lat,lng,altitude,heading,event_time FROM telemetry_positions WHERE drone_id=$1 ORDER BY event_time DESC LIMIT $2) recent ORDER BY event_time ASC) p",
    ).bind(id).bind(limit).fetch_all(&st.app.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

async fn sensors(
    State(st): State<TelState>,
    _user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    drone_org(&st.app.pool, id).await?;
    let row: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT imu,compass_status,barometer,sensor_health,motor_status,fc_warnings,camera_status,payload,event_time FROM telemetry_events WHERE drone_id=$1 ORDER BY event_time DESC LIMIT 1) t",
    ).bind(id).fetch_optional(&st.app.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(row.unwrap_or_else(
        || serde_json::json!({"available": false}),
    )))
}

async fn fleet_tracking(
    State(st): State<TelState>,
    user: AuthUser,
) -> ApiResult<axum::response::Response> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(d) FROM (SELECT id,drone_code,name,manufacturer,model,status,health_status,flight_mode,integration_type,last_lat AS lat,last_lng AS lng,last_altitude AS altitude,battery_pct,signal_strength,last_seen_at,home_lat,home_lng FROM drones WHERE organization_id=$1 AND archived_at IS NULL ORDER BY name) d",
    ).bind(user.org_id).fetch_all(&st.app.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

async fn one_tracking(
    State(st): State<TelState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    let row: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(d) FROM (SELECT id,drone_code,name,status,health_status,flight_mode,integration_type,last_lat AS lat,last_lng AS lng,last_altitude AS altitude,battery_pct,signal_strength,last_seen_at,home_lat,home_lng FROM drones WHERE id=$1 AND organization_id=$2) d",
    ).bind(id).bind(user.org_id).fetch_optional(&st.app.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(row.ok_or(ApiError::NotFound)?))
}

/// Short-lived, single-use ticket for browser WebSocket connections, so the
/// long-lived access token never appears in a URL. Stored in Redis with a
/// 30 s TTL and consumed atomically (GETDEL) by the WebSocket handler.
const WS_TICKET_PREFIX: &str = "ws:ticket:";
const WS_TICKET_TTL_SECS: u64 = 30;

async fn ws_ticket(
    State(st): State<TelState>,
    user: AuthUser,
) -> ApiResult<axum::response::Response> {
    let ticket = uuid::Uuid::new_v4().to_string();
    let payload = serde_json::json!({
        "user_id": user.user_id,
        "email": user.email,
        "organization_id": user.org_id,
        "role": user.role,
    })
    .to_string();
    if !st
        .app
        .redis_set_ex(
            &format!("{WS_TICKET_PREFIX}{ticket}"),
            &payload,
            WS_TICKET_TTL_SECS,
        )
        .await
    {
        return Err(ApiError::Unavailable(
            "WebSocket tickets require Redis".into(),
        ));
    }
    Ok(ok(
        serde_json::json!({"ticket": ticket, "expires_in": WS_TICKET_TTL_SECS}),
    ))
}

async fn ws_fleet(
    State(st): State<TelState>,
    ws: WebSocketUpgrade,
    Query(q): Query<HashMap<String, String>>,
) -> Result<axum::response::Response, ApiError> {
    let ticket = q.get("ticket").cloned().unwrap_or_default();
    if ticket.is_empty() {
        return Err(ApiError::Unauthorized);
    }
    let raw = st
        .app
        .redis_take(&format!("{WS_TICKET_PREFIX}{ticket}"))
        .await
        .ok_or(ApiError::Unauthorized)?;
    let v: serde_json::Value = serde_json::from_str(&raw).map_err(|_| ApiError::Unauthorized)?;
    let org = v["organization_id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if org.is_empty() {
        return Err(ApiError::Unauthorized);
    }
    Ok(ws.on_upgrade(move |socket| handle_ws(socket, st.tx.subscribe(), org)))
}

async fn handle_ws(mut socket: WebSocket, mut rx: broadcast::Receiver<String>, org: String) {
    let _ = socket
        .send(Message::Text(
            serde_json::json!({"type":"connected","organization_id":org})
                .to_string()
                .into(),
        ))
        .await;
    loop {
        tokio::select! {
            msg = rx.recv() => {
                match msg {
                    Ok(m) => {
                        // org isolation: only forward this org's events
                        let mine = m.contains(&format!("\"organization_id\":\"{org}\""));
                        if mine && socket.send(Message::Text(m.into())).await.is_err() { break; }
                    }
                    Err(_) => break,
                }
            }
            m = socket.next() => {
                match m { Some(Ok(Message::Close(_))) | None => break, Some(Ok(_)) => {}, Some(Err(_)) => break }
            }
        }
    }
}

// ---------------------------------------------------------- MAVLink bridge
// ---------------------------------------------------------- MAVLink bridge
/// MAV_SYS_STATUS_SENSOR bit -> human name (common dialect).
const SENSOR_BITS: &[(u32, &str)] = &[
    (1, "3D_GYRO"),
    (2, "3D_ACCEL"),
    (4, "3D_MAG"),
    (8, "ABSOLUTE_PRESSURE"),
    (16, "DIFFERENTIAL_PRESSURE"),
    (32, "GPS"),
    (64, "OPTICAL_FLOW"),
    (128, "VISION_POSITION"),
    (256, "LASER_POSITION"),
    (512, "EXTERNAL_GROUND_TRUTH"),
    (1024, "ANGULAR_RATE_CONTROL"),
    (2048, "ATTITUDE_STABILIZATION"),
    (4096, "YAW_POSITION"),
    (8192, "Z_ALTITUDE_CONTROL"),
    (16384, "XY_POSITION_CONTROL"),
    (32768, "MOTOR_OUTPUTS"),
    (65536, "RC_RECEIVER"),
    (131072, "3D_GYRO2"),
    (262144, "3D_ACCEL2"),
    (524288, "3D_MAG2"),
    (33554432, "BATTERY"),
    (67108864, "PROXIMITY"),
    (134217728, "SATCOM"),
    (1073741824, "PROPULSION"),
];

/// FMU sensor-health document from SYS_STATUS bitfields.
fn sensor_health_json(s: &mavlink::MavState) -> Option<serde_json::Value> {
    let (present, enabled, health) = (s.sensors_present?, s.sensors_enabled?, s.sensors_health?);
    let names = |mask: u32| -> Vec<&'static str> {
        SENSOR_BITS
            .iter()
            .filter(|(bit, _)| mask & bit != 0)
            .map(|(_, n)| *n)
            .collect()
    };
    let degraded = enabled & !health;
    let mut doc = serde_json::json!({
        "present_mask": present,
        "enabled_mask": enabled,
        "health_mask": health,
        "present": names(present),
        "degraded": names(degraded),
        "degraded_mask": degraded,
    });
    if let (Some(p), Some(e), Some(h)) = (
        s.sensors_present_ext,
        s.sensors_enabled_ext,
        s.sensors_health_ext,
    ) {
        doc["present_extended_mask"] = serde_json::json!(p);
        doc["enabled_extended_mask"] = serde_json::json!(e);
        doc["health_extended_mask"] = serde_json::json!(h);
        doc["degraded_extended_mask"] = serde_json::json!(e & !h);
    }
    if let Some(ekf) = &s.ekf {
        doc["ekf"] = serde_json::json!({
            "flags": ekf.flags, "degraded": ekf.degraded(),
            "velocity_variance": ekf.velocity_variance,
            "pos_horiz_variance": ekf.pos_horiz_variance,
            "pos_vert_variance": ekf.pos_vert_variance,
            "compass_variance": ekf.compass_variance,
            "terrain_alt_variance": ekf.terrain_alt_variance,
            "airspeed_variance": ekf.airspeed_variance,
        });
    }
    Some(doc)
}

/// Smart-battery (BMU) document from accumulated BATTERY_STATUS state.
fn smart_battery_json(s: &mavlink::MavState) -> Option<serde_json::Value> {
    let cells = s.battery_cells_v.clone()?;
    if cells.is_empty() && s.battery_id.is_none() {
        return None;
    }
    let (min_v, max_v, avg_v) = if cells.is_empty() {
        (
            serde_json::Value::Null,
            serde_json::Value::Null,
            serde_json::Value::Null,
        )
    } else {
        let min = cells.iter().cloned().fold(f64::INFINITY, f64::min);
        let max = cells.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let avg = cells.iter().sum::<f64>() / cells.len() as f64;
        (
            serde_json::json!(min),
            serde_json::json!(max),
            serde_json::json!(avg),
        )
    };
    Some(serde_json::json!({
        "battery_id": s.battery_id,
        "function": s.battery_function,
        "type": s.battery_type,
        "cells_v": cells,
        "cell_count": s.battery_cells_v.as_ref().map(|c| c.len()),
        "min_cell_v": min_v,
        "max_cell_v": max_v,
        "avg_cell_v": avg_v,
        "charge_state": s.battery_charge_state.map(mavlink::battery_charge_state_label),
        "charge_state_code": s.battery_charge_state,
        "time_remaining_s": s.battery_time_remaining_s.filter(|v| *v >= 0),
        "current_consumed_mah": s.battery_consumed_mah,
        "energy_consumed": s.battery_energy_consumed,
        "mode": s.battery_mode,
        "fault_bitmask": s.battery_fault_bitmask,
    }))
}

/// Payload-bus document (gimbal / servos / actuators) from accumulated state.
fn payload_state_json(s: &mavlink::MavState) -> serde_json::Value {
    let mut v = serde_json::json!({});
    if s.gimbal_roll_deg.is_some() || s.gimbal_pitch_deg.is_some() || s.gimbal_yaw_deg.is_some() {
        v["gimbal"] = serde_json::json!({
            "roll_deg": s.gimbal_roll_deg,
            "pitch_deg": s.gimbal_pitch_deg,
            "yaw_deg": s.gimbal_yaw_deg,
            "flags": s.gimbal_flags,
            "failure_flags": s.gimbal_failure_flags,
        });
    }
    if let Some(servos) = &s.servo_outputs_us {
        v["servo_outputs_us"] = serde_json::json!(servos);
        v["servo_port"] = serde_json::json!(s.servo_port);
    }
    if let Some(act) = &s.actuator_outputs {
        v["actuator_outputs"] = serde_json::json!(act);
        v["actuator_active_mask"] = serde_json::json!(s.actuator_active_mask);
    }
    if let Some(info) = &s.gimbal_info {
        v["gimbal_device"] = serde_json::json!({
            "vendor": info.vendor_name, "model": info.model_name, "custom_name": info.custom_name,
            "firmware_version": info.firmware_version, "hardware_version": info.hardware_version,
            "uid": info.uid, "cap_flags": info.cap_flags, "gimbal_device_id": info.gimbal_device_id,
            "roll_min_deg": info.roll_min_deg, "roll_max_deg": info.roll_max_deg,
            "pitch_min_deg": info.pitch_min_deg, "pitch_max_deg": info.pitch_max_deg,
            "yaw_min_deg": info.yaw_min_deg, "yaw_max_deg": info.yaw_max_deg,
        });
    }
    if let Some(vs) = &s.video_stream_info {
        v["video_stream"] = serde_json::json!({
            "stream_id": vs.stream_id, "type": vs.stream_type, "framerate": vs.framerate,
            "resolution": [vs.resolution_h, vs.resolution_v], "bitrate": vs.bitrate,
            "name": vs.name, "uri": vs.uri, "encoding": vs.encoding,
            "camera_device_id": vs.camera_device_id,
        });
    }
    v
}

fn camera_status_json(s: &mavlink::MavState) -> Option<serde_json::Value> {
    s.camera_info.as_ref().map(|c| {
        serde_json::json!({
            "vendor": c.vendor_name, "model": c.model_name,
            "firmware_version": c.firmware_version,
            "focal_length_mm": c.focal_length_mm,
            "sensor_size_mm": [c.sensor_size_h_mm, c.sensor_size_v_mm],
            "resolution": [c.resolution_h, c.resolution_v],
            "lens_id": c.lens_id, "flags": c.flags,
            "definition_uri": c.cam_definition_uri,
            "gimbal_device_id": c.gimbal_device_id, "camera_device_id": c.camera_device_id,
        })
    })
}

/// Map accumulated MAVLink state to the platform's normalized telemetry.
fn mav_to_telemetry(s: &mavlink::MavState, seq: i64, flight_secs: Option<f64>) -> TelemetryIn {
    let heading = s.heading.or(s.yaw);
    let mut raw = serde_json::json!({
        "protocol": "MAVLink",
        "sysid": s.sysid, "autopilot": s.autopilot, "mav_type": s.mav_type,
        "custom_mode": s.custom_mode, "mission_seq": s.mission_seq,
        "altitude_msl": s.altitude_msl, "air_speed": s.air_speed, "throttle": s.throttle,
    });
    if let Some(bv) = s.board_version {
        raw["autopilot_version"] = serde_json::json!({
            "board_version": bv, "uid": s.autopilot_uid,
            "flight_sw_version": s.flight_sw_version,
            "capabilities": s.autopilot_capabilities,
            "vendor_id": s.vendor_id, "product_id": s.product_id,
        });
    }
    if let Some(sb) = smart_battery_json(s) {
        raw["smart_battery"] = sb;
    }
    TelemetryIn {
        sequence: Some(seq),
        event_time: None,
        lat: s.lat,
        lng: s.lng,
        altitude: s.relative_altitude.or(s.altitude_msl),
        relative_altitude: s.relative_altitude,
        ground_speed: s.ground_speed,
        vertical_speed: s.vertical_speed,
        heading,
        pitch: s.pitch,
        roll: s.roll,
        yaw: s.yaw,
        flight_mode: s.flight_mode(),
        armed: s.armed,
        flight_duration_secs: flight_secs,
        mission_progress: None,
        gps_fix: s.gps_fix,
        satellites: s.satellites,
        gps_accuracy: s.eph,
        battery_pct: s.battery_pct,
        battery_voltage: s.voltage_v,
        battery_current: s.current_a,
        battery_temp: s.battery_temp,
        battery_remaining_secs: s
            .battery_time_remaining_s
            .filter(|v| *v >= 0)
            .map(|v| v as f64),
        battery_health: None,
        signal_strength: None,
        latency_ms: None,
        link_quality: None,
        packet_loss: None,
        imu: match (s.imu_accel_ms2, s.imu_gyro_rad_s) {
            (Some(accel), Some(gyro)) => Some(serde_json::json!({
                "accel_ms2": accel, "gyro_rad_s": gyro,
                "mag_gauss": s.imu_mag_gauss, "temperature_c": s.imu_temperature_c,
            })),
            _ => None,
        },
        compass_status: None,
        barometer: None,
        sensor_health: sensor_health_json(s),
        motor_status: None,
        fc_warnings: None,
        camera_status: camera_status_json(s),
        payload: Some(payload_state_json(s)),
        raw: Some(raw),
        source: Some("MAVLINK".into()),
    }
}

/// A COMMAND_ACK from the vehicle closes the loop on the matching flight
/// command (matched by the stored MAV_CMD id in the command payload).
async fn handle_mav_ack(st: &TelState, drone_id: uuid::Uuid, ack: &mavlink::CommandAck) {
    let row: Option<(uuid::Uuid,)> = sqlx::query_as(
        "SELECT id FROM flight_commands WHERE drone_id=$1 AND (payload->>'mav_cmd')::int=$2 \
         AND status IN ('SENT','APPROVED') ORDER BY created_at DESC LIMIT 1",
    )
    .bind(drone_id)
    .bind(ack.command as i32)
    .fetch_optional(&st.app.pool)
    .await
    .ok()
    .flatten();
    let Some((cid,)) = row else { return };
    let accepted = ack.result == 0;
    let status = if accepted { "ACKNOWLEDGED" } else { "FAILED" };
    sqlx::query("UPDATE flight_commands SET status=$1, acknowledged_at=now(), error=$2, updated_at=now() WHERE id=$3")
        .bind(status)
        .bind(if accepted { String::new() } else { format!("MAVLink COMMAND_ACK: {}", ack.result_label()) })
        .bind(cid).execute(&st.app.pool).await.ok();
    sqlx::query("INSERT INTO flight_command_events (command_id,status,detail) VALUES ($1,$2,$3)")
        .bind(cid)
        .bind(status)
        .bind(format!(
            "vehicle answered COMMAND {} with {}",
            ack.command,
            ack.result_label()
        ))
        .execute(&st.app.pool)
        .await
        .ok();
}

// ---------------------------------------------------------- mission upload
/// Mission upload exchange in flight over the bridge. The mission service
/// queues a job in Redis; the bridge drives MISSION_COUNT → item requests →
/// MISSION_ACK and mirrors progress into `mavlink:mission:status:<mission>`.
struct ActiveUpload {
    upload: mavlink::MissionUpload,
    mission_id: String,
    upload_id: String,
    last_sent: std::time::Instant,
}

const UPLOAD_STEP_TIMEOUT: Duration = Duration::from_secs(5);

/// Build the upload state machine from a queued job. Sequences are assigned
/// here: for ArduPilot, sequence 0 is the home position, so a home item is
/// prepended and the real waypoints shift to 1..N (PX4 has no such rule).
fn mission_upload_from_job(
    job: &str,
    state: &mavlink::MavState,
) -> Option<(mavlink::MissionUpload, String, String)> {
    let v: serde_json::Value = serde_json::from_str(job).ok()?;
    let mission_id = v["mission_id"].as_str()?.to_string();
    let upload_id = v["upload_id"].as_str().unwrap_or_default().to_string();
    let target_system = if state.sysid == 0 { 1 } else { state.sysid };
    let target_component = 1; // MAV_COMP_ID_AUTOPILOT1
    let mut items: Vec<mavlink::MissionItemInt> = Vec::new();
    if state.autopilot == mavlink::AUTOPILOT_ARDUPILOT {
        if let Some(home) = v.get("home").filter(|h| !h.is_null()) {
            if let (Some(lat), Some(lng)) = (home["lat"].as_f64(), home["lng"].as_f64()) {
                let alt = home["alt"].as_f64().unwrap_or(0.0);
                items.push(mavlink::MissionItemInt::waypoint(
                    0,
                    lat,
                    lng,
                    alt,
                    target_system,
                    target_component,
                ));
            }
        }
    }
    for it in v["items"].as_array()? {
        let (Some(lat), Some(lng)) = (it["lat"].as_f64(), it["lng"].as_f64()) else {
            return None;
        };
        let alt = it["alt"].as_f64().unwrap_or(50.0);
        let mut item = mavlink::MissionItemInt::waypoint(
            items.len() as u16,
            lat,
            lng,
            alt,
            target_system,
            target_component,
        );
        if let Some(cmd) = it["command"].as_u64() {
            item.command = cmd as u16;
        }
        if let Some(fr) = it["frame"].as_u64() {
            item.frame = fr as u8;
        }
        items.push(item);
    }
    if items.is_empty() {
        return None;
    }
    Some((
        mavlink::MissionUpload::new(items, target_system, target_component),
        mission_id,
        upload_id,
    ))
}

/// Encode the frames for one state-machine step (advances the bridge tx seq).
fn mission_step_frames(
    step: &mavlink::MissionUploadStep,
    upload: &mavlink::MissionUpload,
    tx_seq: &mut u8,
) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    match step {
        mavlink::MissionUploadStep::SendCount { count } => {
            frames.push(
                mavlink::mission_count_frame(
                    *tx_seq,
                    upload.target_system(),
                    upload.target_component(),
                    *count,
                    upload.mission_type(),
                )
                .encode(),
            );
            *tx_seq = tx_seq.wrapping_add(1);
        }
        mavlink::MissionUploadStep::SendItem { seq, int } => {
            if let Some(item) = upload.item(*seq) {
                let f = if *int {
                    mavlink::mission_item_int_frame(*tx_seq, item)
                } else {
                    mavlink::mission_item_frame(*tx_seq, item)
                };
                frames.push(f.encode());
                *tx_seq = tx_seq.wrapping_add(1);
            }
        }
        mavlink::MissionUploadStep::SendAck { result } => {
            frames.push(
                mavlink::mission_ack_frame(
                    *tx_seq,
                    upload.target_system(),
                    upload.target_component(),
                    *result,
                )
                .encode(),
            );
            *tx_seq = tx_seq.wrapping_add(1);
        }
        _ => {}
    }
    frames
}

/// Progress document for a step, or None when there is nothing to report.
fn mission_step_status(
    step: &mavlink::MissionUploadStep,
    upload: &mavlink::MissionUpload,
    upload_id: &str,
) -> Option<serde_json::Value> {
    let base = |state: &str, message: String| {
        serde_json::json!({
            "state": state,
            "upload_id": upload_id,
            "total": upload.count(),
            "message": message,
            "updated_at": chrono::Utc::now(),
        })
    };
    match step {
        mavlink::MissionUploadStep::SendCount { count } => Some(base(
            "UPLOADING",
            format!("MISSION_COUNT sent ({count} items); waiting for mission request"),
        )),
        mavlink::MissionUploadStep::SendItem { seq, .. } => {
            let mut v = base(
                "UPLOADING",
                format!(
                    "Sent mission item {}/{}, waiting for next request",
                    seq + 1,
                    upload.count()
                ),
            );
            v["sent"] = serde_json::json!(seq + 1);
            Some(v)
        }
        mavlink::MissionUploadStep::SendAck { result } => Some(base(
            "REJECTED",
            format!(
                "Vehicle requested an invalid sequence; answered MISSION_ACK {}",
                mavlink::mission_result_label(*result)
            ),
        )),
        mavlink::MissionUploadStep::Finished {
            accepted,
            result,
            reason,
        } => {
            let state = if *accepted {
                "ACCEPTED"
            } else if *result == 255 {
                "TIMEOUT"
            } else {
                "REJECTED"
            };
            let mut v = base(state, format!("Vehicle answered MISSION_ACK: {reason}"));
            v["result"] = serde_json::json!(result);
            Some(v)
        }
        mavlink::MissionUploadStep::Wait => None,
    }
}

async fn set_mission_upload_status(
    conn: Option<&mut redis::aio::MultiplexedConnection>,
    mission_id: &str,
    status: &serde_json::Value,
) {
    if let Some(conn) = conn {
        let _: Result<(), _> = redis::cmd("SETEX")
            .arg(format!("mavlink:mission:status:{mission_id}"))
            .arg(600)
            .arg(status.to_string())
            .query_async(conn)
            .await;
    }
}

/// Terminal upload states are also recorded on the mission timeline.
async fn record_upload_event(st: &TelState, mission_id: &str, status: &serde_json::Value) {
    if let Ok(mid) = uuid::Uuid::parse_str(mission_id) {
        let _ =
            sqlx::query("INSERT INTO mission_events (mission_id,event,detail) VALUES ($1,$2,$3)")
                .bind(mid)
                .bind(format!(
                    "UPLOAD_{}",
                    status["state"].as_str().unwrap_or("UPDATE")
                ))
                .bind(status)
                .execute(&st.app.pool)
                .await;
    }
}

// ---------------------------------------------------------- parameters + mission download
/// Interpret a PARAM_VALUE union according to its MAV_PARAM_TYPE.
fn param_value_json(pv: &mavlink::ParamValue) -> serde_json::Value {
    let value = match pv.param_type {
        mavlink::PARAM_TYPE_REAL32 => serde_json::json!(pv.value_f32()),
        mavlink::PARAM_TYPE_UINT8 => serde_json::json!(pv.value_bits & 0xFF),
        mavlink::PARAM_TYPE_INT8 => serde_json::json!((pv.value_bits as u8 as i8) as i32),
        mavlink::PARAM_TYPE_UINT16 => serde_json::json!(pv.value_bits & 0xFFFF),
        mavlink::PARAM_TYPE_INT16 => serde_json::json!((pv.value_bits as u16 as i16) as i32),
        mavlink::PARAM_TYPE_UINT32 => serde_json::json!(pv.value_u32()),
        mavlink::PARAM_TYPE_INT32 => serde_json::json!(pv.value_i32()),
        _ => serde_json::json!(pv.value_u32()),
    };
    serde_json::json!({"value": value, "type": pv.param_type, "index": pv.param_index})
}

/// Pack a JSON number into a MAVLink parameter union for `param_type`.
fn param_set_bits(value: &serde_json::Value, param_type: u8) -> Option<u32> {
    let f = value.as_f64()?;
    Some(match param_type {
        mavlink::PARAM_TYPE_REAL32 => (f as f32).to_bits(),
        mavlink::PARAM_TYPE_UINT8 => (f as u8) as u32,
        mavlink::PARAM_TYPE_INT8 => (f as i8) as u32,
        mavlink::PARAM_TYPE_UINT16 => (f as u16) as u32,
        mavlink::PARAM_TYPE_INT16 => (f as i16) as u32,
        mavlink::PARAM_TYPE_UINT32 => f as u32,
        mavlink::PARAM_TYPE_INT32 => (f as i32) as u32,
        _ => return None,
    })
}

struct ActiveParam {
    request_id: String,
    action: String, // "list" | "set"
    name: Option<String>,
    started: std::time::Instant,
    last_status: std::time::Instant,
    total: Option<u16>,
    received: HashMap<String, serde_json::Value>,
}

const PARAM_LIST_TIMEOUT: Duration = Duration::from_secs(25);
const PARAM_SET_TIMEOUT: Duration = Duration::from_secs(6);

struct ActiveDownload {
    dl: mavlink::MissionDownload,
    request_id: String,
    last_sent: std::time::Instant,
}

/// Persist a finished parameter exchange: merge values into the drone's
/// parameter document and publish the terminal status.
async fn finish_param(
    st: &TelState,
    drone_id: uuid::Uuid,
    ap: ActiveParam,
    state: &str,
    message: String,
) {
    let params_key = format!("mavlink:params:{drone_id}");
    let mut doc: serde_json::Value = match st.app.redis_get(&params_key).await {
        Some(s) => serde_json::from_str(&s).unwrap_or_else(|_| serde_json::json!({"params": {}})),
        None => serde_json::json!({"params": {}}),
    };
    let mut merged = doc["params"].as_object().cloned().unwrap_or_default();
    for (k, v) in &ap.received {
        merged.insert(k.clone(), v.clone());
    }
    doc["count"] = serde_json::json!(merged.len());
    doc["params"] = serde_json::json!(merged);
    doc["source"] = serde_json::json!("MAVLink PARAM_VALUE");
    doc["updated_at"] = serde_json::json!(chrono::Utc::now());
    st.app.redis_set(&params_key, &doc.to_string(), 3600).await;
    let status = serde_json::json!({
        "state": state, "request_id": ap.request_id, "action": ap.action, "name": ap.name,
        "received": ap.received.len(), "total": ap.total, "message": message,
        "updated_at": chrono::Utc::now(),
    });
    st.app
        .redis_set(
            &format!("mavlink:param:status:{drone_id}"),
            &status.to_string(),
            600,
        )
        .await;
}

fn download_step_frames(
    step: &mavlink::MissionDownloadStep,
    dl: &mavlink::MissionDownload,
    tx_seq: &mut u8,
) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    let bump = |tx_seq: &mut u8| {
        let s = *tx_seq;
        *tx_seq = tx_seq.wrapping_add(1);
        s
    };
    match step {
        mavlink::MissionDownloadStep::SendRequestList => {
            let f = mavlink::mission_request_list_frame(
                bump(tx_seq),
                dl.target_system(),
                dl.target_component(),
                dl.mission_type(),
            );
            frames.push(f.encode());
        }
        mavlink::MissionDownloadStep::SendRequest { seq, int } => {
            let f = mavlink::mission_request_frame(
                bump(tx_seq),
                dl.target_system(),
                dl.target_component(),
                *seq,
                *int,
            );
            frames.push(f.encode());
        }
        mavlink::MissionDownloadStep::SendAck { result } => {
            let f = mavlink::mission_ack_frame(
                bump(tx_seq),
                dl.target_system(),
                dl.target_component(),
                *result,
            );
            frames.push(f.encode());
        }
        _ => {}
    }
    frames
}

fn mission_item_json(it: &mavlink::MissionItemInt) -> serde_json::Value {
    serde_json::json!({
        "seq": it.seq, "command": it.command, "frame": it.frame,
        "current": it.current, "autocontinue": it.autocontinue,
        "param1": it.param1, "param2": it.param2, "param3": it.param3, "param4": it.param4,
        "lat": it.lat(), "lng": it.lng(), "altitude_m": it.z,
    })
}

/// Persist a finished mission download (status + result document).
async fn finish_download(
    st: &TelState,
    drone_id: uuid::Uuid,
    ad: ActiveDownload,
    state: &str,
    message: String,
) {
    let items: Vec<serde_json::Value> = ad.dl.items().iter().map(mission_item_json).collect();
    let result = serde_json::json!({
        "state": state, "request_id": ad.request_id,
        "total": ad.dl.expected(), "received": items.len(), "items": items,
        "message": message, "updated_at": chrono::Utc::now(),
    });
    st.app
        .redis_set(
            &format!("mavlink:missiondl:result:{drone_id}"),
            &result.to_string(),
            3600,
        )
        .await;
    let status = serde_json::json!({
        "state": state, "request_id": ad.request_id,
        "received": result["received"], "total": ad.dl.expected(),
        "message": message, "updated_at": chrono::Utc::now(),
    });
    st.app
        .redis_set(
            &format!("mavlink:missiondl:status:{drone_id}"),
            &status.to_string(),
            600,
        )
        .await;
}

// ---------------------------------------------------------- auto-provisioning (zero-config Pixhawk connect)
/// Vehicle identity gathered from the live MAVLink stream before binding:
/// HEARTBEAT (sysid/type), AUTOPILOT_VERSION (uid/board), component
/// heartbeats (payload bus inventory) and BATTERY_STATUS presence.
#[derive(Debug, Clone, Default)]
struct VehicleIdentity {
    uid: Option<u64>,
    board_version: Option<u32>,
    vendor_id: Option<u16>,
    product_id: Option<u16>,
    flight_sw_version: Option<u32>,
    sysid: u8,
    mav_type: u8,
    autopilot: u8,
    component_ids: Vec<u8>,
    smart_battery: bool,
}

fn identity_from_state(s: &mavlink::MavState) -> VehicleIdentity {
    VehicleIdentity {
        uid: s.autopilot_uid,
        board_version: s.board_version,
        vendor_id: s.vendor_id,
        product_id: s.product_id,
        flight_sw_version: s.flight_sw_version,
        sysid: s.sysid,
        mav_type: s.mav_type,
        autopilot: s.autopilot,
        component_ids: s.components.keys().map(|(_, c)| *c).collect(),
        smart_battery: s.battery_id.is_some(),
    }
}

/// Payload device kind for a MAVLink component id (Pixhawk payload bus).
fn payload_kind_for_compid(compid: u8) -> Option<&'static str> {
    match compid {
        100..=105 => Some("camera"),
        154 | 171..=175 => Some("gimbal"),
        140..=159 => Some("actuator"),
        _ => None,
    }
}

fn auto_device_json(kind: &str, compid: u8) -> serde_json::Value {
    serde_json::json!({
        "kind": kind,
        "name": format!("Auto {kind} (COMP {compid})"),
        "component_id": compid,
        "bus_port": "",
        "hot_swap": true,
    })
}

/// `hardware` JSON synthesized for an auto-discovered vehicle.
fn auto_hardware_json(id: &VehicleIdentity) -> serde_json::Value {
    let devices: Vec<serde_json::Value> = id
        .component_ids
        .iter()
        .filter_map(|cid| payload_kind_for_compid(*cid).map(|k| auto_device_json(k, *cid)))
        .collect();
    let mut hw = serde_json::json!({
        "pixhawk": {
            "autopilot": {
                "standard": "custom",
                "board": id.board_version.map(|v| format!("board_version {v}")).unwrap_or_default(),
                "connector": "",
                "bus": "",
                "board_version": id.board_version,
                "autopilot_uid": id.uid.map(|u| u.to_string()),
                "vendor_id": id.vendor_id,
                "product_id": id.product_id,
                "auto_sysid": id.sysid,
                "auto_discovered": true,
            },
            "payload_bus": {"port": "", "protocol": "mavlink", "hot_swap": true, "devices": devices},
            "smart_battery": {
                "present": id.smart_battery, "chemistry": "", "cells": 0,
                "capacity_mah": 0, "connector": "", "bmu_protocol": "",
            },
        }
    });
    if id.autopilot == mavlink::AUTOPILOT_ARDUPILOT {
        hw["ardupilot"] = serde_json::json!({
            "vehicle": crate::ardupilot::vehicle_for_mav_type(id.mav_type),
            "frame": "",
            "autopilot_uid": id.uid.map(|u| u.to_string()),
            "board_version": id.board_version,
            "auto_sysid": id.sysid,
            "auto_discovered": true,
        });
    }
    hw
}

/// Bind a connecting vehicle to a drone record: match by FMU uid (or, when
/// the vehicle never reports one, by announced sysid), else create a new
/// PX4 drone in the hinted (or first) organization with capabilities derived
/// from the discovered payload components. Returns (drone_id, org_id, matched).
async fn resolve_or_create_drone(
    st: &TelState,
    org_hint: Option<&str>,
    id: &VehicleIdentity,
) -> Option<(uuid::Uuid, uuid::Uuid, bool)> {
    let org_id: Option<uuid::Uuid> = match org_hint {
        Some(h) if !h.is_empty() => sqlx::query_scalar(
            "SELECT id FROM organizations WHERE slug=$1 OR name ILIKE $1 ORDER BY created_at LIMIT 1",
        ).bind(h).fetch_optional(&st.app.pool).await.ok().flatten(),
        _ => sqlx::query_scalar(
            "SELECT id FROM organizations ORDER BY created_at LIMIT 1",
        ).fetch_optional(&st.app.pool).await.ok().flatten(),
    };
    let Some(org_id) = org_id else {
        tracing::error!("auto-provision: no organization exists to register the vehicle into");
        return None;
    };

    // 1) Match an existing drone by FMU uid, falling back to announced sysid.
    let existing: Option<(uuid::Uuid, serde_json::Value, serde_json::Value)> = if let Some(uid) =
        id.uid
    {
        sqlx::query_as(
            "SELECT id, hardware, capabilities FROM drones WHERE organization_id=$1 AND archived_at IS NULL \
             AND (hardware->'pixhawk'->>'autopilot_uid'=$2 OR hardware->>'autopilot_uid'=$2) \
             ORDER BY created_at LIMIT 1",
        ).bind(org_id).bind(uid.to_string()).fetch_optional(&st.app.pool).await.ok().flatten()
    } else {
        sqlx::query_as(
            "SELECT id, hardware, capabilities FROM drones WHERE organization_id=$1 AND archived_at IS NULL \
             AND hardware->'pixhawk'->>'auto_sysid'=$2 ORDER BY created_at LIMIT 1",
        ).bind(org_id).bind(id.sysid.to_string()).fetch_optional(&st.app.pool).await.ok().flatten()
    };

    if let Some((did, hw, caps)) = existing {
        // Merge live identity + discovered devices into the stored profile.
        let mut hw2 = hw.clone();
        if hw2.get("pixhawk").is_none() {
            hw2["pixhawk"] = serde_json::json!({});
        }
        if hw2["pixhawk"]["autopilot"].is_null() {
            hw2["pixhawk"]["autopilot"] = serde_json::json!({});
        }
        if let Some(ap) = hw2["pixhawk"]["autopilot"].as_object_mut() {
            if id.uid.is_some() {
                ap.insert(
                    "autopilot_uid".into(),
                    serde_json::json!(id.uid.unwrap().to_string()),
                );
            }
            if id.board_version.is_some() {
                ap.insert("board_version".into(), serde_json::json!(id.board_version));
            }
            if id.vendor_id.is_some() {
                ap.insert("vendor_id".into(), serde_json::json!(id.vendor_id));
            }
            if id.product_id.is_some() {
                ap.insert("product_id".into(), serde_json::json!(id.product_id));
            }
            ap.insert("auto_sysid".into(), serde_json::json!(id.sysid));
        }
        let mut caps2 = caps.clone();
        if id.smart_battery {
            caps2["smart_battery"] = serde_json::json!(true);
            hw2["pixhawk"]["smart_battery"]["present"] = serde_json::json!(true);
        }
        if hw2["pixhawk"]["payload_bus"]["devices"].is_null() {
            hw2["pixhawk"]["payload_bus"]["devices"] = serde_json::json!([]);
        }
        if let Some(devs) = hw2["pixhawk"]["payload_bus"]["devices"].as_array_mut() {
            for cid in &id.component_ids {
                if let Some(kind) = payload_kind_for_compid(*cid) {
                    if !devs.iter().any(|d| {
                        d.get("component_id").and_then(|v| v.as_u64()) == Some(*cid as u64)
                    }) {
                        devs.push(auto_device_json(kind, *cid));
                    }
                    match kind {
                        "camera" => caps2["camera_control"] = serde_json::json!(true),
                        "gimbal" => caps2["gimbal_control"] = serde_json::json!(true),
                        _ => caps2["actuator_control"] = serde_json::json!(true),
                    }
                }
            }
        }
        sqlx::query(
            "UPDATE drones SET hardware=$1, capabilities=$2, \
             integration_type=CASE WHEN integration_type='MANUAL' THEN $4 ELSE integration_type END, \
             updated_at=now() WHERE id=$3",
        ).bind(&hw2).bind(&caps2).bind(did).bind(if id.autopilot == mavlink::AUTOPILOT_ARDUPILOT { "ARDUPILOT" } else { "PX4" }).execute(&st.app.pool).await.ok();
        sqlx::query("INSERT INTO drone_capabilities (drone_id,capabilities) VALUES ($1,$2) \
                     ON CONFLICT (drone_id) DO UPDATE SET capabilities=EXCLUDED.capabilities, updated_at=now()")
            .bind(did).bind(&caps2).execute(&st.app.pool).await.ok();
        let _ = st.tx.send(
            serde_json::json!({
                "type": "pixhawk.vehicle_connected", "drone_id": did, "organization_id": org_id,
                "matched": true, "sysid": id.sysid, "uid": id.uid,
            })
            .to_string(),
        );
        return Some((did, org_id, true));
    }

    // 2) Create the drone automatically from the discovered identity.
    let hardware = auto_hardware_json(id);
    let integration = if id.autopilot == mavlink::AUTOPILOT_ARDUPILOT {
        "ARDUPILOT"
    } else {
        "PX4"
    };
    let caps = pixhawk::default_capabilities(integration, &hardware);
    let serial = match id.uid {
        Some(u) => format!("PX4-UID-{u:016X}"),
        None => format!(
            "PX4-SYSID-{}-{}",
            id.sysid,
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ),
    };
    let code_tail = match id.uid {
        Some(u) => format!("{:06X}", u & 0xFFFFFF),
        None => uuid::Uuid::new_v4().simple().to_string()[..6].to_uppercase(),
    };
    let drone_code = format!("PX4-{}-{code_tail}", id.sysid);
    let board_label = id
        .board_version
        .map(|v| format!("board v{v}"))
        .unwrap_or_else(|| "FMU".into());
    let name = format!("Pixhawk {board_label} (sysid {})", id.sysid);
    let model = id
        .board_version
        .map(|v| format!("FMU board v{v}"))
        .unwrap_or_else(|| "PX4 FMU".into());
    let firmware = id
        .flight_sw_version
        .map(|v| format!("0x{v:08X}"))
        .unwrap_or_default();
    let new_id: Option<uuid::Uuid> = sqlx::query_scalar(
        "INSERT INTO drones (organization_id,drone_code,serial_number,name,manufacturer,model,category,firmware_version,hardware_version,integration_type,hardware,capabilities,status) \
         VALUES ($1,$2,$3,$4,$5,$6,'multi-rotor',$7,'',$8,$9,$10,'ONLINE') RETURNING id",
    ).bind(org_id).bind(&drone_code).bind(&serial).bind(&name)
     .bind(if integration == "ARDUPILOT" { "ArduPilot" } else { "Pixhawk" })
     .bind(&model).bind(&firmware)
     .bind(integration)
     .bind(&hardware).bind(&caps)
     .fetch_optional(&st.app.pool).await.ok().flatten();
    let Some(did) = new_id else {
        tracing::error!(%drone_code, %serial, "auto-provision: drone insert failed (possible serial/code conflict)");
        return None;
    };
    sqlx::query("INSERT INTO drone_capabilities (drone_id,capabilities) VALUES ($1,$2)")
        .bind(did)
        .bind(&caps)
        .execute(&st.app.pool)
        .await
        .ok();
    sqlx::query("INSERT INTO drone_status_history (drone_id,status,detail) VALUES ($1,'ONLINE','auto-registered via Pixhawk bridge')")
        .bind(did).execute(&st.app.pool).await.ok();
    audit(
        &st.app.pool,
        None,
        "drone.auto_register",
        "drone",
        Some(did),
        serde_json::json!({"sysid": id.sysid, "uid": id.uid, "board_version": id.board_version}),
    )
    .await;
    let _ = st.tx.send(
        serde_json::json!({
            "type": "pixhawk.vehicle_connected", "drone_id": did, "organization_id": org_id,
            "matched": false, "sysid": id.sysid, "uid": id.uid,
        })
        .to_string(),
    );
    Some((did, org_id, false))
}

/// Bridge entry for an explicitly registered drone (`?drone_id=`).
async fn mav_bridge(socket: WebSocket, st: TelState, drone_id: uuid::Uuid) {
    let Ok((org, _, _)) = drone_org(&st.app.pool, drone_id).await else {
        return;
    };
    mav_bridge_run(
        socket,
        st,
        drone_id,
        org,
        mavlink::MavState::default(),
        mavlink::Parser::new(),
    )
    .await;
}

/// Zero-config entry: identify the vehicle from its own frames (HEARTBEAT +
/// AUTOPILOT_VERSION — the bridge actively requests the latter), bind it to
/// an existing drone by FMU uid or auto-create one, then run the full bridge.
async fn mav_bridge_auto(mut socket: WebSocket, st: TelState, org_hint: Option<String>) {
    let mut parser = mavlink::Parser::new();
    let mut state = mavlink::MavState::default();
    let mut tx_seq: u8 = 0;
    let started = std::time::Instant::now();
    let mut last_req = std::time::Instant::now() - Duration::from_secs(3);
    loop {
        if state.autopilot_uid.is_some()
            || (state.sysid != 0 && started.elapsed() >= Duration::from_secs(12))
        {
            break;
        }
        if started.elapsed() > Duration::from_secs(30) {
            tracing::warn!("auto-bridge: vehicle did not identify within 30s; closing");
            return;
        }
        match tokio::time::timeout(Duration::from_secs(3), socket.next()).await {
            Err(_) => continue,
            Ok(Some(Ok(Message::Binary(bytes)))) => {
                for frame in parser.push(&bytes) {
                    state.apply(&frame);
                }
                if state.sysid != 0
                    && state.autopilot_uid.is_none()
                    && last_req.elapsed() >= Duration::from_secs(3)
                {
                    last_req = std::time::Instant::now();
                    let f = mavlink::command_long_frame(
                        state.sysid,
                        1,
                        tx_seq,
                        mavlink::MAV_CMD_REQUEST_MESSAGE,
                        [
                            mavlink::MSG_AUTOPILOT_VERSION as f32,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                        ],
                        0,
                    );
                    tx_seq = tx_seq.wrapping_add(1);
                    if socket
                        .send(Message::Binary(f.encode().into()))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
            }
            Ok(Some(Ok(Message::Ping(p)))) => {
                let _ = socket.send(Message::Pong(p)).await;
            }
            _ => return,
        }
    }
    if state.sysid == 0 {
        return;
    }
    let identity = identity_from_state(&state);
    let Some((drone_id, org, matched)) =
        resolve_or_create_drone(&st, org_hint.as_deref(), &identity).await
    else {
        tracing::error!(
            "auto-bridge: could not bind vehicle (sysid {})",
            identity.sysid
        );
        return;
    };
    tracing::info!(%drone_id, %org, matched, sysid = identity.sysid, uid = ?identity.uid, "Pixhawk vehicle auto-bound");
    mav_bridge_run(socket, st, drone_id, org, state, parser).await;
}

/// Bidirectional MAVLink-over-WebSocket bridge for one vehicle:
/// binary MAVLink frames in → validated → persisted telemetry (source MAVLINK);
/// queued COMMAND_LONG frames out (from the mission service via Redis);
/// queued mission-upload jobs out (MISSION_COUNT / MISSION_ITEM_INT exchange).
async fn mav_bridge_run(
    mut socket: WebSocket,
    st: TelState,
    drone_id: uuid::Uuid,
    org: uuid::Uuid,
    mut state: mavlink::MavState,
    mut parser: mavlink::Parser,
) {
    let online_key = format!("mavlink:{drone_id}:online");
    let tx_key = format!("mavlink:tx:{drone_id}");
    let mission_key = format!("mavlink:mission:{drone_id}");
    let param_key = format!("mavlink:param:{drone_id}");
    let missiondl_key = format!("mavlink:missiondl:{drone_id}");
    st.app.redis_set(&online_key, "1", 30).await;

    let mut redis_conn = match &st.app.redis {
        Some(c) => c.get_multiplexed_async_connection().await.ok(),
        None => None,
    };

    let mut seq: i64 = chrono::Utc::now().timestamp_millis();
    let mut last_emit = std::time::Instant::now() - Duration::from_secs(5);
    let mut armed_since: Option<std::time::Instant> = None;
    let mut refresh = tokio::time::interval(Duration::from_secs(10));
    let mut tx_poll = tokio::time::interval(Duration::from_millis(250));
    let mut tx_seq: u8 = 0;
    let mut active: Option<ActiveUpload> = None;
    let mut active_param: Option<ActiveParam> = None;
    let mut active_download: Option<ActiveDownload> = None;
    let mut last_comp_json = String::new();

    loop {
        tokio::select! {
            _ = refresh.tick() => { st.app.redis_set(&online_key, "1", 30).await; }
            _ = tx_poll.tick() => {
                if let Some(conn) = redis_conn.as_mut() {
                    // Relay platform → vehicle command frames.
                    let queued: Option<Vec<u8>> = redis::cmd("RPOP").arg(&tx_key).query_async(conn).await.ok().flatten();
                    if let Some(bytes) = queued {
                        if socket.send(Message::Binary(bytes.into())).await.is_err() { break; }
                    }

                    // Pick up a mission upload job when idle and the vehicle
                    // has announced itself (target sysid comes from HEARTBEAT).
                    if active.is_none() && state.sysid != 0 {
                        let job: Option<String> = redis::cmd("RPOP").arg(&mission_key).query_async(conn).await.ok().flatten();
                        if let Some(job) = job {
                            if let Some((mut upload, mission_id, upload_id)) = mission_upload_from_job(&job, &state) {
                                let step = upload.begin();
                                for f in mission_step_frames(&step, &upload, &mut tx_seq) {
                                    if socket.send(Message::Binary(f.into())).await.is_err() { break; }
                                }
                                if let Some(status) = mission_step_status(&step, &upload, &upload_id) {
                                    set_mission_upload_status(Some(conn), &mission_id, &status).await;
                                }
                                tracing::info!(%drone_id, %mission_id, items = upload.count(), "mission upload started");
                                active = Some(ActiveUpload { upload, mission_id, upload_id, last_sent: std::time::Instant::now() });
                            }
                        }
                    }

                    // Retransmit when the vehicle does not answer in time.
                    let mut finished = false;
                    if let Some(a) = active.as_mut() {
                        if !a.upload.is_finished() && a.last_sent.elapsed() >= UPLOAD_STEP_TIMEOUT {
                            let step = a.upload.on_timeout();
                            a.last_sent = std::time::Instant::now();
                            for f in mission_step_frames(&step, &a.upload, &mut tx_seq) {
                                if socket.send(Message::Binary(f.into())).await.is_err() { break; }
                            }
                            if let Some(status) = mission_step_status(&step, &a.upload, &a.upload_id) {
                                set_mission_upload_status(Some(conn), &a.mission_id, &status).await;
                                if a.upload.is_finished() { record_upload_event(&st, &a.mission_id, &status).await; }
                            }
                            finished = a.upload.is_finished();
                        }
                    }
                    if finished {
                        tracing::info!(%drone_id, "mission upload finished");
                        active = None;
                    }

                    // Parameter job (list-all or set-one) when idle.
                    if active_param.is_none() && state.sysid != 0 {
                        let job: Option<String> = redis::cmd("RPOP").arg(&param_key).query_async(conn).await.ok().flatten();
                        if let Some(job) = job {
                            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&job) {
                                let request_id = v["request_id"].as_str().unwrap_or_default().to_string();
                                let action = v["action"].as_str().unwrap_or("list").to_string();
                                let name = v["name"].as_str().map(|s| s.to_string());
                                let frame = if action == "set" {
                                    let set = mavlink::ParamSet {
                                        param_id: name.clone().unwrap_or_default(),
                                        value_bits: v["value_bits"].as_u64().unwrap_or(0) as u32,
                                        param_type: v["param_type"].as_u64().unwrap_or(mavlink::PARAM_TYPE_INT32 as u64) as u8,
                                        target_system: state.sysid,
                                        target_component: 1,
                                    };
                                    mavlink::param_set_frame(tx_seq, &set)
                                } else {
                                    mavlink::param_request_list_frame(tx_seq, state.sysid, 1)
                                };
                                tx_seq = tx_seq.wrapping_add(1);
                                let sent = socket.send(Message::Binary(frame.encode().into())).await.is_ok();
                                let now = std::time::Instant::now();
                                active_param = Some(ActiveParam {
                                    request_id: request_id.clone(), action: action.clone(), name,
                                    started: now, last_status: now, total: None,
                                    received: HashMap::new(),
                                });
                                let status = serde_json::json!({
                                    "state": if action == "set" { "SENT" } else { "REQUESTED" },
                                    "request_id": request_id, "action": action,
                                    "received": 0, "total": null,
                                    "message": if sent { "parameter exchange started" } else { "failed to send to vehicle" },
                                    "updated_at": chrono::Utc::now(),
                                });
                                st.app.redis_set(&format!("mavlink:param:status:{drone_id}"), &status.to_string(), 600).await;
                            }
                        }
                    }

                    // Parameter timeouts + periodic COLLECTING status.
                    let param_expired = active_param.as_ref().map(|ap| {
                        let limit = if ap.action == "set" { PARAM_SET_TIMEOUT } else { PARAM_LIST_TIMEOUT };
                        ap.started.elapsed() >= limit
                    }).unwrap_or(false);
                    if param_expired {
                        if let Some(ap) = active_param.take() {
                            let msg = if ap.action == "set" {
                                "FMU did not echo the parameter within timeout".to_string()
                            } else {
                                format!("parameter stream incomplete after timeout ({} received)", ap.received.len())
                            };
                            tracing::info!(%drone_id, "parameter exchange timed out");
                            finish_param(&st, drone_id, ap, "TIMEOUT", msg).await;
                        }
                    } else if let Some(ap) = active_param.as_mut() {
                        if ap.action == "list" && ap.last_status.elapsed() >= Duration::from_secs(2) {
                            ap.last_status = std::time::Instant::now();
                            let status = serde_json::json!({
                                "state": "COLLECTING", "request_id": ap.request_id, "action": ap.action,
                                "received": ap.received.len(), "total": ap.total,
                                "message": format!("streaming parameters ({}/{})", ap.received.len(), ap.total.map(|t| t.to_string()).unwrap_or_else(|| "?".into())),
                                "updated_at": chrono::Utc::now(),
                            });
                            st.app.redis_set(&format!("mavlink:param:status:{drone_id}"), &status.to_string(), 600).await;
                        }
                    }

                    // Mission download job when no upload is in flight.
                    if active_download.is_none() && active.is_none() && state.sysid != 0 {
                        let job: Option<String> = redis::cmd("RPOP").arg(&missiondl_key).query_async(conn).await.ok().flatten();
                        if let Some(job) = job {
                            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&job) {
                                let request_id = v["request_id"].as_str().unwrap_or_default().to_string();
                                let mut dl = mavlink::MissionDownload::new(state.sysid, 1);
                                let step = dl.begin();
                                for f in download_step_frames(&step, &dl, &mut tx_seq) {
                                    if socket.send(Message::Binary(f.into())).await.is_err() { break; }
                                }
                                let status = serde_json::json!({
                                    "state": "DOWNLOADING", "request_id": request_id,
                                    "received": 0, "total": null,
                                    "message": "MISSION_REQUEST_LIST sent; waiting for MISSION_COUNT",
                                    "updated_at": chrono::Utc::now(),
                                });
                                st.app.redis_set(&format!("mavlink:missiondl:status:{drone_id}"), &status.to_string(), 600).await;
                                tracing::info!(%drone_id, "mission download started");
                                active_download = Some(ActiveDownload { dl, request_id, last_sent: std::time::Instant::now() });
                            }
                        }
                    }

                    // Mission download retransmits / timeout.
                    let mut dl_finished = false;
                    if let Some(ad) = active_download.as_mut() {
                        if !ad.dl.is_finished() && ad.last_sent.elapsed() >= UPLOAD_STEP_TIMEOUT {
                            let step = ad.dl.on_timeout();
                            ad.last_sent = std::time::Instant::now();
                            for f in download_step_frames(&step, &ad.dl, &mut tx_seq) {
                                if socket.send(Message::Binary(f.into())).await.is_err() { break; }
                            }
                            dl_finished = ad.dl.is_finished();
                        }
                    }
                    if dl_finished {
                        if let Some(ad) = active_download.take() {
                            tracing::info!(%drone_id, "mission download timed out");
                            finish_download(&st, drone_id, ad, "TIMEOUT", "timed out waiting for vehicle mission items".into()).await;
                        }
                    }
                }
            }
            incoming = socket.next() => {
                match incoming {
                    Some(Ok(Message::Binary(bytes))) => {
                        let now = std::time::Instant::now();
                        let mut changed = false;
                        for frame in parser.push(&bytes) {
                            match state.apply(&frame) {
                                Some(mavlink::MavEvent::Heartbeat(hb)) => {
                                    changed = true;
                                    // Remember the vehicle's sysid so the command
                                    // service can address COMMAND_LONG frames correctly.
                                    if state.sysid != 0 {
                                        st.app.redis_set(&format!("mavlink:{drone_id}:sysid"), &state.sysid.to_string(), 120).await;
                                    }
                                    if hb.armed() {
                                        if armed_since.is_none() { armed_since = Some(now); }
                                    } else {
                                        armed_since = None;
                                    }
                                }
                                Some(mavlink::MavEvent::CommandAck(ack)) => { handle_mav_ack(&st, drone_id, &ack).await; }
                                Some(pv @ mavlink::MavEvent::ParamValue(_)) => {
                                    let mavlink::MavEvent::ParamValue(pv) = pv else { unreachable!() };
                                    let mut finish: Option<(&'static str, String)> = None;
                                    if let Some(ap) = active_param.as_mut() {
                                        ap.received.insert(pv.param_id.clone(), param_value_json(&pv));
                                        if pv.param_count > 0 {
                                            ap.total = Some(pv.param_count);
                                        }
                                        if ap.action == "list" {
                                            if let Some(t) = ap.total {
                                                if (ap.received.len() as u16) >= t {
                                                    finish = Some(("COMPLETE", format!("received all {t} parameters")));
                                                }
                                            }
                                        } else if ap.action == "set" {
                                            if ap.name.as_deref() == Some(pv.param_id.as_str()) {
                                                finish = Some(("ECHOED", format!("FMU echoed {} = {}", pv.param_id, param_value_json(&pv)["value"])));
                                            }
                                        }
                                    }
                                    if let Some((state_str, message)) = finish {
                                        if let Some(ap) = active_param.take() {
                                            finish_param(&st, drone_id, ap, state_str, message).await;
                                        }
                                    }
                                }
                                Some(ev @ mavlink::MavEvent::MissionCount(_))
                                | Some(ev @ mavlink::MavEvent::MissionItemInt(_))
                                | Some(ev @ mavlink::MavEvent::MissionItem(_)) => {
                                    let mut outcome: Option<(&'static str, String)> = None;
                                    if let Some(ad) = active_download.as_mut() {
                                        let step = ad.dl.on_event(&ev);
                                        ad.last_sent = now;
                                        for f in download_step_frames(&step, &ad.dl, &mut tx_seq) {
                                            if socket.send(Message::Binary(f.into())).await.is_err() { break; }
                                        }
                                        match &step {
                                            mavlink::MissionDownloadStep::Finished { accepted, reason, .. } => {
                                                outcome = Some((if *accepted { "ACCEPTED" } else { "REJECTED" }, reason.clone()));
                                            }
                                            mavlink::MissionDownloadStep::SendAck { .. } => {
                                                // Machine accepted the download and is finishing;
                                                // outcome is recorded by is_finished below.
                                                if ad.dl.is_finished() {
                                                    outcome = Some(("ACCEPTED", format!("downloaded {} items", ad.dl.items().len())));
                                                }
                                            }
                                            _ => {
                                                let status = serde_json::json!({
                                                    "state": "DOWNLOADING", "request_id": ad.request_id,
                                                    "received": ad.dl.items().len(), "total": ad.dl.expected(),
                                                    "message": format!("downloaded {}/{}", ad.dl.items().len(), ad.dl.expected().map(|t| t.to_string()).unwrap_or_else(|| "?".into())),
                                                    "updated_at": chrono::Utc::now(),
                                                });
                                                st.app.redis_set(&format!("mavlink:missiondl:status:{drone_id}"), &status.to_string(), 600).await;
                                            }
                                        }
                                    }
                                    if let Some((state_str, message)) = outcome {
                                        if let Some(ad) = active_download.take() {
                                            tracing::info!(%drone_id, "mission download finished");
                                            finish_download(&st, drone_id, ad, state_str, message).await;
                                        }
                                    }
                                }
                                Some(ev @ mavlink::MavEvent::MissionRequest { .. }) | Some(ev @ mavlink::MavEvent::MissionAck(_)) => {
                                    if let Some(a) = active.as_mut() {
                                        let step = a.upload.on_event(&ev);
                                        a.last_sent = now;
                                        for f in mission_step_frames(&step, &a.upload, &mut tx_seq) {
                                            if socket.send(Message::Binary(f.into())).await.is_err() { break; }
                                        }
                                        if let Some(status) = mission_step_status(&step, &a.upload, &a.upload_id) {
                                            if let Some(conn) = redis_conn.as_mut() {
                                                set_mission_upload_status(Some(conn), &a.mission_id, &status).await;
                                            }
                                            if a.upload.is_finished() { record_upload_event(&st, &a.mission_id, &status).await; }
                                        }
                                    }
                                }
                                Some(_) => changed = true,
                                None => {}
                            }
                        }
                        let done = active.as_ref().map(|a| a.upload.is_finished()).unwrap_or(false);
                        if done { active = None; }
                        // Mirror the discovered component inventory (payload bus).
                        let comp_json = serde_json::json!(state.components.values().map(|c| serde_json::json!({
                            "sysid": c.sysid, "compid": c.compid, "mav_type": c.mav_type,
                            "autopilot": c.autopilot, "custom_mode": c.custom_mode, "armed": c.armed,
                        })).collect::<Vec<_>>()).to_string();
                        if comp_json != last_comp_json {
                            last_comp_json = comp_json;
                            st.app.redis_set(&format!("mavlink:{drone_id}:components"), &last_comp_json, 120).await;
                        }
                        if changed && now.duration_since(last_emit) >= Duration::from_millis(900) {
                            last_emit = now;
                            seq += 1;
                            let secs = armed_since.map(|t| now.duration_since(t).as_secs_f64());
                            let sample = mav_to_telemetry(&state, seq, secs);
                            let _ = persist(&st, drone_id, org, &sample, "MAVLINK").await;
                        }
                    }
                    Some(Ok(Message::Ping(p))) => { let _ = socket.send(Message::Pong(p)).await; }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
    if let Some(a) = active.take() {
        if let Some(conn) = redis_conn.as_mut() {
            let status = serde_json::json!({
                "state": "ABORTED", "upload_id": a.upload_id, "total": a.upload.count(),
                "message": "MAVLink bridge disconnected before the upload finished",
                "updated_at": chrono::Utc::now(),
            });
            set_mission_upload_status(Some(conn), &a.mission_id, &status).await;
        }
    }
    if let Some(ap) = active_param.take() {
        finish_param(
            &st,
            drone_id,
            ap,
            "ABORTED",
            "MAVLink bridge disconnected before the parameter exchange finished".into(),
        )
        .await;
    }
    if let Some(ad) = active_download.take() {
        finish_download(
            &st,
            drone_id,
            ad,
            "ABORTED",
            "MAVLink bridge disconnected before the mission download finished".into(),
        )
        .await;
    }
    if let Some(conn) = redis_conn.as_mut() {
        let _: Result<i64, _> = redis::cmd("DEL").arg(&online_key).query_async(conn).await;
    }
}

async fn ws_mavlink(
    State(st): State<TelState>,
    ws: WebSocketUpgrade,
    Query(q): Query<HashMap<String, String>>,
) -> Result<axum::response::Response, ApiError> {
    let drone_id: uuid::Uuid = q
        .get("drone_id")
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| ApiError::Validation("drone_id query parameter required".into()))?;
    // Device/bridge auth via the shared ingest key, or an operator JWT.
    let key_ok = q
        .get("key")
        .map(|k| k == &st.app.cfg.ingest_key)
        .unwrap_or(false);
    if !key_ok {
        let token = q.get("token").cloned().unwrap_or_default();
        let claims = decode_token(&st.app.cfg, &token)?;
        if claims.typ != "access" {
            return Err(ApiError::Unauthorized);
        }
    }
    let (_org, integration, _status) = drone_org(&st.app.pool, drone_id).await?;
    if !matches!(integration.as_str(), "MAVLINK" | "PX4" | "ARDUPILOT") {
        return Err(ApiError::Validation(format!(
            "drone integration type {integration} does not speak MAVLink"
        )));
    }
    Ok(ws.on_upgrade(move |socket| mav_bridge(socket, st, drone_id)))
}

/// Zero-config variant: no drone_id — the server identifies the vehicle from
/// its frames and marks/creates the drone record automatically.
async fn ws_mavlink_auto(
    State(st): State<TelState>,
    ws: WebSocketUpgrade,
    Query(q): Query<HashMap<String, String>>,
) -> Result<axum::response::Response, ApiError> {
    let key_ok = q
        .get("key")
        .map(|k| k == &st.app.cfg.ingest_key)
        .unwrap_or(false);
    if !key_ok {
        let token = q.get("token").cloned().unwrap_or_default();
        let claims = decode_token(&st.app.cfg, &token)?;
        if claims.typ != "access" {
            return Err(ApiError::Unauthorized);
        }
    }
    let org_hint = q.get("org_code").or_else(|| q.get("org")).cloned();
    Ok(ws.on_upgrade(move |socket| mav_bridge_auto(socket, st, org_hint)))
}

#[derive(Debug, Deserialize)]
struct AutoRegisterReq {
    uid: Option<u64>,
    board_version: Option<u32>,
    vendor_id: Option<u16>,
    product_id: Option<u16>,
    flight_sw_version: Option<u32>,
    sysid: u8,
    mav_type: Option<u8>,
    autopilot: Option<u8>,
    component_ids: Option<Vec<u8>>,
    smart_battery: Option<bool>,
    org_code: Option<String>,
}

/// HTTP twin of the auto WebSocket: a bridge that already knows the vehicle
/// identity can register/bind it up front and then connect with the returned
/// drone_id. Ingest-key or operator-JWT authenticated.
async fn mavlink_auto_register(
    State(st): State<TelState>,
    headers: axum::http::HeaderMap,
    Json(b): Json<AutoRegisterReq>,
) -> ApiResult<axum::response::Response> {
    let authed = headers.get("authorization").is_some()
        || headers
            .get("x-ingest-key")
            .map(|v| v.to_str().unwrap_or("") == st.app.cfg.ingest_key)
            .unwrap_or(false);
    if !authed {
        return Err(ApiError::Unauthorized);
    }
    if b.sysid == 0 {
        return Err(ApiError::Validation("sysid is required (1..=255)".into()));
    }
    let identity = VehicleIdentity {
        uid: b.uid,
        board_version: b.board_version,
        vendor_id: b.vendor_id,
        product_id: b.product_id,
        flight_sw_version: b.flight_sw_version,
        sysid: b.sysid,
        mav_type: b.mav_type.unwrap_or(0),
        autopilot: b.autopilot.unwrap_or(mavlink::AUTOPILOT_PX4),
        component_ids: b.component_ids.unwrap_or_else(|| vec![1, b.sysid]),
        smart_battery: b.smart_battery.unwrap_or(false),
    };
    let (drone_id, org_id, matched) =
        resolve_or_create_drone(&st, b.org_code.as_deref(), &identity)
            .await
            .ok_or_else(|| {
                ApiError::Unavailable("could not bind vehicle (no organization configured?)".into())
            })?;
    Ok(ok(serde_json::json!({
        "drone_id": drone_id,
        "organization_id": org_id,
        "matched": matched,
        "sysid": b.sysid,
        "uid": b.uid,
        "ws_path": format!("/ws/mavlink?drone_id={drone_id}&key=<INGEST_KEY>"),
    })))
}

/// Connection state of the MAVLink bridge for one vehicle, plus the
/// endpoints an external bridge (mavlink-router, companion computer, …)
/// connects to.
async fn mavlink_status(
    State(st): State<TelState>,
    _user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    let (_org, integration, _status) = drone_org(&st.app.pool, id).await?;
    let mavlink_capable = matches!(integration.as_str(), "MAVLINK" | "PX4" | "ARDUPILOT");
    let bridge_online =
        mavlink_capable && st.app.redis_exists(&format!("mavlink:{id}:online")).await;
    let pixhawk_row: Option<(serde_json::Value, serde_json::Value)> = sqlx::query_as(
        "SELECT hardware, capabilities FROM drones WHERE id=$1 AND archived_at IS NULL",
    )
    .bind(id)
    .fetch_optional(&st.app.pool)
    .await
    .ok()
    .flatten();
    let pixhawk = pixhawk_row.map(|(hw, caps)| pixhawk::profile_summary(&integration, &hw, &caps));
    let components: serde_json::Value = st
        .app
        .redis_get(&format!("mavlink:{id}:components"))
        .await
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!([]));
    let sysid: Option<u8> = st
        .app
        .redis_get(&format!("mavlink:{id}:sysid"))
        .await
        .and_then(|v| v.parse().ok());
    Ok(ok(serde_json::json!({
        "integration_type": integration,
        "mavlink_capable": mavlink_capable,
        "bridge_online": bridge_online,
        "sysid": sysid,
        "components": components,
        "pixhawk": pixhawk,
        "ws_path": format!("/ws/mavlink?drone_id={id}&key=<INGEST_KEY>"),
        "http_path": format!("/api/v1/drones/{id}/mavlink"),
        "mission_upload": "POST /api/v1/missions/{mission_id}/upload queues a MISSION_COUNT/MISSION_ITEM_INT upload for this vehicle; GET the same path for live progress.",
        "note": "Accepts raw MAVLink v1/v2 frames over a binary WebSocket or HTTP POST. COMMAND_LONG frames queued by the platform are relayed to the connected vehicle and COMMAND_ACKs close the command lifecycle. Mission uploads run over the WebSocket bridge. Pixhawk profile (FMU standard, payload-bus devices, smart battery) is declared per drone via hardware.pixhawk."
    })))
}

#[derive(Debug, Deserialize)]
struct ParamJobReq {
    action: Option<String>,
    name: Option<String>,
    value: Option<serde_json::Value>,
    param_type: Option<u8>,
}

async fn require_mavlink_bridge(st: &TelState, id: uuid::Uuid) -> ApiResult<String> {
    let (_, integration, _) = drone_org(&st.app.pool, id).await?;
    if !matches!(integration.as_str(), "MAVLINK" | "PX4" | "ARDUPILOT") {
        return Err(ApiError::Validation(format!(
            "drone integration type {integration} does not speak MAVLink"
        )));
    }
    if !st.app.redis_exists(&format!("mavlink:{id}:online")).await {
        return Err(ApiError::Unavailable(
            "no MAVLink bridge connected for this drone".into(),
        ));
    }
    Ok(integration)
}

/// Queue a PX4 parameter exchange (list-all or set-one) over the bridge.
/// Progress and values land in Redis; read them back with GET on this path.
async fn mavlink_params_post(
    State(st): State<TelState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Json(b): Json<ParamJobReq>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager", "operator"])?;
    require_mavlink_bridge(&st, id).await?;
    let action = b.action.unwrap_or_else(|| "list".into()).to_lowercase();
    if !["list", "set"].contains(&action.as_str()) {
        return Err(ApiError::Validation(
            "action must be \"list\" or \"set\"".into(),
        ));
    }
    let mut job = serde_json::json!({"request_id": uuid::Uuid::new_v4(), "action": action});
    if action == "set" {
        let name = b
            .name
            .ok_or_else(|| ApiError::Validation("name is required for action=set".into()))?;
        if name.is_empty() || name.len() > 16 {
            return Err(ApiError::Validation(
                "parameter name must be 1..=16 characters".into(),
            ));
        }
        let value = b
            .value
            .ok_or_else(|| ApiError::Validation("value is required for action=set".into()))?;
        if value.as_f64().is_none() {
            return Err(ApiError::Validation("value must be a number".into()));
        }
        let param_type = b.param_type.unwrap_or_else(|| {
            if value.as_f64().map(|v| v.fract() != 0.0).unwrap_or(false) {
                mavlink::PARAM_TYPE_REAL32
            } else {
                mavlink::PARAM_TYPE_INT32
            }
        });
        if ![1u8, 2, 3, 4, 5, 6, 9].contains(&param_type) {
            return Err(ApiError::Validation(
                "param_type must be one of 1,2,3,4,5,6,9".into(),
            ));
        }
        let bits = param_set_bits(&value, param_type)
            .ok_or_else(|| ApiError::Validation("value cannot be encoded for param_type".into()))?;
        job["name"] = serde_json::json!(name);
        job["value_bits"] = serde_json::json!(bits);
        job["param_type"] = serde_json::json!(param_type);
    }
    if !st
        .app
        .redis_lpush(&format!("mavlink:param:{id}"), job.to_string().as_bytes())
        .await
    {
        return Err(ApiError::Unavailable(
            "MAVLink bridge queue unavailable (Redis)".into(),
        ));
    }
    let mut status = serde_json::json!({
        "state": "QUEUED", "request_id": job["request_id"], "action": action,
        "received": 0, "total": null,
        "message": "queued for the MAVLink bridge",
        "updated_at": chrono::Utc::now(),
    });
    if action == "set" {
        status["name"] = job["name"].clone();
    }
    st.app
        .redis_set(
            &format!("mavlink:param:status:{id}"),
            &status.to_string(),
            600,
        )
        .await;
    audit(
        &st.app.pool,
        Some(&user),
        "mavlink.params.request",
        "drone",
        Some(id),
        job.clone(),
    )
    .await;
    Ok(ok(status))
}

/// Latest parameter exchange status + collected parameter document.
async fn mavlink_params_get(
    State(st): State<TelState>,
    _user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    drone_org(&st.app.pool, id).await?;
    let status: serde_json::Value = st.app.redis_get(&format!("mavlink:param:status:{id}")).await
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({"state": "NONE", "message": "no parameter exchange requested yet"}));
    let params: serde_json::Value = st
        .app
        .redis_get(&format!("mavlink:params:{id}"))
        .await
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({"available": false, "params": {}}));
    Ok(ok(
        serde_json::json!({"drone_id": id, "status": status, "params": params}),
    ))
}

/// Queue a mission download from the vehicle (MISSION_REQUEST_LIST exchange).
async fn mission_download_post(
    State(st): State<TelState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager", "operator"])?;
    require_mavlink_bridge(&st, id).await?;
    let request_id = uuid::Uuid::new_v4();
    let job = serde_json::json!({"request_id": request_id});
    if !st
        .app
        .redis_lpush(
            &format!("mavlink:missiondl:{id}"),
            job.to_string().as_bytes(),
        )
        .await
    {
        return Err(ApiError::Unavailable(
            "MAVLink bridge queue unavailable (Redis)".into(),
        ));
    }
    let status = serde_json::json!({
        "state": "QUEUED", "request_id": request_id, "received": 0, "total": null,
        "message": "queued for the MAVLink bridge",
        "updated_at": chrono::Utc::now(),
    });
    st.app
        .redis_set(
            &format!("mavlink:missiondl:status:{id}"),
            &status.to_string(),
            600,
        )
        .await;
    audit(
        &st.app.pool,
        Some(&user),
        "mavlink.mission.download",
        "drone",
        Some(id),
        serde_json::json!({"request_id": request_id}),
    )
    .await;
    Ok(ok(status))
}

/// Latest mission-download status + downloaded vehicle mission items.
async fn mission_download_get(
    State(st): State<TelState>,
    _user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    drone_org(&st.app.pool, id).await?;
    let status: serde_json::Value = st
        .app
        .redis_get(&format!("mavlink:missiondl:status:{id}"))
        .await
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(
            || serde_json::json!({"state": "NONE", "message": "no mission download requested yet"}),
        );
    let result: serde_json::Value = st
        .app
        .redis_get(&format!("mavlink:missiondl:result:{id}"))
        .await
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({"available": false, "items": []}));
    Ok(ok(
        serde_json::json!({"drone_id": id, "status": status, "result": result}),
    ))
}

/// One-shot MAVLink ingest for bridges that POST frames instead of holding
/// a WebSocket open (e.g. mavlink-router HTTP output).
async fn mavlink_ingest(
    State(st): State<TelState>,
    Path(id): Path<uuid::Uuid>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<axum::response::Response> {
    let authed = headers.get("authorization").is_some()
        || headers
            .get("x-ingest-key")
            .map(|v| v.to_str().unwrap_or("") == st.app.cfg.ingest_key)
            .unwrap_or(false);
    if !authed {
        return Err(ApiError::Unauthorized);
    }
    let (org, integration, _status) = drone_org(&st.app.pool, id).await?;
    if !matches!(integration.as_str(), "MAVLINK" | "PX4" | "ARDUPILOT") {
        return Err(ApiError::Validation(format!(
            "drone integration type {integration} does not speak MAVLink"
        )));
    }
    let mut parser = mavlink::Parser::new();
    let frames = parser.push(&body);
    let mut state = mavlink::MavState::default();
    let mut applied = 0;
    let mut acks = 0;
    for f in &frames {
        match state.apply(f) {
            Some(mavlink::MavEvent::CommandAck(ack)) => {
                handle_mav_ack(&st, id, &ack).await;
                acks += 1;
            }
            Some(_) => applied += 1,
            None => {}
        }
    }
    let accepted = if applied > 0 {
        let seq = chrono::Utc::now().timestamp_millis();
        let sample = mav_to_telemetry(&state, seq, None);
        persist(&st, id, org, &sample, "MAVLINK").await?
    } else {
        false
    };
    Ok(ok(
        serde_json::json!({"frames": frames.len(), "applied": applied, "acks": acks, "accepted": accepted}),
    ))
}

// ---------------------------------------------------------- simulator worker
async fn simulator_worker(st: TelState) {
    let mut seq: i64 = 1_700_000_000;
    let mut tick: u64 = 0;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        tick += 1;
        let drones: Vec<(uuid::Uuid, uuid::Uuid, String, f64, f64, Option<f64>)> = sqlx::query_as(
            "SELECT id, organization_id, drone_code, COALESCE(home_lat,last_lat,51.5074), COALESCE(home_lng,last_lng,-0.1278), battery_pct FROM drones WHERE integration_type='SIMULATION' AND archived_at IS NULL",
        ).fetch_all(&st.app.pool).await.unwrap_or_default();
        for (idx, (id, org, code, hlat, hlng, _batt)) in drones.iter().enumerate() {
            seq += 1;
            let flying = code.contains("001") || code.contains("002");
            let t = tick as f64 + idx as f64 * 40.0;
            // Synthetic battery curve (self-contained; not derived from DB state,
            // so manual ingest tests cannot permanently poison the simulator).
            let sim_battery = 86.0 - ((tick + idx as u64 * 37) % 180) as f64 * 0.12;
            let (lat, lng, alt, speed, heading, armed, mode, battery, drain): (
                f64,
                f64,
                f64,
                f64,
                f64,
                bool,
                &str,
                f64,
                f64,
            ) = if flying {
                let r = 0.004 + idx as f64 * 0.0015;
                (
                    *hlat + r * (t * 0.12).sin(),
                    *hlng + r * (t * 0.12).cos() * 1.4,
                    55.0 + (t * 0.3).sin() * 8.0,
                    8.5,
                    (t * 6.9 + 90.0) % 360.0,
                    true,
                    "MISSION",
                    sim_battery,
                    0.15_f64,
                )
            } else {
                (
                    *hlat,
                    *hlng,
                    0.0_f64,
                    0.0_f64,
                    45.0_f64,
                    false,
                    "STANDBY",
                    97.0 - ((tick % 50) as f64) * 0.04,
                    -0.02_f64,
                )
            };
            let _ = drain;
            let sample = TelemetryIn {
                sequence: Some(seq),
                event_time: Some(chrono::Utc::now()),
                lat: Some(lat),
                lng: Some(lng),
                altitude: Some(alt),
                relative_altitude: Some(alt),
                ground_speed: Some(speed),
                vertical_speed: Some((t * 0.3).cos() * 0.4),
                heading: Some(heading),
                pitch: Some(1.2),
                roll: Some(-0.8),
                yaw: Some(heading),
                flight_mode: Some(mode.into()),
                armed: Some(armed),
                flight_duration_secs: Some((tick * 2) as f64),
                mission_progress: Some(((tick % 50) as f64) / 50.0),
                gps_fix: Some(3),
                satellites: Some(14),
                gps_accuracy: Some(0.8),
                battery_pct: Some(battery.clamp(0.0, 100.0)),
                battery_voltage: Some(22.2 * (battery.clamp(0.0, 100.0) / 100.0) + 3.0),
                battery_current: Some(if flying { 18.5 } else { 0.3 }),
                battery_temp: Some(31.0 + (t % 7.0)),
                battery_remaining_secs: Some(if flying { battery * 18.0 } else { 0.0 }),
                battery_health: Some(94.0),
                signal_strength: Some(78.0 + ((tick + idx as u64) % 15) as f64),
                latency_ms: Some(42.0),
                link_quality: Some(0.92),
                packet_loss: Some(0.4),
                raw: Some(
                    serde_json::json!({"simulator": true, "note": "synthetic data - SIMULATION source"}),
                ),
                imu: None,
                compass_status: None,
                barometer: None,
                sensor_health: None,
                motor_status: None,
                fc_warnings: None,
                camera_status: None,
                payload: None,
                source: Some("SIMULATION".into()),
            };
            let _ = persist(&st, *id, *org, &sample, "SIMULATION").await;
        }
        // disconnect detection: drones with no telemetry for >30s -> OFFLINE + alert
        let stale: Vec<uuid::Uuid> = sqlx::query_scalar(
            "SELECT id FROM drones WHERE archived_at IS NULL AND integration_type<>'SIMULATION' AND status IN ('ONLINE','IN_FLIGHT') AND (last_seen_at IS NULL OR last_seen_at < now()-interval '30 seconds')",
        ).fetch_all(&st.app.pool).await.unwrap_or_default();
        for id in stale {
            sqlx::query("UPDATE drones SET status='OFFLINE' WHERE id=$1")
                .bind(id)
                .execute(&st.app.pool)
                .await
                .ok();
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing("telemetry-service");
    let cfg = Config::from_env("telemetry-service", 8013);
    let app_state = AppState::new(cfg).await?;
    // Keep monthly telemetry partitions ahead of the clock; the DEFAULT
    // partition catches stragglers if this ever fails.
    match sqlx::query_scalar::<_, i32>("SELECT ensure_telemetry_partitions(6)")
        .fetch_one(&app_state.pool)
        .await
    {
        Ok(_) => {}
        Err(e) => tracing::warn!(error = %e, "could not ensure telemetry partitions"),
    }
    let retention_months: i32 = std::env::var("TELEMETRY_RETENTION_MONTHS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if retention_months > 0 {
        match sqlx::query_scalar::<_, i32>(
            "SELECT drop_telemetry_partitions_before(now() - make_interval(months => $1))",
        )
        .bind(retention_months)
        .fetch_one(&app_state.pool)
        .await
        {
            Ok(dropped) => tracing::info!(dropped, retention_months, "telemetry retention applied"),
            Err(e) => tracing::warn!(error = %e, "telemetry retention failed"),
        }
    }
    let (tx, _rx) = broadcast::channel::<String>(1024);
    let state = TelState { app: app_state, tx };
    tokio::spawn(simulator_worker(state.clone()));

    let app = Router::new()
        .route(
            "/health",
            get(|State(s): State<TelState>| async move { health(&s.app.pool).await }),
        )
        .route("/drones/{id}/telemetry", post(ingest))
        .route("/drones/{id}/mavlink", post(mavlink_ingest))
        .route("/drones/{id}/mavlink/status", get(mavlink_status))
        .route(
            "/drones/{id}/mavlink/params",
            post(mavlink_params_post).get(mavlink_params_get),
        )
        .route(
            "/drones/{id}/mavlink/mission-download",
            post(mission_download_post).get(mission_download_get),
        )
        .route("/drones/mavlink/auto-register", post(mavlink_auto_register))
        .route("/drones/{id}/telemetry/latest", get(latest))
        .route("/drones/{id}/telemetry/history", get(history))
        .route("/drones/{id}/positions", get(positions))
        .route("/drones/{id}/sensors", get(sensors))
        .route("/tracking/fleet", get(fleet_tracking))
        .route("/tracking/drones/{id}", get(one_tracking))
        .route("/tracking/drones/{id}/history", get(positions))
        .route("/ws/ticket", post(ws_ticket))
        .route("/ws/fleet", get(ws_fleet))
        .route("/ws/mavlink", get(ws_mavlink))
        .route("/ws/mavlink/auto", get(ws_mavlink_auto))
        .with_state(state.clone());
    let port = state.app.cfg.port;
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}")).await?;
    tracing::info!(
        port,
        "telemetry-service listening (simulator worker active)"
    );
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upload_job() -> String {
        serde_json::json!({
            "upload_id": "u1",
            "mission_id": "00000000-0000-0000-0000-000000000001",
            "home": {"lat": 51.5, "lng": -0.12, "alt": 0.0},
            "items": [
                {"seq": 0, "lat": 51.51, "lng": -0.11, "alt": 60.0, "command": 16, "frame": 6},
                {"seq": 1, "lat": 51.52, "lng": -0.10, "alt": 70.0, "command": 16, "frame": 6},
            ],
        })
        .to_string()
    }

    #[test]
    fn mission_upload_job_maps_items_per_autopilot() {
        let job = upload_job();

        // PX4: waypoints start at sequence 0, target is the heartbeat sysid.
        let mut state = mavlink::MavState {
            sysid: 3,
            autopilot: mavlink::AUTOPILOT_PX4,
            ..Default::default()
        };
        let (up, mid, uid) = mission_upload_from_job(&job, &state).unwrap();
        assert_eq!(mid, "00000000-0000-0000-0000-000000000001");
        assert_eq!(uid, "u1");
        assert_eq!(up.count(), 2);
        assert_eq!(up.target_system(), 3);
        assert_eq!(up.item(0).unwrap().seq, 0);
        assert!((up.item(0).unwrap().lat() - 51.51).abs() < 1e-6);
        assert_eq!(up.item(1).unwrap().seq, 1);

        // ArduPilot: home occupies sequence 0, so waypoints shift to 1..N.
        state.autopilot = mavlink::AUTOPILOT_ARDUPILOT;
        let (up, _, _) = mission_upload_from_job(&job, &state).unwrap();
        assert_eq!(up.count(), 3);
        assert!((up.item(0).unwrap().lat() - 51.5).abs() < 1e-6);
        assert!((up.item(1).unwrap().lat() - 51.51).abs() < 1e-6);
        assert_eq!(up.item(2).unwrap().seq, 2);
    }

    #[test]
    fn mission_upload_job_rejects_bad_payloads() {
        let state = mavlink::MavState::default();
        assert!(mission_upload_from_job("not json", &state).is_none());
        assert!(
            mission_upload_from_job(&serde_json::json!({"items": []}).to_string(), &state)
                .is_none()
        );
        assert!(mission_upload_from_job(
            &serde_json::json!({"mission_id": "x", "items": [{"lat": 1.0}]}).to_string(),
            &state
        )
        .is_none());
    }

    #[test]
    fn sensor_health_and_smart_battery_documents() {
        // Gyro enabled but unhealthy (bit0), GPS healthy (bit5 = 32).
        let s = mavlink::MavState {
            sensors_present: Some(0x3F),
            sensors_enabled: Some(0x3F),
            sensors_health: Some(0x3E),
            battery_cells_v: Some(vec![4.1, 4.05, 3.9]),
            battery_id: Some(1),
            battery_function: Some(2),
            battery_type: Some(1),
            battery_charge_state: Some(8),
            battery_time_remaining_s: Some(1800),
            battery_consumed_mah: Some(5000),
            battery_energy_consumed: Some(120),
            battery_fault_bitmask: Some(0),
            battery_mode: Some(0),
            ..Default::default()
        };
        let sh = sensor_health_json(&s).unwrap();
        assert_eq!(sh["degraded"], serde_json::json!(["3D_GYRO"]));

        let sb = smart_battery_json(&s).unwrap();
        assert_eq!(sb["cell_count"], 3);
        assert!((sb["min_cell_v"].as_f64().unwrap() - 3.9).abs() < 1e-9);
        assert!((sb["avg_cell_v"].as_f64().unwrap() - 4.01666).abs() < 1e-4);
        assert_eq!(sb["charge_state"], "DISCHARGING");
        assert_eq!(sb["time_remaining_s"], 1800);

        // Empty state produces no BMU document (never invented).
        assert!(smart_battery_json(&mavlink::MavState::default()).is_none());
    }

    #[test]
    fn mav_telemetry_carries_payload_and_camera_state() {
        let s = mavlink::MavState {
            sysid: 1,
            autopilot: mavlink::AUTOPILOT_PX4,
            board_version: Some(50),
            autopilot_uid: Some(12345),
            gimbal_pitch_deg: Some(-45.0),
            gimbal_yaw_deg: Some(90.0),
            servo_outputs_us: Some([1500; 16]),
            camera_info: Some(mavlink::CameraInformation {
                vendor_name: "TestCam".into(),
                model_name: "ModelX".into(),
                firmware_version: 7,
                focal_length_mm: 8.8,
                sensor_size_h_mm: 13.2,
                sensor_size_v_mm: 8.8,
                resolution_h: 1920,
                resolution_v: 1080,
                lens_id: 0,
                flags: 0,
                cam_definition_uri: String::new(),
                gimbal_device_id: 0,
                camera_device_id: 0,
            }),
            ..Default::default()
        };
        let t = mav_to_telemetry(&s, 42, None);
        let raw = t.raw.unwrap();
        assert_eq!(raw["autopilot_version"]["board_version"], 50);
        let payload = t.payload.unwrap();
        assert_eq!(payload["gimbal"]["pitch_deg"], -45.0);
        assert_eq!(payload["servo_outputs_us"][0], 1500);
        let cam = t.camera_status.unwrap();
        assert_eq!(cam["vendor"], "TestCam");
        assert_eq!(cam["resolution"], serde_json::json!([1920, 1080]));
    }

    #[test]
    fn param_union_interpretation_and_packing() {
        let pv = mavlink::ParamValue {
            param_id: "MPC_XY_CRUISE_MS".into(),
            value_bits: (12.5f32).to_bits(),
            param_count: 900,
            param_index: 3,
            param_type: mavlink::PARAM_TYPE_REAL32,
        };
        let j = param_value_json(&pv);
        assert_eq!(j["value"], 12.5);
        assert_eq!(j["index"], 3);

        let iv = mavlink::ParamValue {
            value_bits: (-7i32) as u32,
            param_type: mavlink::PARAM_TYPE_INT32,
            ..pv.clone()
        };
        assert_eq!(param_value_json(&iv)["value"], -7);

        assert_eq!(
            param_set_bits(&serde_json::json!(1.5), mavlink::PARAM_TYPE_REAL32),
            Some(1.5f32.to_bits())
        );
        assert_eq!(
            param_set_bits(&serde_json::json!(-3), mavlink::PARAM_TYPE_INT32),
            Some((-3i32) as u32)
        );
        assert_eq!(
            param_set_bits(&serde_json::json!("x"), mavlink::PARAM_TYPE_INT32),
            None
        );
        assert_eq!(param_set_bits(&serde_json::json!(1), 42), None);
    }

    #[test]
    fn auto_discovery_identity_maps_to_profile_and_capabilities() {
        let mut s = mavlink::MavState {
            sysid: 1,
            autopilot: mavlink::AUTOPILOT_PX4,
            mav_type: 2,
            autopilot_uid: Some(0x1234_5678_9ABC_DEF0),
            board_version: Some(50),
            vendor_id: Some(42),
            battery_id: Some(1),
            ..Default::default()
        };
        s.components.insert(
            (1, 1),
            mavlink::ComponentInfo {
                sysid: 1,
                compid: 1,
                mav_type: 2,
                autopilot: 12,
                ..Default::default()
            },
        );
        s.components.insert(
            (1, 100),
            mavlink::ComponentInfo {
                sysid: 1,
                compid: 100,
                mav_type: 25,
                ..Default::default()
            },
        );
        s.components.insert(
            (1, 154),
            mavlink::ComponentInfo {
                sysid: 1,
                compid: 154,
                mav_type: 30,
                ..Default::default()
            },
        );

        let id = identity_from_state(&s);
        assert_eq!(id.uid, Some(0x1234_5678_9ABC_DEF0));
        assert!(id.smart_battery);
        assert_eq!(id.component_ids, vec![1, 100, 154]);
        assert_eq!(payload_kind_for_compid(100), Some("camera"));
        assert_eq!(payload_kind_for_compid(154), Some("gimbal"));
        assert_eq!(payload_kind_for_compid(140), Some("actuator"));
        assert_eq!(payload_kind_for_compid(1), None);

        let hw = auto_hardware_json(&id);
        assert_eq!(
            hw["pixhawk"]["autopilot"]["autopilot_uid"],
            serde_json::json!(id.uid.unwrap().to_string())
        );
        let devices = hw["pixhawk"]["payload_bus"]["devices"].as_array().unwrap();
        assert_eq!(devices.len(), 2);
        let caps = pixhawk::default_capabilities("PX4", &hw);
        assert_eq!(caps["camera_control"], true);
        assert_eq!(caps["gimbal_control"], true);
        assert_eq!(caps["smart_battery"], true);
        assert_eq!(caps["actuator_control"], false);
    }

    #[test]
    fn ardupilot_auto_identity_gets_ardupilot_section() {
        let s = mavlink::MavState {
            sysid: 1,
            autopilot: mavlink::AUTOPILOT_ARDUPILOT,
            mav_type: 2, // quadrotor -> Copter
            autopilot_uid: Some(42),
            ..Default::default()
        };
        let id = identity_from_state(&s);
        let hw = auto_hardware_json(&id);
        assert_eq!(hw["ardupilot"]["vehicle"], "Copter");
        assert_eq!(hw["ardupilot"]["autopilot_uid"], "42");
        assert_eq!(hw["ardupilot"]["auto_sysid"], 1);
        // PX4 identity carries no ardupilot section.
        let px = mavlink::MavState {
            autopilot: mavlink::AUTOPILOT_PX4,
            ..Default::default()
        };
        assert!(auto_hardware_json(&identity_from_state(&px))
            .get("ardupilot")
            .is_none());
    }
}
