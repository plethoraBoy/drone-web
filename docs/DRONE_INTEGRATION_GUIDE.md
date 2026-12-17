# Drone Integration Guide

All adapters implement one trait in `crates/platform-core/src/adapters.rs`:

```rust
trait DroneAdapter {
    fn name/protocol/is_connected/capabilities
    // connect, telemetry, position, connection status,
    // authorized commands, command status, flight logs (service-level)
}
```

## Current state (honest)
| Adapter | Status | Notes |
|---|---|---|
| SimulationAdapter | **Working** | Runs in telemetry-service; emits labelled synthetic telemetry every 2 s for `integration_type=SIMULATION` drones; supports the full command lifecycle in the simulator. |
| MavlinkAdapter (PX4/ArduPilot) | Implemented as adapter boundary; **not connected** | Reports NOT_CONFIGURED/DISCONNECTED until a real endpoint is set and reachable. Commands to such drones are REJECTED with an explicit error — never faked. |
| Vendor SDKs | Via same trait | Add a module per vendor behind the trait; business services (missions/commands/telemetry) do not change. Credentials must stay server-side. |

## Connecting a real MAVLink drone (bring-up checklist)
1. Register the drone with `integration_type` = MAVLINK/PX4/ARDUPILOT and its serial.
2. Register an integration with the UDP/TCP endpoint (`host:port`) the aircraft/companion computer exposes.
3. Run the MAVLink bridge that forwards normalized samples to
   `POST /drones/{id}/telemetry` (or wire the mavlink crate into the adapter) — `source` set to the real protocol.
4. Press **Test connection** in Integrations; status flips only on a verified reachable endpoint.
5. Verify telemetry appears in Telemetry/Tracking with `source=MAVLINK|PX4|ARDUPILOT`, then test commands first on the ground/simulator.

Never bypass the flight controller's native failsafes (low-battery RTL, geofence, lost-link). The platform adds authorization, validation and audit on top — it does not replace FC safety.
