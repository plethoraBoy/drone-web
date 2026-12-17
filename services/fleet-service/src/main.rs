//! Drone fleet service: registration, profiles, hardware inventory,
//! capabilities, assignments, status history.

use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Router,
};
use platform_core::*;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use std::collections::HashMap;

#[derive(Debug, FromRow, Serialize)]
struct DroneRow {
    id: uuid::Uuid,
    drone_code: String,
    serial_number: String,
    name: String,
    manufacturer: String,
    model: String,
    category: String,
    registration_number: String,
    organization_id: uuid::Uuid,
    team_id: Option<uuid::Uuid>,
    assigned_operator_id: Option<uuid::Uuid>,
    status: String,
    health_status: String,
    maintenance_status: String,
    flight_mode: Option<String>,
    current_mission_id: Option<uuid::Uuid>,
    firmware_version: String,
    hardware_version: String,
    integration_type: String,
    hardware: serde_json::Value,
    capabilities: serde_json::Value,
    #[serde(skip_serializing)]
    #[allow(dead_code)]
    configuration: serde_json::Value,
    home_lat: Option<f64>,
    home_lng: Option<f64>,
    last_lat: Option<f64>,
    last_lng: Option<f64>,
    last_altitude: Option<f64>,
    battery_pct: Option<f64>,
    signal_strength: Option<f64>,
    last_seen_at: Option<chrono::DateTime<chrono::Utc>>,
    total_flight_hours: f64,
    total_flights: i32,
    purchase_date: Option<chrono::NaiveDate>,
    warranty_until: Option<chrono::NaiveDate>,
    archived_at: Option<chrono::DateTime<chrono::Utc>>,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
}

const COLS: &str = "id,drone_code,serial_number,name,manufacturer,model,category,registration_number,organization_id,team_id,assigned_operator_id,status,health_status,maintenance_status,flight_mode,current_mission_id,firmware_version,hardware_version,integration_type,hardware,capabilities,configuration,home_lat,home_lng,last_lat,last_lng,last_altitude,battery_pct,signal_strength,last_seen_at,total_flight_hours,total_flights,purchase_date,warranty_until,archived_at,created_at,updated_at";

#[derive(Debug, Deserialize)]
struct DroneReq {
    drone_code: Option<String>,
    serial_number: Option<String>,
    name: Option<String>,
    manufacturer: Option<String>,
    model: Option<String>,
    category: Option<String>,
    registration_number: Option<String>,
    team_id: Option<uuid::Uuid>,
    assigned_operator_id: Option<uuid::Uuid>,
    firmware_version: Option<String>,
    hardware_version: Option<String>,
    integration_type: Option<String>,
    integration_endpoint: Option<String>,
    hardware: Option<serde_json::Value>,
    capabilities: Option<serde_json::Value>,
    configuration: Option<serde_json::Value>,
    home_lat: Option<f64>,
    home_lng: Option<f64>,
    purchase_date: Option<chrono::NaiveDate>,
    warranty_until: Option<chrono::NaiveDate>,
    status: Option<String>,
}

async fn org_drone(s: &AppState, user: &AuthUser, id: uuid::Uuid) -> ApiResult<DroneRow> {
    sqlx::query_as(&format!(
        "SELECT {COLS} FROM drones WHERE id=$1 AND organization_id=$2 AND archived_at IS NULL"
    ))
    .bind(id)
    .bind(user.org_id)
    .fetch_optional(&s.pool)
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?
    .ok_or(ApiError::NotFound)
}

