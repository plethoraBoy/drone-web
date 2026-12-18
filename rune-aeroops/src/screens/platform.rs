//! Platform screens: live tracking, media, integrations, administration and
//! settings.

use crate::api::{Integration, MediaItem, TrackingDrone, UserRow};
use crate::state::{Load, Screen, State};
use crate::theme::Palette;
use crate::ui::{self, type_};
use rune::{El, col, el, row, text, text_input};

fn header(p: Palette, title: &str, subtitle: &str) -> El {
    row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(ui::page_title(p, title, subtitle))
        .child(ui::spacer())
        .child(ui::button(p, "Refresh", false).on_press(|s: &mut State| s.refresh()))
}

pub fn live(s: &State, p: Palette) -> El {
    let page = col().w_full().gap(14.0).child(header(
        p,
        "Live Operations",
        "Fleet tracking snapshot with positions from the latest telemetry.",
    ));
    match &s.tracking {
        Load::Idle | Load::Loading => page.child(ui::loading(p)),
        Load::Error(e) => page
            .child(ui::error(p, e))
            .child(ui::button(p, "Retry", true).on_press(|s: &mut State| s.refresh())),
        Load::Ready(list) => page.child(mini_map(list, p)).child(tracking_list(list, p)),
    }
}

fn mini_map(list: &[TrackingDrone], p: Palette) -> El {
    let points: Vec<&TrackingDrone> = list
        .iter()
        .filter(|d| d.lat.is_some() && d.lng.is_some())
        .collect();
    let panel = ui::card(p)
        .w_full()
        .h(230.0)
        .gap(0.0)
        .child(ui::section(p, "Fleet plot"))
        .child(ui::micro(
            "Relative positions, not a geographic map. Coordinates are shown below.",
            p,
        ));
    if points.is_empty() {
        return panel.child(ui::empty(p, "No positioned drones yet."));
    }
    let lat_min = points
        .iter()
        .filter_map(|d| d.lat)
        .fold(f64::INFINITY, f64::min);
    let lat_max = points
        .iter()
        .filter_map(|d| d.lat)
        .fold(f64::NEG_INFINITY, f64::max);
    let lng_min = points
        .iter()
        .filter_map(|d| d.lng)
        .fold(f64::INFINITY, f64::min);
    let lng_max = points
        .iter()
        .filter_map(|d| d.lng)
        .fold(f64::NEG_INFINITY, f64::max);
    let span_lat = (lat_max - lat_min).max(1e-6);
    let span_lng = (lng_max - lng_min).max(1e-6);
    let mut plot = el()
        .w_full()
        .grow(1.0)
        .min_h(150.0)
        .radius(10.0)
        .fill(p.inset_2)
        .border(1.0, p.line);
    for d in points.iter().take(24) {
        let x = ((d.lng.unwrap_or(lng_min) - lng_min) / span_lng) as f32;
        let y = 1.0 - ((d.lat.unwrap_or(lat_min) - lat_min) / span_lat) as f32;
        let tone = p.status(&d.status);
        plot = plot.child(
            el().absolute_frac(x.clamp(0.02, 0.96), y.clamp(0.05, 0.9))
                .w(9.0)
                .h(9.0)
                .radius(5.0)
                .fill(tone)
                .border(1.0, p.panel_solid),
        );
    }
    panel.child(plot)
}

