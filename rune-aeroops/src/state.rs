//! App state, the background request enum, and how results land back on the
//! UI thread. Network work runs on Rune's task pool; `AppHandle::update`
//! delivers each answer to the window that asked for it.

use crate::api::*;
use rune::{AppHandle, TextEdit, task};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Overview,
    Fleet,
    Live,
    Missions,
    Telemetry,
    Alerts,
    Maintenance,
    Media,
    Analytics,
    Integrations,
    Admin,
    Settings,
}

impl Screen {
    pub const NAV: [Screen; 12] = [
        Screen::Overview,
        Screen::Fleet,
        Screen::Live,
        Screen::Missions,
        Screen::Telemetry,
        Screen::Alerts,
        Screen::Maintenance,
        Screen::Media,
        Screen::Analytics,
        Screen::Integrations,
        Screen::Admin,
        Screen::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Screen::Overview => "Overview",
            Screen::Fleet => "Drone Fleet",
            Screen::Live => "Live Operations",
            Screen::Missions => "Flight Missions",
            Screen::Telemetry => "Telemetry",
            Screen::Alerts => "Alerts",
            Screen::Maintenance => "Maintenance",
            Screen::Media => "Media Gallery",
            Screen::Analytics => "Analytics & Reports",
            Screen::Integrations => "Integrations",
            Screen::Admin => "Administration",
            Screen::Settings => "Settings",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Screen::Overview => "OV",
            Screen::Fleet => "FL",
            Screen::Live => "LV",
            Screen::Missions => "MI",
            Screen::Telemetry => "TM",
            Screen::Alerts => "AL",
            Screen::Maintenance => "MT",
            Screen::Media => "MD",
            Screen::Analytics => "AN",
            Screen::Integrations => "IN",
            Screen::Admin => "AD",
            Screen::Settings => "ST",
        }
    }

    pub fn group(self) -> &'static str {
        match self {
            Screen::Overview | Screen::Fleet | Screen::Live | Screen::Missions => "Operations",
            Screen::Telemetry | Screen::Media | Screen::Analytics => "Intelligence",
            _ => "Platform",
        }
    }
}