/// Team and operator references must belong to the same organization as the
/// drone; otherwise a drone could be handed to another tenant's user/team.
async fn ensure_org_refs(
    s: &AppState,
    org: uuid::Uuid,
    team: Option<uuid::Uuid>,
    operator: Option<uuid::Uuid>,
) -> ApiResult<()> {
    if let Some(t) = team {
        let found: Option<uuid::Uuid> =
            sqlx::query_scalar("SELECT id FROM teams WHERE id=$1 AND organization_id=$2")
                .bind(t)
                .bind(org)
                .fetch_optional(&s.pool)
                .await
                .map_err(|e| ApiError::Internal(e.to_string()))?;
        if found.is_none() {
            return Err(ApiError::Validation(
                "team does not belong to this organization".into(),
            ));
        }
    }
    if let Some(o) = operator {
        let found: Option<uuid::Uuid> =
            sqlx::query_scalar("SELECT id FROM users WHERE id=$1 AND organization_id=$2")
                .bind(o)
                .bind(org)
                .fetch_optional(&s.pool)
                .await
                .map_err(|e| ApiError::Internal(e.to_string()))?;
        if found.is_none() {
            return Err(ApiError::Validation(
                "assigned operator does not belong to this organization".into(),
            ));
        }
    }
    Ok(())
}

async fn list(
    State(s): State<AppState>,
    user: AuthUser,
    Query(p): Query<PageParams>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<axum::response::Response> {
    let search = format!("%{}%", p.q.clone().unwrap_or_default());
    let status = p
        .status
        .clone()
        .unwrap_or_else(|| q.get("status").cloned().unwrap_or_default());
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM drones WHERE organization_id=$1 AND archived_at IS NULL AND ($2='%%' OR name ILIKE $2 OR drone_code ILIKE $2 OR serial_number ILIKE $2 OR manufacturer ILIKE $2 OR model ILIKE $2) AND ($3='' OR status=$3)",
    ).bind(user.org_id).bind(&search).bind(&status).fetch_one(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let rows: Vec<DroneRow> = sqlx::query_as(&format!(
        "SELECT {COLS} FROM drones WHERE organization_id=$1 AND archived_at IS NULL AND ($2='%%' OR name ILIKE $2 OR drone_code ILIKE $2 OR serial_number ILIKE $2 OR manufacturer ILIKE $2 OR model ILIKE $2) AND ($3='' OR status=$3) ORDER BY name LIMIT $4 OFFSET $5"
    )).bind(user.org_id).bind(&search).bind(&status).bind(p.size()).bind(p.offset())
      .fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(paged(rows, total, &p))
}

/// Normalize a Pixhawk FMU registration to the PX4 integration type (Pixhawk
/// is the hardware standard; PX4 is the firmware that runs on it).
fn normalize_integration(raw: &str) -> String {
    let up = raw.trim().to_uppercase();
    if up == "PIXHAWK" {
        "PX4".to_string()
    } else {
        up
    }
}

/// Validate the declared Pixhawk profile inside a `hardware` JSON object.
fn validate_hardware_pixhawk(hardware: &serde_json::Value) -> ApiResult<()> {
    if let Some(px) = hardware.get("pixhawk") {
        pixhawk::validate_profile(px).map_err(ApiError::Validation)?;
    }
    if let Some(ap) = hardware.get("ardupilot") {
        ardupilot::validate_profile(ap).map_err(ApiError::Validation)?;
    }
    Ok(())
}

async fn create(
    State(s): State<AppState>,
    user: AuthUser,
    Json(b): Json<DroneReq>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager"])?;
    ensure_org_refs(&s, user.org_id, b.team_id, b.assigned_operator_id).await?;
    let code = b
        .drone_code
        .ok_or(ApiError::Validation("drone_code required".into()))?;
    let serial = b
        .serial_number
        .ok_or(ApiError::Validation("serial_number required".into()))?;
    let name = b.name.ok_or(ApiError::Validation("name required".into()))?;
    let integration = normalize_integration(
        &b.integration_type
            .clone()
            .unwrap_or_else(|| "MANUAL".into()),
    );
    let hardware_json = b.hardware.clone().unwrap_or_else(|| serde_json::json!({}));
    validate_hardware_pixhawk(&hardware_json)?;
    let caps = b
        .capabilities
        .clone()
        .unwrap_or_else(|| pixhawk::default_capabilities(&integration, &hardware_json));
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO drones (organization_id,team_id,assigned_operator_id,drone_code,serial_number,name,manufacturer,model,category,registration_number,firmware_version,hardware_version,integration_type,integration_endpoint,hardware,capabilities,configuration,home_lat,home_lng,purchase_date,warranty_until) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21) RETURNING id",
    ).bind(user.org_id).bind(b.team_id).bind(b.assigned_operator_id).bind(&code).bind(&serial).bind(&name)
     .bind(b.manufacturer.unwrap_or_default()).bind(b.model.unwrap_or_default())
     .bind(b.category.unwrap_or_else(|| "multi-rotor".into())).bind(b.registration_number.unwrap_or_default())
     .bind(b.firmware_version.unwrap_or_default()).bind(b.hardware_version.unwrap_or_default())
     .bind(&integration).bind(&b.integration_endpoint)
     .bind(hardware_json).bind(caps.clone())
     .bind(b.configuration.unwrap_or_else(|| serde_json::json!({})))
     .bind(b.home_lat).bind(b.home_lng).bind(b.purchase_date).bind(b.warranty_until)
     .fetch_one(&s.pool).await.map_err(|e| ApiError::Conflict(e.to_string()))?;
    sqlx::query("INSERT INTO drone_capabilities (drone_id,capabilities) VALUES ($1,$2) ON CONFLICT (drone_id) DO UPDATE SET capabilities=EXCLUDED.capabilities")
        .bind(id).bind(caps).execute(&s.pool).await.ok();
    sqlx::query("INSERT INTO drone_status_history (drone_id,status,detail) VALUES ($1,'OFFLINE','registered')")
        .bind(id).execute(&s.pool).await.ok();
    audit(
        &s.pool,
        Some(&user),
        "drone.create",
        "drone",
        Some(id),
        serde_json::json!({"code": code}),
    )
    .await;
    let row = org_drone(&s, &user, id).await?;
    Ok(created(row))
}