fn tracking_list(list: &[TrackingDrone], p: Palette) -> El {
    if list.is_empty() {
        return ui::empty(p, "No drones tracked yet.");
    }
    let mut rows = col().w_full().gap(8.0);
    for d in list {
        let pos = match (d.lat, d.lng) {
            (Some(la), Some(lo)) => format!("{la:.5}, {lo:.5}"),
            _ => "No position".into(),
        };
        rows = rows.child(
            ui::card(p)
                .w_full()
                .gap(5.0)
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
                    row()
                        .w_full()
                        .gap(10.0)
                        .center_y()
                        .child(
                            text(d.name.clone())
                                .font(type_::H2)
                                .color(p.text)
                                .grow(1.0)
                                .truncate(),
                        )
                        .child(ui::micro(format!("Battery {}", ui::pct(d.battery_pct)), p))
                        .child(ui::micro(
                            format!("Signal {}", ui::pct(d.signal_strength)),
                            p,
                        )),
                )
                .child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .child(ui::micro(pos, p))
                        .child(ui::spacer())
                        .child(ui::micro(
                            d.flight_mode.clone().unwrap_or_else(|| "NO MODE".into()),
                            p,
                        ))
                        .child(ui::micro(format!("Alt {}", ui::num(d.altitude)), p)),
                ),
        );
    }
    rows
}

pub fn media(s: &State, p: Palette) -> El {
    let page = col().w_full().gap(14.0).child(header(
        p,
        "Media Gallery",
        "Survey imagery, video and datasets stored by the operations service.",
    ));
    match &s.media {
        Load::Idle | Load::Loading => page.child(ui::loading(p)),
        Load::Error(e) => page
            .child(ui::error(p, e))
            .child(ui::button(p, "Retry", true).on_press(|s: &mut State| s.refresh())),
        Load::Ready(list) if list.is_empty() => page.child(ui::empty(p, "No media uploaded yet.")),
        Load::Ready(list) => {
            let mut rows = col().w_full().gap(8.0);
            for m in list {
                rows = rows.child(media_row(m, p));
            }
            page.child(rows)
        }
    }
}

