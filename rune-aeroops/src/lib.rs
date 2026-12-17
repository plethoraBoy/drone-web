//! AeroOps drone operations console, ported to Rune for desktop and Android.
//!
//! The UI mirrors the AeroOps web console: a responsive shell (sidebar on
//! desktop, bottom navigation and drawer on phones), login against the
//! gateway, and live screens for fleet, tracking, missions, telemetry, alerts,
//! maintenance, media, analytics, integrations and administration.
//!
//! - desktop: `cargo run -p aeroops`
//! - snapshot: `cargo run -p aeroops -- --snap overview.png --scene overview`
//! - Android: `bash scripts/android-run.sh examples/aeroops --build-only --abi x86_64`

mod api;
mod demo;
mod screens;
mod shell;
mod state;
mod theme;
mod ui;

use rune::{App, AppSpec, Cx, El};
use state::{Screen, State};
use theme::Palette;

fn view(s: &State, cx: &mut Cx<State>) -> El {
    if !s.signed_in() {
        return screens::login::view(s, cx);
    }
    let p = Palette::new(cx.system_dark());
    let content = match s.screen {
        Screen::Overview => screens::overview::view(s, p),
        Screen::Fleet => screens::fleet::fleet(s, p),
        Screen::Live => screens::platform::live(s, p),
        Screen::Missions => screens::ops::missions(s, p),
        Screen::Telemetry => screens::fleet::telemetry(s, p),
        Screen::Alerts => screens::ops::alerts(s, p),
        Screen::Maintenance => screens::ops::maintenance(s, p),
        Screen::Media => screens::platform::media(s, p),
        Screen::Analytics => screens::overview::analytics(s, p),
        Screen::Integrations => screens::platform::integrations(s, p),
        Screen::Admin => screens::platform::admin(s, p),
        Screen::Settings => screens::platform::settings(s, p),
    };
    shell::shell(s, cx, content)
}

pub fn start() {
    let spec = AppSpec::<State> {
        scenes: demo::scenes(),
        ..AppSpec::new("AeroOps", (1320.0, 860.0), || unreachable!(), view)
    };
    let app = App::new(spec);
    let handle = app.handle();
    app.init(move || State::new(handle.clone())).run();
}

#[cfg(target_os = "android")]
rune::android_main!(start);
