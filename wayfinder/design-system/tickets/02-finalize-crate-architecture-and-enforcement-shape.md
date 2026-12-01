---
id: "02"
title: Finalize design-system crate architecture and enforcement shape
type: grilling
status: open
assignee:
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