#[derive(Default)]
pub enum Load<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    Error(String),
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(v) => Some(v),
            _ => None,
        }
    }

    /// Used by the snapshot/unit tests and handy for screen code.
    #[allow(dead_code)]
    pub fn error(&self) -> Option<&str> {
        match self {
            Load::Error(e) => Some(e),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn is_loading(&self) -> bool {
        matches!(self, Load::Loading)
    }

    pub fn start(&mut self) {
        *self = Load::Loading;
    }
}

#[derive(Clone, Copy)]
pub enum Kind {
    Dashboard,
    Drones,
    Tracking,
    Alerts,
    Missions,
    Maintenance,
    Integrations,
    Users,
    Media,
    Datasets,
}

pub enum Req {
    Login {
        http: Http,
        email: String,
        password: String,
    },
    Load {
        http: Http,
        kind: Kind,
    },
    AckAlert {
        http: Http,
        id: String,
    },
    ResolveAlert {
        http: Http,
        id: String,
    },
    Telemetry {
        http: Http,
        drone_id: String,
    },
}

pub enum Msg {
    Login(Result<LoginData, String>),
    Dashboard(Result<Dashboard, String>),
    Drones(Result<Paged<Drone>, String>),
    Tracking(Result<Vec<TrackingDrone>, String>),
    Alerts(Result<Paged<Alert>, String>),
    Missions(Result<Paged<Mission>, String>),
    Maintenance(Result<MaintenanceData, String>),
    Integrations(Result<Vec<Integration>, String>),
    Users(Result<Vec<UserRow>, String>),
    Media(Result<Paged<MediaItem>, String>),
    Datasets(Result<Value, String>),
    Telemetry(Result<TelemetryLatest, String>),
    AlertAction(Result<String, String>),
    SessionExpired,
}

/// Map a 401 from an authenticated call to a clean re-login instead of an
/// error banner on every screen.
fn authed<T>(r: Result<T, String>, wrap: impl FnOnce(Result<T, String>) -> Msg) -> Msg {
    match r {
        Err(e) if e.contains("(401)") => Msg::SessionExpired,
        other => wrap(other),
    }
}

fn parse<T: DeserializeOwned>(v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// Runs on a worker thread: the whole blocking round-trip.
pub fn run(req: Req) -> Msg {
    match req {
        Req::Login {
            http,
            email,
            password,
        } => Msg::Login(
            http.post_bearer(
                "/auth/login",
                Some(json!({"email": email, "password": password})),
            )
            .and_then(parse),
        ),
        Req::Load { http, kind } => match kind {
            Kind::Dashboard => authed(
                http.get("/analytics/dashboard").and_then(parse),
                Msg::Dashboard,
            ),
            Kind::Drones => authed(
                http.get("/drones?page_size=100").and_then(parse),
                Msg::Drones,
            ),
            Kind::Tracking => authed(http.get("/tracking/fleet").and_then(parse), Msg::Tracking),
            Kind::Alerts => authed(
                http.get("/alerts?page_size=50").and_then(parse),
                Msg::Alerts,
            ),
            Kind::Missions => authed(
                http.get("/missions?page_size=50").and_then(parse),
                Msg::Missions,
            ),
            Kind::Maintenance => authed(http.get("/maintenance").and_then(parse), Msg::Maintenance),
            Kind::Integrations => {
                authed(http.get("/integrations").and_then(parse), Msg::Integrations)
            }
            Kind::Users => authed(http.get("/users").and_then(parse), Msg::Users),
            Kind::Media => authed(http.get("/media?page_size=60").and_then(parse), Msg::Media),
            Kind::Datasets => authed(http.get("/data/datasets").and_then(parse), Msg::Datasets),
        },
        Req::AckAlert { http, id } => authed(
            http.post(&format!("/alerts/{id}/acknowledge"), None)
                .map(|_| "Alert acknowledged".to_string()),
            Msg::AlertAction,
        ),
        Req::ResolveAlert { http, id } => authed(
            http.post(&format!("/alerts/{id}/resolve"), None)
                .map(|_| "Alert resolved".to_string()),
            Msg::AlertAction,
        ),
        Req::Telemetry { http, drone_id } => authed(
            http.get(&format!("/drones/{drone_id}/telemetry/latest"))
                .and_then(|v| {
                    if v.is_null() {
                        Ok(TelemetryLatest::default())
                    } else {
                        parse(v)
                    }
                }),
            Msg::Telemetry,
        ),
    }
}

pub struct State {
    pub handle: AppHandle<State>,
    pub screen: Screen,
    pub nav_open: bool,
    pub base: TextEdit,
    pub email: TextEdit,
    pub password: TextEdit,
    pub token: Option<String>,
    /// Kept in memory only, to revoke the session on sign-out.
    pub refresh_token: Option<String>,
    pub user: Option<User>,
    pub login_error: Option<String>,
    pub logging_in: bool,
    pub notice: Option<String>,
    pub dashboard: Load<Dashboard>,
    pub drones: Load<Vec<Drone>>,
    pub tracking: Load<Vec<TrackingDrone>>,
    pub alerts: Load<Vec<Alert>>,
    pub missions: Load<Vec<Mission>>,
    pub maintenance: Load<MaintenanceData>,
    pub integrations: Load<Vec<Integration>>,
    pub users: Load<Vec<UserRow>>,
    pub media: Load<Vec<MediaItem>>,
    pub datasets: Load<Value>,
    pub telemetry: Load<TelemetryLatest>,
    pub selected_drone: Option<String>,
}

impl State {
    pub fn new(handle: AppHandle<State>) -> Self {
        Self {
            handle,
            screen: Screen::Overview,
            nav_open: false,
            base: TextEdit::new(default_base()),
            email: TextEdit::new("admin@skyline.local"),
            password: TextEdit::new(""),
            token: None,
            refresh_token: None,
            user: None,
            login_error: None,
            logging_in: false,
            notice: None,
            dashboard: Load::Idle,
            drones: Load::Idle,
            tracking: Load::Idle,
            alerts: Load::Idle,
            missions: Load::Idle,
            maintenance: Load::Idle,
            integrations: Load::Idle,
            users: Load::Idle,
            media: Load::Idle,
            datasets: Load::Idle,
            telemetry: Load::Idle,
            selected_drone: None,
        }
    }

    pub fn signed_in(&self) -> bool {
        self.token.is_some()
    }

    pub fn http(&self) -> Option<Http> {
        self.token
            .as_ref()
            .map(|t| Http::new(self.base.text.trim()).with_token(t.clone()))
    }

    pub fn request(&mut self, req: Req) {
        let handle = self.handle.clone();
        let spawned = task::spawn("aeroops api", move || {
            let msg = run(req);
            handle.update(move |s, _| {
                s.apply(msg);
            });
        });
        if let Err(e) = spawned {
            self.notice = Some(format!("Could not start request: {e}"));
        }
    }

    pub fn login(&mut self) {
        if self.logging_in {
            return;
        }
        let email = self.email.text.trim().to_string();
        if email.is_empty() || self.password.text.is_empty() {
            self.login_error = Some("Email and password are required".into());
            return;
        }
        self.logging_in = true;
        self.login_error = None;
        self.request(Req::Login {
            http: Http::new(self.base.text.trim()),
            email,
            password: self.password.text.clone(),
        });
    }

    pub fn sign_out(&mut self) {
        // Revoke the server-side session off the UI thread, then forget it.
        if let Some(refresh) = self.refresh_token.take() {
            let base = self.base.text.trim().to_string();
            let _ = task::spawn("aeroops logout", move || {
                let _ =
                    Http::new(base).post("/auth/logout", Some(json!({"refresh_token": refresh})));
            });
        }
        self.token = None;
        self.user = None;
        self.screen = Screen::Overview;
        self.dashboard = Load::Idle;
        self.alerts = Load::Idle;
        self.notice = None;
    }

    pub fn navigate(&mut self, screen: Screen) {
        self.screen = screen;
        self.nav_open = false;
        self.refresh();
    }

    fn start_load(&mut self, kind: Kind) {
        match kind {
            Kind::Dashboard => self.dashboard.start(),
            Kind::Drones => self.drones.start(),
            Kind::Tracking => self.tracking.start(),
            Kind::Alerts => self.alerts.start(),
            Kind::Missions => self.missions.start(),
            Kind::Maintenance => self.maintenance.start(),
            Kind::Integrations => self.integrations.start(),
            Kind::Users => self.users.start(),
            Kind::Media => self.media.start(),
            Kind::Datasets => self.datasets.start(),
        }
    }

    /// Fetch whatever the current screen shows.
    pub fn refresh(&mut self) {
        let Some(http) = self.http() else { return };
        let kind = match self.screen {
            Screen::Overview | Screen::Analytics => Some(Kind::Dashboard),
            Screen::Fleet => Some(Kind::Drones),
            Screen::Live => Some(Kind::Tracking),
            Screen::Missions => Some(Kind::Missions),
            Screen::Alerts => Some(Kind::Alerts),
            Screen::Maintenance => Some(Kind::Maintenance),
            Screen::Media => Some(Kind::Media),
            Screen::Integrations => Some(Kind::Integrations),
            Screen::Admin => Some(Kind::Users),
            Screen::Telemetry | Screen::Settings => None,
        };
        if let Some(kind) = kind {
            self.start_load(kind);
            self.request(Req::Load {
                http: http.clone(),
                kind,
            });
        }
        if self.screen == Screen::Telemetry {
            if let Some(id) = self.selected_drone.clone() {
                self.telemetry.start();
                self.request(Req::Telemetry {
                    http: http.clone(),
                    drone_id: id,
                });
            }
            if self.drones.ready().is_none() {
                self.drones.start();
                self.request(Req::Load {
                    http,
                    kind: Kind::Drones,
                });
            }
        }
    }

    pub fn select_drone(&mut self, id: String) {
        self.selected_drone = Some(id);
        self.telemetry = Load::Idle;
        self.screen = Screen::Telemetry;
        self.refresh();
    }

    pub fn acknowledge(&mut self, id: String) {
        if let Some(http) = self.http() {
            self.request(Req::AckAlert { http, id });
        }
    }

    pub fn resolve(&mut self, id: String) {
        if let Some(http) = self.http() {
            self.request(Req::ResolveAlert { http, id });
        }
    }

    pub fn apply(&mut self, msg: Msg) {
        match msg {
            Msg::Login(Ok(data)) => {
                self.logging_in = false;
                self.login_error = None;
                self.token = Some(data.access_token);
                self.refresh_token = data.refresh_token;
                self.user = Some(data.user);
                self.password = TextEdit::new("");
                self.screen = Screen::Overview;
                self.refresh();
            }
            Msg::Login(Err(e)) => {
                self.logging_in = false;
                self.login_error = Some(e);
            }
            Msg::Dashboard(r) => self.dashboard = into_load(r),
            Msg::Drones(r) => self.drones = into_load(r.map(|p| p.items)),
            Msg::Tracking(r) => self.tracking = into_load(r),
            Msg::Alerts(r) => self.alerts = into_load(r.map(|p| p.items)),
            Msg::Missions(r) => self.missions = into_load(r.map(|p| p.items)),
            Msg::Maintenance(r) => self.maintenance = into_load(r),
            Msg::Integrations(r) => self.integrations = into_load(r),
            Msg::Users(r) => self.users = into_load(r),
            Msg::Media(r) => self.media = into_load(r.map(|p| p.items)),
            Msg::Datasets(r) => self.datasets = into_load(r),
            Msg::Telemetry(r) => self.telemetry = into_load(r),
            Msg::AlertAction(Ok(message)) => {
                self.notice = Some(message);
                self.alerts.start();
                if let Some(http) = self.http() {
                    self.request(Req::Load {
                        http,
                        kind: Kind::Alerts,
                    });
                }
            }
            Msg::AlertAction(Err(e)) => self.notice = Some(e),
            Msg::SessionExpired => {
                self.token = None;
                self.refresh_token = None;
                self.user = None;
                self.screen = Screen::Overview;
                self.login_error = Some("Session expired. Sign in again.".into());
            }
        }
    }
}

fn into_load<T>(r: Result<T, String>) -> Load<T> {
    match r {
        Ok(v) => Load::Ready(v),
        Err(e) => Load::Error(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_transitions_are_explicit() {
        let mut load: Load<u8> = Load::default();
        assert!(!load.is_loading());
        assert!(load.ready().is_none() && load.error().is_none());
        load.start();
        assert!(load.is_loading());
        load = Load::Ready(3);
        assert_eq!(load.ready(), Some(&3));
        load = Load::Error("boom".into());
        assert_eq!(load.error(), Some("boom"));
    }

    #[test]
    fn every_nav_screen_is_unique_and_grouped() {
        let mut seen = std::collections::HashSet::new();
        for screen in Screen::NAV {
            assert!(seen.insert(screen.label()), "duplicate {}", screen.label());
            assert!(!screen.short().is_empty());
            assert!(!screen.group().is_empty());
        }
        assert_eq!(seen.len(), 12);
    }
}
