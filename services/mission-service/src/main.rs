//! Mission planning service + secure flight command service.
//! Commands never claim success on submission: SIMULATION adapters run the
//! full CREATED->VALIDATED->APPROVED->SENT->ACKNOWLEDGED->EXECUTING->COMPLETED
//! lifecycle with device acknowledgement; physical adapters that are not
//! configured reject commands honestly.

use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Router,
};
use platform_core::*;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Deserialize)]
struct WaypointIn {
    lat: f64,
    lng: f64,
    altitude_m: Option<f64>,
    speed_ms: Option<f64>,
    action: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MissionReq {
    name: Option<String>,
    description: Option<String>,
    drone_id: Option<uuid::Uuid>,
    operator_id: Option<uuid::Uuid>,
    launch_lat: Option<f64>,
    launch_lng: Option<f64>,
    landing_lat: Option<f64>,
    landing_lng: Option<f64>,
    objectives: Option<serde_json::Value>,
    camera_actions: Option<serde_json::Value>,
    waypoints: Option<Vec<WaypointIn>>,
    scheduled_at: Option<chrono::DateTime<chrono::Utc>>,
}

fn haversine(a: (f64, f64), b: (f64, f64)) -> f64 {
    let r = 6371000.0;
    let dlat = (b.0 - a.0).to_radians();
    let dlng = (b.1 - a.1).to_radians();
    let h = (dlat / 2.0).sin().powi(2)
        + a.0.to_radians().cos() * b.0.to_radians().cos() * (dlng / 2.0).sin().powi(2);
    2.0 * r * h.sqrt().asin()
}

async fn mission_row(
    s: &AppState,
    user: &AuthUser,
    id: uuid::Uuid,
) -> ApiResult<serde_json::Value> {
    let mut v: serde_json::Value = sqlx::query_scalar(
        "SELECT row_to_json(m) FROM (SELECT * FROM missions WHERE id=$1 AND organization_id=$2) m",
    )
    .bind(id)
    .bind(user.org_id)
    .fetch_optional(&s.pool)
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?
    .ok_or(ApiError::NotFound)?;
    let wps: Vec<serde_json::Value> = sqlx::query_scalar("SELECT row_to_json(w) FROM (SELECT * FROM mission_waypoints WHERE mission_id=$1 ORDER BY seq) w")
        .bind(id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    v["waypoints"] = serde_json::Value::Array(wps);
    Ok(v)
}

/// Drone/operator references must belong to the caller's organization.
async fn ensure_mission_refs(
    s: &AppState,
    org: uuid::Uuid,
    drone: Option<uuid::Uuid>,
    operator: Option<uuid::Uuid>,
) -> ApiResult<()> {
    if let Some(d) = drone {
        let found: Option<uuid::Uuid> = sqlx::query_scalar(
            "SELECT id FROM drones WHERE id=$1 AND organization_id=$2 AND archived_at IS NULL",
        )
        .bind(d)
        .bind(org)
        .fetch_optional(&s.pool)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
        if found.is_none() {
            return Err(ApiError::Validation(
                "drone does not belong to this organization".into(),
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
                "operator does not belong to this organization".into(),
            ));
        }
    }
    Ok(())
}

/// Ray-casting point-in-polygon. Accepts [[lat,lng],…] or [{"lat":…,"lng":…},…].
fn point_in_polygon(lat: f64, lng: f64, polygon: &serde_json::Value) -> bool {
    let pts: Vec<(f64, f64)> = polygon
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|p| {
                    if let Some(a) = p.as_array() {
                        Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))
                    } else {
                        Some((p.get("lat")?.as_f64()?, p.get("lng")?.as_f64()?))
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    if pts.len() < 3 {
        return false;
    }
    let mut inside = false;
    let (x, y) = (lng, lat);
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (xi, yi) = (pts[i].1, pts[i].0);
        let (xj, yj) = (pts[j].1, pts[j].0);
        if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

async fn mission_event(s: &AppState, id: uuid::Uuid, ev: &str, detail: serde_json::Value) {
    let _ = sqlx::query("INSERT INTO mission_events (mission_id,event,detail) VALUES ($1,$2,$3)")
        .bind(id)
        .bind(ev)
        .bind(detail)
        .execute(&s.pool)
        .await;
}

async fn set_status(s: &AppState, id: uuid::Uuid, status: &str) {
    sqlx::query("UPDATE missions SET status=$1, updated_at=now() WHERE id=$2")
        .bind(status)
        .bind(id)
        .execute(&s.pool)
        .await
        .ok();
    mission_event(s, id, status, serde_json::json!({})).await;
}

async fn list(
    State(s): State<AppState>,
    user: AuthUser,
    Query(p): Query<PageParams>,
) -> ApiResult<axum::response::Response> {
    let search = format!("%{}%", p.q.clone().unwrap_or_default());
    let status = p.status.clone().unwrap_or_default();
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM missions WHERE organization_id=$1 AND ($2='%%' OR name ILIKE $2) AND ($3='' OR status=$3)",
    ).bind(user.org_id).bind(&search).bind(&status).fetch_one(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(m) FROM (SELECT m.*, d.name AS drone_name FROM missions m LEFT JOIN drones d ON d.id=m.drone_id WHERE m.organization_id=$1 AND ($2='%%' OR m.name ILIKE $2) AND ($3='' OR m.status=$3) ORDER BY m.created_at DESC LIMIT $4 OFFSET $5) m",
    ).bind(user.org_id).bind(&search).bind(&status).bind(p.size()).bind(p.offset()).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(paged(rows, total, &p))
}

async fn write_waypoints(
    s: &AppState,
    mid: uuid::Uuid,
    wps: &[WaypointIn],
    launch: Option<(f64, f64)>,
) -> f64 {
    sqlx::query("DELETE FROM mission_waypoints WHERE mission_id=$1")
        .bind(mid)
        .execute(&s.pool)
        .await
        .ok();
    let mut dist = 0.0;
    let mut prev = launch;
    for (i, w) in wps.iter().enumerate() {
        sqlx::query("INSERT INTO mission_waypoints (mission_id,seq,lat,lng,altitude_m,speed_ms,action) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(mid).bind(i as i32 + 1).bind(w.lat).bind(w.lng)
            .bind(w.altitude_m.unwrap_or(50.0)).bind(w.speed_ms).bind(w.action.clone().unwrap_or_else(|| "waypoint".into()))
            .execute(&s.pool).await.ok();
        if let Some(p) = prev {
            dist += haversine(p, (w.lat, w.lng));
        }
        prev = Some((w.lat, w.lng));
    }
    dist
}

async fn create(
    State(s): State<AppState>,
    user: AuthUser,
    Json(b): Json<MissionReq>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&[
        "organization_admin",
        "fleet_manager",
        "operator",
        "mission_planner",
    ])?;
    ensure_mission_refs(&s, user.org_id, b.drone_id, b.operator_id).await?;
    let name = b.name.ok_or(ApiError::Validation("name required".into()))?;
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO missions (organization_id,drone_id,operator_id,created_by,name,description,objectives,camera_actions,launch_lat,launch_lng,landing_lat,landing_lng,scheduled_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13) RETURNING id",
    ).bind(user.org_id).bind(b.drone_id).bind(b.operator_id).bind(user.user_id).bind(&name)
     .bind(b.description.unwrap_or_default()).bind(b.objectives.unwrap_or_else(|| serde_json::json!([])))
     .bind(b.camera_actions.unwrap_or_else(|| serde_json::json!([])))
     .bind(b.launch_lat).bind(b.launch_lng).bind(b.landing_lat).bind(b.landing_lng).bind(b.scheduled_at)
     .fetch_one(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let mut dist = 0.0;
    if let Some(wps) = &b.waypoints {
        let launch = match (b.launch_lat, b.launch_lng) {
            (Some(a), Some(o)) => Some((a, o)),
            _ => wps.first().map(|w| (w.lat, w.lng)),
        };
        dist = write_waypoints(&s, id, wps, launch).await;
    }
    sqlx::query("UPDATE missions SET estimated_distance_m=$1 WHERE id=$2")
        .bind(dist)
        .bind(id)
        .execute(&s.pool)
        .await
        .ok();
    mission_event(&s, id, "CREATED", serde_json::json!({})).await;
    audit(
        &s.pool,
        Some(&user),
        "mission.create",
        "mission",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(created(mission_row(&s, &user, id).await?))
}

async fn get_one(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    Ok(ok(mission_row(&s, &user, id).await?))
}

async fn patch(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Json(b): Json<MissionReq>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&[
        "organization_admin",
        "fleet_manager",
        "operator",
        "mission_planner",
    ])?;
    let cur = mission_row(&s, &user, id).await?;
    if cur["status"] == "RUNNING" {
        return Err(ApiError::Conflict("cannot edit a running mission".into()));
    }
    ensure_mission_refs(&s, user.org_id, b.drone_id, b.operator_id).await?;
    sqlx::query(
        "UPDATE missions SET name=COALESCE($1,name), description=COALESCE($2,description), drone_id=COALESCE($3,drone_id), \
         operator_id=COALESCE($4,operator_id), launch_lat=COALESCE($5,launch_lat), launch_lng=COALESCE($6,launch_lng), \
         landing_lat=COALESCE($7,landing_lat), landing_lng=COALESCE($8,landing_lng), objectives=COALESCE($9,objectives), \
         camera_actions=COALESCE($10,camera_actions), scheduled_at=COALESCE($11,scheduled_at), status=CASE WHEN status IN ('DRAFT','FAILED','CANCELLED') THEN 'DRAFT' ELSE status END, updated_at=now() WHERE id=$12",
    ).bind(&b.name).bind(&b.description).bind(b.drone_id).bind(b.operator_id)
     .bind(b.launch_lat).bind(b.launch_lng).bind(b.landing_lat).bind(b.landing_lng)
     .bind(&b.objectives).bind(&b.camera_actions).bind(b.scheduled_at).bind(id)
     .execute(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    if let Some(wps) = &b.waypoints {
        let launch = match (b.launch_lat, b.launch_lng) {
            (Some(a), Some(o)) => Some((a, o)),
            _ => wps.first().map(|w| (w.lat, w.lng)),
        };
        let dist = write_waypoints(&s, id, wps, launch).await;
        sqlx::query("UPDATE missions SET estimated_distance_m=$1 WHERE id=$2")
            .bind(dist)
            .bind(id)
            .execute(&s.pool)
            .await
            .ok();
    }
    Ok(ok(mission_row(&s, &user, id).await?))
}

async fn duplicate(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    let m = mission_row(&s, &user, id).await?;
    let wps: Vec<WaypointIn> = sqlx::query_as("SELECT lat,lng,altitude_m,speed_ms,action FROM mission_waypoints WHERE mission_id=$1 ORDER BY seq")
        .bind(id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?
        .into_iter().map(|(lat, lng, alt, sp, act): (f64, f64, f64, Option<f64>, String)| WaypointIn { lat, lng, altitude_m: Some(alt), speed_ms: sp, action: Some(act) }).collect();
    let req = MissionReq {
        name: Some(format!(
            "{} (copy)",
            m["name"].as_str().unwrap_or("Mission")
        )),
        description: m["description"].as_str().map(|x| x.to_string()),
        drone_id: m["drone_id"].as_str().and_then(|x| x.parse().ok()),
        operator_id: m["operator_id"].as_str().and_then(|x| x.parse().ok()),
        launch_lat: m["launch_lat"].as_f64(),
        launch_lng: m["launch_lng"].as_f64(),
        landing_lat: m["landing_lat"].as_f64(),
        landing_lng: m["landing_lng"].as_f64(),
        objectives: Some(m["objectives"].clone()),
        camera_actions: Some(m["camera_actions"].clone()),
        waypoints: Some(wps),
        scheduled_at: None,
    };
    create(State(s), user, Json(req)).await
}

async fn validate(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    let m = mission_row(&s, &user, id).await?;
    let mut errors: Vec<String> = vec![];
    let mut warnings: Vec<String> = vec![];
    let wps = m["waypoints"].as_array().cloned().unwrap_or_default();
    if wps.is_empty() {
        errors.push("Mission has no waypoints".into());
    }
    if m["drone_id"].is_null() {
        errors.push("No drone assigned".into());
    }
    // Geofences: circle + polygon, inclusion areas and keep-out/no-fly zones.
    let fences: Vec<(String, Option<f64>, Option<f64>, Option<f64>, serde_json::Value, f64)> = sqlx::query_as(
        "SELECT kind, center_lat, center_lng, radius_m, polygon, max_altitude_m FROM geofences WHERE organization_id=$1 AND is_active",
    ).bind(user.org_id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let has_inclusion = fences.iter().any(|f| f.0 != "keep_out" && f.0 != "no_fly");
    for w in &wps {
        let lat = w["lat"].as_f64().unwrap_or(0.0);
        let lng = w["lng"].as_f64().unwrap_or(0.0);
        let alt = w["altitude_m"].as_f64().unwrap_or(50.0);
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
            errors.push("Waypoint has invalid coordinates".into());
            break;
        }
        let mut in_inclusion = false;
        let mut ceiling = 120.0_f64;
        for f in &fences {
            let inside = match (f.0.as_str(), f.1, f.2, f.3) {
                ("circle", Some(clat), Some(clng), Some(r)) => {
                    haversine((lat, lng), (clat, clng)) <= r
                }
                _ => point_in_polygon(lat, lng, &f.4),
            };
            if !inside {
                continue;
            }
            if f.0 == "keep_out" || f.0 == "no_fly" {
                errors.push(format!(
                    "Waypoint at {lat:.5}, {lng:.5} is inside a no-fly zone"
                ));
            } else {
                in_inclusion = true;
            }
            ceiling = ceiling.min(f.5);
        }
        if has_inclusion && !in_inclusion {
            errors.push(format!(
                "Waypoint at {lat:.5}, {lng:.5} is outside the active geofence area"
            ));
            break;
        }
        if alt > ceiling {
            errors.push(format!(
                "Waypoint altitude {alt:.0} m exceeds the {ceiling:.0} m ceiling"
            ));
            break;
        }
    }
    if let Some(did) = m["drone_id"]
        .as_str()
        .and_then(|x| x.parse::<uuid::Uuid>().ok())
    {
        let drone: Option<(String, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as(
            "SELECT integration_type, last_seen_at FROM drones WHERE id=$1 AND organization_id=$2",
        )
        .bind(did)
        .bind(user.org_id)
        .fetch_optional(&s.pool)
        .await
        .ok()
        .flatten();
        if let Some((integration, last_seen)) = drone {
            if integration != "SIMULATION" {
                match last_seen {
                    None => errors.push("No communication with the assigned drone".into()),
                    Some(t) if (chrono::Utc::now() - t).num_seconds() > 120 => errors
                        .push("Drone telemetry is stale (no contact for over 2 minutes)".into()),
                    _ => {}
                }
            }
        }
        let batt: Option<f64> = sqlx::query_scalar("SELECT battery_pct FROM telemetry_events WHERE drone_id=$1 ORDER BY event_time DESC LIMIT 1")
            .bind(did).fetch_optional(&s.pool).await.ok().flatten();
        match batt {
            None => warnings.push("No telemetry received yet for assigned drone".into()),
            Some(b) if b < 25.0 => errors.push(format!("Drone battery {b:.0}% too low to start")),
            _ => {}
        }
    }
    let valid = errors.is_empty();
    let result = serde_json::json!({"valid": valid, "errors": errors, "warnings": warnings,
        "estimated_distance_m": m["estimated_distance_m"], "waypoint_count": wps.len()});
    sqlx::query("UPDATE missions SET validation_result=$1, status=CASE WHEN $2 THEN 'READY' ELSE status END, updated_at=now() WHERE id=$3")
        .bind(&result).bind(valid).bind(id).execute(&s.pool).await.ok();
    mission_event(&s, id, "VALIDATED", result.clone()).await;
    Ok(ok(serde_json::json!({"mission_id": id, "result": result})))
}

async fn submit(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    let m = mission_row(&s, &user, id).await?;
    if m["validation_result"]["valid"].as_bool() != Some(true) {
        return Err(ApiError::Conflict(
            "mission must pass validation before submission".into(),
        ));
    }
    set_status(&s, id, "PENDING_APPROVAL").await;
    Ok(ok(
        serde_json::json!({"id": id, "status": "PENDING_APPROVAL"}),
    ))
}

#[derive(Debug, Deserialize)]
struct ApproveReq {
    decision: Option<String>,
    comment: Option<String>,
}
async fn approve(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Json(b): Json<ApproveReq>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager"])?;
    mission_row(&s, &user, id).await?;
    let decision = b
        .decision
        .unwrap_or_else(|| "APPROVED".into())
        .to_uppercase();
    if decision != "APPROVED" && decision != "REJECTED" {
        return Err(ApiError::Validation(
            "decision must be APPROVED or REJECTED".into(),
        ));
    }
    sqlx::query("INSERT INTO mission_approvals (mission_id,approver_id,decision,comment) VALUES ($1,$2,$3,$4)")
        .bind(id).bind(user.user_id).bind(&decision).bind(b.comment.unwrap_or_default()).execute(&s.pool).await.ok();
    if decision == "APPROVED" {
        sqlx::query("UPDATE missions SET status='APPROVED', approved_by=$1, approved_at=now(), updated_at=now() WHERE id=$2")
            .bind(user.user_id).bind(id).execute(&s.pool).await.ok();
    } else {
        set_status(&s, id, "DRAFT").await;
    }
    audit(
        &s.pool,
        Some(&user),
        "mission.approve",
        "mission",
        Some(id),
        serde_json::json!({"decision": decision}),
    )
    .await;
    Ok(ok(mission_row(&s, &user, id).await?))
}

// ---------------------------------------------------------------- commands
#[derive(Debug, Deserialize)]
struct CommandReq {
    command_type: String,
    payload: Option<serde_json::Value>,
    mission_id: Option<uuid::Uuid>,
    idempotency_key: Option<String>,
}

async fn cmd_event(s: &AppState, cid: uuid::Uuid, status: &str, detail: &str) {
    let _ = sqlx::query("UPDATE flight_commands SET status=$1, updated_at=now() WHERE id=$2")
        .bind(status)
        .bind(cid)
        .execute(&s.pool)
        .await;
    let _ = sqlx::query(
        "INSERT INTO flight_command_events (command_id,status,detail) VALUES ($1,$2,$3)",
    )
    .bind(cid)
    .bind(status)
    .bind(detail)
    .execute(&s.pool)
    .await;
}

async fn run_sim_command(s: AppState, cid: uuid::Uuid, ctype: String) {
    for (status, delay) in [("SENT", 300), ("ACKNOWLEDGED", 600), ("EXECUTING", 600)] {
        tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
        if status == "ACKNOWLEDGED" {
            sqlx::query("UPDATE flight_commands SET acknowledged_at=now() WHERE id=$1")
                .bind(cid)
                .execute(&s.pool)
                .await
                .ok();
        }
        cmd_event(&s, cid, status, "simulation adapter").await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(900)).await;
    sqlx::query("UPDATE flight_commands SET completed_at=now() WHERE id=$1")
        .bind(cid)
        .execute(&s.pool)
        .await
        .ok();
    cmd_event(
        &s,
        cid,
        "COMPLETED",
        &format!("{ctype} completed (simulation)"),
    )
    .await;
    // keep drone/mission state coherent for simulator drones
    let row: Option<(uuid::Uuid, Option<uuid::Uuid>)> =
        sqlx::query_as("SELECT drone_id, mission_id FROM flight_commands WHERE id=$1")
            .bind(cid)
            .fetch_optional(&s.pool)
            .await
            .ok()
            .flatten();
    if let Some((did, mid)) = row {
        match ctype.as_str() {
            "TAKEOFF" => {
                sqlx::query("UPDATE drones SET status='IN_FLIGHT' WHERE id=$1")
                    .bind(did)
                    .execute(&s.pool)
                    .await
                    .ok();
            }
            "LAND" | "RETURN_TO_HOME" => {
                sqlx::query("UPDATE drones SET status='ONLINE' WHERE id=$1")
                    .bind(did)
                    .execute(&s.pool)
                    .await
                    .ok();
            }
            "MISSION_START" => {
                if let Some(m) = mid {
                    set_status(&s, m, "RUNNING").await;
                }
            }
            "MISSION_PAUSE" => {
                if let Some(m) = mid {
                    set_status(&s, m, "PAUSED").await;
                }
            }
            "MISSION_RESUME" => {
                if let Some(m) = mid {
                    set_status(&s, m, "RUNNING").await;
                }
            }
            _ => {}
        }
    }
}

/// Payload-bus capability key required by a command type, if any.
fn capability_key_for(ctype: &str) -> Option<&'static str> {
    match ctype {
        "CAMERA"
        | "CAMERA_START"
        | "CAMERA_STOP"
        | "CAMERA_TRIGGER"
        | "VIDEO_START"
        | "VIDEO_STOP"
        | "REQUEST_CAMERA_INFO"
        | "REQUEST_VIDEO_INFO" => Some("camera_control"),
        "GIMBAL_POINT" | "GIMBAL_HOME" => Some("gimbal_control"),
        "ACTUATOR_SET" | "ACTUATOR_REPEAT" | "GRIPPER" => Some("actuator_control"),
        _ => None,
    }
}

/// Range validation for payload/FMU command payloads. Err is surfaced as a
/// validation error before any command record is created.
fn validate_command_payload(ctype: &str, payload: &serde_json::Value) -> Result<(), String> {
    let num = |k: &str| payload.get(k).and_then(|v| v.as_f64());
    let between = |k: &str, lo: f64, hi: f64| -> Result<(), String> {
        match num(k) {
            Some(v) if (lo..=hi).contains(&v) => Ok(()),
            Some(v) => Err(format!("{k}={v} out of range [{lo}, {hi}]")),
            None => Ok(()),
        }
    };
    match ctype {
        "GIMBAL_POINT" => {
            between("pitch_deg", -180.0, 180.0)?;
            between("pitch", -180.0, 180.0)?;
            between("roll_deg", -180.0, 180.0)?;
            between("roll", -180.0, 180.0)?;
            between("yaw_deg", -360.0, 360.0)?;
            between("yaw", -360.0, 360.0)
        }
        "ACTUATOR_SET" | "ACTUATOR_REPEAT" => {
            let instance = num("instance").ok_or("instance is required")?;
            if !(1.0..=16.0).contains(&instance) {
                return Err(format!("instance={instance} out of range [1, 16]"));
            }
            if num("pwm_us").is_none() && num("pwm").is_none() {
                return Err("pwm_us is required".into());
            }
            between("pwm_us", 500.0, 2500.0)?;
            between("pwm", 500.0, 2500.0)
        }
        "GRIPPER" => match num("action") {
            Some(a) if a == 1.0 || a == 2.0 => Ok(()),
            Some(a) => Err(format!(
                "gripper action={a} must be 1 (grab) or 2 (release)"
            )),
            None => Ok(()),
        },
        "SET_MODE" => {
            if num("custom_mode").is_none()
                && num("base_mode").is_none()
                && payload.get("mode").and_then(|v| v.as_str()).is_none()
            {
                return Err("SET_MODE requires one of: mode (name), custom_mode, base_mode".into());
            }
            Ok(())
        }
        "REQUEST_MESSAGE" => match num("message_id") {
            Some(id) if (1.0..=16_777_215.0).contains(&id) => Ok(()),
            _ => Err("message_id (1..=16777215) is required".into()),
        },
        "VIDEO_START" | "VIDEO_STOP" | "CAMERA_TRIGGER" => between("stream_id", 0.0, 255.0),
        _ => Ok(()),
    }
}

async fn create_command(
    State(s): State<AppState>,
    user: AuthUser,
    Path(drone_id): Path<uuid::Uuid>,
    Json(b): Json<CommandReq>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager", "operator"])?;
    let drone: Option<(String, String, serde_json::Value, serde_json::Value)> = sqlx::query_as("SELECT integration_type, status, capabilities, hardware FROM drones WHERE id=$1 AND organization_id=$2 AND archived_at IS NULL")
        .bind(drone_id).bind(user.org_id).fetch_optional(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let (integration, _dstatus, capabilities, hardware) = drone.ok_or(ApiError::NotFound)?;
    if let Some(mid) = b.mission_id {
        let found: Option<uuid::Uuid> =
            sqlx::query_scalar("SELECT id FROM missions WHERE id=$1 AND organization_id=$2")
                .bind(mid)
                .bind(user.org_id)
                .fetch_optional(&s.pool)
                .await
                .map_err(|e| ApiError::Internal(e.to_string()))?;
        if found.is_none() {
            return Err(ApiError::NotFound);
        }
    }
    let ctype = b.command_type.to_uppercase();
    let allowed = [
        "ARM",
        "DISARM",
        "TAKEOFF",
        "LAND",
        "RETURN_TO_HOME",
        "HOLD",
        "MISSION_START",
        "MISSION_PAUSE",
        "MISSION_RESUME",
        "GOTO",
        "CAMERA",
        "CAMERA_START",
        "CAMERA_STOP",
        "CAMERA_TRIGGER",
        "VIDEO_START",
        "VIDEO_STOP",
        "REQUEST_CAMERA_INFO",
        "REQUEST_VIDEO_INFO",
        "REQUEST_MESSAGE",
        "GIMBAL_POINT",
        "GIMBAL_HOME",
        "ACTUATOR_SET",
        "ACTUATOR_REPEAT",
        "GRIPPER",
        "SET_MODE",
    ];
    if !allowed.contains(&ctype.as_str()) {
        return Err(ApiError::Validation(format!("unsupported command {ctype}")));
    }
    let payload_json = b.payload.clone().unwrap_or_else(|| serde_json::json!({}));
    validate_command_payload(&ctype, &payload_json).map_err(ApiError::Validation)?;
    // Payload-bus commands require the matching declared capability on the
    // drone's Pixhawk profile (physical drones only; the labelled simulator
    // adapter emulates the full surface).
    let cap_reason: Option<String> = if integration != "SIMULATION" {
        capability_key_for(&ctype).and_then(|key| {
            if capabilities.get(key).and_then(|v| v.as_bool()) == Some(true) {
                None
            } else {
                Some(format!("drone profile does not declare {key}; declare the device on its Pixhawk payload bus first"))
            }
        })
    } else {
        None
    };
    let idem = b
        .idempotency_key
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    // idempotency: return existing command for same key
    let existing: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT id FROM flight_commands WHERE drone_id=$1 AND idempotency_key=$2",
    )
    .bind(drone_id)
    .bind(&idem)
    .fetch_optional(&s.pool)
    .await
    .ok()
    .flatten();
    if let Some(eid) = existing {
        let row: serde_json::Value = sqlx::query_scalar(
            "SELECT row_to_json(c) FROM (SELECT * FROM flight_commands WHERE id=$1) c",
        )
        .bind(eid)
        .fetch_one(&s.pool)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
        return Ok(ok(row));
    }
    let cid: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO flight_commands (organization_id,drone_id,mission_id,command_type,payload,status,requested_by,idempotency_key,expires_at) \
         VALUES ($1,$2,$3,$4,$5,'CREATED',$6,$7,now()+interval '60 seconds') RETURNING id",
    ).bind(user.org_id).bind(drone_id).bind(b.mission_id).bind(&ctype)
     .bind(payload_json.clone()).bind(user.user_id).bind(&idem)
     .fetch_one(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    cmd_event(&s, cid, "VALIDATED", "capability + ownership checks passed").await;
    audit(
        &s.pool,
        Some(&user),
        "command.create",
        "flight_command",
        Some(cid),
        serde_json::json!({"type": ctype, "drone_id": drone_id}),
    )
    .await;

    if integration == "SIMULATION" {
        cmd_event(&s, cid, "APPROVED", "operator authorized").await;
        let s2 = s.clone();
        tokio::spawn(run_sim_command(s2, cid, ctype.clone()));
    } else if integration == "MAVLINK" || integration == "PX4" || integration == "ARDUPILOT" {
        // Physical vehicle: deliver over the MAVLink bridge only when it is
        // actually connected; otherwise reject honestly (never fake success).
        let bridge_online = s.redis_exists(&format!("mavlink:{drone_id}:online")).await;
        // Address the vehicle by the sysid its bridge announced (default 1);
        // payload devices may override the component (camera=100, gimbal=154…).
        let target_sysid: u8 = s
            .redis_get(&format!("mavlink:{drone_id}:sysid"))
            .await
            .and_then(|v| v.parse().ok())
            .unwrap_or(1);
        let target_compid: u8 = payload_json
            .get("component_id")
            .or_else(|| payload_json.get("target_component"))
            .and_then(|v| v.as_u64())
            .filter(|v| (1..=250).contains(v))
            .map(|v| v as u8)
            .unwrap_or(1);
        let mut reason: Option<String> = None;
        // ArduPilot SET_MODE uses its own mode numbering (see mavlink::ardupilot_set_mode_params).
        let resolved_cmd = if ctype == "SET_MODE" && integration == "ARDUPILOT" {
            let vehicle = ardupilot::parse_profile(&hardware)
                .map(|p| p.vehicle)
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "Copter".to_string());
            mavlink::ardupilot_set_mode_params(&payload_json, &vehicle)
                .map(|p| (mavlink::MAV_CMD_DO_SET_MODE, p))
        } else {
            mavlink::command_for(&ctype, &payload_json)
        };
        let delivered = match (cap_reason.clone(), bridge_online, resolved_cmd) {
            (Some(r), _, _) => {
                reason = Some(r);
                false
            }
            (_, false, _) => {
                reason = Some(format!("no MAVLink bridge connected for this {integration} drone; command cannot be delivered to hardware"));
                false
            }
            (_, true, None) => {
                reason = Some(format!(
                    "command {ctype} cannot be expressed as a MAVLink command"
                ));
                false
            }
            (_, true, Some((mav_cmd, params))) => {
                let frame =
                    mavlink::command_long_frame(target_sysid, target_compid, 0, mav_cmd, params, 0);
                if s.redis_lpush(&format!("mavlink:tx:{drone_id}"), &frame.encode())
                    .await
                {
                    sqlx::query("UPDATE flight_commands SET payload = payload || jsonb_build_object('mav_cmd', $2, 'target_system', $3, 'target_component', $4) WHERE id=$1")
                        .bind(cid).bind(mav_cmd as i32).bind(target_sysid as i32).bind(target_compid as i32).execute(&s.pool).await.ok();
                    cmd_event(&s, cid, "APPROVED", "operator authorized").await;
                    cmd_event(
                        &s,
                        cid,
                        "SENT",
                        &format!("MAVLink COMMAND_LONG {mav_cmd} queued to vehicle bridge"),
                    )
                    .await;
                    true
                } else {
                    reason = Some("MAVLink bridge queue unavailable (Redis)".into());
                    false
                }
            }
        };
        if !delivered {
            let reason = reason.unwrap_or_else(|| "MAVLink delivery failed".into());
            let _ = sqlx::query("UPDATE flight_commands SET error=$1 WHERE id=$2")
                .bind(&reason)
                .bind(cid)
                .execute(&s.pool)
                .await;
            cmd_event(&s, cid, "REJECTED", &reason).await;
        }
    } else {
        // Physical adapters not configured: never pretend success.
        let _ = sqlx::query("UPDATE flight_commands SET error=$1 WHERE id=$2")
            .bind(format!("adapter not configured for integration type {integration}; command cannot be delivered to hardware"))
            .bind(cid).execute(&s.pool).await;
        cmd_event(&s, cid, "REJECTED", "physical adapter not configured").await;
    }
    let row: serde_json::Value = sqlx::query_scalar(
        "SELECT row_to_json(c) FROM (SELECT * FROM flight_commands WHERE id=$1) c",
    )
    .bind(cid)
    .fetch_one(&s.pool)
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(created(row))
}

async fn get_command(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    let mut v: serde_json::Value = sqlx::query_scalar("SELECT row_to_json(c) FROM (SELECT * FROM flight_commands WHERE id=$1 AND organization_id=$2) c")
        .bind(id).bind(user.org_id).fetch_optional(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?.ok_or(ApiError::NotFound)?;
    let evts: Vec<serde_json::Value> = sqlx::query_scalar("SELECT row_to_json(e) FROM (SELECT status,detail,created_at FROM flight_command_events WHERE command_id=$1 ORDER BY created_at) e")
        .bind(id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    v["events"] = serde_json::Value::Array(evts);
    Ok(ok(v))
}

async fn list_commands(
    State(s): State<AppState>,
    user: AuthUser,
    Path(drone_id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(c) FROM (SELECT * FROM flight_commands WHERE drone_id=$1 AND organization_id=$2 ORDER BY created_at DESC LIMIT 100) c",
    ).bind(drone_id).bind(user.org_id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

async fn cancel_command(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    let _ = get_command(State(s.clone()), user.clone(), Path(id)).await?;
    let cur: String = sqlx::query_scalar("SELECT status FROM flight_commands WHERE id=$1")
        .bind(id)
        .fetch_one(&s.pool)
        .await
        .map_err(|_| ApiError::NotFound)?;
    if ["COMPLETED", "FAILED", "REJECTED", "CANCELLED"].contains(&cur.as_str()) {
        return Err(ApiError::Conflict("command already finished".into()));
    }
    if ["SENT", "ACKNOWLEDGED", "EXECUTING"].contains(&cur.as_str()) {
        return Err(ApiError::Conflict(
            "command was already delivered to the vehicle and cannot be recalled".into(),
        ));
    }
    cmd_event(&s, id, "CANCELLED", "cancelled by operator").await;
    audit(
        &s.pool,
        Some(&user),
        "command.cancel",
        "flight_command",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(ok(serde_json::json!({"id": id, "status": "CANCELLED"})))
}

async fn mission_action(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    action: &str,
) -> ApiResult<axum::response::Response> {
    let m = mission_row(&s, &user, id).await?;
    match action {
        "execute" => {
            user.require_roles(&["organization_admin", "fleet_manager", "operator"])?;
            if m["status"] != "APPROVED" && m["status"] != "READY" && m["status"] != "SCHEDULED" {
                return Err(ApiError::Conflict(format!(
                    "mission status {} cannot be executed (requires APPROVED/READY/SCHEDULED)",
                    m["status"]
                )));
            }
            // Mandatory preflight gate: no execution without a passing validation.
            if m["validation_result"]["valid"].as_bool() != Some(true) {
                return Err(ApiError::Conflict(
                    "mission must pass validation before execution".into(),
                ));
            }
            let drone_id: uuid::Uuid = m["drone_id"]
                .as_str()
                .and_then(|x| x.parse().ok())
                .ok_or(ApiError::Validation("mission has no drone assigned".into()))?;
            let cmd = CommandReq {
                command_type: "MISSION_START".into(),
                payload: None,
                mission_id: Some(id),
                idempotency_key: None,
            };
            let resp =
                create_command(State(s.clone()), user.clone(), Path(drone_id), Json(cmd)).await?;
            audit(
                &s.pool,
                Some(&user),
                "mission.execute",
                "mission",
                Some(id),
                serde_json::json!({}),
            )
            .await;
            return Ok(resp);
        }
        "pause" => {
            user.require_roles(&["organization_admin", "fleet_manager", "operator"])?;
            let drone_id: uuid::Uuid = m["drone_id"]
                .as_str()
                .and_then(|x| x.parse().ok())
                .ok_or(ApiError::Validation("no drone".into()))?;
            let cmd = CommandReq {
                command_type: "MISSION_PAUSE".into(),
                payload: None,
                mission_id: Some(id),
                idempotency_key: None,
            };
            return create_command(State(s.clone()), user.clone(), Path(drone_id), Json(cmd)).await;
        }
        "complete" => {
            user.require_roles(&["organization_admin", "fleet_manager", "operator"])?;
            set_status(&s, id, "COMPLETED").await;
        }
        "cancel" => {
            user.require_roles(&["organization_admin", "fleet_manager", "operator"])?;
            set_status(&s, id, "CANCELLED").await;
        }
        _ => return Err(ApiError::Validation("unknown action".into())),
    }
    audit(
        &s.pool,
        Some(&user),
        &format!("mission.{action}"),
        "mission",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(ok(mission_row(&s, &user, id).await?))
}

// ---------------------------------------------------------------- MAVLink mission upload
/// Queue a MISSION_COUNT / MISSION_ITEM_INT upload for the mission's drone.
/// The bridge in telemetry-service performs the exchange and mirrors progress
/// into Redis; GET the same path to read it. Never reports success up front.
async fn upload_mission(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager", "operator"])?;
    let m = mission_row(&s, &user, id).await?;
    let status = m["status"].as_str().unwrap_or("");
    if !["APPROVED", "READY", "SCHEDULED"].contains(&status) {
        return Err(ApiError::Conflict(format!(
            "mission status {status} cannot be uploaded (requires APPROVED/READY/SCHEDULED)"
        )));
    }
    let drone_id: uuid::Uuid = m["drone_id"]
        .as_str()
        .and_then(|x| x.parse().ok())
        .ok_or(ApiError::Validation("mission has no drone assigned".into()))?;
    let drone: Option<(String, Option<f64>, Option<f64>)> = sqlx::query_as(
        "SELECT integration_type, COALESCE(home_lat,last_lat), COALESCE(home_lng,last_lng) FROM drones WHERE id=$1 AND organization_id=$2 AND archived_at IS NULL",
    ).bind(drone_id).bind(user.org_id).fetch_optional(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let (integration, home_lat, home_lng) = drone.ok_or(ApiError::NotFound)?;
    if !["MAVLINK", "PX4", "ARDUPILOT"].contains(&integration.as_str()) {
        return Err(ApiError::Validation(format!(
            "drone integration type {integration} does not speak MAVLink; mission upload requires MAVLINK/PX4/ARDUPILOT"
        )));
    }
    if !s.redis_exists(&format!("mavlink:{drone_id}:online")).await {
        return Err(ApiError::Unavailable("no MAVLink bridge connected for this drone; connect the vehicle bridge before uploading".into()));
    }
    let wps = m["waypoints"].as_array().cloned().unwrap_or_default();
    if wps.is_empty() {
        return Err(ApiError::Validation("mission has no waypoints".into()));
    }
    let mut items = Vec::with_capacity(wps.len());
    for (i, w) in wps.iter().enumerate() {
        let lat = w["lat"]
            .as_f64()
            .ok_or_else(|| ApiError::Validation(format!("waypoint {} missing lat", i + 1)))?;
        let lng = w["lng"]
            .as_f64()
            .ok_or_else(|| ApiError::Validation(format!("waypoint {} missing lng", i + 1)))?;
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
            return Err(ApiError::Validation(format!(
                "waypoint {} has invalid coordinates",
                i + 1
            )));
        }
        items.push(serde_json::json!({
            "seq": i,
            "lat": lat, "lng": lng,
            "alt": w["altitude_m"].as_f64().unwrap_or(50.0),
            "command": mavlink::MAV_CMD_NAV_WAYPOINT,
            "frame": mavlink::MAV_FRAME_GLOBAL_RELATIVE_ALT_INT,
        }));
    }
    let home = match (m["launch_lat"].as_f64(), m["launch_lng"].as_f64()) {
        (Some(lat), Some(lng)) => serde_json::json!({"lat": lat, "lng": lng, "alt": 0.0}),
        _ => match (home_lat, home_lng) {
            (Some(lat), Some(lng)) => serde_json::json!({"lat": lat, "lng": lng, "alt": 0.0}),
            _ => serde_json::Value::Null,
        },
    };
    let upload_id = uuid::Uuid::new_v4();
    let item_count = items.len();
    let job = serde_json::json!({
        "upload_id": upload_id.to_string(),
        "mission_id": id.to_string(),
        "drone_id": drone_id.to_string(),
        "home": home,
        "items": items,
    });
    if !s
        .redis_lpush(
            &format!("mavlink:mission:{drone_id}"),
            job.to_string().as_bytes(),
        )
        .await
    {
        return Err(ApiError::Unavailable(
            "MAVLink bridge queue unavailable (Redis)".into(),
        ));
    }
    let upload = serde_json::json!({
        "state": "QUEUED",
        "upload_id": upload_id.to_string(),
        "mission_id": id,
        "drone_id": drone_id,
        "total": item_count,
        "sent": 0,
        "message": format!("queued for the MAVLink bridge ({integration}); the MISSION_COUNT exchange starts when the bridge picks it up"),
        "updated_at": chrono::Utc::now(),
    });
    s.redis_set(
        &format!("mavlink:mission:status:{id}"),
        &upload.to_string(),
        600,
    )
    .await;
    mission_event(&s, id, "UPLOAD_QUEUED", upload.clone()).await;
    audit(
        &s.pool,
        Some(&user),
        "mission.upload",
        "mission",
        Some(id),
        serde_json::json!({"drone_id": drone_id, "upload_id": upload_id, "items": item_count}),
    )
    .await;
    Ok(ok(upload))
}

/// Live progress of the last mission upload (QUEUED/UPLOADING/ACCEPTED/
/// REJECTED/TIMEOUT/ABORTED), as mirrored by the MAVLink bridge.
async fn upload_status(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    mission_row(&s, &user, id).await?;
    let raw = s.redis_get(&format!("mavlink:mission:status:{id}")).await;
    let status = raw
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .unwrap_or_else(|| {
            serde_json::json!({
                "state": "NONE", "mission_id": id,
                "message": "no mission upload has been requested for this mission",
            })
        });
    Ok(ok(status))
}

async fn geofences(
    State(s): State<AppState>,
    user: AuthUser,
) -> ApiResult<axum::response::Response> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar("SELECT row_to_json(g) FROM (SELECT * FROM geofences WHERE organization_id=$1 ORDER BY name) g")
        .bind(user.org_id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing("mission-service");
    let cfg = Config::from_env("mission-service", 8014);
    let state = AppState::new(cfg).await?;
    let _q: HashMap<String, String> = HashMap::new();

    let app = Router::new()
        .route(
            "/health",
            get(|State(s): State<AppState>| async move { health(&s.pool).await }),
        )
        .route("/missions", get(list).post(create))
        .route("/missions/{id}", get(get_one).patch(patch))
        .route("/missions/{id}/duplicate", post(duplicate))
        .route("/missions/{id}/validate", post(validate))
        .route("/missions/{id}/submit", post(submit))
        .route("/missions/{id}/approve", post(approve))
        .route(
            "/missions/{id}/execute",
            post(
                |s: State<AppState>, u: AuthUser, p: Path<uuid::Uuid>| async move {
                    mission_action(s, u, p, "execute").await
                },
            ),
        )
        .route(
            "/missions/{id}/pause",
            post(
                |s: State<AppState>, u: AuthUser, p: Path<uuid::Uuid>| async move {
                    mission_action(s, u, p, "pause").await
                },
            ),
        )
        .route(
            "/missions/{id}/cancel",
            post(
                |s: State<AppState>, u: AuthUser, p: Path<uuid::Uuid>| async move {
                    mission_action(s, u, p, "cancel").await
                },
            ),
        )
        .route(
            "/missions/{id}/complete",
            post(
                |s: State<AppState>, u: AuthUser, p: Path<uuid::Uuid>| async move {
                    mission_action(s, u, p, "complete").await
                },
            ),
        )
        .route(
            "/missions/{id}/upload",
            post(upload_mission).get(upload_status),
        )
        .route(
            "/drones/{id}/commands",
            get(list_commands).post(create_command),
        )
        .route("/commands/{id}", get(get_command))
        .route("/commands/{id}/cancel", post(cancel_command))
        .route("/geofences", get(geofences))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", state.cfg.port)).await?;
    tracing::info!(port = state.cfg.port, "mission-service listening");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_in_polygon_accepts_both_shapes() {
        let array_form = serde_json::json!([[0.0, 0.0], [0.0, 10.0], [10.0, 10.0], [10.0, 0.0]]);
        assert!(point_in_polygon(5.0, 5.0, &array_form));
        assert!(!point_in_polygon(15.0, 5.0, &array_form));
        assert!(!point_in_polygon(5.0, 15.0, &array_form));
        let object_form = serde_json::json!([
            {"lat": 0.0, "lng": 0.0}, {"lat": 0.0, "lng": 10.0},
            {"lat": 10.0, "lng": 10.0}, {"lat": 10.0, "lng": 0.0}
        ]);
        assert!(point_in_polygon(5.0, 5.0, &object_form));
        assert!(!point_in_polygon(-1.0, 5.0, &object_form));
        // Degenerate input never claims containment.
        assert!(!point_in_polygon(0.0, 0.0, &serde_json::json!([])));
    }

    #[test]
    fn haversine_known_distance() {
        let one_degree_lat = haversine((0.0, 0.0), (1.0, 0.0));
        assert!((one_degree_lat - 111_194.9).abs() < 1.0);
        assert_eq!(haversine((10.0, 10.0), (10.0, 10.0)), 0.0);
    }
}
