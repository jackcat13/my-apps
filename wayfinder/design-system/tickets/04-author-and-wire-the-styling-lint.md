---
id: "04"
title: Author and wire the styling ast-grep lint
type: task
status: closed
assignee: jackcat13
blocked_by: ["02"]
---

## Question

Author the ast-grep rule ticket 02 specified (banning raw egui styling calls outside
`design-system`'s adapter module, in apps that depend on the crate) under `lint/ast-grep/`,
matching this repo's existing rule/test conventions, and wire it into the standard quality gate
per `docs/workflows/quality.md`. Resolve when the rule exists, has test fixtures, and runs as
part of `just check`.

## Resolution

Authored both rules ticket 02 specified, under `lint/ast-grep/rules/`, matching the existing
`no-anyhow-in-crates`/`no-blocking-sleep-in-async` conventions (`id`/`language: rust`/
`severity: error`/`message`/`note` pointing at the adapter, `files: ["apps/**/*.rs",
"crates/**/*.rs"]`, `ignores` the existing `**/tests/**`/`**/benches/**`/`**/examples/**` plus
`crates/design-system/**`):

- **`no-raw-egui-color`**
  ([`lint/ast-grep/rules/no-raw-egui-color.yml`](../../../lint/ast-grep/rules/no-raw-egui-color.yml)):
  bans `egui::Color32::from_rgb`/`from_rgba_unmultiplied`/`from_hex`/`from_gray` calls (qualified or
  bare, via `use`) and any bare `Color32::<UPPERCASE_CONST>` access (`RED`, `WHITE`, …), matched
  with a `scoped_identifier` whose `path` ends in `Color32` and whose `name` is all-caps — so it
  catches constants without needing to enumerate egui's constant list.
- **`no-raw-egui-style-literals`**
  ([`lint/ast-grep/rules/no-raw-egui-style-literals.yml`](../../../lint/ast-grep/rules/no-raw-egui-style-literals.yml)):
  bans `egui::FontId::new/proportional/monospace` calls whose size argument is a numeric literal
  (constrained via ast-grep `constraints`, not a blanket ban on the call), and any `field_initializer`
  with a direct numeric-literal value inside an `egui::Spacing { .. }` struct literal — so
  `item_spacing: egui::vec2(sp, sp)` (a token-derived value) stays legal while `indent: 18.0` is
  flagged.

Both match [ticket 02](02-finalize-crate-architecture-and-enforcement-shape.md)'s Resolution
exactly: deliberately *not* a ban on every bare numeric literal in egui layout calls (e.g.
`ui.add_space(4.0)`), only on the specific color/font/spacing-literal surfaces that bypass the
theme.

Test fixtures in
[`lint/ast-grep/tests/no-raw-egui-color-test.yml`](../../../lint/ast-grep/tests/no-raw-egui-color-test.yml)
and
[`lint/ast-grep/tests/no-raw-egui-style-literals-test.yml`](../../../lint/ast-grep/tests/no-raw-egui-style-literals-test.yml)
cover each banned form plus valid uses of the `design-system` adapter (`theme.color32`/`font_id`/
`points`). `ast-grep test --skip-snapshot-tests` passes (5/5, including the two pre-existing rules).

Wiring needed no new plumbing: `sgconfig.yml`'s `ruleDirs`/`testConfigs` already point at
`lint/ast-grep/rules`/`tests`, and `scripts/check-repo.sh` (run by `just check-repo`, part of
`just check-all`/CI's repo-wide gate) already runs `ast-grep test` and `ast-grep scan --error` over
every rule there — so both new rules are live as soon as they exist. Documented both in
`docs/workflows/quality.md`'s "Current rules" list.

**Known consequence, by design (per ticket 02):** `ast-grep scan`/`just check-repo` now fails on
`life-dashboard`'s 3 existing `egui::Color32::RED` call sites
([`app.rs:163`](../../../apps/life-dashboard/src/app.rs:163),
[`dashboard/mod.rs:67`](../../../apps/life-dashboard/src/dashboard/mod.rs:67),
[`settings/mod.rs:143`](../../../apps/life-dashboard/src/settings/mod.rs:143)) until
[ticket 6](06-migrate-life-dashboard.md) migrates them — verified this
is the *only* failure by running the rest of `scripts/check-repo.sh` (lints-in-sync, layering,
typos, taplo, shellcheck, actionlint, zizmor) with just the `ast-grep scan` step skipped: all pass
clean. `crates/design-system`'s own adapter (which legitimately constructs raw `Color32`/`FontId`/
`Spacing`) is confirmed exempt — the repo-wide scan reports nothing there.
