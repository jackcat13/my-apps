# End of Times — Art pipeline

Every piece of in-game art (units, buildings, props, ground) is **modelled, rigged, animated and
rendered by code in Blender**, then drawn by Bevy as plain sprites. The code lives in
[`tools/art-rig/`](../tools/art-rig/README.md); one command rebuilds every sprite sheet:

```bash
blender -b --factory-startup -P apps/end-of-times/tools/art-rig/bake.py -- all
```

The main menu is drawn from the same sprites: `src/menu.rs` stages the Town center and idling
grunts as a live scene. Illustrations that are never drawn in the game world (none today) would
still come from image generation; see `AGENTS.md` → "Illustrations (Nano Banana Pro)".

This document records the conventions the rig and the game share and the reasons behind them.
Read it before changing either side: most of the numbers below are tied to a constant in the other
side and to a check that fails if they drift apart.

---

## 1. Why the art is built this way

The previous iteration (`render_sheet.py` and `pack_atlas.py`, removed) imported an externally
generated mesh for the monster (a TripoSR `.glb`) and box-and-prism procedural meshes for the
buildings. It rendered them at sprite size with several samples per pixel, then snapped each
pixel to the nearest palette colour. That gave three problems:

- blended edge colours that the snapping sent to the wrong ramp;
- meshes whose proportions and topology were hard to animate or tweak;
- sprites whose size, pivot and lighting had nothing to do with the game's coordinates.

The current rig fixes each at its root:

| Problem | Fix |
|---|---|
| Off-palette colours | Materials **choose** a palette colour per pixel and emit it exactly (§3.3). Nothing is ever quantised after the fact. |
| Soft, smeared pixels | Each frame is rendered 4× larger with no filtering, then every sprite pixel is chosen by **weighted vote** among its 16 samples (§3.4). |
| Models that are hard to change | Models are **built from numbers** in Python (swept tubes, flat-shaded solids) with bones and weights generated alongside. A proportion is one constant; the diff is reviewable. No paid service or manual modelling step. |
| Sprites unrelated to gameplay | One locked projection, shared with `src/iso.rs`. Sprites carry their own pivot, clip timings match gameplay constants, and **Rust tests tie the manifests to gameplay** (§6). |

Everything runs in Blender's bundled Python (numpy included). There is nothing to install
besides Blender itself.

---

## 2. What the game draws

| File (under `assets/images/`) | Size | What it is | Drawn by |
|---|---|---|---|
| `world/ground.png` | 1024×512 | Seamless ground tile (packed earth, stones, moss) | `world.rs::spawn_ground`, tiled |
| `world/town_center.png` | ~266×248 | The Town center (a village square: thatched hall, two open sheds, campfire) | `world.rs::dress_town_center` |
| `world/town_center_ground.png` | ~264×170 | The building's moon shadow and its fires' light pools on the ground | child of the building, just above the ground |
| `world/town_center_middle_age.png`, `_ground.png`, `.ron` | 266×336, 264×224 | The Middle age Town center: the same three outputs as above | `world.rs::dress_town_center` |
| `world/torch_flame.png` + `.atlas.ron` | 6 frames | Looping torch flame | one child per torch, three on the campfire |
| `world/town_center.ron` | — | Pivots of both building layers, flame positions | `art.rs` |
| `units/grunt.png` + `.atlas.ron` | 28 × 8 frames | The grunt: idle, walk, attack, death, in 8 directions | `world.rs::dress_monsters` |
| `units/brute.png`, `units/scavenger.png` + `.atlas.ron` | 8 directions | The brute and the Scavenger, with the grunt's four clips | `world.rs::dress_monsters` |
| `units/villager.png` + `.atlas.ron` | 8 directions | The villager: idle, walk, work (pick swing), farm (hoe), carry (sack), death, in 8 directions | `world.rs::dress_units` |
| `units/fighter.png` + `.atlas.ron` | 8 directions | The fighter, with spear and round shield | `world.rs::dress_units` |
| `world/trees.png` + `.atlas.ron` | 4 stills | Two oaks, a pine and a dead snag | `world.rs::dress_resource_nodes` |
| `world/ores.png` + `.atlas.ron` | 5 stills | One rock heap per ore: stone, coal, copper, iron, gold (clip = `ResourceKind` name, lower case) | `world.rs::dress_resource_nodes` |
| `world/farm.png` + `.atlas.ron` | 2 stills | A farm's staked-out `site`, then its planted `field` | `world.rs::dress_farms` |
| `world/camps.png` + `.atlas.ron` | 4 stills | The staked `site`, then the mining camp, food storage and lumberjack camp | `world.rs::dress_buildings` |
| `world/barracks.png` + `.atlas.ron` | 2 stills | Its `site`, then the barracks | `world.rs::dress_buildings` |
| `world/palisade.png` + `.atlas.ron` | 4 stills | One 1 m section: `site`, `along_x`, `along_y`, `corner` | `world.rs::dress_buildings` |
| `ui/cursor_{pointer,finger,sword}.png` | 32×32 | The mouse cursors, drawn pixel by pixel in `cursors.py`; the hotspots are in `src/cursor.rs` | `cursor.rs` |

