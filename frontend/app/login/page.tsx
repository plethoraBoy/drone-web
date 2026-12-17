"use client";

import { FormEvent, useState } from "react";
import { useRouter } from "next/navigation";
import { Loader2, AlertTriangle, ShieldCheck, Radio, Activity } from "lucide-react";
import { api } from "@/lib/api";
import { useAuthStore } from "@/stores/auth";
import { inputCls } from "@/components/ui";

export default function LoginPage() {
  const router = useRouter();
  const setSession = useAuthStore((s) => s.setSession);
  const [email, setEmail] = useState("admin@skyline.local");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const res = await api.login(email.trim(), password);
      setSession(res);
      router.replace("/overview");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Sign-in failed. Is the backend running?");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex min-h-dvh items-center justify-center px-4 py-5 sm:py-10">
      <div className="w-full max-w-[420px]">
        <div className="mb-5 flex flex-col items-center text-center sm:mb-7">
          <div
            className="mb-3 flex h-11 w-11 items-center justify-center rounded-[14px] border sm:mb-4 sm:h-12 sm:w-12"
            style={{ background: "var(--inset)", borderColor: "var(--line-strong)" }}
          >
            <svg viewBox="0 0 32 32" className="h-7 w-7" fill="none" aria-hidden>
              <path d="M16 2.5 L27.5 9.2 V22.8 L16 29.5 L4.5 22.8 V9.2 Z" stroke="var(--text)" strokeWidth="1.4" strokeLinejoin="round" />
              <path d="M10 21 L16 9.5 L22 21 L16 17.8 Z" fill="var(--orange)" />
            </svg>
          </div>
          <p className="micro mb-2">Flight Operations Console</p>
          <h1 className="text-[22px] font-light tracking-tight t1 sm:text-[26px]">AeroOps Drone Control</h1>
          <p className="mt-1.5 text-[13px] t2">Centralized drone fleet operations</p>
        </div>

        <form onSubmit={submit} className="gcard p-5 sm:p-6">
          <label className="block">
            <span className="micro mb-1.5 block">Email</span>
            <input className={inputCls()} type="email" required value={email} onChange={(e) => setEmail(e.target.value)} placeholder="you@organization.local" autoComplete="username" />
          </label>
          <label className="mt-3 block sm:mt-4">
            <span className="micro mb-1.5 block">Password</span>
            <input className={inputCls()} type="password" required value={password} onChange={(e) => setPassword(e.target.value)} placeholder="Password" autoComplete="current-password" />
          </label>

          {error && (
            <p className="mt-3 flex items-start gap-2 rounded-[10px] border border-red-400/40 bg-red-400/10 px-3 py-2 text-xs text-red-300">
              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" /> {error}
            </p>
          )}

          <button
            disabled={busy}
            className="mt-4 flex w-full items-center justify-center gap-2 rounded-[10px] bg-gradient-to-b from-orange-400 to-orange-600 py-2.5 text-sm font-semibold text-white shadow-[0_10px_26px_-8px_rgba(255,125,31,0.7)] ring-1 ring-orange-300/40 transition hover:brightness-110 disabled:opacity-50"
          >
            {busy && <Loader2 className="h-4 w-4 animate-spin" />}
            Sign in
          </button>

          <div className="mt-4 rounded-[10px] border px-3 py-2.5 text-[11px] leading-relaxed t2 sm:px-3.5 sm:py-3" style={{ borderColor: "var(--line)", background: "var(--inset)" }}>
            <p className="mb-1.5 flex items-center gap-1.5"><ShieldCheck className="h-3.5 w-3.5" style={{ color: "var(--mint)" }} /><span className="micro !text-[9px]">Development seed accounts</span></p>
            <p className="micro !tracking-normal !normal-case">Only active when <code className="to">SEED_DEMO=true</code></p>
            <div className="mt-2 space-y-1">
              <p className="flex items-center justify-between gap-2"><span className="micro">Admin</span><code className="t1">admin@skyline.local / Admin123!</code></p>
              <p className="flex items-center justify-between gap-2"><span className="micro">Operator</span><code className="t1">operator@skyline.local / Operator123!</code></p>
            </div>
          </div>
        </form>

        <div className="mt-4 flex flex-wrap items-center justify-center gap-x-4 gap-y-1.5 text-[10px] uppercase tracking-[0.14em] t3 sm:mt-5">
          <span className="flex items-center gap-1.5"><Radio className="h-3 w-3" /> Live telemetry</span>
          <span className="hidden h-3 w-px sm:block" style={{ background: "var(--line-strong)" }} />
          <span className="flex items-center gap-1.5"><Activity className="h-3 w-3" /> Simulated drones labelled SIM</span>
        </div>
        <p className="mt-2 text-center text-[10px] uppercase tracking-[0.14em] t3">Authorized operations only</p>
      </div>
    </div>
  );
}
