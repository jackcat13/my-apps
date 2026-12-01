---
id: "03"
title: Build the design-system crate
type: task
status: open
assignee:
blocked_by: ["02"]
---

## Question

Build `crates/design-system` for real, per ticket 02's architecture: the kind-agnostic tokens
core (`ColorRole`, `SpacingStep`, `TypeStep`, `Radius`, the single dark `Theme` with ticket 01's
concrete values and font) plus the `egui`-feature adapter module mapping `Theme` onto
`egui::Style`/`Visuals` and exposing the only sanctioned styling API. Follow
`docs/workflows/new-app.md`'s crate-creation process and `docs/conventions.md`. Resolve when the
crate exists, builds, and passes `just check` for the crate itself.
