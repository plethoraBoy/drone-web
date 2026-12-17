# API Documentation

Base path: `/api/v1` on the gateway (port 8010). All responses use
`{ "data": … }` on success and `{ "error": { "code", "message" } }` on failure.
Authentication: browsers use HttpOnly session cookies (`aero_access`, `aero_refresh`)
set by `/auth/login`; API clients send `Authorization: Bearer <access_token>` (1 h).
API clients can request tokens in the JSON body with the header
`x-session-mode: bearer` (the browser frontend never does). Telemetry ingest also
accepts `x-ingest-key: <INGEST_KEY>`.

## Auth (auth-service)
- `POST /auth/login` {email,password} → sets cookies; body `{user, expires_in}`
  (`x-session-mode: bearer` adds `access_token`/`refresh_token`)
- `POST /auth/register` {email,password,full_name,organization_name?,role?}
- `POST /auth/refresh` (cookie or {refresh_token}) → rotates the session and sets new cookies
- `POST /auth/logout` [{refresh_token}] (clears cookies) · `POST /auth/logout-all`
- `GET /auth/me` · `GET /users` · `PATCH /users/{id}` (org admin)
- `GET|POST /organizations`, `GET|PATCH /organizations/{id}`, `GET|POST /teams`, `GET /roles`

## Fleet (fleet-service)
- `GET /drones?page&page_size&q&status` → paged list
- `POST /drones` (org_admin/fleet_manager) — code, serial, manufacturer, model, integration_type (MANUAL|SIMULATION|MAVLINK|PX4|PIXHAWK|ARDUPILOT; PIXHAWK normalizes to PX4), hardware/capabilities JSON. `hardware.pixhawk` declares the Pixhawk build (FMU standard v5X/v6X/v6C/v6U, payload-bus devices, smart battery) and is validated; default capabilities derive from it (see `docs/PIXHAWK_INTEGRATION.md`)
- `GET|PATCH /drones/{id}`, `DELETE /drones/{id}` (archive)
- `GET /drones/{id}/capabilities|health|history|hardware|pixhawk`, `POST /drones/{id}/hardware` (kinds incl. `fmu|autopilot|battery|bmu|camera|gimbal|actuator|gripper|payload`)

## Telemetry & tracking (telemetry-service)
- `POST /drones/{id}/telemetry` — normalized sample; idempotent by `sequence` (duplicate → `{accepted:false,duplicate:true}`)
- `GET /drones/{id}/telemetry/latest|history?limit&from&to`, `GET /drones/{id}/positions`, `GET /drones/{id}/sensors`
- `GET /tracking/fleet`, `GET /tracking/drones/{id}`, `GET /tracking/drones/{id}/history`

## Missions & commands (mission-service)
- `GET|POST /missions`, `GET|PATCH /missions/{id}`, `POST /missions/{id}/duplicate|validate|submit|approve|execute|pause|cancel|complete`
- `POST /missions/{id}/upload` → queues a MAVLink mission upload for the assigned drone (requires APPROVED/READY/SCHEDULED + online bridge); `GET /missions/{id}/upload` returns live progress (`QUEUED|UPLOADING|ACCEPTED|REJECTED|TIMEOUT|ABORTED`)
- `POST /drones/{id}/commands` {command_type, payload?, mission_id?, idempotency_key?} → lifecycle-tracked command. Flight: `ARM|DISARM|TAKEOFF|LAND|RETURN_TO_HOME|HOLD|MISSION_START|MISSION_PAUSE|MISSION_RESUME|GOTO|CAMERA`. Payload bus: `CAMERA_START|CAMERA_STOP|CAMERA_TRIGGER|VIDEO_START|VIDEO_STOP|REQUEST_CAMERA_INFO|REQUEST_VIDEO_INFO|REQUEST_MESSAGE|GIMBAL_POINT|GIMBAL_HOME|ACTUATOR_SET|ACTUATOR_REPEAT|GRIPPER` (require the matching declared capability on physical drones). FMU: `SET_MODE` {mode|custom_mode|base_mode}
- `GET /drones/{id}/commands`, `GET /commands/{id}`, `POST /commands/{id}/cancel`
- `GET /geofences`

## Ops (ops-service)
- `GET /alerts?status&severity`, `POST /alerts/{id}/acknowledge|resolve`, `GET /notifications`
- `GET /analytics/dashboard|fleet|flights|missions|battery`, `GET /analytics/export.csv` (audit-logged)
- `GET|POST /maintenance`, `PATCH /maintenance/{id}`
- `GET|POST /media`, `GET /media/{id}/download`, `DELETE /media/{id}` (POST accepts JSON with `content_base64`)
- `GET|POST /integrations`, `PATCH /integrations/{id}`, `POST /integrations/{id}/test`
- `GET /audit-logs`, `GET|POST /api-keys` (raw key returned once), `GET /data/datasets`

Health: `GET /health` on gateway and every service.
