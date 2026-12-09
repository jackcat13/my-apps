# end-of-times

Context for agents working in `apps/end-of-times/`. The shared rules in the root `AGENTS.md`
and `docs/` apply too; this file only adds what's specific to this app.

## Purpose

Isometric pixel-art base-building survival game with run-based incremental meta-progression

<!-- What problem it solves, for whom, and what is out of scope. -->

## Kind and stack

- Kind: game
- Stack guide: `docs/stacks/game.md`
- Deviations from `docs/stack.md` and why: `DefaultPlugins`' `LogPlugin` is disabled. It tries
  to install its own global `tracing` subscriber, which conflicts with the one `main.rs`
  already installs via `tracing_subscriber::fmt().init()` (the repo's standard for every app);
  left enabled, it logs a confusing "could not set global logger" error on every startup.

## Architecture

- `main.rs` installs the repo's standard `tracing_subscriber`, then hands off to `lib.rs::run`.
- `run` builds a `bevy::app::App` with `DefaultPlugins` (window titled "End of Times",
  `LogPlugin` disabled — see Deviations above) and converts the returned `AppExit` into the
  `anyhow::Result<()>` the rest of the repo's apps expose.
- Game-specific resources and systems are registered by `configure(&mut App)`, kept separate
  from the plugin group so tests can run it under `MinimalPlugins` (headless: no window, GPU,
  or audio device) instead of `DefaultPlugins`.
- Design reference: `docs/new-game-design.md` (locked decisions, art direction, open threads).

<!-- Main modules and how data flows between them. Keep it short. -->

## Commands

```bash
cargo run                        # from apps/end-of-times/
just check apps/end-of-times  # from the repo root: the full gate, what CI runs
```

## Quality settings

- `ci.env`: `APT_PACKAGES` installs the system dev headers Bevy needs to compile and link on
  Linux CI (`libx11-dev`, `libasound2-dev`, `libudev-dev`, `libxkbcommon-dev`, `libwayland-dev`,
  `pkg-config`, `g++`). No GPU or display is needed to build or run the headless tests.
- `ci.sh`: none
- Opt-in crate-root lints (`indexing_slicing`, `arithmetic_side_effects`): none. Required if this
  app parses untrusted input (docs/workflows/quality.md).

## Notes and pitfalls

<!-- Things learned while working on this app. If one turns out to be general, propose moving it to docs/. -->