async fn get_one(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    Ok(ok(org_drone(&s, &user, id).await?))
}

async fn patch(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Json(b): Json<DroneReq>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager"])?;
    org_drone(&s, &user, id).await?;
    ensure_org_refs(&s, user.org_id, b.team_id, b.assigned_operator_id).await?;
    if let Some(st) = &b.status {
        // Connectivity is derived from verified telemetry, never set by hand.
        if !matches!(st.as_str(), "MAINTENANCE" | "OFFLINE") {
            return Err(ApiError::Validation("status can only be set to MAINTENANCE or OFFLINE here; flight states come from telemetry".into()));
        }
    }
    if let Some(hw) = &b.hardware {
        validate_hardware_pixhawk(hw)?;
    }
    let integration = b.integration_type.as_deref().map(normalize_integration);
    sqlx::query(
        "UPDATE drones SET name=COALESCE($1,name), manufacturer=COALESCE($2,manufacturer), model=COALESCE($3,model), category=COALESCE($4,category), \
         registration_number=COALESCE($5,registration_number), team_id=COALESCE($6,team_id), assigned_operator_id=COALESCE($7,assigned_operator_id), \
         firmware_version=COALESCE($8,firmware_version), hardware_version=COALESCE($9,hardware_version), integration_type=COALESCE($10,integration_type), \
         hardware=COALESCE($11,hardware), capabilities=COALESCE($12,capabilities), configuration=COALESCE($13,configuration), \
         home_lat=COALESCE($14,home_lat), home_lng=COALESCE($15,home_lng), status=COALESCE($16,status), updated_at=now() WHERE id=$17",
    ).bind(&b.name).bind(&b.manufacturer).bind(&b.model).bind(&b.category).bind(&b.registration_number)
     .bind(b.team_id).bind(b.assigned_operator_id).bind(&b.firmware_version).bind(&b.hardware_version)
     .bind(&integration).bind(&b.hardware).bind(&b.capabilities).bind(&b.configuration)
     .bind(b.home_lat).bind(b.home_lng).bind(&b.status).bind(id)
     .execute(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    if let Some(caps) = &b.capabilities {
        sqlx::query(
            "UPDATE drone_capabilities SET capabilities=$1, updated_at=now() WHERE drone_id=$2",
        )
        .bind(caps)
        .bind(id)
        .execute(&s.pool)
        .await
        .ok();
    }
    audit(
        &s.pool,
        Some(&user),
        "drone.update",
        "drone",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(ok(org_drone(&s, &user, id).await?))
}

async fn archive(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager"])?;
    org_drone(&s, &user, id).await?;
    sqlx::query("UPDATE drones SET archived_at=now(), status='ARCHIVED' WHERE id=$1")
        .bind(id)
        .execute(&s.pool)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    audit(
        &s.pool,
        Some(&user),
        "drone.archive",
        "drone",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(no_content())
}

/// Bring an archived drone back into the active fleet. Archived rows are
/// invisible to every other endpoint, so this is the only way back.
async fn restore(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager"])?;
    let res = sqlx::query(
        "UPDATE drones SET archived_at=NULL, status='OFFLINE', updated_at=now() WHERE id=$1 AND organization_id=$2 AND archived_at IS NOT NULL",
    )
    .bind(id)
    .bind(user.org_id)
    .execute(&s.pool)
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?;
    if res.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    sqlx::query("INSERT INTO drone_status_history (drone_id,status,detail) VALUES ($1,'OFFLINE','restored from archive')")
        .bind(id)
        .execute(&s.pool)
        .await
        .ok();
    audit(
        &s.pool,
        Some(&user),
        "drone.restore",
        "drone",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(ok(org_drone(&s, &user, id).await?))
}

async fn capabilities(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    let d = org_drone(&s, &user, id).await?;
    Ok(ok(
        serde_json::json!({"drone_id": id, "integration_type": d.integration_type, "capabilities": d.capabilities}),
    ))
}

async fn health_of(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    let d = org_drone(&s, &user, id).await?;
    let latest: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(t) FROM (SELECT battery_pct,battery_voltage,battery_temp,battery_remaining_secs,battery_health,gps_fix,satellites,signal_strength,link_quality,raw,event_time FROM telemetry_events WHERE drone_id=$1 ORDER BY event_time DESC LIMIT 1) t",
    ).bind(id).fetch_optional(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(serde_json::json!({
        "drone_id": id, "health_status": d.health_status, "maintenance_status": d.maintenance_status,
        "status": d.status, "last_seen_at": d.last_seen_at, "latest_telemetry": latest
    })))
}

async fn history(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Query(p): Query<PageParams>,
) -> ApiResult<axum::response::Response> {
    org_drone(&s, &user, id).await?;
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(h) FROM (SELECT id,status,detail,created_at FROM drone_status_history WHERE drone_id=$1 ORDER BY created_at DESC LIMIT $2 OFFSET $3) h",
    ).bind(id).bind(p.size()).bind(p.offset()).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let sessions: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(f) FROM (SELECT id,started_at,ended_at,distance_m,max_altitude,status,source FROM flight_sessions WHERE drone_id=$1 ORDER BY started_at DESC LIMIT 50) f",
    ).bind(id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(
        serde_json::json!({"status_history": rows, "flight_sessions": sessions}),
    ))
}

async fn hardware_list(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    org_drone(&s, &user, id).await?;
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(h) FROM (SELECT id,kind,name,details FROM drone_hardware WHERE drone_id=$1 ORDER BY kind) h",
    ).bind(id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

#[derive(Deserialize)]
struct HardwareReq {
    kind: String,
    name: Option<String>,
    details: Option<serde_json::Value>,
}

/// Hardware component kinds understood by the fleet registry, including the
/// three Pixhawk standard areas (FMU/autopilot, payload devices, BMU).
const HARDWARE_KINDS: &[&str] = &[
    "flight_controller",
    "autopilot",
    "fmu",
    "gps",
    "imu",
    "compass",
    "motor",
    "esc",
    "battery",
    "bmu",
    "camera",
    "gimbal",
    "actuator",
    "gripper",
    "payload",
    "sensor",
    "comms",
];

async fn hardware_upsert(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Json(b): Json<HardwareReq>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager"])?;
    org_drone(&s, &user, id).await?;
    let kind = b.kind.trim().to_lowercase();
    if !HARDWARE_KINDS.contains(&kind.as_str()) {
        return Err(ApiError::Validation(format!(
            "unsupported hardware kind '{}' (expected one of {})",
            b.kind,
            HARDWARE_KINDS.join(", ")
        )));
    }
    // Light Pixhawk validation for bus devices / BMU / FMU records.
    if let Some(details) = &b.details {
        if let Some(cid) = details.get("component_id").and_then(|v| v.as_u64()) {
            if cid == 0 || cid > 250 {
                return Err(ApiError::Validation("component_id must be 1..=250".into()));
            }
        }
        if let Some(std) = details.get("standard").and_then(|v| v.as_str()) {
            if matches!(kind.as_str(), "fmu" | "autopilot" | "flight_controller")
                && !pixhawk::AUTOPILOT_STANDARDS.contains(&std)
            {
                return Err(ApiError::Validation(format!(
                    "autopilot standard must be one of {}",
                    pixhawk::AUTOPILOT_STANDARDS.join(", ")
                )));
            }
        }
        if matches!(kind.as_str(), "battery" | "bmu") {
            if let Some(cells) = details.get("cells").and_then(|v| v.as_u64()) {
                if cells > 32 {
                    return Err(ApiError::Validation("battery cells must be 0..=32".into()));
                }
            }
        }
    }
    sqlx::query("INSERT INTO drone_hardware (drone_id,kind,name,details) VALUES ($1,$2,$3,$4) ON CONFLICT (drone_id,kind,name) DO UPDATE SET details=EXCLUDED.details")
        .bind(id).bind(&kind).bind(b.name.unwrap_or_default()).bind(b.details.unwrap_or_else(|| serde_json::json!({})))
        .execute(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    audit(
        &s.pool,
        Some(&user),
        "drone.hardware.update",
        "drone",
        Some(id),
        serde_json::json!({"kind": kind}),
    )
    .await;
    Ok(ok(serde_json::json!({"ok": true})))
}

/// Declared Pixhawk build for a drone: FMU standard, payload-bus devices and
/// smart battery, merged with the component registry rows. Undeclared areas
/// report `declared: false` — the platform never invents hardware.
async fn pixhawk_profile(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    let d = org_drone(&s, &user, id).await?;
    let devices: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(h) FROM (SELECT id,kind,name,details FROM drone_hardware WHERE drone_id=$1 ORDER BY kind, name) h",
    ).bind(id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let mut summary = pixhawk::profile_summary(&d.integration_type, &d.hardware, &d.capabilities);
    summary["drone_id"] = serde_json::json!(id);
    summary["devices"] = serde_json::json!(devices);
    // Live payload-bus inventory discovered by the MAVLink bridge (HEARTBEATs).
    let live_components: serde_json::Value = s
        .redis_get(&format!("mavlink:{id}:components"))
        .await
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_else(|| serde_json::json!([]));
    summary["live_components"] = live_components;
    summary["bridge_sysid"] = s
        .redis_get(&format!("mavlink:{id}:sysid"))
        .await
        .and_then(|v| v.parse::<u8>().ok())
        .map(|v| serde_json::json!(v))
        .unwrap_or(serde_json::Value::Null);
    Ok(ok(summary))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing("fleet-service");
    let cfg = Config::from_env("fleet-service", 8012);
    let state = AppState::new(cfg).await?;
    seed::seed_demo(&state).await;
    seed::seed_sim_drones(&state).await;

    let app = Router::new()
        .route(
            "/health",
            get(|State(s): State<AppState>| async move { health(&s.pool).await }),
        )
        .route("/drones", get(list).post(create))
        .route("/drones/{id}", get(get_one).patch(patch).delete(archive))
        .route("/drones/{id}/restore", post(restore))
        .route("/drones/{id}/capabilities", get(capabilities))
        .route("/drones/{id}/health", get(health_of))
        .route("/drones/{id}/history", get(history))
        .route(
            "/drones/{id}/hardware",
            get(hardware_list).post(hardware_upsert),
        )
        .route("/drones/{id}/pixhawk", get(pixhawk_profile))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", state.cfg.port)).await?;
    tracing::info!(port = state.cfg.port, "fleet-service listening");
    axum::serve(listener, app).await?;
    Ok(())
}
