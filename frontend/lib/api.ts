import { useAuthStore } from "@/stores/auth";

const API_BASE = process.env.NEXT_PUBLIC_API_URL ?? "http://localhost:8010/api/v1";

export class ApiError extends Error {
  status: number;
  constructor(message: string, status: number) {
    super(message);
    this.status = status;
  }
}

let refreshInFlight: Promise<boolean> | null = null;

/** Rotate the session once (single-flight) and store the new token pair. */
async function refreshSession(): Promise<boolean> {
  const { refreshToken } = useAuthStore.getState();
  if (!refreshToken) return false;
  if (!refreshInFlight) {
    refreshInFlight = (async () => {
      try {
        const res = await request<{ access_token: string; refresh_token: string }>(
          "/auth/refresh",
          { method: "POST", body: JSON.stringify({ refresh_token: refreshToken }) },
          true,
        );
        useAuthStore.getState().setTokens(res.access_token, res.refresh_token);
        return true;
      } catch {
        return false;
      } finally {
        refreshInFlight = null;
      }
    })();
  }
  return refreshInFlight;
}

async function request<T>(path: string, init: RequestInit = {}, retried = false): Promise<T> {
  const token = useAuthStore.getState().accessToken;
  const res = await fetch(`${API_BASE}${path}`, {
    ...init,
    headers: {
      "Content-Type": "application/json",
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
      ...(init.headers ?? {}),
    },
  });
  // Expired access token: rotate the session once, then retry.
  if (res.status === 401 && !retried && !path.startsWith("/auth/")) {
    if (await refreshSession()) return request<T>(path, init, true);
    useAuthStore.getState().clear();
  }
  const text = await res.text();
  let json: { data?: T; error?: { message?: string } } = {};
  try {
    json = JSON.parse(text);
  } catch {
    /* non-JSON */
  }
  if (!res.ok) {
    throw new ApiError(json.error?.message ?? `Request failed (${res.status})`, res.status);
  }
  return (json.data ?? json) as T;
}

const qs = (params: Record<string, string | number | undefined>) => {
  const sp = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== "") sp.set(k, String(v));
  const s = sp.toString();
  return s ? `?${s}` : "";
};

