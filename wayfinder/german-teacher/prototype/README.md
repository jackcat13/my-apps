# PROTOTYPE — throwaway, not a real app

Built to resolve wayfinder ticket [Prototype level-picker + Drill screen UI/behavior](../tickets/05-level-picker-drill-ui-prototype.md).
Not registered in the root `AGENTS.md` registry, not part of any Cargo workspace, not meant to
be merged into `main` — kept on a throwaway branch per the `prototype` skill.

Mock in-memory vocabulary, no persistence, no real data source. All mechanics (types, answer
judging, weighted selection) are exactly what ticket [Spec Drill/Answer/Prompt mechanics](../tickets/04-drill-answer-mechanics-spec.md)
settled — this prototype only explores how the level-picker and Drill screens look and behave.

## Run

```
cargo run
```

## What it shows

Three structurally different variants of the same two screens (level picker, Drill), switchable
live with the ◀ ▶ buttons in the bottom bar or the left/right arrow keys (when no text field has
focus):

- **A — List & Inline**: level picker is a vertical list of buttons; Drill screen keeps
  everything in one column — prompt, answer field, Submit/Next button, Outcome text inline below.
  Stop is an ordinary button next to the level label.
- **B — Grid & Card**: level picker is a 2×3 grid of large tiles; Drill screen centers a card
  that changes background color on the Outcome (soft green/red) and holds the input inside it;
  Stop is a small button top-left, Next is a separate wide primary button that only appears once
  there's an Outcome.
- **C — Minimal Focus**: level picker is a single-row segmented control + explicit Start button;
  Drill screen is stripped to the prompt and the input only — on Outcome, the input area is
  replaced in place by the result and a "Next ▸" text link; Stop is a de-emphasized "✕" in the
  corner.

Try the EnToDe direction on a noun (e.g. "cat" → expects "die Katze") to see the mandatory
article-validation rule from ticket 04 in action.
