//! Operations service: alerts & notifications, analytics/reports,
//! maintenance, media library, integrations registry, audit logs, API keys.

use axum::{
    extract::{Path, Query, State},
    http::header,
    response::IntoResponse,
    response::Response,
    routing::{get, post},
    Router,
};
use base64::Engine as _;
use platform_core::*;
use serde::Deserialize;
use std::collections::HashMap;

mod s3;

type S = State<AppState>;

/// Store an integration credential as reversible ciphertext. A credential
/// must be usable outbound later, so it cannot be a one-way hash.
async fn save_integration_credential(
    s: &AppState,
    integration_id: uuid::Uuid,
    credential: &str,
) -> ApiResult<()> {
    let sealed = secrets::encrypt_secret(&s.cfg, credential)?;
    sqlx::query("DELETE FROM integration_credentials WHERE integration_id=$1")
        .bind(integration_id)
        .execute(&s.pool)
        .await
        .ok();
    sqlx::query("INSERT INTO integration_credentials (integration_id,kind,encrypted_value) VALUES ($1,'api_key_enc',$2)")
        .bind(integration_id)
        .bind(sealed)
        .execute(&s.pool)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(())
}

async fn org_row(s: &AppState, user: &AuthUser, table: &str, id: uuid::Uuid) -> ApiResult<()> {
    let q = format!("SELECT count(*) FROM {table} WHERE id=$1 AND organization_id=$2");
    let exists: i64 = sqlx::query_scalar(&q)
        .bind(id)
        .bind(user.org_id)
        .fetch_one(&s.pool)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let exists = if exists > 0 { Some(exists) } else { None };
    if exists.is_none() {
        return Err(ApiError::NotFound);
    }
    Ok(())
}

// ------------------------------------------------------------------ alerts
async fn list_alerts(
    State(s): S,
    user: AuthUser,
    Query(p): Query<PageParams>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Response> {
    let status = p
        .status
        .clone()
        .unwrap_or_else(|| q.get("status").cloned().unwrap_or_default());
    let severity = q.get("severity").cloned().unwrap_or_default();
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM alerts WHERE organization_id=$1 AND ($2='' OR status=$2) AND ($3='' OR severity=$3)",
    ).bind(user.org_id).bind(&status).bind(&severity).fetch_one(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(a) FROM (SELECT a.*, d.name AS drone_name FROM alerts a LEFT JOIN drones d ON d.id=a.drone_id WHERE a.organization_id=$1 AND ($2='' OR a.status=$2) AND ($3='' OR a.severity=$3) ORDER BY a.created_at DESC LIMIT $4 OFFSET $5) a",
    ).bind(user.org_id).bind(&status).bind(&severity).bind(p.size()).bind(p.offset()).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(paged(rows, total, &p))
}

