"use client";

import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plus, Send, CheckCircle2, XCircle, Play, Pause, Ban, Copy, ShieldCheck, Trash2, MapPin, Upload } from "lucide-react";
import { api } from "@/lib/api";
import { Panel, StatusBadge, Loading, ErrorState, Empty, PrimaryBtn, GhostBtn, Field, inputCls, fmtDate } from "@/components/ui";
import FleetMap from "@/components/FleetMap";
import type { Mission, Waypoint } from "@/lib/types";
import { useAuthStore } from "@/stores/auth";

interface DraftWp { lat: number; lng: number; altitude_m: number }

/// Polls the MAVLink upload state for one mission until it reaches a terminal
/// state (the bridge mirrors progress into Redis). Rendered only for missions
/// the operator has actually uploaded in this session.
function UploadStatus({ missionId }: { missionId: string }) {
  const q = useQuery({
    queryKey: ["mission-upload", missionId],
    queryFn: () => api.missionUploadStatus(missionId),
    refetchInterval: (query) => {
      const state = String((query.state.data as Record<string, unknown> | undefined)?.state ?? "");
      return ["QUEUED", "UPLOADING"].includes(state) ? 2000 : false;
    },
  });
  const st = (q.data ?? {}) as Record<string, unknown>;
  if (!st.state || st.state === "NONE") return null;
  const tone = st.state === "ACCEPTED" ? "border-emerald-400/30 bg-emerald-400/10 text-emerald-200"
    : ["REJECTED", "TIMEOUT", "ABORTED"].includes(String(st.state)) ? "border-red-400/30 bg-red-400/10 text-red-200"
    : "border-white/10 bg-black/30 text-zinc-300";
  return (
    <div className={`mt-2 rounded-lg border px-2.5 py-1.5 text-[11px] ${tone}`}>
      <span className="font-semibold uppercase tracking-wider">MAVLink upload:</span>{" "}
      {String(st.state)}{st.total ? ` (${st.sent ?? 0}/${st.total})` : ""}{st.message ? ` · ${String(st.message)}` : ""}
    </div>
  );
}

