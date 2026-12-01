---
label: wayfinder:map
title: Shared GUI Design System
status: closed
---

## Destination

A real, mandatory `design-system` crate exists (kind-agnostic tokens + an `egui`-feature
adapter), its one dark `Theme` is settled, an ast-grep lint enforces that apps only style
through it, it's documented as the required default for every GUI app, and `life-dashboard` is
fully migrated to it (no raw egui styling calls left). This map carries execution — overriding
Wayfinder's default "plan, don't do" — because the user wants the standard actually in place and
enforced, not just specified for a later session.

## Notes

- **Scope override**: this map ends with code, not just a spec. Tickets 3–6 below build real
  things (a crate, a lint, docs, a migration), not decisions to hand off.
- **Vocabulary**:
  - `ColorRole` — semantic color names apps ask for, never raw hex: `background`, `surface`,
    `text-primary`, `text-muted`, `accent`, `success`, `danger`.
  - `SpacingStep` — a 5-step scale: `xs`, `sm`, `md`, `lg`, `xl`.
  - `TypeStep` — named text sizes: `body`, `heading`, `title`.
  - `Radius` — two corner-rounding values: `sm`, `lg`.
  - `Theme` — the single dark theme: one concrete value per `ColorRole` × `SpacingStep` ×
    `TypeStep` × `Radius`, plus a pinned font family. Dark-only; no light theme, no
    theme-switching concept.
- **Crate layout**: one crate, `crates/design-system` — a kind-agnostic core (the vocabulary
  above, as plain data, no UI-framework types) plus an `egui` Cargo feature gating the adapter
  module that maps `Theme` onto `egui::Style`/`Visuals` and is the *only* sanctioned styling API
  apps call. Two crates only if a second UI kind ever needs its own adapter — not now (rule of
  two).
- **Enforcement**: an ast-grep lint, scoped to apps that depend on `design-system`, banning
  direct calls to egui's raw styling surface (`egui::Color32::from_rgb`/`from_rgba`/hex, raw
  spacing/font-size literals) outside the crate's own adapter module. "Mandatory" means: any app
  that depends on the crate cannot bypass the adapter, and every *new* GUI app is required to
  depend on it via `docs/stack.md`/`docs/workflows/new-app.md`. `life-dashboard` additionally
  gets migrated for real as part of this map (ticket 6) rather than grandfathered.
- **Standing rule** (persists past this map): any future UI need not yet covered by the
  tokens/theme must be specified by extending this system (a new token, a proposed addition),
  never bypassed with ad hoc styling in app code.
- `german-teacher` has no code yet (still mid its own Wayfinder map) — nothing to migrate there;
  it picks up the mandatory dependency automatically once it's implemented, via the doc update
  in ticket 5.
- Visual direction is settled with an HTML prototype (fast iteration), not egui code.
- Consult `docs/stacks/gui.md` and `docs/conventions.md`, and this repo's existing
  `lint/ast-grep/` rules (for ticket 2's lint-shape research), when resolving any ticket.

## Decisions so far

- [Prototype dark-theme visual direction](tickets/01-prototype-dark-theme-visual-direction.md):
  **Variant D — Signal Dark** — near-black (`#0c0c0d`/`#151516`), sparse orange accent
  (`#ff6a1a`), Inter body + JetBrains Mono headings/labels, sharp radii (`3px`/`6px`), roomy
  spacing, no borders (surfaces distinguished by background-color steps only).
- [Finalize design-system crate architecture and enforcement shape](tickets/02-finalize-crate-architecture-and-enforcement-shape.md):
  one crate with a feature-gated `egui` adapter (extension trait `EguiTheme`, crate owns font
  embedding, `Theme::signal_dark()` is the sole constructor), `ColorRole` grows an 8th variant
  (`SurfaceElevated`) and colors carry alpha (`Rgba`), two narrowly-scoped ast-grep lints
  (`no-raw-egui-color`, `no-raw-egui-style-literals`) — see
  [ADR 0006](../../docs/adr/0006-design-system-crate-architecture.md).
- [Build the design-system crate](tickets/03-build-the-design-system-crate.md): `crates/design-system`
  built for real — kind-agnostic core (`ColorRole`, `SpacingStep`, `TypeStep`, `Radius`,
  `FontFamily`) plus `Theme::signal_dark()` carrying ticket 01's concrete values, and a
  feature-gated `egui` adapter (`EguiTheme::apply`) as the sole styling entry point; `just check`
  passes in full (99.47% coverage).
- [Author and wire the styling ast-grep lint](tickets/04-author-and-wire-the-styling-lint.md):
  `no-raw-egui-color` and `no-raw-egui-style-literals` added under `lint/ast-grep/` per ticket 02's
  spec, with test fixtures; already live in `just check-repo` via the existing `sgconfig.yml`
  wiring — no new plumbing needed. Deliberately fails on `life-dashboard`'s 3 existing
  `Color32::RED` sites until ticket 6 migrates them.
- [Make design-system the mandatory documented default](tickets/05-make-design-system-the-mandatory-default.md):
  `docs/stack.md`, `docs/stacks/gui.md` (new "Styling" section), and `docs/workflows/new-app.md`
  updated per ticket 02's plan to name `crates/design-system` (`egui` feature) as required for
  every GUI app; root `AGENTS.md`'s registry already carried the crate's row from ticket 03.
- [Migrate life-dashboard to the design-system crate](tickets/06-migrate-life-dashboard.md):
  `life-dashboard` now depends on `design-system` (`egui` feature) and calls
  `Theme::signal_dark().apply()` once at startup; the 3 `Color32::RED` error-label sites now use
  `ColorRole::Danger`. The only raw styling found beyond those was the app's own light/dark/system
  theme switcher, which directly conflicted with the settled dark-only architecture rather than
  exposing a missing token — it was removed (DB column, enum, picker UI) instead of grandfathered.
  `just check apps/life-dashboard` and `just check-repo` (both ast-grep lints included) pass
  clean; the app launches without crashing, though the visual check couldn't be screenshotted in
  this sandbox (no display access) and should get a quick human look.

## Not yet specified

- A concrete process/checklist for proposing a token/adapter extension when a future UI need
  isn't covered — the standing rule above states the principle but not yet the mechanics.

## Out of scope

- A shared component library (buttons/cards/tiles as reusable widgets) — ruled out when the
  destination was named; tokens/theme only.
- Adapters for other UI kinds (web, wasm, embedded, game) — ruled out; the crate's
  kind-agnostic core anticipates them, but no adapter is built until a real app of that kind
  exists.
- A light theme — ruled out; dark-only by explicit preference.