async fn ack_alert(State(s): S, user: AuthUser, Path(id): Path<uuid::Uuid>) -> ApiResult<Response> {
    org_row(&s, &user, "alerts", id).await?;
    sqlx::query("UPDATE alerts SET status='ACKNOWLEDGED', acknowledged_by=$1, acknowledged_at=now(), updated_at=now() WHERE id=$2 AND status='ACTIVE'")
        .bind(user.user_id).bind(id).execute(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    sqlx::query("INSERT INTO alert_events (alert_id,event,detail) VALUES ($1,'ACKNOWLEDGED',$2)")
        .bind(id)
        .bind(user.email.clone())
        .execute(&s.pool)
        .await
        .ok();
    audit(
        &s.pool,
        Some(&user),
        "alert.acknowledge",
        "alert",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(ok(serde_json::json!({"id": id, "status": "ACKNOWLEDGED"})))
}

async fn resolve_alert(
    State(s): S,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<Response> {
    org_row(&s, &user, "alerts", id).await?;
    sqlx::query(
        "UPDATE alerts SET status='RESOLVED', resolved_at=now(), updated_at=now() WHERE id=$1",
    )
    .bind(id)
    .execute(&s.pool)
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?;
    sqlx::query("INSERT INTO alert_events (alert_id,event,detail) VALUES ($1,'RESOLVED',$2)")
        .bind(id)
        .bind(user.email.clone())
        .execute(&s.pool)
        .await
        .ok();
    audit(
        &s.pool,
        Some(&user),
        "alert.resolve",
        "alert",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(ok(serde_json::json!({"id": id, "status": "RESOLVED"})))
}

async fn notifications(State(s): S, user: AuthUser) -> ApiResult<Response> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(n) FROM (SELECT * FROM notifications WHERE organization_id=$1 AND (user_id IS NULL OR user_id=$2) ORDER BY created_at DESC LIMIT 50) n",
    ).bind(user.org_id).bind(user.user_id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

// ------------------------------------------------------------------ analytics
async fn dashboard(State(s): S, user: AuthUser) -> ApiResult<Response> {
    let org = user.org_id;
    let q = |sql: &'static str| {
        let pool = s.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(sql)
                .bind(org)
                .fetch_one(&pool)
                .await
                .unwrap_or(0)
        }
    };
    let total_drones =
        q("SELECT count(*) FROM drones WHERE organization_id=$1 AND archived_at IS NULL").await;
    let online =
        q("SELECT count(*) FROM drones WHERE organization_id=$1 AND status='ONLINE'").await;
    let in_flight =
        q("SELECT count(*) FROM drones WHERE organization_id=$1 AND status='IN_FLIGHT'").await;
    let offline =
        q("SELECT count(*) FROM drones WHERE organization_id=$1 AND status='OFFLINE'").await;
    let maintenance = q("SELECT count(*) FROM drones WHERE organization_id=$1 AND (status='MAINTENANCE' OR maintenance_status<>'OK')").await;
    let critical_alerts = q("SELECT count(*) FROM alerts WHERE organization_id=$1 AND status='ACTIVE' AND severity='CRITICAL'").await;
    let active_alerts =
        q("SELECT count(*) FROM alerts WHERE organization_id=$1 AND status='ACTIVE'").await;
    let active_missions =
        q("SELECT count(*) FROM missions WHERE organization_id=$1 AND status='RUNNING'").await;
    let total_missions = q("SELECT count(*) FROM missions WHERE organization_id=$1").await;
    let completed =
        q("SELECT count(*) FROM missions WHERE organization_id=$1 AND status='COMPLETED'").await;
    let failed =
        q("SELECT count(*) FROM missions WHERE organization_id=$1 AND status='FAILED'").await;
    let flight_hours: f64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(total_flight_hours),0) FROM drones WHERE organization_id=$1",
    )
    .bind(org)
    .fetch_one(&s.pool)
    .await
    .unwrap_or(0.0);
    // 30-day activity + fleet health distribution
    let activity: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(a) FROM (SELECT date_trunc('day',started_at)::date AS day, count(*)::int AS flights FROM flight_sessions WHERE organization_id=$1 AND started_at>now()-interval '30 days' GROUP BY 1 ORDER BY 1) a",
    ).bind(org).fetch_all(&s.pool).await.unwrap_or_default();
    let health_dist: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(h) FROM (SELECT health_status AS label, count(*)::int AS value FROM drones WHERE organization_id=$1 AND archived_at IS NULL GROUP BY 1) h",
    ).bind(org).fetch_all(&s.pool).await.unwrap_or_default();
    let battery_fleet: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(b) FROM (SELECT drone_code, battery_pct, status FROM drones WHERE organization_id=$1 AND archived_at IS NULL ORDER BY battery_pct NULLS LAST) b",
    ).bind(org).fetch_all(&s.pool).await.unwrap_or_default();
    let recent_sessions: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(f) FROM (SELECT f.id,f.started_at,f.ended_at,f.distance_m,f.max_altitude,f.status,f.source,d.name AS drone_name FROM flight_sessions f JOIN drones d ON d.id=f.drone_id WHERE f.organization_id=$1 ORDER BY f.started_at DESC LIMIT 10) f",
    ).bind(org).fetch_all(&s.pool).await.unwrap_or_default();
    let recent_alerts: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(a) FROM (SELECT a.id,a.category,a.severity,a.title,a.status,a.created_at,d.name AS drone_name FROM alerts a LEFT JOIN drones d ON d.id=a.drone_id WHERE a.organization_id=$1 ORDER BY a.created_at DESC LIMIT 10) a",
    ).bind(org).fetch_all(&s.pool).await.unwrap_or_default();
    Ok(ok(serde_json::json!({
        "total_drones": total_drones, "online": online, "in_flight": in_flight, "offline": offline,
        "maintenance_required": maintenance, "critical_alerts": critical_alerts, "active_alerts": active_alerts,
        "active_missions": active_missions, "total_missions": total_missions, "completed_missions": completed,
        "failed_missions": failed, "mission_completion_rate": if total_missions > 0 { completed as f64 / total_missions as f64 } else { 0.0 },
        "total_flight_hours": flight_hours,
        "activity_30d": activity, "health_distribution": health_dist, "battery_fleet": battery_fleet,
        "recent_flights": recent_sessions, "recent_alerts": recent_alerts,
    })))
}

