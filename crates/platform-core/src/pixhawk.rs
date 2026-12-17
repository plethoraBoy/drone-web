//! Pixhawk open-standard hardware profiles (https://pixhawk.org/standards/).
//!
//! AeroOps models each registered drone's declared hardware build:
//!
//! - **Autopilot / Flight Management Unit** — Pixhawk Autopilot v5X / v6X /
//!   v6C / v6U standard (connectors, bus, pin-out) running PX4 firmware,
//!   identified at runtime over MAVLink `AUTOPILOT_VERSION`/`SYS_STATUS`.
//! - **Payload Bus** (DS-014) — cameras, gimbals and actuators on a MAVLink
//!   software interface with hot-swap protection; each device is declared
//!   with a MAVLink component id and bus port.
//! - **Smart Battery** (BMU) — battery management unit reporting cell
//!   voltages, charge state and faults over MAVLink `BATTERY_STATUS`.
//!
//! The profile lives in the drone's `hardware.pixhawk` JSON. It is *declared*
//! configuration only: capabilities derived from it gate what the UI offers
//! and what the command service will send, and anything undeclared is treated
//! as unsupported — never assumed present.

use serde::{Deserialize, Serialize};

/// Autopilot FMU standards (Pixhawk DS-009…DS-018).
pub const AUTOPILOT_STANDARDS: &[&str] = &["v5X", "v6X", "v6C", "v6U", "custom"];

