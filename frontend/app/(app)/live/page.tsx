"use client";

import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import Link from "next/link";
import {
  Radio, Signal, Navigation, AlertTriangle, Crosshair, Satellite, Timer, Activity, Compass as CompassIcon, Plane, Plug,
} from "lucide-react";
import { api } from "@/lib/api";
import { StatusBadge, SimBadge, Loading, ErrorState, Empty, fmtAge } from "@/components/ui";
import FleetMap from "@/components/FleetMap";
import { CommandPanel } from "@/components/CommandPanel";
import { AttitudeIndicator, CompassRose, Equalizer, VerticalTape } from "@/components/Airframe";
import { Spark } from "@/components/Charts";
import { useAuthStore } from "@/stores/auth";

const n = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);

function tone(status: string): "mint" | "orange" | "amber" | "red" | "gray" {
  if (status === "IN_FLIGHT") return "orange";
  if (status === "ONLINE") return "mint";
  if (status === "MAINTENANCE" || status === "WARNING") return "amber";
  if (status === "CRITICAL") return "red";
  return "gray";
}
const toneColor = (t: string) => (t === "mint" ? "var(--mint)" : t === "orange" ? "var(--orange)" : t === "amber" ? "var(--amber)" : t === "red" ? "var(--red)" : "var(--text-3)");

function Row({ label, value, tone: tn }: { label: string; value: React.ReactNode; tone?: string }) {
  return (
    <div className="flex items-center justify-between gap-2 border-b py-[6px] last:border-b-0" style={{ borderColor: "var(--line)" }}>
      <span className="micro !text-[8.5px] whitespace-nowrap">{label}</span>
      <span className="truncate text-[12px] font-medium tabular-nums t1" style={tn ? { color: toneColor(tn) } : undefined}>{value}</span>
    </div>
  );
}

