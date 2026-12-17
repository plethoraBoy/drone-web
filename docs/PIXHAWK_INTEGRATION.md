# Pixhawk Integration

AeroOps implements the three Pixhawk open-standard areas from
<https://pixhawk.org/standards/> as first-class parts of a drone's profile:

| Standard area | In AeroOps |
|---|---|
| **Autopilot** — Flight Management Unit (v5X / v6X / v6C / v6U, Bus & Connector standards DS‑009…DS‑018) | Declared FMU standard/board/connector in the drone profile; PX4 as the integration type (registering `PIXHAWK` normalizes to `PX4`); live identity from `AUTOPILOT_VERSION`; sensor health from `SYS_STATUS`; FMU mode commands (`SET_MODE`) |
| **Payload Bus** (DS‑014) — cameras, gimbals, actuators over a MAVLink software interface with hot‑swap | Declared devices with MAVLink component IDs and bus ports; camera/video/gimbal/servo/gripper commands; live camera, gimbal and actuator telemetry |
| **Smart Battery** — Battery Management Unit (standard in draft) | Declared BMU pack (chemistry, cells, capacity); live per‑cell voltages, charge state, time remaining, consumed charge and fault bitmask from `BATTERY_STATUS`; dedicated alarms |

Reference documents: <https://pixhawk.org/standards/> (the standards PDFs are
maintained upstream; this platform links to them and mirrors their data model,
it does not redistribute them).

## Declaring a Pixhawk build

Each drone may carry a `hardware.pixhawk` profile (set it in the Fleet dialog
for PX4/Pixhawk drones, or via the API). Example:

```json
{
  "pixhawk": {
    "autopilot":     { "standard": "v6X", "board": "Cube Orange", "connector": "JST-GH", "bus": "CAN" },
    "payload_bus":   { "port": "PAY1", "protocol": "mavlink", "hot_swap": true,
                       "devices": [
                         { "kind": "camera",   "name": "Survey Cam",   "component_id": 100, "bus_port": "PAY1", "hot_swap": true },
                         { "kind": "gimbal",   "name": "3-axis gimbal","component_id": 154, "bus_port": "PAY1", "hot_swap": false },
                         { "kind": "actuator", "name": "Drop servo",   "component_id": 140, "bus_port": "AUX1", "hot_swap": false }
                       ] },
    "smart_battery": { "present": true, "chemistry": "LiPo", "cells": 6, "capacity_mah": 16000, "connector": "AS150", "bmu_protocol": "can" }
  }
}
```

- `autopilot.standard` ∈ `v5X | v6X | v6C | v6U | custom`
- Payload device `kind` ∈ `camera | gimbal | actuator | gripper | other`,
  `component_id` ∈ `1..=250` (camera ≈ 100, servo ≈ 140, gimbal ≈ 154)
- Individual components can also be declared as `drone_hardware` rows
  (`POST /drones/{id}/hardware` with kind `camera|gimbal|actuator|gripper|battery|bmu|fmu|…`),
  which the UI's Hardware tab offers directly.

`GET /api/v1/drones/{id}/pixhawk` returns the normalized profile, merged
component rows, subsystem presence and the derived capabilities. Areas that
are not declared report `declared: false` — nothing is invented.

## Capability derivation

Default capabilities for a new drone (`platform-core::pixhawk::default_capabilities`):

- `SIMULATION` → full surface (labelled synthetic).
- `MAVLINK|PX4|ARDUPILOT` → telemetry/position/arm/takeoff/RTL/mission/mission-upload on.
- `camera_control`, `gimbal_control`, `actuator_control`, `smart_battery`,
  `payload_hot_swap` → on **only** when the matching device/pack is declared.

The command service enforces payload capabilities for physical drones:
a camera command to a drone that declares no camera is recorded and
**REJECTED** with an explicit reason, like any undeliverable command.
Explicitly supplied `capabilities` in the create/patch payload always win.

## FMU (autopilot) live data

| MAVLink message | AeroOps surface |
|---|---|
| `AUTOPILOT_VERSION` (148) | `raw.autopilot_version`: board_version, uid, flight SW version, vendor/product IDs, capabilities |
| `SYS_STATUS` (1) | `sensor_health` document (present/enabled/health masks + degraded sensor names); `FMU_SENSOR_DEGRADED` alert when an enabled sensor reports an error |
| `HEARTBEAT` | armed state + PX4 flight mode; bridge sysid remembered in Redis (`mavlink:<drone>:sysid`) so commands address the right vehicle |
| `SET_MODE` command (176) | `SET_MODE` platform command: `{mode: "AUTO"\|"MANUAL"\|"POSCTL"\|…}`, `{custom_mode: n}` or `{base_mode: n}` |