fn media_row(m: &MediaItem, p: Palette) -> El {
    ui::card(p)
        .w_full()
        .gap(3.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(ui::pill(p, &m.kind, p.blue))
                .child(
                    text(m.name.clone())
                        .font(type_::H2)
                        .color(p.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(ui::micro(ui::bytes(m.size_bytes), p)),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(ui::micro(m.mime_type.clone(), p))
                .child(ui::spacer())
                .child(ui::micro(ui::ts(&m.created_at), p)),
        )
}

pub fn integrations(s: &State, p: Palette) -> El {
    let page = col().w_full().gap(14.0).child(header(
        p,
        "Integrations",
        "Vehicle adapters and vendor connections registered for this organization.",
    ));
    match &s.integrations {
        Load::Idle | Load::Loading => page.child(ui::loading(p)),
        Load::Error(e) => page
            .child(ui::error(p, e))
            .child(ui::button(p, "Retry", true).on_press(|s: &mut State| s.refresh())),
        Load::Ready(list) if list.is_empty() => {
            page.child(ui::empty(p, "No integrations registered.")).child(
                ui::card(p)
                    .w_full()
                    .gap(4.0)
                    .child(ui::section(p, "Credentials"))
                    .child(ui::body(
                        "Vendor credentials are sealed server-side with AES-256-GCM and are never sent to this client.",
                        p,
                    )),
            )
        }
        Load::Ready(list) => {
            let mut rows = col().w_full().gap(8.0);
            for i in list {
                rows = rows.child(integration_row(i, p));
            }
            page.child(rows)
        }
    }
}

fn integration_row(i: &Integration, p: Palette) -> El {
    ui::card(p)
        .w_full()
        .gap(3.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(ui::pill(p, &i.status, p.status(&i.status)))
                .child(
                    text(i.name.clone())
                        .font(type_::H2)
                        .color(p.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(ui::micro(&i.protocol, p)),
        )
        .child(ui::micro(
            if i.endpoint.is_empty() {
                "No endpoint configured"
            } else {
                &i.endpoint
            },
            p,
        ))
}

pub fn admin(s: &State, p: Palette) -> El {
    let page = col().w_full().gap(14.0).child(header(
        p,
        "Administration",
        "Organization members and their roles. Role changes are enforced server-side.",
    ));
    match &s.users {
        Load::Idle | Load::Loading => page.child(ui::loading(p)),
        Load::Error(e) => page
            .child(ui::error(p, e))
            .child(ui::button(p, "Retry", true).on_press(|s: &mut State| s.refresh())),
        Load::Ready(list) => {
            let mut rows = col().w_full().gap(8.0);
            for u in list {
                rows = rows.child(user_row(u, p));
            }
            page.child(rows)
        }
    }
}

fn user_row(u: &UserRow, p: Palette) -> El {
    ui::card(p).w_full().gap(3.0).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                el().w(30.0)
                    .h(30.0)
                    .center()
                    .radius(15.0)
                    .fill(p.orange.alpha(0.05))
                    .child(
                        text(
                            u.email
                                .chars()
                                .next()
                                .unwrap_or('U')
                                .to_uppercase()
                                .to_string(),
                        )
                        .font(type_::LABEL)
                        .color(p.orange),
                    ),
            )
            .child(
                col()
                    .gap(0.0)
                    .min_w(0.0)
                    .child(
                        text(u.email.clone())
                            .font(type_::LABEL)
                            .color(p.text)
                            .truncate(),
                    )
                    .child(ui::micro(
                        if u.full_name.is_empty() {
                            "No profile name"
                        } else {
                            &u.full_name
                        },
                        p,
                    )),
            )
            .child(ui::spacer())
            .child(ui::pill(p, &u.role, p.blue))
            .child(ui::pill(
                p,
                if u.is_active { "ACTIVE" } else { "DISABLED" },
                if u.is_active { p.mint } else { p.red },
            )),
    )
}

pub fn settings(s: &State, p: Palette) -> El {
    let user = s.user.as_ref();
    let base = text_input(&s.base, type_::BODY)
        .key("settings-base")
        .label("API base")
        .placeholder("http://localhost:8010/api/v1", p.text_3)
        .color(p.text)
        .h(40.0)
        .padding(11.0)
        .radius(10.0)
        .fill(p.inset_2)
        .border(1.0, p.line_strong)
        .on_edit(|s: &mut State| &mut s.base);
    col()
        .w_full()
        .gap(14.0)
        .child(ui::page_title(
            p,
            "Settings",
            "Connection, session and build information.",
        ))
        .child(
            ui::card(p)
                .w_full()
                .gap(10.0)
                .child(ui::section(p, "Connection"))
                .child(ui::field(p, "API base", base))
                .child(ui::body(
                    "Used for the next request. Android emulators reach the host at 10.0.2.2.",
                    p,
                )),
        )
        .child(
            ui::card(p)
                .w_full()
                .gap(8.0)
                .child(ui::section(p, "Session"))
                .child(ui::kv(p, "Email", user.map(|u| u.email.clone()).unwrap_or_else(|| "—".into())))
                .child(ui::kv(p, "Role", user.map(|u| u.role.clone()).unwrap_or_else(|| "—".into())))
                .child(ui::kv(p, "Organization", user.and_then(|u| u.organization_id.clone()).unwrap_or_else(|| "—".into())))
                .child(
                    ui::button(p, "Sign out", false)
                        .on_press(|s: &mut State| s.sign_out()),
                ),
        )
        .child(
            ui::card(p)
                .w_full()
                .gap(8.0)
                .child(ui::section(p, "Build"))
                .child(ui::kv(p, "UI", "Rune native"))
                .child(ui::kv(p, "Targets", "Desktop · Android"))
                .child(ui::kv(p, "Screens", Screen::NAV.len().to_string()))
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(el().w(6.0).h(6.0).radius(3.0).fill(p.mint))
                        .child(ui::micro("Simulation data is labelled SIM", p)),
                ),
        )
        .child(
            ui::card(p)
                .w_full()
                .gap(4.0)
                .child(ui::section(p, "About"))
                .child(ui::body(
                    "AeroOps is a drone operations console: fleet registry, live telemetry, mission lifecycle and authorized flight commands.",
                    p,
                ))
                .child(ui::body(
                    "This client talks to the same gateway as the web console. Commands that need physical hardware are rejected unless an adapter is configured.",
                    p,
                )),
        )
}
