"use client";

import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { MapPin, Play, Pause, RotateCcw } from "lucide-react";
import { api } from "@/lib/api";
import { Panel, StatusBadge, SimBadge, Loading, ErrorState, Empty, GhostBtn, fmtAge, num } from "@/components/ui";
import FleetMap from "@/components/FleetMap";
import { useAuthStore } from "@/stores/auth";

export default function TrackingPage() {
  const selectDrone = useAuthStore((s) => s.selectDrone);
  const selectedId = useAuthStore((s) => s.selectedDroneId);
  const [base, setBase] = useState<"street" | "satellite">("street");
  const [playback, setPlayback] = useState(false);
  const [playIdx, setPlayIdx] = useState(0);

  const trackQ = useQuery({ queryKey: ["tracking"], queryFn: () => api.trackingFleet(), refetchInterval: 6000 });
  const fencesQ = useQuery({ queryKey: ["geofences"], queryFn: () => api.geofences() });
  const drones = trackQ.data ?? [];
  const active = drones.find((d) => d.id === selectedId) ?? drones[0];

  const positionsQ = useQuery({
    queryKey: ["positions", active?.id],
    queryFn: () => api.positions(active!.id, 1000),
    enabled: !!active,
  });
  const route = useMemo(
    () => (positionsQ.data ?? []).map((p) => ({ lat: p.lat as number, lng: p.lng as number })).filter((p) => Number.isFinite(p.lat)),
    [positionsQ.data],
  );

  const shownRoute = playback ? route.slice(0, Math.max(2, playIdx + 1)) : route;
  const playDrone = playback && route[playIdx] ? {
    ...active!, lat: route[playIdx].lat, lng: route[playIdx].lng,
  } : active;

  if (trackQ.isLoading) return <Loading label="Loading fleet positions…" />;
  if (trackQ.error) return <ErrorState error={trackQ.error} onRetry={() => trackQ.refetch()} />;

  const fences = (fencesQ.data ?? []).map((f) => ({ center_lat: f.center_lat as number, center_lng: f.center_lng as number, radius_m: f.radius_m as number, name: f.name as string }));

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2 text-2xl font-semibold tracking-tight"><MapPin className="h-6 w-6 text-orange-400" /> Live Tracking</h1>
          <p className="text-sm text-zinc-400">All drone positions, flight paths, geofences and history playback. Stale positions show their age.</p>
        </div>
        <div className="flex items-center gap-2">
          <div className="flex rounded-xl border border-white/10 bg-white/5 p-1">
            {(["street", "satellite"] as const).map((l) => (
              <button key={l} onClick={() => setBase(l)} className={`rounded-lg px-3 py-1.5 text-xs font-medium capitalize ${base === l ? "bg-white text-black" : "text-zinc-300"}`}>{l}</button>
            ))}
          </div>
        </div>
      </div>

      <div className="grid gap-4 xl:grid-cols-4">
        <Panel title="Drones" className="!p-0 overflow-hidden xl:col-span-3">
          <div className="h-[560px]">
            <FleetMap
              drones={playDrone ? [playDrone, ...drones.filter((d) => d.id !== playDrone.id)] : drones}
              selectedId={active?.id}
              route={route.length > 1 ? shownRoute : undefined}
              geofences={fences}
              baseLayer={base}
              onSelect={(id) => selectDrone(id)}
              height="560px"
            />
          </div>
        </Panel>

        <div className="space-y-4">
          <Panel title="Selected Drone">
            {active ? (
              <div className="space-y-2 text-sm">
                <p className="flex items-center gap-2 text-base font-semibold">{active.name} {active.integration_type === "SIMULATION" && <SimBadge />}</p>
                <div className="flex gap-2"><StatusBadge status={active.status} /><StatusBadge status={active.health_status} /></div>
                {[
                  ["Position", active.lat !== null ? `${active.lat.toFixed(5)}, ${active.lng?.toFixed(5)}` : "—"],
                  ["Position age", fmtAge(active.last_seen_at)],
                  ["Altitude", `${num(active.altitude)} m`],
                  ["Battery", `${num(active.battery_pct)}%`],
                  ["Signal", `${num(active.signal_strength)}%`],
                  ["Flight mode", active.flight_mode ?? "—"],
                  ["Home", active.home_lat !== null ? `${active.home_lat.toFixed(4)}, ${active.home_lng?.toFixed(4)}` : "—"],
                ].map(([k, v]) => (
                  <div key={k} className="flex justify-between rounded-lg bg-black/30 px-3 py-2">
                    <span className="text-zinc-400">{k}</span><span className="font-medium">{v}</span>
                  </div>
                ))}
              </div>
            ) : <Empty label="No drones reporting." />}
          </Panel>

          <Panel title="Flight History Playback">
            {route.length > 1 ? (
              <div>
                <div className="mb-2 flex items-center gap-2">
                  <GhostBtn onClick={() => { setPlayback(!playback); if (!playback) setPlayIdx(0); }}>
                    {playback ? <Pause className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5" />}
                    {playback ? "Pause" : "Play"}
                  </GhostBtn>
                  <GhostBtn onClick={() => { setPlayIdx(0); setPlayback(false); }}><RotateCcw className="h-3.5 w-3.5" /> Reset</GhostBtn>
                </div>
                <input
                  type="range" min={0} max={route.length - 1} value={playIdx}
                  onChange={(e) => { setPlayback(true); setPlayIdx(Number(e.target.value)); }}
                  className="w-full accent-orange-500"
                />
                <p className="mt-1 text-[11px] text-zinc-500">
                  Point {playIdx + 1} of {route.length}{playback && route[playIdx] ? ` · ${route[playIdx].lat.toFixed(5)}, ${route[playIdx].lng.toFixed(5)}` : ""}
                </p>
                {playback && (
                  <GhostBtn className="mt-2 w-full justify-center" onClick={() => {
                    const t = setInterval(() => {
                      setPlayIdx((i) => {
                        if (i >= route.length - 1) { clearInterval(t); return i; }
                        return i + 1;
                      });
                    }, 120);
                  }}>
                    <Play className="h-3.5 w-3.5" /> Auto-play route
                  </GhostBtn>
                )}
              </div>
            ) : (
              <Empty label="No recorded track for this drone yet." />
            )}
          </Panel>

          <Panel title="Geofences">
            <ul className="space-y-1.5 text-xs">
              {fences.map((f, i) => (
                <li key={i} className="rounded-lg bg-black/30 px-3 py-2">
                  <span className="font-medium">{f.name}</span>
                  <span className="block text-zinc-500">radius {(f.radius_m / 1000).toFixed(1)} km · center {f.center_lat.toFixed(3)}, {f.center_lng.toFixed(3)}</span>
                </li>
              ))}
              {!fences.length && <Empty label="No geofences configured." />}
            </ul>
          </Panel>
        </div>
      </div>
    </div>
  );
}
