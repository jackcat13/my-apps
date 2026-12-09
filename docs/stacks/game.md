# Game apps

## Stack

- `bevy` (default features): ECS, 2D/3D rendering, windowing, input, audio, asset loading.
  Chosen over `macroquad`/`ggez`/a hand-rolled loop for its ECS architecture, plugin system,
  and larger ecosystem; the accepted cost is a much bigger dependency tree and longer compile
  times than those alternatives (`cargo tree` on a fresh app is ~1800 lines).
- `anyhow`, `tracing`/`tracing-subscriber` — same as every other app (`docs/stack.md`), not
  Bevy-specific.
- **Persistence: `ron` + `etcetera`, not `docs/stack.md`'s `serde_json`/`toml`.** A game save
  is hand-inspected and hand-edited during development far more often than an app's config
  file is (tuning a resource count, replaying a specific state); RON's terser, Rust-literal-like
  syntax reads and edits more easily than JSON or TOML for that use case, and is worth the one
  extra dependency it costs. This is a repo-wide rule for every app of this kind, not a
  per-app deviation — don't re-justify it in an app's own `AGENTS.md`. Resolve the save
  directory with `etcetera::choose_app_strategy` (same pattern `life-dashboard` uses for its
  database path) rather than hand-rolling platform-specific paths, and encode/decode with
  `ron::ser::to_string_pretty`/`ron::from_str`. Wrap `etcetera`'s and `ron`'s errors in a
  `thiserror` enum per `docs/conventions.md`, not `anyhow`, since save/load is a library
  module, not the binary's top level.

## Project layout

Same as any other app: thin `main.rs` (installs `tracing_subscriber`, calls `lib.rs::run`),
`lib.rs` builds and runs the `bevy::app::App`. Keep plugin/system registration that doesn't
need a real window or GPU in a free function (e.g. `configure(&mut App)`) separate from the
`DefaultPlugins` wiring, so it can run under `MinimalPlugins` in tests (see Testing below).
As the game grows, split systems/components into modules (e.g. `src/combat.rs`,
`src/economy.rs`); there's no Bevy-specific convention to add here yet.

## Patterns

- **`LogPlugin` conflicts with the repo's standard logging.** `DefaultPlugins` includes
  `LogPlugin`, which tries to install its own global `tracing` subscriber. Every app's
  `main.rs` already does this via `tracing_subscriber::fmt().init()`. Left enabled, the
  second attempt doesn't panic, but logs a confusing "could not set global logger" error on
  every startup. Disable it: `DefaultPlugins.disable::<LogPlugin>()`.
- **`App::run()` returns `AppExit`, not `Result`.** Convert it at the top level to keep the
  repo's `anyhow::Result<()>` convention:
  ```rust
  match app.run() {
      AppExit::Success => Ok(()),
      AppExit::Error(code) => Err(anyhow!("app exited with code {code}")),
  }
  ```

## Testing

- **Never call `App::run()` (with `DefaultPlugins`) in a test.** It blocks on the winit event
  loop and opens a real window; under `cargo test`/CI there is no display, and even where
  there is one, the test would hang.
- Test ECS logic by building a headless `App` with `MinimalPlugins` instead, calling
  `app.update()` to run one frame, then asserting on `app.world()`:
  ```rust
  let mut app = App::new();
  app.add_plugins(MinimalPlugins);
  configure(&mut app); // the free function from "Project layout", not DefaultPlugins wiring
  app.update();
  assert_eq!(app.world().resource::<ClearColor>().0, expected);
  ```
- This keeps unit tests fast (no window/GPU/audio-device startup) and portable to CI.
- **Using `States` under `MinimalPlugins` needs `StatesPlugin` added explicitly.**
  `DefaultPlugins` includes it; `MinimalPlugins` doesn't, and `app.init_state::<S>()` without
  it panics with "The `StateTransition` schedule is missing". It isn't in `bevy::prelude::*` —
  import it from `bevy::state::app::StatesPlugin`. Guard the add so the same plugin works
  under both plugin groups without double-adding it under `DefaultPlugins`:
  ```rust
  if !app.is_plugin_added::<StatesPlugin>() {
      app.add_plugins(StatesPlugin);
  }
  ```
- **A `NextState` set in `Update` only takes effect on the following frame.** The
  `StateTransition` schedule that applies it runs before `Update`, so a test that sets state
  via a system (not `App::insert_state`) needs a second `app.update()` before asserting the
  new `State<S>`.

## CI and tooling

- Compiling Bevy on Linux needs system dev headers even though building needs no GPU or
  display (only actually running the window does). Set in the app's `ci.env`:
  ```sh
  APT_PACKAGES="g++ pkg-config libx11-dev libasound2-dev libudev-dev libxkbcommon-dev libwayland-dev"
  ```
- No extra `TARGETS` or `ci.sh` needed so far.

## Pitfalls

- Don't assume `App::new().add_plugins(DefaultPlugins)` is side-effect-free at construction
  time: avoid exercising it at all outside `run()`. Keep test coverage on `MinimalPlugins`.
- `cargo clippy --all-targets --all-features` compiles test targets but never runs them, so it
  does not touch a window either; it passed cleanly against the full `pedantic` gate on the
  first app of this kind with no suppressions needed.
