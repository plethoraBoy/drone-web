"use client";

import { ReactNode } from "react";
import { AlertTriangle, Loader2, Moon, Radar, RefreshCw, Sun } from "lucide-react";
import { useThemeStore } from "@/stores/theme";

/* ── Shared page + layout primitives ─────────────────────────────────── */

export function PageHeader({ icon: Icon, title, subtitle, actions }: { icon?: React.ElementType; title: string; subtitle?: string; actions?: ReactNode }) {
  return (
    <div className="flex flex-wrap items-end justify-between gap-3">
      <div>
        <h1 className="flex items-center gap-2 text-2xl font-semibold tracking-tight">
          {Icon && <Icon className="h-6 w-6 text-orange-400" />}
          {title}
        </h1>
        {subtitle && <p className="text-sm text-zinc-400">{subtitle}</p>}
      </div>
      {actions}
    </div>
  );
}

export function ThemeToggle({ className = "", tone = "var(--text-2)" }: { className?: string; tone?: string }) {
  const theme = useThemeStore((s) => s.theme);
  const toggle = useThemeStore((s) => s.toggle);
  return (
    <button
      onClick={toggle}
      aria-label="Toggle theme"
      title={theme === "dark" ? "Switch to light theme" : "Switch to dark theme"}
      className={`flex h-9 w-9 items-center justify-center rounded-[9px] border transition hover:brightness-110 ${className}`}
      style={{ background: "var(--inset)", borderColor: "var(--line-strong)", color: tone }}
    >
      {theme === "dark" ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
    </button>
  );
}

export function Segmented<T extends string>({ options, value, onChange, labels, ariaLabel, size = "md", surface = "inset" }: {
  options: readonly T[];
  value: T;
  onChange: (v: T) => void;
  labels?: Partial<Record<T, string>>;
  ariaLabel?: string;
  size?: "sm" | "md";
  surface?: "inset" | "solid";
}) {
  return (
    <div className="flex items-center gap-1 rounded-[10px] border p-1" style={{ borderColor: "var(--line-strong)", background: surface === "solid" ? "var(--panel-solid)" : "var(--inset)" }} role="group" aria-label={ariaLabel}>
      {options.map((o) => (
        <button
          key={o}
          onClick={() => onChange(o)}
          className={`rounded-[7px] font-semibold uppercase tracking-[0.1em] transition ${size === "sm" ? "px-2 py-0.5 text-[9px]" : "px-2.5 py-1 text-[9px]"}`}
          style={value === o ? { background: "var(--accent-fill)", color: "var(--on-accent)" } : { color: "var(--text-2)" }}
        >
          {labels?.[o] ?? o}
        </button>
      ))}
    </div>
  );
}

export function TableHead({ sticky = false, children }: { sticky?: boolean; children: ReactNode }) {
  return (
    <thead className={sticky
      ? "sticky top-0 bg-[color:var(--inset)] text-zinc-500"
      : "border-b border-white/10 bg-white/[0.02] text-[11px] uppercase tracking-wider text-zinc-500"}>
      {children}
    </thead>
  );
}

export function Tile({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`rounded-2xl border border-white/10 bg-white/[0.04] p-4 ${className}`}>{children}</div>;
}

export function InsetRow({ children, className = "", variant = "row", as: Tag = "div" }: { children: ReactNode; className?: string; variant?: "row" | "card"; as?: React.ElementType }) {
  return <Tag className={`bg-black/30 ${variant === "card" ? "rounded-xl px-3 py-2.5 text-sm" : "rounded-lg px-3 py-2"} ${className}`}>{children}</Tag>;
}

export function KVRow({ label, value }: { label: ReactNode; value: ReactNode }) {
  return (
    <div className="flex justify-between rounded-lg bg-black/30 px-3 py-2">
      <span className="text-zinc-400">{label}</span>
      <span className="font-medium">{value}</span>
    </div>
  );
}

export function MapChip({ children, className = "" }: { children: ReactNode; className?: string }) {
  return (
    <span
      className={`flex items-center gap-2 rounded-[8px] border px-2.5 py-1.5 text-[10px] font-medium uppercase tracking-[0.1em] backdrop-blur-md ${className}`}
      style={{ background: "rgba(4,6,6,0.94)", borderColor: "rgba(255,255,255,0.2)", color: "#ffffff" }}
    >
      {children}
    </span>
  );
}


export function Panel({ title, icon, right, children, className = "" }: { title?: string; icon?: ReactNode; right?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={`gcard min-w-0 transition-colors duration-300 ${className}`}>
      {(title || right) && (
        <header className="flex items-center justify-between gap-2 px-5 pb-1.5 pt-4">
          <h3 className="flex items-center gap-2 text-[11px] font-medium uppercase tracking-[0.16em]" style={{ color: "var(--text-2)" }}>
            {icon}
            {title}
          </h3>
          {right}
        </header>
      )}
      <div className="px-5 pb-5 pt-2">{children}</div>
    </section>
  );
}

export function StatusBadge({ status }: { status: string }) {
  const map: Record<string, string> = {
    ONLINE: "bg-emerald-400/15 text-emerald-300 border-emerald-400/30",
    IN_FLIGHT: "bg-emerald-400/15 text-emerald-300 border-emerald-400/30",
    OFFLINE: "bg-zinc-400/10 text-zinc-400 border-white/10",
    MAINTENANCE: "bg-amber-400/15 text-amber-300 border-amber-400/30",
    ARCHIVED: "bg-zinc-400/10 text-zinc-500 border-white/10",
    HEALTHY: "bg-emerald-400/15 text-emerald-300 border-emerald-400/30",
    WARNING: "bg-amber-400/15 text-amber-300 border-amber-400/30",
    CRITICAL: "bg-red-400/15 text-red-300 border-red-400/30",
    UNKNOWN: "bg-zinc-400/10 text-zinc-400 border-white/10",
    OK: "bg-emerald-400/15 text-emerald-300 border-emerald-400/30",
    ACTIVE: "bg-red-400/15 text-red-300 border-red-400/30",
    ACKNOWLEDGED: "bg-amber-400/15 text-amber-300 border-amber-400/30",
    RESOLVED: "bg-emerald-400/15 text-emerald-300 border-emerald-400/30",
  };
  const dot: Record<string, string> = {
    ONLINE: "bg-emerald-400", IN_FLIGHT: "bg-emerald-400", OFFLINE: "bg-zinc-500",
    MAINTENANCE: "bg-amber-400", HEALTHY: "bg-emerald-400", WARNING: "bg-amber-400",
    CRITICAL: "bg-red-400 animate-pulse", ACTIVE: "bg-red-400 animate-pulse",
  };
  return (
    <span className={`inline-flex items-center gap-1.5 rounded-md border px-1.5 py-[1px] text-[10px] font-semibold uppercase tracking-[0.08em] ${map[status] ?? "bg-zinc-400/10 text-zinc-300 border-white/10"}`}>
      <span className={`h-1.5 w-1.5 rounded-full ${dot[status] ?? "bg-zinc-400"}`} />
      {status.replaceAll("_", " ")}
    </span>
  );
}

export function SeverityBadge({ severity }: { severity: string }) {
  const map: Record<string, string> = {
    INFORMATION: "bg-sky-400/15 text-sky-300 border-sky-400/30",
    WARNING: "bg-amber-400/15 text-amber-300 border-amber-400/30",
    HIGH: "bg-orange-400/15 text-orange-300 border-orange-400/30",
    CRITICAL: "bg-red-400/15 text-red-300 border-red-400/30",
  };
  return <span className={`inline-flex rounded-md border px-1.5 py-[1px] text-[10px] font-semibold uppercase tracking-[0.08em] ${map[severity] ?? "bg-zinc-400/10 text-zinc-300 border-white/10"}`}>{severity}</span>;
}

export function SimBadge() {
  return <span className="inline-flex items-center rounded-[5px] border border-orange-400/50 bg-orange-400/10 px-1.5 py-[1px] text-[9px] font-bold leading-[1.5] tracking-[0.14em] text-orange-300">SIM</span>;
}

export function BatteryBar({ pct }: { pct: number | null }) {
  if (pct === null || pct === undefined) return <span className="text-zinc-500 text-xs">—</span>;
  const color = pct <= 10 ? "#ff5f55" : pct <= 25 ? "#f3b54a" : "var(--mint)";
  return (
    <div className="flex items-center gap-2">
      <div className="h-1.5 w-20 overflow-hidden rounded-full" style={{ background: "var(--line-strong)" }}>
        <div
          className="h-full rounded-full"
          style={{ width: `${Math.max(0, Math.min(100, pct))}%`, background: `linear-gradient(90deg, color-mix(in srgb, ${color} 70%, transparent), ${color})`, boxShadow: `0 0 8px color-mix(in srgb, ${color} 55%, transparent)` }}
        />
      </div>
      <span className="text-xs text-zinc-300">{pct.toFixed(0)}%</span>
    </div>
  );
}

export function Loading({ label = "Loading…" }: { label?: string }) {
  return (
    <div className="flex items-center gap-2 py-10 text-sm text-zinc-400">
      <Loader2 className="h-4 w-4 animate-spin" /> {label}
    </div>
  );
}

export function ErrorState({ error, onRetry }: { error: unknown; onRetry?: () => void }) {
  const msg = error instanceof Error ? error.message : "Request failed";
  return (
    <div className="flex flex-col items-start gap-3 rounded-2xl border border-red-400/30 bg-red-400/5 p-5">
      <p className="flex items-center gap-2 text-sm font-medium text-red-300">
        <AlertTriangle className="h-4 w-4" /> Backend unavailable or request failed
      </p>
      <p className="text-xs text-zinc-400">{msg}. Check that the API gateway is running (docker compose up) — no placeholder data is shown.</p>
      {onRetry && (
        <button onClick={onRetry} className="inline-flex items-center gap-1.5 rounded-lg border border-white/15 bg-white/5 px-3 py-1.5 text-xs hover:bg-white/10">
          <RefreshCw className="h-3.5 w-3.5" /> Retry
        </button>
      )}
    </div>
  );
}

export function Empty({ label }: { label: string }) {
  return (
    <div className="flex flex-col items-center gap-2.5 py-10 text-center">
      <span className="flex h-9 w-9 items-center justify-center rounded-full border" style={{ borderColor: "var(--line)", background: "var(--inset)", color: "var(--text-3)" }}>
        <Radar className="h-4 w-4" />
      </span>
      <p className="max-w-sm text-sm" style={{ color: "var(--text-3)" }}>{label}</p>
    </div>
  );
}

export function PrimaryBtn({ children, onClick, disabled, className = "" }: { children: ReactNode; onClick?: () => void; disabled?: boolean; className?: string }) {
  return (
    <button
      onClick={onClick}
      disabled={disabled}
      className={`fill-accent inline-flex items-center gap-1.5 rounded-[9px] px-3.5 py-2 text-xs font-semibold shadow-[0_6px_18px_-4px_rgba(255,125,31,0.45)] transition disabled:cursor-not-allowed disabled:opacity-40 ${className}`}
    >
      {children}
    </button>
  );
}

export function GhostBtn({ children, onClick, disabled, className = "" }: { children: ReactNode; onClick?: () => void; disabled?: boolean; className?: string }) {
  return (
    <button
      onClick={onClick}
      disabled={disabled}
      className={`inline-flex items-center gap-1.5 rounded-[9px] border border-[color:var(--line-strong)] bg-[color:var(--inset)] px-3 py-1.5 text-xs text-[color:var(--text-2)] transition hover:border-[color:var(--line-strong)] hover:text-[color:var(--text)] disabled:cursor-not-allowed disabled:opacity-40 ${className}`}
    >
      {children}
    </button>
  );
}

export function inputCls() {
  return "w-full rounded-[10px] border border-[color:var(--line-strong)] bg-[color:var(--inset-2)] px-3 py-2 text-sm text-[color:var(--text)] outline-none transition placeholder:text-[color:var(--text-3)] focus:border-[color:var(--orange)]";
}

export function selectCls() {
  return "rounded-lg border border-white/10 bg-black/40 px-3 py-2 text-sm outline-none focus:border-orange-400/60";
}

export function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="block">
      <span className="micro mb-1.5 block">{label}</span>
      {children}
    </label>
  );
}

export function fmtAge(iso: string | null): string {
  if (!iso) return "never";
  const s = Math.max(0, (Date.now() - new Date(iso).getTime()) / 1000);
  if (s < 5) return "live";
  if (s < 60) return `${s.toFixed(0)}s ago`;
  if (s < 3600) return `${(s / 60).toFixed(0)}m ago`;
  return `${(s / 3600).toFixed(1)}h ago`;
}

export function fmtDate(iso: string | null | undefined): string {
  if (!iso) return "—";
  return new Date(iso).toLocaleString();
}

export function num(v: number | null | undefined, unit = "", digits = 1): string {
  if (v === null || v === undefined || Number.isNaN(v)) return "—";
  return `${v.toFixed(digits)}${unit}`;
}
