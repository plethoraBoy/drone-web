# Database Schema

PostgreSQL 16. All primary keys are UUID (`gen_random_uuid()`), timestamps are
`timestamptz DEFAULT now()`, foreign keys are declared, and operational tables carry
`organization_id` for tenant isolation. Migrations live in `database/migrations/`
(run automatically by every service on startup via SQLx) and are versioned.

## Table groups
- **Identity**: organizations, teams, roles (7 platform roles seeded), users, user_roles, user_sessions, api_keys.
- **Fleet**: drones (soft-delete via `archived_at`), drone_models, drone_hardware, drone_components, drone_capabilities, drone_configurations, drone_assignments, drone_status_history.
- **Telemetry**: telemetry_events (normalized sample; `raw` JSONB vendor payload; `UNIQUE(dedupe_key)`), telemetry_positions, telemetry_batteries, telemetry_gps, telemetry_communications, telemetry_sensors, telemetry_health, telemetry_ingestion_errors. Indexes on (drone_id, event_time DESC) and (organization_id, event_time DESC).
- **Flight ops**: flight_sessions (partial index for OPEN), flight_commands (UNIQUE(drone_id, idempotency_key)), flight_command_events, geofences.
- **Missions**: missions, mission_waypoints, mission_assignments, mission_approvals, mission_events.
- **Media/data**: media_files (metadata only; bytes on volume/MinIO), sensor_datasets.
- **Operations**: alerts (partial unique index on active dedupe_key), alert_events, notifications, maintenance_records, maintenance_schedules, battery_records, audit_logs.
- **Integrations**: drone_integrations, integration_connections, integration_credentials (hash/ciphertext only), integration_events.

## Notes
- Passwords: Argon2id hashes only. Integration credentials: never returned by the API.
- High-volume growth path: partition `telemetry_events` by month (`event_time`) and add retention jobs; the current indexes support the expected dev/small-fleet load and historical queries are bounded by `LIMIT`.
- Demo organization/team/geofence are seeded by migration; demo users/drones are seeded by services only when `SEED_DEMO=true`.
