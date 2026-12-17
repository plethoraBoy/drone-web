"use client";

import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import {
  LayoutDashboard, Radio, Plane, MapPin, Route, Activity, Database, Image as ImageIcon,
  Bell, Wrench, BarChart3, Plug, ShieldCheck, Search, LogOut, X, Sun, Moon, Clock, Crosshair, Signal,
  MoreHorizontal,
} from "lucide-react";
import { Fragment, ReactNode, useEffect, useState } from "react";
import { useAuthStore } from "@/stores/auth";
import { api, bootstrapSession } from "@/lib/api";
import { useQuery } from "@tanstack/react-query";
import { useFleetWs } from "@/hooks/useFleetWs";
import { useThemeStore, applyTheme } from "@/stores/theme";
import { Equalizer } from "@/components/Airframe";

type NavItem = { href: string; label: string; icon: typeof Plane };

const NAV_GROUPS: { label: string; items: NavItem[] }[] = [
  {
    label: "Operations",
    items: [
      { href: "/overview", label: "Overview", icon: LayoutDashboard },
      { href: "/live", label: "Live Operations", icon: Radio },
      { href: "/fleet", label: "Drone Fleet", icon: Plane },
      { href: "/tracking", label: "Live Tracking", icon: MapPin },
      { href: "/missions", label: "Flight Missions", icon: Route },
    ],
  },
  {
    label: "Intelligence",
    items: [
      { href: "/telemetry", label: "Telemetry", icon: Activity },
      { href: "/data-collection", label: "Data Collection", icon: Database },
      { href: "/media", label: "Media Gallery", icon: ImageIcon },
      { href: "/analytics", label: "Analytics & Reports", icon: BarChart3 },
    ],
  },
  {
    label: "Platform",
    items: [
      { href: "/alerts", label: "Alerts", icon: Bell },
      { href: "/maintenance", label: "Maintenance", icon: Wrench },
      { href: "/integrations", label: "Integrations", icon: Plug },
      { href: "/admin", label: "Administration", icon: ShieldCheck },
    ],
  },
];

const MOBILE_PRIMARY = NAV_GROUPS[0].items.filter((i) =>
  ["/overview", "/live", "/fleet", "/missions"].includes(i.href),
);

function LogoMark() {
  return (
    <svg viewBox="0 0 32 32" className="h-[26px] w-[26px] shrink-0" fill="none" aria-hidden>
      <path d="M16 2.5 L27.5 9.2 V22.8 L16 29.5 L4.5 22.8 V9.2 Z" stroke="var(--text)" strokeWidth="1.4" strokeLinejoin="round" />
      <path d="M10 21 L16 9.5 L22 21 L16 17.8 Z" fill="var(--text)" />
    </svg>
  );
}

function Bar({ label, children, className = "" }: { label: string; children: ReactNode; className?: string }) {
  return (
    <div className={`flex min-w-0 flex-col gap-[3px] ${className}`}>
      <span className="micro !text-[9px] !tracking-[0.18em] whitespace-nowrap">{label}</span>
      {children}
    </div>
  );
}

function VDivider() {
  return <span className="hairline hidden h-8 w-px shrink-0 xl:block" aria-hidden />;
}

/** Icon-only desktop rail button with a hover/focus tooltip. */
function RailItem({ item, active, badge }: { item: NavItem; active: boolean; badge?: number }) {
  const Icon = item.icon;
  return (
    <Link
      href={item.href}
      aria-label={item.label}
      aria-current={active ? "page" : undefined}
      className="group relative flex h-9 w-9 shrink-0 items-center justify-center rounded-full border transition-colors"
      style={
        active
          ? { background: "color-mix(in srgb, var(--orange) 16%, transparent)", borderColor: "color-mix(in srgb, var(--orange) 42%, transparent)", color: "var(--orange)" }
          : { background: "var(--inset)", borderColor: "var(--line)", color: "var(--text-3)" }
      }
    >
      <Icon className="h-[17px] w-[17px]" />
      {badge ? (
        <span
          className="absolute -right-1 -top-1 flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-[9px] font-bold leading-none"
          style={{ background: "var(--red)", color: "#fff" }}
        >
          {badge > 9 ? "9+" : badge}
        </span>
      ) : null}
      <span
        role="tooltip"
        className="pointer-events-none absolute left-full z-50 ml-3 hidden whitespace-nowrap rounded-lg border px-2.5 py-1 text-[11px] font-medium shadow-xl group-hover:block group-focus-visible:block"
        style={{ background: "var(--panel-solid)", borderColor: "var(--line-strong)", color: "var(--text)" }}
      >
        {item.label}
      </span>
    </Link>
  );
}

