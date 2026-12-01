---
id: "05"
title: Prototype level-picker + Drill screen UI/behavior
type: prototype
status: closed
assignee: jackcat13
blocked_by: []
---

## Question

How should the two screens in scope for this map look and behave: the level picker (choosing
A1–C2) and the Drill screen (showing a `Prompt`, taking an `Answer`, showing the `Outcome`, a
visible way to stop the endless loop)? Build a cheap, rough, concrete artifact (an outline,
rough UI sketch, or stub `egui` code) to react to, following `docs/stacks/gui.md` conventions,
and link it as an asset from this ticket once resolved.

## Resolution

Built a runnable, throwaway `eframe`/`egui` prototype (asset: [`prototype/`](prototype/), run
with `cargo run --manifest-path wayfinder/german-teacher/prototype/Cargo.toml`) with three
structurally different variants of both screens, switchable live. The user picked **Variant B —
Grid & Card**:

- **Level picker**: a 2×3 grid of large tappable tiles, one per CEFR level (A1–C2), each showing
  the level code and a short blurb (e.g. "A1 — Beginner").
- **Drill screen**: the `Prompt` and `Answer` input live inside a centered card. On submitting,
  the card's background tints green (correct) or red (incorrect) and shows the `Outcome`
  (correct/incorrect + full accepted-answer list, including the article where it applies, per
  ticket 04). A separate, wide "Next ▸" button appears below the card only once an `Outcome` is
  showing — this is the explicit "Next" action ticket 04 requires. "Stop" is a small button
  pinned top-left, always visible, independent of the card/Next affordance.

All mechanics (types, weighted `Prompt` selection, answer judging incl. mandatory noun-article
validation, `Outcome` shape) are exactly ticket 04's settled spec — this ticket only answers
look/behavior, not mechanics. The prototype itself stays throwaway (not registered in the root
`AGENTS.md`, not part of any Cargo workspace); the validated decision is this card-based,
tinted-outcome, separate-Next-button shape, to be rebuilt for real inside `apps/german-teacher`
once that app is bootstrapped at implementation handoff.
