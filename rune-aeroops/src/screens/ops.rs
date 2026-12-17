//! Operations screens: missions, alerts (with acknowledge/resolve actions)
//! and maintenance records.

use crate::api::{Alert, MaintenanceData, MaintenanceRecord, Mission};
use crate::state::{Load, State};
use crate::theme::Palette;
use crate::ui::{self, type_};
use rune::{El, col, row, text};

fn header(p: Palette, title: &str, subtitle: &str) -> El {
    row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(ui::page_title(p, title, subtitle))
        .child(ui::spacer())
        .child(ui::button(p, "Refresh", false).on_press(|s: &mut State| s.refresh()))
}

pub fn missions(s: &State, p: Palette) -> El {
    let page = col().w_full().gap(14.0).child(header(
        p,
        "Flight Missions",
        "Planning, approval and execution state for every mission.",
    ));
    match &s.missions {
        Load::Idle | Load::Loading => page.child(ui::loading(p)),
        Load::Error(e) => page
            .child(ui::error(p, e))
            .child(ui::button(p, "Retry", true).on_press(|s: &mut State| s.refresh())),
        Load::Ready(list) if list.is_empty() => {
            page.child(ui::empty(p, "No missions created yet."))
        }
        Load::Ready(list) => {
            let mut rows = col().w_full().gap(8.0);
            for m in list {
                rows = rows.child(mission_row(m, p));
            }
            page.child(rows)
        }
    }
}

fn mission_row(m: &Mission, p: Palette) -> El {
    ui::card(p)
        .w_full()
        .gap(5.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(m.name.clone())
                        .font(type_::H2)
                        .color(p.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(ui::pill(p, &m.status, p.status(&m.status))),
        )
        .child(
            text(if m.description.is_empty() {
                "No description".to_string()
            } else {
                m.description.clone()
            })
            .font(type_::BODY)
            .color(p.text_3)
            .w_full()
            .truncate(),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(ui::micro(
                    m.drone_name.clone().unwrap_or_else(|| "Unassigned".into()),
                    p,
                ))
                .child(ui::spacer())
                .child(ui::micro(ui::ts(&m.created_at), p)),
        )
}

pub fn alerts(s: &State, p: Palette) -> El {
    let page = col().w_full().gap(14.0).child(header(
        p,
        "Alerts",
        "Active warnings raised from fresh telemetry, geofences and vehicle health.",
    ));
    match &s.alerts {
        Load::Idle | Load::Loading => page.child(ui::loading(p)),
        Load::Error(e) => page
            .child(ui::error(p, e))
            .child(ui::button(p, "Retry", true).on_press(|s: &mut State| s.refresh())),
        Load::Ready(list) if list.is_empty() => page.child(ui::empty(p, "No alerts. All quiet.")),
        Load::Ready(list) => {
            let mut rows = col().w_full().gap(8.0);
            for a in list {
                rows = rows.child(alert_row(a, p));
            }
            page.child(rows)
        }
    }
}

fn alert_row(a: &Alert, p: Palette) -> El {
    let mut row_card = ui::card(p)
        .w_full()
        .gap(5.0)
        .border(1.0, p.severity(&a.severity).alpha(0.25))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(ui::pill(p, &a.severity, p.severity(&a.severity)))
                .child(ui::pill(p, &a.status, p.status(&a.status)))
                .child(ui::spacer())
                .child(ui::micro(a.category.clone(), p)),
        )
        .child(text(a.title.clone()).font(type_::H2).color(p.text))
        .child(
            text(a.description.clone())
                .font(type_::BODY)
                .color(p.text_3)
                .w_full()
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(ui::micro(
                    a.drone_name
                        .clone()
                        .unwrap_or_else(|| "Organization".into()),
                    p,
                ))
                .child(ui::spacer())
                .child(ui::micro(ui::ts(&a.created_at), p)),
        );
    let mut actions = row().w_full().gap(8.0);
    if a.status == "ACTIVE" {
        let id = a.id.clone();
        actions = actions.child(
            ui::button(p, "Acknowledge", false)
                .on_press(move |s: &mut State| s.acknowledge(id.clone())),
        );
    }
    if a.status != "RESOLVED" {
        let id = a.id.clone();
        actions = actions.child(
            ui::button(p, "Resolve", true).on_press(move |s: &mut State| s.resolve(id.clone())),
        );
    }
    if a.status != "RESOLVED" || a.status == "ACTIVE" {
        row_card = row_card.child(actions);
    }
    row_card
}

pub fn maintenance(s: &State, p: Palette) -> El {
    let page = col().w_full().gap(14.0).child(header(
        p,
        "Maintenance",
        "Service history, upcoming schedules and battery records.",
    ));
    match &s.maintenance {
        Load::Idle | Load::Loading => page.child(ui::loading(p)),
        Load::Error(e) => page
            .child(ui::error(p, e))
            .child(ui::button(p, "Retry", true).on_press(|s: &mut State| s.refresh())),
        Load::Ready(data) => page.child(maintenance_body(data, p)),
    }
}

fn maintenance_body(data: &MaintenanceData, p: Palette) -> El {
    let mut out = col().w_full().gap(12.0).child(
        col()
            .w_full()
            .auto_fit_columns(160.0)
            .gap(10.0)
            .child(ui::stat(
                p,
                "Service records",
                data.total.to_string(),
                p.text,
            ))
            .child(ui::stat(
                p,
                "Schedules",
                data.schedules.len().to_string(),
                p.blue,
            ))
            .child(ui::stat(
                p,
                "Battery records",
                data.batteries.len().to_string(),
                p.mint,
            )),
    );
    let mut rows = col()
        .w_full()
        .gap(8.0)
        .child(ui::section(p, "Recent service"));
    if data.items.is_empty() {
        rows = rows.child(ui::empty(p, "No maintenance recorded."));
    }
    for r in &data.items {
        rows = rows.child(maintenance_row(r, p));
    }
    out = out.child(rows);
    if !data.schedules.is_empty() {
        let mut sched = col()
            .w_full()
            .gap(6.0)
            .child(ui::section(p, "Upcoming schedules"));
        for s in data.schedules.iter().take(8) {
            let label = s
                .get("title")
                .or_else(|| s.get("task"))
                .and_then(|v| v.as_str())
                .unwrap_or("Scheduled service");
            let due = s
                .get("next_due_date")
                .and_then(|v| v.as_str())
                .unwrap_or("—");
            let drone = s.get("drone_name").and_then(|v| v.as_str()).unwrap_or("");
            sched = sched.child(ui::card(p).w_full().child(ui::kv(
                p,
                label,
                format!("{drone} · due {due}"),
            )));
        }
        out = out.child(sched);
    }
    out
}

fn maintenance_row(r: &MaintenanceRecord, p: Palette) -> El {
    ui::card(p)
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(r.title.clone())
                        .font(type_::H2)
                        .color(p.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(ui::pill(p, &r.status, p.status(&r.status))),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(ui::micro(r.record_type.clone(), p))
                .child(ui::micro(
                    r.drone_name.clone().unwrap_or_else(|| "Fleet".into()),
                    p,
                ))
                .child(ui::spacer())
                .child(ui::micro(
                    r.performed_at.clone().unwrap_or_else(|| "—".into()),
                    p,
                )),
        )
}
