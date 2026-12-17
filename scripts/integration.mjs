#!/usr/bin/env node
// AeroOps end-to-end API integration suite.
// Requires the stack to be running (docker compose up -d).
//
//   node scripts/integration.mjs
//
// Env overrides: API_BASE, TELEMETRY_BASE, ADMIN_EMAIL, ADMIN_PASSWORD

import { randomUUID } from "node:crypto";

const API = process.env.API_BASE ?? "http://localhost:8010/api/v1";
const TELEMETRY = process.env.TELEMETRY_BASE ?? "http://localhost:8013";
const ADMIN_EMAIL = process.env.ADMIN_EMAIL ?? "admin@skyline.local";
const ADMIN_PASSWORD = process.env.ADMIN_PASSWORD ?? "Admin123!";
const PASSWORD = "Passw0rd!123";

let pass = 0;
let fail = 0;
const failures = [];
function check(name, cond, detail = "") {
  if (cond) {
    pass++;
    console.log(`  ok   ${name}`);
  } else {
    fail++;
    failures.push(name);
    console.log(`  FAIL ${name}${detail ? ` (${detail})` : ""}`);
  }
}

async function req(method, path, { body, token, headers = {}, base = API } = {}) {
  const res = await fetch(base + path, {
    method,
    headers: {
      ...(body ? { "content-type": "application/json" } : {}),
      ...(token ? { authorization: `Bearer ${token}` } : {}),
      ...headers,
    },
    body: body ? JSON.stringify(body) : undefined,
  });
  const text = await res.text();
  let json = null;
  try {
    json = JSON.parse(text);
  } catch {
    /* non-JSON */
  }
  return { status: res.status, json, text, headers: res.headers };
}

// API clients opt into tokens in the body; browsers get HttpOnly cookies only.
const BEARER = { "x-session-mode": "bearer" };

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

console.log(`AeroOps integration suite against ${API}`);

// ---------------------------------------------------------------- health
const health = await req("GET", "/health");
check("gateway health responds 200", health.status === 200, `got ${health.status}`);

// ---------------------------------------------------------------- login
const login = await req("POST", "/auth/login", { body: { email: ADMIN_EMAIL, password: ADMIN_PASSWORD }, headers: BEARER });
check("admin logs in", login.status === 200 && !!login.json?.data?.access_token, `got ${login.status}`);
const admin = login.json?.data?.access_token;
const me = await req("GET", "/auth/me", { token: admin });
check("/auth/me returns the caller", me.status === 200 && me.json?.data?.email === ADMIN_EMAIL, `got ${me.status}`);

// ------------------------------------------------ HttpOnly cookie sessions
const browserLogin = await req("POST", "/auth/login", { body: { email: ADMIN_EMAIL, password: ADMIN_PASSWORD } });
const setCookies = browserLogin.headers?.getSetCookie?.() ?? [];
const accessCookie = setCookies.find((c) => c.startsWith("aero_access="));
const refreshCookie = setCookies.find((c) => c.startsWith("aero_refresh="));
check("browser login sets access+refresh cookies", !!accessCookie && !!refreshCookie, `set-cookie: ${setCookies.length}`);
check("session cookies are HttpOnly and SameSite=Strict", !!accessCookie && /HttpOnly/i.test(accessCookie) && /SameSite=Strict/i.test(accessCookie) && !!refreshCookie && /HttpOnly/i.test(refreshCookie), accessCookie ?? "");
check("refresh cookie is scoped to the auth path", !!refreshCookie && /Path=\/api\/v1\/auth/.test(refreshCookie), refreshCookie ?? "");
check("browser login does not return tokens in the body", !browserLogin.json?.data?.access_token && !browserLogin.json?.data?.refresh_token);
const cookieHeader = [accessCookie, refreshCookie].filter(Boolean).map((c) => c.split(";")[0]).join("; ");
const meCookie = await req("GET", "/auth/me", { headers: { cookie: cookieHeader } });
check("cookie session authenticates requests", meCookie.status === 200 && meCookie.json?.data?.email === ADMIN_EMAIL, `got ${meCookie.status}`);
const csrf = await req("POST", "/auth/refresh", { headers: { cookie: cookieHeader, origin: "http://evil.example" } });
check("cookie refresh from a foreign origin is rejected", csrf.status === 403, `got ${csrf.status}`);
const allowedRefresh = await req("POST", "/auth/refresh", { headers: { cookie: cookieHeader, origin: "http://localhost:3010" } });
check("cookie refresh from the app origin rotates", allowedRefresh.status === 200 && (allowedRefresh.headers?.getSetCookie?.() ?? []).some((c) => c.startsWith("aero_access=")), `got ${allowedRefresh.status}`);
const loginCsrf = await req("POST", "/auth/login", { body: { email: ADMIN_EMAIL, password: ADMIN_PASSWORD }, headers: { origin: "http://evil.example" } });
check("browser login from a foreign origin is rejected", loginCsrf.status === 403, `got ${loginCsrf.status}`);

