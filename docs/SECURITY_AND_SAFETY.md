# Security & Safety

## Security controls implemented
- JWT access (1 h) + rotating refresh tokens stored hashed-by-JTI in `user_sessions` with revocation; Argon2id password hashing; login/logout audited.
- Browser sessions use `HttpOnly; SameSite=Strict` cookies (`aero_access` on `/`, `aero_refresh` scoped to `/api/v1/auth`). `Secure` is on everywhere except plain-HTTP development (`COOKIE_SECURE` overrides). Tokens are never stored in JavaScript-accessible storage. API clients keep bearer tokens.
- Logout revokes the session from the signature-verified refresh token alone (works after the access token expires); session responses are `Cache-Control: no-store`.
- RBAC roles: platform_super_admin, organization_admin, fleet_manager, operator, mission_planner, analyst, viewer — enforced server-side per endpoint (gateway + services re-validate).
- Organization isolation on every query; cross-org access returns 404. Verified by tenant-isolation tests.
- Gateway: JWT validation (bearer or cookie), per-IP rate limiting (600/min), correlation IDs, credentialed CORS, and an Origin allow-list for browser state changes (CSRF defence in depth on top of SameSite, also covering login). Session cookies are forwarded only to auth-service; other services receive the validated bearer token.
- Media downloads are forced attachments with `X-Content-Type-Options: nosniff` and `Cache-Control: no-store`; uploads are size-capped and base64-decoded strictly. S3 object keys and bucket names are validated before use.
- No drone/device credentials are ever exposed to the browser; integration credentials are stored server-side only, sealed with AES-256-GCM (`CREDENTIAL_ENCRYPTION_KEY`), and API keys are shown once, stored hashed.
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
- Set `CREDENTIAL_ENCRYPTION_KEY` (32 bytes, base64 or hex) and keep it in your secret manager, not in the repo; ops-service refuses to boot in production without it. Rotating it requires re-sealing stored integration credentials.
- Integration credentials are reversibly encrypted in the database (AES-256-GCM) because they must be usable outbound; they are never returned by the API.
- Put device-control endpoints on a private network/VPN; only the gateway and telemetry WS are public-ish.
- Back up PostgreSQL (see DEPLOYMENT_GUIDE) and rotate API keys regularly.

This platform is for lawful, authorized drone operations. It does not support weaponization,
collision targeting, or unauthorized person tracking.
