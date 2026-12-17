//! Fixed sample data for headless snapshots (`--scene overview`, `--scene
//! fleet`, …). The live app never uses these values: every screen starts
//! empty and fills from the API.

use crate::api::{
    ActivityDay, Alert, BatteryRow, Dashboard, Drone, LabelValue, Mission, TrackingDrone, User,
};
use crate::state::{Load, Screen, State};

pub fn sign_in(s: &mut State) {
    s.token = Some("snapshot".into());
    s.user = Some(User {
        id: "00000000-0000-0000-0000-000000000001".into(),
        email: "admin@skyline.local".into(),
        full_name: "Platform Administrator".into(),
        role: "organization_admin".into(),
        organization_id: Some("11111111-1111-1111-1111-111111111111".into()),
    });
}

pub fn dashboard() -> Dashboard {
    Dashboard {
        total_drones: 12,
        online: 8,
        in_flight: 3,
        offline: 1,
        maintenance_required: 2,
        critical_alerts: 1,
        active_alerts: 4,
        active_missions: 2,
        total_missions: 41,
        completed_missions: 33,
        failed_missions: 3,
        mission_completion_rate: 0.80,
        total_flight_hours: 128.4,
        activity_30d: (1..=14)
            .map(|i| ActivityDay {
                day: format!("2026-12-{i:02}"),
                flights: ((i * 7) % 11) as i64,
            })
            .collect(),
        health_distribution: vec![
            LabelValue {
                label: "HEALTHY".into(),
                value: 9,
            },
            LabelValue {
                label: "WARNING".into(),
                value: 2,
            },
            LabelValue {
                label: "CRITICAL".into(),
                value: 1,
            },
        ],
        battery_fleet: vec![
            BatteryRow {
                drone_code: "DRN-001".into(),
                battery_pct: Some(92.0),
                status: "IN_FLIGHT".into(),
            },
            BatteryRow {
                drone_code: "DRN-002".into(),
                battery_pct: Some(54.0),
                status: "ONLINE".into(),
            },
            BatteryRow {
                drone_code: "DRN-003".into(),
                battery_pct: Some(18.0),
                status: "ONLINE".into(),
            },
            BatteryRow {
                drone_code: "DRN-004".into(),
                battery_pct: Some(7.0),
                status: "MAINTENANCE".into(),
            },
        ],
    }
}

pub fn drones() -> Vec<Drone> {
    [
        (
            "DRN-001",
            "Survey Hawk 1",
            "IN_FLIGHT",
            "HEALTHY",
            "PX4",
            92.0,
        ),
        (
            "DRN-002",
            "Survey Hawk 2",
            "ONLINE",
            "HEALTHY",
            "ARDUPILOT",
            54.0,
        ),
        (
            "DRN-003",
            "Cargo Lift A",
            "ONLINE",
            "WARNING",
            "MAVLINK",
            18.0,
        ),
        (
            "DRN-004",
            "Inspection Bee",
            "MAINTENANCE",
            "CRITICAL",
            "SIMULATION",
            7.0,
        ),
        (
            "DRN-005",
            "Mapping Falcon",
            "OFFLINE",
            "UNKNOWN",
            "MANUAL",
            0.0,
        ),
    ]
    .iter()
    .enumerate()
    .map(
        |(i, (code, name, status, health, integration, battery))| Drone {
            id: format!("00000000-0000-0000-0000-00000000000{i}"),
            drone_code: (*code).into(),
            name: (*name).into(),
            manufacturer: "Skyline Robotics".into(),
            model: "SR-4 Survey".into(),
            status: (*status).into(),
            health_status: (*health).into(),
            maintenance_status: "OK".into(),
            integration_type: (*integration).into(),
            flight_mode: Some("AUTO".into()),
            battery_pct: Some(*battery),
            signal_strength: Some(78.0 - i as f64 * 12.0),
            last_seen_at: Some("2026-12-17T14:20:00Z".into()),
            total_flight_hours: 12.5 + i as f64,
            total_flights: 20 + i as i64,
        },
    )
    .collect()
}

pub fn tracking() -> Vec<TrackingDrone> {
    drones()
        .into_iter()
        .enumerate()
        .map(|(i, d)| TrackingDrone {
            id: d.id,
            drone_code: d.drone_code,
            name: d.name,
            status: d.status,
            health_status: d.health_status,
            flight_mode: d.flight_mode,
            lat: Some(51.50 + i as f64 * 0.004),
            lng: Some(-0.12 + i as f64 * 0.006),
            altitude: Some(40.0 + i as f64 * 12.0),
            battery_pct: d.battery_pct,
            signal_strength: d.signal_strength,
        })
        .collect()
}

pub fn alerts() -> Vec<Alert> {
    [
        (
            "CRITICAL",
            "CRITICAL_BATTERY",
            "Critical battery 7%",
            "Plan landing/return now.",
        ),
        (
            "WARNING",
            "LOW_BATTERY",
            "Low battery 18%",
            "Battery at or below 20%.",
        ),
        (
            "HIGH",
            "GEOFENCE",
            "Geofence breach risk",
            "Mission waypoint 4 is outside the active fence.",
        ),
        (
            "INFO",
            "LINK",
            "Link quality degraded",
            "Packet loss above 5% on the telemetry link.",
        ),
    ]
    .iter()
    .enumerate()
    .map(|(i, (severity, category, title, description))| Alert {
        id: format!("10000000-0000-0000-0000-00000000000{i}"),
        category: (*category).into(),
        severity: (*severity).into(),
        title: (*title).into(),
        description: (*description).into(),
        status: if i == 3 {
            "RESOLVED".into()
        } else {
            "ACTIVE".into()
        },
        drone_name: Some(format!("Survey Hawk {}", i + 1)),
        created_at: "2026-12-17T13:45:00Z".into(),
    })
    .collect()
}

pub fn missions() -> Vec<Mission> {
    [
        ("North Survey Grid", "RUNNING", "Survey Hawk 1"),
        ("Perimeter Inspection", "APPROVED", "Inspection Bee"),
        ("Cargo Run 12", "DRAFT", "Unassigned"),
        ("Riverbed Mapping", "COMPLETED", "Mapping Falcon"),
    ]
    .iter()
    .enumerate()
    .map(|(i, (name, status, drone))| Mission {
        id: format!("20000000-0000-0000-0000-00000000000{i}"),
        name: (*name).into(),
        description: "Waypoint route generated from the planning console.".into(),
        status: (*status).into(),
        drone_name: Some((*drone).into()),
        created_at: "2026-12-16T09:30:00Z".into(),
    })
    .collect()
}

pub fn scenes() -> &'static [(&'static str, fn(&mut State))] {
    &[
        ("login", |_| {}),
        ("overview", |s| {
            sign_in(s);
            s.dashboard = Load::Ready(dashboard());
        }),
        ("fleet", |s| {
            sign_in(s);
            s.screen = Screen::Fleet;
            s.drones = Load::Ready(drones());
        }),
        ("alerts", |s| {
            sign_in(s);
            s.screen = Screen::Alerts;
            s.alerts = Load::Ready(alerts());
        }),
        ("missions", |s| {
            sign_in(s);
            s.screen = Screen::Missions;
            s.missions = Load::Ready(missions());
        }),
    ]
}
