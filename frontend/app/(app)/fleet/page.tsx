"use client";

import { Suspense, useMemo, useState } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useRouter, useSearchParams } from "next/navigation";
import Link from "next/link";
import { Plus, Search, Trash2, Pencil, Eye } from "lucide-react";
import { api } from "@/lib/api";
import { Panel, StatusBadge, SimBadge, BatteryBar, Loading, ErrorState, Empty, PrimaryBtn, GhostBtn, Field, inputCls, fmtAge } from "@/components/ui";
import type { Drone } from "@/lib/types";

const emptyForm = {
  drone_code: "", serial_number: "", name: "", manufacturer: "", model: "", category: "multi-rotor",
  firmware_version: "", integration_type: "MANUAL", registration_number: "",
  // Pixhawk profile fields (stored under hardware.pixhawk)
  px_standard: "v6X", px_board: "", px_connector: "", px_payload_port: "",
  px_smart_battery: false, px_battery_cells: "", px_battery_capacity_mah: "", px_battery_chemistry: "LiPo",
  // ArduPilot profile fields (stored under hardware.ardupilot)
  ap_vehicle: "Copter", ap_frame: "",
};

type DroneForm = typeof emptyForm;

function pixhawkHardware(form: DroneForm, existing?: Record<string, unknown>): Record<string, unknown> {
  const prev = (existing?.pixhawk ?? {}) as Record<string, unknown>;
  const prevBus = (prev.payload_bus ?? {}) as Record<string, unknown>;
  const prevBatt = (prev.smart_battery ?? {}) as Record<string, unknown>;
  return {
    pixhawk: {
      autopilot: { standard: form.px_standard, board: form.px_board, connector: form.px_connector, bus: "CAN" },
      payload_bus: { ...prevBus, port: form.px_payload_port },
      smart_battery: {
        ...prevBatt,
        present: form.px_smart_battery,
        chemistry: form.px_battery_chemistry,
        cells: Number(form.px_battery_cells) || 0,
        capacity_mah: Number(form.px_battery_capacity_mah) || 0,
      },
    },
  };
}

