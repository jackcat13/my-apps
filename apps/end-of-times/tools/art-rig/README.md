# End of Times — Isometric Pixel-Art Rig (`tools/art-rig/`)

Deterministic 3D-to-2D isometric pixel-art pipeline for `apps/end-of-times`.
See [`docs/asset-pipeline.md`](../../docs/asset-pipeline.md) for the full design rationale.

## One-time setup (macOS Apple Silicon)

```bash
brew install --cask blender
```

No Python virtualenv or `pip install` is needed (`pack_atlas.py` uses only the Python 3 standard
library).

## Procedural Dark-Gothic Buildings, Walls & Resource Nodes (Free, Local)

Generate clean low-poly 3D `.glb` meshes tailored to `end-of-times`'s dark gothic art direction
(weathered stone/timber, warm glowing doorway/brazier, glowing Dark Essence crystals) directly in
Blender:

```bash
# 1. Build all procedural .glb meshes
blender -b -P apps/end-of-times/tools/art-rig/build_procedural.py -- \
  --asset all --out-dir /tmp/eot_meshes

# 2. Render & pack main_building (192x192, 1 isometric view)
blender -b -P apps/end-of-times/tools/art-rig/render_sheet.py -- \
  --model /tmp/eot_meshes/main_building.glb \
  --out-dir /tmp/eot_frames/main_building \
  --frame-size 192 --frames 1 --directions 1 --target-height 4.2 --toon --normal-map
python3 apps/end-of-times/tools/art-rig/pack_atlas.py \
  --frames-dir /tmp/eot_frames/main_building \
  --out /tmp/main_building_pixel.png --outline

# 3. Render & pack palisade_wall (64x64, 4 modular orientations)
blender -b -P apps/end-of-times/tools/art-rig/render_sheet.py -- \
  --model /tmp/eot_meshes/palisade_wall.glb \
  --out-dir /tmp/eot_frames/palisade_wall \
  --frame-size 64 --frames 1 --directions 4 --target-height 1.8 --toon --normal-map
python3 apps/end-of-times/tools/art-rig/pack_atlas.py \
  --frames-dir /tmp/eot_frames/palisade_wall \
  --out /tmp/palisade_wall_pixel.png --outline

# 4. Render & pack dark_essence_node (64x64, 1 isometric view)
blender -b -P apps/end-of-times/tools/art-rig/render_sheet.py -- \
  --model /tmp/eot_meshes/dark_essence_node.glb \
  --out-dir /tmp/eot_frames/dark_essence_node \
  --frame-size 64 --frames 1 --directions 1 --target-height 1.5 --toon --normal-map
python3 apps/end-of-times/tools/art-rig/pack_atlas.py \
  --frames-dir /tmp/eot_frames/dark_essence_node \
  --out /tmp/dark_essence_node_pixel.png --outline
```

## 1-Day Validation Spike: Render Your First Animated Monster

1. **Create a 3D animated monster (`.glb`):**
   - Generate a clean neutral-pose concept image in Nano Banana Pro (clear silhouette, no heavy
     black shadows — the rig adds the *Inmost* crushed-black shading deterministically).
   - Upload to **Tripo3D** (best for non-humanoid monsters) or **Meshy** (600+ biped/quadruped
     motion presets), auto-rig, apply a walk cycle, and export as `monster_grunt_walk.glb`.

2. **Render 8 directions × 6 frames headlessly in Blender:**

   ```bash
   blender -b -P apps/end-of-times/tools/art-rig/render_sheet.py -- \
     --model /path/to/monster_grunt_walk.glb \
     --out-dir /tmp/grunt_frames \
     --frame-size 64 \
     --frames 6 \
     --directions 8 \
     --toon \
     --normal-map
   ```

   *(If the creature faces the wrong way on row 0 / East, pass `--yaw-offset 90` or `-90`.)*

3. **Quantize to the Master Palette & pack the Bevy `TextureAtlas` + `.atlas.ron`:**

   ```bash
   python3 apps/end-of-times/tools/art-rig/pack_atlas.py \
     --frames-dir /tmp/grunt_frames \
     --out apps/end-of-times/assets/images/units/monster_grunt_walk.png \
     --outline \
     --fps 10
   ```

   This produces:
   - `assets/images/units/monster_grunt_walk.png` (8 rows `E, NE, N, NW, W, SW, S, SE` × 6 frames)
   - `assets/images/units/monster_grunt_walk.atlas.ron` (grid metadata read automatically by Bevy)
   - `assets/images/units/monster_grunt_walk_normal.png` (companion normal map for future 2D torchlight)

4. **Run the game:**
   `src/world.rs` automatically detects `assets/images/units/monster_grunt_walk.atlas.ron` at
   startup and switches enemies to the animated 8-direction walk cycle (falling back to the legacy
   static `monster_directions/` sprites if the atlas file is not present yet).

## Rendering Static Buildings or Modular Walls

- **Main building (`192×192 px`, 1 direction):**
  ```bash
  blender -b -P apps/end-of-times/tools/art-rig/render_sheet.py -- \
    --model /path/to/main_building.glb \
    --out-dir /tmp/building_frames \
    --frame-size 192 --frames 1 --directions 1 --target-height 4.0 --toon --normal-map
  python3 apps/end-of-times/tools/art-rig/pack_atlas.py \
    --frames-dir /tmp/building_frames \
    --out apps/end-of-times/assets/images/buildings/main_building.png --outline
  ```
- **Modular palisade wall (`64×64 px`, 4 directions):** pass `--frame-size 64 --frames 1 --directions 4`.