Sizes marked ~ are cropped to the content at bake time; the manifest records the real size and
pivot, so nothing in the game hard-codes them.

`generated/dark_essence_node.png` and `generated/palisade_wall_segment.png` are older concept
images the game does not draw: the palisade it draws comes from the rig.

---

## 3. Locked conventions

### 3.1 Projection

The camera is orthographic with rotation **(60°, 0°, 45°)**: it looks 60° down from vertical
(30° elevation), along the ground's diagonal. Its axes in world space (`eot/scene.py`) are:

```text
right   = ( √½,   √½,   0  )
up      = (-½√½,  ½√½,  √¾ )
forward = (-√⅜,   √⅜,  -½  )
```

`PPM = 32` output pixels span one metre along `right`. A world point `(X, Y, Z)` therefore lands at

```text
screen x (right) = 32 · (X + Y) / √2
screen y (down)  = 16 · (X − Y) / √2  −  27.71 · Z
```

Naming the ground axes `u = (X + Y)/√2` (screen-right) and `v = (X − Y)/√2` (toward the camera)
gives the game's coordinates: **32 px per metre across, 16 px per metre deep, 32·sin 60° ≈ 27.71
px per metre up.** The ground grid comes out as a true 2:1 diamond.

`src/iso.rs` holds the same numbers (`PX_PER_M_ACROSS`, `PX_PER_M_DEEP`, `PX_PER_M_UP`).
Gameplay stores positions as `GroundPosition` in `(u, v)` metres, and `place_on_screen` turns them
into pixels. A model's own X/Y axes (the Town center's walls) run diagonally on screen, so a
square of half-size `h` around the building is the set `max(|X|, |Y|) = h`, which is
`iso::square_distance` in `(u, v)`.

**Draw order:** lower on screen is nearer the camera. `iso::depth` maps screen y to z, so sprites
y-sort without any sorting pass.

### 3.2 Directions and facing

Sheets have one row per direction, always in the order **e, ne, n, nw, w, sw, s, se** (screen
angles 0°, 45°, …, 315°, counter-clockwise). `world.rs::direction_sector` uses the same order.

Models face **+X** in their rest pose. Equal angles on the ground do not stay equal on screen, so
the rig does not just turn the model by 45° per row: `scene.facing_yaw(row)` computes the ground
yaw that makes the model *look* along screen angle `45° · row`. In the game, a grunt's row comes
from the screen direction toward the building (`world.rs::facing_row`).

### 3.3 Palette and light channels

The palette is locked in `tools/art-rig/palette.hex` (28 colours; `palette.gpl` is the same list
for Aseprite/GIMP). `eot/palette.py` gives each colour a name (`void`, `purple0`…`purple6`,
`earth0`…`earth5`, `moss0`…`moss2`, `ember0`…`ember5`, `essence0`…`essence3`). Asset code refers to
names only, so changing a shade happens in one place. Changing the palette means re-baking
everything.

The art direction (`docs/design.md`) wants a cool purple-blue world, warm orange only from fire,
and near-black monsters picked out by a rim. To decide shading per pixel instead of leaving it to
light falloff, **lights never carry colour into the image**:

- Every light shines pure **red** (fire), **green** (rim) or **blue** (moon key).
- A material samples a white diffuse BSDF through *Shader to RGB* and splits the result into those
  three numbers, cast shadows included.
- `toon.Toon` then chooses a palette colour from them with constant ramps and hard steps (for
  example, "moon above 0.45 → `purple2`, rim edge → `purple5`, fire above 0.35 → `ember2`").
- It emits that colour at strength 1.

With the *Standard* view transform an emitted `palette.linear(c)` renders as exactly `c`.

