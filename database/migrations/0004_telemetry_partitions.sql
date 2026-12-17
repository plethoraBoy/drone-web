-- Monthly range partitioning for telemetry_events(event_time).
--
-- Postgres requires every unique constraint on a partitioned table to include
-- the partition key, so UNIQUE(dedupe_key) cannot survive as-is. Idempotency is
-- preserved with a small non-partitioned ledger (telemetry_dedupe) that is
-- claimed in the same transaction as the event insert. Partitions are created
-- ahead of time by ensure_telemetry_partitions(), called on service startup;
-- a DEFAULT partition keeps out-of-range timestamps from failing ingestion.

-- 1. Move the existing table aside. Constraint/index names must be free for
--    the new parent table.
ALTER TABLE telemetry_events RENAME TO telemetry_events_legacy;
ALTER TABLE telemetry_events_legacy RENAME CONSTRAINT telemetry_events_pkey TO telemetry_events_legacy_pkey;
ALTER TABLE telemetry_events_legacy RENAME CONSTRAINT telemetry_events_dedupe_key_key TO telemetry_events_legacy_dedupe_key_key;
ALTER TABLE telemetry_events_legacy RENAME CONSTRAINT telemetry_events_drone_id_fkey TO telemetry_events_legacy_drone_id_fkey;
ALTER TABLE telemetry_events_legacy RENAME CONSTRAINT telemetry_events_organization_id_fkey TO telemetry_events_legacy_organization_id_fkey;
ALTER INDEX idx_telemetry_drone_time RENAME TO idx_telemetry_events_legacy_drone_time;
ALTER INDEX idx_telemetry_org_time RENAME TO idx_telemetry_events_legacy_org_time;

-- 2. New partitioned parent with the same columns.
CREATE TABLE telemetry_events (
  id UUID NOT NULL DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  source TEXT NOT NULL DEFAULT 'MANUAL', -- SIMULATION|MAVLINK|PX4|ARDUPILOT|MANUAL
  sequence BIGINT,
  dedupe_key TEXT NOT NULL,
  flight_mode TEXT,
  armed BOOLEAN,
  lat DOUBLE PRECISION, lng DOUBLE PRECISION,
  altitude DOUBLE PRECISION, relative_altitude DOUBLE PRECISION,
  ground_speed DOUBLE PRECISION, vertical_speed DOUBLE PRECISION,
  heading DOUBLE PRECISION, pitch DOUBLE PRECISION, roll DOUBLE PRECISION, yaw DOUBLE PRECISION,
  flight_duration_secs DOUBLE PRECISION,
  mission_progress DOUBLE PRECISION,
  gps_fix INTEGER, satellites INTEGER, gps_accuracy DOUBLE PRECISION,
  battery_pct DOUBLE PRECISION, battery_voltage DOUBLE PRECISION, battery_current DOUBLE PRECISION,
  battery_temp DOUBLE PRECISION, battery_remaining_secs DOUBLE PRECISION, battery_health DOUBLE PRECISION,
  signal_strength DOUBLE PRECISION, latency_ms DOUBLE PRECISION, link_quality DOUBLE PRECISION, packet_loss DOUBLE PRECISION,
  imu JSONB NOT NULL DEFAULT '{}', compass_status TEXT, barometer DOUBLE PRECISION,
  sensor_health JSONB NOT NULL DEFAULT '{}', motor_status JSONB NOT NULL DEFAULT '{}', fc_warnings JSONB NOT NULL DEFAULT '[]',
  camera_status JSONB NOT NULL DEFAULT '{}', payload JSONB NOT NULL DEFAULT '{}',
  raw JSONB NOT NULL DEFAULT '{}',
  event_time TIMESTAMPTZ NOT NULL,
  received_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (id, event_time),
  UNIQUE (dedupe_key, event_time)
) PARTITION BY RANGE (event_time);

