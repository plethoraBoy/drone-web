"use client";

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Wrench, Plus, CalendarClock, BatteryCharging } from "lucide-react";
import { api } from "@/lib/api";
import { Panel, StatusBadge, Loading, ErrorState, Empty, PrimaryBtn, Field, inputCls } from "@/components/ui";

export default function MaintenancePage() {
  const qc = useQueryClient();
  const [form, setForm] = useState({ drone_id: "", title: "", record_type: "inspection", description: "", performed_by: "", next_due_date: "" });

  const maintQ = useQuery({ queryKey: ["maintenance"], queryFn: () => api.maintenance({ page_size: 100 }) });
  const dronesQ = useQuery({ queryKey: ["drones-all"], queryFn: () => api.drones({ page_size: 100 }) });

  const create = useMutation({
    mutationFn: () => api.createMaintenance({
      drone_id: form.drone_id,
      title: form.title,
      record_type: form.record_type,
      description: form.description,
      performed_by: form.performed_by,
      next_due_date: form.next_due_date || undefined,
    }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ["maintenance"] }); setForm({ ...form, title: "", description: "" }); },
  });

  if (maintQ.isLoading) return <Loading />;
  if (maintQ.error) return <ErrorState error={maintQ.error} onRetry={() => maintQ.refetch()} />;
  const data = maintQ.data!;

  return (
    <div className="space-y-4">
      <div>
        <h1 className="flex items-center gap-2 text-2xl font-semibold tracking-tight"><Wrench className="h-6 w-6 text-orange-400" /> Maintenance</h1>
        <p className="text-sm text-zinc-400">Service records, inspections, firmware updates, component and battery history.</p>
      </div>

      <div className="grid gap-4 xl:grid-cols-3">
        <Panel title="New Maintenance Record" icon={<Plus className="h-4 w-4 text-emerald-400" />}>
          <div className="space-y-3">
            <Field label="Drone">
              <select className={inputCls()} value={form.drone_id} onChange={(e) => setForm({ ...form, drone_id: e.target.value })}>
                <option value="">— select —</option>
                {(dronesQ.data?.items ?? []).map((d) => <option key={d.id} value={d.id}>{d.name} ({d.drone_code})</option>)}
              </select>
            </Field>
            <Field label="Title"><input className={inputCls()} value={form.title} onChange={(e) => setForm({ ...form, title: e.target.value })} placeholder="e.g. Motor 2 replacement" /></Field>
            <Field label="Type">
              <select className={inputCls()} value={form.record_type} onChange={(e) => setForm({ ...form, record_type: e.target.value })}>
                {["inspection", "service", "battery", "firmware", "component", "repair"].map((t) => <option key={t} value={t}>{t}</option>)}
              </select>
            </Field>
            <Field label="Performed by"><input className={inputCls()} value={form.performed_by} onChange={(e) => setForm({ ...form, performed_by: e.target.value })} /></Field>
            <Field label="Next due"><input className={inputCls()} type="date" value={form.next_due_date} onChange={(e) => setForm({ ...form, next_due_date: e.target.value })} /></Field>
            <Field label="Description"><textarea className={inputCls()} rows={3} value={form.description} onChange={(e) => setForm({ ...form, description: e.target.value })} /></Field>
            {create.isError && <p className="text-xs text-red-300">{(create.error as Error).message}</p>}
            <PrimaryBtn disabled={create.isPending || !form.drone_id || !form.title} onClick={() => create.mutate()}><Plus className="h-3.5 w-3.5" /> Record maintenance</PrimaryBtn>
          </div>
        </Panel>

        <Panel title="Scheduled Maintenance" icon={<CalendarClock className="h-4 w-4 text-amber-400" />}>
          <ul className="space-y-2">
            {data.schedules.map((s, i) => (
              <li key={i} className="rounded-xl bg-black/30 px-3 py-2.5 text-sm">
                <span className="font-medium">{String(s.title)}</span>
                <span className="block text-[11px] text-zinc-500">{String(s.drone_name)} · every {String(s.interval_days)} days · next due {String(s.next_due_date)}</span>
              </li>
            ))}
            {!data.schedules.length && <Empty label="No schedules configured." />}
          </ul>
        </Panel>

        <Panel title="Battery Records" icon={<BatteryCharging className="h-4 w-4 text-sky-400" />}>
          <ul className="space-y-2">
            {data.batteries.map((b, i) => (
              <li key={i} className="rounded-xl bg-black/30 px-3 py-2.5 text-sm">
                <span className="font-medium">{String(b.drone_name)}</span>
                <span className="block text-[11px] text-zinc-500">
                  SN {String(b.battery_serial || "—")} · {String(b.cycles)} cycles · health {b.health_pct !== null && b.health_pct !== undefined ? `${String(b.health_pct)}%` : "—"}
                </span>
              </li>
            ))}
            {!data.batteries.length && <Empty label="No battery service records yet." />}
          </ul>
        </Panel>
      </div>

      <Panel title="Maintenance History" className="!p-0 overflow-hidden">
        {data.items.length ? (
          <div className="overflow-x-auto">
            <table className="w-full min-w-[760px] text-left text-sm">
              <thead className="border-b border-white/10 bg-white/[0.02] text-[11px] uppercase tracking-wider text-zinc-500">
                <tr>{["Date", "Drone", "Type", "Title", "By", "Next due", "Status"].map((h) => <th key={h} className="px-4 py-3 font-medium">{h}</th>)}</tr>
              </thead>
              <tbody>
                {data.items.map((m) => (
                  <tr key={m.id as string} className="border-b border-white/5">
                    <td className="px-4 py-3 text-zinc-400">{String(m.performed_at)}</td>
                    <td className="px-4 py-3">{String(m.drone_name)}</td>
                    <td className="px-4 py-3 capitalize text-zinc-300">{String(m.record_type)}</td>
                    <td className="px-4 py-3">{String(m.title)}</td>
                    <td className="px-4 py-3 text-zinc-400">{String(m.performed_by || "—")}</td>
                    <td className="px-4 py-3 text-zinc-400">{String(m.next_due_date ?? "—")}</td>
                    <td className="px-4 py-3"><StatusBadge status={String(m.status)} /></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : <Empty label="No maintenance records yet." />}
      </Panel>
    </div>
  );
}
