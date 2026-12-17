# System Architecture

```
Browser (Next.js) ──HTTPS──▶ API Gateway :8010 ──▶ auth-service :8011
        │                        │                 fleet-service :8012
        │                        ├─────────────────▶ telemetry-service :8013 ──▶ /ws/fleet (JWT, org-filtered)
        │                        ├─────────────────▶ mission-service :8014
        └──ws://:8013/ws/fleet   └─────────────────▶ ops-service :8015
                                                     │
                              PostgreSQL ◀───────────┘ (all services, SQLx pool 20)
                              Redis (latest-state cache, presence, TTL 120s)
                              Media volume / MinIO (large files)
```

## Principles
- **PostgreSQL is authoritative** for drones, users, missions, commands, alerts, audit. Redis is a cache only; cached positions always carry the source event timestamp.
- **Capability-driven data**: drones declare capabilities; UI disables unsupported commands and the backend re-validates.
- **Honest status**: physical adapters are disconnected until verified; commands to them are REJECTED. Simulation data is labelled `SIM` end-to-end.
- **Tenant isolation**: every query is organization-scoped; gateway injects identity headers after JWT validation and services re-validate the bearer token.
- **Command lifecycle**: CREATED → VALIDATED → APPROVED → SENT → ACKNOWLEDGED → EXECUTING → COMPLETED (plus REJECTED/FAILED/EXPIRED/CANCELLED/UNKNOWN). Success requires adapter acknowledgement, never mere submission.

## Data flow (telemetry)
Adapter/simulator → POST /drones/{id}/telemetry → validation (coordinates, sequence) →
idempotent insert (`dedupe_key` unique: drone+sequence) → positions/batteries side tables →
drone latest-state update → flight-session open → alert evaluation (battery/GPS/geofence) →
Redis cache set → broadcast on `/ws/fleet` (org-filtered) → frontend invalidates queries.