// Logout must revoke the session even without a live access token, using the
// refresh cookie alone (and still require a trusted origin).
const secondLogin = await req("POST", "/auth/login", { body: { email: ADMIN_EMAIL, password: ADMIN_PASSWORD } });
const secondCookies = secondLogin.headers?.getSetCookie?.() ?? [];
const refreshOnly = (secondCookies.find((c) => c.startsWith("aero_refresh=")) ?? "").split(";")[0];
const logoutNoOrigin = await req("POST", "/auth/logout", { headers: { cookie: refreshOnly } });
check("cookie logout without a trusted origin is rejected", logoutNoOrigin.status === 403, `got ${logoutNoOrigin.status}`);
const logoutCookie = await req("POST", "/auth/logout", { headers: { cookie: refreshOnly, origin: "http://localhost:3010" } });
check("logout revokes the session from the refresh cookie alone", logoutCookie.status === 200, `got ${logoutCookie.status}`);
const refreshAfterLogout = await req("POST", "/auth/refresh", { headers: { cookie: refreshOnly, origin: "http://localhost:3010" } });
check("refresh after logout is rejected", refreshAfterLogout.status === 401, `got ${refreshAfterLogout.status}`);

// ------------------------------------------- registration restrictions
const probe = `probe_${randomUUID().slice(0, 8)}@test.local`;
const privileged = await req("POST", "/auth/register", { body: { email: probe, password: PASSWORD, role: "platform_super_admin" } });
check("registration rejects privileged roles", privileged.status === 422, `got ${privileged.status}`);
const orgCreate = await req("POST", "/auth/register", { body: { email: probe, password: PASSWORD, organization_name: "Evil Corp" } });
check("registration rejects organization creation", orgCreate.status === 422, `got ${orgCreate.status}`);
const plain = await req("POST", "/auth/register", { body: { email: probe, password: PASSWORD } });
check("registration creates a viewer", plain.status === 201 && plain.json?.data?.role === "viewer", `got ${plain.status}`);

// --------------------------------- refresh rotation / reuse detection
const viewerLogin = await req("POST", "/auth/login", { body: { email: probe, password: PASSWORD }, headers: BEARER });
check("new viewer logs in", viewerLogin.status === 200, `got ${viewerLogin.status}`);
const firstRefresh = viewerLogin.json?.data?.refresh_token;
const rotated = await req("POST", "/auth/refresh", { body: { refresh_token: firstRefresh }, headers: BEARER });
check("refresh rotates the token", rotated.status === 200 && !!rotated.json?.data?.refresh_token, `got ${rotated.status}`);
const replay = await req("POST", "/auth/refresh", { body: { refresh_token: firstRefresh }, headers: BEARER });
check("replayed refresh token is rejected", replay.status === 401, `got ${replay.status}`);
const family = await req("POST", "/auth/refresh", { body: { refresh_token: rotated.json?.data?.refresh_token }, headers: BEARER });
check("reuse detection revokes the session family", family.status === 401, `got ${family.status}`);

// ------------------------------------------- authorization / isolation
const escalate = await req("PATCH", `/users/${me.json?.data?.id}`, { token: admin, body: { role: "platform_super_admin" } });
check("org admin cannot mint platform admins", escalate.status === 403, `got ${escalate.status}`);
const foreign = await req("PATCH", `/users/${randomUUID()}`, { token: admin, body: { full_name: "x" } });
check("unknown/foreign user id is a 404, not a hint", foreign.status === 404, `got ${foreign.status}`);

const drones = await req("GET", "/drones?page_size=1", { token: admin });
const droneId = drones.json?.data?.items?.[0]?.id;
check("fleet lists drones for the organization", drones.status === 200 && !!droneId, `got ${drones.status}`);

