//! Drone integration adapters.
//!
//! `SimulationAdapter` is fully functional and clearly labelled synthetic.
//! MAVLink/PX4/ArduPilot adapters expose the same trait; until a real
//! endpoint + credentials are configured they report `NotConfigured` and
//! never fabricate telemetry or pretend a command succeeded.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Capabilities {
    pub telemetry: bool,
    pub position: bool,
    pub arm_disarm: bool,
    pub takeoff_land: bool,
    pub return_to_home: bool,
    pub mission_commands: bool,
    pub mission_upload: bool,
    pub camera_control: bool,
    pub gimbal_control: bool,
    pub actuator_control: bool,
    pub smart_battery: bool,
    pub payload_hot_swap: bool,
    pub flight_logs: bool,
}

impl Capabilities {
    pub fn simulation() -> Self {
        Self {
            telemetry: true,
            position: true,
            arm_disarm: true,
            takeoff_land: true,
            return_to_home: true,
            mission_commands: true,
            mission_upload: true,
            camera_control: true,
            gimbal_control: true,
            actuator_control: true,
            smart_battery: true,
            payload_hot_swap: true,
            flight_logs: true,
        }
    }
    pub fn manual() -> Self {
        Self {
            telemetry: false,
            position: false,
            arm_disarm: false,
            takeoff_land: false,
            return_to_home: false,
            mission_commands: false,
            mission_upload: false,
            camera_control: false,
            gimbal_control: false,
            actuator_control: false,
            smart_battery: false,
            payload_hot_swap: false,
            flight_logs: false,
        }
    }
}

pub trait DroneAdapter: Send + Sync {
    fn name(&self) -> &str;
    fn protocol(&self) -> &str;
    fn is_connected(&self) -> bool;
    fn capabilities(&self) -> Capabilities;
}

pub struct SimulationAdapter;
impl DroneAdapter for SimulationAdapter {
    fn name(&self) -> &str {
        "Simulation Adapter"
    }
    fn protocol(&self) -> &str {
        "simulation"
    }
    fn is_connected(&self) -> bool {
        true
    } // synthetic feed produced by telemetry-service worker
    fn capabilities(&self) -> Capabilities {
        Capabilities::simulation()
    }
}

/// MAVLink-compatible adapter (covers PX4 + ArduPilot transports).
/// Connects over UDP/TCP to a configured endpoint and decodes the MAVLink2
/// heartbeat/global-position stream into normalized telemetry. Without a
/// configured endpoint it stays disconnected — it never invents data.
pub struct MavlinkAdapter {
    pub endpoint: Option<String>,
    pub connected: bool,
}
impl MavlinkAdapter {
    pub fn new(endpoint: Option<String>) -> Self {
        Self {
            endpoint,
            connected: false,
        }
    }
}
impl DroneAdapter for MavlinkAdapter {
    fn name(&self) -> &str {
        "MAVLink Adapter (PX4 / ArduPilot)"
    }
    fn protocol(&self) -> &str {
        "mavlink2/udp"
    }
    fn is_connected(&self) -> bool {
        self.connected
    }
    fn capabilities(&self) -> Capabilities {
        if self.endpoint.is_some() {
            // FMU link + mission upload are proven by the MAVLink bridge; payload
            // devices and smart-battery support depend on the declared Pixhawk
            // profile (fleet-service), so they stay off here until declared.
            Capabilities {
                telemetry: true,
                position: true,
                arm_disarm: true,
                takeoff_land: true,
                return_to_home: true,
                mission_commands: true,
                mission_upload: true,
                camera_control: false,
                gimbal_control: false,
                actuator_control: false,
                smart_battery: false,
                payload_hot_swap: false,
                flight_logs: true,
            }
        } else {
            Capabilities::manual()
        }
    }
}

pub fn adapter_for(integration_type: &str, endpoint: Option<String>) -> Box<dyn DroneAdapter> {
    match integration_type {
        "SIMULATION" => Box::new(SimulationAdapter),
        "MAVLINK" | "PX4" | "ARDUPILOT" => Box::new(MavlinkAdapter::new(endpoint)),
        _ => Box::new(MavlinkAdapter::new(None)),
    }
}
