"use client";

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { useAuthStore } from "@/stores/auth";
import { GhostBtn, PrimaryBtn, StatusBadge } from "./ui";
import { AlertTriangle, ArrowUp, ArrowDown, Home, Pause, Play, Power, Camera, Hand, MapPin, Video, Move3d, Cog } from "lucide-react";

const COMMANDS = [
  { type: "ARM", label: "Arm", icon: Power, danger: false },
  { type: "DISARM", label: "Disarm", icon: Power, danger: true },
  { type: "TAKEOFF", label: "Takeoff", icon: ArrowUp, danger: false },
  { type: "LAND", label: "Land", icon: ArrowDown, danger: true },
  { type: "RETURN_TO_HOME", label: "Return to Home", icon: Home, danger: false },
  { type: "HOLD", label: "Hold Position", icon: Hand, danger: false },
  { type: "MISSION_START", label: "Start Mission", icon: Play, danger: false },
  { type: "MISSION_PAUSE", label: "Pause Mission", icon: Pause, danger: false },
  { type: "MISSION_RESUME", label: "Resume Mission", icon: Play, danger: false },
  { type: "CAMERA", label: "Camera Capture", icon: Camera, danger: false },
];

export function CommandPanel({ droneId, integrationType, capabilities, compact = false }: {
  droneId: string;
  integrationType: string;
  capabilities?: Record<string, boolean>;
  compact?: boolean;
}) {
  const qc = useQueryClient();
  const role = useAuthStore((s) => s.role);
  const canCommand = ["organization_admin", "fleet_manager", "operator", "platform_super_admin"].includes(role ?? "");
  const [confirmCmd, setConfirmCmd] = useState<string | null>(null);
  const [altitude, setAltitude] = useState("50");
  const [pitch, setPitch] = useState("-45");
  const [yaw, setYaw] = useState("0");
  const [servoInstance, setServoInstance] = useState("1");
  const [servoPwm, setServoPwm] = useState("1500");
  const [flightMode, setFlightMode] = useState("AUTO");

  const cmdsQ = useQuery({ queryKey: ["commands", droneId], queryFn: () => api.commands(droneId), refetchInterval: 4000 });

  const send = useMutation({
    mutationFn: (c: { type: string; danger: boolean; payload?: Record<string, unknown> }) =>
      api.createCommand(droneId, {
        command_type: c.type,
        idempotency_key: `${c.type}-${Date.now()}`,
        payload: c.payload ?? (c.type === "TAKEOFF" ? { altitude_m: Number(altitude) || 50 } : {}),
      }),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["commands", droneId] });
      qc.invalidateQueries({ queryKey: ["tracking"] });
    },
  });

  const capMap: Record<string, boolean | undefined> = {
    ARM: capabilities?.arm_disarm, DISARM: capabilities?.arm_disarm,
    TAKEOFF: capabilities?.takeoff_land, LAND: capabilities?.takeoff_land,
    RETURN_TO_HOME: capabilities?.return_to_home, HOLD: capabilities?.mission_commands,
    MISSION_START: capabilities?.mission_commands, MISSION_PAUSE: capabilities?.mission_commands,
    MISSION_RESUME: capabilities?.mission_commands, CAMERA: capabilities?.camera_control,
    CAMERA_START: capabilities?.camera_control, CAMERA_STOP: capabilities?.camera_control,
    VIDEO_START: capabilities?.camera_control, VIDEO_STOP: capabilities?.camera_control,
    GIMBAL_POINT: capabilities?.gimbal_control, GIMBAL_HOME: capabilities?.gimbal_control,
    ACTUATOR_SET: capabilities?.actuator_control, GRIPPER: capabilities?.actuator_control,
    SET_MODE: capabilities?.mission_commands,
  };
  // Payload controls require a declared device (or the labelled simulator).
  const payloadOk = (key: string) => integrationType === "SIMULATION" || capabilities?.[key] === true;
  const numInputCls = "w-20 rounded-lg border border-white/10 bg-black/40 px-2 py-1 text-xs outline-none focus:border-orange-400/60";

  return (
    <div>
      {!canCommand && (
        <p className="mb-3 rounded-lg border border-amber-400/30 bg-amber-400/10 px-3 py-2 text-xs text-amber-200">
          Your role ({role?.replaceAll("_", " ")}) can view operations but cannot issue flight commands.
        </p>
      )}
      {integrationType !== "SIMULATION" && (
        <p className="mb-3 flex items-start gap-2 rounded-lg border border-white/10 bg-white/5 px-3 py-2 text-xs text-zinc-300">
          <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-amber-400" />
          Physical adapter ({integrationType}) is not connected. Commands will be recorded and <strong>rejected</strong> — never reported as delivered.
        </p>
      )}
      {integrationType === "SIMULATION" && (
        <p className="mb-3 rounded-lg border border-orange-400/30 bg-orange-400/10 px-3 py-2 text-xs text-orange-200">
          Simulation drone — commands execute against the labelled simulator adapter with acknowledgement tracking.
        </p>
      )}

      <div className="mb-3 flex items-center gap-2">
        <label className="text-xs text-zinc-400">Takeoff altitude (m)</label>
        <input
          type="number" min={5} max={120} value={altitude}
          onChange={(e) => setAltitude(e.target.value)}
          className="w-20 rounded-lg border border-white/10 bg-black/40 px-2 py-1 text-xs outline-none focus:border-orange-400/60"
        />
        <span className="text-[11px] text-zinc-500">max 120 m (geofence)</span>
      </div>

      <div className={`grid gap-2 ${compact ? "grid-cols-2" : "grid-cols-2 sm:grid-cols-3"}`}>
        {COMMANDS.map((c) => {
          const Icon = c.icon;
          const supported = capMap[c.type] !== false;
          return (
            <GhostBtn
              key={c.type}
              disabled={!canCommand || !supported || send.isPending}
              onClick={() => (c.danger ? setConfirmCmd(c.type) : send.mutate(c))}
              className={c.danger ? "border-red-400/30 hover:bg-red-400/10" : ""}
            >
              <Icon className="h-3.5 w-3.5" /> {c.label}
              {!supported && <span className="text-[9px] text-zinc-500">(unsupported)</span>}
            </GhostBtn>
          );
        })}
      </div>

      {/* ── Pixhawk payload bus + FMU mode ── */}
      <div className="mt-4 rounded-xl border border-white/10 bg-white/[0.03] p-3">
        <h4 className="micro mb-2.5 flex items-center gap-1.5"><Move3d className="h-3.5 w-3.5 text-violet-400" /> Payload Bus &amp; FMU Mode</h4>

        <div className="flex flex-wrap items-center gap-2">
          <GhostBtn disabled={!canCommand || !payloadOk("camera_control") || send.isPending} onClick={() => send.mutate({ type: "CAMERA_START", danger: false })}>
            <Camera className="h-3.5 w-3.5" /> Photo Start
          </GhostBtn>
          <GhostBtn disabled={!canCommand || !payloadOk("camera_control") || send.isPending} onClick={() => send.mutate({ type: "CAMERA_STOP", danger: false })}>
            <Camera className="h-3.5 w-3.5" /> Photo Stop
          </GhostBtn>
          <GhostBtn disabled={!canCommand || !payloadOk("camera_control") || send.isPending} onClick={() => send.mutate({ type: "VIDEO_START", danger: false })}>
            <Video className="h-3.5 w-3.5" /> Video Start
          </GhostBtn>
          <GhostBtn disabled={!canCommand || !payloadOk("camera_control") || send.isPending} onClick={() => send.mutate({ type: "VIDEO_STOP", danger: false })}>
            <Video className="h-3.5 w-3.5" /> Video Stop
          </GhostBtn>
          {!payloadOk("camera_control") && <span className="text-[10px] text-zinc-500">camera not declared</span>}
        </div>

        <div className="mt-3 flex flex-wrap items-center gap-2">
          <label className="text-xs text-zinc-400">Gimbal pitch °</label>
          <input type="number" min={-180} max={180} value={pitch} onChange={(e) => setPitch(e.target.value)} className={numInputCls} />
          <label className="text-xs text-zinc-400">yaw °</label>
          <input type="number" min={-360} max={360} value={yaw} onChange={(e) => setYaw(e.target.value)} className={numInputCls} />
          <GhostBtn disabled={!canCommand || !payloadOk("gimbal_control") || send.isPending} onClick={() => send.mutate({ type: "GIMBAL_POINT", danger: false, payload: { pitch_deg: Number(pitch) || 0, yaw_deg: Number(yaw) || 0, yaw_absolute: 1 } })}>
            <Move3d className="h-3.5 w-3.5" /> Point gimbal
          </GhostBtn>
          <GhostBtn disabled={!canCommand || !payloadOk("gimbal_control") || send.isPending} onClick={() => send.mutate({ type: "GIMBAL_HOME", danger: false })}>
            <Move3d className="h-3.5 w-3.5" /> Gimbal home
          </GhostBtn>
          {!payloadOk("gimbal_control") && <span className="text-[10px] text-zinc-500">gimbal not declared</span>}
        </div>

        <div className="mt-3 flex flex-wrap items-center gap-2">
          <Cog className="h-3.5 w-3.5 text-amber-400" />
          <label className="text-xs text-zinc-400">Servo #</label>
          <input type="number" min={1} max={16} value={servoInstance} onChange={(e) => setServoInstance(e.target.value)} className="w-14 rounded-lg border border-white/10 bg-black/40 px-2 py-1 text-xs outline-none focus:border-orange-400/60" />
          <label className="text-xs text-zinc-400">PWM µs</label>
          <input type="number" min={500} max={2500} value={servoPwm} onChange={(e) => setServoPwm(e.target.value)} className={numInputCls} />
          <GhostBtn disabled={!canCommand || !payloadOk("actuator_control") || send.isPending} onClick={() => send.mutate({ type: "ACTUATOR_SET", danger: false, payload: { instance: Number(servoInstance) || 1, pwm_us: Number(servoPwm) || 1500 } })}>
            <Cog className="h-3.5 w-3.5" /> Set servo
          </GhostBtn>
          <GhostBtn disabled={!canCommand || !payloadOk("actuator_control") || send.isPending} onClick={() => send.mutate({ type: "GRIPPER", danger: false, payload: { action: 1 } })}>
            <Hand className="h-3.5 w-3.5" /> Grab
          </GhostBtn>
          <GhostBtn disabled={!canCommand || !payloadOk("actuator_control") || send.isPending} onClick={() => send.mutate({ type: "GRIPPER", danger: false, payload: { action: 2 } })}>
            <Hand className="h-3.5 w-3.5" /> Release
          </GhostBtn>
          {!payloadOk("actuator_control") && <span className="text-[10px] text-zinc-500">actuator not declared</span>}
        </div>

        <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-white/5 pt-3">
          <label className="text-xs text-zinc-400">FMU flight mode</label>
          <select value={flightMode} onChange={(e) => setFlightMode(e.target.value)} className="rounded-lg border border-white/10 bg-black/40 px-2 py-1 text-xs outline-none">
            {(integrationType === "ARDUPILOT"
              ? ["STABILIZE", "ALT_HOLD", "LOITER", "AUTO", "GUIDED", "RTL", "LAND", "POSHOLD", "CIRCLE", "BRAKE", "ACRO", "MANUAL", "FBWA", "CRUISE", "HOLD"]
              : ["MANUAL", "ALTCTL", "POSCTL", "AUTO", "ACRO", "OFFBOARD", "STABILIZED", "RATTITUDE"]).map((m) => <option key={m} value={m}>{m}</option>)}
          </select>
          <GhostBtn disabled={!canCommand || capMap.SET_MODE === false || send.isPending} onClick={() => send.mutate({ type: "SET_MODE", danger: false, payload: { mode: flightMode } })}>
            <Play className="h-3.5 w-3.5" /> Set mode
          </GhostBtn>
          <span className="text-[10px] text-zinc-500">PX4 modes; vehicle enforces its own arming/mode rules.</span>
        </div>
      </div>

      {confirmCmd && (
        <div className="mt-3 rounded-xl border border-red-400/40 bg-red-400/10 p-3">
          <p className="flex items-center gap-2 text-xs font-semibold text-red-200">
            <AlertTriangle className="h-4 w-4" /> Confirm safety-critical command: {confirmCmd.replaceAll("_", " ")}
          </p>
          <p className="mt-1 text-[11px] text-zinc-300">This will be sent through the authorized command service and audited. Manufacturer failsafes are never bypassed.</p>
          <div className="mt-2 flex gap-2">
            <button
              className="rounded-lg bg-red-500 px-3 py-1.5 text-xs font-semibold text-white hover:bg-red-400"
              onClick={() => { send.mutate({ type: confirmCmd, danger: true }); setConfirmCmd(null); }}
            >
              Confirm {confirmCmd.replaceAll("_", " ")}
            </button>
            <GhostBtn onClick={() => setConfirmCmd(null)}>Cancel</GhostBtn>
          </div>
        </div>
      )}

      {send.isError && <p className="mt-3 text-xs text-red-300">{(send.error as Error).message}</p>}

      <div className="mt-4">
        <h4 className="mb-2 flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-zinc-400">
          <MapPin className="h-3 w-3" /> Command history
        </h4>
        {cmdsQ.isLoading ? (
          <p className="text-xs text-zinc-500">Loading…</p>
        ) : cmdsQ.data && cmdsQ.data.length ? (
          <ul className="max-h-64 space-y-2 overflow-y-auto pr-1">
            {cmdsQ.data.map((c) => (
              <li key={c.id} className="rounded-lg border border-white/10 bg-black/30 px-3 py-2">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-semibold">{c.command_type.replaceAll("_", " ")}</span>
                  <StatusBadge status={c.status} />
                </div>
                <p className="mt-0.5 text-[10px] text-zinc-500">{new Date(c.created_at).toLocaleString()}</p>
                {c.error && <p className="mt-1 text-[11px] text-red-300">{c.error}</p>}
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-xs text-zinc-500">No commands issued yet.</p>
        )}
      </div>
    </div>
  );
}
