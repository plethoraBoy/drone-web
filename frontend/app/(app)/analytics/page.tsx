"use client";

import { useQuery } from "@tanstack/react-query";
import { BarChart3, Download, FileText } from "lucide-react";
import { api } from "@/lib/api";
import { useAuthStore } from "@/stores/auth";
import { Panel, Loading, ErrorState, Empty, GhostBtn, StatusBadge, BatteryBar } from "@/components/ui";
import { BarChart, Donut } from "@/components/Charts";

export default function AnalyticsPage() {
  const token = useAuthStore((s) => s.accessToken);
  const dashQ = useQuery({ queryKey: ["dashboard"], queryFn: () => api.dashboard(), refetchInterval: 15000 });
  const missionsQ = useQuery({ queryKey: ["missions-all"], queryFn: () => api.missions({ page_size: 100 }) });

  if (dashQ.isLoading) return <Loading label="Crunching fleet analytics…" />;
  if (dashQ.error) return <ErrorState error={dashQ.error} onRetry={() => dashQ.refetch()} />;
  const d = dashQ.data!;
  const healthColors: Record<string, string> = { HEALTHY: "#4ade80", WARNING: "#fbbf24", CRITICAL: "#f87171", UNKNOWN: "#71717a" };

  const cards = [
    ["Total drones", d.total_drones],
    ["Online / In flight", `${d.online} / ${d.in_flight}`],
    ["Total flight hours", d.total_flight_hours.toFixed(1)],
    ["Total missions", d.total_missions],
    ["Completed", d.completed_missions],
    ["Failed", d.failed_missions],
    ["Completion rate", `${(d.mission_completion_rate * 100).toFixed(0)}%`],
    ["Needs maintenance", d.maintenance_required],
  ] as const;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2 text-2xl font-semibold tracking-tight"><BarChart3 className="h-6 w-6 text-orange-400" /> Analytics & Reports</h1>
          <p className="text-sm text-zinc-400">Utilization, mission performance, battery health and fleet trends — computed from your operational data.</p>
        </div>
        <div className="flex gap-2">
          <a href={api.exportUrl()} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1.5 rounded-lg border border-white/15 bg-white/5 px-3 py-1.5 text-xs hover:bg-white/10">
            <Download className="h-3.5 w-3.5" /> Export fleet CSV
          </a>
          <GhostBtn onClick={() => window.print()}><FileText className="h-3.5 w-3.5" /> Print / PDF (browser)</GhostBtn>
        </div>
      </div>

      <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
        {cards.map(([label, value]) => (
          <div key={label} className="rounded-2xl border border-white/10 bg-white/[0.04] p-4">
            <p className="text-[11px] font-medium uppercase tracking-wider text-zinc-400">{label}</p>
            <p className="mt-1 text-2xl font-semibold">{value}</p>
          </div>
        ))}
      </div>

      <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
        <Panel title="Flight Sessions per Day (30d)">
          <BarChart data={d.activity_30d.map((a) => ({ label: a.day, value: a.flights }))} />
        </Panel>
        <Panel title="Fleet Health Distribution">
          <Donut segments={d.health_distribution.map((h) => ({ label: h.label, value: h.value, color: healthColors[h.label] ?? "#a1a1aa" }))} />
        </Panel>
        <Panel title="Battery Utilization by Drone">
          <ul className="space-y-2">
            {d.battery_fleet.map((b) => (
              <li key={b.drone_code} className="flex items-center justify-between gap-2 text-xs">
                <span className="text-zinc-300">{b.drone_code}</span>
                <span className="text-zinc-500">{b.status}</span>
                <BatteryBar pct={b.battery_pct} />
              </li>
            ))}
            {!d.battery_fleet.length && <Empty label="No telemetry yet." />}
          </ul>
        </Panel>
      </div>

      <div className="grid gap-4 xl:grid-cols-2">
        <Panel title="Mission Performance">
          <ul className="space-y-2">
            {(missionsQ.data?.items ?? []).slice(0, 10).map((m) => (
              <li key={m.id} className="flex items-center justify-between rounded-lg bg-black/30 px-3 py-2 text-sm">
                <span className="truncate">{m.name}</span>
                <StatusBadge status={m.status} />
              </li>
            ))}
            {missionsQ.isLoading ? <Loading /> : !(missionsQ.data?.items ?? []).length && <Empty label="No missions yet." />}
          </ul>
        </Panel>
        <Panel title="Export & Method">
          <div className="space-y-3 text-sm text-zinc-400">
            <p><span className="text-zinc-200 font-medium">CSV export</span> downloads the current fleet register (status, health, battery, last seen) from <code className="text-zinc-300">GET /analytics/export.csv</code> and is audit-logged.</p>
            <p><span className="text-zinc-200 font-medium">Token for direct API access:</span> {token ? token.slice(0, 18) + "…" : "—"} (use the gateway at /api/v1 with your bearer token).</p>
            <p>Numbers here are live aggregates over Postgres — flight sessions, missions, drones and telemetry. No values are fabricated; empty series stay empty.</p>
          </div>
        </Panel>
      </div>
    </div>
  );
}
