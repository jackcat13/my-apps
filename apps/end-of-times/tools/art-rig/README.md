# End of Times — art rig (`tools/art-rig/`)

Python that runs inside Blender to **model, rig, animate and render** every in-game sprite of
`apps/end-of-times`, headless and deterministically. The conventions it shares with the game
(projection, palette, sheet layout, manifests) and the reasons behind them are in
[`docs/asset-pipeline.md`](../../docs/asset-pipeline.md). Read that before changing a number here.

## Setup

```bash
brew install --cask blender
```

Last baked with Blender 5.3.1. The scripts use only Blender's bundled Python (`bpy`, `mathutils`,
`numpy`): no virtualenv, no `pip install`, no external model files.

## Baking

From the repo root:

```bash
blender -b --factory-startup -P apps/end-of-times/tools/art-rig/bake.py -- all
```

```bash
blender -b --factory-startup -P apps/end-of-times/tools/art-rig/bake.py -- grunt --save-blend
```

- The asset is `all` or one of `ground`, `town_center`, `town_center_middle_age`, `grunt`, `brute`,
  `scavenger`, `villager`, `fighter`, `trees`, `ores`, `farm`, `camps`, `barracks`, `palisade`,
  `cursors`. `all` bakes them in that order. Bake `ground` before either Town center: the building checks that its ground layer lines up
  with the baked tile, and skips the check (with a note) when the tile is missing.
- `--factory-startup` keeps the user's Blender preferences and add-ons out of the bake.
- `--save-blend` also saves the generated scene (meshes, armature, one Action per clip) to
  `.cache/<asset>.blend`, for scrubbing clips in the Blender UI. Never edit that file: the next
  bake rebuilds it from the Python.

Outputs (committed):

| Asset | Writes under `apps/end-of-times/assets/images/` |
|---|---|
| `ground` | `world/ground.png` |
| `town_center` | `world/town_center.png`, `world/town_center_ground.png`, `world/town_center.ron`, `world/torch_flame.png`, `world/torch_flame.atlas.ron` |
| `town_center_middle_age` | `world/town_center_middle_age.png`, `world/town_center_middle_age_ground.png`, `world/town_center_middle_age.ron` |
| `grunt`, `brute`, `scavenger`, `villager`, `fighter` | `units/<asset>.png`, `units/<asset>.atlas.ron` |
| `trees`, `ores`, `farm`, `camps`, `barracks`, `palisade` | `world/<asset>.png`, `world/<asset>.atlas.ron` |
| `cursors` | `ui/cursor_pointer.png`, `ui/cursor_finger.png`, `ui/cursor_sword.png` |

Each bake also writes an enlarged contact sheet to `.cache/preview/<asset>.png`. **Look at it
before committing.** `.cache/` is git-ignored.

A bake stops with an error when a check fails (a limb through the ground, a tile that does not
wrap, a ground layer off the tile's grid). After a bake, run `just check apps/end-of-times`: its
tests tie the manifests to gameplay timings and image sizes.

## Layout

```text
bake.py              entry point: parses arguments, runs eot.assets.<name>.bake()
palette.hex          the locked 28-colour palette (palette.gpl: the same, for Aseprite/GIMP)
eot/
  palette.py         palette names → colours; materials refer to names only
  scene.py           render settings, the locked iso camera, R/G/B light rig, projection helpers
  toon.py            palette-exact toon materials built from the light channels (Toon builder)
  mesh.py            Body: swept tubes with bone weights; Solid: flat-shaded hard-surface parts
  rig.py             armatures, poses, clips → Actions, two-bone IK, ground settling
  render.py          supersampled render → palette indices → voted sprite pixels, outline, PNG I/O
  sheet.py           SheetSpec, 8-direction sheet bake, ground-penetration check, manifests, previews
  biped.py           skeleton and gait shared by the brute and the Scavenger (the fighter borrows parts)
  props.py           still things: one single-frame clip per variant
  assets/
    ground.py        seamless 1024×512 ground tile (periodic on a 45°-turned lattice)
    town_center.py the Town center, its ground layer and the torch flame
    town_center_middle_age.py  the same square in its Middle age look
    grunt.py, brute.py, scavenger.py  the monsters: model, rig and clips (idle, walk, attack, death)
    villager.py, fighter.py  the player's units
    trees.py, ores.py, farm.py, camps.py, barracks.py, palisade.py  still props
    cursors.py       the mouse cursors, drawn pixel by pixel (no scene)
```

An asset module exposes `bake(app_dir, cache, save_blend)`; add a new one to `ASSETS` in
`bake.py`.

## Conventions in short

- Metres, +Z up. Models face **+X** in their rest pose, with their origin on the ground where they
  stand.
- Camera: orthographic, rotation (60°, 0°, 45°), 32 px per metre across the screen.
- Sheet rows: **e, ne, n, nw, w, sw, s, se**. Clips sit side by side in each row and play in
  place.
- Lights are pure red (fire), green (rim) and blue (moon). Materials choose a palette colour from
  those channels and emit it exactly. Never let a material blend two palette colours.
- Every frame renders at 4× and is reduced by weighted vote, so no sprite pixel is ever off
  palette.

## Pitfalls

- Blender's `--python` runs `bake.py` with Blender's own interpreter. `import eot` works because
  `bake.py` puts this folder on `sys.path`. It also turns off `.pyc` writing, so no `__pycache__`
  appears in the repo.
- `sheet.bake` crops every frame to the union of all frames. A clip that suddenly reaches further
  (a longer swipe) grows every frame of the sheet and moves the manifest's `origin`. That is fine
  for the game, which reads the origin, but it shows up in the diff.
- Clips are keyed on whole scene frames (sheet frame `i` = scene frame `i`), so in a saved
  `.blend` the pose at each whole frame is exactly the sprite. Poses between frames are Blender's
  interpolation and never reach the sheet. If a frame looks wrong, fix the clip's pose function,
  not the keys.
