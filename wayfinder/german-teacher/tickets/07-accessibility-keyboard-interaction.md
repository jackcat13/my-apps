---
id: "07"
title: Decide accessibility / keyboard-only interaction for the GUI
type: grilling
status: open
assignee:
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
