# MAVLink Integration

MAVLink 2 is the wire protocol for PX4 and ArduPilot (via UDP/TCP to a companion
computer or telemetry radio). The platform speaks it natively through the
**MAVLink bridge** in `telemetry-service`:

- Wire codec: `platform-core::mavlink` (MAVLink v1/v2 framing, CRC-16/MCRF4XX
  with per-message CRC_EXTRA seeds, message decoders, `COMMAND_LONG` encoder).
- Vehicle state: `MavState` accumulates `HEARTBEAT`, `SYS_STATUS`, `GPS_RAW_INT`,
  `ATTITUDE`, `GLOBAL_POSITION_INT`, `VFR_HUD`, `BATTERY_STATUS`,
  `MISSION_CURRENT`, `COMMAND_ACK`, `AUTOPILOT_VERSION`, `SERVO_OUTPUT_RAW`,
  `ACTUATOR_OUTPUT_STATUS`, `MOUNT_ORIENTATION`,
  `GIMBAL_DEVICE_ATTITUDE_STATUS`, `GIMBAL_DEVICE_INFORMATION`,
  `GIMBAL_MANAGER_INFORMATION`, `CAMERA_INFORMATION` and
  `VIDEO_STREAM_INFORMATION` into one normalized picture.
- Pixhawk hardware standards (FMU / Payload Bus / Smart Battery) are modelled
  as a declared per-drone profile — see `docs/PIXHAWK_INTEGRATION.md`.
  ArduPilot firmware gets the same treatment (vehicle types, mode tables,
  home-item rule) — see `docs/ARDUPILOT_INTEGRATION.md`.

## Connecting a vehicle

The bridge is a binary WebSocket (or HTTP) endpoint on the telemetry service:

| Endpoint | Purpose |
|---|---|
| `ws://localhost:8013/ws/mavlink?drone_id=<uuid>&key=<INGEST_KEY>` | Bidirectional bridge (raw MAVLink v1/v2 frames as binary messages) |
| `ws://localhost:8013/ws/mavlink/auto?key=<INGEST_KEY>[&org_code=<slug>]` | Zero-config bridge: server identifies the vehicle (HEARTBEAT + AUTOPILOT_VERSION uid) and auto-binds/creates its drone record — see PIXHAWK_INTEGRATION.md |
| `POST /api/v1/drones/mavlink/auto-register` (`x-ingest-key`) | HTTP bind/create a drone from a known vehicle identity; returns `drone_id` |
| `POST /api/v1/drones/{id}/mavlink` (`x-ingest-key` header) | One-shot frame ingest |
| `GET /api/v1/drones/{id}/mavlink/status` | Bridge online state + endpoints for that vehicle |

The drone must be registered with integration type `MAVLINK`, `PX4` or
`ARDUPILOT`. Any process that can emit raw MAVLink bytes over a binary
WebSocket works as a bridge, e.g. a companion computer running
`mavlink-router` (UDP 14550) plus a small `pymavlink` + `websockets` forwarder:

```python
# companion sketch: UDP 14550 -> ws://<gcs>:8013/ws/mavlink
mav = mavutil.mavlink_connection('udp:127.0.0.1:14550')
# forward mav.recv() bytes to the websocket, write websocket frames to the UDP link
```

When the bridge connects, the platform marks it online for 30 s (refreshed
while the socket is open) and Live Operations shows **Vehicle Connected**.
Frames are persisted with `source = MAVLINK`; nothing is synthesized.