## Payload bus live data & commands

Telemetry (stored in `telemetry_events.payload` / `camera_status`, shown on
the drone's Sensors/Media views):

| Message | Content |
|---|---|
| `CAMERA_INFORMATION` (259) | vendor/model, firmware, focal length, sensor size, resolution, definition URI |
| `VIDEO_STREAM_INFORMATION` (269) | stream URI, framerate, resolution, bitrate, encoding |
| `GIMBAL_DEVICE_INFORMATION` (283) / `GIMBAL_MANAGER_INFORMATION` (280) | device identity, capability flags, axis limits |
| `GIMBAL_DEVICE_ATTITUDE_STATUS` (285) / `MOUNT_ORIENTATION` (265) | live gimbal roll/pitch/yaw (quaternion converted to degrees), failure flags → `GIMBAL_FAULT` alert |
| `SERVO_OUTPUT_RAW` (36) / `ACTUATOR_OUTPUT_STATUS` (375) | servo PWM (µs) per port, normalized actuator outputs + active mask |

Commands (`POST /drones/{id}/commands`, all audited with the usual lifecycle):

| Platform command | MAVLink | Payload |
|---|---|---|
| `CAMERA_START` / `CAMERA` | `IMAGE_START_CAPTURE` (2000) | `interval_s`, `count` (0 = until stop) |
| `CAMERA_STOP` | `IMAGE_STOP_CAPTURE` (2001) | — |
| `VIDEO_START` / `VIDEO_STOP` | `VIDEO_START_CAPTURE` (2500) / `VIDEO_STOP_CAPTURE` (2501) | `stream_id` |
| `CAMERA_TRIGGER` | `DO_TRIGGER_CONTROL` (2003) | `enabled` |
| `REQUEST_CAMERA_INFO` | `REQUEST_CAMERA_INFORMATION` (521) | — |
| `REQUEST_VIDEO_INFO` / `REQUEST_MESSAGE` | `REQUEST_MESSAGE` (512) | `message_id` for the generic form |
| `GIMBAL_POINT` | `DO_MOUNT_CONTROL` (205) | `pitch_deg`, `roll_deg`, `yaw_deg`, `yaw_absolute` |
| `GIMBAL_HOME` | `DO_MOUNT_CONTROL` (205) | zeros, earth frame |
| `ACTUATOR_SET` / `ACTUATOR_REPEAT` | `DO_SET_SERVO` (183) / `DO_REPEAT_SERVO` (184) | `instance` 1–16, `pwm_us` 500–2500 |
| `GRIPPER` | `DO_GRIPPER` (211) | `action` 1 = grab, 2 = release |

Commands are addressed to the vehicle's sysid (remembered by the bridge) and
component `1` (autopilot) by default; pass `component_id` in the payload to
address a camera (≈100) or gimbal (≈154) directly. Range validation happens
before queueing; out-of-range values are validation errors, never sent.

**Hot-swap:** devices declared with `hot_swap: true` may be attached/removed
at runtime; the bridge picks up their MAVLink heartbeats/telemetry as they
appear and commands route by component ID. The platform does not simulate
physical hot-swap detection beyond what the vehicle reports.

## Smart battery (BMU) live data

`BATTERY_STATUS` (147) is decoded in full: per-cell voltages (base + extension
cells), pack voltage (sum of reported cells), current, consumed charge/energy,
temperature, remaining %, plus extensions — time remaining, charge state
(`OK/LOW/CRITICAL/EMERGENCY/FAILED/UNHEALTHY/CHARGING/DISCHARGING`), battery
mode and fault bitmask. It lands in `raw.smart_battery` and drives alerts:

- `SMART_BATTERY_FAULT` (nonzero fault bitmask)
- `SMART_BATTERY_STATE` (CRITICAL/EMERGENCY/FAILED/UNHEALTHY charge state)
- `CELL_VOLTAGE_LOW` (weakest cell < 3.3 V)

The drone's Battery tab renders the BMU report (cells, min/max/avg, state,
time remaining, consumed, faults). The historical `telemetry_batteries` table
and `battery_*` telemetry fields are unchanged.

## Demo / simulator note

