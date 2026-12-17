#!/usr/bin/env python3
"""Pixhawk companion bridge: MAVLink (UDP/serial) <-> AeroOps WebSocket bridge.

Run this on the companion computer attached to the Pixhawk FMU (or anywhere
mavlink-router exposes the vehicle link). It forwards raw MAVLink v1/v2 frames
bidirectionally between the vehicle link and AeroOps' telemetry-service
bridge endpoint (`/ws/mavlink`), so telemetry, commands, mission upload/
download and parameter exchange all flow through the platform.

Examples:
  # AUTO mode (recommended): no registration needed — AeroOps identifies the
  # vehicle from its HEARTBEAT + AUTOPILOT_VERSION and binds/creates the drone:
  python3 pixhawk_bridge.py --connect udp:0.0.0.0:14550 --gcs-host 192.168.1.50:8013

  # Vehicle link on UDP 14550 (typical mavlink-router output), GCS on LAN:
  python3 pixhawk_bridge.py \
      --connect udp:0.0.0.0:14550 \
      --gcs ws://192.168.1.50:8013/ws/mavlink?drone_id=<DRONE_UUID>&key=<INGEST_KEY>

  # Direct serial to a Pixhawk TELEM port:
  python3 pixhawk_bridge.py --connect /dev/ttyUSB0 --baud 921600 --gcs ws://... 

Requires: pymavlink, websockets  (pip install pymavlink websockets)

Environment fallbacks: PIXHAWK_LINK, PIXHAWK_GCS_WS, INGEST_KEY.
"""
import argparse
import asyncio
import os
import sys

import websockets
from pymavlink import mavutil


async def pump_to_ws(conn, ws) -> None:
    """Vehicle -> GCS: forward raw MAVLink message bytes."""
    while True:
        data = await asyncio.to_thread(conn.recv)  # one raw MAVLink frame
        if data:
            await ws.send(data)


async def pump_to_vehicle(conn, ws) -> None:
    """GCS -> vehicle: forward raw frames from the platform bridge."""
    async for msg in ws:
        if isinstance(msg, (bytes, bytearray)):
            conn.write(bytes(msg))


async def run_once(args) -> int:
    conn = mavutil.mavlink_connection(
        args.connect, baud=args.baud, autoreconnect=True,
        source_system=250, source_component=190,
    )
    print(f"[bridge] vehicle link: {args.connect}", flush=True)
    print(f"[bridge] connecting to {args.gcs}", flush=True)
    async with websockets.connect(args.gcs, max_size=2**21) as ws:
        print("[bridge] connected", flush=True)
        await asyncio.gather(pump_to_ws(conn, ws), pump_to_vehicle(conn, ws))
    return 0


async def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--connect", default=os.environ.get("PIXHAWK_LINK", "udp:0.0.0.0:14550"),
                        help="pymavlink connection string (udp/serial/tcp), default udp:0.0.0.0:14550")
    parser.add_argument("--baud", type=int, default=921600, help="serial baud rate")
    parser.add_argument("--gcs", default=os.environ.get("PIXHAWK_GCS_WS"),
                        help="AeroOps bridge URL ws://<gcs>:8013/ws/mavlink?drone_id=<uuid>&key=<INGEST_KEY>")
    parser.add_argument("--drone-id", default=os.environ.get("DRONE_ID", ""),
                        help="drone UUID (alternative to embedding it in --gcs)")
    parser.add_argument("--gcs-host", default=os.environ.get("GCS_HOST", "localhost:8013"),
                        help="host:port of telemetry-service (used with --drone-id)")
    parser.add_argument("--org-code", default=os.environ.get("ORG_CODE", ""),
                        help="organization slug/name for auto mode (default: first organization)")
    args = parser.parse_args()

    if not args.gcs:
        key = os.environ.get("INGEST_KEY", "")
        scheme = "wss" if args.gcs_host.startswith("https://") else "ws"
        host = args.gcs_host.removeprefix("https://").removeprefix("http://")
        if args.drone_id:
            args.gcs = f"{scheme}://{host}/ws/mavlink?drone_id={args.drone_id}&key={key}"
        else:
            # AUTO mode: server identifies the vehicle from its own frames
            # (HEARTBEAT + AUTOPILOT_VERSION uid) and binds/creates the drone.
            args.gcs = f"{scheme}://{host}/ws/mavlink/auto?key={key}"
            if args.org_code:
                args.gcs += f"&org_code={args.org_code}"
            print("[bridge] auto mode: AeroOps will identify this vehicle automatically", flush=True)

    while True:  # reconnect loop: the vehicle link must survive GCS restarts
        try:
            return await run_once(args)
        except Exception as exc:  # noqa: BLE001 - top-level supervisor
            print(f"[bridge] disconnected ({exc}); retrying in 3s", file=sys.stderr, flush=True)
            await asyncio.sleep(3)


if __name__ == "__main__":
    raise SystemExit(asyncio.run(main()))
