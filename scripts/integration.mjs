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
  return { status: res.status, json, text };
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

console.log(`AeroOps integration suite against ${API}`);

// ---------------------------------------------------------------- health
const health = await req("GET", "/health");
check("gateway health responds 200", health.status === 200, `got ${health.status}`);

// ---------------------------------------------------------------- login
const login = await req("POST", "/auth/login", { body: { email: ADMIN_EMAIL, password: ADMIN_PASSWORD } });
check("admin logs in", login.status === 200 && !!login.json?.data?.access_token, `got ${login.status}`);
const admin = login.json?.data?.access_token;
const me = await req("GET", "/auth/me", { token: admin });
check("/auth/me returns the caller", me.status === 200 && me.json?.data?.email === ADMIN_EMAIL, `got ${me.status}`);

// ------------------------------------------- registration restrictions
const probe = `probe_${randomUUID().slice(0, 8)}@test.local`;
const privileged = await req("POST", "/auth/register", { body: { email: probe, password: PASSWORD, role: "platform_super_admin" } });
check("registration rejects privileged roles", privileged.status === 422, `got ${privileged.status}`);
const orgCreate = await req("POST", "/auth/register", { body: { email: probe, password: PASSWORD, organization_name: "Evil Corp" } });
check("registration rejects organization creation", orgCreate.status === 422, `got ${orgCreate.status}`);
const plain = await req("POST", "/auth/register", { body: { email: probe, password: PASSWORD } });
check("registration creates a viewer", plain.status === 201 && plain.json?.data?.role === "viewer", `got ${plain.status}`);

// --------------------------------- refresh rotation / reuse detection
const viewerLogin = await req("POST", "/auth/login", { body: { email: probe, password: PASSWORD } });
check("new viewer logs in", viewerLogin.status === 200, `got ${viewerLogin.status}`);
const firstRefresh = viewerLogin.json?.data?.refresh_token;
const rotated = await req("POST", "/auth/refresh", { body: { refresh_token: firstRefresh } });
check("refresh rotates the token", rotated.status === 200 && !!rotated.json?.data?.refresh_token, `got ${rotated.status}`);
const replay = await req("POST", "/auth/refresh", { body: { refresh_token: firstRefresh } });
check("replayed refresh token is rejected", replay.status === 401, `got ${replay.status}`);
const family = await req("POST", "/auth/refresh", { body: { refresh_token: rotated.json?.data?.refresh_token } });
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

// ----------------------------------------------------------------- summary
console.log(`\n${pass} passed, ${fail} failed`);
if (fail) {
  console.log(`failures: ${failures.join(", ")}`);
  process.exit(1);
}
