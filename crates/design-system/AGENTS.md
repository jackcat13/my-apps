# design-system

Shared library crate in `crates/design-system/`. The shared rules in the root `AGENTS.md` and
`docs/` apply too.

## Purpose

Kind-agnostic GUI design tokens and theme, with an egui adapter

## Consumers

<!-- Apps depending on this crate. Keep in sync; changes here are re-checked in all of them by CI. -->

None yet. Intended for `apps/life-dashboard` and any future GUI app in this repo.

## Commands

```bash
just check crates/design-system  # from the repo root: the full gate (coverage floor 80%)
```

## Quality settings

- Opt-in crate-root lints (`indexing_slicing`, `arithmetic_side_effects`): none. Required if this
  crate parses untrusted input (docs/workflows/quality.md).

## API notes

<!-- Stability expectations, main types, feature flags. Keep dependencies minimal. -->

- Core tokens (`ColorRole`, `SpacingStep`, `TypeStep`, `Radius`, `FontFamily`) and `Theme` are
  plain data with no UI-framework types. `Theme::signal_dark()` (also `Theme::default()`) is the
  only constructor — there is one theme, not a builder.
- The `egui` feature (optional dependency, off by default) gates `design_system::egui`, which adds
  the `EguiTheme` extension trait on `Theme`. `EguiTheme::apply(&ctx)` is the sanctioned way for an
  app to style `egui` from this crate: it embeds Inter and `JetBrains` Mono and installs a dark
  `egui::Style`/`Visuals` built only from `Theme`'s tokens, leaving every other field at egui's own
  default.
- All token enums are `#[non_exhaustive]`: adding a variant is not a breaking change for this
  crate's own consumers.

## Notes and pitfalls

<!-- Things learned while working on this crate. -->

- Fonts are embedded via `include_bytes!` from `assets/fonts/` (Inter and `JetBrains` Mono
  variable-weight TTFs, both OFL-1.1 — see the `*-OFL.txt` files there). `cargo-deny`'s license
  database doesn't yet recognize `OFL-1.1`/`Ubuntu-font-1.0` as *encountered* (no crate on
  crates.io currently carries them), so those two allowances in the root `deny.toml` show as
  unmatched-allowance warnings, not failures; this is expected, not a misconfiguration.
- There is deliberately no theme builder/configuration API: this crate ships exactly one theme
  (`signal_dark`). A second theme is out of scope for this ticket — see
  `wayfinder/design-system/map.md`.
