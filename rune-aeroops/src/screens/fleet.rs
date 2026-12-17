//! Drone fleet register and the per-drone telemetry inspector.

use crate::api::{Drone, TelemetryLatest};
use crate::state::{Load, State};
use crate::theme::Palette;
use crate::ui::{self, type_};
use rune::{El, col, el, row, text};

pub fn fleet(s: &State, p: Palette) -> El {
    let page = col().w_full().gap(14.0).child(
        row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(ui::page_title(
                p,
                "Drone Fleet",
                "Registered aircraft, health and link state for your organization.",
            ))
            .child(ui::spacer())
            .child(ui::button(p, "Refresh", false).on_press(|s: &mut State| s.refresh())),
    );
    match &s.drones {
        Load::Idle | Load::Loading => page.child(ui::loading(p)),
        Load::Error(e) => page
            .child(ui::error(p, e))
            .child(ui::button(p, "Retry", true).on_press(|s: &mut State| s.refresh())),
        Load::Ready(list) if list.is_empty() => {
            page.child(ui::empty(p, "No drones registered yet."))
        }
        Load::Ready(list) => {
            let mut grid = col().w_full().auto_fit_columns(310.0).gap(10.0);
            for d in list {
                grid = grid.child(drone_card(d, p));
            }
            page.child(grid)
        }
    }
}

fn drone_card(d: &Drone, p: Palette) -> El {
    let id = d.id.clone();
    ui::card(p)
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(ui::pill(p, &d.status, p.status(&d.status)))
                .child(ui::pill(p, &d.health_status, p.status(&d.health_status)))
                .child(ui::spacer())
                .child(ui::micro(&d.drone_code, p)),
        )
        .child(
            text(d.name.clone())
                .font(type_::H2)
                .color(p.text)
                .truncate(),
        )
        .child(ui::micro(
            format!(
                "{} · {}",
                if d.manufacturer.is_empty() {
                    "Unknown maker"
                } else {
                    &d.manufacturer
                },
                if d.model.is_empty() {
                    "Unknown model"
                } else {
                    &d.model
                }
            ),
            p,
        ))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(ui::progress(
                    p,
                    d.battery_pct.unwrap_or(0.0),
                    ui::tone_for_battery(p, d.battery_pct),
                ))
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(ui::micro(format!("Battery {}", ui::pct(d.battery_pct)), p))
                        .child(ui::micro(
                            format!("Signal {}", ui::pct(d.signal_strength)),
                            p,
                        ))
                        .child(ui::spacer())
                        .child(ui::micro(format!("{} flights", d.total_flights), p)),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(ui::micro(&d.integration_type, p))
                .child(ui::spacer())
                .child(
                    ui::button(p, "Telemetry", false).on_press(move |s: &mut State| {
                        s.select_drone(id.clone());
                    }),
                ),
        )
}

pub fn telemetry(s: &State, p: Palette) -> El {
    let mut page = col().w_full().gap(14.0).child(ui::page_title(
        p,
        "Telemetry",
        "Latest normalized sample per drone. SIM sources stay labelled SIM.",
    ));
    if let Some(list) = s.drones.ready() {
        let mut chips = col().w_full().auto_fit_columns(210.0).gap(8.0);
        for d in list {
            chips = chips.child(drone_chip(
                d,
                s.selected_drone.as_deref() == Some(d.id.as_str()),
                p,
            ));
        }
        page = page.child(chips);
    }
    if s.selected_drone.is_none() {
        return page.child(ui::empty(
            p,
            "Pick a drone to inspect its latest telemetry.",
        ));
    }
    page = page.child(match &s.telemetry {
        Load::Idle | Load::Loading => ui::loading(p),
        Load::Error(e) => ui::error(p, e),
        Load::Ready(t) => telemetry_card(t, p),
    });
    page
}

fn drone_chip(d: &Drone, selected: bool, p: Palette) -> El {
    let id = d.id.clone();
    let mut chip = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .h(36.0)
        .px(10.0)
        .radius(9.0)
        .border(
            1.0,
            if selected {
                p.orange.alpha(0.4)
            } else {
                p.line
            },
        )
        .fill(if selected {
            p.orange.alpha(0.1)
        } else {
            p.panel
        })
        .child(el().w(7.0).h(7.0).radius(4.0).fill(p.status(&d.status)))
        .child(
            text(d.drone_code.clone())
                .font(type_::LABEL)
                .color(if selected { p.orange } else { p.text })
                .truncate(),
        )
        .child(ui::spacer())
        .child(ui::micro(&d.status, p))
        .on_press(move |s: &mut State| s.select_drone(id.clone()));
    chip = chip.hover_fill(p.inset);
    chip
}

fn telemetry_card(t: &TelemetryLatest, p: Palette) -> El {
    let stale = t.event_time.is_none();
    col()
        .w_full()
        .gap(10.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(ui::section(p, "Latest sample"))
                .child(ui::pill(
                    p,
                    t.source.as_deref().unwrap_or("NO SOURCE"),
                    if t.source.as_deref() == Some("SIMULATION") {
                        p.amber
                    } else {
                        p.blue
                    },
                )),
        )
        .child(if stale {
            ui::empty(p, "No telemetry received for this drone yet.")
        } else {
            col()
                .w_full()
                .gap(2.0)
                .child(ui::kv(
                    p,
                    "Event time",
                    ui::ts(t.event_time.as_deref().unwrap_or("")),
                ))
                .child(ui::kv(
                    p,
                    "Flight mode",
                    t.flight_mode.clone().unwrap_or_else(|| "—".into()),
                ))
                .child(ui::kv(
                    p,
                    "Armed",
                    t.armed.map(|v| if v { "yes" } else { "no" }).unwrap_or("—"),
                ))
                .child(ui::kv(
                    p,
                    "Position",
                    match (t.lat, t.lng) {
                        (Some(la), Some(lo)) => format!("{la:.5}, {lo:.5}"),
                        _ => "—".into(),
                    },
                ))
                .child(ui::kv(p, "Altitude", ui::num(t.altitude)))
                .child(ui::kv(p, "Ground speed", ui::num(t.ground_speed)))
                .child(ui::kv(
                    p,
                    "Battery",
                    format!(
                        "{} · {}",
                        ui::pct(t.battery_pct),
                        ui::num(t.battery_voltage)
                    ),
                ))
                .child(ui::kv(
                    p,
                    "GPS",
                    format!(
                        "fix {} · {} sats",
                        t.gps_fix
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "—".into()),
                        t.satellites
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "—".into())
                    ),
                ))
                .child(ui::kv(p, "Signal", ui::pct(t.signal_strength)))
        })
}
