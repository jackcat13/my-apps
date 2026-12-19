---
name: sprite-prompt
description: Draft a Nano Banana Pro prompt for a new End of Times illustration (menu or splash background, concept reference), kept consistent with the game's art direction and every previously generated image. Use when the user wants a generated illustration for apps/end-of-times to paste into the Gemini app. Not for in-game sprites, which the Blender art rig bakes.
---

Output here is a prompt to paste into Nano Banana Pro in the Gemini app, by hand — see
`apps/end-of-times/AGENTS.md`'s "Illustrations (Nano Banana Pro)" section for that process. This
skill never calls any image API itself.

**In-game sprites do not come from this skill.** The ground, buildings and units drawn in the
game world are modelled, rigged and rendered in Blender by `apps/end-of-times/tools/art-rig/`
(see `apps/end-of-times/docs/asset-pipeline.md`). If the user asks for a sprite the game will
draw, say so and point them there; only continue for an illustration (a menu or splash
background, a concept reference to model from).

**Consistency is the entire point of this skill.** A fresh wording for every asset is how a
game ends up with assets that don't look like they belong together. Before drafting anything:

1. Read `apps/end-of-times/docs/design.md`'s "Art direction" section and quote its key phrases
   (palette, silhouette treatment, rim-light, weathering, isometric camera) verbatim into the
   prompt — don't paraphrase them into new words each time. This includes its "Rendering
   context", "Ambiance", "Lighting treatment", and "Fidelity constraints" clauses, which every
   generated prompt opens and closes with (see "Compose" below). **Only quote the
   silhouette/rim-light phrase if the subject includes a monster/creature, only the weathering
   phrase if the subject includes architecture or ground tiles, and only the Lighting treatment
   clause if the subject includes a light source** (torch, campfire, Dark-essence glow) —
   asking for weathered architecture in a prompt whose subject has no building is exactly what
   invites the model to invent unrequested walls and rubble.
2. Read `apps/end-of-times/assets/images/generated/PROMPTS.md` (create it from the template
   below if it doesn't exist yet) and reuse its established standing clauses — the exact
   isolation/background wording, the exact style phrase — word-for-word. If this asset is a
   variant of something already logged (a recolor, a second monster of the same family, a
   second building tier), say so explicitly and prefer reusing/editing the prior approved
   image as a reference over describing it from scratch.

Then ask the user (one question at a time, keep it short): the asset's name and a one-line
description, and whether it's a sprite (needs a plain isolated background for manual
transparency) or a full background/scene (isometric camera, no isolation needed).

Compose the prompt in this order, then show it in a fenced block ready to paste:
1. The "Rendering context" clause from `apps/end-of-times/docs/design.md`'s "Art direction"
   section, verbatim — every prompt opens with it, so Nano Banana Pro always knows this is a
   flat, fixed-isometric-camera sprite/tile for a 2D pixel-art game engine, not a free-angle
   render.
2. The "Ambiance" clause from the same section, verbatim, right after it — so every asset,
   however small, is pulled toward the game's dark/survival-horror tone rather than drifting
   whimsical or cartoonish.
3. The "Lighting treatment" clause, verbatim, right after Ambiance, only if the subject
   includes a light source — it's what keeps a soft, smooth Gemini-default radial glow from
   replacing the hard, high-contrast, crushed-black look the game actually wants.
4. Subject + any strict color constraint, stated plainly, before any style tags (color
   instructions get overridden by style bias if they come later — see the color override note
   in `apps/end-of-times/AGENTS.md`'s git history if it resurfaces).
5. The palette phrase from `apps/end-of-times/docs/design.md` always; the silhouette/rim-light
   phrase only if the subject has a monster/creature; the weathering phrase only if the subject
   has architecture or ground tiles — never include a sub-clause for an element the subject
   doesn't actually contain.
6. For a sprite (not a full scene): the standing isolation clause, verbatim from the log —
   e.g. "one isolated object, nothing else in the scene, centered in frame with empty margin
   around it, small enough to fit fully in frame, not cropped, plain single flat-color
   background."
7. The "Fidelity constraints" clause from `apps/end-of-times/docs/design.md`, verbatim, last —
   it is what keeps the output from drifting into Gemini's generic painterly default, inventing
   props the subject never described, or defaulting to a generic tiled floor pattern.

End with a reminder to the user: paste this into the *same ongoing* Nano Banana Pro chat
thread used for every other asset in this game, not a new chat — that shared history is most
of what keeps the style consistent.

Once the user confirms they generated and approved an image from it, append an entry to
`apps/end-of-times/assets/images/generated/PROMPTS.md` (create the file with this header if
it's new):

```markdown
# Generated asset prompts

A log of the exact Nano Banana Pro prompts used for each approved asset, kept so later prompts
can reuse the same wording instead of drifting. Append one entry per *approved* asset via the
`sprite-prompt` / `sprite-animation-prompt` skills; don't log rejected attempts.

## <asset_name>

- Date: <YYYY-MM-DD>
- Output: `<filename>.png`
- Prompt: <the exact final prompt text>
```
