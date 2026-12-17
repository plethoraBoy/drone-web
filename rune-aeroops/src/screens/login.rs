//! Sign-in screen: gateway base URL, email and password, with the AeroOps
//! brand and the same honest error text the API returns.

use crate::state::State;
use crate::theme::Palette;
use crate::ui::{self, type_};
use rune::{Cx, El, col, el, row, text, text_input};

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = Palette::new(cx.system_dark());
    let [top, right, bottom, left] = cx.safe_area();

    let base = text_input(&s.base, type_::BODY)
        .key("base")
        .label("API base")
        .placeholder("http://localhost:8010/api/v1", p.text_3)
        .color(p.text)
        .h(40.0)
        .padding(11.0)
        .radius(10.0)
        .fill(p.inset_2)
        .border(1.0, p.line_strong)
        .on_edit(|s: &mut State| &mut s.base);
    let email = text_input(&s.email, type_::BODY)
        .key("email")
        .label("Email")
        .placeholder("you@organization.local", p.text_3)
        .color(p.text)
        .h(40.0)
        .padding(11.0)
        .radius(10.0)
        .fill(p.inset_2)
        .border(1.0, p.line_strong)
        .on_edit(|s: &mut State| &mut s.email)
        .on_submit(|s: &mut State, _| s.login());
    let password = text_input(&s.password, type_::BODY)
        .key("password")
        .label("Password")
        .placeholder("Password", p.text_3)
        .color(p.text)
        .h(40.0)
        .padding(11.0)
        .radius(10.0)
        .fill(p.inset_2)
        .border(1.0, p.line_strong)
        .on_edit(|s: &mut State| &mut s.password)
        .on_submit(|s: &mut State, _| s.login());

    let mut submit = ui::button(
        p,
        if s.logging_in {
            "Signing in…"
        } else {
            "Sign in"
        },
        true,
    )
    .w_full()
    .h(40.0)
    .justify_center();
    if !s.logging_in {
        submit = submit.on_press(|s: &mut State| s.login());
    }

    let mut form = col()
        .w_full()
        .max_w(420.0)
        .gap(12.0)
        .padding(22.0)
        .radius(18.0)
        .fill(p.panel)
        .border(1.0, p.line_strong)
        .child(
            col()
                .w_full()
                .center()
                .gap(2.0)
                .pb(4.0)
                .child(ui::micro("Flight Operations Console", p))
                .child(text("AeroOps Drone Control").font(type_::H1).color(p.text))
                .child(ui::body("Centralized drone fleet operations", p)),
        )
        .child(ui::field(p, "API base", base))
        .child(ui::field(p, "Email", email))
        .child(ui::field(p, "Password", password));
    if let Some(err) = &s.login_error {
        form = form.child(ui::error(p, err));
    }
    form = form.child(submit).child(
        col()
            .w_full()
            .gap(3.0)
            .padding(10.0)
            .radius(10.0)
            .fill(p.inset)
            .child(
                row()
                    .gap(6.0)
                    .center_y()
                    .child(el().w(6.0).h(6.0).radius(3.0).fill(p.amber))
                    .child(ui::micro("Development seed accounts", p)),
            )
            .child(
                text("admin@skyline.local / Admin123!")
                    .font(type_::LABEL.mono())
                    .color(p.text_2),
            )
            .child(
                text("operator@skyline.local / Operator123!")
                    .font(type_::LABEL.mono())
                    .color(p.text_2),
            )
            .child(ui::micro(
                "Only active when SEED_DEMO=true. Android emulators reach the host at 10.0.2.2.",
                p,
            )),
    );

    col()
        .w_full()
        .h_full()
        .fill(p.bg)
        .pt(top)
        .pb(bottom)
        .pl(left)
        .pr(right)
        .padding(20.0)
        .center()
        .child(form)
        .child(
            row()
                .gap(6.0)
                .pt(14.0)
                .center_y()
                .child(el().w(6.0).h(6.0).radius(3.0).fill(p.mint))
                .child(ui::micro("Authorized operations only", p))
                .child(el().w(1.0).h(10.0).fill(p.line_strong))
                .child(ui::micro("Simulated drones are labelled SIM", p))
                .child(el().w(1.0).h(10.0).fill(p.line_strong))
                .child(ui::micro("Desktop · Android", p)),
        )
}