async fn analytics_fleet(State(s): S, user: AuthUser) -> ApiResult<Response> {
    dashboard(State(s), user).await
}

async fn export_csv(State(s): S, user: AuthUser) -> ApiResult<Response> {
    let rows: Vec<(String, String, String, String, Option<f64>, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as(
        "SELECT drone_code,name,status,health_status,battery_pct,last_seen_at FROM drones WHERE organization_id=$1 AND archived_at IS NULL ORDER BY name",
    ).bind(user.org_id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let mut csv = "drone_code,name,status,health,battery_pct,last_seen\n".to_string();
    for r in rows {
        csv.push_str(&format!(
            "{},{},{},{},{},{}\n",
            r.0,
            r.1.replace(',', ";"),
            r.2,
            r.3,
            r.4.map(|v| v.to_string()).unwrap_or_default(),
            r.5.map(|v| v.to_rfc3339()).unwrap_or_default()
        ));
    }
    audit(
        &s.pool,
        Some(&user),
        "export.csv",
        "report",
        None,
        serde_json::json!({}),
    )
    .await;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=fleet.csv",
            ),
        ],
        csv,
    )
        .into_response())
}

// ------------------------------------------------------------------ maintenance
#[derive(Debug, Deserialize)]
struct MaintReq {
    drone_id: Option<uuid::Uuid>,
    record_type: Option<String>,
    title: Option<String>,
    description: Option<String>,
    performed_by: Option<String>,
    cost: Option<f64>,
    performed_at: Option<chrono::NaiveDate>,
    next_due_date: Option<chrono::NaiveDate>,
    status: Option<String>,
}

async fn list_maintenance(
    State(s): S,
    user: AuthUser,
    Query(p): Query<PageParams>,
) -> ApiResult<Response> {
    let total: i64 =
        sqlx::query_scalar("SELECT count(*) FROM maintenance_records WHERE organization_id=$1")
            .bind(user.org_id)
            .fetch_one(&s.pool)
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(m) FROM (SELECT m.*, d.name AS drone_name FROM maintenance_records m JOIN drones d ON d.id=m.drone_id WHERE m.organization_id=$1 ORDER BY m.performed_at DESC LIMIT $2 OFFSET $3) m",
    ).bind(user.org_id).bind(p.size()).bind(p.offset()).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let schedules: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(x) FROM (SELECT x.*, d.name AS drone_name FROM maintenance_schedules x JOIN drones d ON d.id=x.drone_id WHERE d.organization_id=$1 ORDER BY x.next_due_date) x",
    ).bind(user.org_id).fetch_all(&s.pool).await.unwrap_or_default();
    let batteries: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(b) FROM (SELECT b.*, d.name AS drone_name FROM battery_records b JOIN drones d ON d.id=b.drone_id WHERE d.organization_id=$1) b",
    ).bind(user.org_id).fetch_all(&s.pool).await.unwrap_or_default();
    Ok(ok(
        serde_json::json!({"items": rows, "total": total, "schedules": schedules, "batteries": batteries}),
    ))
}

