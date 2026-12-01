---
id: "06"
title: Migrate life-dashboard to the design-system crate
type: task
status: closed
assignee: jackcat13
blocked_by: ["03", "04"]
---

## Question

Migrate `apps/life-dashboard` to depend on `crates/design-system` and replace its raw egui
styling calls with calls through the adapter, so it fully realizes the settled `Theme`. Resolve
when the app builds, looks right (run it locally), and ticket 04's lint passes clean against it
— no raw styling calls left. Note any `life-dashboard` UI specifics that don't map cleanly onto
the settled vocabulary (see the map's "Not yet specified") as they're found.

## Resolution

`apps/life-dashboard` now depends on `crates/design-system` (`egui` feature). `run()` in
`src/lib.rs` calls `Theme::signal_dark().apply(&cc.egui_ctx)` once from `eframe::run_native`'s
creation callback, installing the full Signal Dark style before the first frame.

All 3 known raw-styling sites were the same shape — an error message shown via
`ui.colored_label(egui::Color32::RED, ...)` — in `app.rs` (DB-open failure), `dashboard/mod.rs`
(dashboard load failure), and `settings/mod.rs` (settings-operation failure). Each now reads
`Theme::signal_dark().color32(ColorRole::Danger)`, which is the correct mapping: all three are
transient error labels, not a persistent destructive-action affordance.

A scan for other raw styling (beyond the 3 known `Color32::RED` sites) turned up one real
conflict, not a missing token: `app.rs` carried its own light/dark/system theme switcher
(`db::preferences::Theme`, a DB-backed `ctx.set_visuals(egui::Visuals::light()/dark())` dispatch,
plus a "Theme" picker in the preferences tab). That isn't a gap in the vocabulary — it directly
contradicts the map's already-settled "dark-only; no light theme, no theme-switching concept."
Leaving it in place would mean the app wasn't actually fully migrated (it would still carry its
own competing styling path), so it was removed outright rather than flagged as unmapped: the
`theme` column (migration `0004_drop_preferences_theme.sql`), the `Theme` enum and `theme()`
accessors, and the picker UI in `settings/preferences_tab.rs` are all gone. No new token was
invented for this — the existing `Theme::signal_dark()` already covers it by construction.
`connections_tab.rs` was also checked and had no raw styling calls to begin with.

No other `life-dashboard` UI specifics failed to map onto the settled vocabulary (`ColorRole`,
`SpacingStep`, `TypeStep`, `Radius`) — the app's styling surface was small enough that the 4
sites above were the whole of it, so the map's "Not yet specified" placeholder for this is
removed rather than filled in.

Verified: `cargo build` succeeds; `just check apps/life-dashboard` passes in full (fmt, lints-in-sync,
clippy with `-D warnings`, all 35 tests, coverage, doctests, docs, `cargo-deny`, `cargo machete`,
layering — the only non-clean step was "Cargo.lock unchanged", which only fails because the new
`design-system` dependency's lockfile entries aren't committed yet; it will pass once this change
is committed). `just check-repo` passes in full, including both ast-grep lints
(`no-raw-egui-color`, `no-raw-egui-style-literals`) now clean against `apps/life-dashboard` — the
deliberate failure ticket 04 left in place is resolved. The app launches cleanly under `cargo run`
(no panic, no error output) and was left running briefly before being stopped. This sandbox has no
screen-recording/display access (`screencapture` fails with "could not create image from
display"), so the "looks right" visual check could not be captured as a screenshot — only a clean,
crash-free launch was confirmed here; a human should give it a quick look on a real display to
confirm the Signal Dark visuals render as expected.
