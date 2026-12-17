//! Authentication & user service: registration, login/logout, refresh
//! tokens backed by user_sessions, profiles, organizations, teams, RBAC.

use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, HeaderValue},
    routing::{get, post},
    Router,
};
use platform_core::*;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

const DEFAULT_ORG: &str = "11111111-1111-1111-1111-111111111111";
const PLATFORM_ROLE: &str = "platform_super_admin";
const ORG_ROLES: &[&str] = &[
    "organization_admin",
    "fleet_manager",
    "operator",
    "mission_planner",
    "analyst",
    "viewer",
];
const MAX_LOGIN_FAILURES: u32 = 10;
const LOGIN_WINDOW: Duration = Duration::from_secs(15 * 60);

// ------------------------------------------------------- login throttling
// Per-process counters; the gateway's rate limit bounds the total attempt
// rate, and this stops password guessing against a single account.
fn login_failures() -> &'static Mutex<HashMap<String, (u32, Instant)>> {
    static FAILURES: OnceLock<Mutex<HashMap<String, (u32, Instant)>>> = OnceLock::new();
    FAILURES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn login_retry_after_secs(email: &str) -> Option<u64> {
    let mut map = login_failures().lock().unwrap();
    match map.get(email) {
        Some((count, at)) if *count >= MAX_LOGIN_FAILURES => {
            let elapsed = at.elapsed();
            if elapsed >= LOGIN_WINDOW {
                map.remove(email);
                None
            } else {
                Some((LOGIN_WINDOW - elapsed).as_secs() + 1)
            }
        }
        _ => None,
    }
}

fn record_login_failure(email: &str) {
    let mut map = login_failures().lock().unwrap();
    let entry = map.entry(email.to_string()).or_insert((0, Instant::now()));
    if entry.1.elapsed() >= LOGIN_WINDOW {
        *entry = (0, Instant::now());
    }
    entry.0 += 1;
}

fn clear_login_failures(email: &str) {
    login_failures().lock().unwrap().remove(email);
}

/// Public self-registration may only ever produce a viewer account.
fn public_registration_role(requested: Option<&str>) -> ApiResult<&'static str> {
    match requested {
        None | Some("viewer") => Ok("viewer"),
        Some(_) => Err(ApiError::Validation(
            "public registration always creates a viewer account; role assignment requires an administrator".into(),
        )),
    }
}

/// Role assignment policy: organization admins manage roles inside their own
/// organization but can never mint platform administrators.
fn can_assign_role(actor_role: &str, new_role: &str) -> bool {
    if actor_role == PLATFORM_ROLE {
        return new_role == PLATFORM_ROLE || ORG_ROLES.contains(&new_role);
    }
    actor_role == "organization_admin" && ORG_ROLES.contains(&new_role)
}

#[derive(Debug, FromRow, Serialize)]
struct UserRow {
    id: uuid::Uuid,
    organization_id: Option<uuid::Uuid>,
    email: String,
    full_name: String,
    role: String,
    mfa_enabled: bool,
    is_active: bool,
    last_login_at: Option<chrono::DateTime<chrono::Utc>>,
    created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Deserialize)]
struct LoginReq {
    email: String,
    password: String,
}
#[derive(Deserialize)]
struct RegisterReq {
    email: String,
    password: String,
    full_name: Option<String>,
    organization_name: Option<String>,
    role: Option<String>,
}
#[derive(Deserialize)]
struct RefreshReq {
    refresh_token: Option<String>,
}

