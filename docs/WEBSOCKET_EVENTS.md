# WebSocket Events

Endpoint: `ws://<telemetry-service>:8013/ws/fleet?ticket=<ticket>`
(browser dev default: `ws://localhost:8013/ws/fleet`; proxied deployments should
expose this path or point `NEXT_PUBLIC_WS_URL` at the public WS origin).

- Obtain a single-use, short-lived ticket with `POST /ws/ticket` over the authenticated REST
  API (cookie or bearer). The access token never appears in the WebSocket URL.
- Unauthenticated or reused-ticket upgrades are rejected.
- Events are filtered server-side by the caller's organization — one org never receives another's telemetry.
- On connect the server sends `{type:"connected", organization_id}`.
- Heartbeat/keepalive is handled by the client reconnect loop (3 s backoff) plus TCP-level connection state.

## Events
| type | Meaning | Key fields |
|---|---|---|
| `drone.telemetry.updated` | A normalized sample was persisted | drone_id, organization_id, source, event_time, lat, lng, altitude, heading, ground_speed, battery_pct, signal_strength, gps_fix, satellites, flight_mode, armed |
| `connected` | Subscription established | organization_id |

`source` is `SIMULATION` for synthetic data and the integration type (MAVLINK/PX4/…) otherwise.
The frontend invalidates `tracking`, `dashboard`, `telemetry-latest` and `drone` queries on these events.

Planned extensions (same channel): `drone.connected`, `drone.disconnected`, `drone.alert.created`,
`mission.*`, `command.*` — clients should ignore unknown types.
