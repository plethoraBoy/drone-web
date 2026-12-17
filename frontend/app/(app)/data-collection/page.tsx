"use client";

import { useQuery } from "@tanstack/react-query";
import { Database, Send } from "lucide-react";
import { useState } from "react";
import { api } from "@/lib/api";
import { Panel, SimBadge, Loading, ErrorState, Empty, PrimaryBtn, GhostBtn, Field, inputCls, fmtAge, StatusBadge } from "@/components/ui";

const FIELD_GROUPS: Record<string, string[]> = {
  "Flight": ["lat", "lng", "altitude", "relative_altitude", "ground_speed", "vertical_speed", "heading", "pitch", "roll", "yaw", "flight_mode", "armed", "flight_duration_secs", "mission_progress"],
  "GPS": ["gps_fix", "satellites", "gps_accuracy"],
  "Battery": ["battery_pct", "battery_voltage", "battery_current", "battery_temp", "battery_remaining_secs", "battery_health"],
  "Communication": ["signal_strength", "latency_ms", "link_quality", "packet_loss"],
  "Health": ["imu", "compass_status", "barometer", "sensor_health", "motor_status", "fc_warnings"],
  "Payload": ["camera_status", "payload"],
};

export default function DataCollectionPage() {
  const [droneId, setDroneId] = useState("");
  const [seq, setSeq] = useState("9000001");
  const [lat, setLat] = useState("51.5074");
  const [lng, setLng] = useState("-0.1278");
  const [alt, setAlt] = useState("40");
  const [batt, setBatt] = useState("85");
  const [msg, setMsg] = useState<string | null>(null);

  const dronesQ = useQuery({ queryKey: ["drones-all"], queryFn: () => api.drones({ page_size: 100 }) });
  const drones = dronesQ.data?.items ?? [];
  const activeId = droneId || drones[0]?.id || "";
  const latestQ = useQuery({ queryKey: ["telemetry-latest", activeId], queryFn: () => api.telemetryLatest(activeId), refetchInterval: 5000, enabled: !!activeId });
  const datasetsQ = useQuery({ queryKey: ["datasets"], queryFn: () => api.datasets(), refetchInterval: 15000 });
  const quality = (datasetsQ.data?.quality as Record<string, unknown>) ?? {};
  const latest = (latestQ.data ?? {}) as Record<string, unknown>;

  const ingest = async () => {
    setMsg(null);
    try {
      const res = await api.telemetryIngest(activeId, {
        sequence: Number(seq),
        lat: Number(lat), lng: Number(lng),
        altitude: Number(alt), relative_altitude: Number(alt),
        ground_speed: 0, heading: 90,
        flight_mode: "STANDBY", armed: false,
        battery_pct: Number(batt), battery_voltage: 23.5,
        gps_fix: 3, satellites: 12, gps_accuracy: 1.1,
        signal_strength: 80,
        source: "MANUAL",
      }) as { accepted: boolean; duplicate: boolean };
      setMsg(res.duplicate ? "Duplicate sequence — ignored (idempotent ingestion)." : "Sample accepted and stored.");
      setSeq(String(Number(seq) + 1));
    } catch (e) {
      setMsg(`Failed: ${e instanceof Error ? e.message : "error"}`);
    }
  };

  if (dronesQ.isLoading) return <Loading />;
  if (dronesQ.error) return <ErrorState error={dronesQ.error} onRetry={() => dronesQ.refetch()} />;

  return (
    <div className="space-y-4">
      <div>
        <h1 className="flex items-center gap-2 text-2xl font-semibold tracking-tight"><Database className="h-6 w-6 text-orange-400" /> Data Collection</h1>
        <p className="text-sm text-zinc-400">Capability-driven telemetry coverage: what each drone actually reports, ingestion quality, and a manual ingest test (stored with source MANUAL).</p>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <select value={activeId} onChange={(e) => setDroneId(e.target.value)} className="rounded-lg border border-white/10 bg-black/40 px-3 py-2 text-sm outline-none">
          {drones.map((d) => <option key={d.id} value={d.id}>{d.name} — {d.integration_type}</option>)}
        </select>
        {drones.find((d) => d.id === activeId)?.integration_type === "SIMULATION" && <SimBadge />}
      </div>

      <div className="grid gap-4 md:grid-cols-3">
        <Panel title="Ingestion Quality (organization)">
          {datasetsQ.isLoading ? <Loading /> : (
            <dl className="space-y-2 text-sm">
              {[
                ["Total events stored", String(quality.total_events ?? 0)],
                ["Simulation events (labelled)", String(quality.sim_events ?? 0)],
                ["With position", String(quality.with_position ?? 0)],
                ["With battery", String(quality.with_battery ?? 0)],
                ["Last event", quality.last_event_at ? fmtAge(String(quality.last_event_at)) : "—"],
              ].map(([k, v]) => (
                <div key={k} className="flex justify-between rounded-lg bg-black/30 px-3 py-2"><dt className="text-zinc-400">{k}</dt><dd className="font-semibold">{v}</dd></div>
              ))}
            </dl>
          )}
        </Panel>
        <Panel title="Latest Sample Coverage">
          {latest.event_time ? (
            <div className="space-y-2">
              {Object.entries(FIELD_GROUPS).map(([group, fields]) => {
                const present = fields.filter((f) => latest[f] !== null && latest[f] !== undefined).length;
                return (
                  <div key={group}>
                    <div className="mb-1 flex justify-between text-xs"><span className="text-zinc-300">{group}</span><span className="text-zinc-500">{present}/{fields.length} fields</span></div>
                    <div className="h-1.5 overflow-hidden rounded-full bg-white/10">
                      <div className="h-full bg-orange-400" style={{ width: `${(present / fields.length) * 100}%` }} />
                    </div>
                  </div>
                );
              })}
              <p className="pt-1 text-[11px] text-zinc-500">Missing fields are reported as unavailable, never zero-filled. Sample at {fmtAge(latest.event_time as string)} via {String(latest.source)}.</p>
            </div>
          ) : <Empty label="No samples from this drone yet." />}
        </Panel>
        <Panel title="Manual Ingest Test" icon={<Send className="h-4 w-4 text-sky-400" />}>
          <p className="mb-3 text-[11px] text-zinc-500">Sends one sample through POST /drones/{"{id}"}/telemetry (same pipeline adapters use). Duplicates are rejected by sequence.</p>
          <div className="grid gap-2">
            <div className="grid grid-cols-2 gap-2">
              <Field label="Sequence"><input className={inputCls()} value={seq} onChange={(e) => setSeq(e.target.value)} /></Field>
              <Field label="Altitude m"><input className={inputCls()} value={alt} onChange={(e) => setAlt(e.target.value)} /></Field>
              <Field label="Lat"><input className={inputCls()} value={lat} onChange={(e) => setLat(e.target.value)} /></Field>
              <Field label="Lng"><input className={inputCls()} value={lng} onChange={(e) => setLng(e.target.value)} /></Field>
              <Field label="Battery %"><input className={inputCls()} value={batt} onChange={(e) => setBatt(e.target.value)} /></Field>
            </div>
            <PrimaryBtn onClick={ingest}><Send className="h-3.5 w-3.5" /> Ingest sample</PrimaryBtn>
            {msg && <p className="text-xs text-zinc-300">{msg}</p>}
          </div>
        </Panel>
      </div>

      <Panel title="Supported Telemetry Fields (schema)">
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
          {Object.entries(FIELD_GROUPS).map(([group, fields]) => (
            <div key={group} className="rounded-xl bg-black/30 p-3">
              <h4 className="mb-1.5 text-xs font-semibold uppercase tracking-wider text-zinc-300">{group}</h4>
              <div className="flex flex-wrap gap-1.5">
                {fields.map((f) => (
                  <span key={f} className={`rounded-md px-1.5 py-0.5 text-[10px] font-mono ${latest[f] !== null && latest[f] !== undefined ? "bg-emerald-400/15 text-emerald-300" : "bg-white/5 text-zinc-500"}`}>{f}</span>
                ))}
              </div>
            </div>
          ))}
        </div>
      </Panel>

      <Panel title="Sensor Datasets">
        {datasetsQ.isLoading ? <Loading /> : (
          <ul className="space-y-1.5 text-sm">
            {((datasetsQ.data?.datasets as Record<string, unknown>[]) ?? []).map((ds, i) => (
              <li key={i} className="flex items-center justify-between rounded-lg bg-black/30 px-3 py-2">
                <span>{String(ds.name)} <span className="text-zinc-500">· {String(ds.sensor)} · {String(ds.record_count)} records</span></span>
                <StatusBadge status="OK" />
              </li>
            ))}
            {!((datasetsQ.data?.datasets as unknown[]) ?? []).length && <Empty label="No curated datasets yet. Telemetry streams above are the raw collection record." />}
          </ul>
        )}
      </Panel>
    </div>
  );
}