## Message mapping (normalized sample)
| MAVLink message | Platform fields |
|---|---|
| GLOBAL_POSITION_INT | lat, lng, altitude (AGL from relative_alt), heading, ground/vertical speed |
| ATTITUDE | roll, pitch, yaw |
| SYS_STATUS | battery %/voltage/current |
| GPS_RAW_INT | gps_fix, satellites, gps_accuracy (eph) |
| HEARTBEAT | armed state, flight mode (PX4/ArduPilot mode tables) |
| BATTERY_STATUS | pack voltage/current/temp, remaining % |
| VFR_HUD | groundspeed, heading, throttle, climb rate |
| MISSION_CURRENT | active mission sequence |
| AUTOPILOT_VERSION | FMU board version / uid / firmware (`raw.autopilot_version`) |
| SYS_STATUS sensors | sensor health document + degraded-sensor alerts |
| BATTERY_STATUS (extended) | per-cell voltages, charge state, time remaining, faults (`raw.smart_battery`, BMU alerts) |
| CAMERA_INFORMATION / VIDEO_STREAM_INFORMATION | `camera_status` + payload video stream |
| GIMBAL_* / MOUNT_ORIENTATION | gimbal angles/limits/failures (`payload.gimbal`) |
| SERVO_OUTPUT_RAW / ACTUATOR_OUTPUT_STATUS | servo PWM + actuator outputs (`payload`) |

## Commands over the bridge

1. Operator submits a command (`ARM`, `TAKEOFF`, `LAND`, `RTL`, `GOTO`, …).
2. `mission-service` validates role/capability and checks that the bridge is
   online (`mavlink:<drone>:online`).
3. The matching `COMMAND_LONG` is encoded and pushed to Redis
   (`mavlink:tx:<drone>`); the bridge relays it to the vehicle and the command
   records `SENT`.
4. The vehicle's `COMMAND_ACK` is matched back to the command (by `MAV_CMD`),
   updating it to `ACKNOWLEDGED` or `FAILED` with the vehicle's result.

If no bridge is connected, commands are **rejected** with an explicit reason
(never faked).

## Mission upload over the bridge

Full waypoint uploads use the standard MAVLink mission protocol (implemented in
`platform-core::mavlink::MissionUpload` and driven by the bridge):

1. `POST /api/v1/missions/{id}/upload` (mission-service) checks the mission is
   `APPROVED`/`READY`/`SCHEDULED`, the assigned drone speaks MAVLink and the
   bridge is online, then queues a job on `mavlink:mission:<drone>`.
2. The bridge sends `MISSION_COUNT` and answers every
   `MISSION_REQUEST_INT` with `MISSION_ITEM_INT` (or `MISSION_ITEM` for
   vehicles that use the legacy float request).
3. The vehicle's `MISSION_ACK` ends the exchange; progress and the final
   `MAV_MISSION_RESULT` are mirrored into
   `mavlink:mission:status:<mission>` (600 s TTL) and terminal states are
   written to `mission_events`.
4. `GET /api/v1/missions/{id}/upload` returns the live state
   (`QUEUED` → `UPLOADING` → `ACCEPTED|REJECTED|TIMEOUT|ABORTED`).

Details worth knowing:

- The exchange retries each step (5 s timeout, 3 retries) and gives up honestly
  rather than claiming success.
- For ArduPilot (detected from `HEARTBEAT`), sequence 0 is reserved for home:
  the bridge prepends the launch/home position so the first real waypoint is
  not swallowed. PX4 receives the waypoints unchanged.
- Uploading only writes the mission to the vehicle. Starting it is still the
  separately authorized `MISSION_START` command (`POST /missions/{id}/execute`).

## Safety
- The platform never sends raw MAVLink from the browser; commands go through
  the mission service with idempotency keys, expiry (60 s) and audit events.
- PX4/ArduPilot failsafes (geofence, low battery, lost link) remain
  authoritative on the flight controller.
- Device ingest is authenticated with the shared ingest key (or an operator
  JWT); the bridge never invents telemetry for offline vehicles.

## Tests
`cargo test -p platform-core` covers the codec: CRC known answer, v1/v2
round-trips, stream resync with garbage and split frames, corrupt-frame
rejection, state accumulation, command mapping, `COMMAND_ACK` decoding, and the
mission protocol (MISSION_COUNT/MISSION_ITEM[_INT]/MISSION_ACK round-trips plus
the upload state machine: retries, timeout and invalid-sequence handling).
