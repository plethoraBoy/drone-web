//! Overview and analytics: fleet posture tiles, 30-day activity, health
//! distribution, battery state and mission throughput from live aggregates.

use crate::api::{ActivityDay, BatteryRow, Dashboard, LabelValue};
use crate::state::{Load, State};
use crate::theme::Palette;
use crate::ui::{self, type_};
use rune::{El, col, el, row, text};

pub fn view(s: &State, p: Palette) -> El {
    col()
        .w_full()
        .gap(14.0)
        .child(ui::page_title(
            p,
            "Overview",
            "Fleet posture, alerts and mission throughput from your organization's live data.",
        ))
        .child(load_body(&s.dashboard, p, false))
}

pub fn analytics(s: &State, p: Palette) -> El {
    col()
        .w_full()
        .gap(14.0)
        .child(ui::page_title(
            p,
            "Analytics & Reports",
            "Utilization, mission performance and battery health computed from operational data.",
        ))
        .child(load_body(&s.dashboard, p, true))
}

fn load_body(load: &Load<Dashboard>, p: Palette, full: bool) -> El {
    match load {
        Load::Idle | Load::Loading => ui::loading(p),
        Load::Error(e) => col()
            .w_full()
            .gap(10.0)
            .child(ui::error(p, e))
            .child(ui::button(p, "Retry", true).on_press(|s: &mut State| s.refresh())),
        Load::Ready(d) => body(d, p, full),
    }
}

fn body(d: &Dashboard, p: Palette, full: bool) -> El {
    let tiles = col()
        .w_full()
        .auto_fit_columns(158.0)
        .gap(10.0)
        .child(ui::stat(
            p,
            "Total drones",
            d.total_drones.to_string(),
            p.text,
        ))
        .child(ui::stat(p, "Online", d.online.to_string(), p.mint))
        .child(ui::stat(p, "In flight", d.in_flight.to_string(), p.orange))
        .child(ui::stat(p, "Offline", d.offline.to_string(), p.text_3))
        .child(ui::stat(
            p,
            "Active alerts",
            d.active_alerts.to_string(),
            if d.critical_alerts > 0 {
                p.red
            } else {
                p.amber
            },
        ))
        .child(ui::stat(
            p,
            "Active missions",
            d.active_missions.to_string(),
            p.blue,
        ))
        .child(ui::stat(
            p,
            "Needs maintenance",
            d.maintenance_required.to_string(),
            p.amber,
        ))
        .child(ui::stat(
            p,
            "Flight hours",
            format!("{:.1}", d.total_flight_hours),
            p.text,
        ));

    let mut out = col().w_full().gap(12.0).child(tiles);
    out = out.child(
        col()
            .w_full()
            .auto_fit_columns(330.0)
            .gap(12.0)
            .child(activity(&d.activity_30d, p))
            .child(missions(d, p)),
    );
    out = out.child(
        col()
            .w_full()
            .auto_fit_columns(330.0)
            .gap(12.0)
            .child(health(&d.health_distribution, p))
            .child(batteries(&d.battery_fleet, p)),
    );
    if full {
        out = out.child(
            ui::card(p)
                .w_full()
                .gap(8.0)
                .child(ui::section(p, "Export & method"))
                .child(ui::body(
                    "CSV export is available from the web console's fleet register endpoint (GET /analytics/export.csv), which is audit-logged.",
                    p,
                ))
                .child(ui::body(
                    "Numbers here are aggregates over Postgres. Empty series stay empty; nothing is fabricated.",
                    p,
                )),
        );
    }
    out
}

fn activity(days: &[ActivityDay], p: Palette) -> El {
    let max = days.iter().map(|d| d.flights).max().unwrap_or(0).max(1);
    let mut bars = row().w_full().h(88.0).gap(2.0);
    for d in days {
        let h = 4.0 + 78.0 * (d.flights as f32 / max as f32);
        bars = bars.child(
            col().grow(1.0).h_full().justify_end().child(
                el().w_full()
                    .h(h)
                    .radius(2.0)
                    .fill(if d.flights > 0 { p.orange } else { p.inset })
                    .hover_fill(p.amber),
            ),
        );
    }
    let mut panel = ui::card(p)
        .w_full()
        .gap(8.0)
        .child(ui::section(p, "30-day activity"));
    panel = if days.is_empty() {
        panel.child(ui::empty(p, "No flight activity recorded yet."))
    } else {
        panel
            .child(bars)
            .child(ui::micro(format!("Peak {max} flights/day"), p))
    };
    panel
}

fn missions(d: &Dashboard, p: Palette) -> El {
    ui::card(p)
        .w_full()
        .gap(10.0)
        .child(ui::section(p, "Mission performance"))
        .child(
            row()
                .w_full()
                .gap(16.0)
                .child(
                    col()
                        .gap(2.0)
                        .child(
                            text(format!(
                                "{:.0}%",
                                (d.mission_completion_rate * 100.0).clamp(0.0, 100.0)
                            ))
                            .font(type_::DISPLAY)
                            .color(p.mint),
                        )
                        .child(ui::micro("Completion rate", p)),
                )
                .child(ui::spacer())
                .child(
                    col()
                        .gap(4.0)
                        .child(ui::kv(p, "Total", d.total_missions.to_string()))
                        .child(ui::kv(p, "Completed", d.completed_missions.to_string()))
                        .child(ui::kv(p, "Failed", d.failed_missions.to_string())),
                ),
        )
        .child(ui::progress(
            p,
            (d.mission_completion_rate * 100.0).clamp(0.0, 100.0),
            p.mint,
        ))
        .child(ui::micro(format!("{} active now", d.active_missions), p))
}

fn health(rows: &[LabelValue], p: Palette) -> El {
    let total: i64 = rows.iter().map(|r| r.value).sum::<i64>().max(1);
    let mut panel = ui::card(p)
        .w_full()
        .gap(9.0)
        .child(ui::section(p, "Fleet health"));
    if rows.is_empty() {
        return panel.child(ui::empty(p, "No drones registered yet."));
    }
    for r in rows {
        let tone = match r.label.to_ascii_uppercase().as_str() {
            "HEALTHY" => p.mint,
            "WARNING" => p.amber,
            "CRITICAL" => p.red,
            _ => p.text_3,
        };
        panel = panel.child(
            col()
                .w_full()
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(7.0)
                        .child(el().w(7.0).h(7.0).radius(4.0).fill(tone))
                        .child(ui::label(r.label.clone(), p))
                        .child(ui::spacer())
                        .child(ui::micro(r.value.to_string(), p)),
                )
                .child(ui::progress(p, r.value as f64 / total as f64 * 100.0, tone)),
        );
    }
    panel
}

fn batteries(rows: &[BatteryRow], p: Palette) -> El {
    let mut panel = ui::card(p)
        .w_full()
        .gap(9.0)
        .child(ui::section(p, "Fleet battery"));
    if rows.is_empty() {
        return panel.child(ui::empty(p, "No battery telemetry yet."));
    }
    for r in rows.iter().take(10) {
        let tone = ui::tone_for_battery(p, r.battery_pct);
        panel = panel.child(
            col()
                .w_full()
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(ui::label(r.drone_code.clone(), p))
                        .child(ui::pill(p, &r.status, p.status(&r.status)))
                        .child(ui::spacer())
                        .child(ui::micro(ui::pct(r.battery_pct), p)),
                )
                .child(ui::progress(p, r.battery_pct.unwrap_or(0.0), tone)),
        );
    }
    panel
}
