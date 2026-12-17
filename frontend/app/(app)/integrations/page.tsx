"use client";

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plug, Plus, RefreshCw, FlaskConical } from "lucide-react";
import { api } from "@/lib/api";
import { Panel, StatusBadge, Loading, ErrorState, Empty, PrimaryBtn, GhostBtn, Field, inputCls, fmtDate } from "@/components/ui";

export default function IntegrationsPage() {
  const qc = useQueryClient();
  const [form, setForm] = useState({ name: "", protocol: "mavlink", endpoint: "", supported_devices: "" });
  const [showForm, setShowForm] = useState(false);
  const [testResult, setTestResult] = useState<Record<string, string> | null>(null);

  const listQ = useQuery({ queryKey: ["integrations"], queryFn: () => api.integrations(), refetchInterval: 15000 });

  const create = useMutation({
    mutationFn: () => api.createIntegration(form),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ["integrations"] }); setShowForm(false); setForm({ name: "", protocol: "mavlink", endpoint: "", supported_devices: "" }); },
  });

  const test = useMutation({
    mutationFn: (id: string) => api.testIntegration(id),
    onSuccess: (res) => { setTestResult(res as Record<string, string>); qc.invalidateQueries({ queryKey: ["integrations"] }); },
  });

  if (listQ.isLoading) return <Loading />;
  if (listQ.error) return <ErrorState error={listQ.error} onRetry={() => listQ.refetch()} />;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2 text-2xl font-semibold tracking-tight"><Plug className="h-6 w-6 text-orange-400" /> Integrations</h1>
          <p className="text-sm text-zinc-400">Drone connection adapters. An adapter only shows CONNECTED when a real link (or the simulator worker) is verified.</p>
        </div>
        <PrimaryBtn onClick={() => setShowForm(!showForm)}><Plus className="h-4 w-4" /> Add Adapter</PrimaryBtn>
      </div>

      {showForm && (
        <Panel title="Register Adapter">
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <Field label="Name"><input className={inputCls()} value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="Site PX4 Link" /></Field>
            <Field label="Protocol">
              <select className={inputCls()} value={form.protocol} onChange={(e) => setForm({ ...form, protocol: e.target.value })}>
                <option value="simulation">Simulation</option>
                <option value="mavlink">MAVLink (PX4 / ArduPilot)</option>
                <option value="px4">PX4</option>
                <option value="ardupilot">ArduPilot</option>
                <option value="vendor">Vendor SDK (official)</option>
              </select>
            </Field>
            <Field label="Endpoint (host:port / URL)"><input className={inputCls()} value={form.endpoint} onChange={(e) => setForm({ ...form, endpoint: e.target.value })} placeholder="192.168.1.50:14550" /></Field>
            <Field label="Supported devices"><input className={inputCls()} value={form.supported_devices} onChange={(e) => setForm({ ...form, supported_devices: e.target.value })} placeholder="PX4-based survey drones" /></Field>
          </div>
          <p className="mt-2 text-[11px] text-zinc-500">Credentials are never sent to or stored in the browser. Configure vendor credentials server-side (see docs/DRONE_INTEGRATION_GUIDE.md).</p>
          {create.isError && <p className="mt-2 text-xs text-red-300">{(create.error as Error).message}</p>}
          <div className="mt-3 flex gap-2">
            <PrimaryBtn disabled={create.isPending || !form.name} onClick={() => create.mutate()}>Register adapter</PrimaryBtn>
            <GhostBtn onClick={() => setShowForm(false)}>Cancel</GhostBtn>
          </div>
        </Panel>
      )}

      {testResult && (
        <div className="rounded-2xl border border-sky-400/30 bg-sky-400/10 px-4 py-3 text-sm text-sky-100">
          <span className="font-semibold">Last test:</span> {testResult.detail} <span className="text-sky-300">(status {testResult.status})</span>
        </div>
      )}

      <div className="grid gap-3 lg:grid-cols-2">
        {(listQ.data ?? []).map((i) => (
          <div key={i.id as string} className="rounded-2xl border border-white/10 bg-white/[0.04] p-4">
            <div className="flex items-start justify-between gap-2">
              <div>
                <h3 className="font-semibold">{String(i.name)}</h3>
                <p className="text-xs text-zinc-500">{String(i.protocol)} · {String(i.endpoint || "no endpoint configured")}</p>
              </div>
              <StatusBadge status={String(i.status)} />
            </div>
            <dl className="mt-3 grid grid-cols-2 gap-2 text-xs">
              <div className="rounded-lg bg-black/30 px-3 py-2"><dt className="text-zinc-500">Supported devices</dt><dd className="mt-0.5 text-zinc-200">{String(i.supported_devices || "—")}</dd></div>
              <div className="rounded-lg bg-black/30 px-3 py-2"><dt className="text-zinc-500">Last heartbeat</dt><dd className="mt-0.5 text-zinc-200">{i.last_heartbeat_at ? fmtDate(i.last_heartbeat_at as string) : "—"}</dd></div>
              <div className="rounded-lg bg-black/30 px-3 py-2"><dt className="text-zinc-500">Last successful sync</dt><dd className="mt-0.5 text-zinc-200">{i.last_sync_at ? fmtDate(i.last_sync_at as string) : "never"}</dd></div>
              <div className="rounded-lg bg-black/30 px-3 py-2"><dt className="text-zinc-500">Last error</dt><dd className="mt-0.5 text-zinc-200">{String(i.last_error || "—")}</dd></div>
            </dl>
            <div className="mt-3 flex gap-2">
              <GhostBtn disabled={test.isPending} onClick={() => test.mutate(i.id as string)}><FlaskConical className="h-3.5 w-3.5" /> Test connection</GhostBtn>
              <GhostBtn onClick={() => listQ.refetch()}><RefreshCw className="h-3.5 w-3.5" /> Refresh</GhostBtn>
            </div>
          </div>
        ))}
        {!(listQ.data ?? []).length && <Panel><Empty label="No integrations registered." /></Panel>}
      </div>

      <Panel title="Adapter Architecture">
        <p className="text-sm leading-relaxed text-zinc-400">
          All adapters implement one Rust trait (<code className="text-zinc-200">DroneAdapter</code>): connect, capabilities, telemetry, position, connection status, authorized commands, command status and flight logs.
          The <strong className="text-zinc-200">SimulationAdapter</strong> runs in the telemetry service and emits clearly labelled synthetic data.
          The <strong className="text-zinc-200">MAVLink adapter</strong> (PX4/ArduPilot) stays DISCONNECTED/NOT_CONFIGURED until a real endpoint is reachable — commands to physical drones are rejected, never faked.
          Vendor SDKs plug in behind the same trait without touching business services.
        </p>
      </Panel>
    </div>
  );
}
