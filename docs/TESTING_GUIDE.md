# Testing Guide

## Test layers

1. **Rust unit tests** — `cargo test --workspace`
   - `platform-core`: MAVLink codec/state, Pixhawk and ArduPilot profiles, JWT/password
     primitives, session-cookie parsing/attributes, AES-256-GCM credential
     encryption (round-trip, wrong key, tampering, hex keys).
   - `auth-service`: registration/role policy and login throttling.
   - `ops-service`: S3 key validation, SigV4 helpers and an optional MinIO round-trip
     (`S3_*` configured).
   - `telemetry-service`: parameter packing, auto-discovery, mission-upload mapping.

2. **API integration suite** — `node scripts/integration.mjs` against the running stack
   (`docker compose up -d --build`). It reports its own pass/fail count and exits
   non-zero on failure. Coverage includes:
   - gateway health; admin login; `/auth/me`
   - HttpOnly cookie sessions: `Set-Cookie` flags, refresh-cookie path scope,
     no tokens in the browser JSON body, cookie authentication, foreign-origin
     (CSRF) rejection for refresh and login, same-origin refresh rotation,
     and logout revocation from the refresh cookie alone
   - registration restrictions (privileged role/organization rejected, viewer created)
   - refresh-token rotation, replay rejection and family revocation
   - RBAC escalation rejection and tenant isolation (foreign IDs are 404)
   - forged identity headers rejected by telemetry-service directly
   - WebSocket ticket issuance, API-key creation/exchange/rejection
   - simulated command lifecycle reaching COMPLETED

3. **Browser E2E** — `cd frontend && npx playwright test` (Playwright + Chromium).
   Requires the stack on `http://localhost:3010` (override with `E2E_BASE_URL` /
   `E2E_API_URL`). Tests in `frontend/e2e/`:
   - anonymous visitors are redirected to `/login`
   - login sets `HttpOnly` access/refresh cookies with the expected paths; neither
     `document.cookie` nor `localStorage` contains a token
   - the cookie session survives a full page reload
   - cookie-authenticated writes with a foreign `Origin` are rejected (403)
   - sign-out clears the session and re-protects the app
   - wrong credentials show an error and do not sign in

4. **Builds / CI** — `.github/workflows/ci.yml` runs `cargo fmt --check`, clippy,
   `cargo test`, frontend typecheck/build, and the compose-backed API suite.

## Running locally

```bash
docker compose up -d --build
node scripts/integration.mjs
cd frontend && npx playwright test
```

Demo login when `SEED_DEMO=true`: `admin@skyline.local / Admin123!`.

## Not verified (requires hardware/credentials)

- Real MAVLink/PX4/ArduPilot flight: needs a physical aircraft or SITL bridge, a
  configured endpoint and vendor credentials. The adapter boundary, rejection
  behaviour and telemetry normalization are covered by unit tests; real flight is
  not claimed.
- Email notifications, PDF report rendering and production TLS: extension points
  documented in SECURITY_AND_SAFETY.md / DEPLOYMENT_GUIDE.md.
- Live MinIO: the compose `storage` profile is provided, but the S3 media backend was
  round-trip tested against an S3-compatible endpoint rather than a live MinIO server.
