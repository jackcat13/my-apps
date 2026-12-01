---
id: "03"
title: Build the design-system crate
type: task
status: closed
assignee: jackcat13
blocked_by: ["02"]
---

## Question

Build `crates/design-system` for real, per ticket 02's architecture: the kind-agnostic tokens
core (`ColorRole`, `SpacingStep`, `TypeStep`, `Radius`, the single dark `Theme` with ticket 01's
concrete values and font) plus the `egui`-feature adapter module mapping `Theme` onto
`egui::Style`/`Visuals` and exposing the only sanctioned styling API. Follow
`docs/workflows/new-app.md`'s crate-creation process and `docs/conventions.md`. Resolve when the
crate exists, builds, and passes `just check` for the crate itself.

## Resolution

Built `crates/design-system` via `docs/workflows/new-app.md`'s crate template, per ticket 02's
architecture:

- **Kind-agnostic core** (no UI-framework types): `ColorRole` (`src/color.rs`, with `Rgba`),
  `SpacingStep` (`src/spacing.rs`), `TypeStep` (`src/type_scale.rs`), `Radius` (`src/radius.rs`),
  and `FontFamily` (`src/font.rs`, `Sans`/`Mono` — added beyond ticket 02's enum list to express
  ticket 01's pinned-font decision without leaking an `egui` type into the core). All five enums
  are `#[non_exhaustive]`.
- **`Theme`** (`src/theme.rs`): one `const fn signal_dark()` constructor (also `Default`)
  populated with ticket 01's exact values — near-black palette (`#0c0c0d`/`#151516`/`#1e1e1f`
  backgrounds, `#f2ede4`/`#87867f` text, `#ff6a1a` accent, `#49b37e`/`#e5484d`
  success/danger), the 4/10/18/32/52pt spacing scale, the 13.5pt Inter body / 15pt `JetBrains`
  Mono heading / 30pt `JetBrains` Mono title scale, and 3pt/6pt radii (no-border convention
  carried by never emitting a border color). Resolver methods (`color`, `spacing`, `font_size`,
  `font_family`, `radius`) are the only way to read it.
- **`egui` adapter** (`src/egui.rs`, gated by the optional, off-by-default `egui` feature):
  `EguiTheme` extension trait on `Theme`, with `apply(&ctx)` as the one sanctioned styling entry
  point. It embeds Inter and `JetBrains` Mono (downloaded OFL-1.1 variable-weight TTFs under
  `assets/fonts/`, via `include_bytes!`) and builds a dark `egui::Style`/`Visuals` from `Theme`'s
  tokens alone — colors, corner radii, spacing, text styles — leaving every other field at egui's
  default; pinned dark via `ctx.set_theme(ThemePreference::Dark)` /
  `ctx.set_style_of(egui::Theme::Dark, style)` since this theme has no light variant.
- Registered in the root `AGENTS.md` registry and filled in the crate's own `AGENTS.md`.

`just check crates/design-system` passes in full: fmt, lints-in-sync, clippy (incl. extra
targets and `--no-default-features`/`--features egui` built alone via `cargo-hack`), tests +
coverage (16 tests, 99.47% line coverage — over the 80% floor), doctests, docs, `cargo-deny`
(advisories/bans/licenses/sources all ok — `OFL-1.1`/`Ubuntu-font-1.0` show as unmatched-allowance
warnings only, since no crates.io crate carries them yet), `cargo-machete` (no unused
dependencies), and layering.

The lint that forces apps to go through `EguiTheme` instead of styling `egui` directly is out of
scope for this ticket — that's ticket 04.