async fn create_maintenance(
    State(s): S,
    user: AuthUser,
    Json(b): Json<MaintReq>,
) -> ApiResult<Response> {
    user.require_roles(&["organization_admin", "fleet_manager"])?;
    let drone_id = b
        .drone_id
        .ok_or(ApiError::Validation("drone_id required".into()))?;
    org_row(&s, &user, "drones", drone_id).await?;
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO maintenance_records (organization_id,drone_id,record_type,title,description,performed_by,cost,performed_at,next_due_date,status) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,COALESCE($8,CURRENT_DATE),$9,$10) RETURNING id",
    ).bind(user.org_id).bind(drone_id).bind(b.record_type.unwrap_or_else(|| "inspection".into()))
     .bind(b.title.ok_or(ApiError::Validation("title required".into()))?).bind(b.description.unwrap_or_default())
     .bind(b.performed_by.unwrap_or_default()).bind(b.cost).bind(b.performed_at).bind(b.next_due_date)
     .bind(b.status.unwrap_or_else(|| "COMPLETED".into()))
     .fetch_one(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    audit(
        &s.pool,
        Some(&user),
        "maintenance.create",
        "maintenance_record",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(created(serde_json::json!({"id": id})))
}

async fn patch_maintenance(
    State(s): S,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Json(b): Json<MaintReq>,
) -> ApiResult<Response> {
    user.require_roles(&["organization_admin", "fleet_manager"])?;
    org_row(&s, &user, "maintenance_records", id).await?;
    sqlx::query("UPDATE maintenance_records SET title=COALESCE($1,title), description=COALESCE($2,description), status=COALESCE($3,status), next_due_date=COALESCE($4,next_due_date) WHERE id=$5")
        .bind(&b.title).bind(&b.description).bind(&b.status).bind(b.next_due_date).bind(id)
        .execute(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    audit(
        &s.pool,
        Some(&user),
        "maintenance.update",
        "maintenance_record",
        Some(id),
        serde_json::json!({"status": b.status}),
    )
    .await;
    Ok(ok(serde_json::json!({"id": id})))
}

// ------------------------------------------------------------------ media
#[derive(Debug, Deserialize)]
struct MediaReq {
    name: String,
    mime_type: Option<String>,
    kind: Option<String>,
    drone_id: Option<uuid::Uuid>,
    mission_id: Option<uuid::Uuid>,
    metadata: Option<serde_json::Value>,
    content_base64: Option<String>,
}

async fn list_media(
    State(s): S,
    user: AuthUser,
    Query(p): Query<PageParams>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Response> {
    let search = format!("%{}%", p.q.clone().unwrap_or_default());
    let kind = q.get("kind").cloned().unwrap_or_default();
    let drone = q.get("drone_id").cloned().unwrap_or_default();
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM media_files WHERE organization_id=$1 AND ($2='%%' OR name ILIKE $2) AND ($3='' OR kind=$3) AND ($4='' OR drone_id::text=$4)",
    ).bind(user.org_id).bind(&search).bind(&kind).bind(&drone).fetch_one(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(m) FROM (SELECT m.*, d.name AS drone_name FROM media_files m LEFT JOIN drones d ON d.id=m.drone_id WHERE m.organization_id=$1 AND ($2='%%' OR m.name ILIKE $2) AND ($3='' OR m.kind=$3) AND ($4='' OR m.drone_id::text=$4) ORDER BY m.created_at DESC LIMIT $5 OFFSET $6) m",
    ).bind(user.org_id).bind(&search).bind(&kind).bind(&drone).bind(p.size()).bind(p.offset()).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(paged(rows, total, &p))
}

async fn upload_media(State(s): S, user: AuthUser, Json(b): Json<MediaReq>) -> ApiResult<Response> {
    const MAX_MEDIA_BYTES: usize = 50 * 1024 * 1024;
    // Cross-tenant references are rejected, not silently stored.
    if let Some(d) = b.drone_id {
        org_row(&s, &user, "drones", d).await?;
    }
    if let Some(mid) = b.mission_id {
        org_row(&s, &user, "missions", mid).await?;
    }
    let mut storage_path = String::new();
    let mut size: i64 = 0;
    if let Some(b64) = &b.content_base64 {
        // base64 expands by 4/3; reject before decoding an oversized payload.
        if b64.len() > MAX_MEDIA_BYTES / 3 * 4 + 4 {
            return Err(ApiError::Validation(format!(
                "file exceeds the {} MB media limit",
                MAX_MEDIA_BYTES / 1024 / 1024
            )));
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|_| ApiError::Validation("content_base64 is not valid base64".into()))?;
        if bytes.len() > MAX_MEDIA_BYTES {
            return Err(ApiError::Validation(format!(
                "file exceeds the {} MB media limit",
                MAX_MEDIA_BYTES / 1024 / 1024
            )));
        }
        size = bytes.len() as i64;
        if let Some(store) = s3::S3Store::from_env() {
            // S3-compatible object storage (MinIO in the storage profile).
            let key = format!("media/{}/{}", user.org_id, uuid::Uuid::new_v4().simple());
            if let Err(e) = store.put(&key, &bytes).await {
                tracing::warn!(error = %e, "object storage media upload failed");
                return Err(ApiError::Unavailable("media storage unavailable".into()));
            }
            storage_path = format!("s3://{}/{}", store.bucket(), key);
        } else {
            let dir = std::path::Path::new(&s.cfg.media_dir);
            tokio::fs::create_dir_all(dir)
                .await
                .map_err(|e| ApiError::Internal(e.to_string()))?;
            storage_path = format!("{}/{}", s.cfg.media_dir, uuid::Uuid::new_v4());
            tokio::fs::write(&storage_path, &bytes)
                .await
                .map_err(|e| ApiError::Internal(e.to_string()))?;
        }
    }
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO media_files (organization_id,drone_id,mission_id,uploaded_by,name,mime_type,size_bytes,storage_path,kind,metadata) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) RETURNING id",
    ).bind(user.org_id).bind(b.drone_id).bind(b.mission_id).bind(user.user_id).bind(&b.name)
     .bind(b.mime_type.unwrap_or_else(|| "application/octet-stream".into())).bind(size).bind(&storage_path)
     .bind(b.kind.unwrap_or_else(|| "image".into())).bind(b.metadata.unwrap_or_else(|| serde_json::json!({})))
     .fetch_one(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    audit(
        &s.pool,
        Some(&user),
        "media.upload",
        "media_file",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(created(serde_json::json!({"id": id, "size_bytes": size})))
}

async fn download_media(
    State(s): S,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<Response> {
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT storage_path,name,mime_type FROM media_files WHERE id=$1 AND organization_id=$2",
    )
    .bind(id)
    .bind(user.org_id)
    .fetch_optional(&s.pool)
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?;
    let (path, name, mime) = row.ok_or(ApiError::NotFound)?;
    if path.is_empty() {
        return Err(ApiError::NotFound);
    }
    let bytes = if let Some((bucket, key)) = s3::parse_uri(&path) {
        let store = s3::S3Store::from_env().ok_or_else(|| {
            ApiError::Unavailable("media object storage is not configured".into())
        })?;
        if bucket != store.bucket() {
            return Err(ApiError::NotFound);
        }
        store.get(key).await.map_err(|_| ApiError::NotFound)?
    } else {
        tokio::fs::read(&path)
            .await
            .map_err(|_| ApiError::NotFound)?
    };
    audit(
        &s.pool,
        Some(&user),
        "media.download",
        "media_file",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    let safe_name = name.replace(['"', '\\', '/', '\r', '\n'], "_");
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{safe_name}\""),
            ),
            // The uploader controls the declared MIME type: force a download
            // and forbid content sniffing so it can never execute as a page.
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            (header::CACHE_CONTROL, "private, no-store".to_string()),
        ],
        bytes,
    )
        .into_response())
}

