# Security & Safety

## Security controls implemented
- JWT access (8 h) + rotating refresh tokens stored hashed-by-JTI in `user_sessions` with revocation; Argon2id password hashing; login/logout audited.
- RBAC roles: platform_super_admin, organization_admin, fleet_manager, operator, mission_planner, analyst, viewer — enforced server-side per endpoint (gateway + services re-validate).
- Organization isolation on every query; cross-org access returns 404. Verified by tenant-isolation tests.
- Gateway: JWT validation, per-IP rate limiting (600/min), correlation IDs, CORS.
- No drone/device credentials are ever exposed to the browser; integration credentials are stored server-side only (hash/ciphertext columns) and API keys are shown once, stored hashed.
- Telemetry ingest requires a user JWT or the `INGEST_KEY`; coordinates are range-validated; ingestion is idempotent by sequence.
- Audit log (`audit_logs`) for logins, drone/mission/command/alert/media/export/API-key changes.
- WebSocket fleet stream requires the same JWT and filters events by organization.

## Flight safety controls implemented
- Commands require operator/admin role + drone ownership + declared capability support.
- Safety-critical commands (ARM toggle-off/DISARM, LAND) require explicit confirmation in the UI.
- Mission validation checks waypoints against active geofences and altitude ceilings, drone assignment and latest battery (<25% blocks).
- Command lifecycle requires adapter acknowledgement before COMPLETED; physical adapters that are not configured REJECT commands.
- Idempotency keys prevent duplicate execution; commands expire after 60 s.
- Manufacturer flight-controller failsafes are never bypassed or disabled by this platform.

## Deployment hardening checklist
- Change `JWT_SECRET` and `INGEST_KEY`; set `SEED_DEMO=false`; use TLS at the edge (see `infrastructure/nginx/`).
- Store integration/vendor credentials in a KMS/age-encrypted vault, not plaintext env files; the DB columns are ciphertext-only by design.
- Put device-control endpoints on a private network/VPN; only the gateway and telemetry WS are public-ish.
- Back up PostgreSQL (see DEPLOYMENT_GUIDE) and rotate API keys regularly.

This platform is for lawful, authorized drone operations. It does not support weaponization,
collision targeting, or unauthorized person tracking.