`SIMULATION` drones emulate the full surface (labelled `SIM` everywhere) but
the simulator worker only synthesizes flight telemetry; payload/BMU live data
appears only from real MAVLink bridges. Physical drones with no bridge
connected reject commands honestly, as before.

## Automatic connection (zero-config onboarding)

Connect the Pixhawk, run the companion bridge, done — no drone registration
step. The flow when hardware powers on and its bridge connects:

1. The companion (`infrastructure/companion/pixhawk_bridge.py`, or any
   mavlink-router + WebSocket forwarder) connects to
   `/ws/mavlink/auto?key=<INGEST_KEY>` (optionally `&org_code=<slug|name>`).
2. The bridge watches the vehicle's own frames: `HEARTBEAT` gives sysid/type,
   the bridge actively requests `AUTOPILOT_VERSION` (MAV_CMD 512) to learn the
   FMU **uid** and board version, component heartbeats inventory the payload
   bus, and `BATTERY_STATUS` reveals a smart battery.
3. The server binds the vehicle: an existing drone with that uid in
   `hardware.pixhawk` is matched (identity merged back into its profile,
   capabilities upgraded for discovered devices); otherwise a new `PX4`
   drone is **created automatically** (`PX4-<sysid>-<uidtail>`, serial from
   uid, status `ONLINE`, audit `drone.auto_register`,
   `pixhawk.vehicle_connected` broadcast) in the hinted organization — or the
   first organization when no hint is given. If a vehicle never reports a uid,
   binding falls back to its announced sysid after ~12 s.
4. From that moment the full bridge runs: telemetry persists as `MAVLINK`,
   commands/mission upload+download/parameters work, and the drone appears
   in Fleet/Live/Tracking automatically.

The explicit mode (`/ws/mavlink?drone_id=...`) is unchanged for pre-registered
drones, and `POST /api/v1/drones/mavlink/auto-register` (ingest key) offers
the same bind/create over HTTP for bridges that identify the vehicle first.

## Autopilot (FMU) configuration & mission download

- **Parameters.** `POST /api/v1/drones/{id}/mavlink/params` with
  `{"action":"list"}` asks the FMU to stream its parameter list
  (`PARAM_REQUEST_LIST` → `PARAM_VALUE`×N); the bridge collects them into
  Redis (`mavlink:params:<drone>`) with live progress in
  `mavlink:param:status:<drone>`. `{"action":"set","name":"MPC_XY_CRUISE_MS","value":12.5,"param_type":9}`
  writes one parameter (`PARAM_SET`); completion is the FMU's echo.
  `GET` on the same path returns status + collected values. The drone's
  Configuration tab has the operator UI (request-all, filter, set-one).
  Parameter types follow `MAV_PARAM_TYPE` (1 uint8 … 6 int32, 9 real32);
  omit `param_type` to infer float vs int32 from the value.
- **Mission download.** `POST /api/v1/drones/{id}/mavlink/mission-download`
  runs `MISSION_REQUEST_LIST` → `MISSION_COUNT` → item requests and stores
  the vehicle's mission in `mavlink:missiondl:result:<drone>`
  (status in `mavlink:missiondl:status:<drone>`), mirrored in the drone's
  Missions tab. Upload stays the mission-service `POST /missions/{id}/upload`.
- **Component discovery.** Every component heartbeat on the bus (autopilot,
  cameras, gimbals, servos) is inventoried by the bridge into
  `mavlink:<drone>:components` and surfaced in the MAVLink status response
  and `GET /drones/{id}/pixhawk` (`live_components`). This is how payload-bus
  hot-swap shows up in software: attach a device, its heartbeat appears.

## Tests

- `cargo test -p platform-core` — Pixhawk profile parse/validate/capability
  derivation, `SYS_STATUS` bitfields, extended `BATTERY_STATUS` (incl.
  truncated frames), `AUTOPILOT_VERSION`, `SERVO_OUTPUT_RAW`, gimbal/camera/
  actuator decoders, payload/mode command mapping, `PARAM_VALUE`/`PARAM_SET`
  codec, mission-download state machine, component discovery.
- `cargo test -p telemetry-service` — sensor-health naming, BMU aggregation,
  payload/camera telemetry documents, parameter union interpretation/packing.

## Companion computer

`infrastructure/companion/pixhawk_bridge.py` is a reference forwarder for the
companion attached to the Pixhawk (UDP/serial MAVLink ⇄ the platform's
`/ws/mavlink` bridge, with reconnect). See its header for usage; any
mavlink-router + WebSocket forwarder that moves raw frames both ways works.
