# ArduPilot Integration

ArduPilot (<https://ardupilot.org/>) is the open-source autopilot firmware
behind Copter, Plane, Rover, Sub, boats, antenna trackers, blimps and more.
AeroOps speaks to it over the same MAVLink bridge as PX4/Pixhawk, with
ArduPilot-specific handling where the protocols differ:

## Vehicle profiles

Each ArduPilot drone declares `hardware.ardupilot`:
`{ "vehicle": "Copter|Plane|Rover|Sub|Boat|AntennaTracker|Blimp|Helicopter|QuadPlane|Tailsitter", "frame": "X4" }`
(set it in the Fleet dialog for `ARDUPILOT` drones; validated by
fleet-service). On auto-discovery the vehicle type is derived from the
MAVLink `MAV_TYPE` in the vehicle's HEARTBEAT (quadrotor→Copter,
fixed-wing→Plane, VTOL→QuadPlane, ground→Rover, submarine→Sub, …).
Payload devices and smart battery follow the same declared shapes as the
Pixhawk profile (`hardware.ardupilot.payload_bus` / `.smart_battery`, or
`hardware.pixhawk.*` — ArduPilot commonly runs on Pixhawk-standard FMUs).

## Flight modes & SET_MODE

Live mode labels follow ArduPilot numbering per vehicle type
(`MavState::flight_mode`): Copter (STABILIZE/ACRO/ALT_HOLD/AUTO/GUIDED/
LOITER/RTL/CIRCLE/LAND/POSHOLD/BRAKE/SMART_RTL/FOLLOW/ZIGZAG/…), Plane
(MANUAL/CIRCLE/STABILIZE/TRAINING/ACRO/FBWA/FBWB/CRUISE/AUTO/RTL/LOITER/
GUIDED/Q-modes), Rover (MANUAL/STEERING/HOLD/LOITER/AUTO/RTL/GUIDED/…).
Unknown numbers render as `APM MODE n` — never invented names.

`SET_MODE` commands are vehicle-aware: for `ARDUPILOT` drones the mission
service maps `{mode: "ALT_HOLD"}` through the vehicle's own table to
`MAV_CMD_DO_SET_MODE` with that numeric custom_mode (PX4-style packed
encoding is *not* used). Numeric `{custom_mode: n}` always passes through.
Modes without a confident mapping (e.g. Sub) reject honestly instead of
guessing.

## Mission protocol specifics

- **Upload:** ArduPilot reserves sequence 0 for home — the bridge prepends
  the launch/home item and shifts waypoints to 1..N (PX4 unchanged).
  Everything else (MISSION_COUNT/requests/ACK, retries, download) is the
  shared MAVLink mission protocol.
- **Download** reads the vehicle-stored mission back identically.

## Telemetry additions

Beyond the shared normalized stream, ArduPilot-specific health data is
decoded and surfaced:

| Message | Surface |
|---|---|
| `SCALED_IMU` (26) | `imu` column: accel (m/s²), gyro (rad/s), mag (gauss), temperature |
| `EKF_STATUS_REPORT` (193) | `sensor_health.ekf` (variances + flags); `EKF_DEGRADED` alert when attitude/velocity/position error bits are set |
| `SYS_STATUS` (1) | sensor bitfields incl. extended masks (shared with PX4) |
| `AUTOPILOT_VERSION` (148) | FMU uid/board/firmware identity (shared; used for auto-binding) |

## Parameters

The generic MAVLink parameter protocol applies unchanged — ArduPilot's
parameter set (ARMING_CHECK, FS_*, BATT_*, WPNAV_*, …) streams and sets
through the same endpoints/UI (`/drones/{id}/mavlink/params`). Per-vehicle
parameter trees differ; AeroOps stores values verbatim and never interprets
names it doesn't know.

## Automatic connection

Identical zero-config flow as Pixhawk (see `docs/PIXHAWK_INTEGRATION.md`):
connect the companion bridge in auto mode → the server identifies the
vehicle from HEARTBEAT + `AUTOPILOT_VERSION` → an ArduPilot heartbeat
(autopilot id 3) auto-binds/creates an **`ARDUPILOT`** drone (previously a
manual placeholder is upgraded from `MANUAL`, never overwritten if already
PX4/ARDUPILOT), with vehicle type from `MAV_TYPE` and capabilities from
discovered payload components. The same companion script works for both
firmwares — the firmware is detected from the vehicle itself.

## Tests

`cargo test -p platform-core` covers vehicle mapping, mode tables,
`SET_MODE` parameter mapping, `SCALED_IMU`/`EKF_STATUS_REPORT` decoding and
ArduPilot flight-mode labels; `cargo test -p telemetry-service` covers
auto-discovery identity → profile conversion for PX4 and ArduPilot.