/// Reference documents for the three standard areas.
pub const STANDARDS: &[(&str, &str, &str)] = &[
    (
        "autopilot",
        "Pixhawk Autopilot v5X / v6X / v6C / v6U + Bus & Connector standards (DS-009…DS-018)",
        "https://pixhawk.org/standards/#autopilot",
    ),
    (
        "payload",
        "Pixhawk Payload Bus Standard (DS-014) — MAVLink software interface, hot-swap",
        "https://pixhawk.org/standards/#payload",
    ),
    (
        "smart_battery",
        "Pixhawk Smart Battery Standard — battery management unit (draft)",
        "https://pixhawk.org/standards/#battery",
    ),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FmuProfile {
    /// Pixhawk autopilot standard: v5X | v6X | v6C | v6U | custom.
    #[serde(default = "default_standard")]
    pub standard: String,
    /// Board product name as declared by the operator (e.g. "Cube Orange").
    #[serde(default)]
    pub board: String,
    /// Connector family on the FMU (e.g. "JST-GH"), free-form.
    #[serde(default)]
    pub connector: String,
    /// FMU-to-peripheral bus standard (e.g. "Pixhawk Bus", "CAN").
    #[serde(default)]
    pub bus: String,
}

fn default_standard() -> String {
    "v6X".to_string()
}

impl Default for FmuProfile {
    fn default() -> Self {
        Self {
            standard: default_standard(),
            board: String::new(),
            connector: String::new(),
            bus: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PayloadDeviceProfile {
    /// camera | gimbal | actuator | gripper | other
    pub kind: String,
    pub name: String,
    /// MAVLink component id on the payload bus (1..=250), if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_id: Option<u8>,
    /// Bus port / bus name it is attached to (e.g. "PAY1", "CAN1").
    #[serde(default)]
    pub bus_port: String,
    /// Whether the device supports hot-swap on the payload bus.
    #[serde(default)]
    pub hot_swap: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PayloadBusProfile {
    /// Primary payload bus port name.
    #[serde(default)]
    pub port: String,
    /// mavlink | can | serial
    #[serde(default = "default_protocol")]
    pub protocol: String,
    #[serde(default)]
    pub hot_swap: bool,
    #[serde(default)]
    pub devices: Vec<PayloadDeviceProfile>,
}

fn default_protocol() -> String {
    "mavlink".to_string()
}

impl Default for PayloadBusProfile {
    fn default() -> Self {
        Self {
            port: String::new(),
            protocol: default_protocol(),
            hot_swap: false,
            devices: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SmartBatteryProfile {
    #[serde(default)]
    pub present: bool,
    /// LiPo | Li-ion | LiFePO4 | NiMH | other
    #[serde(default)]
    pub chemistry: String,
    #[serde(default)]
    pub cells: u8,
    #[serde(default)]
    pub capacity_mah: u32,
    #[serde(default)]
    pub connector: String,
    /// smart-battery | can | mavlink — how the BMU reports to the FMU.
    #[serde(default)]
    pub bmu_protocol: String,
}

impl Default for SmartBatteryProfile {
    fn default() -> Self {
        Self {
            present: false,
            chemistry: String::new(),
            cells: 0,
            capacity_mah: 0,
            connector: String::new(),
            bmu_protocol: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PixhawkProfile {
    #[serde(default)]
    pub autopilot: FmuProfile,
    #[serde(default)]
    pub payload_bus: PayloadBusProfile,
    #[serde(default)]
    pub smart_battery: SmartBatteryProfile,
}

/// Parse the declared Pixhawk profile from a drone's `hardware` JSON.
/// Returns None when the drone declares no Pixhawk build.
pub fn parse_profile(hardware: &serde_json::Value) -> Option<PixhawkProfile> {
    let raw = hardware.get("pixhawk")?;
    serde_json::from_value(raw.clone()).ok()
}

/// Validate a `hardware.pixhawk` object (operator-supplied). Err(message)
/// is surfaced to the API caller as a validation error.
pub fn validate_profile(raw: &serde_json::Value) -> Result<PixhawkProfile, String> {
    let profile: PixhawkProfile =
        serde_json::from_value(raw.clone()).map_err(|e| format!("invalid pixhawk profile: {e}"))?;
    if !AUTOPILOT_STANDARDS.contains(&profile.autopilot.standard.as_str()) {
        return Err(format!(
            "pixhawk.autopilot.standard must be one of {}",
            AUTOPILOT_STANDARDS.join(", ")
        ));
    }
    if !["mavlink", "can", "serial", ""].contains(&profile.payload_bus.protocol.as_str()) {
        return Err("pixhawk.payload_bus.protocol must be mavlink, can or serial".into());
    }
    for d in &profile.payload_bus.devices {
        if !["camera", "gimbal", "actuator", "gripper", "other"].contains(&d.kind.as_str()) {
            return Err(format!(
                "pixhawk payload device kind '{}' unsupported",
                d.kind
            ));
        }
        if let Some(cid) = d.component_id {
            if cid == 0 || cid > 250 {
                return Err(format!(
                    "pixhawk payload device '{}' component_id must be 1..=250",
                    d.name
                ));
            }
        }
    }
    let sb = &profile.smart_battery;
    if sb.cells > 32 {
        return Err("pixhawk.smart_battery.cells must be 0..=32".into());
    }
    Ok(profile)
}

impl PixhawkProfile {
    pub fn device_kind_present(&self, kind: &str) -> bool {
        self.payload_bus.devices.iter().any(|d| d.kind == kind)
    }
    pub fn has_payload(&self) -> bool {
        !self.payload_bus.devices.is_empty()
    }
    pub fn has_smart_battery(&self) -> bool {
        self.smart_battery.present
    }
    pub fn any_hot_swap(&self) -> bool {
        self.payload_bus.hot_swap || self.payload_bus.devices.iter().any(|d| d.hot_swap)
    }
}

/// Default capability set for a newly registered drone, derived from its
/// integration type and declared Pixhawk profile. Payload/BMU capabilities
/// are only granted when a device/battery is actually declared.
pub fn default_capabilities(
    integration_type: &str,
    hardware: &serde_json::Value,
) -> serde_json::Value {
    let profile = parse_profile(hardware);
    let (
        telemetry,
        position,
        arm_disarm,
        takeoff_land,
        return_to_home,
        mission_commands,
        mission_upload,
    ) = match integration_type {
        "SIMULATION" => (true, true, true, true, true, true, true),
        "MAVLINK" | "PX4" | "ARDUPILOT" => (true, true, true, true, true, true, true),
        _ => (false, false, false, false, false, false, false),
    };
    let (camera_control, gimbal_control, actuator_control, smart_battery, payload_hot_swap) =
        match (&profile, integration_type) {
            // Simulation drones emulate the full surface for training/testing.
            (_, "SIMULATION") => (true, true, true, true, true),
            (Some(p), _) => (
                p.device_kind_present("camera"),
                p.device_kind_present("gimbal"),
                p.device_kind_present("actuator") || p.device_kind_present("gripper"),
                p.has_smart_battery(),
                p.any_hot_swap(),
            ),
            // ArduPilot drones may declare payload/BMU under hardware.ardupilot.
            _ => crate::ardupilot::payload_presence(hardware),
        };
    serde_json::json!({
        "telemetry": telemetry,
        "position": position,
        "arm_disarm": arm_disarm,
        "takeoff_land": takeoff_land,
        "return_to_home": return_to_home,
        "mission_commands": mission_commands,
        "mission_upload": mission_upload,
        "camera_control": camera_control,
        "gimbal_control": gimbal_control,
        "actuator_control": actuator_control,
        "smart_battery": smart_battery,
        "payload_hot_swap": payload_hot_swap,
        "flight_logs": telemetry,
    })
}

/// Summary document for `GET /drones/{id}/pixhawk`.
pub fn profile_summary(
    integration_type: &str,
    hardware: &serde_json::Value,
    capabilities: &serde_json::Value,
) -> serde_json::Value {
    let profile = parse_profile(hardware);
    serde_json::json!({
        "integration_type": integration_type,
        "profile": profile.clone().unwrap_or_default(),
        "declared": profile.is_some(),
        "subsystems": {
            "fmu": profile.as_ref().map(|p| !p.autopilot.standard.is_empty()).unwrap_or(false),
            "payload": profile.as_ref().map(|p| p.has_payload()).unwrap_or(false),
            "smart_battery": profile.as_ref().map(|p| p.has_smart_battery()).unwrap_or(false),
        },
        "capabilities": capabilities,
        "standards": STANDARDS.iter().map(|(area, title, url)| {
            serde_json::json!({"area": area, "title": title, "url": url})
        }).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> serde_json::Value {
        serde_json::json!({
            "pixhawk": {
                "autopilot": {"standard": "v6X", "board": "Cube Orange", "connector": "JST-GH", "bus": "CAN"},
                "payload_bus": {"port": "PAY1", "protocol": "mavlink", "hot_swap": true, "devices": [
                    {"kind": "camera", "name": "Survey Cam", "component_id": 100, "bus_port": "PAY1", "hot_swap": true},
                    {"kind": "gimbal", "name": "3-axis gimbal", "component_id": 154, "bus_port": "PAY1", "hot_swap": false},
                    {"kind": "actuator", "name": "Drop servo", "component_id": 140, "bus_port": "AUX1", "hot_swap": false}
                ]},
                "smart_battery": {"present": true, "chemistry": "LiPo", "cells": 6, "capacity_mah": 16000, "connector": "AS150", "bmu_protocol": "can"}
            }
        })
    }

    #[test]
    fn profile_parses_validates_and_derives_capabilities() {
        let hw = sample();
        let p = parse_profile(&hw).unwrap();
        assert_eq!(p.autopilot.standard, "v6X");
        assert!(p.device_kind_present("camera"));
        assert!(p.has_smart_battery());
        validate_profile(&hw["pixhawk"]).unwrap();

        let caps = default_capabilities("PX4", &hw);
        assert_eq!(caps["telemetry"], true);
        assert_eq!(caps["mission_upload"], true);
        assert_eq!(caps["camera_control"], true);
        assert_eq!(caps["gimbal_control"], true);
        assert_eq!(caps["actuator_control"], true);
        assert_eq!(caps["smart_battery"], true);
        assert_eq!(caps["payload_hot_swap"], true);

        // No declared payload/battery -> those capabilities stay off (honest).
        let bare = default_capabilities("PX4", &serde_json::json!({}));
        assert_eq!(bare["telemetry"], true);
        assert_eq!(bare["camera_control"], false);
        assert_eq!(bare["smart_battery"], false);
    }

    #[test]
    fn profile_rejects_bad_standard_and_component_id() {
        let mut bad = sample();
        bad["pixhawk"]["autopilot"]["standard"] = serde_json::json!("v9Z");
        assert!(validate_profile(&bad["pixhawk"]).is_err());
        let mut bad2 = sample();
        bad2["pixhawk"]["payload_bus"]["devices"][0]["component_id"] = serde_json::json!(300);
        assert!(validate_profile(&bad2["pixhawk"]).is_err());
    }
}
