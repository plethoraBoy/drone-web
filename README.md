# AeroOps — Drone Operations Management Platform

Production-oriented platform for centralized drone fleet management, live GPS tracking,
telemetry collection, mission planning, and authorized flight commands — with a modern
dark control-center UI (Next.js) and a Rust/Axum microservice backend (PostgreSQL + Redis).

## Quick start (Docker)

```bash
cp .env.example .env        # adjust secrets for non-dev use
docker compose up --build
```

- Frontend: http://localhost:3010
- API gateway: http://localhost:8010/api/v1
- Postgres (host): localhost:5441 · Redis (host): localhost:6381
- Optional profiles: `docker compose --profile monitoring up` (Prometheus :9090, Grafana :3001), `--profile storage` (MinIO :9002)

### Demo accounts (only when `SEED_DEMO=true`, the compose default)

| Role | Email | Password |
|---|---|---|
| Organization Admin | admin@skyline.local | Admin123! |
| Operator | operator@skyline.local | Operator123! |

Three **SIMULATION** drones are seeded and labelled `SIM` everywhere. Their telemetry is
synthetic (source=`SIMULATION` in the database and UI) — it is never presented as physical
hardware data. Set `SEED_DEMO=false` for production-like deployments.

## Architecture at a glance

| Service | Port (internal) | Responsibility |
|---|---|---|
| `gateway` | 8010 | JWT validation, rate limiting, correlation IDs, routing to services |
| `auth-service` | 8011 | Users, organizations, teams, roles, sessions, refresh tokens (Argon2id) |
| `fleet-service` | 8012 | Drone registry, hardware, capabilities, assignments, history |
| `telemetry-service` | 8013 | Telemetry ingestion (idempotent), positions, simulator worker, geofence/alert evaluation, `/ws/fleet` |
| `mission-service` | 8014 | Missions (draft→validate→approve→execute), secure command lifecycle, geofence checks |
| `ops-service` | 8015 | Alerts, analytics/CSV export, maintenance, media library, integrations registry, API keys, audit logs |

PostgreSQL is the authoritative store; Redis holds latest-state/presence caches with TTLs.
Large media files are stored on a volume (MinIO via the `storage` profile for S3-compatible deployments).

## Honest-status rules built into the product

- A drone is only `CONNECTED` when a real link (or the simulator worker) is verified.
- Physical-adapter commands are **REJECTED** when no adapter is configured — never reported successful.
- Simulation data is labelled `SIM` in UI, API responses and stored rows.
- Missing telemetry fields are shown as unavailable, not invented zeros.
- Frontend never talks to hardware; every command goes gateway → mission service → adapter, with audit logging.

## Documentation

See `docs/` — architecture, microservices, database schema, API, WebSocket events,
integration guides (MAVLink/Pixhawk/PX4/ArduPilot), simulator guide, security & safety,
deployment, local development and testing.

## Verification performed

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` (46 tests: MAVLink codec, Pixhawk/ArduPilot profiles, auth policy, mission validation, pagination/JWT/passwords).
- `docker compose build` for all services; frontend `next build` passes (18 routes).
- API integration suite `node scripts/integration.mjs` (17 checks against the running stack): login, registration restrictions, refresh-token rotation and reuse detection, RBAC escalation rejection, tenant isolation, forged identity-header rejection, WebSocket tickets, simulated command lifecycle to COMPLETED.
- WebSocket `/ws/fleet` verified delivering org-filtered telemetry events (single-use ticket auth; the access token never appears in a URL).
- CI (`.github/workflows/ci.yml`) runs the Rust and frontend checks plus the compose-backed API suite.

## Security posture

- Public registration always creates a `viewer`; roles and organizations are assigned only through authorized, audited admin workflows. Platform administrators are bootstrapped from `BOOTSTRAP_ADMIN_EMAIL`/`BOOTSTRAP_ADMIN_PASSWORD`.
- Refresh tokens are single-use (rotation + reuse detection revokes the session family); `/auth/logout-all` revokes every session.
- Services trust only signature-verified bearer tokens; the gateway never forwards client-supplied identity headers and rate-limits on the real peer IP.
- `APP_ENV=production` refuses to boot with development secrets, demo seeding, or no Redis.
