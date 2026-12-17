//! Responsive chrome: a command sidebar on desktop, a compact top bar with
//! bottom navigation and a slide-over drawer on phones and small windows.

use crate::state::{Screen, State};
use crate::theme::Palette;
use crate::ui::{self, type_};
use rune::{Color, Cx, El, ScrollSpec, col, el, row, text};

const SIDEBAR_W: f32 = 232.0;

pub fn shell(s: &State, cx: &mut Cx<State>, content: El) -> El {
    let (w, _) = cx.window_size();
    let p = Palette::new(cx.system_dark());
    let [top, right, bottom, left] = cx.safe_area();
    let content = with_notice(s, p, content);
    if w < 860.0 {
        compact(s, p, content, [top, right, bottom, left])
    } else {
        row()
            .w_full()
            .h_full()
            .fill(p.bg)
            .pt(top)
            .pb(bottom)
            .pl(left)
            .pr(right)
            .child(sidebar(s, p))
            .child(
                col()
                    .grow(1.0)
                    .h_full()
                    .min_w(0.0)
                    .child(topbar(s, p))
                    .child(scroll_area(content)),
            )
    }
}

/// Dismissible banner for action results (alert acknowledged/resolved, errors).
fn with_notice(s: &State, p: Palette, content: El) -> El {
    let Some(message) = s.notice.clone() else {
        return content;
    };
    col()
        .w_full()
        .gap(10.0)
        .child(
            row()
                .w_full()
                .padding(10.0)
                .radius(10.0)
                .fill(p.orange.alpha(0.1))
                .border(1.0, p.orange.alpha(0.3))
                .gap(8.0)
                .center_y()
                .child(
                    text(message)
                        .font(type_::BODY)
                        .color(p.text)
                        .grow(1.0)
                        .wrap(),
                )
                .child(
                    text("×")
                        .font(type_::H2)
                        .color(p.text_2)
                        .on_press(|s: &mut State| s.notice = None),
                ),
        )
        .child(content)
}

fn scroll_area(content: El) -> El {
    col()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(20.0)
        .child(content)
}

fn brand(p: Palette) -> El {
    row()
        .center_y()
        .gap(10.0)
        .child(
            el().w(34.0)
                .h(34.0)
                .center()
                .radius(10.0)
                .fill(p.orange)
                .child(text("AO").font(type_::H2).color(Color::srgb(0xffffff))),
        )
        .child(
            col()
                .gap(0.0)
                .child(text("AeroOps").font(type_::H2).color(p.text))
                .child(ui::micro("Flight Operations", p)),
        )
}

fn sidebar(s: &State, p: Palette) -> El {
    let mut nav = col().w_full().gap(2.0);
    let mut group = "";
    for screen in Screen::NAV {
        if screen.group() != group {
            group = screen.group();
            nav = nav.child(
                el().pt(if group == "Operations" { 4.0 } else { 12.0 })
                    .pb(4.0)
                    .px(10.0)
                    .child(ui::micro(group, p)),
            );
        }
        nav = nav.child(nav_item(p, screen, s.screen == screen));
    }
    col()
        .w(SIDEBAR_W)
        .h_full()
        .padding(14.0)
        .gap(8.0)
        .fill(p.panel_solid)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.line)
        .child(brand(p))
        .child(el().w_full().h(1.0).fill(p.line))
        .child(
            nav.scroll(ScrollSpec {
                stick_bottom: false,
            })
            .shrink()
            .min_h(0.0),
        )
        .child(ui::spacer())
        .child(session_footer(s, p))
}

fn session_footer(s: &State, p: Palette) -> El {
    let email = s.user.as_ref().map(|u| u.email.clone()).unwrap_or_default();
    let role = s.user.as_ref().map(|u| u.role.clone()).unwrap_or_default();
    col()
        .w_full()
        .gap(8.0)
        .padding(10.0)
        .radius(10.0)
        .fill(p.inset)
        .border(1.0, p.line)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    el().w(26.0)
                        .h(26.0)
                        .center()
                        .radius(13.0)
                        .fill(p.orange.alpha(0.18))
                        .child(
                            text(
                                email
                                    .chars()
                                    .next()
                                    .unwrap_or('A')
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
                        .child(text(email).font(type_::LABEL).color(p.text).truncate())
                        .child(ui::micro(role, p)),
                ),
        )
        .child(
            ui::button(p, "Sign out", false)
                .w_full()
                .justify_center()
                .on_press(|s: &mut State| s.sign_out()),
        )
}

fn nav_item(p: Palette, screen: Screen, active: bool) -> El {
    let mut item = row()
        .w_full()
        .h(34.0)
        .gap(10.0)
        .center_y()
        .px(10.0)
        .radius(9.0)
        .child(
            el().w(24.0)
                .h(24.0)
                .center()
                .radius(7.0)
                .fill(if active {
                    p.orange.alpha(0.18)
                } else {
                    p.inset
                })
                .child(text(screen.short()).font(type_::MICRO).color(if active {
                    p.orange
                } else {
                    p.text_3
                })),
        )
        .child(text(screen.label()).font(type_::LABEL).color(if active {
            p.orange
        } else {
            p.text_2
        }))
        .on_press(move |s: &mut State| s.navigate(screen));
    item = if active {
        item.fill(p.orange.alpha(0.08))
            .border(1.0, p.orange.alpha(0.25))
    } else {
        item.hover_fill(p.inset)
    };
    item
}

