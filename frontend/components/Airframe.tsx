"use client";

import { useId } from "react";

/* ── Top-view quadcopter hologram (schematic, not telemetry) ─────────── */
export function DroneGlyph({ className = "" }: { className?: string }) {
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  const rotor = (cx: number, cy: number, key: string) => (
    <g key={key}>
      <ellipse cx={cx} cy={cy} rx="50" ry="14.5" strokeOpacity="0.85" />
      <ellipse cx={cx} cy={cy} rx="29" ry="8" strokeOpacity="0.4" strokeDasharray="4 4" />
      <circle cx={cx} cy={cy} r="4" fill={`url(#dg-${uid})`} stroke="none" />
    </g>
  );
  return (
    <svg viewBox="0 0 360 230" className={className} fill="none" aria-hidden>
      <defs>
        <linearGradient id={`dg-${uid}`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#e8fff0" />
          <stop offset="45%" stopColor="#9beab3" />
          <stop offset="100%" stopColor="#3aa873" />
        </linearGradient>
        <radialGradient id={`dgl-${uid}`} cx="50%" cy="50%" r="50%">
          <stop offset="0%" stopColor="#93e5ab" stopOpacity="0.22" />
          <stop offset="65%" stopColor="#93e5ab" stopOpacity="0.05" />
          <stop offset="100%" stopColor="#93e5ab" stopOpacity="0" />
        </radialGradient>
        <filter id={`dgf-${uid}`} x="-40%" y="-40%" width="180%" height="180%">
          <feGaussianBlur stdDeviation="3" result="b" />
          <feMerge>
            <feMergeNode in="b" />
            <feMergeNode in="SourceGraphic" />
          </feMerge>
        </filter>
      </defs>
      {/* scan halo */}
      <ellipse cx="180" cy="115" rx="170" ry="106" fill={`url(#dgl-${uid})`} />
      <ellipse cx="180" cy="115" rx="152" ry="92" stroke="#93e5ab" strokeOpacity="0.22" strokeDasharray="2 7" />
      <ellipse cx="180" cy="115" rx="120" ry="72" stroke="#93e5ab" strokeOpacity="0.13" />
      {/* arms + rotors + fuselage */}
      <g stroke={`url(#dg-${uid})`} strokeWidth="1.6" strokeLinecap="round" filter={`url(#dgf-${uid})`}>
        <line x1="162" y1="108" x2="98" y2="66" />
        <line x1="198" y1="108" x2="262" y2="66" />
        <line x1="162" y1="124" x2="98" y2="166" />
        <line x1="198" y1="124" x2="262" y2="166" />
        {rotor(98, 66, "tl")}
        {rotor(262, 66, "tr")}
        {rotor(98, 166, "bl")}
        {rotor(262, 166, "br")}
        <path d="M180 88 L197 103 L197 127 L188 142 L172 142 L163 127 L163 103 Z" strokeOpacity="0.95" />
        <path d="M180 88 L180 142" strokeOpacity="0.35" />
        <circle cx="180" cy="131" r="7" strokeOpacity="0.8" />
        <circle cx="180" cy="131" r="2.4" fill={`url(#dg-${uid})`} stroke="none" />
      </g>
      <ellipse cx="180" cy="114" rx="6" ry="10" fill="#c3f7d4" opacity="0.9" filter={`url(#dgf-${uid})`} />
    </svg>
  );
}

/* ── Segmented readiness meter ──────────────────────────────────────── */
export function SegMeter({ pct, segments = 18 }: { pct: number; segments?: number }) {
  const filled = Math.round((Math.max(0, Math.min(100, pct)) / 100) * segments);
  return (
    <div
      className="flex flex-1 items-center gap-[3px]"
      role="meter"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(pct)}
      title={`${Math.round(pct)}% — composite of airframe health, battery level, battery health, signal and link quality`}
    >
      {Array.from({ length: segments }).map((_, i) => (
        <span
          key={i}
          className="h-[10px] flex-1 rounded-[2px]"
          style={
            i < filled
              ? {
                  background: "linear-gradient(180deg, #d3f8df 0%, #8ce5a8 52%, #4bb97a 100%)",
                  boxShadow: i === filled - 1 ? "0 0 10px rgba(140, 229, 168, 0.65)" : undefined,
                }
              : { background: "var(--line)" }
          }
        />
      ))}
    </div>
  );
}