The moon sits in front of the scene and to the left (`scene.MOON_AZIMUTH = −72.5°`, elevation
50°). It lights the −Y face fully and the +X face at a grazing angle, so the two visible faces
always read as different tones. Unit materials ignore the red channel, so a unit bake reuses it for
a steeper "contact shadow" sun that casts the short shadow under its feet (`scene.moonlight`).

### 3.4 From render to pixels

Each frame goes through `eot/render.py`:

1. **Render** at 4× (`SUPERSAMPLE`) with one sample, no filter and transparent film. Every render
   pixel is a palette colour or a marker colour.
2. **Classify** each pixel to a palette index, *transparent*, or one of two markers emitted by a
   shadow catcher on the ground: *lit ground* or *shadow*. An off-palette colour prints a
   warning: it means some material blended instead of choosing.
3. **Downsample** each 4×4 block by weighted vote. A block becomes opaque when enough of it is
   model (`Vote.coverage`). Its colour is the most-voted palette index, with extra weight for
   small emissive details (eyes, rims) so a 1 px glint survives. A block that is mostly ground and
   mostly in shadow becomes the **contact shadow**.
4. **Outline**: 1 px of `void` around units (optional per sheet).
5. **To RGBA**: palette colours are opaque, and the shadow becomes translucent `void` (alpha 150).

The result is pixel art with no colour that is not in the palette, and a contact shadow that
grounds every unit.

### 3.5 Rigs and clips

`eot/rig.py` builds armatures from a list of bone specs. Bones are rolled so that local X is the
model's right, so a positive X rotation lifts a limb forward on either side. `eot/mesh.py` builds
`Body` meshes from swept tubes whose vertices carry their bone weights from the start, so there is
no automatic weighting step.

A clip is a Python function from frame index to pose. `rig.bake_clip` writes **one key per sprite
frame** into its own Action, sprite frame `i` on scene frame `i`, so the pose Blender shows at each
whole frame of `.cache/<asset>.blend` is exactly what the sheet holds. Clips play **in place**: the
game moves the sprite, so the walk cycle's stride and the game's walk speed must agree (§5.1).

Before rendering, `sheet.check_ground` poses every frame of every clip and **refuses the bake** if
any vertex dips more than 1 cm below the ground: the shadow catcher would hide it, and the sprite
would silently lose a hand or a jaw.

### 3.6 Sheet layout and manifests

`sheet.bake` renders every clip in every direction into a fixed canvas, crops all frames to their
**union** bounding box (so every frame shares one pivot), and writes:

- `<name>.png`: one row per direction, clips side by side. Atlas index =
  `row · columns + clip.start + frame`.
- `<name>.atlas.ron`, read by `art.rs`:

```ron
(
    frame_width: 84, frame_height: 72,
    origin: (42, 54),          // pixel under the model's origin (its feet), from the frame's top-left
    directions: 8,
    clips: [
        (name: "idle",   start: 0,  frames: 6, fps: 8.0,  looping: true),
        (name: "walk",   start: 6,  frames: 8, fps: 10.0, looping: true),
        (name: "attack", start: 14, frames: 6, fps: 12.0, looping: false),
        (name: "death",  start: 20, frames: 8, fps: 10.0, looping: false),
    ],
)
```

The game turns `origin` into a Bevy `Anchor`, so a sprite's `Transform` is the point on the ground
where the model stands. No per-asset offsets live in Rust.

---

## 4. The assets

### 4.1 Grunt (`eot/assets/grunt.py`)

