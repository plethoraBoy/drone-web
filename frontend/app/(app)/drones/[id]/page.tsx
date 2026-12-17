"use client";

import { use, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import Link from "next/link";
import {
  ArrowLeft, BatteryFull, Gauge, HeartPulse, Cpu, Plane, ChevronRight, Clock, Camera, MapPin, Navigation, Activity, Satellite, Plus, Video, Move3d, Cog,
} from "lucide-react";
import { api } from "@/lib/api";
import { Panel, StatusBadge, SimBadge, BatteryBar, Loading, ErrorState, Empty, fmtAge, fmtDate, num, Field, inputCls, PrimaryBtn, GhostBtn } from "@/components/ui";
import FleetMap from "@/components/FleetMap";
import { LineChart, Spark } from "@/components/Charts";
import { DroneGlyph } from "@/components/Airframe";
import { CommandPanel } from "@/components/CommandPanel";
import type { SmartBatterySample } from "@/lib/types";

const TABS = ["Overview", "Hardware", "Live Telemetry", "GPS & Tracking", "Flight History", "Missions", "Battery", "Sensors", "Media", "Maintenance", "Logs", "Configuration"] as const;

const tn = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const utcTime = (iso?: string | null, withSeconds = true) =>
  iso ? new Date(iso).toLocaleTimeString("en-GB", { timeZone: "UTC", hour12: false, hour: "2-digit", minute: "2-digit", ...(withSeconds ? { second: "2-digit" } : {}) }) : "—";
function pctOrDash(v: number | null): string {
  return v === null || v === undefined ? "—" : `${v.toFixed(0)}%`;
}
function fmtHMS(s: number | null): string {
  if (s === null) return "—";
  const t = Math.max(0, Math.round(s));
  return `${String(Math.floor(t / 3600)).padStart(2, "0")}:${String(Math.floor((t % 3600) / 60)).padStart(2, "0")}:${String(t % 60).padStart(2, "0")}`;
}
function statusTone(status: string): "mint" | "orange" | "amber" | "red" | "gray" {
  if (status === "IN_FLIGHT") return "orange";
  if (status === "ONLINE") return "mint";
  if (status === "MAINTENANCE" || status === "WARNING") return "amber";
  if (status === "CRITICAL") return "red";
  return "gray";
}

function SignalBars({ tone }: { tone: "mint" | "amber" | "red" | "gray" }) {
  const color = tone === "mint" ? "var(--mint)" : tone === "amber" ? "var(--amber)" : tone === "red" ? "var(--red)" : "var(--text-3)";
  return (
    <span className="flex h-3.5 items-end gap-[2px]" aria-hidden>
      {[4, 6, 8, 10].map((h, i) => (
        <span key={i} className="w-[3px] rounded-[1px]" style={{ height: h, background: color, opacity: tone === "gray" ? 0.5 : i === 0 && tone === "red" ? 0.35 : 1 }} />
      ))}
    </span>
  );
}

export default function DroneDetailPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = use(params);
  const [tab, setTab] = useState<(typeof TABS)[number]>("Overview");

  const droneQ = useQuery({ queryKey: ["drone", id], queryFn: () => api.drone(id), refetchInterval: 8000 });
  const latestQ = useQuery({ queryKey: ["telemetry-latest", id], queryFn: () => api.telemetryLatest(id), refetchInterval: 4000, enabled: tab === "Live Telemetry" || tab === "Overview" });
  const historyQ = useQuery({ queryKey: ["telemetry-history", id], queryFn: () => api.telemetryHistory(id, { limit: 300 }), refetchInterval: tab === "Overview" ? 6000 : false, enabled: ["Overview", "Live Telemetry", "Battery", "GPS & Tracking"].includes(tab) });
  const healthQ = useQuery({ queryKey: ["drone-health", id], queryFn: () => api.droneHealth(id), enabled: tab === "Overview" });
  const positionsQ = useQuery({ queryKey: ["positions", id], queryFn: () => api.positions(id, 800), enabled: tab === "GPS & Tracking" });
  const sensorsQ = useQuery({ queryKey: ["sensors", id], queryFn: () => api.sensors(id), enabled: tab === "Sensors" });
  const flightHistQ = useQuery({ queryKey: ["drone-history", id], queryFn: () => api.droneHistory(id), enabled: tab === "Flight History" || tab === "Logs" });
  const missionsQ = useQuery({ queryKey: ["missions-for-drone", id], queryFn: () => api.missions({ page_size: 50 }), enabled: tab === "Missions" || tab === "Overview" });
  const mediaQ = useQuery({ queryKey: ["media-drone", id], queryFn: () => api.media({ drone_id: id, page_size: 50 }), enabled: tab === "Media" });
  const maintQ = useQuery({ queryKey: ["maintenance"], queryFn: () => api.maintenance({ page_size: 50 }), enabled: tab === "Maintenance" });
  const hardwareQ = useQuery({ queryKey: ["hardware", id], queryFn: () => api.droneHardware(id), enabled: tab === "Hardware" });
  const pixhawkQ = useQuery({ queryKey: ["pixhawk", id], queryFn: () => api.dronePixhawk(id), enabled: ["Hardware", "Overview", "Battery"].includes(tab) });
  const qc = useQueryClient();
  const [devForm, setDevForm] = useState({ kind: "camera", name: "", component_id: "", bus_port: "", hot_swap: false });
  const declareDevice = useMutation({
    mutationFn: async () => {
      const body = {
        kind: devForm.kind,
        name: devForm.name,
        details: {
          component_id: devForm.component_id ? Number(devForm.component_id) : undefined,
          bus_port: devForm.bus_port,
          hot_swap: devForm.hot_swap,
        },
      };
      await api.upsertDroneHardware(id, body);
      // Enable the matching payload capability on the drone profile.
      const capKey = devForm.kind === "camera" ? "camera_control" : devForm.kind === "gimbal" ? "gimbal_control" : "actuator_control";
      const cur = (droneQ.data?.capabilities ?? {}) as Record<string, boolean>;
      if (!cur[capKey]) await api.patchDrone(id, { capabilities: { ...cur, [capKey]: true } });
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["hardware", id] });
      qc.invalidateQueries({ queryKey: ["pixhawk", id] });
      qc.invalidateQueries({ queryKey: ["drone", id] });
      setDevForm({ kind: "camera", name: "", component_id: "", bus_port: "", hot_swap: false });
    },
  });

  const paramsQ = useQuery({
    queryKey: ["mav-params", id],
    queryFn: () => api.mavlinkParams(id),
    enabled: tab === "Configuration",
    refetchInterval: (q) => {
      const s = q.state.data?.status?.state ?? "";
      return ["QUEUED", "REQUESTED", "COLLECTING", "SENT"].includes(s) ? 2500 : false;
    },
  });
  const vehMissionQ = useQuery({
    queryKey: ["veh-mission", id],
    queryFn: () => api.vehicleMissionDownload(id),
    enabled: tab === "Missions",
    refetchInterval: (q) => {
      const s = q.state.data?.status?.state ?? "";
      return ["QUEUED", "DOWNLOADING"].includes(s) ? 2000 : false;
    },
  });
  const [paramFilter, setParamFilter] = useState("");
  const [paramSet, setParamSet] = useState({ name: "", value: "", type: "6" });
  const requestParams = useMutation({
    mutationFn: () => api.requestMavlinkParams(id, { action: "list" }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["mav-params", id] }),
  });
  const setParam = useMutation({
    mutationFn: () => api.requestMavlinkParams(id, { action: "set", name: paramSet.name, value: Number(paramSet.value), param_type: Number(paramSet.type) }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["mav-params", id] }),
  });
  const downloadVeh = useMutation({
    mutationFn: () => api.downloadVehicleMission(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["veh-mission", id] }),
  });

  const myMissions = (missionsQ.data?.items ?? []).filter((m) => m.drone_id === id);
  const activeMission = myMissions.find((m) => m.status === "RUNNING" || m.status === "IN_PROGRESS" || m.status === "APPROVED") ?? myMissions[0];
  const missionDetailQ = useQuery({
    queryKey: ["mission-detail", activeMission?.id],
    queryFn: () => api.mission(activeMission!.id),
    enabled: tab === "Overview" && !!activeMission,
  });

  if (droneQ.isLoading) return <Loading label="Loading drone profile…" />;
  if (droneQ.error) return <ErrorState error={droneQ.error} onRetry={() => droneQ.refetch()} />;
  const d = droneQ.data!;
  const latest = (latestQ.data ?? {}) as Record<string, unknown>;
  const hasTelemetry = Boolean(latest.event_time);
  const hist = [...(historyQ.data ?? [])].reverse();
  const route = (positionsQ.data ?? []).map((p) => ({ lat: p.lat as number, lng: p.lng as number })).filter((p) => p.lat !== undefined);
  const tracking = d.last_lat !== null ? [{
    id: d.id, drone_code: d.drone_code, name: d.name, status: d.status, health_status: d.health_status,
    flight_mode: d.flight_mode, integration_type: d.integration_type, lat: d.last_lat, lng: d.last_lng,
    altitude: null, battery_pct: d.battery_pct, signal_strength: d.signal_strength, last_seen_at: d.last_seen_at,
    home_lat: d.home_lat, home_lng: d.home_lng,
  }] : [];

  /* real values for the Selected Drone card + Mission Feed */
  const battery = tn(latest.battery_pct) ?? tn(d.battery_pct);
  const signal = tn(latest.signal_strength) ?? tn(d.signal_strength);
  const altitude = tn(latest.altitude);
  const speed = tn(latest.ground_speed);
  const flightSecs = tn(latest.flight_duration_secs);
  const satellites = tn(latest.satellites);
  const gpsFix = tn(latest.gps_fix);
  const stTone = statusTone(d.status);
  const sigTone: "mint" | "amber" | "red" | "gray" = signal === null ? "gray" : signal >= 70 ? "mint" : signal >= 40 ? "amber" : "red";
  const sigLabel = sigTone === "mint" ? "STRONG" : sigTone === "amber" ? "FAIR" : sigTone === "red" ? "WEAK" : "NO SIGNAL";
  const lastContact = latest.event_time ? `${utcTime(latest.event_time as string)} UTC` : d.last_seen_at ? `${utcTime(d.last_seen_at)} UTC` : "—";
  const ageSecs = d.last_seen_at ? (Date.now() - new Date(d.last_seen_at).getTime()) / 1000 : null;
  const linkLabel = !hasTelemetry || ageSecs === null ? "NO DATA" : ageSecs <= 20 ? "CONNECTED" : ageSecs <= 120 ? "DELAYED" : "STALE";
  const linkTone: "mint" | "amber" | "red" | "gray" = linkLabel === "CONNECTED" ? "mint" : linkLabel === "DELAYED" ? "amber" : linkLabel === "STALE" ? "red" : "gray";
  const coord = d.last_lat !== null && d.last_lng !== null
    ? `${Math.abs(d.last_lat).toFixed(6)}° ${d.last_lat >= 0 ? "N" : "S"}, ${Math.abs(d.last_lng).toFixed(6)}° ${d.last_lng >= 0 ? "E" : "W"}`
    : "—";
  const waypoints = missionDetailQ.data?.waypoints ?? [];
  const wpAlts = waypoints.map((w) => w.altitude_m);
  const smartBatt = (((latest.raw as Record<string, unknown> | undefined)?.smart_battery) ?? null) as SmartBatterySample | null;
  const autopilotVersion = (latest.raw as Record<string, unknown> | undefined)?.autopilot_version as Record<string, unknown> | undefined;
  const pxProfile = pixhawkQ.data?.profile;
  const apProfile = ((d.hardware?.ardupilot ?? null) as { vehicle?: string; frame?: string; board_version?: number; autopilot_uid?: string } | null);

  const kv = (label: string, value: React.ReactNode) => (
    <div className="gcard-flat px-3 py-2.5">
      <p className="micro !text-[9px]">{label}</p>
      <p className="mt-1 text-[13px] t1">{value ?? "—"}</p>
    </div>
  );

  return (
    <div className="space-y-4">
      {/* Header */}
      <div className="flex flex-wrap items-center gap-3">
        <Link href="/fleet" className="inline-flex items-center gap-1.5 text-xs uppercase tracking-[0.12em] t3 hover:t1">
          <ArrowLeft className="h-3.5 w-3.5" /> Fleet
        </Link>
        <span className="t3">/</span>
        <div className="flex items-center gap-2">
          <h1 className="flex items-center gap-2 text-[15px] font-medium tracking-wide t1">
            {d.name} {d.integration_type === "SIMULATION" && <SimBadge />}
          </h1>
          <span className="micro hidden sm:inline">{d.drone_code} · {d.manufacturer} {d.model}</span>
        </div>
        <div className="ml-auto flex items-center gap-2">
          <StatusBadge status={d.status} />
          <StatusBadge status={d.health_status} />
          <span className="hidden text-[11px] t3 sm:inline">Last seen {fmtAge(d.last_seen_at)}</span>
        </div>
      </div>

      {/* Tabs */}
      <div className="no-scrollbar flex gap-1 overflow-x-auto rounded-[12px] border p-1 backdrop-blur-md" style={{ borderColor: "var(--line)", background: "color-mix(in srgb, var(--panel-solid) 60%, transparent)" }}>
        {TABS.map((t) => (
          <button
            key={t}
            onClick={() => setTab(t)}
            className="whitespace-nowrap rounded-[8px] px-3 py-1.5 text-[11px] font-medium uppercase tracking-[0.08em] transition"
            style={tab === t
              ? { background: "linear-gradient(180deg,#ff9a3d 0%,#e85f05 100%)", color: "#fff", boxShadow: "0 4px 14px -4px rgba(255,125,31,0.55)" }
              : { color: "var(--text-2)" }}
          >
            {t}
          </button>
        ))}
      </div>

      {/* ══════════ Overview: Selected Drone card + live map + Mission Feed ══════════ */}
      {tab === "Overview" && (
        <div className="space-y-4">
          <div className="grid gap-4 xl:grid-cols-[320px_minmax(0,1fr)_340px]">
            {/* Left column */}
            <div className="space-y-3">
              <section className="gcard p-5">
                <div className="flex items-center justify-between">
                  <span className="micro flex items-center gap-1.5"><Plane className="h-3.5 w-3.5" /> Selected Drone</span>
                  <Link href="/fleet" aria-label="Back to fleet" className="flex h-7 w-7 items-center justify-center rounded-lg border t2" style={{ borderColor: "var(--line-strong)" }}>
                    <ChevronRight className="h-3.5 w-3.5" />
                  </Link>
                </div>
                <div className="mt-3 flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <p className="truncate text-[26px] font-medium leading-none tracking-tight t1">{d.drone_code}</p>
                    <p className="mt-2 truncate text-[12px] t2">{d.name} · {d.category.replaceAll("-", " ")}</p>
                  </div>
                  <span className={`pill pill-${stTone} shrink-0`}>
                    <span className="pill-dot" style={{ background: "currentColor" }} />
                    {d.status.replaceAll("_", " ")}
                  </span>
                </div>
                <div className="relative -mx-2 my-1 h-[168px]">
                  <DroneGlyph className={`mx-auto h-full w-full ${d.status === "IN_FLIGHT" ? "drone-float" : ""}`} />
                </div>
                <div className="flex items-end justify-between border-t pt-3" style={{ borderColor: "var(--line)" }}>
                  <div>
                    <p className="micro">Last Contact</p>
                    <p className="mt-1 text-[15px] font-medium t1">{lastContact}</p>
                  </div>
                  <div className="text-right">
                    <p className="mb-1 flex items-center justify-end gap-1.5 text-[10px] font-semibold uppercase tracking-[0.1em]" style={{ color: sigTone === "mint" ? "var(--mint)" : sigTone === "amber" ? "var(--amber)" : sigTone === "red" ? "var(--red)" : "var(--text-3)" }}>
                      <SignalBars tone={sigTone} /> {sigLabel}
                    </p>
                    <p className="text-[10px] t3">{signal !== null ? `${signal.toFixed(0)}% signal` : "no signal data"}</p>
                  </div>
                </div>
              </section>

              {/* Spec rows */}
              <div className="space-y-2">
                <div className="gcard flex items-center justify-between gap-3 !rounded-[14px] px-4 py-3">
                  <span className="micro flex items-center gap-2"><MapPin className="h-3.5 w-3.5" /> Coordinates</span>
                  <span className="text-right text-[12px] font-medium t1">{coord}</span>
                </div>
                <div className="gcard flex items-center justify-between gap-3 !rounded-[14px] px-4 py-3">
                  <span className="micro flex items-center gap-2"><Navigation className="h-3.5 w-3.5" /> Altitude (AGL)</span>
                  <span className="text-[13px] font-medium t1">{altitude !== null ? `${altitude.toFixed(0)} m` : "—"}</span>
                </div>
                <div className="gcard flex items-center justify-between gap-3 !rounded-[14px] px-4 py-3">
                  <span className="micro flex items-center gap-2"><Gauge className="h-3.5 w-3.5" /> Speed</span>
                  <span className="text-[13px] font-medium t1">{speed !== null ? `${(speed * 3.6).toFixed(1)} km/h` : "—"}</span>
                </div>
                <div className="gcard !rounded-[14px] px-4 py-3">
                  <div className="flex items-center justify-between gap-3">
                    <span className="micro flex items-center gap-2"><BatteryFull className="h-3.5 w-3.5" /> Battery</span>
                    <span className="text-[13px] font-medium" style={{ color: "var(--orange)" }}>{battery !== null ? `${battery.toFixed(0)}%` : "—"}</span>
                  </div>
                  <div className="mt-2.5 h-[5px] overflow-hidden rounded-full" style={{ background: "var(--line-strong)" }}>
                    <div className="h-full rounded-full" style={{ width: `${battery !== null ? Math.max(0, Math.min(100, battery)) : 0}%`, background: "linear-gradient(90deg,#ffb15c 0%,#ff7d1f 55%,#e85f05 100%)", boxShadow: "0 0 12px rgba(255,125,31,0.6)" }} />
                  </div>
                </div>
              </div>
            </div>

            {/* Center: live map */}
            <section className="relative min-h-[420px] overflow-hidden rounded-[22px] border shadow-[0_30px_70px_-30px_rgba(0,0,0,0.8)]" style={{ borderColor: "var(--line)", background: "#060a0a" }}>
              {d.last_lat !== null ? (
                <div className="absolute inset-0" style={{ filter: "saturate(0.72) brightness(0.76) contrast(1.06)" }}>
                  <FleetMap drones={tracking} selectedId={d.id} height="100%" baseLayer="satellite" />
                </div>
              ) : (
                <div className="flex h-full min-h-[420px] items-center justify-center p-6">
                  <Empty label="No position has been reported by this drone yet." />
                </div>
              )}
              <div className="pointer-events-none absolute inset-0 bg-[radial-gradient(ellipse_at_center,rgba(4,8,8,0)_28%,rgba(4,8,8,0.72)_100%)]" />
              <div className="pointer-events-none absolute inset-x-0 top-0 h-20 bg-gradient-to-b from-[#050808]/80 to-transparent" />
              <div className="pointer-events-none absolute inset-x-0 bottom-0 h-24 bg-gradient-to-t from-[#050808]/85 to-transparent" />

              <div className="pointer-events-none absolute left-4 top-4 z-10 flex items-center gap-2">
                <span className="pill pill-mint"><span className="pill-dot pulse-dot" style={{ background: "currentColor" }} /> Live Track</span>
                {d.integration_type === "SIMULATION" && <span className="pill pill-orange">SIM</span>}
              </div>
              <div className="pointer-events-none absolute bottom-4 left-4 z-10 flex items-center gap-2 rounded-[10px] border px-3 py-2 backdrop-blur-md" style={{ background: "color-mix(in srgb, #0a0f0f 78%, transparent)", borderColor: "rgba(255,255,255,0.1)" }}>
                <Navigation className="h-3.5 w-3.5" style={{ color: "var(--mint)" }} />
                <span className="text-[10px] font-semibold uppercase tracking-[0.14em]" style={{ color: "#e9eeee" }}>
                  {d.flight_mode ?? d.status.replaceAll("_", " ")} · {coord}
                </span>
              </div>
              <div className="pointer-events-none absolute bottom-4 right-4 z-10 rounded-[10px] border px-3 py-2 text-[10px] uppercase tracking-[0.12em] backdrop-blur-md" style={{ background: "color-mix(in srgb, #0a0f0f 78%, transparent)", borderColor: "rgba(255,255,255,0.1)", color: "#e9eeee" }}>
                {pctOrDash(d.battery_pct)} battery · {d.integration_type.replaceAll("_", " ")}
              </div>
            </section>

            {/* Right: Mission Feed */}
            <section className="gcard flex flex-col p-5">
              <div className="flex items-center justify-between gap-2">
                <span className="micro flex items-center gap-1.5"><Camera className="h-3.5 w-3.5" /> Mission Feed</span>
                {activeMission && (
                  <Link href="/missions" className="micro max-w-[150px] truncate hover:t1" title={activeMission.name}>{activeMission.name}</Link>
                )}
              </div>

              <div className="mt-3 grid grid-cols-2 overflow-hidden rounded-[12px] border" style={{ borderColor: "var(--line)" }}>
                {/* Log entries */}
                <div className="border-b border-r p-3" style={{ borderColor: "var(--line)" }}>
                  <p className="micro !text-[9px]">Log Entries</p>
                  <div className="mt-1 flex items-end justify-between gap-2">
                    <p className="text-[17px] font-medium leading-none t1">{hist.length}</p>
                    <div className="flex h-6 items-end gap-[2px]" aria-hidden>
                      {Array.from({ length: 7 }).map((_, i) => {
                        const start = Math.floor((i * hist.length) / 7);
                        const end = Math.floor(((i + 1) * hist.length) / 7);
                        const count = Math.max(0, end - start);
                        const maxCount = Math.max(1, Math.ceil(hist.length / 7));
                        return <span key={i} className="w-[4px] rounded-[1px]" style={{ height: `${Math.max(8, (count / maxCount) * 100)}%`, background: "linear-gradient(180deg,#c9f7d8,#5fcf8a)", opacity: count ? 1 : 0.2 }} />;
                      })}
                    </div>
                  </div>
                </div>
                {/* Waypoints */}
                <div className="border-b p-3" style={{ borderColor: "var(--line)" }}>
                  <p className="micro !text-[9px]">Waypoints</p>
                  <div className="mt-1 flex items-end justify-between gap-2">
                    <p className="text-[17px] font-medium leading-none t1">{activeMission ? String(waypoints.length).padStart(2, "0") : "—"}</p>
                    <div className="h-6 w-14">
                      {wpAlts.length >= 2 ? <Spark data={wpAlts} color="var(--orange)" height={24} strokeWidth={1.6} /> : null}
                    </div>
                  </div>
                </div>
                {/* Link */}
                <div className="border-r p-3" style={{ borderColor: "var(--line)" }}>
                  <p className="micro !text-[9px]">Telemetry Link</p>
                  <div className="mt-1 flex items-end justify-between gap-2">
                    <p className="text-[12px] font-semibold uppercase tracking-[0.08em]" style={{ color: linkTone === "mint" ? "var(--mint)" : linkTone === "amber" ? "var(--amber)" : linkTone === "red" ? "var(--red)" : "var(--text-3)" }}>{linkLabel}</p>
                    <div className="h-6 w-14">
                      <Spark data={hist.map((h) => h.signal_strength)} color="var(--mint)" height={24} strokeWidth={1.6} />
                    </div>
                  </div>
                </div>
                {/* Satellite */}
                <div className="p-3">
                  <p className="micro !text-[9px]">Satellite Link</p>
                  <div className="mt-1 flex items-end justify-between gap-2">
                    <p className="text-[13px] font-semibold uppercase tracking-[0.06em] t1">{satellites !== null ? `${satellites.toFixed(0)} SAT` : "—"}</p>
                    <div className="h-6 w-14">
                      <Spark data={hist.map((h) => h.satellites)} color="var(--mint)" height={24} strokeWidth={1.6} />
                    </div>
                  </div>
                </div>
              </div>

              <div className="mt-3 flex items-center justify-between gap-2 rounded-[12px] border px-3.5 py-3" style={{ borderColor: "var(--line)", background: "var(--inset)" }}>
                <span className="micro flex items-center gap-1.5"><Clock className="h-3.5 w-3.5" /> Flight Time Elapsed</span>
                <span className="text-[13px] font-medium t1">{fmtHMS(flightSecs)}</span>
              </div>

              <div className="mt-4 flex-1">
                <p className="micro mb-2 flex items-center justify-between">
                  <span>Telemetry Feed</span>
                  <span>{gpsFix !== null ? `GPS FIX ${gpsFix.toFixed(0)}` : "NO GPS DATA"}</span>
                </p>
                {hist.length >= 2 ? (
                  <LineChart data={hist.map((h) => ({ y: h.altitude }))} color="#8ce5a8" unit=" m" height={104} />
                ) : (
                  <div className="gcard-flat flex min-h-[150px] items-center justify-center border-dashed p-4">
                    <p className="text-center text-[11px] t3">{hasTelemetry ? "Collecting history samples…" : "Feed starts once telemetry arrives from this drone."}</p>
                  </div>
                )}
              </div>
            </section>
          </div>

          {/* Supporting panels */}
          <div className="grid gap-4 xl:grid-cols-3">
            <Panel title="Health Summary" icon={<HeartPulse className="h-3.5 w-3.5 text-red-400" />}>
              {healthQ.isLoading ? <Loading /> : healthQ.data ? (
                <div className="space-y-2.5 text-sm">
                  <div className="flex items-center justify-between"><span className="micro">Health</span><StatusBadge status={String(healthQ.data.health_status)} /></div>
                  <div className="flex items-center justify-between"><span className="micro">Maintenance</span><span className="text-[13px] t1">{String(healthQ.data.maintenance_status)}</span></div>
                  <div className="flex items-center justify-between"><span className="micro">Status</span><StatusBadge status={String(healthQ.data.status)} /></div>
                  <div className="flex items-center justify-between"><span className="micro">Last seen</span><span className="text-xs t2">{fmtAge(healthQ.data.last_seen_at as string | null)}</span></div>
                </div>
              ) : <Empty label="Health data unavailable" />}
            </Panel>

            <Panel title="Identity" icon={<Cpu className="h-3.5 w-3.5 text-sky-400" />} className="xl:col-span-1">
              <div className="grid grid-cols-2 gap-2">
                {kv("Serial", d.serial_number)}
                {kv("Firmware", d.firmware_version || "—")}
                {kv("Integration", d.integration_type)}
                {kv("Total Flight Hours", `${d.total_flight_hours.toFixed(1)} h`)}
                {kv("Pixhawk FMU", pxProfile?.autopilot?.standard ? `Pixhawk ${pxProfile.autopilot.standard}` : "—")}
                {kv("ArduPilot vehicle", apProfile?.vehicle || "—")}
                {kv("Smart Battery", pxProfile?.smart_battery?.present ? `${pxProfile.smart_battery.chemistry || "BMU"} ${pxProfile.smart_battery.cells || "?"}S` : "—")}
              </div>
            </Panel>

            <Panel title="Authorized Flight Commands" icon={<Gauge className="h-3.5 w-3.5 text-orange-400" />} className="xl:col-span-1">
              <CommandPanel droneId={d.id} integrationType={d.integration_type} capabilities={d.capabilities} compact />
            </Panel>
          </div>
        </div>
      )}

      {tab === "Hardware" && (
        <div className="space-y-4">
          {pixhawkQ.isLoading ? <Loading /> : (
            <div className="grid gap-4 lg:grid-cols-2 xl:grid-cols-4">
              {(d.integration_type === "ARDUPILOT" || apProfile) && (
                <Panel title="ArduPilot — vehicle & firmware" icon={<Plane className="h-3.5 w-3.5 text-orange-400" />}>
                  <div className="grid grid-cols-2 gap-2">
                    {kv("Vehicle", apProfile?.vehicle || d.category || "—")}
                    {kv("Frame", apProfile?.frame || "—")}
                    {kv("Board version (live)", autopilotVersion?.board_version !== undefined ? String(autopilotVersion.board_version) : "—")}
                    {kv("FMU UID", autopilotVersion?.uid !== undefined ? String(autopilotVersion.uid) : apProfile?.autopilot_uid || "—")}
                    {kv("Flight SW (live)", autopilotVersion?.flight_sw_version !== undefined ? `0x${Number(autopilotVersion.flight_sw_version).toString(16).toUpperCase().padStart(8, "0")}` : "—")}
                    {kv("Integration", d.integration_type)}
                  </div>
                  <p className="mt-2 text-[11px] t3">ArduPilot runs on many boards (incl. Pixhawk-standard FMUs). Mode names follow the vehicle type; numeric custom_mode passthrough is always available.</p>
                </Panel>
              )}
              <Panel title="Autopilot — Flight Management Unit" icon={<Plane className="h-3.5 w-3.5 text-sky-400" />}>
                {pixhawkQ.data?.declared ? (
                  <div className="grid grid-cols-2 gap-2">
                    {kv("Standard", pxProfile?.autopilot?.standard ? `Pixhawk ${pxProfile.autopilot.standard}` : "—")}
                    {kv("Board", pxProfile?.autopilot?.board || "—")}
                    {kv("Connector", pxProfile?.autopilot?.connector || "—")}
                    {kv("Bus", pxProfile?.autopilot?.bus || "—")}
                    {kv("Board version (live)", autopilotVersion?.board_version !== undefined ? String(autopilotVersion.board_version) : "—")}
                    {kv("Firmware", d.firmware_version || "—")}
                  </div>
                ) : <Empty label="No Pixhawk FMU profile declared. Register/edit this drone as PX4 (Pixhawk FMU) to declare its standard." />}
              </Panel>

              <Panel title="Payload Bus — cameras · gimbals · actuators" icon={<Move3d className="h-3.5 w-3.5 text-violet-400" />}>
                {pxProfile && (pxProfile.payload_bus.devices.length || pxProfile.payload_bus.port) ? (
                  <>
                    <div className="grid grid-cols-2 gap-2">
                      {kv("Port", pxProfile.payload_bus.port || "—")}
                      {kv("Protocol", pxProfile.payload_bus.protocol || "—")}
                      {kv("Hot-swap", pxProfile.payload_bus.hot_swap ? "Supported" : "—")}
                      {kv("Devices", String(pxProfile.payload_bus.devices.length))}
                    </div>
                    <ul className="mt-3 space-y-1.5 text-sm">
                      {pxProfile.payload_bus.devices.map((dev, i) => (
                        <li key={i} className="gcard-flat flex items-center gap-2 px-3 py-2">
                          {dev.kind === "camera" ? <Camera className="h-3.5 w-3.5 text-sky-400" /> : dev.kind === "gimbal" ? <Move3d className="h-3.5 w-3.5 text-violet-400" /> : <Cog className="h-3.5 w-3.5 text-amber-400" />}
                          <span className="font-medium capitalize t1">{dev.kind}</span>
                          <span className="truncate t2">{dev.name}</span>
                          <span className="ml-auto text-[11px] t3">{dev.component_id ? `COMP ${dev.component_id}` : ""} {dev.bus_port} {dev.hot_swap ? "· hot-swap" : ""}</span>
                        </li>
                      ))}
                    </ul>
                  </>
                ) : <Empty label="No payload devices declared on this drone's payload bus. Declare one below or in the profile JSON." />}
              </Panel>

              <Panel title="Smart Battery — Battery Management Unit" icon={<BatteryFull className="h-3.5 w-3.5 tm" />}>
                {pxProfile?.smart_battery?.present ? (
                  <div className="grid grid-cols-2 gap-2">
                    {kv("Chemistry", pxProfile.smart_battery.chemistry || "—")}
                    {kv("Cells", pxProfile.smart_battery.cells ? `${pxProfile.smart_battery.cells}S` : "—")}
                    {kv("Capacity", pxProfile.smart_battery.capacity_mah ? `${pxProfile.smart_battery.capacity_mah} mAh` : "—")}
                    {kv("Connector", pxProfile.smart_battery.connector || "—")}
                    {kv("BMU protocol", pxProfile.smart_battery.bmu_protocol || "—")}
                    {kv("Live charge state", smartBatt?.charge_state ?? "—")}
                  </div>
                ) : <Empty label="No smart battery (BMU) declared for this drone." />}
              </Panel>
            </div>
          )}

          <Panel title="Declare payload / hardware component" icon={<Plus className="h-3.5 w-3.5 text-emerald-400" />}>
            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-5">
              <Field label="Kind">
                <select className={inputCls()} value={devForm.kind} onChange={(e) => setDevForm({ ...devForm, kind: e.target.value })}>
                  {["camera", "gimbal", "actuator", "gripper", "battery", "bmu", "fmu", "gps", "sensor"].map((k) => <option key={k} value={k}>{k}</option>)}
                </select>
              </Field>
              <Field label="Name"><input className={inputCls()} value={devForm.name} onChange={(e) => setDevForm({ ...devForm, name: e.target.value })} placeholder="e.g. Survey Cam" /></Field>
              <Field label="Component ID (1–250)"><input className={inputCls()} type="number" min={1} max={250} value={devForm.component_id} onChange={(e) => setDevForm({ ...devForm, component_id: e.target.value })} placeholder="100" /></Field>
              <Field label="Bus port"><input className={inputCls()} value={devForm.bus_port} onChange={(e) => setDevForm({ ...devForm, bus_port: e.target.value })} placeholder="PAY1" /></Field>
              <label className="flex items-end gap-2 pb-2 text-sm t2">
                <input type="checkbox" checked={devForm.hot_swap} onChange={(e) => setDevForm({ ...devForm, hot_swap: e.target.checked })} /> Hot-swap
              </label>
            </div>
            {declareDevice.isError && <p className="mt-2 text-xs text-red-300">{(declareDevice.error as Error).message}</p>}
            <div className="mt-3 flex items-center gap-2">
              <PrimaryBtn disabled={!devForm.name || declareDevice.isPending} onClick={() => declareDevice.mutate()}>
                <Plus className="h-3.5 w-3.5" /> {declareDevice.isPending ? "Saving…" : "Declare component"}
              </PrimaryBtn>
              <span className="text-[11px] t3">Camera/gimbal/actuator declarations enable the matching payload controls.</span>
            </div>
          </Panel>

          <Panel title="Hardware Profile (declared for this drone only)" icon={<Cpu className="h-3.5 w-3.5 text-sky-400" />}>
            {hardwareQ.isLoading ? <Loading /> : (
              <>
                <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
                  {Object.entries(d.hardware).map(([k, v]) => kv(k.replaceAll("_", " "), Array.isArray(v) ? v.join(", ") : typeof v === "object" ? JSON.stringify(v) : String(v)))}
                  {!Object.keys(d.hardware).length && <Empty label="No hardware details registered for this drone." />}
                </div>
                {hardwareQ.data && hardwareQ.data.length > 0 && (
                  <div className="mt-4">
                    <h4 className="micro mb-2">Component records</h4>
                    <ul className="space-y-1.5 text-sm">
                      {hardwareQ.data.map((h, i) => (
                        <li key={i} className="gcard-flat px-3 py-2">
                          <span className="font-medium capitalize t1">{String(h.kind).replaceAll("_", " ")}</span> — <span className="t2">{String(h.name)}</span>
                          <span className="ml-2 text-xs t3">{JSON.stringify(h.details)}</span>
                        </li>
                      ))}
                    </ul>
                  </div>
                )}
              </>
            )}
          </Panel>
        </div>
      )}

      {tab === "Live Telemetry" && (
        <div className="space-y-4">
          {latestQ.isLoading ? <Loading /> : !hasTelemetry ? (
            <Panel><Empty label="No telemetry received from this drone yet. Connect it via an integration adapter or the simulator." /></Panel>
          ) : (
            <>
              <div className="grid gap-2 sm:grid-cols-3 lg:grid-cols-6">
                {kv("Altitude", `${num(latest.altitude as number | null)} m`)}
                {kv("Ground Speed", `${num(latest.ground_speed as number | null)} m/s`)}
                {kv("Heading", `${num(latest.heading as number | null)}°`)}
                {kv("Battery", `${num(latest.battery_pct as number | null)}%`)}
                {kv("Signal", `${num(latest.signal_strength as number | null)}%`)}
                {kv("Source", `${String(latest.source)} · ${fmtAge(latest.event_time as string)}`)}
              </div>
              <div className="grid gap-4 lg:grid-cols-3">
                <Panel title="Altitude & Speed"><LineChart data={hist.map((h) => ({ y: h.altitude }))} color="var(--sky)" unit=" m" /></Panel>
                <Panel title="Ground Speed"><LineChart data={hist.map((h) => ({ y: h.ground_speed }))} color="var(--orange)" unit=" m/s" /></Panel>
                <Panel title="Signal Strength"><LineChart data={hist.map((h) => ({ y: h.signal_strength }))} color="var(--mint)" unit="%" /></Panel>
              </div>
              <Panel title="Authorised Commands"><CommandPanel droneId={d.id} integrationType={d.integration_type} capabilities={d.capabilities} /></Panel>
            </>
          )}
        </div>
      )}

      {tab === "GPS & Tracking" && (
        <div className="grid gap-4 xl:grid-cols-3">
          <Panel title="Track" className="xl:col-span-2">
            {route.length ? (
              <div className="h-96 overflow-hidden rounded-xl"><FleetMap drones={tracking} selectedId={d.id} route={route} height="384px" /></div>
            ) : <Empty label="No positions recorded yet." />}
          </Panel>
          <Panel title="GPS Quality" icon={<Satellite className="h-3.5 w-3.5 tsky" />}>
            <div className="space-y-3">
              <div><p className="micro mb-1">Satellites</p><LineChart data={hist.map((h) => ({ y: h.satellites }))} color="var(--sky)" unit="" /></div>
              <div><p className="micro mb-1">GPS fix type</p><LineChart data={hist.map((h) => ({ y: h.gps_fix }))} color="#a78bfa" unit="" /></div>
              <div><p className="micro mb-1">Accuracy (m, lower is better)</p><LineChart data={hist.map((h) => ({ y: h.gps_accuracy }))} color="var(--amber)" unit=" m" /></div>
            </div>
          </Panel>
        </div>
      )}

      {tab === "Flight History" && (
        <Panel title="Flight Sessions">
          {flightHistQ.isLoading ? <Loading /> : (
            <div className="overflow-x-auto">
              <table className="w-full text-left text-sm">
                <thead className="border-b text-zinc-500" style={{ borderColor: "var(--line)" }}>
                  <tr>{["Started", "Ended", "Status", "Source"].map((h) => <th key={h} className="micro py-2 pr-4 !font-medium">{h}</th>)}</tr>
                </thead>
                <tbody>
                  {(((flightHistQ.data?.flight_sessions as Record<string, unknown>[]) ?? [])).map((f, i) => (
                    <tr key={i} className="border-b" style={{ borderColor: "var(--line)" }}>
                      <td className="py-2 pr-4 t1">{fmtDate(f.started_at as string)}</td>
                      <td className="py-2 pr-4 t2">{f.ended_at ? fmtDate(f.ended_at as string) : "Open"}</td>
                      <td className="py-2 pr-4"><StatusBadge status={String(f.status)} /></td>
                      <td className="py-2 pr-4">{String(f.source) === "SIMULATION" ? <SimBadge /> : String(f.source)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {!(flightHistQ.data?.flight_sessions as unknown[])?.length && <Empty label="No flight sessions recorded." />}
            </div>
          )}
        </Panel>
      )}

      {tab === "Missions" && (
        <div className="space-y-4">
          <Panel title="Mission stored on vehicle (download)" icon={<Navigation className="h-3.5 w-3.5 text-sky-400" />}>
            <div className="flex flex-wrap items-center gap-2">
              <PrimaryBtn disabled={downloadVeh.isPending || !["MAVLINK", "PX4", "ARDUPILOT"].includes(d.integration_type)} onClick={() => downloadVeh.mutate()}>
                <Navigation className="h-3.5 w-3.5" /> {downloadVeh.isPending ? "Requesting…" : "Download mission from vehicle"}
              </PrimaryBtn>
              {vehMissionQ.data?.status?.state && vehMissionQ.data.status.state !== "NONE" && (
                <span className="text-xs t2">
                  <span className="font-semibold uppercase tracking-wider t1">{vehMissionQ.data.status.state}</span>
                  {vehMissionQ.data.status.total != null && vehMissionQ.data.status.received != null ? ` · ${vehMissionQ.data.status.received}/${vehMissionQ.data.status.total} items` : ""}
                  {vehMissionQ.data.status.message ? ` · ${vehMissionQ.data.status.message}` : ""}
                </span>
              )}
              {downloadVeh.isError && <span className="text-xs text-red-300">{(downloadVeh.error as Error).message}</span>}
            </div>
            {(vehMissionQ.data?.result?.items?.length ?? 0) > 0 && (
              <div className="mt-3 max-h-72 overflow-y-auto rounded-xl border" style={{ borderColor: "var(--line)" }}>
                <table className="w-full text-left text-xs">
                  <thead className="border-b" style={{ borderColor: "var(--line)", background: "var(--inset)" }}>
                    <tr>{["Seq", "Command", "Lat", "Lng", "Alt (m)"].map((h) => <th key={h} className="micro px-3 py-2 !font-medium">{h}</th>)}</tr>
                  </thead>
                  <tbody>
                    {(vehMissionQ.data!.result.items ?? []).map((it) => (
                      <tr key={it.seq} className="border-b last:border-b-0" style={{ borderColor: "var(--line)" }}>
                        <td className="px-3 py-1.5 tabular-nums t1">{it.seq}</td>
                        <td className="px-3 py-1.5 t2">{it.command === 16 ? "WAYPOINT" : it.command}</td>
                        <td className="px-3 py-1.5 tabular-nums t2">{it.lat !== null ? it.lat.toFixed(5) : "—"}</td>
                        <td className="px-3 py-1.5 tabular-nums t2">{it.lng !== null ? it.lng.toFixed(5) : "—"}</td>
                        <td className="px-3 py-1.5 tabular-nums t2">{it.altitude_m !== null ? it.altitude_m.toFixed(1) : "—"}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
            {!["MAVLINK", "PX4", "ARDUPILOT"].includes(d.integration_type) && (
              <p className="mt-2 text-[11px] t3">Mission download speaks MAVLink — this drone is registered as {d.integration_type}.</p>
            )}
          </Panel>

          <Panel title="Missions for this drone">
            {missionsQ.isLoading ? <Loading /> : (
              <ul className="space-y-2">
                {myMissions.map((m) => (
                  <li key={m.id} className="gcard-flat flex items-center justify-between px-4 py-3">
                    <Link href="/missions" className="text-[13px] font-medium t1 hover:to">{m.name}</Link>
                    <StatusBadge status={m.status} />
                  </li>
                ))}
                {myMissions.length === 0 && <Empty label="No missions assigned to this drone yet." />}
              </ul>
            )}
          </Panel>
        </div>
      )}

      {tab === "Battery" && (
        <div className="space-y-4">
          <div className="grid gap-4 lg:grid-cols-2">
            <Panel title="Battery Percentage" icon={<BatteryFull className="h-3.5 w-3.5 tm" />}><LineChart data={hist.map((h) => ({ y: h.battery_pct }))} color="var(--mint)" unit="%" /></Panel>
            <Panel title="Voltage / Current / Temperature">
              <div className="space-y-3">
                <div><p className="micro mb-1">Voltage (V)</p><LineChart data={hist.map((h) => ({ y: h.battery_voltage }))} color="var(--amber)" unit=" V" /></div>
                <div><p className="micro mb-1">Current (A)</p><LineChart data={hist.map((h) => ({ y: h.battery_current }))} color="var(--red)" unit=" A" /></div>
                <div><p className="micro mb-1">Temperature (°C)</p><LineChart data={hist.map((h) => ({ y: h.battery_temp }))} color="var(--sky)" unit="°C" /></div>
              </div>
            </Panel>
          </div>

          <Panel title="Smart Battery (BMU) — live report" icon={<BatteryFull className="h-3.5 w-3.5 text-amber-400" />}>
            {smartBatt ? (
              <div className="space-y-3">
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-6">
                  {kv("Charge state", smartBatt.charge_state ?? "—")}
                  {kv("Time remaining", smartBatt.time_remaining_s != null ? `${Math.round(smartBatt.time_remaining_s / 60)} min` : "—")}
                  {kv("Cells", smartBatt.cell_count != null ? String(smartBatt.cell_count) : "—")}
                  {kv("Min cell", smartBatt.min_cell_v != null ? `${smartBatt.min_cell_v.toFixed(2)} V` : "—")}
                  {kv("Max cell", smartBatt.max_cell_v != null ? `${smartBatt.max_cell_v.toFixed(2)} V` : "—")}
                  {kv("Avg cell", smartBatt.avg_cell_v != null ? `${smartBatt.avg_cell_v.toFixed(2)} V` : "—")}
                  {kv("Consumed", smartBatt.current_consumed_mah != null ? `${smartBatt.current_consumed_mah} mAh` : "—")}
                  {kv("Energy", smartBatt.energy_consumed != null ? `${smartBatt.energy_consumed} cWh` : "—")}
                  {kv("Function", smartBatt.function === 2 ? "Propulsion" : smartBatt.function === 3 ? "Avionics" : smartBatt.function === 4 ? "Payload" : "—")}
                  {kv("Fault bitmask", smartBatt.fault_bitmask ? <span className="text-red-300">0x{smartBatt.fault_bitmask.toString(16).toUpperCase()}</span> : "0")}
                </div>
                {smartBatt.cells_v && smartBatt.cells_v.length > 0 && (
                  <div>
                    <p className="micro mb-1.5">Cell voltages (V)</p>
                    <div className="flex flex-wrap gap-1.5">
                      {smartBatt.cells_v.map((v, i) => (
                        <span key={i} className={`rounded-md border px-2 py-1 text-[11px] tabular-nums ${v < 3.3 ? "border-red-400/40 bg-red-400/10 text-red-200" : "t2"}`} style={{ borderColor: v < 3.3 ? undefined : "var(--line)", background: v < 3.3 ? undefined : "var(--inset)" }}>
                          S{i + 1} {v.toFixed(2)} V
                        </span>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            ) : (
              <Empty label="No smart-battery (BMU) telemetry reported yet. BATTERY_STATUS cell/charge/fault data appears here when the vehicle reports it." />
            )}
          </Panel>
        </div>
      )}

      {tab === "Sensors" && (
        <Panel title="Sensor & Payload State (latest sample)">
          {sensorsQ.isLoading ? <Loading /> : sensorsQ.data && Object.keys(sensorsQ.data).length ? (
            <pre className="overflow-x-auto rounded-xl p-4 text-xs leading-relaxed t2" style={{ background: "var(--inset-2)" }}>{JSON.stringify(sensorsQ.data, null, 2)}</pre>
          ) : <Empty label="No sensor data reported. Sensors only appear when the drone reports them." />}
        </Panel>
      )}

      {tab === "Media" && (
        <Panel title="Media captured by this drone">
          {mediaQ.isLoading ? <Loading /> : (
            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
              {(mediaQ.data?.items ?? []).map((m) => (
                <div key={m.id as string} className="gcard-flat p-3">
                  <p className="truncate text-sm font-medium t1">{String(m.name)}</p>
                  <p className="micro mt-1">{String(m.kind)} · {String(m.mime_type)}</p>
                  <p className="micro mt-0.5">{fmtDate(m.created_at as string)}</p>
                </div>
              ))}
              {!(mediaQ.data?.items ?? []).length && <Empty label="No media files for this drone yet." />}
            </div>
          )}
        </Panel>
      )}

      {tab === "Maintenance" && (
        <Panel title="Maintenance records">
          {maintQ.isLoading ? <Loading /> : (
            <ul className="space-y-2">
              {((maintQ.data?.items ?? []).filter((m) => m.drone_id === d.id)).map((m) => (
                <li key={m.id as string} className="gcard-flat px-4 py-3">
                  <p className="text-sm font-medium t1">{String(m.title)}</p>
                  <p className="micro mt-1">{String(m.record_type)} · {String(m.performed_at)} · {String(m.status)}</p>
                </li>
              ))}
              {((maintQ.data?.items ?? []).filter((m) => m.drone_id === d.id)).length === 0 && <Empty label="No maintenance records for this drone." />}
            </ul>
          )}
        </Panel>
      )}

      {tab === "Logs" && (
        <Panel title="Status & Event History">
          {flightHistQ.isLoading ? <Loading /> : (
            <ul className="space-y-1.5">
              {(((flightHistQ.data?.status_history as Record<string, unknown>[]) ?? [])).map((h, i) => (
                <li key={i} className="gcard-flat flex items-center gap-3 px-3 py-2 text-sm">
                  <StatusBadge status={String(h.status)} />
                  <span className="t2">{String(h.detail)}</span>
                  <span className="ml-auto text-[11px] t3">{fmtDate(h.created_at as string)}</span>
                </li>
              ))}
              {!(flightHistQ.data?.status_history as unknown[])?.length && <Empty label="No log entries." />}
            </ul>
          )}
        </Panel>
      )}

      {tab === "Configuration" && (
        <div className="space-y-4">
        <Panel title="Capabilities & Configuration">
          <h4 className="micro mb-2">Supported capabilities</h4>
          <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
            {Object.entries(d.capabilities).map(([k, v]) => (
              <div key={k} className="rounded-[10px] border px-3 py-2.5 text-sm" style={v ? { background: "color-mix(in srgb, var(--mint) 10%, transparent)", borderColor: "color-mix(in srgb, var(--mint) 28%, transparent)", color: "var(--mint)" } : { background: "var(--inset)", borderColor: "var(--line)", color: "var(--text-3)" }}>
                {k.replaceAll("_", " ")} — {v ? "Supported" : "Not supported"}
              </div>
            ))}
            {!Object.keys(d.capabilities).length && <Empty label="No capability profile declared." />}
          </div>
          <p className="mt-3 text-[11px] t3">Commands for unsupported capabilities are disabled in the UI and rejected by the backend.</p>
        </Panel>

        <Panel title="PX4 Parameters (FMU, live)" icon={<Cog className="h-3.5 w-3.5 text-amber-400" />}>
          <div className="flex flex-wrap items-center gap-2">
            <PrimaryBtn disabled={requestParams.isPending || !["MAVLINK", "PX4", "ARDUPILOT"].includes(d.integration_type)} onClick={() => requestParams.mutate()}>
              <Cog className="h-3.5 w-3.5" /> {requestParams.isPending ? "Requesting…" : "Request all parameters"}
            </PrimaryBtn>
            {paramsQ.data?.status?.state && paramsQ.data.status.state !== "NONE" && (
              <span className="text-xs t2">
                <span className="font-semibold uppercase tracking-wider t1">{paramsQ.data.status.state}</span>
                {paramsQ.data.status.total != null && paramsQ.data.status.received != null ? ` · ${paramsQ.data.status.received}/${paramsQ.data.status.total}` : paramsQ.data.status.received != null ? ` · ${paramsQ.data.status.received} received` : ""}
                {paramsQ.data.status.message ? ` · ${paramsQ.data.status.message}` : ""}
              </span>
            )}
            {(requestParams.isError || setParam.isError) && (
              <span className="text-xs text-red-300">{(((requestParams.error ?? setParam.error) as Error).message)}</span>
            )}
          </div>

          <div className="mt-3 flex flex-wrap items-end gap-2 rounded-xl border p-3" style={{ borderColor: "var(--line)", background: "var(--inset)" }}>
            <Field label="Set parameter"><input className={inputCls()} value={paramSet.name} onChange={(e) => setParamSet({ ...paramSet, name: e.target.value.toUpperCase() })} placeholder="e.g. MPC_XY_CRUISE_MS" /></Field>
            <Field label="Value"><input className={inputCls()} type="number" value={paramSet.value} onChange={(e) => setParamSet({ ...paramSet, value: e.target.value })} placeholder="12.5" /></Field>
            <Field label="Type">
              <select className={inputCls()} value={paramSet.type} onChange={(e) => setParamSet({ ...paramSet, type: e.target.value })}>
                <option value="9">float (9)</option>
                <option value="6">int32 (6)</option>
                <option value="5">uint32 (5)</option>
                <option value="4">int16 (4)</option>
                <option value="3">uint16 (3)</option>
                <option value="2">int8 (2)</option>
                <option value="1">uint8 (1)</option>
              </select>
            </Field>
            <GhostBtn disabled={!paramSet.name || paramSet.value === "" || setParam.isPending} onClick={() => setParam.mutate()}>
              {setParam.isPending ? "Sending…" : "Set on FMU"}
            </GhostBtn>
            <span className="text-[10px] t3">Writes queue over the bridge; the FMU echoes the new value to confirm.</span>
          </div>

          <div className="mt-3">
            <input className={`${inputCls()} max-w-sm`} value={paramFilter} onChange={(e) => setParamFilter(e.target.value.toUpperCase())} placeholder="Filter parameters (e.g. GF_, BAT_, MPC_)" />
          </div>
          {paramsQ.isLoading ? <Loading /> : (
            (() => {
              const all = Object.entries(paramsQ.data?.params?.params ?? {});
              const filtered = paramFilter ? all.filter(([k]) => k.includes(paramFilter)) : all;
              return filtered.length ? (
                <div className="mt-3 max-h-96 overflow-y-auto rounded-xl border" style={{ borderColor: "var(--line)" }}>
                  <table className="w-full text-left text-xs">
                    <thead className="border-b" style={{ borderColor: "var(--line)", background: "var(--inset)" }}>
                      <tr>{["Parameter", "Value", "Type"].map((h) => <th key={h} className="micro px-3 py-2 !font-medium">{h}</th>)}</tr>
                    </thead>
                    <tbody>
                      {filtered.slice(0, 400).map(([name, v]) => (
                        <tr key={name} className="border-b last:border-b-0 hover:brightness-110" style={{ borderColor: "var(--line)" }}>
                          <td className="px-3 py-1.5 font-mono t1">{name}</td>
                          <td className="px-3 py-1.5 tabular-nums t2">{String(v.value)}</td>
                          <td className="px-3 py-1.5 t3">{v.type === 9 ? "float" : v.type === 6 ? "int32" : v.type === 5 ? "uint32" : v.type === 4 ? "int16" : v.type === 3 ? "uint16" : v.type === 2 ? "int8" : v.type === 1 ? "uint8" : v.type}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                  {filtered.length > 400 && <p className="px-3 py-2 text-[11px] t3">Showing first 400 of {filtered.length} — narrow the filter.</p>}
                </div>
              ) : (
                <div className="mt-3"><Empty label="No parameters collected yet. Request all parameters while the Pixhawk bridge is connected." /></div>
              );
            })()
          )}
          <p className="mt-2 text-[11px] t3">Parameter exchange runs over the MAVLink bridge (PARAM_REQUEST_LIST / PARAM_VALUE / PARAM_SET) and is audited server-side.</p>
        </Panel>
        </div>
      )}
    </div>
  );
}
