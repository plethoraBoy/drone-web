-- Harden telemetry retention: resolve the partitioned parent by OID instead of
-- matching a bare relation name, so a same-named table in another schema can
-- never have its partitions dropped. (0004 is already applied in existing
-- databases; migrations are never edited after release.)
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
    WHERE i.inhparent = 'telemetry_events'::regclass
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
