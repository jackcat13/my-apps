# New game app — design baseline

A 2D isometric, pixel-art base-building survival game, built around an incremental hook: each
**run** is a session of surviving escalating waves of monsters by gathering resources and
building up a base in an Age of Empires 2-style economy, while a persistent meta-currency
("Dark essence") carried between runs makes every subsequent run start stronger. The world is
original, dark, and human-vs-horde in tone — inspired by (not copied from) isometric pixel-art
references the user supplied (an 8-bit isometric dungeon scene and *Inmost*'s pixel art). It is
the repo's first app of kind `game`; the engine decision made here (Bevy) is intended to seed
`docs/stack.md`'s "Game" row and a new `docs/stacks/game.md`.

A layout/palette reference mockup went through three rounds at
[`design-visual.html`](design-visual.html): an isometric scene (town center, palisade
wall, converging monsters, a defender, Timber/Stone resource nodes) with a dark HUD showing the
Dark essence/Timber-Stone counters, town-center health, a wave counter with a boss-checkpoint
pip, a surge timer, and a build menu reflecting the MVP slice (one unlocked building, locked
tech-tree slots for the full RTS-lite economy still to come). Its composition, palette, and HUD
layout are good references; its sprite/creature art is placeholder-quality, hand-coded in
HTML/canvas rather than drawn by an artist, and does not represent the finished game's art
fidelity (see "Art direction" below and the Open threads note on art production).

### Art direction

The agreed look, to hand to whoever produces final art (an artist, or an AI-image/pixel-art
tool, later): isometric camera; a cool, desaturated purple-blue ambient palette broken only by
warm orange/pink torch and Dark-essence glow as the sole saturated accent; monsters as near-
black silhouettes (almost solid black fill — no visible mid-tone gray or internal color) with a
single thin rim-light edge and minimal internal detail, in the manner of *Inmost*; architecture
and ground tiles with real hand-painted weathering (cracks, moss, mortar lines, worn edges)
rather than flat fills, in the manner of the isometric-ruin reference the user supplied. These
two references remain the ground truth for style; style inspiration only, not content to copy.
`apps/end-of-times/assets/images/generated/main_menu_background.png` is the first approved Nano
Banana Pro output that actually hits this look (hard crushed-black lighting, near-solid-black
monster silhouettes, organic weathered ground, no invented clutter) — treat it as the primary
in-game reference for every asset generated after it, alongside the two references above.

The four clauses in bold below are standing prompt wording for `sprite-prompt`/
`sprite-animation-prompt` (`apps/end-of-times/.claude/skills/`) — read them as named, separable
pieces, not one quote to paste whole: a prompt never includes a sub-clause (silhouette/rim-light,
weathering) for an element its subject doesn't actually contain, since asking for weathered
architecture in a prompt with no building is exactly what invites the model to invent one. Two
rounds of Nano Banana Pro output for `main_menu_background` both drifted toward Gemini's generic
pixel-art default rather than this game's own look: round 1 added unrequested ruined walls/rubble
and used smooth painterly shading (addressed by the Fidelity constraints clause below); round 2
fixed both of those but still showed mid-gray, visibly detailed monsters instead of near-black
silhouettes, a soft smooth radial-vignette light falloff instead of *Inmost*'s hard, high-contrast
look, and a generic repeating diamond/checkerboard tile floor nothing in the prompt asked for
(addressed by the strengthened silhouette wording above and the Lighting treatment / Fidelity
constraints clauses below). Tighten these clauses further (here, so both skills pick it up) if
drift of this kind recurs.

**Rendering context** (state this first, verbatim, in every asset-generation prompt): this art is
for a 2D isometric pixel-art base-building survival game, rendered from a fixed isometric camera
inside a 2D game engine (Bevy) as **true pixel art** — hard-edged pixel blocks at a visibly low,
blocky resolution, flat limited-color regions, no anti-aliased or soft edges — not a 3D render,
not a top-down or side-view game, not a smooth painterly digital illustration, and not a photo
or painting meant to be viewed at an angle other than this fixed isometric one.

**Ambiance** (state this second, verbatim, in every asset-generation prompt, right after the
Rendering context clause): an original, dark, human-vs-horde world — humans surviving hordes of
monsters in a bleak, embattled setting, tense and survival-horror in mood rather than
whimsical, heroic, or cartoonish.

**Lighting treatment** (state this whenever the subject includes any light source — torch,
campfire, Dark-essence glow — right after the Ambiance clause): hard, high-contrast lighting
with crushed, true-black shadows, in the manner of *Inmost* — light pools tightly around its
source and drops off abruptly into darkness, not a smooth, wide, soft-edged radial gradient or
vignette; avoid generic even/ambient scene lighting.

**Fidelity constraints** (state this last, verbatim, in every asset-generation prompt, after the
subject and style phrases): generate only the elements explicitly named above — no additional
props, rubble, debris, extra walls, foliage, or background clutter invented to fill empty space;
an empty or plain area in the description should render empty or plain, not populated with
unstated detail. Ground/floor surfaces should read as organic and irregular (packed dirt, broken
stone, uneven ground) — not a uniform repeating diamond/checkerboard tile grid — unless the
subject explicitly calls for built, patterned flooring. Render as genuine pixel art (visible
pixel grid, flat color blocks, limited palette per object) — not Gemini's default
semi-realistic, softly-shaded, painterly game-art style, which reads as generic rather than
this game's own look.

## Terms

- **Run** — one in-game survival session, from start until the town center falls or the
  player stops; ends into whatever meta-progression carries forward.
  Avoid: "level", "game".
- **Wave** — a scripted, escalating group of enemies that attacks the base during a run.
  Avoid: "horde", "stage".
- **Town center** — the player's single core structure; a run ends the moment it is
  destroyed. Enemies default to pathing toward it and only attack whatever blocks their path.
  Avoid: "main building" (its earlier name), "town hall", "keep", "base".
- **Dark essence** — the resource harvested from fallen monsters; fuels upgrades and the tech
  tree. Paired with Timber/Stone, gathered materials used for building.
  Avoid: "Ichor", "mana".

## Why

The user wants a game whose core loop combines three things they named explicitly: a 2D
isometric view, an Age-of-Empires-2-like base-building economy, and an incremental/run-based
structure where surviving waves of enemies is the moment-to-moment challenge. The world should
be original (not a copy of the reference images given, which were style inspiration only): a
dark setting where humans try to survive hordes of monsters. This is also the first `game`-kind
app in the repo, so beyond the game's own design, this interview had to settle the technical
foundation (engine/stack) that the repo has left undecided until a first game existed.

## Locked decisions

### Which platforms must it run on?

**Decision: Any OS — macOS, Windows, and Linux — with a planned Steam distribution of the
finished game.** This is a custom answer, not one of the original lettered options, so no
ratings table applies to it as stated. The options as originally framed:

| Option | ux | correct | risk | cost |
|---|---|---|---|---|
| A. Native desktop only (macOS) | good | good | good | good |
| **B. Native + Web (WASM), matching the repo's other GUI apps** | good | good | mixed | mixed |
| C. Native + mobile (iOS/Android) from the start | mixed | poor | poor | poor |

The recommendation had been B, reusing the repo's proven `eframe`/`egui` native+WASM path.
The user's actual answer (all three native desktop OSes, with Steam in mind) rejects that in
favor of a native-only, multi-OS target with no WASM requirement — Steam distribution assumes
native builds. This has a direct consequence for the engine decision below: WASM support was
not a constraint on the choice of Bevy.

### What carries over between runs?

**Decision: C — Hybrid.** In-run resources (Timber/Stone, Dark essence spent during the run)
reset each run, but a separate meta-currency earned during the run persists and buys permanent
upgrades between runs (Risk of Rain / Vampire Survivors style).

| Option | ux | correct | risk | cost |
|---|---|---|---|---|
| A. Nothing persists; full reset each run | mixed | good | good | good |
| B. Everything persists as a pure idle/incremental layer | mixed | mixed | mixed | mixed |
| **C. Hybrid: run resources reset, meta-currency persists** | good | good | mixed | mixed |

C was the recommendation and the accepted answer. Its weakest axis is risk: balancing the
meta-currency curve so early runs don't feel pointless and late runs don't trivialize the
challenge is ongoing tuning work, not a one-time design decision.

### How much of Age of Empires 2's base-building to carry over?

**Decision: C — Full RTS-lite.** Multiple resource types, a tech tree, and direct unit control
during fights — close to Age of Empires 2 itself, not a trimmed-down slice.

| Option | ux | correct | risk | cost |
|---|---|---|---|---|
| A. Minimal: a few building types, no gathering | mixed | good | good | good |
| B. Moderate: one or two resources, build queue, small unit roster | good | good | mixed | mixed |
| **C. Full RTS-lite: multiple resources, tech tree, direct unit control** | good | mixed | poor | poor |

The user chose C explicitly, diverging from the recommended B. This is the single biggest
scope driver in the whole design: C's weakest axes are risk and cost — a tech tree and full
unit control are a large, genuinely hard-to-reverse-later commitment for a solo project, which
is why the MVP-slice decision below exists to manage that risk.

### What should the game run on, technically?

**Decision: A — Bevy.** A full Rust ECS game engine (sprite rendering, audio, input, asset
pipeline, tilemap/pathfinding plugin ecosystem such as `bevy_ecs_tilemap`), accepted as
recommended.

| Option | ux | correct | risk | cost |
|---|---|---|---|---|
| **A. Bevy** | good | good | mixed | mixed |
| B. macroquad (minimal 2D library) | mixed | mixed | mixed | good |
| C. Stay with `eframe`/`egui`, hand-drawn isometric grid | poor | poor | poor | good |

Bevy's ECS fits base-building plus wave-of-enemies naturally, and its plugin ecosystem covers
tilemaps, pathfinding, and audio that would otherwise be hand-rolled — important given the
Full-RTS-lite scope above and the Steam distribution goal. Its weakest axis is cost: longer
compile times and a much bigger dependency tree than the alternatives, and the repo has no CI
pattern yet for a Bevy-based app (to be written as `docs/stacks/game.md`).

### Is base-building continuous during combat, or are there distinct build/wave phases?

**Decision: C — Mixed ramp/dip.** Waves escalate gradually with no hard pause, but intensity
dips briefly after each wave clears, giving a breather without a true "safe" phase.

| Option | ux | correct | risk | cost |
|---|---|---|---|---|
| A. Fully continuous (true AoE2 style, no safe windows) | mixed | good | mixed | mixed |
| B. Phased: calm build phase, then a paused-economy wave phase | good | mixed | good | good |
| **C. Mixed: gradual ramp with brief dips after each wave** | good | good | mixed | mixed |

C was the recommendation and the accepted answer. It matches the escalating-difficulty feel the
user described for run length (short early, longer once meta-progression is invested) better
than a hard-phased rhythm would. Its weakest axis is risk: tuning the ramp-and-dip curve so
early runs feel fair and late runs stay tense is ongoing balance work.

### Does a run ever end in something other than the town center falling?

**Decision: C — Boss checkpoints.** Periodic boss waves bank extra meta-currency immediately,
even if the player dies shortly after.

| Option | ux | correct | risk | cost |
|---|---|---|---|---|
| **A. Endless survival only, score = time/waves survived** | mixed | good | good | good |
| B. Fixed objective: clearing N waves counts as "clearing" the run | good | mixed | mixed | mixed |
| C. Boss checkpoints bank currency immediately | good | mixed | mixed | poor |

The recommendation had been A (simplest, keeps scope smallest); the user chose C instead. This
means every run still ends in eventual defeat (per the town-center rule above), but boss
waves act as mid-run safety nets for the meta-currency payout — the highest-cost option of the
three, since it needs boss encounter design and a currency-banking mechanic beyond simple
end-of-run scoring.

### What's the smallest playable slice to build first?

**Decision: B — Core loop + meta-progression.** One resource, one building type, one enemy
type — but with the persistent meta-currency from the start, not deferred to a later milestone.

| Option | ux | correct | risk | cost |
|---|---|---|---|---|
| A. Bare core loop only, no meta-progression yet | mixed | good | mixed | good |
| **B. Core loop + meta-progression from the start** | good | good | good | mixed |
| C. Near-full vision as the first milestone (small tech tree, 2-3 enemy roles, one boss) | good | mixed | poor | poor |

B was the recommendation and the accepted answer: it tests the mechanic that actually
distinguishes this game — the cross-run incremental hook — rather than a generic tower-defense
loop, while keeping every other system (resources, buildings, enemies) at its smallest useful
size for a first playable build. Its weakest axis is cost: the meta-currency loop needs its own
save data and a small upgrade screen before anything is playable at all.

## Routine choices

- **Genre/concept (Q1):** 2D isometric, incremental, Age-of-Empires-2-inspired base-building
  survival game; each run is surviving waves of enemies while building up the base.
- **Visual style (Q3):** Pixel art.
- **World/theme (Q7):** An original dark world where humans survive hordes of monsters,
  stylistically inspired by (not copied from) an 8-bit isometric dungeon scene and *Inmost*'s
  pixel art, supplied by the user as references.
- **Enemy behavior (Q8):** Simple rule, not a scripted AI tree: by default, enemies path
  straight toward the town center; anything blocking that path gets attacked and destroyed
  first.
- **Run length / pacing (Q9):** Not a fixed duration. Early runs (before meta-progression is
  built up) are short — a few minutes — because the base and units aren't strong enough to
  survive longer. As the meta-progression tree fills in, runs get longer; player skill adds
  further time on top of that.
- **Resource identity (Q13):** Two resources: **Dark essence**, harvested from fallen monsters
  and used to fuel upgrades/the tech tree, and **Timber/Stone**, gathered materials used for
  building — deliberately tying combat (killing monsters) directly into the economy loop.
- **Gathering slice (later request):** the building materials became Food, Wood, Stone, Coal,
  Copper, Iron and Gold. A run starts with three villagers by the Town center and 200 food /
  150 wood. Villagers are controlled AoE2-style with the mouse, carry 10 at a time back to the
  Town center, and path round solid trees and ore heaps (A*); grunts ignored villagers until the
  skill tree (below), which also brought camps to unload at nearer the work.
  Trees and ores run out, and so do farms (60 wood, 300 food: later request below). The Town center trains villagers (50 food,
  20 s). The map is generated per run from a logged seed with Perlin noise.
- **Crowds (later request):** grunts no longer fall when they strike: they stand at the wall and
  hit it once a second for good. Units have round bodies and never stand in one another; walkers
  look a second ahead and turn aside from anyone in their way, and villagers sent together each
  take their own free cell round what they work. Farms are flat, so everyone walks over them;
  they only refuse another farm, a tree or the walls under them.

- **Farm work, cursors and settings (later request):** gathering wears a farm down. It holds 300
  food, its health falls as the food is taken, and the plot is gone with the last of it: build
  another. The villager stands on the plot and hoes it. The mouse cursor is a pointer, a finger
  over a unit, and a sword over a monster while one of the player's units is selected. `Esc`
  cancels, then deselects, then opens the settings, which list every control and pause the run.
  The camera also moves with WASD, or ZQSD on a French keyboard. Selecting villagers shows what
  they carry, and `I` selects the next villager with nothing to do.

- **First skill tree and ages (later request):** the tree goes up to Middle age, the second age.
  The design is `assets/skill_tree.json`, and its notes hold every number. In short: buying Middle
  age makes every later run start in it, with no way back to the first age. It brings a new Town
  center look, a sturdier Town center, palisade walls, the brute and the first boss, the
  Scavenger. Grunts gain health as a run goes on, so that upgraded villagers can't hold them off
  for ever, and in both ages they turn on a unit that attacks them instead of ignoring it. Each
  run's rates and prices were set from rough estimates, not from play, so expect to tune them:
  skills in `assets/skill_tree.json`, everything else in `src/balance.rs`.
- **What the skill tree's notes left open (settled before building it):**
  - *Camps* cost 100 wood each and stand on 2×2 m. One villager builds a camp in 20 s, a barracks
    in 40 s and a palisade section in 3 s; several share the work, as with farms. Villagers unload
    at the nearest finished building that takes what they carry, the Town center included.
  - *What monsters attack:* the Town center. They go for camps (150 health) and barracks (300) only
    when buildings and walls close off every way to it.
  - *Palisades:* the player's own units walk through them, monsters can't, so there is no gate.
    Monsters use a gap if it is under about 15 m of detour and break through otherwise, hitting
    walls as hard as they hit the Town center (grunt 10/s, brute 30/s, Scavenger 50/s).
  - *Brute:* 0.8 m/s, 6 damage/s to units, and it turns on attackers like a grunt.
  - *Scavenger:* appears at the edge of the map at 8:00 and walks at a grunt's pace, so it arrives
    about two minutes later. 50 damage/s to units and buildings alike.
  - *Health gain:* grunts only, 20% of their base health per minute of the run, fixed when a grunt
    appears.
  - *Fighting:* idle fighters attack any monster within 8 m; villagers fight only when ordered. A
    monster that is hit stays on its first attacker until that unit dies or gets more than 3 m
    away, then makes for the Town center again.
  - *Looks:* the Middle age Town center keeps its size and layout, with timber-framed walls, a stone
    base, a shingle roof and a small watchtower. The brute is broad and hunched, about 2 m tall; the
    Scavenger a hulking vulture, about 7 m, with bones and skulls hanging from its back. A fighter is a
    villager's build with a spear and round shield. Camps and barracks look the same in both ages.
- **Every boss is massive and announced**, the Scavenger and all that follow. A boss dwarfs every
  other unit and monster: about 7 m tall, over three times a brute, the tallest thing around it.
  While one is alive, a wide bar at the top centre of the screen shows its name and exact health,
  and a line under it announces the boss for the first five seconds. Its size is looks and body
  only; it changes none of its numbers.
- **Small choices made while building it:** in Middle age exactly every tenth monster is a brute. A
  barracks queues up to five fighters, like the Town center's villagers. A palisade is dragged out
  as an L. Nothing can be laid where a monster stands, and nothing is repaired, sold or refunded.
  Villagers who finish a camp go on to a building site within 12 m, or else gather what the camp
  takes. Slain villagers and fighters collapse and fade, as grunts do.

## Verified facts

- The repository has no Cargo workspace; this app will be a standalone Cargo project under
  `apps/<name>/` (`docs/workflows/new-app.md`).
- `docs/stack.md`'s "Game" row is currently "to decide with the first game" — this interview is
  that decision (Bevy), and it should be written up as `docs/stacks/game.md` following
  `docs/stacks/README.md`'s outline before or alongside scaffolding the app.
- The repo's two existing GUI apps (german-teacher, life-dashboard) both use `eframe`/`egui`
  with `crates/design-system`; that stack and crate do not apply to a Bevy-based game, so a
  new, separate styling/theme approach will be needed for this app.

## Risks

- **Scope risk:** Full RTS-lite (multiple resources, tech tree, direct unit control) plus boss
  checkpoints is a large design for a solo project. The MVP-slice decision (core loop + meta-
  progression only) is the explicit mitigation, but the tech tree, additional resources, and
  boss encounters are all still owed before the design is "complete" as specified here.
- **New CI/tooling surface:** this is the first Bevy app in the repo. Longer compile times,
  a larger dependency tree, and likely GPU/windowing requirements in CI are new territory; no
  `ci.env`/`ci.sh` pattern exists yet for a `game`-kind app.
- **Pacing/balance risk:** both the mixed ramp/dip wave pacing and the meta-currency payout
  curve (including boss-checkpoint payouts) need real playtesting to tune; neither is a
  one-time implementation task.

## Deferred

None — every question raised in this interview was answered.

## Open threads

- **After the first skill tree:** what stone and ores are spent on (left open on purpose, for
  later unlocks); what comes after Middle age; tuning the rough numbers from play.
- Resource-economy specifics beyond the two named resources (e.g. exact gather rates, tech
  tree contents, specific building/unit roster) were not explored in this interview and are
  left to the detailed design pass once the MVP slice (Q12) is underway.
- Final-fidelity art (actual sprites/tiles, not the placeholder mockup) is deferred to a later
  production pass. Three rounds of HTML/canvas-drawn mockups could not reach the quality of the
  reference images; the recommended path when that work starts is a real pixel-art tool (e.g.
  Aseprite, or its free fork LibreSprite) or an AI image generator, not more iteration on this
  kind of hand-coded canvas mockup.