fn topbar(s: &State, p: Palette) -> El {
    let email = s.user.as_ref().map(|u| u.email.clone()).unwrap_or_default();
    row()
        .w_full()
        .h(58.0)
        .px(20.0)
        .gap(12.0)
        .center_y()
        .fill(p.panel_solid)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .child(
            col()
                .gap(0.0)
                .child(text(s.screen.label()).font(type_::H2).color(p.text))
                .child(ui::micro(s.screen.group(), p)),
        )
        .child(ui::spacer())
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(el().w(7.0).h(7.0).radius(4.0).fill(p.mint))
                .child(text("Session active").font(type_::LABEL).color(p.text_3)),
        )
        .child(ui::button(p, "Refresh", false).on_press(|s: &mut State| s.refresh()))
        .child(
            el().w(30.0)
                .h(30.0)
                .center()
                .radius(15.0)
                .fill(p.orange.alpha(0.16))
                .child(
                    text(
                        email
                            .chars()
                            .next()
                            .unwrap_or('A')
                            .to_uppercase()
                            .to_string(),
                    )
                    .font(type_::LABEL)
                    .color(p.orange),
                ),
        )
}

fn compact(s: &State, p: Palette, content: El, safe: [f32; 4]) -> El {
    let [top, right, bottom, left] = safe;
    let mut root = col()
        .w_full()
        .h_full()
        .fill(p.bg)
        .pt(top)
        .pb(bottom)
        .pl(left)
        .pr(right)
        .child(compact_topbar(s, p))
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .padding(14.0)
                .child(content),
        )
        .child(bottom_nav(s, p));
    if s.nav_open {
        root = root
            .child(
                el().key("scrim")
                    .absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .fill(Color::srgb(0x000000).alpha(0.45))
                    .on_press(|s: &mut State| s.nav_open = false),
            )
            .child(drawer(s, p));
    }
    root
}

fn compact_topbar(s: &State, p: Palette) -> El {
    row()
        .w_full()
        .h(54.0)
        .px(14.0)
        .gap(10.0)
        .center_y()
        .fill(p.panel_solid)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.line)
        .child(
            el().w(32.0)
                .h(32.0)
                .center()
                .radius(9.0)
                .fill(p.orange)
                .child(text("AO").font(type_::LABEL).color(Color::srgb(0xffffff))),
        )
        .child(
            col()
                .gap(0.0)
                .child(text(s.screen.label()).font(type_::H2).color(p.text))
                .child(ui::micro(s.screen.group(), p)),
        )
        .child(ui::spacer())
        .child(
            el().w(32.0)
                .h(32.0)
                .center()
                .radius(9.0)
                .fill(p.inset)
                .border(1.0, p.line)
                .child(text("↻").font(type_::H2).color(p.text_2))
                .on_press(|s: &mut State| s.refresh()),
        )
}

fn bottom_nav(s: &State, p: Palette) -> El {
    let items = [
        (Screen::Overview, "Ops"),
        (Screen::Fleet, "Fleet"),
        (Screen::Live, "Live"),
        (Screen::Alerts, "Alerts"),
    ];
    let mut bar = row()
        .w_full()
        .h(58.0)
        .fill(p.panel_solid)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.line);
    for (screen, name) in items {
        bar = bar.child(bottom_item(p, screen, name, s.screen == screen, false));
    }
    let more_active = s.nav_open || !items.iter().any(|(sc, _)| *sc == s.screen);
    bar.child(bottom_item(p, Screen::Overview, "More", more_active, true))
}

fn bottom_item(p: Palette, screen: Screen, name: &str, active: bool, more: bool) -> El {
    let tone = if active { p.orange } else { p.text_3 };
    col()
        .grow(1.0)
        .h_full()
        .center()
        .gap(2.0)
        .child(
            el().w(24.0)
                .h(20.0)
                .center()
                .radius(6.0)
                .fill(if active {
                    p.orange.alpha(0.16)
                } else {
                    Color::srgb(0).alpha(0.0)
                })
                .child(
                    text(if more { "•••" } else { screen.short() })
                        .font(type_::MICRO)
                        .color(tone),
                ),
        )
        .child(text(name.to_string()).font(type_::MICRO).color(tone))
        .on_press(move |s: &mut State| {
            if more {
                s.nav_open = true;
            } else {
                s.navigate(screen);
            }
        })
}

fn drawer(s: &State, p: Palette) -> El {
    let mut nav = col().w_full().gap(2.0);
    let mut group = "";
    for screen in Screen::NAV {
        if screen.group() != group {
            group = screen.group();
            nav = nav.child(
                el().pt(if group == "Operations" { 0.0 } else { 10.0 })
                    .pb(4.0)
                    .px(8.0)
                    .child(ui::micro(group, p)),
            );
        }
        nav = nav.child(nav_item(p, screen, s.screen == screen));
    }
    col()
        .key("drawer")
        .absolute(0.0, 0.0)
        .w(272.0)
        .h_full()
        .padding(14.0)
        .gap(10.0)
        .fill(p.panel_solid)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.line)
        .child(
            row()
                .w_full()
                .center_y()
                .child(brand(p))
                .child(ui::spacer())
                .child(
                    el().w(28.0)
                        .h(28.0)
                        .center()
                        .radius(8.0)
                        .fill(p.inset)
                        .child(text("×").font(type_::H2).color(p.text_2))
                        .on_press(|s: &mut State| s.nav_open = false),
                ),
        )
        .child(el().w_full().h(1.0).fill(p.line))
        .child(
            nav.scroll(ScrollSpec {
                stick_bottom: false,
            })
            .shrink()
            .min_h(0.0),
        )
        .child(ui::spacer())
        .child(session_footer(s, p))
}
