# GUI (desktop) apps

## Stack

- `eframe` + `egui` — immediate-mode GUI, pure Rust, no platform webview. Cross-platform on
  Linux, macOS, Windows out of the box.
- `tokio` — background async runtime for I/O (connectors, network calls, file parsing) that
  must not block the UI thread. Only add once a feature actually needs it.
- `poll-promise` — bridges a `tokio` task into the egui `update` loop: spawn the future, store
  the `Promise` in app state, and poll it each frame instead of blocking.
- `etcetera` — resolves per-OS config/data directories (`choose_app_strategy(AppStrategyArgs {
  ... })`) instead of hand-rolling `$HOME`/`%APPDATA%` logic. Not `directories`: its `dirs-sys`
  dependency pulls in `option-ext` (MPL-2.0), which fails the repo's permissive-only licence
  gate (`deny.toml`).

Android and WebAssembly targets are explicitly out of scope: WASM would need a backend (CORS, no
local subprocess, no native SQLite) and Android needs its own NDK/signing toolchain.

## Styling

`crates/design-system` (`egui` feature) is the only sanctioned way to style a GUI app — never
call egui's raw styling API directly (`egui::Color32::from_rgb`/`from_rgba`/hex literals, raw
`egui::FontId`/`Spacing` literals). Depend on it with the `egui` feature, and at startup call
`Theme::signal_dark().apply(&ctx)` once to install the single dark `Theme` (palette, spacing,
type scale, radii, fonts) onto the `egui::Context`. Need a color, font, spacing, or radius inside
a widget: use the `EguiTheme` extension trait's `color32`/`font_id`/`points`/`corner_radius`
methods on a `Theme` value, never a raw egui constant or literal. Two ast-grep rules
(`no-raw-egui-color`, `no-raw-egui-style-literals`) enforce this as part of `just check`; see the
crate's own docs for the full token vocabulary (`ColorRole`/`SpacingStep`/`TypeStep`/`Radius`).

## Project layout

- `src/main.rs` — thin: sets up `tracing`, calls `life_dashboard::run()`.
- `src/lib.rs` — the `eframe::App` implementation and `run()`, which builds `NativeOptions` and
  calls `eframe::run_native`.
- As the app grows, split UI panels and state into their own modules (e.g. `src/ui/`,
  `src/state.rs`); keep `lib.rs` to wiring `run()` together.

## Patterns

- **Background work**: never block `update()`. Spawn long-running work (file I/O, network
  requests, DB queries) on a `tokio` runtime owned by the app, wrap the result in a
  `poll_promise::Promise`, and poll it in `update()`; call `ctx.request_repaint()` after
  spawning so egui keeps redrawing until the promise resolves.
- **Config/data dirs**: resolve paths once at startup via `etcetera::choose_app_strategy`, store
  the resolved path(s) in app state, and pass concrete paths down rather than re-resolving per
  call.
- **State**: keep `App` as plain data (`Default`-constructible where possible); avoid hidden
  global state so the UI stays easy to test by constructing `App` directly.

## Testing

- Pure logic (data transforms, formatting, parsing) goes in plain functions with unit tests,
  kept separate from the `eframe::App` type so it doesn't need a display to test.
- The `eframe::App` itself is not unit-tested directly (no headless display in CI); verify it by
  running the app locally (`cargo run`).

## CI and tooling

- No extra `ci.env` needed for a pure-Rust `eframe` build on Linux/macOS/Windows native targets.
- If a future egui feature needs system libraries (e.g. `libgtk` for native file dialogs on
  Linux), add them via the app's `ci.env`/`ci.sh` rather than changing the shared CI defaults.

## Pitfalls

- Adding `tokio`/`poll-promise`/`etcetera` to `Cargo.toml` before any code uses them fails
  `cargo machete` (unused dependencies). Add each dependency only when the feature that needs it
  lands.
