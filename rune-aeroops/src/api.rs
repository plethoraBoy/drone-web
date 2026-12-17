//! Blocking client for the AeroOps gateway plus the response models the UI
//! reads. Requests run on Rune's task pool; this module never touches UI state.

use serde::Deserialize;
use serde_json::Value;

/// Local development defaults. Android emulators reach the host at 10.0.2.2;
/// a physical device needs the operator's LAN address (editable on the login
/// screen).
pub const DESKTOP_BASE: &str = "http://localhost:8010/api/v1";
pub const ANDROID_BASE: &str = "http://10.0.2.2:8010/api/v1";

pub fn default_base() -> &'static str {
    if cfg!(target_os = "android") {
        ANDROID_BASE
    } else {
        DESKTOP_BASE
    }
}

#[derive(Clone, Debug)]
pub struct Http {
    pub base: String,
    pub token: Option<String>,
}

impl Http {
    pub fn new(base: impl Into<String>) -> Self {
        Self {
            base: base.into(),
            token: None,
        }
    }

    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }

    pub fn get(&self, path: &str) -> Result<Value, String> {
        self.call(Method::Get, path, None, false)
    }

    pub fn post(&self, path: &str, body: Option<Value>) -> Result<Value, String> {
        self.call(Method::Post, path, body, false)
    }

    /// Login/refresh ask the auth service for tokens in the body instead of
    /// HttpOnly cookies, because a native client has no cookie jar.
    pub fn post_bearer(&self, path: &str, body: Option<Value>) -> Result<Value, String> {
        self.call(Method::Post, path, body, true)
    }

    fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        bearer_mode: bool,
    ) -> Result<Value, String> {
        let url = format!("{}{}", self.base.trim_end_matches('/'), path);
        let mut req = match method {
            Method::Get => rune_http::Request::get(&url),
            Method::Post => rune_http::Request::post(&url),
            Method::Delete => rune_http::Request::new(rune_http::Method::Delete, &url),
        };
        req = req.header("accept", "application/json");
        if bearer_mode {
            req = req.header("x-session-mode", "bearer");
        }
        if let Some(token) = &self.token {
            req = req.header("authorization", format!("Bearer {token}"));
        }
        if let Some(body) = body {
            let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
            req = req.header("content-type", "application/json").body(bytes);
        }
        let client = rune_http::Client::new();
        let resp = client
            .send(&req)
            .map_err(|e| format!("network error: {e}"))?;
        let status = resp.status();
        let bytes = resp
            .read_to_end_limited(16 * 1024 * 1024)
            .map_err(|e| format!("read error: {e}"))?;
        let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if !(200..300).contains(&status) {
            let message = json
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("request failed");
            return Err(format!("{message} ({status})"));
        }
        Ok(json.get("data").cloned().unwrap_or(Value::Null))
    }
}

#[derive(Clone, Copy)]
enum Method {
    Get,
    Post,
    Delete,
}

