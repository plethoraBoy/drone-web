# Simulator Guide

The simulator lets the whole platform be exercised without hardware. It is **always labelled**:

- Drones: `integration_type=SIMULATION`, UI badge `SIM`.
- Telemetry rows: `source=SIMULATION`.
- WebSocket events and API responses carry `source`.
- Commands state "simulation adapter" in their event history.

## How it works
`telemetry-service` spawns a worker that, every 2 seconds, generates a normalized sample
for each SIMULATION drone: two drones fly circular survey patterns (MISSION mode, ~55 m,
8.5 m/s, draining battery on a synthetic curve), one sits on standby. Samples go through
the exact same ingestion pipeline as real telemetry (validation, dedupe, positions,
alerts, Redis cache, WebSocket broadcast, flight-session creation).

## Try it
1. `docker compose up --build` (seed creates 3 SIM drones: DRN-SIM-001/002 flying, DRN-SIM-003 standby).
2. Open Live Operations — drones move on the map; telemetry panel updates live.
3. Issue Takeoff/Land/etc. from the command panel: watch CREATED→…→COMPLETED with acknowledgements.
4. Create a mission on a SIM drone, validate → submit → approve (admin) → execute.
5. Test alerting: on Data Collection, ingest a manual sample with battery 8% → CRITICAL_BATTERY alert appears; acknowledge/resolve it in Alerts.

Create your own sim drone via Fleet → Add Drone → Integration type `Simulation`.
