---
id: "07"
title: Decide accessibility / keyboard-only interaction for the GUI
type: grilling
status: closed
assignee: jackcat13
blocked_by: []
---

## Question

Given the settled app shell (level picker → Drill screen, ticket 04) and the chosen Drill
screen shape (Grid & Card, ticket 05), decide how far keyboard-only interaction is supported for
this map: can the level picker and the Drill screen (answer input, Submit/Next, Stop) be
operated without a mouse? Does `egui`'s default focus/tab-order behavior suffice, or does this
map need explicit keybindings (e.g. Enter to submit/advance, a Stop shortcut, number keys for
levels)? Decide the scope — full keyboard operability, a minimal subset, or deferred entirely to
a future map — precise enough to hand to an implementation session.

## Resolution

**Scope.** Keyboard-*operability* only: every action on both screens must be reachable and
usable without a mouse. Full screen-reader/ARIA-level accessibility is explicitly **out of
scope** for this map — `egui`'s screen-reader support is minimal and would be a materially
bigger effort than this map's destination covers.

**Baseline.** Keyboard operability rests entirely on `egui`'s built-in Tab-order focus
traversal plus its default behavior of activating the focused widget on Enter/Space — for the
level picker's tiles, the Drill screen's "Submit"/"Next ▸" button, and the "Stop" button alike.
No custom focus-management or hand-rolled shortcut system.

**One addition on top of the baseline.** On the Drill screen, pressing Enter while the answer
input is focused is dual-purpose: it submits the `Answer` if no `Outcome` is showing yet, or
advances to the next `Prompt` (equivalent to clicking "Next ▸") if an `Outcome` is already
showing. This lets the common case — answer, see the result, move on — happen without ever
tabbing away from the input.

**No further shortcuts.** No dedicated hotkey for "Stop" (reached by ordinary Tab-order only, to
avoid accidentally ending the drill) and no dedicated number-key shortcuts for the level tiles
(picking a level is a one-time action per session, not something repeated during drilling).