// ------------------------------------- identity header forgery (direct)
if (droneId) {
  const spoof = await req("POST", `/drones/${droneId}/telemetry`, {
    base: TELEMETRY,
    headers: { "x-user-id": randomUUID(), "x-organization-id": randomUUID(), "x-user-role": "platform_super_admin" },
    body: { lat: 1, lng: 2 },
  });
  check("forged identity headers are rejected", spoof.status === 401, `got ${spoof.status}`);
}

// ------------------------------------------------------- websocket ticket
const ticket = await req("POST", "/ws/ticket", { token: admin });
check("websocket ticket is issued", ticket.status === 200 && !!ticket.json?.data?.ticket, `got ${ticket.status}`);

// ------------------------------------------------------- API key exchange
const apiKeyCreate = await req("POST", "/api-keys", { token: admin, body: { name: `integration-${randomUUID().slice(0, 8)}` } });
check("api key can be created", apiKeyCreate.status === 201 && !!apiKeyCreate.json?.data?.api_key, `got ${apiKeyCreate.status}`);
const rawKey = apiKeyCreate.json?.data?.api_key;
if (rawKey) {
  const exchange = await req("POST", "/auth/api-key", { body: { api_key: rawKey } });
  check("api key exchanges for an access token", exchange.status === 200 && !!exchange.json?.data?.access_token, `got ${exchange.status}`);
  const keyMe = await req("GET", "/auth/me", { token: exchange.json?.data?.access_token });
  check("api key token authenticates normal endpoints", keyMe.status === 200 && keyMe.json?.data?.email === ADMIN_EMAIL, `got ${keyMe.status}`);
  const badKey = await req("POST", "/auth/api-key", { body: { api_key: "drone_bogus_bogus" } });
  check("invalid api key is rejected", badKey.status === 401, `got ${badKey.status}`);
}

// ------------------------------------------- simulated command lifecycle
if (droneId) {
  const cmd = await req("POST", `/drones/${droneId}/commands`, { token: admin, body: { command_type: "HOLD" } });
  check("command is accepted", cmd.status === 201, `got ${cmd.status}`);
  const cid = cmd.json?.data?.id;
  let status = cmd.json?.data?.status;
  for (let i = 0; i < 20 && cid && !["COMPLETED", "FAILED", "REJECTED"].includes(status); i++) {
    await sleep(400);
    const cur = await req("GET", `/commands/${cid}`, { token: admin });
    status = cur.json?.data?.status;
  }
  check("simulated command reaches COMPLETED", status === "COMPLETED", `ended at ${status}`);
}

// ---------------------------------------------------- media round-trip
// Exercises the configured media backend: local volume by default, MinIO/S3
// when S3_ENDPOINT is set on ops-service.
const mediaBytes = Buffer.from(`aeroops-${randomUUID()}`, "utf8");
const mediaUp = await req("POST", "/media", {
  token: admin,
  body: {
    name: "integration-media.txt",
    mime_type: "text/plain",
    kind: "attachment",
    content_base64: mediaBytes.toString("base64"),
  },
});
check("media upload is stored", mediaUp.status === 201 && !!mediaUp.json?.data?.id, `got ${mediaUp.status}`);
const mediaId = mediaUp.json?.data?.id;
if (mediaId) {
  const dl = await fetch(`${API}/media/${mediaId}/download`, { headers: { authorization: `Bearer ${admin}` } });
  const downloaded = Buffer.from(await dl.arrayBuffer());
  check("media download matches uploaded bytes", dl.status === 200 && downloaded.equals(mediaBytes), `got ${dl.status}`);
  check(
    "media download is forced as an attachment with nosniff",
    (dl.headers.get("content-disposition") ?? "").startsWith("attachment") && dl.headers.get("x-content-type-options") === "nosniff",
    `disposition=${dl.headers.get("content-disposition")} nosniff=${dl.headers.get("x-content-type-options")}`,
  );
  const del = await req("DELETE", `/media/${mediaId}`, { token: admin });
  check("media delete succeeds", del.status === 204, `got ${del.status}`);
  const gone = await req("GET", `/media/${mediaId}/download`, { token: admin });
  check("deleted media is gone", gone.status === 404, `got ${gone.status}`);
}

// ----------------------------------------------------------------- summary
console.log(`\n${pass} passed, ${fail} failed`);
if (fail) {
  console.log(`failures: ${failures.join(", ")}`);
  process.exit(1);
}
