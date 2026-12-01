---
id: "02"
title: Finalize design-system crate architecture and enforcement shape
type: grilling
status: closed
assignee: jackcat13
blocked_by: ["01"]
---

## Question

With the concrete `Theme` settled (ticket 01), lock the implementation-ready architecture:

- The exact public API surface of `crates/design-system`'s kind-agnostic core (types/functions
  for `ColorRole`, `SpacingStep`, `TypeStep`, `Radius`, `Theme`) and of its `egui`-feature
  adapter module (how an app resolves a `ColorRole`/`SpacingStep`/etc. to a concrete
  `egui::Color32`/point value/`Style`).
- The ast-grep lint's exact match pattern(s) — read this repo's existing rules under
  `lint/ast-grep/` first to match its conventions (pattern style, test fixtures, how a rule is
  registered) before designing a new one. Decide precisely what's banned (raw
  `egui::Color32::from_rgb`/`from_rgba`/hex literals, raw spacing/font-size literals passed to
  egui layout/style calls) and where it applies (apps depending on `design-system`, excluding
  the crate's own adapter module).
- Where and how `docs/stack.md`, `docs/stacks/gui.md`, and `docs/workflows/new-app.md` need to
  change to make the crate the mandatory default for GUI apps (feeds ticket 05).

Resolve by recording these as a concrete implementation plan (crate module layout, API
signatures, lint pattern description, doc changes needed) that tickets 03–05 build from
directly.

## Resolution

Grilled with the user across two rounds; full architecture locked, with the rationale for the
genuinely trade-off-bearing calls captured in
[`docs/adr/0006-design-system-crate-architecture.md`](../../../docs/adr/0006-design-system-crate-architecture.md).

### Core (`crates/design-system`, no UI-framework deps, default-off `egui` feature)

Module layout:
- `src/lib.rs` — re-exports only.
- `src/color.rs` — `ColorRole` (8 variants: `Background`, `Surface`, `SurfaceElevated`,
  `TextPrimary`, `TextMuted`, `Accent`, `Success`, `Danger` — `SurfaceElevated` added beyond the
  map's original 7 to name ticket 01's `surface-2` elevation step) and `Rgba { r: u8, g: u8, b:
  u8, a: u8 }` (alpha included even though the settled `Theme` is fully opaque today, so a future
  token needing transparency — an overlay, a disabled-state scrim — doesn't force a breaking
  type change).
- `src/spacing.rs` — `SpacingStep` (`Xs`/`Sm`/`Md`/`Lg`/`Xl`).
- `src/type_scale.rs` — `TypeStep` (`Body`/`Heading`/`Title`) and `FontFamily` (`Inter`,
  `JetBrainsMono`).
- `src/radius.rs` — `Radius` (`Sm`/`Lg`).
- `src/theme.rs` — `Theme` struct; `Theme::signal_dark() -> Theme` is the *only* constructor
  (`impl Default for Theme` delegates to it) — there is exactly one theme, and the API says so.
  Getter methods: `color(ColorRole) -> Rgba`, `spacing(SpacingStep) -> f32`,
  `type_size(TypeStep) -> f32`, `radius(Radius) -> f32`, `font_family(TypeStep) -> FontFamily`.
  All exhaustive matches, no `Option`/`Result` — every variant has a value in the one `Theme`.

### Egui adapter (`#[cfg(feature = "egui")] pub mod egui;`)

An extension trait `EguiTheme`, implemented for `Theme`:
- `color32(&self, role: ColorRole) -> egui::Color32` — via `Color32::from_rgba_unmultiplied`
  (egui's standard non-premultiplied form).
- `font_id(&self, step: TypeStep) -> egui::FontId`.
- `points(&self, step: SpacingStep) -> f32` — same value as `Theme::spacing`, under the
  egui-idiomatic name.
- `corner_radius(&self, radius: Radius) -> f32`.
- `apply(&self, ctx: &egui::Context)` — the one call most apps need at startup. Builds
  `egui::Style`/`Visuals` from only the fields `Theme` actually defines (the 8 `ColorRole`s onto
  the relevant `Visuals::widgets.*`/`hyperlink_color`/`selection.bg_fill` fields, the 5
  `SpacingStep`s onto `Style::spacing`, the 3 `TypeStep`s onto `Style::text_styles` for both font
  families, the 2 `Radius`s onto `Visuals::*_rounding`) and calls `ctx.set_style(...)`. Anything
  egui defaults to that `Theme` has no token for (window shadows, frame width, etc.) is left at
  egui's default — never invented.
- The crate embeds the Inter and JetBrains Mono font files (`include_bytes!`); `apply()` installs
  them via `ctx.set_fonts(...)`. No consuming app handles font files itself.

### Lint (`lint/ast-grep/`)

Two new rules (one concern each, matching the existing `no-anyhow-in-crates`/`no-string-error`
convention: `id`/`language: rust`/`severity: error`/`message`/`note` pointing at the crate's
docs/`docs/conventions.md`, `files`, `ignores`, `rule`), both scoped to:
- `files: ["apps/**/*.rs", "crates/**/*.rs"]`
- `ignores:` the existing `**/tests/**`, `**/benches/**`, `**/examples/**`, plus
  `crates/design-system/**` (the crate's own `Theme`/adapter legitimately construct raw
  `Color32`/`FontId`/`Spacing` values — that's what it's *for*).

1. **`no-raw-egui-color`** — bans `egui::Color32::from_rgb`/`from_rgba_unmultiplied`/`from_hex`/
   `from_gray` calls and bare named constants (`Color32::RED`, `::WHITE`, …). Catches
   `life-dashboard`'s 3 current `egui::Color32::RED` call sites
   ([`app.rs:163`](../../../apps/life-dashboard/src/app.rs:163),
   [`dashboard/mod.rs:67`](../../../apps/life-dashboard/src/dashboard/mod.rs:67),
   [`settings/mod.rs:143`](../../../apps/life-dashboard/src/settings/mod.rs:143)) as violations —
   deliberately, since ticket 6 migrates them to `theme.color32(ColorRole::Danger)`.
2. **`no-raw-egui-style-literals`** — bans literal-construction `egui::FontId::new(<lit>, ...)` /
   `::proportional(<lit>)` / `::monospace(<lit>)`, and literal fields inside an `egui::Spacing {
   ... }` struct literal. Deliberately *not* a ban on every bare numeric literal passed to egui
   layout calls (e.g. `ui.add_space(4.0)`) — that's a far broader, noisier rule outside what this
   ticket asks for, since one-off layout tweaks aren't theme bypasses.

### Doc changes (feed ticket 05)

- `docs/stack.md` — the "GUI (desktop)" row in "By kind of app" adds `crates/design-system`
  (with the `egui` feature) as a required entry alongside `eframe`/`egui`, naming it mandatory
  in the row itself, not a footnote.
- `docs/stacks/gui.md` — new "Styling" section: `design-system`'s `egui` feature is the only
  sanctioned way to style a GUI app; names both lint rules; links to the crate's own docs for the
  token vocabulary.
- `docs/workflows/new-app.md` — step 3 ("Fill in the context") gets a GUI-kind bullet: add
  `design-system` as a path dependency with the `egui` feature, call
  `Theme::signal_dark().apply(&ctx)` at startup, never call egui's raw styling API directly.

### ADR

[`docs/adr/0006-design-system-crate-architecture.md`](../../../docs/adr/0006-design-system-crate-architecture.md)
records the single-crate-with-feature-gate choice (rule of two), the extension-trait adapter
shape, and the crate-owns-font-embedding decision — the three genuinely-traded-off, hard-to-reverse
calls this ticket made.