export function Shell({ children }: { children: ReactNode }) {
  const pathname = usePathname();
  const router = useRouter();
  const { email, role, clear, selectedDroneId, sessionChecked } = useAuthStore();
  const [sheetOpen, setSheetOpen] = useState(false);
  const [sheetClosing, setSheetClosing] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [utc, setUtc] = useState("--:--:--");
  const wsConnected = useFleetWs();

  const theme = useThemeStore((s) => s.theme);
  const toggleTheme = useThemeStore((s) => s.toggle);

  useEffect(() => {
    applyTheme(theme);
  }, [theme]);

  useEffect(() => {
    const tick = () => setUtc(new Date().toLocaleTimeString("en-GB", { timeZone: "UTC", hour12: false }));
    tick();
    const t = setInterval(tick, 1000);
    return () => clearInterval(t);
  }, []);

  useEffect(() => {
    setSheetOpen(false);
    setSheetClosing(false);
  }, [pathname]);

  useEffect(() => {
    if (!sheetOpen) return;
    const prev = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    return () => {
      document.body.style.overflow = prev;
    };
  }, [sheetOpen]);

  useEffect(() => {
    if (!sheetOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setSheetClosing(true);
        window.setTimeout(() => {
          setSheetOpen(false);
          setSheetClosing(false);
        }, 200);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [sheetOpen]);

  useEffect(() => {
    // Validate the HttpOnly cookie session against the API on every page load;
    // bootstrapSession rotates an expired access cookie once before giving up.
    let cancelled = false;
    bootstrapSession().then((valid) => {
      if (!cancelled && !valid) router.replace("/login");
    });
    return () => {
      cancelled = true;
    };
  }, [router]);

  const alertsQ = useQuery({ queryKey: ["alerts-count"], queryFn: () => api.alerts({ status: "ACTIVE", page_size: 1 }), refetchInterval: 20_000, enabled: !!email });
  const activeAlerts = alertsQ.data?.total ?? 0;
  const trackQ = useQuery({ queryKey: ["tracking"], queryFn: () => api.trackingFleet(), refetchInterval: 8000, enabled: !!email });
  const missionsQ = useQuery({ queryKey: ["shell-running-missions"], queryFn: () => api.missions({ status: "RUNNING", page_size: 5 }), enabled: !!email, staleTime: 15_000, retry: 0 });

  const displayName = (email?.split("@")[0] ?? "Operator").replace(/^\w/, (c) => c.toUpperCase());
  const isActive = (href: string) => pathname === href || pathname.startsWith(href + "/");

  const openSheet = () => {
    setSheetClosing(false);
    setSheetOpen(true);
  };
  const closeSheet = () => {
    if (!sheetOpen || sheetClosing) return;
    setSheetClosing(true);
    window.setTimeout(() => {
      setSheetOpen(false);
      setSheetClosing(false);
    }, 200);
  };
  const toggleSheet = () => (sheetOpen ? closeSheet() : openSheet());
  const signOut = async () => {
    // Revoke the cookie session server-side before dropping local state.
    try {
      await api.logout();
    } catch {
      /* best effort: local state is cleared regardless */
    }
    clear();
    router.replace("/login");
  };

  if (!email || !sessionChecked) return <div className="flex h-screen items-center justify-center text-sm t3">Connecting to operations…</div>;

  const drones = trackQ.data ?? [];
  const active = drones.find((d) => d.id === selectedDroneId) ?? drones.find((d) => d.status === "IN_FLIGHT") ?? drones[0];
  const running = missionsQ.data?.items?.[0];
  const missionLabel = running?.name ?? (active ? active.drone_code : "NO ACTIVE");

  const health = active?.health_status;
  const autopilot = !active ? { text: "NO LINK", tone: "pill-gray" } : health === "HEALTHY" ? { text: "NOMINAL", tone: "pill-mint" } : health === "WARNING" ? { text: "CAUTION", tone: "pill-amber" } : health === "CRITICAL" ? { text: "CRITICAL", tone: "pill-red" } : { text: "UNKNOWN", tone: "pill-gray" };
  const sig = active?.signal_strength ?? null;
  const sat = sig === null ? { text: "NO DATA", tone: "pill-gray" } : sig >= 70 ? { text: "STRONG", tone: "pill-mint" } : sig >= 40 ? { text: "FAIR", tone: "pill-amber" } : { text: "WEAK", tone: "pill-red" };
  const moreActive = sheetOpen || !MOBILE_PRIMARY.some((i) => isActive(i.href));

  return (
    <div className="relative min-h-screen">
      {/* ── Command top bar (reference: logo · live stat groups · actions) ── */}
      <header
        className="sticky top-0 z-40 border-b backdrop-blur-xl"
        style={{ background: "var(--topbar)", borderColor: "var(--line)" }}
      >
        <div className="mx-auto flex h-[58px] w-full max-w-[1640px] items-center gap-3 px-3 lg:px-5">
          <Link href="/overview" className="flex items-center" aria-label="AeroOps home">
            <LogoMark />
          </Link>

          {/* Live stat groups */}
          <div className="ml-1 hidden min-w-0 flex-1 items-center gap-4 overflow-hidden lg:flex xl:gap-5">
            <Bar label="Mission" className="max-w-[130px]">
              <span className="truncate text-[12px] font-medium t1">{missionLabel}</span>
            </Bar>
            <VDivider />
            <Bar label="UTC Time">
              <span className="flex items-center gap-1.5 text-[12px] font-medium t1">
                <Clock className="h-3.5 w-3.5 t3" /> {utc}
              </span>
            </Bar>
            <VDivider />
            <div className="hidden items-center gap-2.5 xl:flex">
              <Bar label="Telemetry Uplink">
                <span className={`text-[11px] font-semibold uppercase tracking-[0.1em] ${wsConnected ? "tm" : "tr"}`}>
                  {wsConnected ? "Streaming" : "Reconnecting"}
                </span>
              </Bar>
              <Equalizer active={wsConnected} />
            </div>
            <VDivider />
            <Bar label="Autopilot">
              <span className={`pill ${autopilot.tone} self-start`}>
                <span className="pill-dot" style={{ background: "currentColor" }} /> {autopilot.text}
              </span>
            </Bar>
            <Bar label="Sat Link">
              <span className={`pill ${sat.tone} self-start`}>
                <span className="pill-dot" style={{ background: "currentColor" }} /> {sat.text}
              </span>
            </Bar>
            <VDivider />
            <Bar label="Signal" className="hidden xl:flex">
              <span className="flex items-center gap-1.5 text-[12px] font-medium t1">
                <Signal className="h-3.5 w-3.5 to" /> {sig !== null ? `${sig.toFixed(0)}%` : "—"}
              </span>
            </Bar>
          </div>

          {/* Right actions */}
          <div className="ml-auto flex items-center gap-2">
            {searchOpen ? (
              <div className="flex h-9 items-center gap-2 rounded-[9px] border px-2.5" style={{ background: "var(--inset)", borderColor: "var(--line-strong)" }}>
                <Search className="h-4 w-4 t3" />
                <input
                  autoFocus
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && query.trim()) {
                      router.push(`/fleet?q=${encodeURIComponent(query.trim())}`);
                      setSearchOpen(false);
                    }
                    if (e.key === "Escape") setSearchOpen(false);
                  }}
                  placeholder="Search drones…"
                  className="w-36 bg-transparent text-xs outline-none placeholder:text-[color:var(--text-3)] sm:w-48"
                  style={{ color: "var(--text)" }}
                />
                <button onClick={() => setSearchOpen(false)} aria-label="Close search" className="t3 hover:t1"><X className="h-3.5 w-3.5" /></button>
              </div>
            ) : (
              <button
                onClick={() => setSearchOpen(true)}
                aria-label="Search"
                title="Search drones"
                className="flex h-9 w-9 items-center justify-center rounded-[9px] border transition hover:brightness-110"
                style={{ background: "var(--inset)", borderColor: "var(--line-strong)", color: "var(--text-2)" }}
              >
                <Search className="h-4 w-4" />
              </button>
            )}

            <button
              onClick={toggleTheme}
              aria-label="Toggle theme"
              title={theme === "dark" ? "Switch to light theme" : "Switch to dark theme"}
              className="flex h-9 w-9 items-center justify-center rounded-[9px] border transition hover:brightness-110"
              style={{ background: "var(--inset)", borderColor: "var(--line-strong)", color: "var(--orange)" }}
            >
              {theme === "dark" ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
            </button>

            <Link
              href="/alerts"
              aria-label="Alerts"
              title="Alerts"
              className="relative flex h-9 w-9 items-center justify-center rounded-[9px] border transition hover:brightness-110"
              style={{ background: "var(--inset)", borderColor: "var(--line-strong)", color: "var(--text-2)" }}
            >
              <Bell className="h-4 w-4" />
              <span
                className={`absolute right-1.5 top-1.5 h-1.5 w-1.5 rounded-full ${activeAlerts > 0 ? "bg-red-400 pulse-dot" : ""}`}
                style={activeAlerts > 0 ? undefined : { background: "var(--mint)" }}
              />
            </Link>

            <span className="hairline mx-1 hidden h-7 w-px sm:block" aria-hidden />

            <div className="hidden items-center gap-2.5 sm:flex">
              <div
                className="flex h-9 w-9 items-center justify-center rounded-full text-[13px] font-bold text-white ring-2"
                style={{ background: "linear-gradient(135deg,#ff9a3d 0%,#e85f05 100%)", boxShadow: "0 0 0 2px var(--line-strong)" }}
                title={`${displayName} · ${role?.replaceAll("_", " ") ?? ""}`}
              >
                {displayName.slice(0, 1)}
              </div>
              <div className="hidden leading-tight xl:block">
                <p className="text-[12px] font-medium t1">{displayName}</p>
                <p className="text-[10px] capitalize t3">{role?.replaceAll("_", " ")}</p>
              </div>
              <button
                onClick={signOut}
                aria-label="Sign out"
                title="Sign out"
                className="flex h-9 w-9 items-center justify-center rounded-[9px] border transition hover:brightness-125"
                style={{ background: "var(--inset)", borderColor: "var(--line-strong)", color: "var(--text-2)" }}
              >
                <LogOut className="h-4 w-4" />
              </button>
            </div>
          </div>
        </div>
      </header>

      {/* ── Desktop: floating icon rail (reference: vertical pill of round icons) ── */}
      <nav
        aria-label="Primary navigation"
        className="fixed bottom-5 left-4 top-[74px] z-30 hidden w-[62px] flex-col items-center rounded-[31px] border px-2 py-3 lg:flex"
        style={{
          background: "var(--panel)",
          borderColor: "var(--line)",
          boxShadow: "var(--card-shadow)",
          WebkitBackdropFilter: "blur(18px) saturate(135%)",
          backdropFilter: "blur(18px) saturate(135%)",
        }}
      >
        <div className="flex flex-1 flex-col items-center justify-center gap-1">
          {NAV_GROUPS.map((group, gi) => (
            <Fragment key={group.label}>
              {gi > 0 && <span className="hairline my-1 h-px w-6" aria-hidden />}
              {group.items.map((item) => (
                <RailItem
                  key={item.href}
                  item={item}
                  active={isActive(item.href)}
                  badge={item.href === "/alerts" && activeAlerts > 0 ? activeAlerts : undefined}
                />
              ))}
            </Fragment>
          ))}
        </div>
        <span
          className="mt-1 flex h-6 w-6 items-center justify-center"
          title={wsConnected ? "Fleet stream connected" : "Fleet stream reconnecting"}
        >
          <span
            className={`h-2 w-2 rounded-full ${wsConnected ? "pulse-dot" : ""}`}
            style={{ background: wsConnected ? "var(--mint)" : "var(--red)" }}
          />
        </span>
      </nav>

      {/* ── Mobile: floating bottom bar + "More" sheet ── */}
      <nav aria-label="Primary navigation mobile" className="fixed inset-x-3 bottom-3 z-40 lg:hidden">
        <div
          className="mx-auto flex max-w-[520px] items-stretch gap-0.5 rounded-[26px] border px-2 py-2"
          style={{
            background: "var(--panel)",
            borderColor: "var(--line-strong)",
            boxShadow: "var(--card-shadow)",
            WebkitBackdropFilter: "blur(18px) saturate(135%)",
            backdropFilter: "blur(18px) saturate(135%)",
          }}
        >
          {MOBILE_PRIMARY.map((item) => {
            const Icon = item.icon;
            const itemActive = isActive(item.href);
            return (
              <Link key={item.href} href={item.href} aria-current={itemActive ? "page" : undefined} className="flex flex-1 flex-col items-center gap-[3px] py-0.5">
                <span
                  className="flex h-8 w-full max-w-[64px] items-center justify-center rounded-full transition-colors"
                  style={
                    itemActive
                      ? { background: "linear-gradient(180deg,#ff9a3d,#e85f05)", color: "#fff", boxShadow: "0 6px 18px -6px rgba(255,125,31,.7)" }
                      : { color: "var(--text-3)" }
                  }
                >
                  <Icon className="h-[18px] w-[18px]" />
                </span>
                <span className="text-[9.5px] font-medium leading-none" style={{ color: itemActive ? "var(--text)" : "var(--text-3)" }}>
                  {item.label}
                </span>
              </Link>
            );
          })}
          <button
            onClick={toggleSheet}
            aria-expanded={sheetOpen}
            aria-controls="mobile-nav-sheet"
            aria-label={sheetOpen ? "Close more navigation" : "Open more navigation"}
            className="flex flex-1 flex-col items-center gap-[3px] py-0.5"
          >
            <span
              className="flex h-8 w-full max-w-[64px] items-center justify-center rounded-full transition-colors"
              style={moreActive ? { background: "var(--inset)", color: "var(--orange)" } : { color: "var(--text-3)" }}
            >
              {sheetOpen ? <X className="h-[18px] w-[18px]" /> : <MoreHorizontal className="h-[18px] w-[18px]" />}
            </span>
            <span className="text-[9.5px] font-medium leading-none" style={{ color: moreActive ? "var(--text)" : "var(--text-3)" }}>
              More
            </span>
          </button>
        </div>
      </nav>

      {sheetOpen && (
        <div className="fixed inset-0 z-50 lg:hidden" role="dialog" aria-modal="true" aria-label="All navigation" id="mobile-nav-sheet">
          <div
            className={`absolute inset-0 bg-black/55 backdrop-blur-sm ${sheetClosing ? "fade-out" : "fade-in"}`}
            onClick={closeSheet}
          />
          <div className={`absolute inset-x-0 bottom-0 ${sheetClosing ? "sheet-down" : "sheet-up"}`}>
            <div
              className="mx-auto max-h-[82vh] max-w-lg overflow-y-auto rounded-t-[26px] border border-b-0 px-4 pb-6 pt-2.5"
              style={{ background: "var(--panel-solid)", borderColor: "var(--line-strong)", boxShadow: "0 -24px 60px -20px rgba(0,0,0,.75)" }}
            >
              <div className="mx-auto mb-2 h-1 w-10 rounded-full" style={{ background: "var(--line-strong)" }} />
              <div className="mb-3 flex items-center justify-between">
                <div>
                  <p className="text-[13px] font-semibold tracking-[0.08em] t1">NAVIGATION</p>
                  <p className="micro !text-[8.5px]">Flight Operations Console</p>
                </div>
                <button
                  onClick={closeSheet}
                  aria-label="Close navigation sheet"
                  className="flex h-8 w-8 items-center justify-center rounded-full border t2"
                  style={{ borderColor: "var(--line)", background: "var(--inset)" }}
                >
                  <X className="h-4 w-4" />
                </button>
              </div>

              {NAV_GROUPS.map((group) => (
                <div key={group.label} className="mb-4">
                  <p className="micro mb-2 px-1">{group.label}</p>
                  <div className="grid grid-cols-3 gap-1.5 min-[420px]:grid-cols-4">
                    {group.items.map((item) => {
                      const Icon = item.icon;
                      const itemActive = isActive(item.href);
                      return (
                        <Link
                          key={item.href}
                          href={item.href}
                          onClick={() => setSheetOpen(false)}
                          aria-current={itemActive ? "page" : undefined}
                          className="relative flex flex-col items-center gap-1.5 rounded-2xl border px-1 py-3 text-center transition"
                          style={
                            itemActive
                              ? { background: "color-mix(in srgb, var(--orange) 12%, transparent)", borderColor: "color-mix(in srgb, var(--orange) 40%, transparent)", color: "var(--orange)" }
                              : { background: "var(--inset)", borderColor: "var(--line)", color: "var(--text-2)" }
                          }
                        >
                          <Icon className="h-[18px] w-[18px]" />
                          <span className="text-[10px] font-medium leading-tight">{item.label}</span>
                          {item.href === "/alerts" && activeAlerts > 0 && (
                            <span
                              className="absolute right-1.5 top-1.5 flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-[9px] font-bold leading-none"
                              style={{ background: "var(--red)", color: "#fff" }}
                            >
                              {activeAlerts > 9 ? "9+" : activeAlerts}
                            </span>
                          )}
                        </Link>
                      );
                    })}
                  </div>
                </div>
              ))}

              <button
                onClick={async () => {
                  try { await api.logoutAll(); } catch { /* best effort */ }
                  clear();
                  router.replace("/login");
                }}
                className="mb-3 flex w-full items-center justify-center gap-2 rounded-2xl border py-2.5 text-[11px] font-medium transition hover:brightness-110"
                style={{ borderColor: "var(--line)", background: "var(--inset)", color: "var(--text-2)" }}
              >
                <LogOut className="h-3.5 w-3.5" /> Sign out of all devices
              </button>

              <div className="mt-1 flex items-center justify-between gap-2 border-t pt-3" style={{ borderColor: "var(--line)" }}>
                <div className="flex min-w-0 items-center gap-2">
                  <div
                    className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-[12px] font-bold text-white"
                    style={{ background: "linear-gradient(135deg,#ff9a3d 0%,#e85f05 100%)" }}
                  >
                    {displayName.slice(0, 1)}
                  </div>
                  <div className="min-w-0 leading-tight">
                    <p className="truncate text-[11px] font-medium t1">{displayName}</p>
                    <p className="truncate text-[9.5px] capitalize t3">{role?.replaceAll("_", " ")}</p>
                  </div>
                </div>
                <div className="flex items-center gap-1.5">
                  <button
                    onClick={toggleTheme}
                    aria-label="Toggle theme"
                    className="flex h-8 w-8 items-center justify-center rounded-full border"
                    style={{ borderColor: "var(--line)", background: "var(--inset)", color: "var(--text-2)" }}
                  >
                    {theme === "dark" ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
                  </button>
                  <button
                    onClick={signOut}
                    aria-label="Sign out"
                    className="flex h-8 w-8 items-center justify-center rounded-full border"
                    style={{ borderColor: "var(--line)", background: "var(--inset)", color: "var(--text-2)" }}
                  >
                    <LogOut className="h-4 w-4" />
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>
      )}

      <main className="mx-auto w-full max-w-[1640px] px-3 pb-28 pt-4 lg:pb-10 lg:pl-[92px] lg:pr-5 lg:pt-5">{children}</main>
    </div>
  );
}
