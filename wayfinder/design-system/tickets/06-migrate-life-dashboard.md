---
id: "06"
title: Migrate life-dashboard to the design-system crate
type: task
status: open
assignee:
blocked_by: ["03", "04"]
---

## Question

Migrate `apps/life-dashboard` to depend on `crates/design-system` and replace its raw egui
styling calls with calls through the adapter, so it fully realizes the settled `Theme`. Resolve
when the app builds, looks right (run it locally), and ticket 04's lint passes clean against it
— no raw styling calls left. Note any `life-dashboard` UI specifics that don't map cleanly onto
the settled vocabulary (see the map's "Not yet specified") as they're found.
