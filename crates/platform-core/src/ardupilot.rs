//! ArduPilot vehicle profiles and flight-mode tables.
//!
//! ArduPilot (https://ardupilot.org/) is the open-source autopilot firmware
//! behind Copter, Plane, Rover, Sub and more. AeroOps models each registered
//! ArduPilot drone's declared vehicle type/frame in `hardware.ardupilot`,
//! derives the vehicle type from the MAVLink `MAV_TYPE` on auto-discovery,
//! and maps platform mode names to ArduPilot `custom_mode` numbers for
//! `SET_MODE`. Only well-established mode numbers are mapped by name; any
//! numeric `custom_mode` can always be passed through directly.

use serde::{Deserialize, Serialize};

/// Vehicle types supported by ArduPilot firmware.
pub const VEHICLES: &[&str] = &[
    "Copter",
    "Plane",
    "Rover",
    "Sub",
    "Boat",
    "AntennaTracker",
    "Blimp",
    "Helicopter",
    "QuadPlane",
    "Tailsitter",
];

/// Map a MAVLink MAV_TYPE to an ArduPilot vehicle type.
pub fn vehicle_for_mav_type(mav_type: u8) -> &'static str {
    match mav_type {
        1 | 16 => "Plane", // fixed-wing, flapping-wing
        4 => "Helicopter",
        5 => "AntennaTracker",
        7 => "Blimp",  // airship
        10 => "Rover", // ground rover
        11 => "Boat",  // surface boat
        12 => "Sub",
        19 | 20 | 21 => "QuadPlane", // VTOL duo/quad/tilt-rotor
        2 | 3 | 13 | 14 | 15 | 29 | 35 | 43 => "Copter",
        _ => "Unknown",
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ArdupilotProfile {
    /// Copter | Plane | Rover | Sub | Boat | AntennaTracker | Blimp | Helicopter | QuadPlane | Tailsitter
    #[serde(default)]
    pub vehicle: String,
    /// Frame string as declared by the operator (e.g. "X4", "quadplane").
    #[serde(default)]
    pub frame: String,
}

/// Parse the declared ArduPilot profile from a drone's `hardware` JSON.
pub fn parse_profile(hardware: &serde_json::Value) -> Option<ArdupilotProfile> {
    let raw = hardware.get("ardupilot")?;
    serde_json::from_value(raw.clone()).ok()
}

/// Validate a `hardware.ardupilot` object (operator-supplied).
pub fn validate_profile(raw: &serde_json::Value) -> Result<ArdupilotProfile, String> {
    let profile: ArdupilotProfile = serde_json::from_value(raw.clone())
        .map_err(|e| format!("invalid ardupilot profile: {e}"))?;
    if !profile.vehicle.is_empty()
        && profile.vehicle != "Unknown"
        && !VEHICLES.contains(&profile.vehicle.as_str())
    {
        return Err(format!(
            "ardupilot.vehicle must be one of {}",
            VEHICLES.join(", ")
        ));
    }
    Ok(profile)
}

/// Declared payload/smart-battery presence inside `hardware.ardupilot`
/// (same shapes as the Pixhawk profile) for capability derivation.
/// Returns (camera, gimbal, actuator, smart_battery, hot_swap).
pub fn payload_presence(hardware: &serde_json::Value) -> (bool, bool, bool, bool, bool) {
    let Some(ap) = hardware.get("ardupilot") else {
        return (false, false, false, false, false);
    };
    let has_kind = |kind: &str| {
        ap["payload_bus"]["devices"]
            .as_array()
            .map(|ds| {
                ds.iter()
                    .any(|d| d.get("kind").and_then(|v| v.as_str()) == Some(kind))
            })
            .unwrap_or(false)
    };
    let hot = ap["payload_bus"]["hot_swap"].as_bool().unwrap_or(false)
        || ap["payload_bus"]["devices"]
            .as_array()
            .map(|ds| {
                ds.iter()
                    .any(|d| d.get("hot_swap").and_then(|v| v.as_bool()) == Some(true))
            })
            .unwrap_or(false);
    (
        has_kind("camera"),
        has_kind("gimbal"),
        has_kind("actuator") || has_kind("gripper"),
        ap["smart_battery"]["present"].as_bool().unwrap_or(false),
        hot,
    )
}

/// ArduCopter mode numbers (custom_mode) for the commonly used modes.
pub fn copter_mode_for_name(name: &str) -> Option<u16> {
    Some(match name.to_uppercase().as_str() {
        "STABILIZE" => 0,
        "ACRO" => 1,
        "ALT_HOLD" | "ALT_HOLD_MODE" => 2,
        "AUTO" => 3,
        "GUIDED" => 4,
        "LOITER" => 5,
        "RTL" => 6,
        "CIRCLE" => 7,
        "LAND" => 9,
        "DRIFT" => 11,
        "SPORT" => 13,
        "FLIP" => 14,
        "AUTOTUNE" => 15,
        "POSHOLD" => 16,
        "BRAKE" => 17,
        "THROW" => 18,
        "GUIDED_NO_GPS" => 20,
        "SMART_RTL" => 21,
        "FLOWHOLD" => 22,
        "FOLLOW" => 23,
        "ZIGZAG" => 24,
        _ => return None,
    })
}

/// ArduPlane mode numbers for the commonly used modes.
pub fn plane_mode_for_name(name: &str) -> Option<u16> {
    Some(match name.to_uppercase().as_str() {
        "MANUAL" => 0,
        "CIRCLE" => 1,
        "STABILIZE" => 2,
        "TRAINING" => 3,
        "ACRO" => 4,
        "FBWA" => 5,
        "FBWB" => 6,
        "CRUISE" => 7,
        "AUTO" => 10,
        "RTL" => 11,
        "LOITER" => 12,
        "GUIDED" => 15,
        "QSTABILIZE" => 17,
        "QLOITER" => 19,
        "QLAND" => 21,
        "QHOVER" => 22,
        _ => return None,
    })
}

/// ArduRover mode numbers for the commonly used modes.
pub fn rover_mode_for_name(name: &str) -> Option<u16> {
    Some(match name.to_uppercase().as_str() {
        "MANUAL" => 0,
        "ACRO" => 1,
        "STEERING" => 2,
        "HOLD" => 3,
        "LOITER" => 4,
        "FOLLOW" => 5,
        "SIMPLE" => 6,
        "DOCK" => 7,
        "AUTO" => 10,
        "RTL" => 11,
        "SMART_RTL" => 12,
        "GUIDED" => 15,
        _ => return None,
    })
}

/// Resolve a platform mode name for a vehicle type to an ArduPilot
/// custom_mode number. Sub/Boat/Tracker names are intentionally unmapped —
/// pass a numeric `custom_mode` for those vehicle types.
pub fn mode_for_name(vehicle: &str, name: &str) -> Option<u16> {
    match vehicle {
        "Plane" | "QuadPlane" | "Tailsitter" => plane_mode_for_name(name),
        "Rover" | "Boat" => rover_mode_for_name(name),
        "Copter" | "Helicopter" => copter_mode_for_name(name),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vehicle_mapping_from_mav_type() {
        assert_eq!(vehicle_for_mav_type(2), "Copter");
        assert_eq!(vehicle_for_mav_type(1), "Plane");
        assert_eq!(vehicle_for_mav_type(10), "Rover");
        assert_eq!(vehicle_for_mav_type(11), "Boat");
        assert_eq!(vehicle_for_mav_type(12), "Sub");
        assert_eq!(vehicle_for_mav_type(20), "QuadPlane");
        assert_eq!(vehicle_for_mav_type(99), "Unknown");
    }

    #[test]
    fn mode_tables_and_validation() {
        assert_eq!(copter_mode_for_name("ALT_HOLD"), Some(2));
        assert_eq!(copter_mode_for_name("loiter"), Some(5));
        assert_eq!(plane_mode_for_name("FBWA"), Some(5));
        assert_eq!(rover_mode_for_name("GUIDED"), Some(15));
        assert_eq!(mode_for_name("Sub", "AUTO"), None);
        validate_profile(&serde_json::json!({"vehicle": "Copter", "frame": "X4"})).unwrap();
        assert!(validate_profile(&serde_json::json!({"vehicle": "Rocket"})).is_err());
    }

    #[test]
    fn payload_presence_from_profile() {
        let hw = serde_json::json!({
            "ardupilot": {
                "vehicle": "Copter",
                "payload_bus": {"hot_swap": true, "devices": [{"kind": "camera"}, {"kind": "actuator"}]},
                "smart_battery": {"present": true},
            }
        });
        let (cam, gim, act, smart, hot) = payload_presence(&hw);
        assert!(cam && act && smart && hot && !gim);
    }
}
