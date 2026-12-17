//! Shared AeroOps widgets: cards, pills, buttons, fields, stat tiles and the
//! small formatting helpers the screens use.

use crate::theme::Palette;
use rune::{Color, El, col, el, row, text};

/// A compact type scale for a dense operations console.
pub mod type_ {
    use rune::TextStyle;

    pub const DISPLAY: TextStyle = TextStyle::new(26.0, 300.0);
    pub const H1: TextStyle = TextStyle::new(20.0, 600.0);
    pub const H2: TextStyle = TextStyle::new(14.0, 600.0);
    pub const BODY: TextStyle = TextStyle::new(13.0, 400.0);
    pub const LABEL: TextStyle = TextStyle::new(12.0, 500.0);
    pub const MICRO: TextStyle = TextStyle::new(9.5, 600.0);
}

pub fn panel(p: Palette) -> El {
    el().fill(p.panel).radius(14.0).border(1.0, p.line)
}

pub fn card(p: Palette) -> El {
    panel(p).padding(14.0)
}

pub fn micro(s: impl Into<String>, p: Palette) -> El {
    text(s.into().to_uppercase())
        .font(type_::MICRO)
        .color(p.text_3)
}

pub fn label(s: impl Into<String>, p: Palette) -> El {
    let s: String = s.into();
    text(s).font(type_::LABEL).color(p.text_2)
}

pub fn heading(s: impl Into<String>, p: Palette) -> El {
    let s: String = s.into();
    text(s).font(type_::H2).color(p.text)
}

pub fn body(s: impl Into<String>, p: Palette) -> El {
    let s: String = s.into();
    text(s).font(type_::BODY).color(p.text_2)
}

pub fn pill(_p: Palette, s: &str, tone: Color) -> El {
    el().px(8.0)
        .py(2.0)
        .radius(99.0)
        .fill(tone.alpha(0.14))
        .border(1.0, tone.alpha(0.38))
        .child(text(s.to_string()).font(type_::MICRO).color(tone))
}

pub fn button(p: Palette, label: &str, primary: bool) -> El {
    el().h(32.0)
        .px(14.0)
        .center()
        .radius(9.0)
        .fill(if primary { p.orange } else { p.inset })
        .border(1.0, if primary { p.orange } else { p.line_strong })
        .hover_fill(if primary { p.orange_2 } else { p.inset_2 })
        .child(
            text(label.to_string())
                .font(type_::LABEL)
                .color(if primary {
                    Color::srgb(0xffffff)
                } else {
                    p.text
                }),
        )
}

pub fn field(p: Palette, label: &str, input: El) -> El {
    col().gap(5.0).child(micro(label, p)).child(input)
}

pub fn input_frame(p: Palette) -> El {
    el().h(40.0)
        .padding(11.0)
        .radius(10.0)
        .fill(p.inset_2)
        .border(1.0, p.line_strong)
}

pub fn stat(p: Palette, label: &str, value: impl Into<String>, tone: Color) -> El {
    col()
        .gap(4.0)
        .padding(14.0)
        .radius(14.0)
        .fill(p.panel)
        .border(1.0, p.line)
        .child(micro(label, p))
        .child(text(value.into()).font(type_::DISPLAY).color(tone))
}

pub fn progress(p: Palette, pct: f64, tone: Color) -> El {
    let f = (pct.clamp(0.0, 100.0) / 100.0) as f32;
    row()
        .w_full()
        .h(5.0)
        .radius(3.0)
        .fill(p.inset)
        .child(el().h(5.0).radius(3.0).fill(tone).flex_basis_frac(f))
}

pub fn spacer() -> El {
    el().grow(1.0)
}

pub fn empty(p: Palette, message: &str) -> El {
    col()
        .w_full()
        .py(28.0)
        .center()
        .gap(4.0)
        .child(text(message.to_string()).font(type_::BODY).color(p.text_3))
}

pub fn loading(p: Palette) -> El {
    row()
        .w_full()
        .py(28.0)
        .center()
        .child(text("Loading…").font(type_::BODY).color(p.text_3))
}

pub fn error(p: Palette, message: &str) -> El {
    el().w_full()
        .padding(12.0)
        .radius(10.0)
        .fill(p.red.alpha(0.1))
        .border(1.0, p.red.alpha(0.35))
        .child(text(message.to_string()).font(type_::BODY).color(p.red))
}

pub fn page_title(p: Palette, title: &str, subtitle: &str) -> El {
    col()
        .gap(2.0)
        .child(text(title.to_string()).font(type_::H1).color(p.text))
        .child(text(subtitle.to_string()).font(type_::BODY).color(p.text_3))
}

pub fn kv(p: Palette, k: &str, v: impl Into<String>) -> El {
    row()
        .w_full()
        .justify_between()
        .gap(12.0)
        .child(text(k.to_string()).font(type_::LABEL).color(p.text_3))
        .child(text(v.into()).font(type_::LABEL).color(p.text).truncate())
}

pub fn ts(s: &str) -> String {
    let t = s.get(0..16).unwrap_or(s);
    t.replace('T', " ")
}

pub fn pct(v: Option<f64>) -> String {
    v.map(|v| format!("{v:.0}%")).unwrap_or_else(|| "—".into())
}

pub fn num(v: Option<f64>) -> String {
    v.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into())
}

pub fn count(n: i64) -> String {
    n.to_string()
}

pub fn bytes(n: i64) -> String {
    if n >= 1024 * 1024 {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    } else if n >= 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{n} B")
    }
}

/// A left-aligned section label with a hairline under it.
pub fn section(p: Palette, title: &str) -> El {
    row()
        .w_full()
        .center_y()
        .gap(10.0)
        .child(micro(title, p))
        .child(el().grow(1.0).h(1.0).fill(p.line))
}

pub fn tone_for_battery(p: Palette, v: Option<f64>) -> Color {
    match v {
        Some(v) if v <= 20.0 => p.red,
        Some(v) if v <= 45.0 => p.amber,
        Some(_) => p.mint,
        None => p.text_3,
    }
}
