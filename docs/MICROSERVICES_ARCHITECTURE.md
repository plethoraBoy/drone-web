# Microservices Architecture

Rust workspace (`Cargo.toml`) with a shared `platform-core` crate (config, errors,
JWT, Argon2id, audit helper, pagination, adapters trait, seed) and six independently
buildable binaries under `services/`. Each service owns its domain tables and exposes
`/health`; the gateway is the only public API entry point.

| Service | Owns | Key endpoints |
|---|---|---|
| gateway | routing, JWT check, rate limit (600/min/IP), correlation IDs | `/api/v1/*`, `/health` |
| auth-service | organizations, teams, users, roles, user_sessions | `/auth/*`, `/users`, `/organizations`, `/teams`, `/roles` |
| fleet-service | drones, drone_hardware, drone_capabilities, assignments, status history | `/drones/*` |
| telemetry-service | telemetry_events (+positions/batteries/gps/comms/sensors/health side tables), flight_sessions, simulator, WS | `/drones/{id}/telemetry*`, `/tracking/*`, `/ws/fleet` |
| mission-service | missions, waypoints, approvals, flight_commands + events, geofences | `/missions/*`, `/drones/{id}/commands`, `/commands/*` |
| ops-service | alerts, notifications, maintenance, media_files, integrations, api_keys, audit_logs, analytics | `/alerts`, `/analytics/*`, `/maintenance`, `/media`, `/integrations`, `/audit-logs` |

Service-to-service communication is via direct HTTP through the gateway for external
traffic; telemetry/command internals share PostgreSQL + Redis (single source of truth)
rather than chatty RPC, which keeps the deployment simple while services remain
independently deployable binaries.
