-- Drone Operations Platform initial schema (PostgreSQL, UUID keys, org isolation).
CREATE EXTENSION IF NOT EXISTS pgcrypto;

CREATE TABLE organizations (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  name TEXT NOT NULL,
  slug TEXT NOT NULL UNIQUE,
  plan TEXT NOT NULL DEFAULT 'standard',
  settings JSONB NOT NULL DEFAULT '{}',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE teams (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (organization_id, name)
);

CREATE TABLE roles (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  name TEXT NOT NULL UNIQUE,
  description TEXT NOT NULL DEFAULT '',
  permissions JSONB NOT NULL DEFAULT '[]'
);

-- Platform roles: platform_super_admin, organization_admin, fleet_manager,
-- operator, mission_planner, analyst, viewer
INSERT INTO roles (name, description, permissions) VALUES
 ('platform_super_admin','Full platform access','["*"]'),
 ('organization_admin','Organization administration','["org:admin","user:admin","drone:write","mission:approve","command:execute"]'),
 ('fleet_manager','Fleet management','["drone:write","maintenance:write"]'),
 ('operator','Drone operator','["mission:execute","command:execute","alert:ack"]'),
 ('mission_planner','Mission planning','["mission:write","mission:submit"]'),
 ('analyst','Analytics read access','["analytics:read","media:read"]'),
 ('viewer','Read-only access','["read"]')
ON CONFLICT (name) DO NOTHING;

CREATE TABLE users (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID REFERENCES organizations(id) ON DELETE SET NULL,
  email TEXT NOT NULL UNIQUE,
  password_hash TEXT NOT NULL,
  full_name TEXT NOT NULL DEFAULT '',
  role TEXT NOT NULL DEFAULT 'viewer' REFERENCES roles(name),
  mfa_enabled BOOLEAN NOT NULL DEFAULT false,
  mfa_secret TEXT,
  is_active BOOLEAN NOT NULL DEFAULT true,
  last_login_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE user_roles (
  user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  role_id UUID NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
  PRIMARY KEY (user_id, role_id)
);

CREATE TABLE user_sessions (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  refresh_jti TEXT NOT NULL UNIQUE,
  user_agent TEXT NOT NULL DEFAULT '',
  ip_address TEXT NOT NULL DEFAULT '',
  expires_at TIMESTAMPTZ NOT NULL,
  revoked_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE drone_models (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  manufacturer TEXT NOT NULL,
  model TEXT NOT NULL,
  category TEXT NOT NULL DEFAULT 'multi-rotor',
  UNIQUE (manufacturer, model)
);

CREATE TABLE drones (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  team_id UUID REFERENCES teams(id) ON DELETE SET NULL,
  assigned_operator_id UUID REFERENCES users(id) ON DELETE SET NULL,
  drone_code TEXT NOT NULL,
  serial_number TEXT NOT NULL,
  name TEXT NOT NULL,
  manufacturer TEXT NOT NULL DEFAULT '',
  model TEXT NOT NULL DEFAULT '',
  category TEXT NOT NULL DEFAULT 'multi-rotor',
  registration_number TEXT NOT NULL DEFAULT '',
  purchase_date DATE,
  warranty_until DATE,
  firmware_version TEXT NOT NULL DEFAULT '',
  hardware_version TEXT NOT NULL DEFAULT '',
  integration_type TEXT NOT NULL DEFAULT 'MANUAL', -- SIMULATION|MAVLINK|PX4|ARDUPILOT|MANUAL
  integration_endpoint TEXT,
  status TEXT NOT NULL DEFAULT 'OFFLINE', -- ONLINE|OFFLINE|IN_FLIGHT|MAINTENANCE|ARCHIVED
  health_status TEXT NOT NULL DEFAULT 'UNKNOWN', -- HEALTHY|WARNING|CRITICAL|UNKNOWN
  maintenance_status TEXT NOT NULL DEFAULT 'OK',
  flight_mode TEXT,
  current_mission_id UUID,
  hardware JSONB NOT NULL DEFAULT '{}',
  capabilities JSONB NOT NULL DEFAULT '{}',
  configuration JSONB NOT NULL DEFAULT '{}',
  home_lat DOUBLE PRECISION,
  home_lng DOUBLE PRECISION,
  last_lat DOUBLE PRECISION,
  last_lng DOUBLE PRECISION,
  last_altitude DOUBLE PRECISION,
  battery_pct DOUBLE PRECISION,
  signal_strength DOUBLE PRECISION,
  last_seen_at TIMESTAMPTZ,
  total_flight_hours DOUBLE PRECISION NOT NULL DEFAULT 0,
  total_flights INTEGER NOT NULL DEFAULT 0,
  archived_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (organization_id, drone_code),
  UNIQUE (serial_number)
);
CREATE INDEX idx_drones_org ON drones(organization_id) WHERE archived_at IS NULL;
CREATE INDEX idx_drones_status ON drones(status);

CREATE TABLE drone_hardware (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  kind TEXT NOT NULL, -- flight_controller|gps|imu|compass|motor|esc|battery|camera|sensor|comms
  name TEXT NOT NULL DEFAULT '',
  details JSONB NOT NULL DEFAULT '{}',
  UNIQUE (drone_id, kind, name)
);

CREATE TABLE drone_components (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  component TEXT NOT NULL,
  serial_number TEXT NOT NULL DEFAULT '',
  installed_at DATE,
  status TEXT NOT NULL DEFAULT 'OK',
  details JSONB NOT NULL DEFAULT '{}'
);

CREATE TABLE drone_capabilities (
  drone_id UUID PRIMARY KEY REFERENCES drones(id) ON DELETE CASCADE,
  capabilities JSONB NOT NULL DEFAULT '{}',
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE drone_configurations (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  config JSONB NOT NULL DEFAULT '{}',
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE drone_assignments (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  user_id UUID REFERENCES users(id) ON DELETE SET NULL,
  team_id UUID REFERENCES teams(id) ON DELETE SET NULL,
  role TEXT NOT NULL DEFAULT 'operator',
  assigned_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  released_at TIMESTAMPTZ
);

CREATE TABLE drone_status_history (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  status TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT '',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Telemetry: one normalized row per device message. Raw vendor payload kept
-- in `raw` JSONB. `dedupe_key` makes ingestion idempotent.
CREATE TABLE telemetry_events (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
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
  UNIQUE (dedupe_key)
);
CREATE INDEX idx_telemetry_drone_time ON telemetry_events(drone_id, event_time DESC);
CREATE INDEX idx_telemetry_org_time ON telemetry_events(organization_id, event_time DESC);

CREATE TABLE telemetry_positions (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  lat DOUBLE PRECISION NOT NULL, lng DOUBLE PRECISION NOT NULL,
  altitude DOUBLE PRECISION, heading DOUBLE PRECISION,
  event_time TIMESTAMPTZ NOT NULL,
  UNIQUE (drone_id, event_time)
);
CREATE INDEX idx_positions_drone_time ON telemetry_positions(drone_id, event_time DESC);

CREATE TABLE telemetry_batteries (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  pct DOUBLE PRECISION, voltage DOUBLE PRECISION, current DOUBLE PRECISION, temp DOUBLE PRECISION,
  event_time TIMESTAMPTZ NOT NULL
);
CREATE INDEX idx_batt_drone_time ON telemetry_batteries(drone_id, event_time DESC);

CREATE TABLE telemetry_gps (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  fix INTEGER, satellites INTEGER, accuracy DOUBLE PRECISION,
  event_time TIMESTAMPTZ NOT NULL
);

CREATE TABLE telemetry_communications (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  signal_strength DOUBLE PRECISION, latency_ms DOUBLE PRECISION, link_quality DOUBLE PRECISION,
  event_time TIMESTAMPTZ NOT NULL
);

CREATE TABLE telemetry_sensors (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  sensor TEXT NOT NULL,
  values JSONB NOT NULL DEFAULT '{}',
  event_time TIMESTAMPTZ NOT NULL
);

CREATE TABLE telemetry_health (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  health JSONB NOT NULL DEFAULT '{}',
  event_time TIMESTAMPTZ NOT NULL
);

CREATE TABLE telemetry_ingestion_errors (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID,
  error TEXT NOT NULL,
  payload JSONB NOT NULL DEFAULT '{}',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE flight_sessions (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  mission_id UUID,
  started_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  ended_at TIMESTAMPTZ,
  distance_m DOUBLE PRECISION NOT NULL DEFAULT 0,
  max_altitude DOUBLE PRECISION NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'OPEN', -- OPEN|COMPLETED|FAILED
  source TEXT NOT NULL DEFAULT 'SIMULATION'
);
CREATE INDEX idx_sessions_drone ON flight_sessions(drone_id, started_at DESC);
CREATE INDEX idx_sessions_open ON flight_sessions(drone_id) WHERE status = 'OPEN';

CREATE TABLE geofences (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  kind TEXT NOT NULL DEFAULT 'circle', -- circle|polygon|keep_out
  center_lat DOUBLE PRECISION, center_lng DOUBLE PRECISION, radius_m DOUBLE PRECISION,
  polygon JSONB NOT NULL DEFAULT '[]',
  max_altitude_m DOUBLE PRECISION NOT NULL DEFAULT 120,
  max_speed_ms DOUBLE PRECISION NOT NULL DEFAULT 15,
  is_active BOOLEAN NOT NULL DEFAULT true,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE missions (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  drone_id UUID REFERENCES drones(id) ON DELETE SET NULL,
  operator_id UUID REFERENCES users(id) ON DELETE SET NULL,
  created_by UUID REFERENCES users(id) ON DELETE SET NULL,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  objectives JSONB NOT NULL DEFAULT '[]',
  camera_actions JSONB NOT NULL DEFAULT '[]',
  status TEXT NOT NULL DEFAULT 'DRAFT',
  -- DRAFT|VALIDATION_PENDING|PENDING_APPROVAL|APPROVED|SCHEDULED|READY|RUNNING|PAUSED|COMPLETED|CANCELLED|FAILED
  launch_lat DOUBLE PRECISION, launch_lng DOUBLE PRECISION,
  landing_lat DOUBLE PRECISION, landing_lng DOUBLE PRECISION,
  estimated_distance_m DOUBLE PRECISION,
  estimated_duration_secs DOUBLE PRECISION,
  validation_result JSONB NOT NULL DEFAULT '{}',
  approved_by UUID REFERENCES users(id) ON DELETE SET NULL,
  approved_at TIMESTAMPTZ,
  scheduled_at TIMESTAMPTZ,
  started_at TIMESTAMPTZ, completed_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_missions_org ON missions(organization_id, created_at DESC);
CREATE INDEX idx_missions_drone ON missions(drone_id);

CREATE TABLE mission_waypoints (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  mission_id UUID NOT NULL REFERENCES missions(id) ON DELETE CASCADE,
  seq INTEGER NOT NULL,
  lat DOUBLE PRECISION NOT NULL, lng DOUBLE PRECISION NOT NULL,
  altitude_m DOUBLE PRECISION NOT NULL DEFAULT 50,
  speed_ms DOUBLE PRECISION,
  action TEXT NOT NULL DEFAULT 'waypoint',
  UNIQUE (mission_id, seq)
);

CREATE TABLE mission_assignments (
  mission_id UUID NOT NULL REFERENCES missions(id) ON DELETE CASCADE,
  user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  role TEXT NOT NULL DEFAULT 'operator',
  PRIMARY KEY (mission_id, user_id)
);

CREATE TABLE mission_approvals (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  mission_id UUID NOT NULL REFERENCES missions(id) ON DELETE CASCADE,
  approver_id UUID REFERENCES users(id) ON DELETE SET NULL,
  decision TEXT NOT NULL, -- APPROVED|REJECTED
  comment TEXT NOT NULL DEFAULT '',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE mission_events (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  mission_id UUID NOT NULL REFERENCES missions(id) ON DELETE CASCADE,
  event TEXT NOT NULL,
  detail JSONB NOT NULL DEFAULT '{}',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE flight_commands (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  mission_id UUID REFERENCES missions(id) ON DELETE SET NULL,
  command_type TEXT NOT NULL, -- ARM|DISARM|TAKEOFF|LAND|RETURN_TO_HOME|HOLD|MISSION_START|MISSION_PAUSE|MISSION_RESUME|GOTO|CAMERA
  payload JSONB NOT NULL DEFAULT '{}',
  status TEXT NOT NULL DEFAULT 'CREATED',
  -- CREATED|VALIDATED|APPROVED|SENT|ACKNOWLEDGED|EXECUTING|COMPLETED|REJECTED|FAILED|EXPIRED|CANCELLED|UNKNOWN
  requested_by UUID REFERENCES users(id) ON DELETE SET NULL,
  idempotency_key TEXT NOT NULL,
  expires_at TIMESTAMPTZ NOT NULL,
  acknowledged_at TIMESTAMPTZ, completed_at TIMESTAMPTZ,
  error TEXT NOT NULL DEFAULT '',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (drone_id, idempotency_key)
);
CREATE INDEX idx_commands_drone ON flight_commands(drone_id, created_at DESC);

CREATE TABLE flight_command_events (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  command_id UUID NOT NULL REFERENCES flight_commands(id) ON DELETE CASCADE,
  status TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT '',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE media_files (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  drone_id UUID REFERENCES drones(id) ON DELETE SET NULL,
  mission_id UUID REFERENCES missions(id) ON DELETE SET NULL,
  uploaded_by UUID REFERENCES users(id) ON DELETE SET NULL,
  name TEXT NOT NULL,
  mime_type TEXT NOT NULL DEFAULT 'application/octet-stream',
  size_bytes BIGINT NOT NULL DEFAULT 0,
  storage_path TEXT NOT NULL DEFAULT '',
  checksum_sha256 TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT 'image', -- image|video|log|sensor|attachment|report
  metadata JSONB NOT NULL DEFAULT '{}',
  captured_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_media_org ON media_files(organization_id, created_at DESC);

CREATE TABLE sensor_datasets (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID REFERENCES drones(id) ON DELETE CASCADE,
  mission_id UUID REFERENCES missions(id) ON DELETE SET NULL,
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  sensor TEXT NOT NULL DEFAULT '',
  record_count INTEGER NOT NULL DEFAULT 0,
  quality JSONB NOT NULL DEFAULT '{}',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE alerts (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  drone_id UUID REFERENCES drones(id) ON DELETE SET NULL,
  mission_id UUID REFERENCES missions(id) ON DELETE SET NULL,
  category TEXT NOT NULL, -- LOW_BATTERY|CRITICAL_BATTERY|DISCONNECTED|GPS_DEGRADED|COMMS_UNSTABLE|TELEMETRY_GAP|SENSOR_FAILURE|FC_WARNING|GEOFENCE_VIOLATION|MISSION_FAILED|MAINTENANCE_REQUIRED|HEALTH_WARNING
  severity TEXT NOT NULL DEFAULT 'WARNING', -- INFORMATION|WARNING|HIGH|CRITICAL
  title TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'ACTIVE', -- ACTIVE|ACKNOWLEDGED|RESOLVED
  acknowledged_by UUID REFERENCES users(id) ON DELETE SET NULL,
  acknowledged_at TIMESTAMPTZ,
  assigned_to UUID REFERENCES users(id) ON DELETE SET NULL,
  resolved_at TIMESTAMPTZ,
  dedupe_key TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_alerts_org_status ON alerts(organization_id, status, severity);
CREATE UNIQUE INDEX idx_alerts_dedupe_active ON alerts(dedupe_key) WHERE status = 'ACTIVE' AND dedupe_key IS NOT NULL;

CREATE TABLE alert_events (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  alert_id UUID NOT NULL REFERENCES alerts(id) ON DELETE CASCADE,
  event TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT '',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE notifications (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID REFERENCES users(id) ON DELETE CASCADE,
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT 'alert',
  is_read BOOLEAN NOT NULL DEFAULT false,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE maintenance_records (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  record_type TEXT NOT NULL DEFAULT 'inspection', -- inspection|service|battery|firmware|component|repair
  title TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  performed_by TEXT NOT NULL DEFAULT '',
  cost NUMERIC(12,2),
  performed_at DATE NOT NULL DEFAULT CURRENT_DATE,
  next_due_date DATE,
  status TEXT NOT NULL DEFAULT 'COMPLETED',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_maintenance_drone ON maintenance_records(drone_id, performed_at DESC);

CREATE TABLE maintenance_schedules (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  interval_days INTEGER NOT NULL DEFAULT 90,
  next_due_date DATE NOT NULL,
  is_active BOOLEAN NOT NULL DEFAULT true,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE battery_records (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  drone_id UUID NOT NULL REFERENCES drones(id) ON DELETE CASCADE,
  battery_serial TEXT NOT NULL DEFAULT '',
  cycles INTEGER NOT NULL DEFAULT 0,
  health_pct DOUBLE PRECISION,
  capacity_mah DOUBLE PRECISION,
  installed_at DATE,
  retired_at TIMESTAMPTZ
);

CREATE TABLE drone_integrations (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  protocol TEXT NOT NULL DEFAULT 'mavlink', -- simulation|mavlink|px4|ardupilot|vendor
  endpoint TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'NOT_CONFIGURED', -- CONNECTED|DISCONNECTED|NOT_CONFIGURED|ERROR
  supported_devices TEXT NOT NULL DEFAULT '',
  last_heartbeat_at TIMESTAMPTZ,
  last_sync_at TIMESTAMPTZ,
  config JSONB NOT NULL DEFAULT '{}',
  last_error TEXT NOT NULL DEFAULT '',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE integration_connections (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  integration_id UUID NOT NULL REFERENCES drone_integrations(id) ON DELETE CASCADE,
  status TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT '',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE integration_credentials (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  integration_id UUID NOT NULL REFERENCES drone_integrations(id) ON DELETE CASCADE,
  kind TEXT NOT NULL DEFAULT 'api_key',
  encrypted_value TEXT NOT NULL, -- ciphertext only; never returned by the API
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE integration_events (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  integration_id UUID NOT NULL REFERENCES drone_integrations(id) ON DELETE CASCADE,
  event TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT '',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE api_keys (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  key_hash TEXT NOT NULL,
  created_by UUID REFERENCES users(id) ON DELETE SET NULL,
  last_used_at TIMESTAMPTZ,
  revoked_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE audit_logs (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id UUID,
  actor_id UUID,
  actor_email TEXT NOT NULL DEFAULT '',
  action TEXT NOT NULL,
  entity_type TEXT NOT NULL DEFAULT '',
  entity_id UUID,
  detail JSONB NOT NULL DEFAULT '{}',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_audit_org_time ON audit_logs(organization_id, created_at DESC);

INSERT INTO organizations (id, name, slug) VALUES
 ('11111111-1111-1111-1111-111111111111','Skyline Survey Co','skyline-survey')
ON CONFLICT (slug) DO NOTHING;
INSERT INTO teams (organization_id, name) VALUES
 ('11111111-1111-1111-1111-111111111111','Survey Team A'),
 ('11111111-1111-1111-1111-111111111111','Inspection Team B')
ON CONFLICT DO NOTHING;
INSERT INTO geofences (organization_id, name, kind, center_lat, center_lng, radius_m, max_altitude_m, max_speed_ms) VALUES
 ('11111111-1111-1111-1111-111111111111','Central Operations Area','circle',51.5074,-0.1278,5000,120,15)
ON CONFLICT DO NOTHING;
