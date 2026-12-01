---
id: "05"
title: Make design-system the mandatory documented default
type: task
status: closed
assignee: jackcat13
blocked_by: ["02"]
---

## Question

Update `docs/stack.md`, `docs/stacks/gui.md`, and `docs/workflows/new-app.md` per ticket 02's
plan so that `crates/design-system` is the required default for every GUI app (present and
future, including `german-teacher` once it's implemented) — no app may style directly through
raw egui calls once it depends on the crate. Resolve when the docs reflect this and the root
`AGENTS.md`'s registry/rules are updated if the new shared crate needs a row or a rule
cross-reference.

## Resolution

Updated all three docs per ticket 02's plan:

- [`docs/stack.md`](../../../docs/stack.md) — the "GUI (desktop)" row now names
  `crates/design-system` (`egui` feature) as required alongside `eframe`/`egui`, in the row
  itself.
- [`docs/stacks/gui.md`](../../../docs/stacks/gui.md) — new "Styling" section: `design-system`'s
  `egui` feature is the only sanctioned styling path (`Theme::signal_dark().apply(&ctx)` at
  startup, the `EguiTheme` extension trait for per-widget lookups), names both ast-grep rules,
  points at the crate's own docs for the token vocabulary.
- [`docs/workflows/new-app.md`](../../../docs/workflows/new-app.md) — step 3 ("Fill in the
  context") gets a GUI-kind bullet: add `design-system` as a path dependency with the `egui`
  feature, call `Theme::signal_dark().apply(&ctx)` at startup, never call egui's raw styling API
  directly.

Root `AGENTS.md`'s registry already carries the `design-system` row (added when the crate was
built in ticket 03); no further rule cross-reference was needed since rule 10 already points at
`docs/stack.md` as the source of truth for required dependencies. `german-teacher` picks up this
requirement automatically once it's implemented and reaches a GUI-kind app, per the map's Notes.
