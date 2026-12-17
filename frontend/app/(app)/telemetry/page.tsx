"use client";

import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Activity, Download } from "lucide-react";
import { api } from "@/lib/api";
import { Panel, SimBadge, Loading, ErrorState, Empty, GhostBtn, num, fmtAge } from "@/components/ui";
import { LineChart } from "@/components/Charts";

const FIELDS = [
  { key: "battery_pct", label: "Battery %", color: "#4ade80", unit: "%" },
  { key: "battery_voltage", label: "Battery Voltage", color: "#fbbf24", unit: " V" },
  { key: "ground_speed", label: "Ground Speed", color: "#f97316", unit: " m/s" },
  { key: "altitude", label: "Altitude", color: "#38bdf8", unit: " m" },
  { key: "signal_strength", label: "Signal Strength", color: "#a78bfa", unit: "%" },
  { key: "gps_accuracy", label: "GPS Accuracy (lower better)", color: "#f87171", unit: " m" },
  { key: "battery_temp", label: "Battery Temperature", color: "#fb923c", unit: "°C" },
  { key: "satellites", label: "Satellites", color: "#60a5fa", unit: "" },
] as const;

export default function TelemetryPage() {
  const [droneId, setDroneId] = useState("");
  const [limit, setLimit] = useState("300");

  const dronesQ = useQuery({ queryKey: ["drones-all"], queryFn: () => api.drones({ page_size: 100 }) });
  const drones = dronesQ.data?.items ?? [];
  const activeId = droneId || drones[0]?.id || "";

  const latestQ = useQuery({ queryKey: ["telemetry-latest", activeId], queryFn: () => api.telemetryLatest(activeId), refetchInterval: 3000, enabled: !!activeId });
  const histQ = useQuery({ queryKey: ["telemetry-history", activeId, limit], queryFn: () => api.telemetryHistory(activeId, { limit }), refetchInterval: 6000, enabled: !!activeId });
  const sensorsQ = useQuery({ queryKey: ["sensors", activeId], queryFn: () => api.sensors(activeId), enabled: !!activeId });

  const hist = useMemo(() => [...(histQ.data ?? [])].reverse(), [histQ.data]);
  const latest = (latestQ.data ?? {}) as Record<string, unknown>;

  const exportCsv = () => {
    const header = ["event_time", ...FIELDS.map((f) => f.key), "lat", "lng", "flight_mode", "source"].join(",");
    const rows = hist.map((h) => [h.event_time, ...FIELDS.map((f) => (h[f.key as keyof typeof h] ?? "") as string), h.lat ?? "", h.lng ?? "", h.flight_mode ?? "", h.source].join(","));
    const blob = new Blob([[header, ...rows].join("\n")], { type: "text/csv" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `telemetry-${activeId}.csv`;
    a.click();
    URL.revokeObjectURL(url);
  };

  if (dronesQ.isLoading) return <Loading />;
  if (dronesQ.error) return <ErrorState error={dronesQ.error} onRetry={() => dronesQ.refetch()} />;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2 text-2xl font-semibold tracking-tight"><Activity className="h-6 w-6 text-orange-400" /> Telemetry Analytics</h1>
          <p className="text-sm text-zinc-400">Real-time and historical telemetry for the selected drone. Missing fields stay missing — never invented.</p>
        </div>
        <div className="flex w-full flex-wrap items-center gap-2 sm:w-auto">
          <select value={activeId} onChange={(e) => setDroneId(e.target.value)} className="min-w-0 max-w-full flex-1 rounded-lg border border-white/10 bg-black/40 px-3 py-2 text-sm outline-none sm:flex-none">
            {drones.map((d) => <option key={d.id} value={d.id}>{d.name} ({d.integration_type})</option>)}
          </select>
          <select value={limit} onChange={(e) => setLimit(e.target.value)} className="min-w-0 rounded-lg border border-white/10 bg-black/40 px-3 py-2 text-sm outline-none">
            <option value="100">Last 100</option>
            <option value="300">Last 300</option>
            <option value="1000">Last 1000</option>
            <option value="3000">Last 3000</option>
          </select>
          <GhostBtn onClick={exportCsv} disabled={!hist.length}><Download className="h-3.5 w-3.5" /> Export CSV</GhostBtn>
        </div>
      </div>

      {!drones.length ? (
        <Panel><Empty label="No drones registered. Add one from the fleet page." /></Panel>
      ) : histQ.isLoading ? <Loading label="Loading telemetry…" /> : histQ.error ? (
        <ErrorState error={histQ.error} onRetry={() => histQ.refetch()} />
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-3 text-sm">
            <span className="rounded-full border border-white/10 bg-white/5 px-3 py-1.5">
              Latest sample: {latest.event_time ? `${fmtAge(latest.event_time as string)} · source ${String(latest.source)}` : "none received"}
              {String(latest.source) === "SIMULATION" && <span className="ml-2"><SimBadge /></span>}
            </span>
            <span className="text-xs text-zinc-500">{hist.length} samples in window · battery {num(latest.battery_pct as number | null)}% · alt {num(latest.altitude as number | null)} m · speed {num(latest.ground_speed as number | null)} m/s</span>
          </div>

          <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-4">
            {FIELDS.map((f) => (
              <Panel key={f.key} title={f.label}>
                <LineChart data={hist.map((h) => ({ y: h[f.key as keyof typeof h] as number | null }))} color={f.color} unit={f.unit} height={100} />
              </Panel>
            ))}
          </div>

          <div className="grid gap-4 xl:grid-cols-2">
            <Panel title="Raw Latest Sample (sensor payloads)">
              {sensorsQ.data && Object.keys(sensorsQ.data).length ? (
                <pre className="max-h-80 overflow-auto rounded-xl bg-black/40 p-4 text-xs leading-relaxed text-zinc-300">{JSON.stringify(sensorsQ.data, null, 2)}</pre>
              ) : <Empty label="No sensor payload reported by this drone." />}
            </Panel>
            <Panel title="Recent Samples">
              <div className="max-h-80 overflow-auto">
                <table className="w-full text-left text-xs">
                  <thead className="sticky top-0 bg-[#141416] text-zinc-500">
                    <tr>{["Time", "Alt m", "Speed", "Batt %", "Signal", "GPS", "Mode"].map((h) => <th key={h} className="py-2 pr-3 font-medium">{h}</th>)}</tr>
                  </thead>
                  <tbody>
                    {hist.slice(-15).reverse().map((h, i) => (
                      <tr key={i} className="border-b border-white/5">
                        <td className="py-1.5 pr-3 text-zinc-400">{new Date(h.event_time).toLocaleTimeString()}</td>
                        <td className="py-1.5 pr-3">{num(h.altitude)}</td>
                        <td className="py-1.5 pr-3">{num(h.ground_speed)}</td>
                        <td className="py-1.5 pr-3">{num(h.battery_pct)}</td>
                        <td className="py-1.5 pr-3">{num(h.signal_strength)}</td>
                        <td className="py-1.5 pr-3">{h.gps_fix ?? "—"} ({h.satellites ?? "—"} sat)</td>
                        <td className="py-1.5 pr-3">{h.flight_mode ?? "—"}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                {!hist.length && <Empty label="No samples in this window." />}
              </div>
            </Panel>
          </div>
        </>
      )}
    </div>
  );
}