async fn delete_media(
    State(s): S,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<Response> {
    org_row(&s, &user, "media_files", id).await?;
    let path: String = sqlx::query_scalar("SELECT storage_path FROM media_files WHERE id=$1")
        .bind(id)
        .fetch_one(&s.pool)
        .await
        .unwrap_or_default();
    if let Some((bucket, key)) = s3::parse_uri(&path) {
        if let Some(store) = s3::S3Store::from_env() {
            if bucket == store.bucket() {
                let _ = store.delete(key).await;
            }
        }
    } else if !path.is_empty() {
        let _ = tokio::fs::remove_file(&path).await;
    }
    sqlx::query("DELETE FROM media_files WHERE id=$1")
        .bind(id)
        .execute(&s.pool)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    audit(
        &s.pool,
        Some(&user),
        "media.delete",
        "media_file",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(no_content())
}

/// Targets an integration probe must never touch: loopback, link-local
/// (cloud metadata), unspecified, multicast and broadcast.
fn blocked_probe_ip(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    let ip = match ip {
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map(IpAddr::V4)
            .unwrap_or(IpAddr::V6(v6)),
        other => other,
    };
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_broadcast()
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

// ------------------------------------------------------------------ integrations
#[derive(Debug, Deserialize)]
struct IntegReq {
    name: Option<String>,
    protocol: Option<String>,
    endpoint: Option<String>,
    supported_devices: Option<String>,
    config: Option<serde_json::Value>,
    credential: Option<String>,
}

async fn list_integrations(State(s): S, user: AuthUser) -> ApiResult<Response> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(i) FROM (SELECT id,name,protocol,endpoint,status,supported_devices,last_heartbeat_at,last_sync_at,last_error,created_at FROM drone_integrations WHERE organization_id=$1 ORDER BY name) i",
    ).bind(user.org_id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

async fn create_integration(
    State(s): S,
    user: AuthUser,
    Json(b): Json<IntegReq>,
) -> ApiResult<Response> {
    user.require_roles(&["organization_admin"])?;
    let name = b.name.ok_or(ApiError::Validation("name required".into()))?;
    let protocol = b.protocol.unwrap_or_else(|| "mavlink".into());
    let endpoint = b.endpoint.clone().unwrap_or_default();
    let status = if protocol == "simulation" {
        "CONNECTED"
    } else if endpoint.is_empty() {
        "NOT_CONFIGURED"
    } else {
        "DISCONNECTED"
    };
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO drone_integrations (organization_id,name,protocol,endpoint,status,supported_devices,config) VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING id",
    ).bind(user.org_id).bind(&name).bind(&protocol).bind(&endpoint).bind(status)
     .bind(b.supported_devices.unwrap_or_default()).bind(b.config.unwrap_or_else(|| serde_json::json!({})))
     .fetch_one(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    if let Some(cred) = &b.credential {
        save_integration_credential(&s, id, cred).await?;
    }
    audit(
        &s.pool,
        Some(&user),
        "integration.create",
        "drone_integration",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(created(serde_json::json!({"id": id, "status": status})))
}

async fn test_integration(
    State(s): S,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<Response> {
    org_row(&s, &user, "drone_integrations", id).await?;
    let row: (String, String, String) =
        sqlx::query_as("SELECT protocol,endpoint,status FROM drone_integrations WHERE id=$1")
            .bind(id)
            .fetch_one(&s.pool)
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
    let (protocol, endpoint, _) = row;
    let (status, detail) = if protocol == "simulation" {
        (
            "CONNECTED".to_string(),
            "simulation adapter worker is running".to_string(),
        )
    } else if endpoint.is_empty() {
        (
            "NOT_CONFIGURED".to_string(),
            "no endpoint configured; integration cannot connect".to_string(),
        )
    } else {
        // Honest probe: try TCP/UDP reachability of host:port if parseable.
        match endpoint
            .rsplit(':')
            .next()
            .and_then(|p| p.parse::<u16>().ok())
        {
            Some(port) => {
                let host = endpoint
                    .rsplit(':')
                    .nth(1)
                    .map(|h| h.trim_start_matches('/'))
                    .unwrap_or("127.0.0.1");
                let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host, port))
                    .await
                    .map(|it| it.collect())
                    .unwrap_or_default();
                // Never probe loopback/link-local targets (e.g. cloud metadata
                // at 169.254.169.254) on behalf of a tenant admin.
                match addrs.into_iter().find(|a| !blocked_probe_ip(a.ip())) {
                    Some(addr) => match tokio::time::timeout(
                        std::time::Duration::from_secs(3),
                        tokio::net::TcpStream::connect(addr),
                    )
                    .await
                    {
                        Ok(Ok(_)) => (
                            "CONNECTED".into(),
                            format!(
                                "endpoint {endpoint} accepts connections (handshake not yet verified)"
                            ),
                        ),
                        _ => ("ERROR".into(), format!("cannot reach {endpoint}")),
                    },
                    None => (
                        "ERROR".into(),
                        format!("endpoint {endpoint} resolves only to blocked addresses"),
                    ),
                }
            }
            None => (
                "ERROR".into(),
                format!("endpoint '{endpoint}' is not host:port"),
            ),
        }
    };
    sqlx::query("UPDATE drone_integrations SET status=$1, last_error=$2, last_sync_at=CASE WHEN $1='CONNECTED' THEN now() ELSE last_sync_at END, updated_at=now() WHERE id=$3")
        .bind(&status).bind(if status == "CONNECTED" { String::new() } else { detail.clone() }).bind(id).execute(&s.pool).await.ok();
    sqlx::query(
        "INSERT INTO integration_events (integration_id,event,detail) VALUES ($1,'test',$2)",
    )
    .bind(id)
    .bind(&detail)
    .execute(&s.pool)
    .await
    .ok();
    Ok(ok(
        serde_json::json!({"id": id, "status": status, "detail": detail}),
    ))
}

async fn patch_integration(
    State(s): S,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Json(b): Json<IntegReq>,
) -> ApiResult<Response> {
    user.require_roles(&["organization_admin"])?;
    org_row(&s, &user, "drone_integrations", id).await?;
    sqlx::query("UPDATE drone_integrations SET name=COALESCE($1,name), protocol=COALESCE($2,protocol), endpoint=COALESCE($3,endpoint), supported_devices=COALESCE($4,supported_devices), config=COALESCE($5,config), updated_at=now() WHERE id=$6")
        .bind(&b.name).bind(&b.protocol).bind(&b.endpoint).bind(&b.supported_devices).bind(&b.config).bind(id)
        .execute(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    if let Some(cred) = &b.credential {
        save_integration_credential(&s, id, cred).await?;
    }
    audit(
        &s.pool,
        Some(&user),
        "integration.update",
        "drone_integration",
        Some(id),
        serde_json::json!({"credential_rotated": b.credential.is_some()}),
    )
    .await;
    Ok(ok(serde_json::json!({"id": id})))
}

// ------------------------------------------------------------------ audit & admin
async fn list_audit(
    State(s): S,
    user: AuthUser,
    Query(p): Query<PageParams>,
) -> ApiResult<Response> {
    if user.role != "platform_super_admin" {
        user.require_roles(&["organization_admin"])?;
    }
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE organization_id=$1 OR $2='platform_super_admin'",
    )
    .bind(user.org_id)
    .bind(&user.role)
    .fetch_one(&s.pool)
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?;
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(a) FROM (SELECT * FROM audit_logs WHERE organization_id=$1 OR $2='platform_super_admin' ORDER BY created_at DESC LIMIT $3 OFFSET $4) a",
    ).bind(user.org_id).bind(&user.role).bind(p.size()).bind(p.offset()).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(paged(rows, total, &p))
}

#[derive(Debug, Deserialize)]
struct ApiKeyReq {
    name: String,
}
async fn create_api_key(
    State(s): S,
    user: AuthUser,
    Json(b): Json<ApiKeyReq>,
) -> ApiResult<Response> {
    user.require_roles(&["organization_admin"])?;
    // drone_<prefix>_<secret>: the prefix identifies the row, the secret is
    // only ever stored as an Argon2id hash.
    let prefix = uuid::Uuid::new_v4().simple().to_string();
    let raw = format!("drone_{prefix}_{}", uuid::Uuid::new_v4().simple());
    let hash = hash_password(&raw)?;
    let id: uuid::Uuid = sqlx::query_scalar("INSERT INTO api_keys (organization_id,name,key_hash,key_prefix,created_by) VALUES ($1,$2,$3,$4,$5) RETURNING id")
        .bind(user.org_id).bind(&b.name).bind(&hash).bind(&prefix).bind(user.user_id).fetch_one(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    audit(
        &s.pool,
        Some(&user),
        "api_key.create",
        "api_key",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    // raw key returned exactly once
    Ok(created(
        serde_json::json!({"id": id, "api_key": raw, "note": "store this now; it will not be shown again"}),
    ))
}

async fn list_api_keys(State(s): S, user: AuthUser) -> ApiResult<Response> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(k) FROM (SELECT id,name,last_used_at,revoked_at,created_at FROM api_keys WHERE organization_id=$1 ORDER BY created_at DESC) k",
    ).bind(user.org_id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

async fn datasets(State(s): S, user: AuthUser) -> ApiResult<Response> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(d) FROM (SELECT d.*, dr.name AS drone_name FROM sensor_datasets d LEFT JOIN drones dr ON dr.id=d.drone_id WHERE d.organization_id=$1 ORDER BY d.created_at DESC LIMIT 100) d",
    ).bind(user.org_id).fetch_all(&s.pool).await.unwrap_or_default();
    let quality: serde_json::Value = sqlx::query_scalar(
        "SELECT json_build_object('total_events', count(*), 'sim_events', count(*) FILTER (WHERE source='SIMULATION'), 'with_position', count(*) FILTER (WHERE lat IS NOT NULL), 'with_battery', count(*) FILTER (WHERE battery_pct IS NOT NULL), 'last_event_at', max(event_time)) FROM telemetry_events WHERE organization_id=$1",
    ).bind(user.org_id).fetch_one(&s.pool).await.unwrap_or(serde_json::json!({}));
    Ok(ok(
        serde_json::json!({"datasets": rows, "quality": quality}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::IpAddr;

    #[test]
    fn probes_cannot_reach_loopback_or_metadata() {
        for ip in [
            "127.0.0.1",
            "169.254.169.254",
            "0.0.0.0",
            "224.0.0.1",
            "::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
        ] {
            assert!(
                blocked_probe_ip(ip.parse::<IpAddr>().unwrap()),
                "{ip} must be blocked"
            );
        }
        for ip in ["10.0.0.5", "192.168.1.50", "8.8.8.8", "fd00::1"] {
            assert!(
                !blocked_probe_ip(ip.parse::<IpAddr>().unwrap()),
                "{ip} should be allowed"
            );
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing("ops-service");
    let cfg = Config::from_env("ops-service", 8015);
    if cfg.is_production() && cfg.credential_key.is_none() {
        anyhow::bail!("CREDENTIAL_ENCRYPTION_KEY is required in production");
    }
    if cfg.credential_key.is_some() {
        // Fail at boot rather than when the first credential is saved.
        secrets::encrypt_secret(&cfg, "boot-check")
            .map_err(|e| anyhow::anyhow!("CREDENTIAL_ENCRYPTION_KEY is invalid: {e}"))?;
    }
    if s3::S3Store::from_env().is_some() {
        tracing::info!("media storage: S3-compatible object storage");
    } else {
        tracing::info!(dir = %cfg.media_dir, "media storage: local volume");
    }
    let state = AppState::new(cfg).await?;

    let app = Router::new()
        .route(
            "/health",
            get(|State(s): State<AppState>| async move { health(&s.pool).await }),
        )
        .route("/alerts", get(list_alerts))
        .route("/alerts/{id}/acknowledge", post(ack_alert))
        .route("/alerts/{id}/resolve", post(resolve_alert))
        .route("/notifications", get(notifications))
        .route("/analytics/dashboard", get(dashboard))
        .route("/analytics/fleet", get(analytics_fleet))
        .route("/analytics/flights", get(analytics_fleet))
        .route("/analytics/missions", get(analytics_fleet))
        .route("/analytics/battery", get(analytics_fleet))
        .route("/analytics/export.csv", get(export_csv))
        .route("/reports/export.csv", get(export_csv))
        .route(
            "/maintenance",
            get(list_maintenance).post(create_maintenance),
        )
        .route("/maintenance/{id}", axum::routing::patch(patch_maintenance))
        .route("/media", get(list_media).post(upload_media))
        .route("/media/{id}", axum::routing::delete(delete_media))
        .route("/media/{id}/download", get(download_media))
        .route(
            "/integrations",
            get(list_integrations).post(create_integration),
        )
        .route(
            "/integrations/{id}",
            axum::routing::patch(patch_integration),
        )
        .route("/integrations/{id}/test", post(test_integration))
        .route("/audit-logs", get(list_audit))
        .route("/api-keys", get(list_api_keys).post(create_api_key))
        .route("/data/datasets", get(datasets))
        .route("/data/quality", get(datasets))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", state.cfg.port)).await?;
    tracing::info!(port = state.cfg.port, "ops-service listening");
    axum::serve(listener, app).await?;
    Ok(())
}
