//! Browser session cookies.
//!
//! The web client never stores tokens in JavaScript-accessible storage: the
//! auth service sets `HttpOnly` cookies and the browser sends them back
//! automatically. The gateway accepts either a bearer token (API clients,
//! mobile) or the access cookie (browser), and the refresh cookie is scoped to
//! the auth endpoints so it is not attached to ordinary API calls.

use crate::Config;
use axum::http::{header, HeaderMap};

/// Short-lived access token cookie. Sent with every API request.
pub const ACCESS_COOKIE: &str = "aero_access";
/// Long-lived refresh token cookie. Scoped to `/api/v1/auth` only.
pub const REFRESH_COOKIE: &str = "aero_refresh";

/// API clients (CLI, mobile, integration tests) ask for tokens in the JSON
/// body with this header; browsers get HttpOnly cookies only.
pub const SESSION_MODE_HEADER: &str = "x-session-mode";

pub fn bearer_requested(headers: &HeaderMap) -> bool {
    headers
        .get(SESSION_MODE_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.eq_ignore_ascii_case("bearer"))
        .unwrap_or(false)
}

/// Read one cookie value from a request's `Cookie` header.
pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
        .filter(|v| !v.is_empty())
}

fn attrs(cfg: &Config, path: &str, max_age: usize) -> String {
    let mut s = format!("Path={path}; HttpOnly; SameSite=Strict; Max-Age={max_age}");
    // Plain-HTTP local development cannot use Secure cookies; everywhere else
    // the cookie must only travel over TLS.
    if cfg.cookie_secure() {
        s.push_str("; Secure");
    }
    s
}

/// `Set-Cookie` values for a freshly issued session.
pub fn session_cookies(cfg: &Config, access: &str, refresh: &str) -> [String; 2] {
    [
        format!(
            "{ACCESS_COOKIE}={access}; {}",
            attrs(cfg, "/", crate::ACCESS_TTL_SECS)
        ),
        format!(
            "{REFRESH_COOKIE}={refresh}; {}",
            attrs(cfg, "/api/v1/auth", crate::REFRESH_TTL_SECS)
        ),
    ]
}

/// `Set-Cookie` values that expire both session cookies (logout).
pub fn cleared_cookies(cfg: &Config) -> [String; 2] {
    [
        format!("{ACCESS_COOKIE}=; {}", attrs(cfg, "/", 0)),
        format!("{REFRESH_COOKIE}=; {}", attrs(cfg, "/api/v1/auth", 0)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn parses_only_the_requested_cookie() {
        let mut h = HeaderMap::new();
        h.insert(
            header::COOKIE,
            HeaderValue::from_static("a=1; aero_access=token-value; b=2"),
        );
        assert_eq!(cookie(&h, ACCESS_COOKIE).as_deref(), Some("token-value"));
        assert_eq!(cookie(&h, REFRESH_COOKIE), None);
        assert_eq!(cookie(&h, "missing"), None);
    }

    #[test]
    fn cookies_are_httponly_and_scoped() {
        let mut cfg = Config::from_env("test", 0);
        cfg.app_env = "development".into();
        cfg.cookie_secure_override = None;
        let [access, refresh] = session_cookies(&cfg, "a", "r");
        assert!(access.contains("Path=/;"));
        assert!(access.contains("HttpOnly"));
        assert!(access.contains("SameSite=Strict"));
        assert!(
            !access.contains("Secure"),
            "plain-HTTP development must work"
        );
        assert!(refresh.contains("Path=/api/v1/auth;"));
        let [access, refresh] = cleared_cookies(&cfg);
        assert!(access.contains("Max-Age=0"));
        assert!(refresh.contains("Max-Age=0"));
    }

    #[test]
    fn secure_attribute_defaults_on_outside_development() {
        let mut cfg = Config::from_env("test", 0);
        cfg.app_env = "production".into();
        cfg.cookie_secure_override = None;
        assert!(session_cookies(&cfg, "a", "r")[0].contains("; Secure"));
        cfg.app_env = "staging".into();
        assert!(session_cookies(&cfg, "a", "r")[0].contains("; Secure"));
        cfg.app_env = "development".into();
        assert!(!session_cookies(&cfg, "a", "r")[0].contains("; Secure"));
        cfg.cookie_secure_override = Some(true);
        assert!(session_cookies(&cfg, "a", "r")[0].contains("; Secure"));
    }
}
