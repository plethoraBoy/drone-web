//! Authentication & user service: registration, login/logout, refresh
//! tokens backed by user_sessions, profiles, organizations, teams, RBAC.

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Router,
};
use platform_core::*;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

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
struct LoginReq { email: String, password: String }
#[derive(Deserialize)]
struct RegisterReq { email: String, password: String, full_name: Option<String>, organization_name: Option<String>, role: Option<String> }
#[derive(Deserialize)]
struct RefreshReq { refresh_token: String }
#[derive(Deserialize)]
struct OrgReq { name: String, slug: Option<String>, plan: Option<String> }
#[derive(Deserialize)]
struct UserPatch { full_name: Option<String>, role: Option<String>, is_active: Option<bool>, organization_id: Option<uuid::Uuid> }

fn to_auth(u: &UserRow) -> ApiResult<AuthUser> {
    Ok(AuthUser {
        user_id: u.id,
        email: u.email.clone(),
        org_id: u.organization_id.ok_or(ApiError::Validation("user has no organization".into()))?,
        role: u.role.clone(),
    })
}

async fn login(State(s): State<AppState>, Json(body): Json<LoginReq>) -> ApiResult<axum::response::Response> {
    let row: Option<(uuid::Uuid, Option<uuid::Uuid>, String, String, bool, String)> = sqlx::query_as(
        "SELECT id, organization_id, password_hash, full_name, is_active, role FROM users WHERE email=$1",
    ).bind(body.email.to_lowercase()).fetch_optional(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let (id, org, hash, _name, active, role) = row.ok_or(ApiError::Unauthorized)?;
    if !active || !verify_password(&body.password, &hash) {
        return Err(ApiError::Unauthorized);
    }
    let org = org.ok_or(ApiError::Validation("user has no organization".into()))?;
    let auth = AuthUser { user_id: id, email: body.email.to_lowercase(), org_id: org, role };
    let refresh = issue_refresh(&s.cfg, &auth);
    let claims = decode_token(&s.cfg, &refresh)?;
    sqlx::query("INSERT INTO user_sessions (user_id, refresh_jti, expires_at) VALUES ($1,$2,$3)")
        .bind(id).bind(&claims.jti)
        .bind(chrono::Utc::now() + chrono::Duration::days(30))
        .execute(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    sqlx::query("UPDATE users SET last_login_at=now() WHERE id=$1").bind(id).execute(&s.pool).await.ok();
    audit(&s.pool, Some(&auth), "auth.login", "user", Some(id), serde_json::json!({})).await;
    Ok(ok(serde_json::json!({
        "access_token": issue_access(&s.cfg, &auth),
        "refresh_token": refresh,
        "token_type": "Bearer",
        "expires_in": 28800,
        "user": {"id": auth.user_id, "email": auth.email, "role": auth.role, "organization_id": auth.org_id}
    })))
}

async fn register(State(s): State<AppState>, Json(body): Json<RegisterReq>) -> ApiResult<axum::response::Response> {
    if body.password.len() < 8 { return Err(ApiError::Validation("password must be at least 8 characters".into())); }
    let role = body.role.unwrap_or_else(|| "viewer".into());
    let valid = ["platform_super_admin","organization_admin","fleet_manager","operator","mission_planner","analyst","viewer"];
    if !valid.contains(&role.as_str()) { return Err(ApiError::Validation("invalid role".into())); }
    let org_id: uuid::Uuid = match &body.organization_name {
        Some(name) => {
            let slug = name.to_lowercase().replace(' ', "-");
            sqlx::query_scalar("INSERT INTO organizations (name,slug) VALUES ($1,$2) ON CONFLICT (slug) DO UPDATE SET name=EXCLUDED.name RETURNING id")
                .bind(name).bind(&slug).fetch_one(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?
        }
        None => "11111111-1111-1111-1111-111111111111".parse().unwrap(),
    };
    let hash = hash_password(&body.password)?;
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO users (organization_id,email,password_hash,full_name,role) VALUES ($1,$2,$3,$4,$5) RETURNING id",
    ).bind(org_id).bind(body.email.to_lowercase()).bind(hash)
     .bind(body.full_name.unwrap_or_default()).bind(role)
     .fetch_one(&s.pool).await.map_err(|e| ApiError::Conflict(e.to_string()))?;
    Ok(created(serde_json::json!({"id": id, "email": body.email.to_lowercase()})))
}

async fn refresh(State(s): State<AppState>, Json(body): Json<RefreshReq>) -> ApiResult<axum::response::Response> {
    let c = decode_token(&s.cfg, &body.refresh_token)?;
    if c.typ != "refresh" { return Err(ApiError::Unauthorized); }
    let valid: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM user_sessions WHERE refresh_jti=$1 AND revoked_at IS NULL AND expires_at>now()",
    ).bind(&c.jti).fetch_optional(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    if valid.is_none() { return Err(ApiError::Unauthorized); }
    let auth = AuthUser {
        user_id: uuid::Uuid::parse_str(&c.sub).map_err(|_| ApiError::Unauthorized)?,
        email: c.email.clone(),
        org_id: uuid::Uuid::parse_str(&c.org_id).map_err(|_| ApiError::Unauthorized)?,
        role: c.role.clone(),
    };
    Ok(ok(serde_json::json!({"access_token": issue_access(&s.cfg, &auth), "token_type": "Bearer", "expires_in": 28800})))
}

async fn logout(State(s): State<AppState>, user: AuthUser, Json(body): Json<RefreshReq>) -> ApiResult<axum::response::Response> {
    if let Ok(c) = decode_token(&s.cfg, &body.refresh_token) {
        sqlx::query("UPDATE user_sessions SET revoked_at=now() WHERE refresh_jti=$1")
            .bind(&c.jti).execute(&s.pool).await.ok();
    }
    audit(&s.pool, Some(&user), "auth.logout", "user", Some(user.user_id), serde_json::json!({})).await;
    Ok(ok(serde_json::json!({"logged_out": true})))
}

async fn me(State(s): State<AppState>, user: AuthUser) -> ApiResult<axum::response::Response> {
    let row: UserRow = sqlx::query_as("SELECT id,organization_id,email,full_name,role,mfa_enabled,is_active,last_login_at,created_at FROM users WHERE id=$1")
        .bind(user.user_id).fetch_one(&s.pool).await.map_err(|_| ApiError::NotFound)?;
    Ok(ok(row))
}

async fn list_users(State(s): State<AppState>, user: AuthUser) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager"])?;
    let rows: Vec<UserRow> = sqlx::query_as(
        "SELECT id,organization_id,email,full_name,role,mfa_enabled,is_active,last_login_at,created_at FROM users WHERE organization_id=$1 OR $2='platform_super_admin' ORDER BY created_at",
    ).bind(user.org_id).bind(&user.role).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

async fn patch_user(State(s): State<AppState>, user: AuthUser, Path(id): Path<uuid::Uuid>, Json(b): Json<UserPatch>) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin"])?;
    sqlx::query("UPDATE users SET full_name=COALESCE($1,full_name), role=COALESCE($2,role), is_active=COALESCE($3,is_active), organization_id=COALESCE($4,organization_id), updated_at=now() WHERE id=$5 AND (organization_id=$6 OR $7='platform_super_admin')")
        .bind(&b.full_name).bind(&b.role).bind(b.is_active).bind(b.organization_id).bind(id).bind(user.org_id).bind(&user.role)
        .execute(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    audit(&s.pool, Some(&user), "user.update", "user", Some(id), serde_json::json!({"role": b.role})).await;
    let row: UserRow = sqlx::query_as("SELECT id,organization_id,email,full_name,role,mfa_enabled,is_active,last_login_at,created_at FROM users WHERE id=$1")
        .bind(id).fetch_one(&s.pool).await.map_err(|_| ApiError::NotFound)?;
    Ok(ok(row))
}

async fn list_orgs(State(s): State<AppState>, user: AuthUser) -> ApiResult<axum::response::Response> {
    let rows: Vec<serde_json::Value> = if user.role == "platform_super_admin" {
        sqlx::query_scalar("SELECT row_to_json(o) FROM (SELECT id,name,slug,plan,created_at FROM organizations ORDER BY created_at) o")
            .fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?
    } else {
        sqlx::query_scalar("SELECT row_to_json(o) FROM (SELECT id,name,slug,plan,created_at FROM organizations WHERE id=$1) o")
            .bind(user.org_id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?
    };
    Ok(ok(rows))
}

async fn create_org(State(s): State<AppState>, user: AuthUser, Json(b): Json<OrgReq>) -> ApiResult<axum::response::Response> {
    user.require_roles(&["platform_super_admin", "organization_admin"])?;
    let slug = b.slug.unwrap_or_else(|| b.name.to_lowercase().replace(' ', "-"));
    let id: uuid::Uuid = sqlx::query_scalar("INSERT INTO organizations (name,slug,plan) VALUES ($1,$2,$3) RETURNING id")
        .bind(&b.name).bind(&slug).bind(b.plan.unwrap_or_else(|| "standard".into()))
        .fetch_one(&s.pool).await.map_err(|e| ApiError::Conflict(e.to_string()))?;
    audit(&s.pool, Some(&user), "organization.create", "organization", Some(id), serde_json::json!({})).await;
    Ok(created(serde_json::json!({"id": id})))
}

async fn get_org(State(s): State<AppState>, user: AuthUser, Path(id): Path<uuid::Uuid>) -> ApiResult<axum::response::Response> {
    if user.role != "platform_super_admin" && user.org_id != id { return Err(ApiError::Forbidden); }
    let row: Option<serde_json::Value> = sqlx::query_scalar("SELECT row_to_json(o) FROM (SELECT * FROM organizations WHERE id=$1) o")
        .bind(id).fetch_optional(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(row.ok_or(ApiError::NotFound)?))
}

async fn patch_org(State(s): State<AppState>, user: AuthUser, Path(id): Path<uuid::Uuid>, Json(b): Json<OrgReq>) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin"])?;
    if user.role != "platform_super_admin" && user.org_id != id { return Err(ApiError::Forbidden); }
    sqlx::query("UPDATE organizations SET name=$1, plan=COALESCE($2,plan), updated_at=now() WHERE id=$3")
        .bind(&b.name).bind(&b.plan).bind(id).execute(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(serde_json::json!({"id": id})))
}

async fn list_teams(State(s): State<AppState>, user: AuthUser) -> ApiResult<axum::response::Response> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar("SELECT row_to_json(t) FROM (SELECT id,organization_id,name,created_at FROM teams WHERE organization_id=$1 ORDER BY name) t")
        .bind(user.org_id).fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

#[derive(Deserialize)]
struct TeamReq { name: String }
async fn create_team(State(s): State<AppState>, user: AuthUser, Json(b): Json<TeamReq>) -> ApiResult<axum::response::Response> {
    user.require_roles(&["organization_admin", "fleet_manager"])?;
    let id: uuid::Uuid = sqlx::query_scalar("INSERT INTO teams (organization_id,name) VALUES ($1,$2) RETURNING id")
        .bind(user.org_id).bind(&b.name).fetch_one(&s.pool).await.map_err(|e| ApiError::Conflict(e.to_string()))?;
    Ok(created(serde_json::json!({"id": id})))
}

async fn list_roles(State(s): State<AppState>, _user: AuthUser) -> ApiResult<axum::response::Response> {
    let rows: Vec<serde_json::Value> = sqlx::query_scalar("SELECT row_to_json(r) FROM (SELECT name,description,permissions FROM roles ORDER BY name) r")
        .fetch_all(&s.pool).await.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(ok(rows))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing("auth-service");
    let cfg = Config::from_env("auth-service", 8011);
    let state = AppState::new(cfg).await?;
    seed::seed_demo(&state).await;

    let app = Router::new()
        .route("/health", get(|State(s): State<AppState>| async move { health(&s.pool).await }))
        .route("/auth/login", post(login))
        .route("/auth/register", post(register))
        .route("/auth/refresh", post(refresh))
        .route("/auth/logout", post(logout))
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
