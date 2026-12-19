---
name: sprite-animation-prompt
description: Draft a Nano Banana Pro prompt for a walk/attack/idle pose-sequence concept sheet of an already-approved End of Times character, anchored to its reference image. Use only when the user wants a generated pose reference to paste into the Gemini app; in-game animation is baked by the Blender art rig in apps/end-of-times/tools/art-rig.
---

Output here is a prompt to paste into Nano Banana Pro in the Gemini app, by hand — see
`apps/end-of-times/AGENTS.md`'s "Illustrations (Nano Banana Pro)" section for that process. This
skill never calls any image API itself.

**In-game animation does not come from this skill.** Units are rigged and animated in Blender by
`apps/end-of-times/tools/art-rig/` (see `apps/end-of-times/docs/asset-pipeline.md`): 8 directions
and every clip from one model, which image generation cannot hold steady. If the user wants an
animation for the game, say so and point them there. Only continue for a pose reference to model
a clip from.

**The base character must already be approved and logged first** — animation frames only stay
consistent with the character if they're generated as edits of its own reference image, not
described from scratch. If the asset isn't yet in
`apps/end-of-times/assets/images/generated/PROMPTS.md`, send the user to the `sprite-prompt`
skill first.

1. Look up the base asset's entry in `apps/end-of-times/assets/images/generated/PROMPTS.md` and
   reuse its exact prompt wording (palette/silhouette phrases) rather than re-describing the
   character.
2. Ask the user: which approved asset to animate, which action (walk/attack/idle — default to
   walk), and how many poses. Recommend staying at 4 for a first attempt — more poses multiply
   the chance any one of them reads as static, and `apps/end-of-times/AGENTS.md` already notes
   this needs iteration even at low frame counts.

Compose the prompt, then show it in a fenced block ready to paste:
- Open with the "Rendering context" clause, then the "Ambiance" clause, from
  `apps/end-of-times/docs/design.md`'s "Art direction" section, verbatim and in that order —
  the same opener `sprite-prompt` uses, so every generated prompt (static or animated) states
  the same fixed-isometric, 2D-pixel-art-game-engine expectation and dark/survival-horror tone.
  Follow with the "Lighting treatment" clause, verbatim, only if the action/background
  described includes a light source (e.g. a glowing weapon, Dark-essence pulse).
- State explicitly that this must be generated as an edit *of the attached reference image of
  this character* (the user attaches the approved PNG in the Gemini app before sending the
  prompt) — "the exact same creature as the attached image: same colors, same silhouette,
  same proportions, do not redesign it."
- "N sequential side-view poses of a <action> cycle, arranged left-to-right in a single row,
  evenly spaced, each pose on a plain single flat-color background matching the others."
- Explicitly ask for a visibly different leg/limb position in each pose — call out that
  near-identical poses are the most common failure mode here (per
  `apps/end-of-times/AGENTS.md`'s "expect to iterate" note) and should be re-rolled, not
  accepted.
- Keep it to primary locomotion only on the first pass — no secondary motion (cloth, particles,
  glow pulsing) until the base cycle itself reads as real movement.
- Close with the "Fidelity constraints" clause from the same "Art direction" section, verbatim
  — it's what keeps each frame genuine pixel art and keeps the model from adding background
  props or detail the reference image and action description didn't call for.

Remind the user: same ongoing chat thread as the base sprite, and judge the result by eye
frame-by-frame before accepting — per-frame pixel quality is usually fine on the first try,
motion fluidity across frames is what needs re-rolling.

Once approved, append an entry to `PROMPTS.md` in the same format as `sprite-prompt`, noting the
pose count alongside the prompt text. No game code reads a generated sheet.
