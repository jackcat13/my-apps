---
id: "04"
title: Author and wire the styling ast-grep lint
type: task
status: open
assignee:
blocked_by: ["02"]
---

## Question

Author the ast-grep rule ticket 02 specified (banning raw egui styling calls outside
`design-system`'s adapter module, in apps that depend on the crate) under `lint/ast-grep/`,
matching this repo's existing rule/test conventions, and wire it into the standard quality gate
per `docs/workflows/quality.md`. Resolve when the rule exists, has test fixtures, and runs as
part of `just check`.
