"use client";

import { useId, useMemo, useState } from "react";

interface Pt { x?: string; y: number | null }

/** Catmull-Rom → cubic Bézier smoothing for buttery curves. */
function smoothPath(pts: { x: number; y: number }[]): string {
  if (pts.length < 2) return "";
  let d = `M ${pts[0].x} ${pts[0].y}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[i - 1] ?? pts[i];
    const p1 = pts[i];
    const p2 = pts[i + 1];
    const p3 = pts[i + 2] ?? p2;
    const c1x = p1.x + (p2.x - p0.x) / 6;
    const c1y = p1.y + (p2.y - p0.y) / 6;
    const c2x = p2.x - (p3.x - p1.x) / 6;
    const c2y = p2.y - (p3.y - p1.y) / 6;
    d += ` C ${c1x.toFixed(1)} ${c1y.toFixed(1)}, ${c2x.toFixed(1)} ${c2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
  }
  return d;
}

export function LineChart({ data, color = "#f97316", height = 120, unit = "" }: { data: Pt[]; color?: string; height?: number; unit?: string }) {
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  const [hover, setHover] = useState<number | null>(null);

  const pts = useMemo(() => {
    const clean = data.filter((p) => p.y !== null && Number.isFinite(p.y));
    if (clean.length < 2) return [] as { x: number; y: number; v: number }[];
    const w = 560;
    const vals = clean.map((p) => p.y as number);
    const min = Math.min(...vals);
    const max = Math.max(...vals);
    const range = max - min || 1;
    const pad = range * 0.18;
    const lo = min - pad;
    const hi = max + pad;
    return clean.map((p, i) => ({
      x: (i / (clean.length - 1)) * w,
      y: height - 8 - (((p.y as number) - lo) / (hi - lo)) * (height - 16),
      v: p.y as number,
    }));
  }, [data, height]);

  if (pts.length < 2) return <p className="py-4 text-center text-xs text-zinc-500">Not enough data points yet</p>;

  const line = smoothPath(pts);
  const area = `${line} L ${pts[pts.length - 1].x} ${height} L 0 ${height} Z`;
  const last = pts[pts.length - 1];
  const vals = pts.map((p) => p.v);
  const h = hover !== null ? pts[Math.min(hover, pts.length - 1)] : null;

  return (
    <div className="relative">
      <svg
        viewBox={`0 0 560 ${height}`}
        className="w-full cursor-crosshair"
        preserveAspectRatio="none"
        style={{ height }}
        onMouseMove={(e) => {
          const rect = (e.currentTarget as SVGSVGElement).getBoundingClientRect();
          const ratio = (e.clientX - rect.left) / rect.width;
          setHover(Math.round(ratio * (pts.length - 1)));
        }}
        onMouseLeave={() => setHover(null)}
      >
        <defs>
          <linearGradient id={`lg-${uid}`} x1="0" y1="0" x2="1" y2="0">
            <stop offset="0%" stopColor={color} stopOpacity="0.45" />
            <stop offset="55%" stopColor={color} stopOpacity="0.95" />
            <stop offset="100%" stopColor={color} />
          </linearGradient>
          <linearGradient id={`ag-${uid}`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={color} stopOpacity="0.34" />
            <stop offset="100%" stopColor={color} stopOpacity="0" />
          </linearGradient>
        </defs>
        {[0.25, 0.5, 0.75].map((f) => (
          <line key={f} x1="0" x2="560" y1={height * f} y2={height * f} stroke="var(--chart-grid)" strokeDasharray="3 5" strokeWidth="1" vectorEffect="non-scaling-stroke" />
        ))}
        <path d={area} fill={`url(#ag-${uid})`} />
        <path d={line} fill="none" stroke={`url(#lg-${uid})`} strokeWidth="2.4" strokeLinecap="round" vectorEffect="non-scaling-stroke" style={{ filter: `drop-shadow(0 3px 8px ${color}66)` }} />
        {h && (
          <g>
            <line x1={h.x} x2={h.x} y1="0" y2={height} stroke="var(--line-strong)" strokeWidth="1" vectorEffect="non-scaling-stroke" />
            <circle cx={h.x} cy={h.y} r="7" fill={color} opacity="0.25" />
            <circle cx={h.x} cy={h.y} r="3.2" fill={color} stroke="#fff" strokeWidth="1.2" />
          </g>
        )}
        <circle cx={last.x} cy={last.y} r="8" fill={color} opacity="0.22" />
        <circle cx={last.x} cy={last.y} r="3.4" fill={color} stroke="#fff" strokeWidth="1.2" />
      </svg>
      {h && hover !== null && (
        <div
          className="pointer-events-none absolute -top-1 z-10 -translate-x-1/2 rounded-lg border px-2.5 py-1 text-[11px] font-semibold shadow-xl"
          style={{ left: `${Math.min(94, Math.max(6, (h.x / 560) * 100))}%`, background: "rgba(8, 12, 12, 0.92)", color: "#fff", borderColor: "rgba(255,255,255,0.18)" }}
        >
          {h.v.toFixed(1)}{unit}
        </div>
      )}
      <div className="mt-1 flex justify-between text-[11px] text-zinc-400">
        <span>min {Math.min(...vals).toFixed(1)}{unit}</span>
        <span className="font-semibold text-zinc-100">latest {last.v.toFixed(1)}{unit}</span>
        <span>max {Math.max(...vals).toFixed(1)}{unit}</span>
      </div>
    </div>
  );
}

export function BarChart({ data, color = "#f97316" }: { data: { label: string; value: number }[]; color?: string }) {
  if (!data.length) return <p className="py-4 text-center text-xs text-zinc-500">No data</p>;
  const max = Math.max(...data.map((d) => d.value), 1);
  return (
    <div className="flex h-32 items-end gap-1.5">
      {data.map((d, i) => {
        const pct = (d.value / max) * 100;
        const isMax = d.value === max && max > 0;
        return (
          <div key={i} className="group relative flex flex-1 flex-col items-center justify-end gap-1.5 self-stretch">
            {isMax && d.value > 0 && (
              <span className="absolute -top-0.5 rounded-md bg-white px-1.5 py-0.5 text-[9px] font-bold text-black shadow-lg opacity-0 transition group-hover:opacity-100">{d.value}</span>
            )}
            <div
              className="w-full rounded-t-[6px] transition-all duration-500 group-hover:brightness-125"
              style={{
                height: `${Math.max(3, pct * 0.82)}%`,
                background: `linear-gradient(180deg, ${color} 0%, ${color}59 100%)`,
                boxShadow: isMax ? `0 0 18px ${color}70` : undefined,
                opacity: 0.45 + (d.value / max) * 0.55,
              }}
              title={`${d.label}: ${d.value}`}
            />
            <span className="text-[9px] text-zinc-500">{d.label.slice(5) || d.label}</span>
          </div>
        );
      })}
    </div>
  );
}

/** Compact smooth sparkline for stat tiles and module cards. */
export function Spark({
  data,
  color = "var(--mint)",
  height = 44,
  strokeWidth = 1.8,
  className = "",
}: {
  data: (number | null | undefined)[];
  color?: string;
  height?: number;
  strokeWidth?: number;
  className?: string;
}) {
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  const vals = data.filter((v): v is number => typeof v === "number" && Number.isFinite(v));
  if (vals.length < 2) return <div className={className} style={{ height }} />;
  const w = 200;
  const min = Math.min(...vals);
  const max = Math.max(...vals);
  const range = max - min || 1;
  const pts = vals.map((v, i) => ({ x: (i / (vals.length - 1)) * w, y: height - 5 - ((v - min) / range) * (height - 12) }));
  const line = smoothPath(pts);
  const area = `${line} L ${w} ${height} L 0 ${height} Z`;
  const last = pts[pts.length - 1];
  return (
    <svg viewBox={`0 0 ${w} ${height}`} preserveAspectRatio="none" className={className} style={{ height, width: "100%", overflow: "visible" }} aria-hidden>
      <defs>
        <linearGradient id={`sp-${uid}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={color} stopOpacity="0.34" />
          <stop offset="100%" stopColor={color} stopOpacity="0" />
        </linearGradient>
      </defs>
      <path d={area} fill={`url(#sp-${uid})`} />
      <path d={line} fill="none" stroke={color} strokeWidth={strokeWidth} strokeLinecap="round" vectorEffect="non-scaling-stroke" style={{ filter: "drop-shadow(0 2px 6px color-mix(in srgb, currentColor 40%, transparent))" }} />
      <circle cx={last.x} cy={last.y} r="2.4" fill={color} vectorEffect="non-scaling-stroke" />
    </svg>
  );
}

export function Donut({ segments }: { segments: { label: string; value: number; color: string }[] }) {
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  const total = segments.reduce((a, s) => a + s.value, 0);
  if (!total) return <p className="py-4 text-center text-xs text-zinc-500">No data</p>;
  const r = 44;
  const c = 2 * Math.PI * r;
  let offset = 0;
  return (
    <div className="flex items-center gap-4">
      <div className="relative shrink-0">
        <svg width="110" height="110" viewBox="0 0 110 110" className="-rotate-90" style={{ filter: "drop-shadow(0 6px 16px rgba(0,0,0,0.35))" }}>
          <defs>
            {segments.map((s, i) => (
              <linearGradient key={i} id={`dg-${uid}-${i}`} x1="0" y1="0" x2="1" y2="1">
                <stop offset="0%" stopColor={s.color} />
                <stop offset="100%" stopColor={s.color} stopOpacity="0.55" />
              </linearGradient>
            ))}
          </defs>
          <circle cx="55" cy="55" r={r} fill="none" stroke="var(--chart-grid)" strokeWidth="12" />
          {segments.map((s, i) => {
            const frac = s.value / total;
            const el = (
              <circle key={i} cx="55" cy="55" r={r} fill="none" stroke={`url(#dg-${uid}-${i})`} strokeWidth="12" strokeLinecap="round" strokeDasharray={`${Math.max(0, frac * c - 3)} ${c}`} strokeDashoffset={-offset * c} />
            );
            offset += frac;
            return el;
          })}
        </svg>
        <div className="absolute inset-0 flex flex-col items-center justify-center">
          <span className="text-xl font-light leading-none text-zinc-100">{total}</span>
          <span className="text-[9px] uppercase tracking-wider text-zinc-500">total</span>
        </div>
      </div>
      <ul className="flex-1 space-y-1.5 text-xs">
        {segments.map((s, i) => (
          <li key={i} className="flex items-center gap-2 text-zinc-300">
            <span className="h-2.5 w-2.5 shrink-0 rounded-[4px]" style={{ background: `linear-gradient(135deg, ${s.color}, ${s.color}88)`, boxShadow: `0 2px 8px ${s.color}66` }} />
            {s.label} <span className="ml-auto pl-4 font-semibold text-zinc-100">{s.value}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}