export default function LiveOpsPage() {
  const selectedId = useAuthStore((s) => s.selectedDroneId);
  const selectDrone = useAuthStore((s) => s.selectDrone);
  const [base, setBase] = useState<"street" | "satellite">("satellite");

  const trackQ = useQuery({ queryKey: ["tracking"], queryFn: () => api.trackingFleet(), refetchInterval: 5000 });
  const drones = trackQ.data ?? [];
  const active = drones.find((d) => d.id === selectedId) ?? drones[0];

  useEffect(() => {
    if (!selectedId && drones.length) selectDrone(drones[0].id);
  }, [drones, selectedId, selectDrone]);

  const latestQ = useQuery({
    queryKey: ["telemetry-latest", active?.id],
    queryFn: () => api.telemetryLatest(active!.id),
    refetchInterval: 3000,
    enabled: !!active,
  });
  const histQ = useQuery({
    queryKey: ["telemetry-history", active?.id, "live"],
    queryFn: () => api.telemetryHistory(active!.id, { limit: 120 }),
    refetchInterval: 4000,
    enabled: !!active,
  });
  const posQ = useQuery({
    queryKey: ["positions", active?.id, "live"],
    queryFn: () => api.positions(active!.id, 400),
    refetchInterval: 6000,
    enabled: !!active,
  });
  const droneQ = useQuery({ queryKey: ["drone", active?.id], queryFn: () => api.drone(active!.id), enabled: !!active });
  const bridgeQ = useQuery({
    queryKey: ["mavlink-status", active?.id],
    queryFn: () => api.mavlinkStatus(active!.id),
    enabled: !!active && active.integration_type !== "SIMULATION",
    refetchInterval: 15000,
  });
  const alertsQ = useQuery({ queryKey: ["alerts", "ACTIVE"], queryFn: () => api.alerts({ status: "ACTIVE", page_size: 20 }), refetchInterval: 15000 });
  const fencesQ = useQuery({ queryKey: ["geofences"], queryFn: () => api.geofences() });

  if (trackQ.isLoading) return <Loading label="Connecting to live operations…" />;
  if (trackQ.error) return <ErrorState error={trackQ.error} onRetry={() => trackQ.refetch()} />;

  const latest = (latestQ.data ?? {}) as Record<string, unknown>;
  const hist = [...(histQ.data ?? [])].reverse(); // ascending
  const lastHist = hist[hist.length - 1];
  const fences = (fencesQ.data ?? []).map((f) => ({ center_lat: f.center_lat as number, center_lng: f.center_lng as number, radius_m: f.radius_m as number, name: f.name as string }));
  const trail = (posQ.data ?? [])
    .map((p) => ({ lat: n(p.lat), lng: n(p.lng) }))
    .filter((p): p is { lat: number; lng: number } => p.lat !== null && p.lng !== null);

  const hasTel = Boolean(latest.event_time);
  const pitch = n(latest.pitch) ?? n(lastHist?.pitch);
  const roll = n(latest.roll) ?? n(lastHist?.roll);
  const heading = n(latest.heading) ?? n(lastHist?.heading);
  const altitude = n(latest.altitude) ?? n(active?.altitude);
  const speedMs = n(latest.ground_speed);
  const vspeed = n(latest.vertical_speed);
  const battery = n(latest.battery_pct) ?? n(active?.battery_pct);
  const signal = n(latest.signal_strength) ?? n(active?.signal_strength);
  const sats = n(latest.satellites);
  const fix = n(latest.gps_fix);
  const voltage = n(latest.battery_voltage);
  const current = n(latest.battery_current);
  const temp = n(latest.battery_temp);
  const mode = (latest.flight_mode as string | undefined) ?? active?.flight_mode ?? null;
  const armed = latest.armed === true ? true : latest.armed === false ? false : null;
  const sigTone = signal === null ? "gray" : signal >= 70 ? "mint" : signal >= 40 ? "amber" : "red";
  const batTone = battery === null ? "gray" : battery >= 30 ? "mint" : battery >= 15 ? "amber" : "red";
  const activeAlerts = (alertsQ.data?.items ?? []).filter((a) => !active || a.drone_id === active.id);
  const pxSummary = bridgeQ.data?.pixhawk as { declared?: boolean; profile?: { autopilot?: { standard?: string; board?: string } } } | undefined;
  const pxLabel = pxSummary?.declared
    ? `Pixhawk ${pxSummary.profile?.autopilot?.standard ?? ""} ${pxSummary.profile?.autopilot?.board ?? ""}`.replace(/\s+/g, " ").trim()
    : null;

  return (
    <div className="space-y-4">
      {/* ── Vehicle strip ── */}
      <section className="gcard flex flex-wrap items-center gap-2 px-3.5 py-2.5">
        <span className="micro mr-1 flex items-center gap-1.5 whitespace-nowrap"><Radio className="h-3.5 w-3.5" /> Vehicles</span>
        {drones.map((d) => {
          const on = active?.id === d.id;
          const t = tone(d.status);
          return (
            <button
              key={d.id}
              onClick={() => selectDrone(d.id)}
              className="flex items-center gap-2 rounded-[7px] border px-2.5 py-1.5 transition hover:brightness-110"
              style={{ borderColor: on ? "color-mix(in srgb, var(--orange) 55%, transparent)" : "var(--line)", background: on ? "color-mix(in srgb, var(--orange) 12%, transparent)" : "var(--inset)" }}
              aria-pressed={on}
            >
              <span className="h-[6px] w-[6px] rounded-full" style={{ background: toneColor(t), boxShadow: `0 0 7px ${toneColor(t)}` }} />
              <span className="text-[11px] font-medium t1">{d.drone_code}</span>
              <span className="text-[9px] tabular-nums t3">{d.battery_pct !== null ? `${d.battery_pct.toFixed(0)}%` : "—"}</span>
            </button>
          );
        })}
        {!drones.length && <span className="text-[11px] t3">No vehicles registered</span>}
        <div className="ml-auto flex items-center gap-2.5">
          <span className="flex items-center gap-1.5">
            <Equalizer active />
            <span className="micro !text-[8px] whitespace-nowrap">Live Feed</span>
          </span>
          <div className="flex items-center gap-1 rounded-[8px] border p-[3px]" style={{ borderColor: "var(--line-strong)", background: "var(--inset)" }} role="group" aria-label="Map base layer">
            {(["street", "satellite"] as const).map((l) => (
              <button key={l} onClick={() => setBase(l)} className="rounded-[5px] px-2 py-1 text-[9px] font-semibold uppercase tracking-[0.1em] transition" style={base === l ? { background: "linear-gradient(180deg,#ff9a3d,#e85f05)", color: "#fff" } : { color: "var(--text-2)" }}>
                {l}
              </button>
            ))}
          </div>
        </div>
      </section>

      <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_370px]">
        {/* ── Map ── */}
        <section className="relative min-h-[520px] overflow-hidden rounded-[18px] border" style={{ borderColor: "var(--line)", background: "#060a0a" }}>
          <div className="absolute inset-0">
            <FleetMap drones={drones} selectedId={active?.id} geofences={fences} route={trail.length > 1 ? trail : undefined} baseLayer={base} onSelect={(id) => selectDrone(id)} height="100%" />
          </div>
          <div className="pointer-events-none absolute inset-x-0 top-0 z-10 h-16 bg-gradient-to-b from-black/45 to-transparent" />
          <div className="pointer-events-none absolute inset-x-0 bottom-0 z-10 h-20 bg-gradient-to-t from-black/55 to-transparent" />

          <div className="pointer-events-none absolute left-3.5 top-3.5 z-10 flex flex-wrap items-center gap-2">
            <span className="pill pill-mint"><span className="pill-dot pulse-dot" style={{ background: "currentColor" }} /> Live Track</span>
            {active?.integration_type === "SIMULATION" && <span className="pill pill-orange">SIM</span>}
            {mode && <span className="pill pill-gray">{mode.replaceAll("_", " ")}</span>}
          </div>

          <div className="pointer-events-none absolute bottom-3.5 left-3.5 z-10 flex flex-wrap items-center gap-2">
            <span className="flex items-center gap-2 rounded-[8px] border px-2.5 py-1.5 text-[10px] font-medium uppercase tracking-[0.1em] backdrop-blur-md" style={{ background: "rgba(8,12,12,0.78)", borderColor: "rgba(255,255,255,0.12)", color: "#e9eeee" }}>
              <Navigation className="h-3 w-3" style={{ color: "var(--mint)" }} />
              {active?.drone_code ?? "NO VEHICLE"} · {altitude !== null ? `${altitude.toFixed(0)} m` : "NO ALT"}
            </span>
            <span className="rounded-[8px] border px-2.5 py-1.5 text-[10px] uppercase tracking-[0.1em] backdrop-blur-md" style={{ background: "rgba(8,12,12,0.78)", borderColor: "rgba(255,255,255,0.12)", color: "#e9eeee" }}>
              {trail.length} track pts
            </span>
          </div>

          {active && active.lat !== null && active.lng !== null && (
            <div className="pointer-events-none absolute bottom-3.5 right-3.5 z-10 rounded-[8px] border px-2.5 py-1.5 text-[10px] tabular-nums backdrop-blur-md" style={{ background: "rgba(8,12,12,0.78)", borderColor: "rgba(255,255,255,0.12)", color: "#e9eeee" }}>
              {Math.abs(active.lat).toFixed(5)}°{active.lat >= 0 ? "N" : "S"} {Math.abs(active.lng).toFixed(5)}°{active.lng >= 0 ? "E" : "W"}
            </div>
          )}
        </section>

        {/* ── HUD ── */}
        <div className="space-y-4">
          <section className="gcard p-4">
            <div className="mb-3 flex items-center justify-between gap-2">
              <span className="micro flex items-center gap-1.5"><Plane className="h-3.5 w-3.5" /> Flight Instruments</span>
              <span className="flex items-center gap-1.5">
                {active?.integration_type === "SIMULATION" && <SimBadge />}
                {active && <StatusBadge status={active.status} />}
              </span>
            </div>

            <div className="flex items-start gap-3">
              <AttitudeIndicator pitch={pitch} roll={roll} size={124} />
              <div className="grid min-w-0 flex-1 grid-cols-3 gap-1.5">
                <VerticalTape label="ALT m" value={altitude} step={10} digits={0} />
                <VerticalTape label="SPD km/h" value={speedMs !== null ? speedMs * 3.6 : null} step={5} digits={0} />
                <VerticalTape label="V/S m/s" value={vspeed} step={1} digits={1} signed />
              </div>
            </div>

            <div className="mt-3 flex items-center gap-3 border-t pt-3" style={{ borderColor: "var(--line)" }}>
              <CompassRose heading={heading} size={64} />
              <div className="min-w-0 flex-1">
                <p className="micro !text-[8px]">Heading</p>
                <p className="text-[20px] leading-tight t1">
                  {heading !== null ? `${heading.toFixed(0)}°` : "—"}
                  <span className="ml-1.5 text-[10px] t3">{heading !== null ? (["N", "NE", "E", "SE", "S", "SW", "W", "NW"][Math.round(heading / 45) % 8]) : ""}</span>
                </p>
                <p className="micro mt-1 flex items-center gap-1 !text-[8px]">
                  <CompassIcon className="h-2.5 w-2.5" /> {active?.name ?? "No vehicle selected"}
                </p>
              </div>
              <div className="shrink-0 text-right">
                <p className="micro !text-[8px]">Armed</p>
                <p className={`text-[13px] font-semibold ${armed ? "tm" : armed === false ? "t2" : "t3"}`}>{armed === true ? "ARMED" : armed === false ? "DISARMED" : "—"}</p>
                <p className="micro mt-1 !text-[8px]">GPS</p>
                <p className="text-[12px] font-medium tabular-nums t1">{sats !== null ? `${sats.toFixed(0)} sat` : "—"}{fix !== null ? ` · ${fix.toFixed(0)}` : ""}</p>
              </div>
            </div>

            <div className="mt-3 grid grid-cols-2 gap-x-4 border-t pt-2" style={{ borderColor: "var(--line)" }}>
              <Row label="Battery" value={battery !== null ? `${battery.toFixed(1)}%` : "—"} tone={batTone} />
              <Row label="Signal" value={signal !== null ? `${signal.toFixed(0)}%` : "—"} tone={sigTone} />
              <Row label="Voltage" value={voltage !== null ? `${voltage.toFixed(1)} V` : "—"} />
              <Row label="Current" value={current !== null ? `${current.toFixed(1)} A` : "—"} />
              <Row label="Batt temp" value={temp !== null ? `${temp.toFixed(1)} °C` : "—"} />
              <Row label="Last sample" value={hasTel ? fmtAge(latest.event_time as string) : "no telemetry"} />
            </div>
            <div className="mt-2 flex items-center justify-between gap-2">
              <span className="micro !text-[8px]">Source</span>
              <span className="flex items-center gap-1.5 text-[10px] uppercase tracking-[0.1em] t2">
                <Activity className="h-3 w-3" /> {String(latest.source ?? active?.integration_type ?? "—")}
              </span>
            </div>
          </section>

          <section className="gcard p-4">
            <div className="mb-2 flex items-center justify-between gap-2">
              <span className="micro flex items-center gap-1.5"><AlertTriangle className="h-3.5 w-3.5" style={{ color: "var(--red)" }} /> Active Alerts</span>
              <Link href="/alerts" className="micro hover:t1">All alerts</Link>
            </div>
            <ul className="space-y-1.5">
              {activeAlerts.slice(0, 4).map((a) => (
                <li key={a.id} className="rounded-[8px] border px-2.5 py-2" style={{ borderColor: "var(--line)", background: "var(--inset)" }}>
                  <div className="flex items-center justify-between gap-2">
                    <span className="truncate text-[11px] font-medium t1">{a.title}</span>
                    <span className="pill pill-amber shrink-0">{a.severity}</span>
                  </div>
                  <span className="micro mt-1 block !text-[8px]">{fmtAge(a.created_at)}</span>
                </li>
              ))}
              {!activeAlerts.length && <li><Empty label="No active alerts for this vehicle." /></li>}
            </ul>
          </section>

          <section className="gcard p-4">
            <div className="mb-2 flex items-center justify-between gap-2">
              <span className="micro flex items-center gap-1.5"><Signal className="h-3.5 w-3.5" /> Link Quality</span>
              <span className="micro !text-[8px]">{hist.length} samples</span>
            </div>
            <Spark data={hist.map((h) => h.signal_strength)} color="var(--mint)" height={40} />
            <div className="mt-2 grid grid-cols-3 gap-2 text-center">
              {[
                { icon: Signal, label: "Signal", v: signal !== null ? `${signal.toFixed(0)}%` : "—" },
                { icon: Timer, label: "Latency", v: n(latest.latency_ms) !== null ? `${n(latest.latency_ms)!.toFixed(0)} ms` : "—" },
                { icon: Satellite, label: "Loss", v: n(latest.packet_loss) !== null ? `${n(latest.packet_loss)!.toFixed(1)}%` : "—" },
              ].map((m) => (
                <div key={m.label} className="rounded-[8px] border px-1.5 py-2" style={{ borderColor: "var(--line)" }}>
                  <m.icon className="mx-auto h-3 w-3 t3" />
                  <p className="micro mt-1 !text-[7.5px]">{m.label}</p>
                  <p className="text-[11px] font-semibold tabular-nums t1">{m.v}</p>
                </div>
              ))}
            </div>
          </section>
        </div>
      </div>

      {/* ── Command surface ── */}
      {active && droneQ.data && (
        <section className="gcard p-4">
          <div className="mb-3 flex items-center justify-between gap-2">
            <span className="micro flex items-center gap-1.5"><Crosshair className="h-3.5 w-3.5" style={{ color: "var(--orange)" }} /> Authorized Flight Control</span>
            <span className="micro !text-[8px]">{active.drone_code} · {active.integration_type}</span>
          </div>
          {active.integration_type !== "SIMULATION" && (
            <div className="mb-3 flex flex-wrap items-center justify-between gap-2 rounded-[8px] border px-2.5 py-2" style={{ borderColor: "var(--line)", background: "var(--inset)" }}>
              <span className="micro flex items-center gap-1.5"><Plug className="h-3 w-3" /> MAVLink Bridge</span>
              <span className="flex items-center gap-2">
                <span className="micro !text-[8px]">{String(bridgeQ.data?.integration_type ?? active.integration_type)}</span>
                {pxLabel && <span className="micro !text-[8px] !text-sky-300">{pxLabel}</span>}
                <span className={`pill ${bridgeQ.data?.bridge_online ? "pill-mint" : "pill-gray"}`}>
                  <span className="pill-dot" style={{ background: "currentColor" }} />
                  {bridgeQ.data?.bridge_online ? "Vehicle Connected" : "Awaiting Vehicle"}
                </span>
              </span>
            </div>
          )}
          <CommandPanel droneId={active.id} integrationType={active.integration_type} capabilities={droneQ.data.capabilities} />
        </section>
      )}
    </div>
  );
}