function FleetInner() {
  const router = useRouter();
  const searchParams = useSearchParams();
  const qc = useQueryClient();
  const [q, setQ] = useState(searchParams.get("q") ?? "");
  const [status, setStatus] = useState("");
  const [page, setPage] = useState(1);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [modal, setModal] = useState<null | { mode: "create" | "edit"; drone?: Drone }>(null);
  const [form, setForm] = useState(emptyForm);

  const listQ = useQuery({
    queryKey: ["drones", q, status, page],
    queryFn: () => api.drones({ q, status, page, page_size: 25 }),
    // Pixhawk hardware auto-registers when its bridge connects — keep the
    // fleet list fresh so newly connected vehicles appear without a reload.
    refetchInterval: 10000,
  });

  const save = useMutation({
    mutationFn: async () => {
      const { px_standard, px_board, px_connector, px_payload_port, px_smart_battery, px_battery_cells, px_battery_capacity_mah, px_battery_chemistry, ap_vehicle, ap_frame, ...base } = form;
      const prevHw = (modal?.drone?.hardware ?? {}) as Record<string, unknown>;
      const hardware = {
        ...prevHw,
        ...pixhawkHardware(form, prevHw),
        ...((prevHw.ardupilot as Record<string, unknown> | undefined) || form.integration_type === "ARDUPILOT"
          ? { ardupilot: { ...((prevHw.ardupilot ?? {}) as Record<string, unknown>), vehicle: ap_vehicle, frame: ap_frame } }
          : {}),
      };
      const body = { ...base, hardware };
      if (modal?.mode === "edit" && modal.drone) return api.patchDrone(modal.drone.id, body);
      return api.createDrone(body);
    },
    onSuccess: () => { qc.invalidateQueries({ queryKey: ["drones"] }); setModal(null); },
  });

  const archive = useMutation({
    mutationFn: (id: string) => api.archiveDrone(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["drones"] }),
  });

  const drones = useMemo(() => listQ.data?.items ?? [], [listQ.data]);
  const total = listQ.data?.total ?? 0;
  const pages = Math.max(1, Math.ceil(total / 25));

  const toggle = (id: string) => setSelected((s) => { const n = new Set(s); n.has(id) ? n.delete(id) : n.add(id); return n; });

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">Drone Fleet</h1>
          <p className="text-sm text-zinc-400">{total} registered drones in your organization · Pixhawk hardware appears here automatically when its bridge connects</p>
        </div>
        <PrimaryBtn onClick={() => { setForm(emptyForm); setModal({ mode: "create" }); }}><Plus className="h-4 w-4" /> Add Drone</PrimaryBtn>
      </div>

      <Panel>
        <div className="flex flex-wrap gap-3">
          <div className="relative min-w-[220px] flex-1">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-zinc-500" />
            <input value={q} onChange={(e) => { setQ(e.target.value); setPage(1); }} placeholder="Search name, code, serial, manufacturer, model…" className={`${inputCls()} pl-9`} />
          </div>
          <select value={status} onChange={(e) => { setStatus(e.target.value); setPage(1); }} className="rounded-lg border border-white/10 bg-black/40 px-3 py-2 text-sm outline-none">
            <option value="">All statuses</option>
            {["ONLINE", "OFFLINE", "IN_FLIGHT", "MAINTENANCE"].map((s) => <option key={s} value={s}>{s.replaceAll("_", " ")}</option>)}
          </select>
          {selected.size > 0 && (
            <div className="flex items-center gap-2">
              <span className="text-xs text-zinc-400">{selected.size} selected</span>
              <GhostBtn onClick={() => { selected.forEach((id) => archive.mutate(id)); setSelected(new Set()); }}>
                <Trash2 className="h-3.5 w-3.5" /> Archive selected
              </GhostBtn>
            </div>
          )}
        </div>
      </Panel>

      {listQ.isLoading ? <Loading /> : listQ.error ? <ErrorState error={listQ.error} onRetry={() => listQ.refetch()} /> : (
        <Panel className="!p-0 overflow-hidden">
          {drones.length ? (
            <div className="overflow-x-auto">
              <table className="w-full min-w-[980px] text-left text-sm">
                <thead className="border-b border-white/10 bg-white/[0.02] text-[11px] uppercase tracking-wider text-zinc-500">
                  <tr>
                    <th className="px-4 py-3"><input type="checkbox" onChange={(e) => setSelected(e.target.checked ? new Set(drones.map((d) => d.id)) : new Set())} /></th>
                    {["Drone", "Manufacturer / Model", "Status", "Battery", "Last Location", "Last Seen", "Health", "Actions"].map((h) => <th key={h} className="px-4 py-3 font-medium">{h}</th>)}
                  </tr>
                </thead>
                <tbody>
                  {drones.map((d) => (
                    <tr key={d.id} className="border-b border-white/5 hover:bg-white/[0.03]">
                      <td className="px-4 py-3"><input type="checkbox" checked={selected.has(d.id)} onChange={() => toggle(d.id)} /></td>
                      <td className="px-4 py-3">
                        <Link href={`/drones/${d.id}`} className="flex items-center gap-2 font-medium hover:text-orange-300">
                          {d.name} {d.integration_type === "SIMULATION" && <SimBadge />}
                        </Link>
                        <span className="text-[11px] text-zinc-500">{d.drone_code} · SN {d.serial_number}</span>
                      </td>
                      <td className="px-4 py-3 text-zinc-300">{d.manufacturer}<br /><span className="text-[11px] text-zinc-500">{d.model}</span></td>
                      <td className="px-4 py-3"><StatusBadge status={d.status} /></td>
                      <td className="px-4 py-3"><BatteryBar pct={d.battery_pct} /></td>
                      <td className="px-4 py-3 text-xs text-zinc-400">{d.last_lat !== null ? `${d.last_lat.toFixed(4)}, ${d.last_lng?.toFixed(4)}` : "—"}</td>
                      <td className="px-4 py-3 text-xs text-zinc-400">{fmtAge(d.last_seen_at)}</td>
                      <td className="px-4 py-3"><StatusBadge status={d.health_status} /></td>
                      <td className="px-4 py-3">
                        <div className="flex gap-1">
                          <button title="View details" onClick={() => router.push(`/drones/${d.id}`)} className="rounded-lg p-1.5 text-zinc-400 hover:bg-white/10 hover:text-white"><Eye className="h-4 w-4" /></button>
                          <button title="Edit" onClick={() => {
                            const px = (d.hardware?.pixhawk ?? {}) as Record<string, unknown>;
                            const ap = (px.autopilot ?? {}) as Record<string, unknown>;
                            const bus = (px.payload_bus ?? {}) as Record<string, unknown>;
                            const batt = (px.smart_battery ?? {}) as Record<string, unknown>;
                            const apProf = (d.hardware?.ardupilot ?? {}) as Record<string, unknown>;
                            setForm({
                              drone_code: d.drone_code, serial_number: d.serial_number, name: d.name, manufacturer: d.manufacturer, model: d.model, category: d.category, firmware_version: d.firmware_version, integration_type: d.integration_type, registration_number: d.registration_number,
                              px_standard: String(ap.standard ?? "v6X"), px_board: String(ap.board ?? ""), px_connector: String(ap.connector ?? ""), px_payload_port: String(bus.port ?? ""),
                              px_smart_battery: batt.present === true, px_battery_cells: batt.cells ? String(batt.cells) : "", px_battery_capacity_mah: batt.capacity_mah ? String(batt.capacity_mah) : "", px_battery_chemistry: String(batt.chemistry ?? "LiPo"),
                              ap_vehicle: String(apProf.vehicle ?? "Copter"), ap_frame: String(apProf.frame ?? ""),
                            });
                            setModal({ mode: "edit", drone: d });
                          }} className="rounded-lg p-1.5 text-zinc-400 hover:bg-white/10 hover:text-white"><Pencil className="h-4 w-4" /></button>
                          <button title="Archive" onClick={() => { if (confirm(`Archive drone ${d.name}? It will be removed from the active fleet.`)) archive.mutate(d.id); }} className="rounded-lg p-1.5 text-zinc-400 hover:bg-red-400/10 hover:text-red-300"><Trash2 className="h-4 w-4" /></button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <Empty label="No drones match. Register a drone or adjust filters." />
          )}
          <div className="flex items-center justify-between border-t border-white/10 px-4 py-3 text-xs text-zinc-400">
            <span>Page {page} of {pages} · {total} drones</span>
            <div className="flex gap-2">
              <GhostBtn disabled={page <= 1} onClick={() => setPage(page - 1)}>Previous</GhostBtn>
              <GhostBtn disabled={page >= pages} onClick={() => setPage(page + 1)}>Next</GhostBtn>
            </div>
          </div>
        </Panel>
      )}

      {modal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm" onClick={() => setModal(null)}>
          <div className="max-h-[90vh] w-full max-w-lg overflow-y-auto rounded-3xl border border-white/10 bg-[#121214] p-6" onClick={(e) => e.stopPropagation()}>
            <h2 className="text-lg font-semibold">{modal.mode === "create" ? "Register Drone" : "Edit Drone"}</h2>
            <div className="mt-4 grid gap-3 sm:grid-cols-2">
              <Field label="Drone ID (code)"><input className={inputCls()} value={form.drone_code} disabled={modal.mode === "edit"} onChange={(e) => setForm({ ...form, drone_code: e.target.value })} placeholder="DRN-001" /></Field>
              <Field label="Serial Number"><input className={inputCls()} value={form.serial_number} disabled={modal.mode === "edit"} onChange={(e) => setForm({ ...form, serial_number: e.target.value })} placeholder="SN-…" /></Field>
              <Field label="Name"><input className={inputCls()} value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="Survey Hawk 1" /></Field>
              <Field label="Category"><input className={inputCls()} value={form.category} onChange={(e) => setForm({ ...form, category: e.target.value })} /></Field>
              <Field label="Manufacturer"><input className={inputCls()} value={form.manufacturer} onChange={(e) => setForm({ ...form, manufacturer: e.target.value })} placeholder="DJI" /></Field>
              <Field label="Model"><input className={inputCls()} value={form.model} onChange={(e) => setForm({ ...form, model: e.target.value })} placeholder="Matrice 350 RTK" /></Field>
              <Field label="Firmware"><input className={inputCls()} value={form.firmware_version} onChange={(e) => setForm({ ...form, firmware_version: e.target.value })} /></Field>
              <Field label="Registration No."><input className={inputCls()} value={form.registration_number} onChange={(e) => setForm({ ...form, registration_number: e.target.value })} /></Field>
              <Field label="Integration Type">
                <select className={inputCls()} value={form.integration_type} onChange={(e) => setForm({ ...form, integration_type: e.target.value })}>
                  <option value="MANUAL">Manual (no live link)</option>
                  <option value="SIMULATION">Simulation (labelled synthetic)</option>
                  <option value="MAVLINK">MAVLink</option>
                  <option value="PX4">PX4 (Pixhawk FMU)</option>
                  <option value="PIXHAWK">Pixhawk FMU (onboard standard)</option>
                  <option value="ARDUPILOT">ArduPilot</option>
                </select>
              </Field>
            </div>
            {(["PX4", "PIXHAWK", "MAVLINK"].includes(form.integration_type)) && (
              <div className="mt-4 rounded-2xl border border-white/10 bg-white/[0.03] p-3">
                <p className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-zinc-400">Pixhawk profile (declared hardware)</p>
                <div className="grid gap-3 sm:grid-cols-2">
                  <Field label="Autopilot standard">
                    <select className={inputCls()} value={form.px_standard} onChange={(e) => setForm({ ...form, px_standard: e.target.value })}>
                      {["v6X", "v5X", "v6C", "v6U", "custom"].map((s) => <option key={s} value={s}>{s}</option>)}
                    </select>
                  </Field>
                  <Field label="FMU board"><input className={inputCls()} value={form.px_board} onChange={(e) => setForm({ ...form, px_board: e.target.value })} placeholder="e.g. Cube Orange, Pixhawk 6X" /></Field>
                  <Field label="FMU connector"><input className={inputCls()} value={form.px_connector} onChange={(e) => setForm({ ...form, px_connector: e.target.value })} placeholder="e.g. JST-GH" /></Field>
                  <Field label="Payload bus port"><input className={inputCls()} value={form.px_payload_port} onChange={(e) => setForm({ ...form, px_payload_port: e.target.value })} placeholder="e.g. PAY1" /></Field>
                  <label className="flex items-center gap-2 text-sm text-zinc-300">
                    <input type="checkbox" checked={form.px_smart_battery} onChange={(e) => setForm({ ...form, px_smart_battery: e.target.checked })} />
                    Smart battery (BMU)
                  </label>
                  {form.px_smart_battery && (
                    <>
                      <Field label="Battery chemistry"><input className={inputCls()} value={form.px_battery_chemistry} onChange={(e) => setForm({ ...form, px_battery_chemistry: e.target.value })} placeholder="LiPo" /></Field>
                      <Field label="Cells (S)"><input className={inputCls()} type="number" min={1} max={32} value={form.px_battery_cells} onChange={(e) => setForm({ ...form, px_battery_cells: e.target.value })} placeholder="6" /></Field>
                      <Field label="Capacity (mAh)"><input className={inputCls()} type="number" min={0} value={form.px_battery_capacity_mah} onChange={(e) => setForm({ ...form, px_battery_capacity_mah: e.target.value })} placeholder="16000" /></Field>
                    </>
                  )}
                </div>
                <p className="mt-2 text-[11px] text-zinc-500">Payload devices (cameras, gimbals, actuators) are declared per component in the drone&apos;s Hardware profile; capabilities follow what is declared.</p>
              </div>
            )}
            {form.integration_type === "ARDUPILOT" && (
              <div className="mt-4 rounded-2xl border border-white/10 bg-white/[0.03] p-3">
                <p className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-zinc-400">ArduPilot vehicle</p>
                <div className="grid gap-3 sm:grid-cols-2">
                  <Field label="Vehicle type">
                    <select className={inputCls()} value={form.ap_vehicle} onChange={(e) => setForm({ ...form, ap_vehicle: e.target.value })}>
                      {["Copter", "Plane", "Rover", "Sub", "Boat", "AntennaTracker", "Blimp", "Helicopter", "QuadPlane", "Tailsitter"].map((v) => <option key={v} value={v}>{v}</option>)}
                    </select>
                  </Field>
                  <Field label="Frame"><input className={inputCls()} value={form.ap_frame} onChange={(e) => setForm({ ...form, ap_frame: e.target.value })} placeholder="e.g. X4, quadplane, tradheli" /></Field>
                </div>
                <p className="mt-2 text-[11px] text-zinc-500">Vehicle type drives ArduPilot flight-mode names. Payload devices and smart battery can be declared under the Pixhawk-style payload profile or per component below.</p>
              </div>
            )}
            <p className="mt-3 text-[11px] text-zinc-500">Only capabilities declared for this drone will be shown as supported. Physical adapters require a configured endpoint under Integrations.</p>
            {save.isError && <p className="mt-3 text-xs text-red-300">{(save.error as Error).message}</p>}
            <div className="mt-5 flex justify-end gap-2">
              <GhostBtn onClick={() => setModal(null)}>Cancel</GhostBtn>
              <PrimaryBtn disabled={save.isPending || !form.name} onClick={() => save.mutate()}>{save.isPending ? "Saving…" : modal.mode === "create" ? "Register drone" : "Save changes"}</PrimaryBtn>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

export default function FleetPage() {
  return (
    <Suspense fallback={<Loading />}>
      <FleetInner />
    </Suspense>
  );
}
