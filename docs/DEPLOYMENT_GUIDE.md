# Deployment Guide

## Docker Compose (reference deployment)
```bash
cp .env.example .env   # set JWT_SECRET, INGEST_KEY; SEED_DEMO=false for production
docker compose up -d --build
docker compose --profile monitoring up -d   # Prometheus :9090, Grafana :3001
docker compose --profile storage up -d      # MinIO :9002 (S3-compatible media)
```
Services build from `Dockerfile.service` (Rust) and `frontend/Dockerfile` (Next.js standalone).
Ports: frontend 3010, gateway 8010, telemetry WS 8013, Postgres 5441, Redis 6381.

## Health & readiness
Every service exposes `GET /health` (database connectivity). Check:
`curl http://localhost:8010/health` and per-service ports 8011–8015 inside the network.
Structured JSON logs via `tracing` (`RUST_LOG=info`).

## Migrations & seeds
SQLx migrations in `database/migrations/` run automatically on each service startup.
Demo data is seeded only when `SEED_DEMO=true`.

## Backup / restore
```bash
# backup
docker exec drone-platform-postgres-1 pg_dump -U drone drone_ops > backup.sql
# restore into a fresh volume
docker compose down -v
docker compose up -d postgres
docker exec -i drone-platform-postgres-1 psql -U drone drone_ops < backup.sql
```
Also back up the `mediadata` volume (or your MinIO bucket) alongside the database.

## Edge proxy
`infrastructure/nginx/nginx.conf` is a starting point for TLS termination in front of
the gateway (8010) and frontend (3010). Terminate TLS there; keep services private.

## Scaling notes
Stateless services scale horizontally behind the gateway (env `*_URL` per replica set).
Telemetry writes are batched per sample with bounded pools (20 connections/service);
for very high-rate fleets, partition `telemetry_events` monthly and add Redis Streams
consumers (key layout documented in the architecture docs).
