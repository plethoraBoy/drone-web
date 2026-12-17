#!/usr/bin/env bash
# PostgreSQL backup for the drone platform. Usage: ./backup.sh [output.sql]
set -euo pipefail
OUT="${1:-backup-$(date +%Y%m%d-%H%M%S).sql}"
docker exec drone-platform-postgres-1 pg_dump -U drone drone_ops > "$OUT"
echo "Wrote $OUT ($(wc -c < "$OUT") bytes). Also back up the mediadata volume / MinIO bucket."