CREATE INDEX idx_telemetry_drone_time ON telemetry_events(drone_id, event_time DESC);
CREATE INDEX idx_telemetry_org_time ON telemetry_events(organization_id, event_time DESC);

-- 3. Idempotency ledger: one row per accepted dedupe_key.
CREATE TABLE telemetry_dedupe (
  dedupe_key TEXT PRIMARY KEY,
  first_seen_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_telemetry_dedupe_seen ON telemetry_dedupe(first_seen_at);
INSERT INTO telemetry_dedupe (dedupe_key, first_seen_at)
  SELECT dedupe_key, min(received_at) FROM telemetry_events_legacy GROUP BY dedupe_key
  ON CONFLICT DO NOTHING;

-- 4. Partition management helpers.
CREATE OR REPLACE FUNCTION ensure_telemetry_partitions(months_ahead INT DEFAULT 6)
RETURNS INT AS $$
DECLARE
  m DATE;
  i INT;
  n INT := 0;
BEGIN
  FOR i IN 0..GREATEST(months_ahead, 0) LOOP
    m := (date_trunc('month', now()) + make_interval(months => i))::date;
    BEGIN
      EXECUTE format(
        'CREATE TABLE IF NOT EXISTS %I PARTITION OF telemetry_events FOR VALUES FROM (%L) TO (%L)',
        'telemetry_events_y' || to_char(m, 'YYYY"m"MM'),
        m, (m + interval '1 month')::date
      );
      n := n + 1;
    EXCEPTION WHEN others THEN
      -- e.g. rows already sit in the DEFAULT partition for this range.
      RAISE NOTICE 'telemetry partition for % not created: %', m, SQLERRM;
    END;
  END LOOP;
  RETURN n;
END $$ LANGUAGE plpgsql;

CREATE OR REPLACE FUNCTION drop_telemetry_partitions_before(cutoff TIMESTAMPTZ)
RETURNS INT AS $$
DECLARE
  cutoff_name TEXT := 'telemetry_events_y' || to_char(date_trunc('month', cutoff), 'YYYY"m"MM');
  r RECORD;
  n INT := 0;
BEGIN
  FOR r IN
    SELECT c.relname
    FROM pg_inherits i
    JOIN pg_class c ON c.oid = i.inhrelid
    JOIN pg_class p ON p.oid = i.inhparent
    WHERE p.relname = 'telemetry_events'
      AND c.relname LIKE 'telemetry_events_y%'
  LOOP
    IF r.relname < cutoff_name THEN
      EXECUTE format('DROP TABLE %I', r.relname);
      n := n + 1;
    END IF;
  END LOOP;
  DELETE FROM telemetry_dedupe WHERE first_seen_at < cutoff;
  RETURN n;
END $$ LANGUAGE plpgsql;

-- 5. Backfill: one partition per month spanning the legacy data (and a few
--    months ahead), then move the rows.
DO $$
DECLARE
  m DATE;
  maxm DATE;
BEGIN
  SELECT
    date_trunc('month', COALESCE(min(event_time), now()))::date,
    date_trunc('month', GREATEST(COALESCE(max(event_time), now()), now()) + interval '2 months')::date
  INTO m, maxm
  FROM telemetry_events_legacy;

  WHILE m <= maxm LOOP
    EXECUTE format(
      'CREATE TABLE IF NOT EXISTS %I PARTITION OF telemetry_events FOR VALUES FROM (%L) TO (%L)',
      'telemetry_events_y' || to_char(m, 'YYYY"m"MM'),
      m, (m + interval '1 month')::date
    );
    m := (m + interval '1 month')::date;
  END LOOP;
END $$;

INSERT INTO telemetry_events SELECT * FROM telemetry_events_legacy;

-- Catches out-of-range timestamps; ensure_telemetry_partitions() keeps it empty
-- for normal operation.
CREATE TABLE telemetry_events_default PARTITION OF telemetry_events DEFAULT;

DROP TABLE telemetry_events_legacy;

SELECT ensure_telemetry_partitions(6);