// ------------------------------------------------------------------ models

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct User {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub organization_id: Option<String>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub struct LoginData {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    pub expires_in: u64,
    pub user: User,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Drone {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub drone_code: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub manufacturer: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub health_status: String,
    #[serde(default)]
    pub maintenance_status: String,
    #[serde(default)]
    pub integration_type: String,
    #[serde(default)]
    pub flight_mode: Option<String>,
    #[serde(default)]
    pub battery_pct: Option<f64>,
    #[serde(default)]
    pub signal_strength: Option<f64>,
    #[serde(default)]
    pub last_seen_at: Option<String>,
    #[serde(default)]
    pub total_flight_hours: f64,
    #[serde(default)]
    pub total_flights: i64,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub struct Paged<T> {
    #[serde(default = "Vec::new")]
    pub items: Vec<T>,
    #[serde(default)]
    pub total: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Alert {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub severity: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub drone_name: Option<String>,
    #[serde(default)]
    pub created_at: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Mission {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub drone_name: Option<String>,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Dashboard {
    #[serde(default)]
    pub total_drones: i64,
    #[serde(default)]
    pub online: i64,
    #[serde(default)]
    pub in_flight: i64,
    #[serde(default)]
    pub offline: i64,
    #[serde(default)]
    pub maintenance_required: i64,
    #[serde(default)]
    pub critical_alerts: i64,
    #[serde(default)]
    pub active_alerts: i64,
    #[serde(default)]
    pub active_missions: i64,
    #[serde(default)]
    pub total_missions: i64,
    #[serde(default)]
    pub completed_missions: i64,
    #[serde(default)]
    pub failed_missions: i64,
    #[serde(default)]
    pub mission_completion_rate: f64,
    #[serde(default)]
    pub total_flight_hours: f64,
    #[serde(default)]
    pub activity_30d: Vec<ActivityDay>,
    #[serde(default)]
    pub health_distribution: Vec<LabelValue>,
    #[serde(default)]
    pub battery_fleet: Vec<BatteryRow>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ActivityDay {
    #[serde(default)]
    pub day: String,
    #[serde(default)]
    pub flights: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct LabelValue {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub value: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct BatteryRow {
    #[serde(default)]
    pub drone_code: String,
    #[serde(default)]
    pub battery_pct: Option<f64>,
    #[serde(default)]
    pub status: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct TrackingDrone {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub drone_code: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub health_status: String,
    #[serde(default)]
    pub flight_mode: Option<String>,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lng: Option<f64>,
    #[serde(default)]
    pub altitude: Option<f64>,
    #[serde(default)]
    pub battery_pct: Option<f64>,
    #[serde(default)]
    pub signal_strength: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct MaintenanceData {
    #[serde(default)]
    pub items: Vec<MaintenanceRecord>,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub schedules: Vec<Value>,
    #[serde(default)]
    pub batteries: Vec<Value>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct MaintenanceRecord {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub record_type: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub drone_name: Option<String>,
    #[serde(default)]
    pub performed_at: Option<String>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Integration {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub status: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct UserRow {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub is_active: bool,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct MediaItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub size_bytes: i64,
    #[serde(default)]
    pub created_at: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub struct TelemetryLatest {
    #[serde(default)]
    pub event_time: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lng: Option<f64>,
    #[serde(default)]
    pub altitude: Option<f64>,
    #[serde(default)]
    pub ground_speed: Option<f64>,
    #[serde(default)]
    pub battery_pct: Option<f64>,
    #[serde(default)]
    pub battery_voltage: Option<f64>,
    #[serde(default)]
    pub gps_fix: Option<i64>,
    #[serde(default)]
    pub satellites: Option<i64>,
    #[serde(default)]
    pub signal_strength: Option<f64>,
    #[serde(default)]
    pub flight_mode: Option<String>,
    #[serde(default)]
    pub armed: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Opt-in live check against a running AeroOps gateway:
    ///   AEROOPS_API=http://localhost:8010/api/v1 cargo test -p aeroops -- --nocapture
    #[test]
    fn live_gateway_login_and_fleet_when_configured() {
        let Ok(base) = std::env::var("AEROOPS_API") else {
            return;
        };
        let http = Http::new(base);
        let data = http
            .post_bearer(
                "/auth/login",
                Some(json!({"email": "admin@skyline.local", "password": "Admin123!"})),
            )
            .expect("login against the live gateway");
        let login: LoginData = serde_json::from_value(data).expect("login payload");
        assert!(login.access_token.len() > 20, "a real access token");
        let authed = http.with_token(login.access_token);
        let fleet = authed.get("/drones?page_size=1").expect("fleet list");
        assert!(fleet.get("items").is_some(), "paged fleet payload");
        let dashboard = authed.get("/analytics/dashboard").expect("dashboard");
        assert!(dashboard.get("total_drones").is_some());
    }
}
