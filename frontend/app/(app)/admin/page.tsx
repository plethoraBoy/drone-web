"use client";

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ShieldCheck, Users, Building2, KeyRound, ScrollText, Plus } from "lucide-react";
import { api } from "@/lib/api";
import { Panel, StatusBadge, Loading, ErrorState, Empty, PrimaryBtn, GhostBtn, Field, inputCls, fmtDate } from "@/components/ui";

const TABS = ["Users & Roles", "Organizations & Teams", "API Keys", "Audit Logs", "System"] as const;

export default function AdminPage() {
  const qc = useQueryClient();
  const [tab, setTab] = useState<(typeof TABS)[number]>("Users & Roles");
  const [keyName, setKeyName] = useState("");
  const [newKey, setNewKey] = useState<string | null>(null);
  const [orgForm, setOrgForm] = useState({ name: "", plan: "standard" });

  const usersQ = useQuery({ queryKey: ["users"], queryFn: () => api.users(), enabled: tab === "Users & Roles" });
  const rolesQ = useQuery({ queryKey: ["roles"], queryFn: () => api.roles(), enabled: tab === "Users & Roles" });
  const orgsQ = useQuery({ queryKey: ["organizations"], queryFn: () => api.organizations(), enabled: tab === "Organizations & Teams" });
  const teamsQ = useQuery({ queryKey: ["teams"], queryFn: () => api.teams(), enabled: tab === "Organizations & Teams" });
  const keysQ = useQuery({ queryKey: ["api-keys"], queryFn: () => api.apiKeys(), enabled: tab === "API Keys" });
  const auditQ = useQuery({ queryKey: ["audit", tab], queryFn: () => api.auditLogs({ page_size: 50 }), enabled: tab === "Audit Logs" });

  const patchRole = useMutation({
    mutationFn: (v: { id: string; role: string }) => api.patchUser(v.id, { role: v.role }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["users"] }),
  });
  const createKey = useMutation({
    mutationFn: () => api.createApiKey(keyName),
    onSuccess: (res) => { setNewKey(String(res.api_key)); qc.invalidateQueries({ queryKey: ["api-keys"] }); },
  });
  const createOrg = useMutation({
    mutationFn: () => api.createOrganization(orgForm),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ["organizations"] }); setOrgForm({ name: "", plan: "standard" }); },
  });

  return (
    <div className="space-y-4">
      <div>
        <h1 className="flex items-center gap-2 text-2xl font-semibold tracking-tight"><ShieldCheck className="h-6 w-6 text-orange-400" /> System Administration</h1>
        <p className="text-sm text-zinc-400">Organizations, teams, users, roles, API keys and audit trail. Organization data is isolated at the API layer.</p>
      </div>

      <div className="flex gap-1 overflow-x-auto rounded-2xl border border-white/10 bg-white/[0.03] p-1.5">
        {TABS.map((t) => (
          <button key={t} onClick={() => setTab(t)} className={`whitespace-nowrap rounded-xl px-3.5 py-2 text-xs font-medium ${tab === t ? "bg-white text-black" : "text-zinc-300 hover:bg-white/10"}`}>{t}</button>
        ))}
      </div>

      {tab === "Users & Roles" && (
        <div className="space-y-4">
          {usersQ.isLoading || rolesQ.isLoading ? <Loading /> : usersQ.error ? (
            <ErrorState error={usersQ.error} onRetry={() => usersQ.refetch()} />
          ) : (
            <Panel title="Users" icon={<Users className="h-4 w-4 text-sky-400" />}>
              <div className="overflow-x-auto">
                <table className="w-full min-w-[700px] text-left text-sm">
                  <thead className="border-b border-white/10 text-zinc-500">
                    <tr>{["Name", "Email", "Role", "Active", "Last login"].map((h) => <th key={h} className="py-2 pr-4 text-xs font-medium uppercase tracking-wider">{h}</th>)}</tr>
                  </thead>
                  <tbody>
                    {(usersQ.data ?? []).map((u) => (
                      <tr key={u.id as string} className="border-b border-white/5">
                        <td className="py-2.5 pr-4">{String(u.full_name || "—")}</td>
                        <td className="py-2.5 pr-4 text-zinc-300">{String(u.email)}</td>
                        <td className="py-2.5 pr-4">
                          <select
                            value={String(u.role)}
                            onChange={(e) => patchRole.mutate({ id: u.id as string, role: e.target.value })}
                            className="rounded-lg border border-white/10 bg-black/40 px-2 py-1 text-xs outline-none"
                          >
                            {(rolesQ.data ?? []).map((r) => <option key={r.name as string} value={String(r.name)}>{String(r.name).replaceAll("_", " ")}</option>)}
                          </select>
                        </td>
                        <td className="py-2.5 pr-4"><StatusBadge status={u.is_active ? "ONLINE" : "OFFLINE"} /></td>
                        <td className="py-2.5 pr-4 text-xs text-zinc-400">{u.last_login_at ? fmtDate(u.last_login_at as string) : "never"}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                {!(usersQ.data ?? []).length && <Empty label="No users visible to your role." />}
              </div>
              <p className="mt-2 text-[11px] text-zinc-500">Role changes are audit-logged. Only organization admins can edit users (enforced by the auth service).</p>
            </Panel>
          )}
          <Panel title="Platform Roles">
            <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
              {(rolesQ.data ?? []).map((r) => (
                <div key={r.name as string} className="rounded-xl bg-black/30 px-3 py-2.5">
                  <p className="text-sm font-medium capitalize">{String(r.name).replaceAll("_", " ")}</p>
                  <p className="text-[11px] text-zinc-500">{String(r.description)}</p>
                  <p className="mt-1 text-[10px] font-mono text-orange-300/80">{Array.isArray(r.permissions) ? (r.permissions as string[]).join(", ") : ""}</p>
                </div>
              ))}
            </div>
          </Panel>
        </div>
      )}

      {tab === "Organizations & Teams" && (
        <div className="grid gap-4 xl:grid-cols-2">
          <Panel title="Organizations" icon={<Building2 className="h-4 w-4 text-emerald-400" />}>
            {orgsQ.isLoading ? <Loading /> : orgsQ.error ? <ErrorState error={orgsQ.error} onRetry={() => orgsQ.refetch()} /> : (
              <>
                <ul className="space-y-2">
                  {(orgsQ.data ?? []).map((o) => (
                    <li key={o.id as string} className="rounded-xl bg-black/30 px-3 py-2.5 text-sm">
                      <span className="font-medium">{String(o.name)}</span>
                      <span className="block text-[11px] text-zinc-500">{String(o.slug)} · plan {String(o.plan)}</span>
                    </li>
                  ))}
                </ul>
                <div className="mt-4 flex gap-2">
                  <input className={inputCls()} placeholder="Organization name" value={orgForm.name} onChange={(e) => setOrgForm({ ...orgForm, name: e.target.value })} />
                  <PrimaryBtn disabled={!orgForm.name || createOrg.isPending} onClick={() => createOrg.mutate()}><Plus className="h-3.5 w-3.5" /> Create</PrimaryBtn>
                </div>
                {createOrg.isError && <p className="mt-2 text-xs text-red-300">{(createOrg.error as Error).message}</p>}
              </>
            )}
          </Panel>
          <Panel title="Teams">
            {teamsQ.isLoading ? <Loading /> : (
              <ul className="space-y-2">
                {(teamsQ.data ?? []).map((t) => (
                  <li key={t.id as string} className="rounded-xl bg-black/30 px-3 py-2.5 text-sm font-medium">{String(t.name)}</li>
                ))}
                {!(teamsQ.data ?? []).length && <Empty label="No teams." />}
              </ul>
            )}
          </Panel>
        </div>
      )}

      {tab === "API Keys" && (
        <Panel title="API Keys" icon={<KeyRound className="h-4 w-4 text-amber-400" />}>
          <p className="mb-3 text-xs text-zinc-500">Keys are shown once at creation and stored hashed. Use them for server-to-server telemetry ingestion where appropriate.</p>
          <div className="mb-4 flex gap-2">
            <input className={inputCls()} placeholder="Key name (e.g. telemetry-ingest)" value={keyName} onChange={(e) => setKeyName(e.target.value)} />
            <PrimaryBtn disabled={!keyName || createKey.isPending} onClick={() => createKey.mutate()}><Plus className="h-3.5 w-3.5" /> Create key</PrimaryBtn>
          </div>
          {newKey && (
            <div className="mb-4 rounded-xl border border-emerald-400/40 bg-emerald-400/10 px-4 py-3">
              <p className="text-xs font-semibold text-emerald-200">Copy this key now — it will not be shown again:</p>
              <code className="mt-1 block break-all font-mono text-sm text-emerald-100">{newKey}</code>
              <GhostBtn className="mt-2" onClick={() => setNewKey(null)}>Dismiss</GhostBtn>
            </div>
          )}
          {keysQ.isLoading ? <Loading /> : (
            <ul className="space-y-1.5 text-sm">
              {(keysQ.data ?? []).map((k) => (
                <li key={k.id as string} className="flex items-center justify-between rounded-lg bg-black/30 px-3 py-2">
                  <span>{String(k.name)}</span>
                  <span className="text-[11px] text-zinc-500">{k.revoked_at ? "revoked" : "active"} · {fmtDate(k.created_at as string)}</span>
                </li>
              ))}
              {!(keysQ.data ?? []).length && <Empty label="No API keys yet." />}
            </ul>
          )}
        </Panel>
      )}

      {tab === "Audit Logs" && (
        <Panel title="Audit Trail" icon={<ScrollText className="h-4 w-4 text-sky-400" />}>
          {auditQ.isLoading ? <Loading /> : auditQ.error ? <ErrorState error={auditQ.error} onRetry={() => auditQ.refetch()} /> : (
            <div className="max-h-[480px] overflow-auto">
              <table className="w-full text-left text-xs">
                <thead className="sticky top-0 bg-[#141416] text-zinc-500">
                  <tr>{["Time", "Actor", "Action", "Entity"].map((h) => <th key={h} className="py-2 pr-4 font-medium">{h}</th>)}</tr>
                </thead>
                <tbody>
                  {(auditQ.data?.items ?? []).map((a, i) => (
                    <tr key={i} className="border-b border-white/5">
                      <td className="py-1.5 pr-4 text-zinc-400">{fmtDate(a.created_at as string)}</td>
                      <td className="py-1.5 pr-4">{String(a.actor_email || "system")}</td>
                      <td className="py-1.5 pr-4 font-mono text-orange-200">{String(a.action)}</td>
                      <td className="py-1.5 pr-4 text-zinc-500">{String(a.entity_type)} {a.entity_id ? `· ${String(a.entity_id).slice(0, 8)}…` : ""}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {!(auditQ.data?.items ?? []).length && <Empty label="No audit events yet." />}
            </div>
          )}
        </Panel>
      )}

      {tab === "System" && (
        <div className="grid gap-4 md:grid-cols-2">
          <Panel title="Services & Health">
            <ul className="space-y-2 text-sm">
              {[
                ["API Gateway (this UI)", "http://localhost:8010/health"],
                ["Auth Service", "internal :8011"],
                ["Fleet Service", "internal :8012"],
                ["Telemetry + Simulator", "internal :8013 (+ws)"],
                ["Mission/Command Service", "internal :8014"],
                ["Ops Service", "internal :8015"],
                ["PostgreSQL", "postgres:5432 (host :5441)"],
                ["Redis", "redis:6379 (host :6381)"],
              ].map(([n, u]) => (
                <li key={n} className="flex justify-between rounded-lg bg-black/30 px-3 py-2"><span>{n}</span><span className="text-[11px] text-zinc-500">{u}</span></li>
              ))}
            </ul>
          </Panel>
          <Panel title="Configuration Notes">
            <div className="space-y-2 text-sm text-zinc-400">
              <p>All configuration is environment-driven: <code className="text-zinc-200">DATABASE_URL</code>, <code className="text-zinc-200">REDIS_URL</code>, <code className="text-zinc-200">JWT_SECRET</code>, <code className="text-zinc-200">INGEST_KEY</code>, <code className="text-zinc-200">SEED_DEMO</code>. See <code className="text-zinc-200">.env.example</code>.</p>
              <p>Background jobs: simulator worker (telemetry service), command lifecycle runner (mission service), disconnect sweeper + alert evaluator (telemetry service).</p>
              <p>WebSocket fleet stream connects browser → telemetry service with the same JWT; events are filtered by organization.</p>
            </div>
          </Panel>
        </div>
      )}
    </div>
  );
}
