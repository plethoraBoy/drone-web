export interface Drone {
  id: string;
  drone_code: string;
  serial_number: string;
  name: string;
  manufacturer: string;
  model: string;
  category: string;
  registration_number: string;
  organization_id: string;
  team_id: string | null;
  assigned_operator_id: string | null;
  status: string;
  health_status: string;
  maintenance_status: string;
  flight_mode: string | null;
  current_mission_id: string | null;
  firmware_version: string;
  hardware_version: string;
  integration_type: string;
  hardware: Record<string, unknown>;
  capabilities: Record<string, boolean>;
  home_lat: number | null;
  home_lng: number | null;
  last_lat: number | null;
  last_lng: number | null;
  battery_pct: number | null;
  signal_strength: number | null;
  last_seen_at: string | null;
  total_flight_hours: number;
  total_flights: number;
  created_at: string;
}

export interface TrackingDrone {
  id: string;
  drone_code: string;
  name: string;
  manufacturer?: string;
  model?: string;
  status: string;
  health_status: string;
  flight_mode: string | null;
  integration_type: string;
  lat: number | null;
  lng: number | null;
  altitude: number | null;
  battery_pct: number | null;
  signal_strength: number | null;
  last_seen_at: string | null;
  home_lat: number | null;
  home_lng: number | null;
}

export interface TelemetrySample {
  event_time: string;
  source: string;
  lat: number | null;
  lng: number | null;
  altitude: number | null;
  relative_altitude: number | null;
  ground_speed: number | null;
  vertical_speed: number | null;
  heading: number | null;
  pitch: number | null;
  roll: number | null;
  yaw: number | null;
  battery_pct: number | null;
  battery_voltage: number | null;
  battery_current: number | null;
  battery_temp: number | null;
  battery_remaining_secs: number | null;
  battery_health: number | null;
  signal_strength: number | null;
  gps_fix: number | null;
  satellites: number | null;
  gps_accuracy: number | null;
  flight_mode: string | null;
  armed: boolean | null;
  flight_duration_secs: number | null;
  mission_progress: number | null;
}

export interface Mission {
  id: string;
  name: string;
  description: string;
  status: string;
  drone_id: string | null;
  drone_name?: string;
  operator_id: string | null;
  launch_lat: number | null;
  launch_lng: number | null;
  landing_lat: number | null;
  landing_lng: number | null;
  estimated_distance_m: number | null;
  objectives: unknown[];
  camera_actions: unknown[];
  validation_result: Record<string, unknown> | null;
  scheduled_at: string | null;
  created_at: string;
  waypoints?: Waypoint[];
}

export interface Waypoint {
  id?: string;
  seq: number;
  lat: number;
  lng: number;
  altitude_m: number;
  speed_ms: number | null;
  action: string;
}

export interface FlightCommand {
  id: string;
  drone_id: string;
  mission_id: string | null;
  command_type: string;
  status: string;
  payload: Record<string, unknown>;
  error: string;
  idempotency_key: string;
  created_at: string;
  acknowledged_at: string | null;
  completed_at: string | null;
  events?: { status: string; detail: string; created_at: string }[];
}

export interface Alert {
  id: string;
  category: string;
  severity: string;
  title: string;
  description: string;
  status: string;
  drone_id: string | null;
  drone_name?: string;
  created_at: string;
  acknowledged_at: string | null;
  resolved_at: string | null;
}

export interface DashboardData {
  total_drones: number;
  online: number;
  in_flight: number;
  offline: number;
  maintenance_required: number;
  critical_alerts: number;
  active_alerts: number;
  active_missions: number;
  total_missions: number;
  completed_missions: number;
  failed_missions: number;
  mission_completion_rate: number;
  total_flight_hours: number;
  activity_30d: { day: string; flights: number }[];
  health_distribution: { label: string; value: number }[];
  battery_fleet: { drone_code: string; battery_pct: number | null; status: string }[];
  recent_flights: Record<string, unknown>[];
  recent_alerts: Alert[];
}

export interface Paged<T> {
  items: T[];
  total: number;
  page: number;
  page_size: number;
}

export interface UserInfo {
  id: string;
  email: string;
  full_name: string;
  role: string;
  organization_id: string | null;
}

/** Declared Pixhawk build (hardware.pixhawk) — FMU standard, payload bus, smart battery. */
export interface PixhawkProfile {
  autopilot: { standard: string; board: string; connector: string; bus: string };
  payload_bus: {
    port: string;
    protocol: string;
    hot_swap: boolean;
    devices: { kind: string; name: string; component_id?: number; bus_port: string; hot_swap: boolean }[];
  };
  smart_battery: { present: boolean; chemistry: string; cells: number; capacity_mah: number; connector: string; bmu_protocol: string };
}

export interface PixhawkSummary {
  drone_id?: string;
  integration_type: string;
  profile: PixhawkProfile;
  declared: boolean;
  subsystems: { fmu: boolean; payload: boolean; smart_battery: boolean };
  capabilities: Record<string, boolean>;
  standards: { area: string; title: string; url: string }[];
  devices?: { id: string; kind: string; name: string; details: Record<string, unknown> }[];
}

export interface SmartBatterySample {
  battery_id?: number | null;
  function?: number | null;
  type?: number | null;
  cells_v?: number[];
  cell_count?: number | null;
  min_cell_v?: number | null;
  max_cell_v?: number | null;
  avg_cell_v?: number | null;
  charge_state?: string | null;
  charge_state_code?: number | null;
  time_remaining_s?: number | null;
  current_consumed_mah?: number | null;
  energy_consumed?: number | null;
  mode?: number | null;
  fault_bitmask?: number | null;
}

export interface MavlinkParamExchange {
  state: string;
  request_id?: string;
  action?: string;
  name?: string | null;
  received?: number;
  total?: number | null;
  message?: string;
  updated_at?: string;
}

export interface MavlinkParamsResponse {
  drone_id: string;
  status: MavlinkParamExchange;
  params: {
    available?: boolean;
    count?: number;
    updated_at?: string;
    source?: string;
    params?: Record<string, { value: number | string; type: number; index: number }>;
  };
}

export interface VehicleMissionItem {
  seq: number;
  command: number;
  frame: number;
  current: number;
  autocontinue: number;
  param1: number;
  param2: number;
  param3: number;
  param4: number;
  lat: number | null;
  lng: number | null;
  altitude_m: number | null;
}

export interface VehicleMissionResponse {
  drone_id: string;
  status: MavlinkParamExchange;
  result: {
    available?: boolean;
    state?: string;
    request_id?: string;
    total?: number | null;
    received?: number;
    items?: VehicleMissionItem[];
    message?: string;
    updated_at?: string;
  };
}