export default function MissionsPage() {
  const qc = useQueryClient();
  const role = useAuthStore((s) => s.role);
  const canApprove = ["organization_admin", "fleet_manager", "platform_super_admin"].includes(role ?? "");
  const [statusFilter, setStatusFilter] = useState("");
  const [editing, setEditing] = useState<Mission | null>(null);
  const [showEditor, setShowEditor] = useState(false);
  const [form, setForm] = useState({ name: "", description: "", drone_id: "", launch_lat: "51.5074", launch_lng: "-0.1278", landing_lat: "", landing_lng: "" });
  const [wps, setWps] = useState<DraftWp[]>([
    { lat: 51.5105, lng: -0.1200, altitude_m: 60 },
    { lat: 51.5140, lng: -0.1120, altitude_m: 70 },
    { lat: 51.5090, lng: -0.1040, altitude_m: 55 },
  ]);
  const [validation, setValidation] = useState<Record<string, unknown> | null>(null);
  const [uploadedIds, setUploadedIds] = useState<Record<string, boolean>>({});
  const [base, setBase] = useState<"street" | "satellite">("street");

  const listQ = useQuery({ queryKey: ["missions", statusFilter], queryFn: () => api.missions({ status: statusFilter, page_size: 50 }) });
  const dronesQ = useQuery({ queryKey: ["drones-all"], queryFn: () => api.drones({ page_size: 100 }) });
  const fencesQ = useQuery({ queryKey: ["geofences"], queryFn: () => api.geofences() });
  const trackQ = useQuery({ queryKey: ["tracking"], queryFn: () => api.trackingFleet(), refetchInterval: 10000 });

  const invalidate = () => qc.invalidateQueries({ queryKey: ["missions"] });

  const save = useMutation({
    mutationFn: async () => {
      const body = {
        name: form.name,
        description: form.description,
        drone_id: form.drone_id || undefined,
        launch_lat: Number(form.launch_lat) || undefined,
        launch_lng: Number(form.launch_lng) || undefined,
        landing_lat: form.landing_lat ? Number(form.landing_lat) : undefined,
        landing_lng: form.landing_lng ? Number(form.landing_lng) : undefined,
        waypoints: wps.map((w) => ({ lat: w.lat, lng: w.lng, altitude_m: w.altitude_m })),
      };
      if (editing) return api.patchMission(editing.id, body);
      return api.createMission(body);
    },
    onSuccess: (res: unknown) => {
      invalidate();
      const m = res as Mission;
      setShowEditor(false);
      setEditing(null);
      setValidation(null);
      if (m?.id) qc.invalidateQueries({ queryKey: ["mission", m.id] });
    },
  });

  const act = useMutation({
    mutationFn: async (v: { kind: string; id: string }) => {
      switch (v.kind) {
        case "validate": return api.validateMission(v.id);
        case "submit": return api.submitMission(v.id);
        case "approve": return api.approveMission(v.id, "APPROVED");
        case "reject": return api.approveMission(v.id, "REJECTED");
        case "execute": return api.executeMission(v.id);
        case "pause": return api.pauseMission(v.id);
        case "cancel": return api.cancelMission(v.id);
        case "complete": return api.completeMission(v.id);
        case "upload": return api.uploadMission(v.id);
        case "duplicate": return api.duplicateMission(v.id);
        default: throw new Error("unknown");
      }
    },
    onSuccess: (res, v) => {
      invalidate();
      if (v.kind === "validate") setValidation((res as { result: Record<string, unknown> }).result);
      if (v.kind === "upload") setUploadedIds((prev) => ({ ...prev, [v.id]: true }));
    },
  });

  const openCreate = () => {
    setEditing(null);
    setForm({ name: "", description: "", drone_id: dronesQ.data?.items[0]?.id ?? "", launch_lat: "51.5074", launch_lng: "-0.1278", landing_lat: "", landing_lng: "" });
    setWps([{ lat: 51.5105, lng: -0.12, altitude_m: 60 }, { lat: 51.514, lng: -0.112, altitude_m: 70 }]);
    setValidation(null);
    setShowEditor(true);
  };

  const openEdit = async (m0: Mission) => {
    const m = (await api.mission(m0.id).catch(() => m0)) as Mission;
    setEditing(m);
    setForm({
      name: m.name, description: m.description, drone_id: m.drone_id ?? "",
      launch_lat: String(m.launch_lat ?? 51.5074), launch_lng: String(m.launch_lng ?? -0.1278),
      landing_lat: m.landing_lat !== null ? String(m.landing_lat) : "", landing_lng: m.landing_lng !== null ? String(m.landing_lng) : "",
    });
    setWps((m.waypoints ?? []).map((w: Waypoint) => ({ lat: w.lat, lng: w.lng, altitude_m: w.altitude_m })));
    setValidation(null);
    setShowEditor(true);
  };

  const fences = (fencesQ.data ?? []).map((f) => ({ center_lat: f.center_lat as number, center_lng: f.center_lng as number, radius_m: f.radius_m as number, name: f.name as string }));
  const missions = listQ.data?.items ?? [];
  const selectedDrone = useMemo(() => (trackQ.data ?? []).find((d) => d.id === form.drone_id), [trackQ.data, form.drone_id]);
  const droneById = useMemo(() => new Map((dronesQ.data?.items ?? []).map((d) => [d.id, d])), [dronesQ.data]);
  const canUpload = (m: Mission) => {
    const d = m.drone_id ? droneById.get(m.drone_id) : undefined;
    return Boolean(d && ["MAVLINK", "PX4", "ARDUPILOT"].includes(d.integration_type) && ["APPROVED", "READY", "SCHEDULED"].includes(m.status));
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">Flight Missions</h1>
          <p className="text-sm text-zinc-400">Plan waypoints on the map, validate geofences/altitude, submit for approval, then execute through the command service.</p>
        </div>
        <PrimaryBtn onClick={openCreate}><Plus className="h-4 w-4" /> New Mission</PrimaryBtn>
      </div>

      {showEditor && (
        <Panel title={editing ? `Edit Mission — ${editing.name}` : "Mission Planner"} icon={<MapPin className="h-4 w-4 text-orange-400" />} right={
          <div className="flex rounded-lg border border-white/10 bg-white/5 p-0.5">
            {(["street", "satellite"] as const).map((l) => (
              <button key={l} onClick={() => setBase(l)} className={`rounded-md px-2.5 py-1 text-[11px] font-medium capitalize ${base === l ? "bg-white text-black" : "text-zinc-300"}`}>{l}</button>
            ))}
          </div>
        }>
          <div className="grid gap-4 xl:grid-cols-5">
            <div className="xl:col-span-3">
              <div className="h-[380px] overflow-hidden rounded-xl">
                <FleetMap
                  drones={selectedDrone ? [selectedDrone] : []}
                  waypoints={wps}
                  geofences={fences}
                  baseLayer={base}
                  height="380px"
                  onMapClick={(lat, lng) => setWps((prev) => [...prev, { lat: Number(lat.toFixed(6)), lng: Number(lng.toFixed(6)), altitude_m: 60 }])}
                />
              </div>
              <p className="mt-2 text-[11px] text-zinc-500">Click the map to append a waypoint. Orange markers = planned route. Dashed circle = active geofence.</p>
            </div>
            <div className="space-y-3 xl:col-span-2">
              <Field label="Mission name"><input className={inputCls()} value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="North Survey Grid A" /></Field>
              <Field label="Description"><input className={inputCls()} value={form.description} onChange={(e) => setForm({ ...form, description: e.target.value })} placeholder="Objectives and notes" /></Field>
              <Field label="Assigned drone">
                <select className={inputCls()} value={form.drone_id} onChange={(e) => setForm({ ...form, drone_id: e.target.value })}>
                  <option value="">— unassigned —</option>
                  {(dronesQ.data?.items ?? []).map((d) => <option key={d.id} value={d.id}>{d.name} ({d.drone_code}) — {d.integration_type}</option>)}
                </select>
              </Field>
              <div className="grid grid-cols-2 gap-3">
                <Field label="Launch lat"><input className={inputCls()} value={form.launch_lat} onChange={(e) => setForm({ ...form, launch_lat: e.target.value })} /></Field>
                <Field label="Launch lng"><input className={inputCls()} value={form.launch_lng} onChange={(e) => setForm({ ...form, launch_lng: e.target.value })} /></Field>
              </div>
              <div>
                <p className="mb-1.5 text-[11px] font-medium uppercase tracking-wider text-zinc-400">Waypoints ({wps.length})</p>
                <ul className="max-h-44 space-y-1.5 overflow-y-auto pr-1">
                  {wps.map((w, i) => (
                    <li key={i} className="flex items-center gap-2 rounded-lg bg-black/30 px-2.5 py-1.5 text-xs">
                      <span className="flex h-5 w-5 items-center justify-center rounded-full bg-orange-500 text-[10px] font-bold text-white">{i + 1}</span>
                      <span className="text-zinc-300">{w.lat.toFixed(5)}, {w.lng.toFixed(5)}</span>
                      <input type="number" min={5} max={400} value={w.altitude_m} onChange={(e) => setWps(wps.map((x, j) => j === i ? { ...x, altitude_m: Number(e.target.value) } : x))} className="ml-auto w-16 rounded bg-black/40 px-1.5 py-1 text-right outline-none" title="Altitude m" />
                      <span className="text-zinc-500">m</span>
                      <button className="text-zinc-400 hover:text-red-300" onClick={() => setWps(wps.filter((_, j) => j !== i))}><Trash2 className="h-3.5 w-3.5" /></button>
                    </li>
                  ))}
                  {!wps.length && <li className="text-xs text-zinc-500">No waypoints — click the map to add.</li>}
                </ul>
              </div>
              {validation && (
                <div className={`rounded-xl border px-3 py-2.5 text-xs ${validation.valid ? "border-emerald-400/30 bg-emerald-400/10 text-emerald-200" : "border-red-400/30 bg-red-400/10 text-red-200"}`}>
                  <p className="font-semibold">{validation.valid ? "Validation passed" : "Validation failed"}</p>
                  {((validation.errors as string[]) ?? []).map((e, i) => <p key={i}>• {e}</p>)}
                  {((validation.warnings as string[]) ?? []).map((e, i) => <p key={i} className="text-amber-200">• {e}</p>)}
                </div>
              )}
              {save.isError && <p className="text-xs text-red-300">{(save.error as Error).message}</p>}
              <div className="flex flex-wrap gap-2 pt-1">
                <PrimaryBtn disabled={save.isPending || !form.name} onClick={() => save.mutate()}>{save.isPending ? "Saving…" : editing ? "Save mission" : "Create mission"}</PrimaryBtn>
                <GhostBtn onClick={() => { setShowEditor(false); setEditing(null); }}>Close</GhostBtn>
              </div>
            </div>
          </div>
        </Panel>
      )}

      <Panel>
        <div className="flex flex-wrap items-center gap-2">
          <select value={statusFilter} onChange={(e) => setStatusFilter(e.target.value)} className="rounded-lg border border-white/10 bg-black/40 px-3 py-2 text-sm outline-none">
            <option value="">All statuses</option>
            {["DRAFT", "READY", "PENDING_APPROVAL", "APPROVED", "RUNNING", "PAUSED", "COMPLETED", "CANCELLED", "FAILED"].map((s) => <option key={s} value={s}>{s.replaceAll("_", " ")}</option>)}
          </select>
          <span className="text-xs text-zinc-500">{missions.length} missions</span>
          {act.isError && <span className="text-xs text-red-300">{(act.error as Error).message}</span>}
        </div>
      </Panel>

      {listQ.isLoading ? <Loading /> : listQ.error ? <ErrorState error={listQ.error} onRetry={() => listQ.refetch()} /> : (
        <div className="grid gap-3 lg:grid-cols-2">
          {missions.map((m) => (
            <div key={m.id} className="rounded-2xl border border-white/10 bg-white/[0.04] p-4">
              <div className="flex items-start justify-between gap-2">
                <div>
                  <h3 className="font-semibold">{m.name}</h3>
                  <p className="text-xs text-zinc-500">{m.drone_name ?? (m.drone_id ? "Drone assigned" : "No drone assigned")} · {m.estimated_distance_m ? `${(m.estimated_distance_m / 1000).toFixed(2)} km` : "distance n/a"} · {fmtDate(m.created_at)}</p>
                </div>
                <StatusBadge status={m.status} />
              </div>
              {m.description && <p className="mt-2 text-sm text-zinc-400">{m.description}</p>}
              {m.waypoints && m.waypoints.length > 0 && (
                <p className="mt-1.5 text-[11px] text-zinc-500">{m.waypoints.length} waypoints · max alt {Math.max(...m.waypoints.map((w) => w.altitude_m)).toFixed(0)} m</p>
              )}
              <div className="mt-3 flex flex-wrap gap-1.5">
                <GhostBtn onClick={() => openEdit(m)}>Edit / Plan</GhostBtn>
                <GhostBtn disabled={act.isPending} onClick={() => act.mutate({ kind: "validate", id: m.id })}><ShieldCheck className="h-3.5 w-3.5" /> Validate</GhostBtn>
                {["DRAFT", "READY"].includes(m.status) && <GhostBtn disabled={act.isPending} onClick={() => act.mutate({ kind: "submit", id: m.id })}><Send className="h-3.5 w-3.5" /> Submit for approval</GhostBtn>}
                {m.status === "PENDING_APPROVAL" && canApprove && (
                  <>
                    <GhostBtn disabled={act.isPending} onClick={() => act.mutate({ kind: "approve", id: m.id })}><CheckCircle2 className="h-3.5 w-3.5 text-emerald-400" /> Approve</GhostBtn>
                    <GhostBtn disabled={act.isPending} onClick={() => act.mutate({ kind: "reject", id: m.id })}><XCircle className="h-3.5 w-3.5 text-red-400" /> Reject</GhostBtn>
                  </>
                )}
                {["APPROVED", "READY", "SCHEDULED"].includes(m.status) && <PrimaryBtn disabled={act.isPending} onClick={() => act.mutate({ kind: "execute", id: m.id })}><Play className="h-3.5 w-3.5" /> Execute</PrimaryBtn>}
                {canUpload(m) && (
                  <GhostBtn disabled={act.isPending} onClick={() => act.mutate({ kind: "upload", id: m.id })}>
                    <Upload className="h-3.5 w-3.5" /> Upload to drone
                  </GhostBtn>
                )}
                {m.status === "RUNNING" && (
                  <>
                    <GhostBtn disabled={act.isPending} onClick={() => act.mutate({ kind: "pause", id: m.id })}><Pause className="h-3.5 w-3.5" /> Pause</GhostBtn>
                    <GhostBtn disabled={act.isPending} onClick={() => act.mutate({ kind: "complete", id: m.id })}><CheckCircle2 className="h-3.5 w-3.5" /> Complete</GhostBtn>
                  </>
                )}
                {["DRAFT", "PENDING_APPROVAL", "APPROVED", "RUNNING", "PAUSED"].includes(m.status) && (
                  <GhostBtn disabled={act.isPending} onClick={() => act.mutate({ kind: "cancel", id: m.id })}><Ban className="h-3.5 w-3.5" /> Cancel</GhostBtn>
                )}
                <GhostBtn disabled={act.isPending} onClick={() => act.mutate({ kind: "duplicate", id: m.id })}><Copy className="h-3.5 w-3.5" /> Duplicate</GhostBtn>
              </div>
              {uploadedIds[m.id] && <UploadStatus missionId={m.id} />}
            </div>
          ))}
          {!missions.length && <Empty label="No missions yet. Create one with the planner above." />}
        </div>
      )}
    </div>
  );
}