/// Attach the session cookies to a response. The web client never receives
/// tokens in the body, so they cannot leak through XSS-accessible storage.
fn with_cookies(
    mut resp: axum::response::Response,
    cookies: [String; 2],
) -> axum::response::Response {
    // Responses that carry session cookies must never be cached.
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    for c in cookies {
        if let Ok(v) = HeaderValue::from_str(&c) {
            resp.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    resp
}
#[derive(Deserialize)]
struct OrgReq {
    name: String,
    slug: Option<String>,
    plan: Option<String>,
}
#[derive(Deserialize)]
struct UserPatch {
    full_name: Option<String>,
    role: Option<String>,
    is_active: Option<bool>,
    organization_id: Option<uuid::Uuid>,
}

async fn login(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<LoginReq>,
) -> ApiResult<axum::response::Response> {
    let email = body.email.trim().to_lowercase();
    if let Some(secs) = login_retry_after_secs(&email) {
        return Err(ApiError::TooManyRequests(format!(
            "too many failed attempts; retry in {secs}s"
        )));
    }
    let row: Option<(uuid::Uuid, Option<uuid::Uuid>, String, String, bool, String)> = sqlx::query_as(
        "SELECT id, organization_id, password_hash, full_name, is_active, role FROM users WHERE email=$1",
    ).bind(&email).fetch_optional(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let Some((id, org, hash, _name, active, role)) = row else {
        record_login_failure(&email);
        return Err(ApiError::Unauthorized);
    };
    if !active || !verify_password(&body.password, &hash) {
        record_login_failure(&email);
        return Err(ApiError::Unauthorized);
    }
    clear_login_failures(&email);
    let org = org.ok_or(ApiError::Validation("user has no organization".into()))?;
    let auth = AuthUser {
        user_id: id,
        email: email.clone(),
        org_id: org,
        role,
    };
    let refresh = issue_refresh(&s.cfg, &auth);
    let claims = decode_token(&s.cfg, &refresh)?;
    sqlx::query("INSERT INTO user_sessions (user_id, refresh_jti, expires_at) VALUES ($1,$2,$3)")
        .bind(id)
        .bind(&claims.jti)
        .bind(chrono::Utc::now() + chrono::Duration::seconds(REFRESH_TTL_SECS as i64))
        .execute(&s.pool)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    sqlx::query("UPDATE users SET last_login_at=now() WHERE id=$1")
        .bind(id)
        .execute(&s.pool)
        .await
        .ok();
    audit(
        &s.pool,
        Some(&auth),
        "auth.login",
        "user",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    let access = issue_access(&s.cfg, &auth);
    let user = serde_json::json!({"id": auth.user_id, "email": auth.email, "role": auth.role, "organization_id": auth.org_id});
    let mut resp = if session::bearer_requested(&headers) {
        ok(serde_json::json!({
            "access_token": access,
            "refresh_token": refresh,
            "token_type": "Bearer",
            "expires_in": ACCESS_TTL_SECS,
            "user": user,
        }))
    } else {
        ok(serde_json::json!({"expires_in": ACCESS_TTL_SECS, "user": user}))
    };
    resp = with_cookies(resp, session::session_cookies(&s.cfg, &access, &refresh));
    Ok(resp)
}

async fn register(
    State(s): State<AppState>,
    Json(body): Json<RegisterReq>,
) -> ApiResult<axum::response::Response> {
    let email = body.email.trim().to_lowercase();
    if email.len() > 254 || !email.contains('@') {
        return Err(ApiError::Validation("a valid email is required".into()));
    }
    if body.password.len() < 8 {
        return Err(ApiError::Validation(
            "password must be at least 8 characters".into(),
        ));
    }
    // Self-service registration can never pick a privileged role or create
    // an organization; those need an authorized administrator workflow.
    let role = public_registration_role(body.role.as_deref())?;
    if body.organization_name.is_some() {
        return Err(ApiError::Validation(
            "organization creation requires an authorized administrator".into(),
        ));
    }
    let org_id: uuid::Uuid = DEFAULT_ORG.parse().unwrap();
    let hash = hash_password(&body.password)?;
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO users (organization_id,email,password_hash,full_name,role) VALUES ($1,$2,$3,$4,$5) RETURNING id",
    ).bind(org_id).bind(&email).bind(hash)
     .bind(body.full_name.unwrap_or_default()).bind(role)
     .fetch_one(&s.pool).await.map_err(|e| ApiError::Conflict(e.to_string()))?;
    // No authenticated actor exists yet; record the self-registration itself.
    let _ = sqlx::query(
        "INSERT INTO audit_logs (organization_id, actor_email, action, entity_type, entity_id, detail) \
         VALUES ($1,$2,'auth.register','user',$3,'{}')",
    ).bind(org_id).bind(&email).bind(id).execute(&s.pool).await;
    Ok(created(
        serde_json::json!({"id": id, "email": email, "role": role}),
    ))
}

async fn refresh(
    State(s): State<AppState>,
    headers: HeaderMap,
    body: Option<Json<RefreshReq>>,
) -> ApiResult<axum::response::Response> {
    // Browser sessions carry the refresh token in an HttpOnly cookie and post
    // no body; API clients may keep posting it in the body.
    let refresh_token = body
        .and_then(|Json(b)| b.refresh_token)
        .or_else(|| session::cookie(&headers, session::REFRESH_COOKIE))
        .ok_or(ApiError::Unauthorized)?;
    let c = decode_token(&s.cfg, &refresh_token)?;
    if c.typ != "refresh" {
        return Err(ApiError::Unauthorized);
    }

    let mut tx = s
        .pool
        .begin()
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let row: Option<(uuid::Uuid, uuid::Uuid, Option<chrono::DateTime<chrono::Utc>>, String, chrono::DateTime<chrono::Utc>)> =
        sqlx::query_as("SELECT id, user_id, revoked_at, revoked_reason, expires_at FROM user_sessions WHERE refresh_jti=$1 FOR UPDATE")
            .bind(&c.jti).fetch_optional(&mut *tx).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let Some((session_id, user_id, revoked_at, revoked_reason, expires_at)) = row else {
        return Err(ApiError::Unauthorized);
    };
    if revoked_at.is_some() {
        if revoked_reason == "rotated" {
            // A rotated token was replayed: assume theft and revoke the family.
            sqlx::query("UPDATE user_sessions SET revoked_at=now(), revoked_reason='reuse_detected' WHERE user_id=$1 AND revoked_at IS NULL")
                .bind(user_id).execute(&mut *tx).await.ok();
            tx.commit().await.ok();
            tracing::warn!(user_id = %user_id, "refresh token reuse detected; all sessions revoked");
            return Err(ApiError::Unauthorized);
        }
        return Err(ApiError::Unauthorized);
    }
    if expires_at <= chrono::Utc::now() {
        return Err(ApiError::Unauthorized);
    }
    // Current database state is authoritative for role and organization.
    let current: Option<(Option<uuid::Uuid>, String, bool)> =
        sqlx::query_as("SELECT organization_id, role, is_active FROM users WHERE id=$1")
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
    let (org, role, active) = current.ok_or(ApiError::Unauthorized)?;
    if !active {
        return Err(ApiError::Unauthorized);
    }
    let auth = AuthUser {
        user_id,
        email: c.email.clone(),
        org_id: org.ok_or(ApiError::Validation("user has no organization".into()))?,
        role,
    };
    let new_refresh = issue_refresh(&s.cfg, &auth);
    let new_claims = decode_token(&s.cfg, &new_refresh)?;
    let new_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO user_sessions (user_id, refresh_jti, expires_at) VALUES ($1,$2,$3) RETURNING id",
    ).bind(user_id).bind(&new_claims.jti)
     .bind(chrono::Utc::now() + chrono::Duration::seconds(REFRESH_TTL_SECS as i64))
     .fetch_one(&mut *tx).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    sqlx::query("UPDATE user_sessions SET revoked_at=now(), revoked_reason='rotated', rotated_at=now(), replaced_by=$2 WHERE id=$1")
        .bind(session_id).bind(new_id).execute(&mut *tx).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    tx.commit()
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    let access = issue_access(&s.cfg, &auth);
    let mut resp = if session::bearer_requested(&headers) {
        ok(serde_json::json!({
            "access_token": access,
            "refresh_token": new_refresh,
            "token_type": "Bearer",
            "expires_in": ACCESS_TTL_SECS,
        }))
    } else {
        ok(serde_json::json!({"expires_in": ACCESS_TTL_SECS}))
    };
    resp = with_cookies(
        resp,
        session::session_cookies(&s.cfg, &access, &new_refresh),
    );
    Ok(resp)
}

/// Logout only needs the refresh token: the session is revoked even when the
/// short-lived access token has already expired. The token is signature-
/// verified, never trusted as an unauthenticated identifier.
async fn logout(
    State(s): State<AppState>,
    headers: HeaderMap,
    body: Option<Json<RefreshReq>>,
) -> ApiResult<axum::response::Response> {
    let refresh_token = body
        .and_then(|Json(b)| b.refresh_token)
        .or_else(|| session::cookie(&headers, session::REFRESH_COOKIE));
    let mut actor: Option<AuthUser> = None;
    if let Some(token) = refresh_token {
        if let Ok(c) = decode_token(&s.cfg, &token) {
            if c.typ == "refresh" {
                if let (Ok(uid), Ok(org)) = (
                    uuid::Uuid::parse_str(&c.sub),
                    uuid::Uuid::parse_str(&c.org_id),
                ) {
                    actor = Some(AuthUser {
                        user_id: uid,
                        email: c.email.clone(),
                        org_id: org,
                        role: c.role.clone(),
                    });
                }
                sqlx::query("UPDATE user_sessions SET revoked_at=now(), revoked_reason='logout' WHERE refresh_jti=$1 AND revoked_at IS NULL")
                    .bind(&c.jti).execute(&s.pool).await.ok();
            }
        }
    }
    audit(
        &s.pool,
        actor.as_ref(),
        "auth.logout",
        "user",
        actor.as_ref().map(|u| u.user_id),
        serde_json::json!({}),
    )
    .await;
    Ok(with_cookies(
        ok(serde_json::json!({"logged_out": true})),
        session::cleared_cookies(&s.cfg),
    ))
}

/// Revoke every active session for the current user (logout everywhere).
async fn logout_all(
    State(s): State<AppState>,
    user: AuthUser,
) -> ApiResult<axum::response::Response> {
    let revoked = sqlx::query("UPDATE user_sessions SET revoked_at=now(), revoked_reason='logout_all' WHERE user_id=$1 AND revoked_at IS NULL")
        .bind(user.user_id).execute(&s.pool).await.map(|r| r.rows_affected()).map_err(|e| ApiError::Internal(e.to_string()))?;
    audit(
        &s.pool,
        Some(&user),
        "auth.logout_all",
        "user",
        Some(user.user_id),
        serde_json::json!({"sessions": revoked}),
    )
    .await;
    Ok(with_cookies(
        ok(serde_json::json!({"logged_out": true, "sessions_revoked": revoked})),
        session::cleared_cookies(&s.cfg),
    ))
}

async fn me(State(s): State<AppState>, user: AuthUser) -> ApiResult<axum::response::Response> {
    let row: UserRow = sqlx::query_as("SELECT id,organization_id,email,full_name,role,mfa_enabled,is_active,last_login_at,created_at FROM users WHERE id=$1")
        .bind(user.user_id).fetch_one(&s.pool).await.map_err(|_| ApiError::NotFound)?;
    Ok(ok(row))
}

#[derive(Deserialize)]
struct ApiKeyReq {
    api_key: String,
}

/// Exchange `drone_<prefix>_<secret>` for a short-lived access token.
/// The owning user's current role is used; revoked keys and inactive users
/// are rejected.
async fn api_key_exchange(
    State(s): State<AppState>,
    Json(b): Json<ApiKeyReq>,
) -> ApiResult<axum::response::Response> {
    let rest = b
        .api_key
        .strip_prefix("drone_")
        .ok_or(ApiError::Unauthorized)?;
    let prefix = rest.split('_').next().unwrap_or("");
    if prefix.is_empty() {
        return Err(ApiError::Unauthorized);
    }
    let row: Option<(uuid::Uuid, uuid::Uuid, String, Option<uuid::Uuid>)> = sqlx::query_as(
        "SELECT id, organization_id, key_hash, created_by FROM api_keys WHERE key_prefix=$1 AND revoked_at IS NULL",
    )
    .bind(prefix)
    .fetch_optional(&s.pool)
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?;
    let (key_id, org_id, hash, created_by) = row.ok_or(ApiError::Unauthorized)?;
    if !verify_password(&b.api_key, &hash) {
        return Err(ApiError::Unauthorized);
    }
    let owner = created_by.ok_or(ApiError::Unauthorized)?;
    let user: Option<(String, String, bool, Option<uuid::Uuid>)> =
        sqlx::query_as("SELECT email, role, is_active, organization_id FROM users WHERE id=$1")
            .bind(owner)
            .fetch_optional(&s.pool)
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
    let (email, role, active, user_org) = user.ok_or(ApiError::Unauthorized)?;
    if !active || user_org != Some(org_id) {
        return Err(ApiError::Unauthorized);
    }
    sqlx::query("UPDATE api_keys SET last_used_at=now() WHERE id=$1")
        .bind(key_id)
        .execute(&s.pool)
        .await
        .ok();
    let auth = AuthUser {
        user_id: owner,
        email,
        org_id,
        role,
    };
    Ok(ok(serde_json::json!({
        "access_token": issue_access(&s.cfg, &auth),
        "token_type": "Bearer",
        "expires_in": ACCESS_TTL_SECS,
    })))
}

async fn list_users(
    State(s): State<AppState>,
    user: AuthUser,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin"])?;
    let rows: Vec<UserRow> = sqlx::query_as(
        "SELECT id,organization_id,email,full_name,role,mfa_enabled,is_active,last_login_at,created_at FROM users WHERE organization_id=$1 OR $2='platform_super_admin' ORDER BY created_at",
    ).bind(user.org_id).bind(&user.role).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

async fn patch_user(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Json(b): Json<UserPatch>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin"])?;
    let target: Option<(Option<uuid::Uuid>, String, String)> =
        sqlx::query_as("SELECT organization_id, role, email FROM users WHERE id=$1")
            .bind(id)
            .fetch_optional(&s.pool)
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
    let (target_org, target_role, target_email) = target.ok_or(ApiError::NotFound)?;
    if !user.is_platform_admin() {
        // Tenant isolation: only users of the actor's own organization, and
        // never platform administrators.
        if target_org != Some(user.org_id) || target_role == PLATFORM_ROLE {
            return Err(ApiError::NotFound);
        }
    }
    if let Some(role) = &b.role {
        if !can_assign_role(&user.role, role) {
            return Err(ApiError::Forbidden);
        }
    }
    if b.organization_id.is_some() && !user.is_platform_admin() {
        return Err(ApiError::Forbidden);
    }
    if b.is_active == Some(false) && id == user.user_id {
        return Err(ApiError::Validation(
            "you cannot deactivate your own account".into(),
        ));
    }
    let res = sqlx::query(
        "UPDATE users SET full_name=COALESCE($1,full_name), role=COALESCE($2,role), is_active=COALESCE($3,is_active), \
         organization_id=COALESCE($4,organization_id), updated_at=now() WHERE id=$5",
    )
        .bind(&b.full_name).bind(&b.role).bind(b.is_active).bind(b.organization_id).bind(id)
        .execute(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    if res.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    audit(&s.pool, Some(&user), "user.update", "user", Some(id), serde_json::json!({
        "target_email": target_email, "role": b.role, "is_active": b.is_active, "organization_id": b.organization_id,
    })).await;
    let row: UserRow = sqlx::query_as("SELECT id,organization_id,email,full_name,role,mfa_enabled,is_active,last_login_at,created_at FROM users WHERE id=$1")
        .bind(id).fetch_one(&s.pool).await.map_err(|_| ApiError::NotFound)?;
    Ok(ok(row))
}

async fn list_orgs(
    State(s): State<AppState>,
    user: AuthUser,
) -> ApiResult<axum::response::Response> {
    let rows: Vec<serde_json::Value> = if user.role == "platform_super_admin" {
        sqlx::query_scalar("SELECT row_to_json(o) FROM (SELECT id,name,slug,plan,created_at FROM organizations ORDER BY created_at) o")
            .fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?
    } else {
        sqlx::query_scalar("SELECT row_to_json(o) FROM (SELECT id,name,slug,plan,created_at FROM organizations WHERE id=$1) o")
            .bind(user.org_id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?
    };
    Ok(ok(rows))
}

async fn create_org(
    State(s): State<AppState>,
    user: AuthUser,
    Json(b): Json<OrgReq>,
) -> ApiResult<axum::response::Response> {
    // Only the platform administrator may create tenant organizations.
    if !user.is_platform_admin() {
        return Err(ApiError::Forbidden);
    }
    let slug = b
        .slug
        .unwrap_or_else(|| b.name.to_lowercase().replace(' ', "-"));
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name,slug,plan) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(&b.name)
    .bind(&slug)
    .bind(b.plan.unwrap_or_else(|| "standard".into()))
    .fetch_one(&s.pool)
    .await
    .map_err(|e| ApiError::Conflict(e.to_string()))?;
    audit(
        &s.pool,
        Some(&user),
        "organization.create",
        "organization",
        Some(id),
        serde_json::json!({}),
    )
    .await;
    Ok(created(serde_json::json!({"id": id})))
}

async fn get_org(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult<axum::response::Response> {
    if user.role != "platform_super_admin" && user.org_id != id {
        return Err(ApiError::Forbidden);
    }
    let row: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT row_to_json(o) FROM (SELECT * FROM organizations WHERE id=$1) o",
    )
    .bind(id)
    .fetch_optional(&s.pool)
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(row.ok_or(ApiError::NotFound)?))
}

async fn patch_org(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<uuid::Uuid>,
    Json(b): Json<OrgReq>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin"])?;
    if !user.is_platform_admin() && user.org_id != id {
        return Err(ApiError::Forbidden);
    }
    if b.plan.is_some() && !user.is_platform_admin() {
        return Err(ApiError::Forbidden);
    }
    sqlx::query(
        "UPDATE organizations SET name=$1, plan=COALESCE($2,plan), updated_at=now() WHERE id=$3",
    )
    .bind(&b.name)
    .bind(&b.plan)
    .bind(id)
    .execute(&s.pool)
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(serde_json::json!({"id": id})))
}

async fn list_teams(
    State(s): State<AppState>,
    user: AuthUser,
) -> ApiResult<axum::response::Response> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT id,organization_id,name,created_at FROM teams WHERE organization_id=$1 ORDER BY name) t")
        .bind(user.org_id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

#[derive(Deserialize)]
struct TeamReq {
    name: String,
}
async fn create_team(
    State(s): State<AppState>,
    user: AuthUser,
    Json(b): Json<TeamReq>,
) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager"])?;
    let id: uuid::Uuid =
        sqlx::query_scalar("INSERT INTO teams (organization_id,name) VALUES ($1,$2) RETURNING id")
            .bind(user.org_id)
            .bind(&b.name)
            .fetch_one(&s.pool)
            .await
            .map_err(|e| ApiError::Conflict(e.to_string()))?;
    Ok(created(serde_json::json!({"id": id})))
}

async fn list_roles(
    State(s): State<AppState>,
    _user: AuthUser,
) -> ApiResult<axum::response::Response> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar("SELECT row_to_json(r) FROM (SELECT name,description,permissions FROM roles ORDER BY name) r")
        .fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

/// Provision the first platform administrator from environment variables.
/// Runs only when no platform admin exists yet, so it cannot be used to
/// escalate later. Passwords are never logged.
async fn bootstrap_platform_admin(s: &AppState) {
    let email = match std::env::var("BOOTSTRAP_ADMIN_EMAIL") {
        Ok(v) if v.trim().contains('@') => v.trim().to_lowercase(),
        _ => return,
    };
    let password = match std::env::var("BOOTSTRAP_ADMIN_PASSWORD") {
        Ok(v) if v.len() >= 12 => v,
        Ok(_) => {
            tracing::error!(
                "BOOTSTRAP_ADMIN_PASSWORD must be at least 12 characters; bootstrap skipped"
            );
            return;
        }
        Err(_) => return,
    };
    let existing: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE role=$1")
        .bind(PLATFORM_ROLE)
        .fetch_one(&s.pool)
        .await
        .unwrap_or(0);
    if existing > 0 {
        return;
    }
    let org: uuid::Uuid = DEFAULT_ORG.parse().unwrap();
    match hash_password(&password) {
        Ok(hash) => {
            let res = sqlx::query("INSERT INTO users (organization_id,email,password_hash,full_name,role) VALUES ($1,$2,$3,'Platform Administrator',$4) ON CONFLICT (email) DO NOTHING")
                .bind(org).bind(&email).bind(hash).bind(PLATFORM_ROLE).execute(&s.pool).await;
            if res.is_ok() {
                tracing::warn!(admin = %email, "bootstrapped platform administrator from environment");
            }
        }
        Err(e) => tracing::error!(error = %e, "bootstrap admin password hashing failed"),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing("auth-service");
    let cfg = Config::from_env("auth-service", 8011);
    let state = AppState::new(cfg).await?;
    seed::seed_demo(&state).await;
    bootstrap_platform_admin(&state).await;

    let app = Router::new()
        .route(
            "/health",
            get(|State(s): State<AppState>| async move { health(&s.pool).await }),
        )
        .route("/auth/login", post(login))
        .route("/auth/register", post(register))
        .route("/auth/refresh", post(refresh))
        .route("/auth/logout", post(logout))
        .route("/auth/logout-all", post(logout_all))
        .route("/auth/api-key", post(api_key_exchange))
        .route("/auth/me", get(me))
        .route("/users", get(list_users))
        .route("/users/{id}", axum::routing::patch(patch_user))
        .route("/organizations", get(list_orgs).post(create_org))
        .route("/organizations/{id}", get(get_org).patch(patch_org))
        .route("/teams", get(list_teams).post(create_team))
        .route("/roles", get(list_roles))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", state.cfg.port)).await?;
    tracing::info!(port = state.cfg.port, "auth-service listening");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_registration_cannot_pick_privileged_roles() {
        assert_eq!(public_registration_role(None).unwrap(), "viewer");
        assert_eq!(public_registration_role(Some("viewer")).unwrap(), "viewer");
        for role in ["platform_super_admin", "organization_admin", "operator"] {
            assert!(
                public_registration_role(Some(role)).is_err(),
                "{role} must be rejected"
            );
        }
    }

    #[test]
    fn role_assignment_policy() {
        assert!(can_assign_role("organization_admin", "operator"));
        assert!(can_assign_role("organization_admin", "viewer"));
        assert!(!can_assign_role(
            "organization_admin",
            "platform_super_admin"
        ));
        assert!(!can_assign_role("fleet_manager", "operator"));
        assert!(can_assign_role(
            "platform_super_admin",
            "platform_super_admin"
        ));
        assert!(can_assign_role(
            "platform_super_admin",
            "organization_admin"
        ));
    }

    #[test]
    fn login_throttle_blocks_after_repeated_failures() {
        let email = format!("throttle-{}@test.local", uuid::Uuid::new_v4());
        assert!(login_retry_after_secs(&email).is_none());
        for _ in 0..MAX_LOGIN_FAILURES {
            record_login_failure(&email);
        }
        assert!(login_retry_after_secs(&email).is_some());
        clear_login_failures(&email);
        assert!(login_retry_after_secs(&email).is_none());
    }
}
