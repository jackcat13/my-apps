# 0006 — `design-system` crate: single crate, feature-gated adapter, crate-owned fonts

- Status: Accepted
- Date: 2026-12-01

## Context
Wayfinder's "Shared GUI Design System" map requires a real, mandatory `design-system` crate:
kind-agnostic tokens (`ColorRole`, `SpacingStep`, `TypeStep`, `Radius`, `Theme`) plus a way for
`egui` apps to resolve a token to a concrete `egui` value. This locks the implementation-ready
shape that tickets 3–5 build directly, so the trade-offs below are fixed before any code lands.

## Decision
- **One crate, not two.** `crates/design-system` holds the kind-agnostic core as plain data (no
  UI-framework types) plus an `egui` Cargo feature gating an adapter module. A second crate is
  created only when a second UI kind needs its own adapter (rule of two) — not speculatively.
- **The egui adapter is an extension trait (`EguiTheme`) implemented for `Theme`**, not a
  separate free-function module. `theme.color32(role)` / `.font_id(step)` / `.points(step)` /
  `.corner_radius(radius)` read as method calls on the token holder; `theme.apply(&ctx)` is the
  one call most apps need at startup, building `egui::Style`/`Visuals` from only the fields the
  `Theme` actually defines and leaving the rest at egui's default — it never invents an opinion
  the settled `Theme` doesn't have.
- **The crate owns font embedding.** Inter and JetBrains Mono aren't egui's built-in fonts;
  `design-system` embeds both (`include_bytes!`) and `apply()` installs them via
  `ctx.set_fonts(...)`. No consuming app plumbs font files itself.
- **`Theme` is a named constructor, not a builder.** `Theme::signal_dark()` (with `Default`
  delegating to it) is the only way to get a `Theme` — there is exactly one theme, and the API
  says so.

## Consequences
- Adding a second adapter later (e.g. a `wasm` UI kind) means adding a second feature-gated
  module to this crate, not necessarily a second crate — revisit only if/when that app exists.
- Apps take on the embedded font bytes as soon as they enable the `egui` feature, even if they
  only call `color32()` and never `apply()`. Acceptable: crate size isn't a constraint for a
  personal desktop app.
- The extension-trait shape means callers must `use design_system::egui::EguiTheme;` to see the
  methods — a one-line, discoverable cost in exchange for reading as plain method calls on
  `Theme` rather than a parallel free-function API.
- `apply()`'s "only what `Theme` defines" rule means any future look-and-feel need (window
  shadows, hyperlink styling beyond `ColorRole::Accent`, etc.) must be added as a real token to
  the vocabulary first, per the map's standing rule — never patched into `apply()` as a one-off.
