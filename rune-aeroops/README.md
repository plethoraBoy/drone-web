# AeroOps (Rune port)

The AeroOps drone operations console, rebuilt natively in Rune for **desktop and Android**.
It talks to the same AeroOps gateway as the web frontend in this repository.

This crate is standalone: it depends on the upstream Rune git revision pinned in
`Cargo.toml` (no local Rune checkout required to build).

![desktop overview](demo-overview.png)

Phone layout (390 × 844):

![phone fleet](demo-phone.png)

## What is ported

| Area | Screen | Backed by |
| --- | --- | --- |
| Sign-in | Login | `POST /auth/login` (bearer mode, token kept in memory) |
| Operations | Overview, Analytics | `GET /analytics/dashboard` |
| Fleet | Drone Fleet | `GET /drones` |
| Live | Live Operations | `GET /tracking/fleet` (relative position plot + list) |
| Missions | Flight Missions | `GET /missions` |
| Telemetry | Telemetry inspector | `GET /drones`, `GET /drones/{id}/telemetry/latest` |
| Alerts | Alerts with acknowledge/resolve | `GET /alerts`, `POST /alerts/{id}/acknowledge|resolve` |
| Maintenance | Maintenance | `GET /maintenance` |
| Media | Media Gallery | `GET /media` |
| Integrations | Integrations | `GET /integrations` |
| Admin | Administration | `GET /users` |
| Settings | Connection, session, build | local state |

The layout is responsive: a command sidebar on desktop (≥ 860 points) and a top bar,
bottom navigation and slide-over drawer on phones.

## Desktop

```sh
cargo run --manifest-path rune-aeroops/Cargo.toml
```

Headless snapshots (no window required):

```sh
cargo run --manifest-path rune-aeroops/Cargo.toml -- --snap overview.png --scene overview
cargo run --manifest-path rune-aeroops/Cargo.toml -- --snap login.png --scene login
cargo run --manifest-path rune-aeroops/Cargo.toml -- --snap phone.png --scene fleet --size 390x844 --scale 1
```

Scenes: `login`, `overview`, `fleet`, `alerts`, `missions`.

## Android

Requirements: Android SDK (platform + build-tools), NDK, a JDK (`keytool`) and
`kotlinc` on `PATH`, plus the Rust targets:

```sh
rustup target add aarch64-linux-android x86_64-linux-android armv7-linux-androideabi
```

Build an APK with the cross-platform CLI (works on Windows, macOS and Linux):

```sh
rune android build --manifest-path rune-aeroops/Cargo.toml --abi arm64-v8a
# emulator / x86_64 device:
rune android build --manifest-path rune-aeroops/Cargo.toml --abi x86_64
# install on a connected device:
rune android run --manifest-path rune-aeroops/Cargo.toml --abi arm64-v8a
```

The output lands in `target/android/aeroops/aeroops-<abi>.apk`.

A built ARM64 APK is produced by:

```sh
rune android build --manifest-path rune-aeroops/Cargo.toml --abi arm64-v8a
# -> target/android/aeroops/aeroops-arm64-v8a.apk
```

### Desktop package

```sh
rune bundle --manifest-path rune-aeroops/Cargo.toml --debug \
  --name AeroOps --id dev.rune.aeroops --format win-dir,win-zip
# -> target/bundle/aeroops-windows-x86_64/ and .zip + aeroops.bundle.json
```

MSIX packaging additionally needs the Windows SDK `makeappx`/`signtool`.

On the login screen set the API base:

- Android emulator: `http://10.0.2.2:8010/api/v1` (the app defaults to this on Android)
- Physical device: `http://<your-lan-ip>:8010/api/v1`
- Desktop default: `http://localhost:8010/api/v1`

`AndroidManifest.xml` enables cleartext HTTP for local gateways; use an HTTPS
gateway for real deployments.

## Code map

- `src/lib.rs` - app entry, responsive view dispatch, `android_main!`.
- `src/state.rs` - state, background request enum, results back on the UI thread.
- `src/api.rs` - blocking gateway client (`rune-http`) and response models.
- `src/shell.rs` - desktop sidebar / mobile bottom navigation and drawer.
- `src/ui.rs`, `src/theme.rs` - AeroOps palette and shared widgets.
- `src/screens/` - login, overview/analytics, fleet/telemetry, ops, platform.
- `src/demo.rs` - fixed data for headless snapshots only.

## Verified

- `cargo test -p aeroops` (state/navigation and live-gateway tests, the latter opt-in).
- Headless desktop and phone snapshots for overview, fleet, alerts, missions and login.
- ARM64 APK built and inspected (`dev.rune.aeroops`, minSdk 26, targetSdk 35,
  `lib/arm64-v8a/libaeroops.so`, signed with the debug key).
- Windows desktop bundle (directory + zip) with a bundle receipt.
- The live gateway test (`AEROOPS_API=http://localhost:8010/api/v1 cargo test -p aeroops`)
  logged in, listed the fleet and fetched the dashboard from the running backend.

Not verified: installing/launching the APK on a device or emulator (none was available
in this environment), and iOS.

## Honest limitations

- The live-tracking screen plots relative positions; it does not embed map tiles.
- Media is listed (metadata only); upload/download from the app is not wired yet.
- Missions are read-only from this client; alert acknowledge/resolve are the only
  mutating actions besides login.
- No real aircraft is involved: SIM-labelled drones and simulated command lifecycles
  behave exactly as the backend reports them.
