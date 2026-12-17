# Testing Guide

## What is verified in this delivery
1. **Builds**: `docker compose build` (all Rust services) and `npm run build` in `frontend/` (Next.js type-check + 18 routes) pass.
2. **End-to-end API workflow** (29 checks against the running stack): login, refresh token, unauthenticated rejection, fleet seeding, simulator telemetry flowing, manual ingest, duplicate-sequence rejection, critical-battery alert raise/ack/resolve, physical-drone creation, physical command REJECTED (not faked), mission create→validate→submit→approve→execute, simulated command lifecycle reaching COMPLETED with acknowledgements, mission RUNNING, command idempotency, media upload+download byte equality, dashboard aggregates, API key creation, audit log presence, second-organization registration, tenant isolation (empty fleet + 404 cross-org).
3. **WebSocket**: `/ws/fleet?token=…` connects, rejects the unauthenticated case at the service layer, and streams org-filtered `drone.telemetry.updated` events.
4. **Frontend smoke**: login page and all app routes serve HTTP 200 from the production build.

## Running the checks
```bash
docker compose up -d --build
# then exercise the API with your client of choice against http://localhost:8010/api/v1
# (login: admin@skyline.local / Admin123! when SEED_DEMO=true)
curl -s localhost:8010/health
```

## Unit tests
`platform-core` contains unit tests for password hashing and JWT round-trip
(`cargo test -p platform-core` in a Rust container). Mission-service contains
haversine/validation helpers covered end-to-end by the checks above.

## Not verified (requires hardware/credentials)
- Real MAVLink/PX4/ArduPilot flight: needs a physical aircraft or SITL bridge, configured endpoint and vendor credentials. The adapter boundary, rejection behaviour and telemetry normalization are in place; flight is not claimed.
- Email notifications, PDF report rendering, and production TLS: extension points documented in SECURITY_AND_SAFETY.md / DEPLOYMENT_GUIDE.md.
