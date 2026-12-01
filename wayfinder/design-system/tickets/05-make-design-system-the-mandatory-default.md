---
id: "05"
title: Make design-system the mandatory documented default
type: task
status: open
assignee:
blocked_by: ["02"]
---

## Question

Update `docs/stack.md`, `docs/stacks/gui.md`, and `docs/workflows/new-app.md` per ticket 02's
plan so that `crates/design-system` is the required default for every GUI app (present and
future, including `german-teacher` once it's implemented) — no app may style directly through
raw egui calls once it depends on the crate. Resolve when the docs reflect this and the root
`AGENTS.md`'s registry/rules are updated if the new shared crate needs a row or a rule
cross-reference.