A hunched, digitigrade predator about 1.35 m tall: a long skull swept back into a crest, a ridge
of dorsal spines, long clawed arms and a heavy tail, with two `essence` eyes as the only bright
pixels. The body is `void`/`void2` shaded by moon and rim, per the art direction ("near-black
monsters with a rim").

- Legs use two-bone IK toward foot tracks (`foot_track`), so the feet plant during the stance
  phase. `STANCE` (share of the cycle a foot is planted) and `STRIDE` (half the step length) set
  the walk.
- `attack` is a lunge-and-swipe. `death` collapses onto its side, and an effect dims the eyes on
  the last frames.
- A whole bake renders 8 directions × 28 frames at 176×120 (×4 supersampled).

### 4.2 Town center (`eot/assets/town_center.py`)

A primitive settlement's heart, kept early-age on purpose (`docs/design.md`, "Ages"): a village
square of trodden earth, open toward the camera. A hall of purple daub under a hipped thatch roof
fills the back corner (−X, +Y), with a doorway in each wall on the square. An open thatched shed
runs out from it down each side: food (sacks, baskets) along −X, cut logs along +Y. On the square
stand a campfire with log seats, two torch posts and a totem flying the village's red ochre banner.
A flame is always drawn over the building, so keep torches where nothing in front should hide
them, and clear of the roofs behind. All of it stands on a low platform edged with fieldstone:
`FOOTPRINT_HALF = 2.9` m is its half-width; `run.rs` `BUILDING_FOOTPRINT_HALF_M` must match it, since grunts stop at that
square. Keep it under `ground.BUILDING_CLEARANCE` (3.0 m), or stones and grass baked into the
ground tile poke out from under it.

The fires stand on the model itself, so its materials take far more light per warm band than the
ground does (`WALL_FIRE_SCALE`, `DAUB_FIRE_SCALE`, `YARD_FIRE_SCALE`). Lower them and the yard
burns solid orange.

It bakes three outputs, all centred on the footprint's centre:

1. **The building alone** (`town_center.png`), drawn at the building's depth so units y-sort
   against it.
2. **Its ground layer** (`town_center_ground.png`): the moon shadow and the warm light pools the
   fires throw on the ground. It is rendered as the **difference** between the ground
   with and without the building, on the ground tile's own pixel grid. Only the pixels the
   building changes are kept, so the layer lines up with the tile exactly. The game draws it just
   above the ground and under every unit.
3. **The torch flame** (`torch_flame.png`), a 6-frame loop. `town_center.ron` gives the flame
   positions in pixels from the building's centre. The game places a flame at each, out of
   phase with one another.

Lighting is baked: the warm pools are part of the ground layer, not dynamic lights.

### 4.3 Villager (`eot/assets/villager.py`)

A hooded worker about 1.7 m tall in a purple mantle over a light earth tunic (`earth3`–`earth5`)
and dark purple legs, built on a plain humanoid rig (hips, two spine bones, neck, head, legs, arms). A pick is rigid to the right hand,
and a sack on the chest is shown only in `carry` (the pick is hidden there), both switched by the
clip's `effects`.

- `walk` and `carry` share one 0.8 s stride cycle at 1.5 m/s, 8 frames at 10 fps.
- `work` is a one-handed overhead pick strike, 6 frames at 9 fps, played for building and every
  kind of gathering but farming.
- `farm` is a two-handed hoe stroke, 8 fps, played while the villager stands on a farm's plot. The pick
  is hidden and the hoe shown.
- Its colours are chosen against the ground (§4.7): the tunic and face are lighter than any
  ground plate and the legs are cool, so no large part of the body shares a ground colour.

### 4.4 Props: trees, ores, farm (`eot/props.py`)

Things that never move or turn share one baker, `props.bake`: each variant is a one-frame,
one-direction clip of a one-bone rig, and the clip's `effects` shows only that variant's objects.
`trees.py`, `ores.py` and `farm.py` only model the variants. The farm is a 3×3 m square
(`HALF = 1.5`) laid along the model axes, the same square a 3×3 nav-cell footprint covers.

### 4.5 Fighter, brute and Scavenger

The brute and the Scavenger share a skeleton and gait, `eot/biped.py`, and the fighter borrows parts of it. The **fighter** (`fighter.py`) is a villager's build
with a spear and round shield, and shares the villager's walk pace. The **brute** (`brute.py`) is
broad and hunched, about 2 m tall with heavy arms, and walks slowly (0.8 m/s, 1.28 s cycle). The
**Scavenger** (`scavenger.py`) is a hulking vulture, about 7 m tall, with bones and skulls hanging
from its back. It is modelled as a 2.9 m creature and enlarged by `SCALE`, so its walk is slow and
long (2.4 s cycle) at the grunt's pace. Every boss is this massive (`design.md`): give a new one a
`SCALE` of its own rather than enlarging its sprite in the game. Both monsters keep the grunt's rule: near-black, picked out by a rim, eyes the only
bright pixels.

### 4.6 Middle age Town center, camps, barracks and palisade

`town_center_middle_age.py` keeps the first Town center's footprint, layout and fires, with
timber-framed walls, a stone base, a shingle roof and a small watchtower, and bakes the same
building, ground-layer and pivot outputs. `camps.py` (2 m square), `barracks.py` (3 m square) and
`palisade.py` (one 1 m section) are still props built from the first Town center's materials, each
with a staked `site` shown until it is built. A palisade section must line up with its neighbours on
the cell grid; a `world.rs` test checks that.

### 4.7 Ground (`eot/assets/ground.py`)

A 1024×512 px tile, i.e. 32 m across: packed earth, scattered flat stones, moss and grit, lit by
the moon only (the building's light pools live in its own ground layer).

A tile that repeats on screen must repeat on the ground along the screen's axes, which are the
ground's diagonals. So the tile is periodic on a **lattice turned 45°**: every texture samples 4D
noise on a torus (`Toon.periodic`), and every scattered prop is placed together with its copies on
the neighbouring lattice cells. A tile corner sits at the world origin, the same grid the building
ground layer uses. Props stay `BUILDING_CLEARANCE` metres away from the footprint.

**Its values leave room for the units.** The ground is the backdrop every unit is read against,
so it keeps to a narrow mid-dark band: plates `earth0`–`earth3` (stones `purple0`–`purple4`), and
no `void` in its cracks, since `void` is the grunts' bodies and every unit's outline. The grunts
then read as near-black silhouettes on it, and the villagers as the lightest figures on it. Any
change to these ramps must keep that order (grunt < ground < villager tunic). Re-bake
`town_center` after `ground`: its ground layer is rendered from the same materials.

The game draws the tile with `SpriteImageMode::Tiled` across `world.rs::ground_layout()`, which
covers the camera's view in whole tiles round a tile corner, so the tiles stay on that lattice as
the view moves. Bevy cuts a tiled sprite into one quad per tile on the CPU (a few dozen here)
whenever its size changes.

---

## 5. How the art is tied to gameplay

### 5.1 Numbers that must agree

| Rig | Game | Why |
|---|---|---|
| `PPM = 32`, camera (60°, 0°, 45°) | `iso::PX_PER_M_*` | Sprites stand where gameplay thinks they are. |
| `grunt.STANCE`, `STRIDE`, walk clip 8 frames at 10 fps | `balance::GRUNT_WALK_SPEED_M = 2·STRIDE / (STANCE · 0.8 s)` | Feet do not slide on the ground. |
| attack clip 6 frames at 12 fps | `run::ENEMY_STRIKE_TIME = 500 ms` | The blow lands at the end of the swing. |
| death clip 8 frames at 10 fps | `run::FALLEN_LIFETIME`, `world::FALLEN_FADE` | The body has fallen before it fades out. |
| `town_center.FOOTPRINT_HALF = 2.9` | `run::BUILDING_FOOTPRINT_HALF_M` | Grunts strike at the platform's edge, not in mid-air or inside the wall. |
| `villager.SPEED = 1.5`, `CYCLE = 0.8`, walk clip 8 frames at 10 fps | `economy::VILLAGER_WALK_SPEED_M = 1.5` | Feet do not slide on the ground. |
| `brute.SPEED = 0.8`, `scavenger.SPEED` (the grunt's) | `speed` in `balance::BRUTE`, `SCAVENGER` | Feet do not slide on the ground. |
| `camps.HALF = 1.0`, `barracks.HALF = 1.5`, `palisade.HALF = 0.5` | `cells` in `balance::CAMP` (2), `BARRACKS` (3), `PALISADE` (1) | A building covers exactly the cells it blocks. |
| `farm.HALF = 1.5` | `economy::FARM_CELLS = 3`, `control::FARM_SILHOUETTE` | The field covers the cells it takes up (walked over, never built over), and clicks land on the plot drawn. |
| trees and ores fit in one 1 m cell at their base | `economy::deposit` (`Footprint::cell`) | Villagers stop beside the trunk or heap, not inside it. |
| ground tile 1024×512 | `world::GROUND_TILE_PX` | Tiling and the building ground layer stay aligned. |

### 5.2 What the game does with the art

- `art.rs` parses the manifests, which are embedded with `include_str!`, and builds one
  `TextureAtlasLayout` per sheet at startup. A malformed manifest or a missing clip is an error,
  not a panic.
- `dress_town_center`, `dress_monsters`, `dress_units`, `dress_resource_nodes`, `dress_farms` and
  `dress_buildings` add sprites to entities the gameplay modules spawn. Gameplay entities carry no
  art; tests run gameplay without any image.
- `pick_monster_clips` and `pick_unit_clips` choose the clip from gameplay state, and `play_deaths`
  the death clip of whatever is slain. `turn_figures` picks the row. `advance_clips` steps every
  `ClipPlayer`: looping clips wrap, one-shot clips hold their last frame. A faster walk (the speed
  skill) plays its clip faster, so feet still don't slide.
- `show_farm_progress` and `show_buildings` swap a site for the finished thing once built.
- A tree's variant comes from its cell (`tree_pick`), so a forest looks the same every time.
- `fade_fallen` fades the dead over its last 1.5 s.
- `xray.rs` shows a unit through whatever is drawn in front of it. Each unit and monster gets a
  child silhouette: its own sheet, built on the CPU once loaded, with the solid pixels on a
  checkerboard turned white and everything else (the alpha-150 shadow included) cleared, tinted
  `ember4` for units and `essence3` for monsters. It shows while at least 40% of the unit's
  solid pixels are covered by solid pixels of the Town center, a building, a tree or an ore heap drawn in
  front of it. The dither keeps every drawn pixel on the palette. This relies on §3.4's alpha
  convention: solid pixels at 255, shadow at 150.

---

## 6. Checks

Run automatically by the bake (each one stops the bake on failure):

| Check | Where | Catches |
|---|---|---|
| Ground penetration | `sheet.check_ground` | A pose that pushes a limb through the ground. |
| Tile seam | `ground.py` | A prop or texture that does not wrap (at most 8 mismatched pixels across the wrap). |
| Ground layer alignment | `town_center._tile_check` | The building's ground drifting off the tile's pixel grid (at most 0.1% of pixels differ). |
| Off-palette colour | `render.classify` (warning) | A material that blends instead of choosing. |
| Palette names | `palette.py` import | A named colour that is not in `palette.hex`. |

Run by `just check apps/end-of-times` (tests in `src/world.rs` and `src/art.rs`):

- every manifest parses and holds the clips the game plays;
- each PNG's real size matches its manifest;
- the attack clip lasts exactly `ENEMY_STRIKE_TIME`, and death + fade fit in `FALLEN_LIFETIME`;
- every unit's and monster's walk clip lasts the cycle its speed was baked for (within the 1% the
  manifests' rounded frame rates cost);
- palisade sections line up with their neighbours;
- every ore kind has a heap and every tree variant a frame;
- the ground covers the camera's pan range in a whole, even number of tiles;
- pivots become the right `Anchor`s, and directions map to the right rows;
- `src/iso.rs` projects ground points where the bake does.

**Look at the result too.** Each bake writes an enlarged contact sheet on a ground-coloured
background to `tools/art-rig/.cache/preview/<asset>.png`. Open it before committing. Agents must
not run the game, so in-game confirmation comes from the user (see `AGENTS.md`).

---

## 7. Recipes

**Re-bake after a change** (from the repo root; `all` or one asset name):

```bash
blender -b --factory-startup -P apps/end-of-times/tools/art-rig/bake.py -- grunt --save-blend
```

`--save-blend` also saves `tools/art-rig/.cache/grunt.blend` (git-ignored) with the rig and one
Action per clip, for scrubbing in the Blender UI. Edit the Python, not the `.blend`: the next bake
rebuilds it from code.

**Change a colour:** edit `palette.hex` (and `palette.gpl`), update the name in `eot/palette.py`
if needed, then bake `all`.

**Add or retime a clip:**

1. Add a `Clip` in the asset's `clips()`.
2. Bake.
3. Read it in `art.rs`, and choose it in a `pick_*` system of `world.rs`.
4. If its length matters to gameplay, add a test next to `a_strike_lands_as_the_attack_clip_ends`.

**Add a unit:**

1. Copy `grunt.py`'s shape: `BONES`, `model()`, `materials()`, `clips()`, a `SheetSpec` and
   `bake()`.
2. Add the module to `ASSETS` in `bake.py`.
3. Bake.
4. Load its manifest in `art.rs` and dress it in `world.rs` on `Added<YourMarker>`.

**Add a still prop:** write a module that models its variants and hands them to `props.bake`
(see `trees.py`). **Add a building:** follow `town_center.py`. If it lights or shades the ground, bake a
ground layer the same way so it lines up with the tile. Add its footprint to `balance.rs`,
matching the rig.

---

## 8. Known limits and next steps

- **Baked light only.** Torch and campfire light is painted into the building's ground layer.
  Grunts walking into a light pool stay moonlit. Dynamic lights would need a normal-map pass per
  sheet and a custom `Material2d`; the light-channel split (§3.3) is the natural place to emit one.
- **One grunt size.** Earlier sprites varied enemy size by scaling, which breaks the pixel grid.
  Size variants should be baked as separate sheets (different proportions, same rig) rather than
  scaled in game.
- **No idle use yet.** The `idle` clip is baked, but grunts never stand still in the current
  gameplay.