export const api = {
  // auth
  login: (email: string, password: string) =>
    request<{ access_token: string; refresh_token: string; user: { id: string; email: string; role: string; organization_id: string } }>(
      "/auth/login",
      { method: "POST", body: JSON.stringify({ email, password }) },
    ),
  register: (body: Record<string, unknown>) => request("/auth/register", { method: "POST", body: JSON.stringify(body) }),
  refresh: (refresh_token: string) =>
    request<{ access_token: string; refresh_token: string }>("/auth/refresh", { method: "POST", body: JSON.stringify({ refresh_token }) }),
  logout: (refresh_token: string) => request("/auth/logout", { method: "POST", body: JSON.stringify({ refresh_token }) }),
  logoutAll: () => request("/auth/logout-all", { method: "POST" }),
  wsTicket: () => request<{ ticket: string; expires_in: number }>("/ws/ticket", { method: "POST" }),
  me: () => request<{ id: string; email: string; full_name: string; role: string; organization_id: string | null }>("/auth/me"),
  users: () => request<Record<string, unknown>[]>("/users"),
  patchUser: (id: string, body: Record<string, unknown>) =>
    request(`/users/${id}`, { method: "PATCH", body: JSON.stringify(body) }),
  organizations: () => request<Record<string, unknown>[]>("/organizations"),
  createOrganization: (body: Record<string, unknown>) =>
    request("/organizations", { method: "POST", body: JSON.stringify(body) }),
  teams: () => request<Record<string, unknown>[]>("/teams"),
  roles: () => request<Record<string, unknown>[]>("/roles"),

  // fleet
  drones: (params: Record<string, string | number | undefined> = {}) => request<import("./types").Paged<import("./types").Drone>>(`/drones${qs(params)}`),
  drone: (id: string) => request<import("./types").Drone>(`/drones/${id}`),
  createDrone: (body: Record<string, unknown>) => request("/drones", { method: "POST", body: JSON.stringify(body) }),
  patchDrone: (id: string, body: Record<string, unknown>) =>
    request(`/drones/${id}`, { method: "PATCH", body: JSON.stringify(body) }),
  archiveDrone: (id: string) => fetch(`${API_BASE}/drones/${id}`, { method: "DELETE", headers: { Authorization: `Bearer ${useAuthStore.getState().accessToken}` } }),
  droneHealth: (id: string) => request<Record<string, unknown>>(`/drones/${id}/health`),
  droneHistory: (id: string) => request<Record<string, unknown>>(`/drones/${id}/history`),
  droneHardware: (id: string) => request<Record<string, unknown>[]>(`/drones/${id}/hardware`),
  upsertDroneHardware: (id: string, body: Record<string, unknown>) =>
    request(`/drones/${id}/hardware`, { method: "POST", body: JSON.stringify(body) }),
  dronePixhawk: (id: string) => request<import("./types").PixhawkSummary>(`/drones/${id}/pixhawk`),

  // telemetry & tracking
  telemetryLatest: (id: string) => request<Record<string, unknown>>(`/drones/${id}/telemetry/latest`),
  telemetryHistory: (id: string, params: Record<string, string | number | undefined> = {}) =>
    request<import("./types").TelemetrySample[]>(`/drones/${id}/telemetry/history${qs(params)}`),
  telemetryIngest: (id: string, body: Record<string, unknown>) =>
    request(`/drones/${id}/telemetry`, { method: "POST", body: JSON.stringify(body) }),
  mavlinkStatus: (id: string) => request<Record<string, unknown>>(`/drones/${id}/mavlink/status`),
  mavlinkParams: (id: string) => request<import("./types").MavlinkParamsResponse>(`/drones/${id}/mavlink/params`),
  requestMavlinkParams: (id: string, body: Record<string, unknown>) =>
    request<Record<string, unknown>>(`/drones/${id}/mavlink/params`, { method: "POST", body: JSON.stringify(body) }),
  vehicleMissionDownload: (id: string) => request<import("./types").VehicleMissionResponse>(`/drones/${id}/mavlink/mission-download`),
  downloadVehicleMission: (id: string) => request<Record<string, unknown>>(`/drones/${id}/mavlink/mission-download`, { method: "POST" }),
  positions: (id: string, limit = 500) => request<Record<string, unknown>[]>(`/drones/${id}/positions?limit=${limit}`),
  sensors: (id: string) => request<Record<string, unknown>>(`/drones/${id}/sensors`),
  trackingFleet: () => request<import("./types").TrackingDrone[]>("/tracking/fleet"),
  geofences: () => request<Record<string, unknown>[]>("/geofences"),

  // missions & commands
  missions: (params: Record<string, string | number | undefined> = {}) => request<import("./types").Paged<import("./types").Mission>>(`/missions${qs(params)}`),
  mission: (id: string) => request<import("./types").Mission>(`/missions/${id}`),
  createMission: (body: Record<string, unknown>) => request("/missions", { method: "POST", body: JSON.stringify(body) }),
  patchMission: (id: string, body: Record<string, unknown>) =>
    request(`/missions/${id}`, { method: "PATCH", body: JSON.stringify(body) }),
  duplicateMission: (id: string) => request(`/missions/${id}/duplicate`, { method: "POST" }),
  validateMission: (id: string) => request<{ result: Record<string, unknown> }>(`/missions/${id}/validate`, { method: "POST" }),
  submitMission: (id: string) => request(`/missions/${id}/submit`, { method: "POST" }),
  approveMission: (id: string, decision: string) =>
    request(`/missions/${id}/approve`, { method: "POST", body: JSON.stringify({ decision }) }),
  executeMission: (id: string) => request(`/missions/${id}/execute`, { method: "POST" }),
  pauseMission: (id: string) => request(`/missions/${id}/pause`, { method: "POST" }),
  cancelMission: (id: string) => request(`/missions/${id}/cancel`, { method: "POST" }),
  completeMission: (id: string) => request(`/missions/${id}/complete`, { method: "POST" }),
  uploadMission: (id: string) => request<Record<string, unknown>>(`/missions/${id}/upload`, { method: "POST" }),
  missionUploadStatus: (id: string) => request<Record<string, unknown>>(`/missions/${id}/upload`),
  createCommand: (droneId: string, body: Record<string, unknown>) =>
    request(`/drones/${droneId}/commands`, { method: "POST", body: JSON.stringify(body) }),
  commands: (droneId: string) => request<import("./types").FlightCommand[]>(`/drones/${droneId}/commands`),
  command: (id: string) => request<import("./types").FlightCommand>(`/commands/${id}`),
  cancelCommand: (id: string) => request(`/commands/${id}/cancel`, { method: "POST" }),

  // ops
  dashboard: () => request<import("./types").DashboardData>("/analytics/dashboard"),
  alerts: (params: Record<string, string | number | undefined> = {}) => request<import("./types").Paged<import("./types").Alert>>(`/alerts${qs(params)}`),
  ackAlert: (id: string) => request(`/alerts/${id}/acknowledge`, { method: "POST" }),
  resolveAlert: (id: string) => request(`/alerts/${id}/resolve`, { method: "POST" }),
  notifications: () => request<Record<string, unknown>[]>("/notifications"),
  maintenance: (params: Record<string, string | number | undefined> = {}) =>
    request<{ items: Record<string, unknown>[]; total: number; schedules: Record<string, unknown>[]; batteries: Record<string, unknown>[] }>(`/maintenance${qs(params)}`),
  createMaintenance: (body: Record<string, unknown>) => request("/maintenance", { method: "POST", body: JSON.stringify(body) }),
  media: (params: Record<string, string | number | undefined> = {}) => request<import("./types").Paged<Record<string, unknown>>>(`/media${qs(params)}`),
  uploadMedia: (body: Record<string, unknown>) => request("/media/upload", { method: "POST", body: JSON.stringify(body) }).catch(() => request("/media", { method: "POST", body: JSON.stringify(body) })),
  deleteMedia: (id: string) => fetch(`${API_BASE}/media/${id}`, { method: "DELETE", headers: { Authorization: `Bearer ${useAuthStore.getState().accessToken}` } }),
  mediaDownloadUrl: (id: string) => `${API_BASE}/media/${id}/download`,
  integrations: () => request<Record<string, unknown>[]>("/integrations"),
  createIntegration: (body: Record<string, unknown>) => request("/integrations", { method: "POST", body: JSON.stringify(body) }),
  testIntegration: (id: string) => request<Record<string, unknown>>(`/integrations/${id}/test`, { method: "POST" }),
  patchIntegration: (id: string, body: Record<string, unknown>) =>
    request(`/integrations/${id}`, { method: "PATCH", body: JSON.stringify(body) }),
  auditLogs: (params: Record<string, string | number | undefined> = {}) => request<import("./types").Paged<Record<string, unknown>>>(`/audit-logs${qs(params)}`),
  apiKeys: () => request<Record<string, unknown>[]>("/api-keys"),
  createApiKey: (name: string) => request<Record<string, unknown>>("/api-keys", { method: "POST", body: JSON.stringify({ name }) }),
  datasets: () => request<Record<string, unknown>>("/data/datasets"),
  exportUrl: () => `${API_BASE}/analytics/export.csv`,
};

export const WS_URL = process.env.NEXT_PUBLIC_WS_URL ?? "ws://localhost:8013/ws/fleet";
export const API_BASE_URL = API_BASE;