/* ── Subsystem level bars (battery / signal / gps) ──────────────────── */
export function SubsystemBars({ items }: { items: { label: string; value: number | null }[] }) {
  return (
    <div>
      <div className="flex gap-2">
        <div className="flex h-[104px] w-5 flex-col justify-between text-right text-[8px] leading-none t3">
          {[100, 75, 50, 25, 0].map((n) => (
            <span key={n}>{n}</span>
          ))}
        </div>
        <div className="relative flex h-[104px] flex-1 items-end gap-2.5 border-b" style={{ borderColor: "var(--line-strong)" }}>
          {[25, 50, 75].map((g) => (
            <span key={g} className="pointer-events-none absolute inset-x-0 border-t" style={{ bottom: `${g}%`, borderColor: "var(--line)" }} />
          ))}
          {items.map((it) => {
            const v = it.value === null ? 0 : Math.max(0, Math.min(100, it.value));
            return (
              <div key={it.label} className="relative flex h-full flex-1 flex-col items-center justify-end">
                {it.value !== null && <span className="mb-1 text-[9px] font-semibold t2">{v.toFixed(0)}%</span>}
                <div
                  className="w-full max-w-[48px] rounded-t-[3px]"
                  style={{
                    height: `${v}%`,
                    minHeight: 2,
                    background: "linear-gradient(180deg, rgba(196,247,213,0.95) 0%, rgba(99,209,140,0.6) 52%, rgba(40,120,80,0.22) 100%)",
                    borderTop: "1px solid rgba(214,251,225,0.7)",
                    boxShadow: "0 0 18px rgba(147, 229, 171, 0.2)",
                  }}
                />
              </div>
            );
          })}
        </div>
      </div>
      <div className="mt-1.5 flex gap-2">
        <span className="w-5" />
        <div className="flex flex-1 gap-2.5">
          {items.map((it) => (
            <span key={it.label} className="flex-1 text-center text-[9px] font-medium uppercase tracking-[0.12em] t3">
              {it.label}
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}

/* ── Signal history histogram ───────────────────────────────────────── */
export function SignalHistogram({ values, times }: { values: number[]; times?: string[] }) {
  if (!values.length) return <p className="py-10 text-center text-xs t3">No samples in this window yet</p>;
  const shown = values.slice(-54);
  return (
    <div>
      <div className="flex gap-2">
        <div className="flex h-[112px] w-5 flex-col justify-between text-right text-[8px] leading-none t3">
          {[100, 75, 50, 25, 0].map((n) => (
            <span key={n}>{n}</span>
          ))}
        </div>
        <div className="relative h-[112px] flex-1 border-b" style={{ borderColor: "var(--line-strong)" }}>
          {[25, 50, 75].map((g) => (
            <span key={g} className="pointer-events-none absolute inset-x-0 border-t" style={{ bottom: `${g}%`, borderColor: "var(--line)" }} />
          ))}
          <div className="absolute inset-0 flex items-end gap-[2px]">
            {shown.map((raw, i) => {
              const val = Math.max(0, Math.min(100, raw));
              const bg =
                val >= 72
                  ? "linear-gradient(180deg, #d0f9dd 0%, #6fd694 38%, rgba(46,130,88,0.3) 100%)"
                  : val >= 45
                    ? "linear-gradient(180deg, #ffe3a8 0%, #f3b54a 38%, rgba(150,100,25,0.28) 100%)"
                    : "linear-gradient(180deg, #ffb6b0 0%, #ff5f55 38%, rgba(150,40,35,0.28) 100%)";
              return <span key={i} className="flex-1 rounded-t-[1.5px]" style={{ height: `${Math.max(3, val)}%`, background: bg }} title={`Signal ${val.toFixed(0)}%`} />;
            })}
          </div>
        </div>
      </div>
      {times && times.length > 0 && (
        <div className="mt-1.5 flex justify-between pl-7 text-[9px] t3">
          {times.map((t, i) => (
            <span key={i}>{t}</span>
          ))}
        </div>
      )}
    </div>
  );
}

/* ── Battery pack visual (cells lit proportional to charge) ─────────── */
export function BatteryPack({ pct, className = "" }: { pct: number | null; className?: string }) {
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  const v = pct === null ? 0 : Math.max(0, Math.min(100, pct));
  const cells = 6;
  const lit = Math.round((v / 100) * cells);
  return (
    <svg viewBox="0 0 164 92" className={className} fill="none" aria-hidden>
      <defs>
        <linearGradient id={`bp-${uid}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="#dcffe7" />
          <stop offset="50%" stopColor="#8ce5a8" />
          <stop offset="100%" stopColor="#2c9a68" />
        </linearGradient>
        <filter id={`bpf-${uid}`} x="-50%" y="-50%" width="200%" height="200%">
          <feGaussianBlur stdDeviation="3.4" result="b" />
          <feMerge>
            <feMergeNode in="b" />
            <feMergeNode in="SourceGraphic" />
          </feMerge>
        </filter>
      </defs>
      <rect x="10" y="14" width="136" height="64" rx="10" stroke="#93e5ab" strokeOpacity="0.45" strokeWidth="1.2" />
      <rect x="148" y="35" width="9" height="22" rx="3" fill="#93e5ab" fillOpacity="0.5" />
      <path d="M20 22 H136" stroke="#ffffff" strokeOpacity="0.2" strokeLinecap="round" />
      {Array.from({ length: cells }).map((_, i) => {
        const on = i < lit;
        return (
          <rect
            key={i}
            x={22 + i * 19}
            y="27"
            width="13"
            height="38"
            rx="3.5"
            fill={on ? `url(#bp-${uid})` : "rgba(255,255,255,0.05)"}
            stroke={on ? "none" : "rgba(255,255,255,0.14)"}
            filter={on ? `url(#bpf-${uid})` : undefined}
          />
        );
      })}
    </svg>
  );
}

/* ── Spinning rotor visual (spins only while airborne) ──────────────── */
export function RotorVisual({ spinning }: { spinning: boolean }) {
  return (
    <svg viewBox="0 0 96 96" className="h-[74px] w-[74px] shrink-0" fill="none" aria-hidden>
      <circle cx="48" cy="48" r="42" stroke="var(--line)" />
      <circle cx="48" cy="48" r="42" stroke="var(--line-strong)" strokeDasharray="3 9" />
      <g className={spinning ? "rotor-spin" : ""} style={{ transformOrigin: "48px 48px" }}>
        <ellipse cx="48" cy="48" rx="36" ry="6.5" fill="rgba(147,229,171,0.16)" stroke="rgba(147,229,171,0.55)" />
        <ellipse cx="48" cy="48" rx="36" ry="6.5" fill="rgba(147,229,171,0.1)" stroke="rgba(147,229,171,0.4)" transform="rotate(60 48 48)" />
        <ellipse cx="48" cy="48" rx="36" ry="6.5" fill="rgba(147,229,171,0.08)" stroke="rgba(147,229,171,0.32)" transform="rotate(120 48 48)" />
      </g>
      <circle cx="48" cy="48" r="6" fill="var(--panel-solid)" stroke="var(--line-strong)" />
      <circle cx="48" cy="48" r="2" fill="var(--mint)" />
    </svg>
  );
}

/* ── Compass rose (needle follows real heading) ─────────────────────── */
export function CompassRose({ heading, size = 88 }: { heading: number | null; size?: number }) {
  const h = heading ?? 0;
  return (
    <div className="relative shrink-0" style={{ width: size, height: size }} title={heading !== null ? `Heading ${heading.toFixed(0)}°` : "Heading unavailable"}>
      <svg viewBox="0 0 96 96" className="h-full w-full">
        <circle cx="48" cy="48" r="43" fill="none" stroke="var(--line-strong)" />
        <circle cx="48" cy="48" r="35" fill="none" stroke="var(--line)" strokeDasharray="1 5" />
        {Array.from({ length: 24 }).map((_, i) => {
          const a = (i * 15 * Math.PI) / 180;
          const r1 = i % 6 === 0 ? 37 : 40;
          return (
            <line
              key={i}
              x1={48 + Math.sin(a) * r1}
              y1={48 - Math.cos(a) * r1}
              x2={48 + Math.sin(a) * 43}
              y2={48 - Math.cos(a) * 43}
              stroke="var(--line-strong)"
              strokeWidth={i % 6 === 0 ? 1.4 : 0.8}
            />
          );
        })}
        <g transform={`rotate(${h} 48 48)`}>
          <path d="M48 21 L53 48 L43 48 Z" fill="var(--orange)" style={{ filter: "drop-shadow(0 0 6px rgba(255,125,31,0.55))" }} />
          <path d="M48 75 L53 48 L43 48 Z" fill="var(--line-strong)" />
        </g>
        <circle cx="48" cy="48" r="3.2" fill="var(--panel-solid)" stroke="var(--text-2)" />
        <text x="48" y="12" textAnchor="middle" fontSize="8.5" fontWeight="600" fill="var(--text)">N</text>
        <text x="90" y="51" textAnchor="middle" fontSize="7.5" fill="var(--text-3)">E</text>
        <text x="48" y="93" textAnchor="middle" fontSize="7.5" fill="var(--text-3)">S</text>
        <text x="6" y="51" textAnchor="middle" fontSize="7.5" fill="var(--text-3)">W</text>
      </svg>
    </div>
  );
}

/* ── Artificial horizon (pitch ladder + bank pointer) ──────────────── */
export function AttitudeIndicator({ pitch, roll, size = 132 }: { pitch: number | null; roll: number | null; size?: number }) {
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  const p = pitch ?? 0;
  const r = roll ?? 0;
  const ppd = 2.1; // px per degree of pitch
  return (
    <div
      className="relative shrink-0"
      style={{ width: size, height: size }}
      title={pitch !== null && roll !== null ? `Pitch ${pitch.toFixed(1)}° · Roll ${roll.toFixed(1)}°` : "Attitude unavailable"}
      aria-label="Attitude indicator"
    >
      <svg viewBox="0 0 120 120" className="h-full w-full">
        <defs>
          <clipPath id={`ai-${uid}`}>
            <circle cx="60" cy="60" r="54" />
          </clipPath>
          <linearGradient id={`sky-${uid}`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#123a2c" />
            <stop offset="100%" stopColor="#1d5c42" />
          </linearGradient>
          <linearGradient id={`gnd-${uid}`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#241a12" />
            <stop offset="100%" stopColor="#3a291b" />
          </linearGradient>
        </defs>
        <circle cx="60" cy="60" r="54" fill="var(--inset-2)" />
        <g clipPath={`url(#ai-${uid})`}>
          <g transform={`rotate(${-r} 60 60)`}>
            <g transform={`translate(0 ${p * ppd})`}>
              <rect x="-100" y="-220" width="320" height="280" fill={`url(#sky-${uid})`} />
              <rect x="-100" y="60" width="320" height="280" fill={`url(#gnd-${uid})`} />
              <line x1="-100" x2="220" y1="60" y2="60" stroke="var(--mint)" strokeWidth="1.3" />
              {[-30, -20, -10, 10, 20, 30].map((deg) => {
                const y = 60 - deg * ppd;
                const w = deg % 20 === 0 ? 24 : 14;
                return (
                  <g key={deg}>
                    <line x1={60 - w} x2={60 + w} y1={y} y2={y} stroke="rgba(255,255,255,0.55)" strokeWidth="0.9" />
                    <text x={60 + w + 4} y={y + 2.4} fontSize="6" fill="rgba(255,255,255,0.7)">{Math.abs(deg)}</text>
                    <text x={60 - w - 9} y={y + 2.4} fontSize="6" fill="rgba(255,255,255,0.7)">{Math.abs(deg)}</text>
                  </g>
                );
              })}
            </g>
          </g>
        </g>
        {/* bank scale */}
        {[-60, -45, -30, -15, 0, 15, 30, 45, 60].map((a) => {
          const rad = ((a - 90) * Math.PI) / 180;
          const r1 = a % 30 === 0 ? 48 : 50;
          return (
            <line
              key={a}
              x1={60 + Math.cos(rad) * r1}
              y1={60 + Math.sin(rad) * r1}
              x2={60 + Math.cos(rad) * 53}
              y2={60 + Math.sin(rad) * 53}
              stroke="var(--line-strong)"
              strokeWidth={a === 0 ? 1.6 : 1}
            />
          );
        })}
        <g transform={`rotate(${-r} 60 60)`}>
          <path d="M60 8 l4.2 7 h-8.4 z" fill="var(--orange)" />
        </g>
        {/* fixed aircraft reticle */}
        <g stroke="var(--orange)" strokeWidth="2" strokeLinecap="round">
          <line x1="30" y1="60" x2="48" y2="60" />
          <line x1="72" y1="60" x2="90" y2="60" />
          <line x1="48" y1="60" x2="52" y2="60" strokeWidth="1.2" />
          <line x1="68" y1="60" x2="72" y2="60" strokeWidth="1.2" />
          <circle cx="60" cy="60" r="2.6" fill="var(--orange)" stroke="none" />
        </g>
        <circle cx="60" cy="60" r="54" fill="none" stroke="var(--line-strong)" />
      </svg>
    </div>
  );
}

/* ── Moving vertical tape instrument (speed / altitude / vario) ────── */
export function VerticalTape({
  value, unit = "", label, step = 10, digits = 1, height = 132, signed = false,
}: {
  value: number | null; unit?: string; label: string; step?: number; digits?: number; height?: number; signed?: boolean;
}) {
  const v = value ?? 0;
  const center = Math.round(v / step) * step;
  const ticks = Array.from({ length: 9 }, (_, i) => center + (i - 4) * step);
  const fmt = (t: number) => (signed && t > 0 ? `+${t.toFixed(0)}` : t.toFixed(0));
  return (
    <div className="flex min-w-0 flex-col items-center" style={{ height }} aria-label={`${label} tape`}>
      <span className="micro mb-1 !text-[8px] whitespace-nowrap">{label}</span>
      <div className="relative w-full flex-1 overflow-hidden rounded-[6px] border" style={{ borderColor: "var(--line-strong)", background: "var(--inset)" }}>
        {ticks.map((t) => {
          const y = 50 - ((t - v) / step) * 25;
          if (y < -8 || y > 108) return null;
          const major = Math.abs(t % (step * 2)) < 1e-9;
          return (
            <div key={t} className="absolute inset-x-0 flex items-center gap-1" style={{ top: `${y}%`, transform: "translateY(-50%)" }}>
              <span className="ml-auto text-[8px] tabular-nums" style={{ color: major ? "var(--text-2)" : "var(--text-3)" }}>{fmt(t)}</span>
              <span className="mr-0.5 h-px" style={{ width: major ? 10 : 5, background: "var(--line-strong)" }} />
            </div>
          );
        })}
        <div className="pointer-events-none absolute inset-x-0 top-1/2 -translate-y-1/2 border-y" style={{ borderColor: "var(--orange)", background: "color-mix(in srgb, var(--orange) 12%, transparent)", boxShadow: "0 0 10px rgba(255,125,31,0.25)" }} />
      </div>
      <span className="mt-1 whitespace-nowrap text-[12px] font-semibold tabular-nums t1">
        {value === null ? "—" : `${v.toFixed(digits)}${unit}`}
      </span>
    </div>
  );
}

/* ── Animated link equalizer bars (top bar uplink indicator) ────────── */
export function Equalizer({ active }: { active: boolean }) {
  const delays = [0, 0.2, 0.42, 0.1, 0.3, 0.5, 0.16, 0.36, 0.06, 0.26];
  return (
    <div className="flex h-5 items-end gap-[2.5px]" aria-hidden>
      {delays.map((d, i) => (
        <span
          key={i}
          className={`h-full w-[3px] rounded-[1px] ${active ? "eq-bar" : ""}`}
          style={{
            background: active ? "linear-gradient(180deg, #d9ffe5 0%, #7fe0a0 60%, #3f9e6c 100%)" : "var(--line-strong)",
            animationDelay: `${d}s`,
            transformOrigin: "bottom",
            transform: active ? undefined : `scaleY(${0.25 + (i % 3) * 0.12})`,
            boxShadow: active ? "0 0 6px rgba(127,224,160,0.45)" : undefined,
          }}
        />
      ))}
    </div>
  );
}
