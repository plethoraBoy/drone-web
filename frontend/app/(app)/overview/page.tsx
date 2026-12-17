"use client";

import { ReactNode, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import {
  Activity, BatteryCharging, ChevronDown, Crosshair, Gauge, Navigation, Radio, Signal, Timer, Zap,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { api } from "@/lib/api";
import { Loading, ErrorState, Empty, SimBadge } from "@/components/ui";
import { Spark } from "@/components/Charts";
import {
  BatteryPack, CompassRose, DroneGlyph, RotorVisual, SegMeter, SignalHistogram, SubsystemBars,
} from "@/components/Airframe";
import FleetMap from "@/components/FleetMap";
import { useAuthStore } from "@/stores/auth";

/* ── helpers ─────────────────────────────────────────────────────────── */
type Tone = "mint" | "orange" | "amber" | "red" | "gray";

const n = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const clamp = (v: number, lo = 0, hi = 100) => Math.max(lo, Math.min(hi, v));

function toneColor(tone: Tone): string {
  switch (tone) {
    case "mint": return "var(--mint)";
    case "orange": return "var(--orange)";
    case "amber": return "var(--amber)";
    case "red": return "var(--red)";
    default: return "var(--text-3)";
  }
}

function fmtHMS(s: number | null): string {
  if (s === null) return "—";
  const t = Math.max(0, Math.round(s));
  const h = Math.floor(t / 3600);
  const m = Math.floor((t % 3600) / 60);
  const sec = t % 60;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}`;
}

function fmtHM(s: number | null): string {
  if (s === null) return "—";
  const m = Math.max(0, Math.round(s / 60));
  const h = Math.floor(m / 60);
  return h > 0 ? `${h}h ${String(m % 60).padStart(2, "0")}m` : `${m}m`;
}

const utcTime = (iso?: string | null, withSeconds = false) =>
  iso ? new Date(iso).toLocaleTimeString("en-GB", { timeZone: "UTC", hour12: false, hour: "2-digit", minute: "2-digit", ...(withSeconds ? { second: "2-digit" } : {}) }) : "—";

/* ── small presentational atoms ──────────────────────────────────────── */
function TonePill({ tone, children, dot = true }: { tone: Tone; children: ReactNode; dot?: boolean }) {
  return (
    <span className={`pill pill-${tone}`}>
      {dot && <span className="pill-dot" style={{ background: "currentColor" }} />}
      {children}
    </span>
  );
}

function Label({ icon: Icon, children, right }: { icon: LucideIcon; children: ReactNode; right?: ReactNode }) {
  return (
    <div className="mb-2.5 flex items-center justify-between gap-2">
      <span className="micro flex items-center gap-1.5">
        <Icon className="h-3.5 w-3.5" />
        {children}
      </span>
      {right}
    </div>
  );
}

function KV({ label, value, last = false }: { label: string; value: ReactNode; last?: boolean }) {
  return (
    <div className="flex items-center justify-between gap-2 py-[7px]" style={{ borderBottom: last ? undefined : "1px solid var(--line)" }}>
      <span className="micro">{label}</span>
      <span className="text-[12px] font-medium t1">{value}</span>
    </div>
  );
}

function TrendChart({ values, times, color = "var(--mint)", unit = "%" }: { values: (number | null)[]; times?: string[]; color?: string; unit?: string }) {
  const vals = values.filter((v): v is number => typeof v === "number" && Number.isFinite(v));
  if (vals.length < 2) return <p className="py-8 text-center text-[11px] t3">Awaiting telemetry history…</p>;
  const min = Math.min(...vals);
  const max = Math.max(...vals);
  const lo = Math.floor(min - 2);
  const hi = Math.ceil(max + 2);
  const mid = Math.round((hi + lo) / 2);
  return (
    <div>
      <div className="flex gap-2">
        <div className="flex h-[76px] w-6 flex-col justify-between text-right text-[8px] leading-none t3">
          <span>{hi}</span>
          <span>{mid}</span>
          <span>{lo}</span>
        </div>
        <div className="relative h-[76px] flex-1">
          <Spark data={values} color={color} height={76} strokeWidth={1.8} />
        </div>
      </div>
      {times && times.length > 0 && (
        <div className="mt-1.5 flex justify-between pl-8 text-[9px] t3">
          {times.map((t, i) => (
            <span key={i}>{t}</span>
          ))}
        </div>
      )}
      <span className="sr-only">Range {lo}–{hi}{unit}</span>
    </div>
  );
}

function LinkTile({ icon: Icon, label, value, tone }: { icon: LucideIcon; label: string; value: string; tone: Tone }) {
  return (
    <div className="gcard-flat p-2.5">
      <div className="flex items-center gap-1 text-[9px] uppercase tracking-[0.06em] t3">
        <Icon className="h-3 w-3 shrink-0" />
        <span className="truncate">{label}</span>
      </div>
      <p className="mt-1.5 text-[15px] font-semibold" style={{ color: toneColor(tone) }}>{value}</p>
    </div>
  );
}

/* ── page ────────────────────────────────────────────────────────────── */
export default function OverviewPage() {
  const selectDrone = useAuthStore((s) => s.selectDrone);
  const selectedId = useAuthStore((s) => s.selectedDroneId);
  const [base, setBase] = useState<"street" | "satellite">("satellite");

  const trackQ = useQuery({ queryKey: ["tracking"], queryFn: () => api.trackingFleet(), refetchInterval: 8000 });
  const fencesQ = useQuery({ queryKey: ["geofences"], queryFn: () => api.geofences() });

  const drones = trackQ.data ?? [];
  const selected = drones.find((d) => d.id === selectedId) ?? drones.find((d) => d.status === "IN_FLIGHT") ?? drones[0];
  const enabled = !!selected;

  const telQ = useQuery({
    queryKey: ["telemetry-latest", selected?.id],
    queryFn: () => api.telemetryLatest(selected!.id),
    refetchInterval: 4000,
    enabled,
  });
  const histQ = useQuery({
    queryKey: ["telemetry-history", selected?.id, "ov"],
    queryFn: () => api.telemetryHistory(selected!.id, { limit: 80 }),
    refetchInterval: 6000,
    enabled,
  });

  const fences = useMemo(
    () => (fencesQ.data ?? []).map((f) => ({ center_lat: f.center_lat as number, center_lng: f.center_lng as number, radius_m: f.radius_m as number, name: f.name as string })),
    [fencesQ.data],
  );

  if (trackQ.isLoading) return <Loading label="Loading airframe telemetry…" />;
  if (trackQ.error) return <ErrorState error={trackQ.error} onRetry={() => trackQ.refetch()} />;
  if (!selected) {
    return (
      <div className="gcard p-10">
        <Empty label="No drones registered yet. Add one from Drone Fleet to begin receiving telemetry." />
      </div>
    );
  }

  /* real values (null stays null → rendered as “—”) */
  const latest = (telQ.data ?? {}) as Record<string, unknown>;
  const hist = [...(histQ.data ?? [])].reverse();

  const battery = n(latest.battery_pct) ?? n(selected.battery_pct);
  const signal = n(latest.signal_strength) ?? n(selected.signal_strength);
  const altitude = n(latest.altitude) ?? n(selected.altitude);
  const speed = n(latest.ground_speed);
  const heading = n(latest.heading);
  const satellites = n(latest.satellites);
  const gpsFix = n(latest.gps_fix);
  const gpsAcc = n(latest.gps_accuracy);
  const latency = n(latest.latency_ms);
  const packetLoss = n(latest.packet_loss);
  const linkQuality = n(latest.link_quality);
  const batteryHealth = n(latest.battery_health);
  const batteryTemp = n(latest.battery_temp);
  const batteryVoltage = n(latest.battery_voltage);
  const batteryCurrent = n(latest.battery_current);
  const remaining = n(latest.battery_remaining_secs);
  const flightSecs = n(latest.flight_duration_secs);
  const progress = n(latest.mission_progress);
  const mode = (latest.flight_mode as string | undefined) ?? selected.flight_mode;

  /* readiness + subsystem math — every input is a live reading */
  const health = selected.health_status;
  const airframe: { label: string; tone: Tone; score: number | null } =
    health === "HEALTHY" ? { label: "NOMINAL", tone: "mint", score: 100 } :
    health === "WARNING" ? { label: "WARN", tone: "amber", score: 65 } :
    health === "CRITICAL" ? { label: "CRITICAL", tone: "red", score: 30 } :
    { label: "NO DATA", tone: "gray", score: null };

  const gpsQuality = satellites !== null ? clamp((satellites / 16) * 100) : gpsAcc !== null ? clamp(100 - gpsAcc * 10) : null;
  const linkPct = linkQuality !== null ? clamp(linkQuality * 100) : signal;

  const parts = [battery, signal, linkQuality !== null ? clamp(linkQuality * 100) : null, batteryHealth, airframe.score].filter((v): v is number => v !== null);
  const readiness = parts.length ? Math.round(parts.reduce((a, b) => a + b, 0) / parts.length) : 0;

  const battTone: Tone = battery === null ? "gray" : battery >= 30 ? "mint" : battery >= 15 ? "amber" : "red";
  const batteryHealthTone: Tone = batteryHealth === null ? "gray" : batteryHealth >= 80 ? "mint" : batteryHealth >= 60 ? "amber" : "red";
  const gpsTone: Tone = gpsQuality === null ? "gray" : gpsQuality >= 60 ? "mint" : gpsQuality >= 35 ? "amber" : "red";
  const linkTone: Tone = linkPct === null ? "gray" : linkPct >= 70 ? "mint" : linkPct >= 45 ? "amber" : "red";
  const latencyTone: Tone = latency === null ? "gray" : latency <= 80 ? "mint" : latency <= 200 ? "amber" : "red";
  const lossTone: Tone = packetLoss === null ? "gray" : packetLoss <= 2 ? "mint" : packetLoss <= 6 ? "amber" : "red";
  const modeTone: Tone = mode ? (selected.status === "IN_FLIGHT" || selected.status === "ONLINE" ? "mint" : "gray") : "gray";

  const rows: { label: string; value: string; tone: Tone }[] = [
    { label: "Airframe integrity", value: airframe.label, tone: airframe.tone },
    { label: "Battery health", value: batteryHealth !== null ? `${batteryHealth.toFixed(0)}%` : "NO DATA", tone: batteryHealthTone },
    { label: "GPS lock", value: gpsFix === null && satellites === null ? "NO DATA" : `${satellites !== null ? `${satellites.toFixed(0)} SAT` : "—"}${gpsFix !== null ? ` · FIX ${gpsFix.toFixed(0)}` : ""}`, tone: gpsTone },
    { label: "Link quality", value: linkPct !== null ? `${linkPct.toFixed(0)}%` : "NO DATA", tone: linkTone },
  ];

  const subsystems = [
    { label: "Battery", value: battery },
    { label: "Signal", value: signal },
    { label: "GPS", value: gpsQuality },
  ];
  const subVals = subsystems.map((s) => s.value).filter((v): v is number => v !== null);
  const subsAvg = subVals.length ? subVals.reduce((a, b) => a + b, 0) / subVals.length : null;

  const sigSeries = hist.map((h) => h.signal_strength);
  const batSeries = hist.map((h) => h.battery_pct);
  const sigVals = sigSeries.filter((v): v is number => typeof v === "number");
  const sigAvg = sigVals.length ? sigVals.reduce((a, b) => a + b, 0) / sigVals.length : null;
  const sigAvgTone: Tone = sigAvg === null ? "gray" : sigAvg >= 70 ? "mint" : sigAvg >= 45 ? "amber" : "red";
  const histTimes = hist.length > 2
    ? [utcTime(hist[0].event_time), utcTime(hist[Math.floor(hist.length / 2)].event_time), utcTime(hist[hist.length - 1].event_time)]
    : undefined;

  const lastUtc = latest.event_time ? new Date(latest.event_time as string).toISOString().slice(11, 19) + " UTC" : "—";
  const powerW = batteryVoltage !== null && batteryCurrent !== null ? `${(batteryVoltage * batteryCurrent).toFixed(0)} W` : "—";
  const battColor = battery === null ? "var(--text-3)" : battery <= 15 ? "var(--red)" : battery <= 30 ? "var(--amber)" : "var(--mint)";

  return (
    <div className="space-y-4">
      {/* ══════════ HERO: airframe status over live fleet map ══════════ */}
      <section
        className="relative overflow-hidden rounded-[22px] border shadow-[0_30px_70px_-30px_rgba(0,0,0,0.8)]"
        style={{ borderColor: "var(--line)", background: "#060a0a" }}
      >
        {/* live map backdrop (graded dark for legibility) */}
        <div className="absolute inset-0 z-0" style={{ filter: "saturate(0.72) brightness(0.76) contrast(1.06)" }}>
          <FleetMap
            drones={drones}
            selectedId={selected.id}
            geofences={fences}
            baseLayer={base}
            onSelect={(id) => selectDrone(id)}
            height="100%"
          />
        </div>
        {/* atmospheric veils for legibility */}
        <div className="pointer-events-none absolute inset-0 z-[1] bg-[radial-gradient(ellipse_at_50%_44%,rgba(4,8,8,0)_18%,rgba(4,8,8,0.55)_62%,rgba(4,8,8,0.93)_100%)]" />
        <div className="pointer-events-none absolute inset-0 z-[1] bg-gradient-to-r from-[#050808]/95 via-[#050808]/30 to-[#050808]/92" />
        <div className="pointer-events-none absolute inset-x-0 top-0 z-[1] h-16 bg-gradient-to-b from-[#050808]/85 to-transparent" />
        <div className="pointer-events-none absolute inset-x-0 bottom-0 z-[1] h-16 bg-gradient-to-t from-[#050808]/80 to-transparent" />

        <div className="relative z-10 grid gap-4 p-4 lg:grid-cols-[322px_minmax(0,1fr)_316px] lg:p-5">
          {/* ── Left: diagnostics column ── */}
          <div className="gcard flex flex-col gap-5 p-4 lg:p-5">
            <div>
              <h1 className="display-title whitespace-nowrap text-[18px] tracking-[0.02em] xl:text-[19px]">
                Airframe System Status
              </h1>
              <p className="micro mt-2 !text-[9px]">Real-time diagnostics &amp; health monitoring</p>
            </div>

            <div>
              <p className="micro mb-2.5 flex items-center gap-1.5">
                <Gauge className="h-3.5 w-3.5" /> System Readiness
              </p>
              <div className="flex items-center gap-3">
                <SegMeter pct={readiness} />
                <span className="w-10 text-right text-[15px] font-semibold t1">{parts.length ? `${readiness}%` : "—"}</span>
              </div>
              <ul className="mt-4 space-y-2.5">
                {rows.map((r) => (
                  <li key={r.label} className="flex items-center justify-between gap-2">
                    <span className="flex items-center gap-2 text-[10px] font-medium uppercase tracking-[0.11em] t2">
                      <span className="h-[6px] w-[6px] rounded-full" style={{ background: toneColor(r.tone), boxShadow: r.tone !== "gray" ? `0 0 8px ${toneColor(r.tone)}` : undefined }} />
                      {r.label}
                    </span>
                    <span className="text-[10px] font-semibold uppercase tracking-[0.1em]" style={{ color: toneColor(r.tone) }}>
                      {r.value}
                    </span>
                  </li>
                ))}
              </ul>
            </div>

            <div className="h-px w-full" style={{ background: "var(--line)" }} />

            <div>
              <p className="micro mb-3 flex items-center justify-between gap-2">
                <span className="flex items-center gap-1.5"><Activity className="h-3.5 w-3.5" /> Subsystem Levels</span>
                <span className="text-[15px] font-semibold normal-case tracking-normal t1">{subsAvg !== null ? `${subsAvg.toFixed(0)}%` : "—"}</span>
              </p>
              <SubsystemBars items={subsystems} />
            </div>

            <p className="mt-auto pt-1 text-[9px] uppercase tracking-[0.14em] t3">
              Last contact {lastUtc}
            </p>
          </div>

          {/* ── Center: selector + hologram over map ── */}
          <div className="flex min-h-[340px] flex-col items-stretch gap-3 lg:min-h-[520px]">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div
                className="relative flex items-center gap-2.5 rounded-[10px] border px-3 py-2 backdrop-blur-md"
                style={{ background: "color-mix(in srgb, var(--panel-solid) 82%, transparent)", borderColor: "var(--line-strong)" }}
              >
                <span className="h-7 w-[3px] rounded-full" style={{ background: "var(--mint)" }} />
                <span className="flex flex-col">
                  <span className="flex items-center gap-1.5 text-[11px] font-semibold tracking-[0.08em] t1">
                    {selected.drone_code}
                    {selected.integration_type === "SIMULATION" && <SimBadge />}
                    <ChevronDown className="h-3 w-3 t3" />
                  </span>
                  <span className="micro !text-[8.5px]">{selected.name} · {selected.model ?? "—"}</span>
                </span>
                <select
                  aria-label="Select drone"
                  value={selected.id}
                  onChange={(e) => selectDrone(e.target.value)}
                  className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
                >
                  {drones.map((d) => (
                    <option key={d.id} value={d.id}>{d.drone_code} — {d.name}</option>
                  ))}
                </select>
              </div>

              <div
                className="flex items-center gap-1 rounded-[10px] border p-1 backdrop-blur-md"
                style={{ background: "color-mix(in srgb, var(--panel-solid) 82%, transparent)", borderColor: "var(--line-strong)" }}
                role="group"
                aria-label="Map base layer"
              >
                {(["street", "satellite"] as const).map((l) => (
                  <button
                    key={l}
                    onClick={() => setBase(l)}
                    className="rounded-[7px] px-3 py-1.5 text-[10px] font-semibold uppercase tracking-[0.12em] transition"
                    style={
                      base === l
                        ? { background: "linear-gradient(180deg,#ff9a3d 0%,#e85f05 100%)", color: "#fff", boxShadow: "0 4px 14px -4px rgba(255,125,31,0.65)" }
                        : { color: "var(--text-2)" }
                    }
                  >
                    {l}
                  </button>
                ))}
              </div>
            </div>

            <div className="pointer-events-none flex flex-1 flex-col items-center justify-center gap-2 py-2">
              <DroneGlyph className="drone-float h-[150px] w-[260px] opacity-95 sm:h-[190px] sm:w-[330px] xl:h-[230px] xl:w-[380px]" />
              <div
                className="flex items-center gap-2 rounded-full border px-3.5 py-1.5 backdrop-blur-md"
                style={{ background: "color-mix(in srgb, var(--panel-solid) 76%, transparent)", borderColor: "var(--line)" }}
              >
                <Crosshair className="h-3 w-3" style={{ color: "var(--mint)" }} />
                <span className="text-[10px] font-semibold uppercase tracking-[0.16em] t1">{selected.status.replaceAll("_", " ")}</span>
                <span className="t3">·</span>
                <span className="text-[10px] uppercase tracking-[0.14em] t2">{altitude !== null ? `${altitude.toFixed(0)} m ALT` : "NO ALTITUDE"}</span>
              </div>
            </div>

            <p className="hidden text-center text-[9px] uppercase tracking-[0.18em] t3 lg:block">
              Live fleet map · click any marker to switch aircraft
            </p>
          </div>

          {/* ── Right: telemetry column ── */}
          <div className="flex flex-col gap-4">
            {/* Telemetry signal */}
            <div className="gcard p-4">
              <Label icon={Signal}>Telemetry Signal</Label>
              <div className="flex items-start gap-3">
                <div className="min-w-0 flex-1">
                  <TrendChart values={sigSeries} times={histTimes} color="var(--mint)" />
                </div>
                <div className="shrink-0 space-y-2.5 pt-0.5 text-right">
                  <div>
                    <p className="micro flex items-center justify-end gap-1.5 !text-[8.5px]">
                      <span className="pill-dot" style={{ background: "var(--mint)" }} /> Signal
                    </p>
                    <p className="text-[14px] font-semibold t1">{signal !== null ? `${signal.toFixed(0)}%` : "—"}</p>
                  </div>
                  <div>
                    <p className="micro flex items-center justify-end gap-1.5 !text-[8.5px]">
                      <span className="pill-dot" style={{ background: "var(--orange)" }} /> Latency
                    </p>
                    <p className="text-[14px] font-semibold t1">{latency !== null ? `${latency.toFixed(0)} ms` : "—"}</p>
                  </div>
                </div>
              </div>
            </div>

            {/* Link health */}
            <div className="gcard p-4">
              <Label icon={Radio}>Link Health</Label>
              <div className="grid grid-cols-3 gap-2">
                <LinkTile icon={Signal} label="Link" value={linkPct !== null ? `${linkPct.toFixed(0)}%` : "—"} tone={linkTone} />
                <LinkTile icon={Timer} label="Latency" value={latency !== null ? `${latency.toFixed(0)} ms` : "—"} tone={latencyTone} />
                <LinkTile icon={Activity} label="Loss" value={packetLoss !== null ? `${packetLoss.toFixed(1)}%` : "—"} tone={lossTone} />
              </div>
            </div>

            {/* Flight telemetry */}
            <div className="gcard flex-1 p-4">
              <Label icon={Navigation}>Flight Telemetry</Label>
              <div className="flex items-start justify-between gap-3">
                <div className="min-w-0 flex-1">
                  <div className="flex items-center justify-between gap-2 py-[7px]" style={{ borderBottom: "1px solid var(--line)" }}>
                    <span className="micro">Mode</span>
                    <TonePill tone={modeTone}>{mode ? mode.replaceAll("_", " ") : "UNKNOWN"}</TonePill>
                  </div>
                  <KV label="Altitude" value={altitude !== null ? `${altitude.toFixed(1)} m` : "—"} />
                  <KV label="Ground speed" value={speed !== null ? `${(speed * 3.6).toFixed(1)} km/h` : "—"} />
                  <KV label="Flight time" value={fmtHMS(flightSecs)} last />
                </div>
                <CompassRose heading={heading} size={92} />
              </div>
            </div>
          </div>
        </div>
      </section>

      {/* ══════════ MODULES: battery · endurance · signal history ══════════ */}
      <div className="grid gap-4 lg:grid-cols-3">
        {/* Battery module */}
        <section className="gcard p-4 lg:p-5">
          <Label icon={BatteryCharging}>Battery Module</Label>
          <div className="flex items-center justify-between gap-3">
            <div>
              <p className="text-[34px] font-normal leading-none" style={{ color: battColor }}>
                {battery !== null ? battery.toFixed(1) : "—"}
                <span className="ml-0.5 text-[16px] font-medium">%</span>
              </p>
              <p className="micro mt-2">Battery Level</p>
            </div>
            <BatteryPack pct={battery} className="h-[82px] w-[146px] shrink-0" />
          </div>
          <div className="mt-5 grid grid-cols-2 gap-x-4 gap-y-3 sm:grid-cols-4 lg:grid-cols-2 xl:grid-cols-4">
            {[
              { k: "Current", v: batteryCurrent !== null ? `${batteryCurrent.toFixed(1)} A` : "—" },
              { k: "Voltage", v: batteryVoltage !== null ? `${batteryVoltage.toFixed(1)} V` : "—" },
              { k: "Temp", v: batteryTemp !== null ? `${batteryTemp.toFixed(1)} °C` : "—" },
              { k: "Health", v: batteryHealth !== null ? `${batteryHealth.toFixed(0)}%` : "—" },
            ].map((m) => (
              <div key={m.k} className="border-l pl-2.5" style={{ borderColor: "var(--line-strong)" }}>
                <p className="micro !text-[9px]">{m.k}</p>
                <p className="mt-0.5 text-[14px] font-medium t1">{m.v}</p>
              </div>
            ))}
          </div>
          <p className="mt-4 text-right text-[9px] font-medium uppercase tracking-[0.14em] t3">
            {selected.drone_code} · Battery System
          </p>
        </section>

        {/* Power & endurance */}
        <section className="gcard flex flex-col p-4 lg:p-5">
          <Label icon={Zap} right={<span className="micro">{selected.integration_type === "SIMULATION" ? "SIM DATA" : "LIVE DATA"}</span>}>
            Power &amp; Endurance
          </Label>
          <div className="flex items-start justify-between gap-3">
            <div>
              <p className="micro">Est. remaining endurance</p>
              <p className="mt-1.5 text-[26px] font-normal leading-none t1">{fmtHM(remaining)}</p>
            </div>
            <div className="w-[44%] max-w-[176px]">
              <Spark data={batSeries} color="var(--mint)" height={44} />
              <p className="mt-1 text-right text-[9px] uppercase tracking-[0.12em] t3">Battery trend</p>
            </div>
          </div>
          <div className="mt-3">
            <KV label="Power draw" value={powerW} />
            <KV label="Mission progress" value={progress !== null ? `${clamp(progress * 100).toFixed(0)}%` : "—"} />
            <KV
              label="Battery status"
              value={
                <TonePill tone={battTone}>
                  {battery === null ? "No data" : battery >= 30 ? "Nominal" : battery >= 15 ? "Low" : "Critical"}
                </TonePill>
              }
              last
            />
          </div>
          <div className="mt-auto flex items-center gap-3 border-t pt-3.5" style={{ borderColor: "var(--line)" }}>
            <RotorVisual spinning={selected.status === "IN_FLIGHT"} />
            <div className="min-w-0 flex-1">
              <p className="micro">Electric propulsion</p>
              <div className="mt-2 flex items-center justify-between gap-2">
                <span className="micro !tracking-[0.1em]">Output</span>
                <span className="text-[13px] font-medium t1">{powerW}</span>
              </div>
              <div className="mt-1.5 flex items-center justify-between gap-2">
                <span className="micro !tracking-[0.1em]">State</span>
                <span className="text-[11px] font-medium" style={{ color: selected.status === "IN_FLIGHT" ? "var(--mint)" : "var(--text-3)" }}>
                  {selected.status === "IN_FLIGHT" ? "Spinning" : "Idle"}
                </span>
              </div>
            </div>
          </div>
        </section>

        {/* Signal history */}
        <section className="gcard p-4 lg:p-5">
          <Label
            icon={Radio}
            right={
              <TonePill tone={sigAvgTone}>
                {sigAvg === null ? "No data" : sigAvgTone === "mint" ? "Stable" : sigAvgTone === "amber" ? "Fair" : "Weak"}
              </TonePill>
            }
          >
            Signal History
          </Label>
          <div className="flex items-baseline justify-between gap-2">
            <p className="text-[22px] font-normal leading-none t1">
              {sigAvg !== null ? `${sigAvg.toFixed(0)}%` : "—"}
              <span className="ml-1.5 text-[10px] font-medium uppercase tracking-[0.12em] t3">avg signal</span>
            </p>
            <span className="micro">Last {Math.min(sigVals.length, 54)} samples</span>
          </div>
          <div className="mt-4">
            <SignalHistogram values={sigVals} times={histTimes} />
          </div>
        </section>
      </div>
    </div>
  );
}
