# Local Development Guide

## Prerequisites
Docker + Docker Compose (Rust and Node toolchains are **not** required on the host;
everything builds in containers). Node 18+ only if you want to run the frontend on the host.

## Full stack
```bash
docker compose up --build
```
Frontend http://localhost:3010 · Gateway http://localhost:8010/api/v1 · sign in with the seeded admin (README).

## Backend only (iterate faster)
```bash
docker compose up -d postgres redis
docker compose up --build auth-service fleet-service telemetry-service mission-service ops-service gateway
```
Rebuild a single service after edits: `docker compose up -d --build telemetry-service`.
Rust builds use a shared cargo cache mount; build services sequentially if you ever see registry unpack errors.

## Frontend on host (optional)
```bash
cd frontend
npm install
NEXT_PUBLIC_API_URL=http://localhost:8010/api/v1 NEXT_PUBLIC_WS_URL=ws://localhost:8013/ws/fleet npm run dev
```

## Useful checks
- Health: `curl localhost:8010/health`
- Logs: `docker compose logs -f telemetry-service`
- DB: `docker compose exec postgres psql -U drone drone_ops`
- Redis: `docker compose exec redis redis-cli keys 'drone:*'`

## Conventions
- New features: migration first (`database/migrations/NNNN_name.sql`), then service code, then UI.
- Every mutation writes an audit row via `platform_core::audit`.
- Capability-gated UI must mirror backend checks; never hardcode telemetry.
