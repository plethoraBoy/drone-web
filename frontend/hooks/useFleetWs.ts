"use client";

import { useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api, WS_URL } from "@/lib/api";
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
  const signedIn = useAuthStore((s) => !!s.email);
  const qc = useQueryClient();
  const [connected, setConnected] = useState(false);
  const cbRef = useRef(onEvent);
  cbRef.current = onEvent;

  useEffect(() => {
    if (!signedIn) return;
    let closed = false;
    let ws: WebSocket | null = null;
    let retry: ReturnType<typeof setTimeout> | undefined;
    let attempt = 0;

    const schedule = () => {
      if (closed) return;
      const delay = Math.min(30_000, 1000 * 2 ** attempt);
      attempt += 1;
      retry = setTimeout(connect, delay);
    };

    const connect = async () => {
      if (closed) return;
      let ticket: string;
      try {
        // Short-lived single-use ticket: the access token never goes in the URL.
        ticket = (await api.wsTicket()).ticket;
      } catch {
        schedule();
        return;
      }
      if (closed) return;
      ws = new WebSocket(`${WS_URL}?ticket=${encodeURIComponent(ticket)}`);
      ws.onopen = () => {
        attempt = 0;
        setConnected(true);
      };
      ws.onclose = () => {
        setConnected(false);
        schedule();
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
  }, [signedIn, qc]);

  return connected;
}
