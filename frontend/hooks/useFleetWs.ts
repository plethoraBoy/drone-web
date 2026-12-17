"use client";

import { useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { WS_URL } from "@/lib/api";
import { useAuthStore } from "@/stores/auth";

export interface WsEvent {
  type: string;
  drone_id?: string;
  source?: string;
  battery_pct?: number | null;
  lat?: number | null;
  lng?: number | null;
  altitude?: number | null;
  heading?: number | null;
  ground_speed?: number | null;
  signal_strength?: number | null;
  flight_mode?: string | null;
  armed?: boolean | null;
  event_time?: string;
  [k: string]: unknown;
}

/** Subscribes to /ws/fleet on the telemetry service; invalidates tracking & telemetry queries on events. */
export function useFleetWs(onEvent?: (e: WsEvent) => void) {
  const token = useAuthStore((s) => s.accessToken);
  const qc = useQueryClient();
  const [connected, setConnected] = useState(false);
  const cbRef = useRef(onEvent);
  cbRef.current = onEvent;

  useEffect(() => {
    if (!token) return;
    let closed = false;
    let ws: WebSocket | null = null;
    let retry: ReturnType<typeof setTimeout> | undefined;

    const connect = () => {
      ws = new WebSocket(`${WS_URL}?token=${encodeURIComponent(token)}`);
      ws.onopen = () => setConnected(true);
      ws.onclose = () => {
        setConnected(false);
        if (!closed) retry = setTimeout(connect, 3000);
      };
      ws.onerror = () => ws?.close();
      ws.onmessage = (ev) => {
        try {
          const data = JSON.parse(ev.data as string) as WsEvent;
          cbRef.current?.(data);
          if (data.type === "drone.telemetry.updated") {
            qc.invalidateQueries({ queryKey: ["tracking"] });
            qc.invalidateQueries({ queryKey: ["dashboard"] });
            if (data.drone_id) {
              qc.invalidateQueries({ queryKey: ["telemetry-latest", data.drone_id] });
              qc.invalidateQueries({ queryKey: ["drone", data.drone_id] });
            }
          }
        } catch {
          /* ignore malformed frames */
        }
      };
    };
    connect();
    return () => {
      closed = true;
      if (retry) clearTimeout(retry);
      ws?.close();
    };
  }, [token, qc]);

  return connected;
}
