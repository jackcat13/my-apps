# End of Times — Professional Asset & Animated Sprite Pipeline

> **Goal:** Replace the inconsistent, static, and hard-to-maintain current art workflow with a
> reliable, repeatable, commercial-safe (Steam-ready, macOS Apple Silicon–compatible) pipeline
> that produces cohesive isometric pixel art matching `main_menu_background.png` and *Inmost*'s
> dark survival-horror ambiance — including **reliable multi-directional animated sprites**.

---

## 1. Diagnosis: Why the Current Assets Feel Disconnected

An audit of `apps/end-of-times/assets/images/generated/` and `src/lib.rs` / `src/world.rs` /
`src/run.rs` shows that the problem is not just the image generator — it is **four compounding
pipeline issues**:

| Issue | What is happening today | Visual impact |
|---|---|---|
| **Severe "mixels" & style clash** | `main_building.png` is a `512×485` comic-inked illustration (not pixel art); `ground_tile.png` is `1984×992` scaled down 35× to `56` world units; `monster_grunt_{dir}.png` are 8 different bounding boxes (`425×483` to `497×483`) stretched into `40×40` squares; `palisade_wall_segment.png` & `dark_essence_node.png` are `1024×1024` legacy SDXL outputs. | Every object has a different pixel size, outline weight, palette, and lighting direction. Turning monsters squash/stretch because their 8 files have different aspect ratios. |
| **Bilinear texture filtering in Bevy** | `src/lib.rs` disables `Msaa::Off` and `UiAntiAlias::Off`, but does **not** set `ImagePlugin::default_nearest()` on `DefaultPlugins`. | Bevy defaults to linear filtering, blurring every sprite and making the heavily downscaled ground tile look like muddy purple fog. |
| **2D AI hits a wall on 8-dir animations** | `monster_grunt_walk.png` shows the classic 2D diffusion sprite-sheet failure: near-identical frames, hallucinated pixel smears, and a drifted creature design. | An RTS-lite unit needs 8 directions × 4 states (idle, walk, attack, death) × 6 frames ≈ **192 frames per unit**. Pure 2D prompting cannot hold 3D volume, silhouette, limb length, and lighting steady across 192 frames. |
| **Flat, unlit in-game rendering** | `main_menu_background.png` looks atmospheric because of hard, crushed-black shadows pooling around a warm campfire. `src/world.rs` draws unlit sprites on a uniform tile with no contact shadows or dynamic light pools. | Even great pixel art looks "pasted on" without grounding shadows and *Inmost*-style lighting pools. |

**Key takeaway:** `main_menu_background.png` already nails the target ambiance. The pipeline below
is designed to bring that exact look into live gameplay reliably across dozens of units,
buildings, walls, and tiles.

---

## 2. Pipeline Options Evaluated (2025–2026 Landscape)

Four production approaches were evaluated against `end-of-times`'s specific requirements
(2:1 isometric, dark pixel art, non-humanoid monsters, 8-direction animations, Full RTS-lite
asset volume, macOS Apple Silicon workstation, Steam commercial release, predictable cost):

| Pipeline | Best For | 8-Dir Non-Humanoid Animation Reliability | Style & Pixel-Density Consistency | Cost (Commercial / Steam-Safe) | macOS Native? |
|---|---|---|---|---|---|
| **1. AI-Accelerated 3D-to-2D ("Dead Cells / Factorio" Pipeline)** *(Recommended)* | Animated monsters, defenders, bosses, buildings, walls, props | **Excellent (Deterministic)** — 3D rig guarantees exact anatomy, foot contact, and angle across all 8 directions & clips | **Excellent** — One locked Blender/PixelOver camera, toon shader, normal-map pass, and palette quantizer eliminates mixels permanently | **$20/mo** (Tripo3D or Meshy Pro, pauseable between art sprints) + **Free** (Blender) or **$19.99 once** (PixelOver / Aseprite) | **Yes** (Blender, PixelOver, Aseprite, web 3D tools) |
| **2. PixelLab (`pixellab.ai`)** *(Best Complement for Tiles)* | Isometric ground tilesets, small 2D props, humanoid prototypes | **Mixed for monsters** — Strong on biped humanoids; non-humanoid/asymmetric monsters suffer skeleton breakage, diagonal perspective drift, and lighting drift across 8 views | **Good** — True native pixel grid, Aseprite plugin, REST API & MCP server; still requires cleanup between assets | **$12–$24+/mo** subscription (commercial rights on paid tiers) | **Yes** (Web / Aseprite plugin / API) |
| **3. Retro Diffusion (`retrodiffusion.ai`)** | Native pixel-art tiles, static isometric buildings/props, UI icons | **Moderate** — Clean pixel grids and style-locking (`RD Pro`), but weaker than 3D-to-2D for multi-directional monster locomotion | **Good** — Enforces true pixel grids and palettes | **$65 once** (Aseprite ext.) or pay-as-you-go cloud credits (~$0.07–$0.25/anim) | **Yes** (Web / Aseprite ext.) |
| **4. Pure 2D Image-Gen (Nano Banana Pro / SDXL)** *(Current)* | Splash screens, menu backgrounds (`main_menu_background.png`), **2D concept sheets** | **Poor** — Frame drift, near-identical poses, broken perspective, manual background keying | **Poor** — Requires constant prompt policing and manual transparency removal | Already subscribed (Google AI Pro/Ultra) | **Yes** (Web) |

### Why 3D-to-2D Wins for `end-of-times`
This is the exact production strategy used by **Motion Twin (*Dead Cells*)**, **Wube Software
(*Factorio*)**, **Ensemble Studios (*Age of Empires II*)**, and **Supergiant (*Hades*)** — now
accessible to a solo developer because AI Image-to-3D + auto-rigging eliminates the slowest part
(3D modeling and weight painting):

1. **Zero drift across 8 directions and 192+ frames:** You animate a creature *once* in 3D; the
   render rig outputs all 8 compass directions (`E, NE, N, NW, W, SW, S, SE`) automatically.
2. **Zero mixels:** Every building, wall, resource node, and monster is rendered through the
   *exact same* orthographic camera and pixels-per-unit scale.
3. **Free, pixel-perfect transparency:** No manual magic-wand background removal or white/purple
   edge fringes ever again.
4. **Free Normal Maps for *Inmost* Dynamic Lighting:** Just like *Dead Cells*, rendering a
   companion normal-map sprite sheet lets Bevy illuminate pixel-art monsters and buildings with
   flickering torchlight and Dark-essence glow in real time.
5. **Cheap iteration:** Need to tweak the game's palette, darken shadows, or add a purple tier
   variant? Change one shader/palette parameter and re-render every asset in seconds via CLI.

---

## 3. The Recommended Production Pipeline

Use **one unified technical art spec** across four specialized tracks:

```text
                        ┌────────────────────────────────────┐
                        │  Master Art Spec (Immutable)       │
                        │  • 2:1 Dimetric Camera (60°,0°,45°)│
                        │  • Canonical PPU (64×32 base tile) │
                        │  • 24–32 Color Master Palette      │
                        └─────────────────┬──────────────────┘
                                          │
      ┌───────────────────────────────────┼──────────────────────────────────┐
      ▼                                   ▼                                  ▼
[Track A: Animated Units]        [Track B: Buildings/Props]      [Track C: Ground Tiles]
Nano Banana Pro (concept)        Nano Banana Pro (concept)       PixelLab / RetroDiff / Aseprite
        │                                 │                       (64×32 native pixel tiles)
        ▼                                 ▼                                  │
Tripo3D / Meshy Pro              Tripo3D / Meshy Pro                         │
(Image→3D + Auto-Rig + Anim)     (Image→3D static mesh)                      │
        │                                 │                                  │
        └────────────────┬────────────────┘                                  │
                         ▼                                                   │
      Headless Blender Rig (or PixelOver)                                    │
      • Orthographic 2:1 dimetric camera                                     │
      • Hard cel/toon shader + rim light                                     │
      • Filter size 0.01 (no AA) + Alpha                                     │
      • Albedo + Normal Map AOV passes                                       │
      • 8-dir × N-frame sprite sheet export                                  │
                         │                                                   │
                         └────────────────┬──────────────────────────────────┘
                                          ▼
                   Deterministic Post-Process (Python / Aseprite CLI)
                   • Master Palette Quantization + Cleanup
                   • Pack TextureAtlas PNG + .ron Metadata
                                          │
                                          ▼
                   [Track D: Bevy 0.20 Rendering]
                   • ImagePlugin::default_nearest() + integer zoom
                   • TextureAtlasLayout animation + 8-dir facing
                   • Grounding contact shadows + 2D dynamic torchlight
```

### Step 0: Lock the Technical Art Specification (Do This Once)

Before generating a single new asset, lock three numbers so every asset belongs to the same world:

1. **Canonical Pixel Grid (Pixels-Per-Unit):**
   - **Base Ground Tile:** `64 × 32 px` (exact 2:1 dimetric diamond).
   - **Standard Unit / Monster:** `64 × 64 px` frame canvas (feet anchored at pixel `(32, 56)` so
     every direction and frame shares the exact same ground pivot — zero jitter when turning!).
   - **Large Monster / Boss:** `96 × 96 px` or `128 × 128 px` frame canvas.
   - **Wall Segment / Resource Node:** `64 × 64 px` (matches 1 tile footprint).
   - **Main Building:** `192 × 192 px` (matches 3×3 tile footprint).
   - Render in Bevy at **integer display scale** (`2×` or `3×` zoom) with nearest-neighbor
     filtering so every texel is an identical crisp square on screen.

2. **Master Color Palette (24–32 colors, `.gpl` / `.hex` file in repo):**
   Extract directly from the approved `main_menu_background.png` (and Lospec dark-fantasy ramps):
   - **Crushed Black & Void (2 colors):** `#06050a`, `#0e0b16` (shadows, monster silhouettes, outlines).
   - **Cool Desaturated Purple-Blue Ambient Ramp (8 colors):** `#181426` → `#27213b` → `#3a3352` →
     `#524b6e` → `#70688c` (ground, weathered stone, ambient moonlit rim).
   - **Weathered Earth / Timber / Moss Ramp (8 colors):** muted desaturated umber, ash-brown, and
     dead olive-moss for dirt, palisades, roofs.
   - **Warm Torch / Campfire Accent Ramp (5 colors):** `#6b1d14` → `#b83b1d` → `#e8702a` →
     `#ffae42` → `#fff0b3` (sole warm accent — fire, doorway light, defender torches).
   - **Dark Essence Accent Ramp (4 colors):** `#3b124d` → `#7a228c` → `#c445d4` → `#f09eff`
     (resource nodes, monster eyes/rim accents, boss telegraphs).

3. **Animation Frame Spec:**
   - **8 Directions** in `world.rs::direction_sector` order: `E, NE, N, NW, W, SW, S, SE` (rows 0–7).
   - **Frame rate:** 10–12 FPS with **stepped (constant) interpolation** — pixel art looks sharper
     and punchier at 6–8 keyframes per walk cycle than at silky 30 FPS.
   - **Standard clips per unit:** `idle` (4 frames), `walk` (6–8 frames), `attack` (6 frames),
     `death` (6 frames).

---

### Track A: Animated Monsters, Defenders & Bosses (3D-to-2D)

1. **Concept Sheet (Nano Banana Pro — existing subscription):**
   - Generate a clean, neutral-pose (A-pose or standing 3/4 view) dark monster or human villager on
     a plain white/gray background. *Tip:* For Image-to-3D, **do not** ask for pixel art or crushed
     black shadows in the concept image — ask for clear, readable 3D silhouette/anatomy (dark
     chitinous creature, clear limbs, tail separated from legs). The pixelation and crushed-black
     lighting happen deterministically in Step 3!
2. **Image-to-3D + Auto-Rigging + Animation:**
   - **Tripo3D Pro ($20/mo):** Best choice for `end-of-times`'s **non-humanoid monsters**. Supports
     `biped`, `quadruped`, `hexapod`, `octopod`, `avian`, `serpentine`, and `others` rig types,
     includes a "Rig Check" pre-validator, and has a developer API for batch automation.
   - **Meshy Pro ($20/mo):** Best choice for **human defenders/villagers and standard quadrupeds**,
     with 600+ built-in walk/run/attack/death motion presets and Mixamo-compatible skeletons.
   - **Free / Fallback Rigging (macOS Native):** **Blender's built-in Rigify** add-on includes
     humanoid, quadruped, and creature meta-rigs (free, native Apple Silicon). Avoid **AccuRIG**
     (Windows-only and strictly humanoid) and be cautious with **Hunyuan3D 2.5** (10B weights
     exceed consumer Mac unified memory locally, and its community license includes regional
     clauses for EU/UK deployments).
   - Export rigged + animated asset as `.glb` (preferred) or `.fbx`.
3. **Deterministic Isometric Pixel-Art Rendering (Choose One):**
   - **Option A — Headless Blender CLI Script (Free, Fully Automated, Best for RTS Scale):**
     - Drop the `.glb` into a locked master `.blend` template (see Blueprint in Section 4) and run
       one terminal command.
     - Automatically outputs `albedo` sprite sheet + `normal` sprite sheet + `.ron` atlas metadata
       for all 8 directions × all animation clips.
     - Re-rendering the entire monster roster after a palette or lighting tweak takes one script
       invocation.
   - **Option B — PixelOver ($19.99 one-time, Native macOS, Best for Visual Tweaking):**
     - Import `.glb`/`.fbx` directly into PixelOver, enable 2:1 isometric camera + 8-direction
       auto-rotation, dial in pixel size, custom palette indexation, dithering, 1px outlines, and
       normal maps interactively, then export sprite sheets.
     - Great if you prefer a visual GUI over Blender Python scripts (and has a free demo to test).
4. **Post-Processing & Polish:**
   - Run a small Python (Pillow/NumPy) or **Aseprite CLI** (`$19.99` one-time, or free fork
     **LibreSprite**) pass to snap colors strictly to the Master Palette and verify clean alpha.
   - Optionally touch up hero units/bosses pixel-by-pixel in Aseprite.

---

### Track B: Buildings, Palisades, Towers & Resource Nodes

Run buildings and props through the **exact same Track A Blender/PixelOver rig** (skipping only
the rigging/animation step):

- Generate a clean 3D model from a Nano Banana Pro concept in Tripo3D/Meshy (or block out simple
  walls/towers directly in Blender).
- Render from the exact same locked `(60°, 0°, 45°)` orthographic camera and PPU.
- **Built-in bonuses:**
  - Modular palisade walls can be rotated 90° / 45° and rendered as exact matching straight,
    corner, and T-junction pieces.
  - Damaged / burning / ruined building states are just quick mesh/material edits re-rendered at
    the exact same pixel alignment.
  - Matching normal maps let campfires, torches, and Dark Essence crystals dynamically light
    nearby walls and buildings!

---

### Track C: Seamless Ground Tiles & Environmental Decals

3D-to-2D is overkill for flat ground tiles. Instead:

1. Generate **4–6 seamless `64×32 px` isometric diamond tiles** (packed dirt, cracked stone,
   mossy ruin edge, dark earth) using **PixelLab** (`POST /v2/create-isometric-tile` or Aseprite
   plugin) or **Retro Diffusion** (`RD Pro`), OR paint/tile-bake them in Aseprite.
2. Quantize all tiles to the exact same **Master Palette** so ground and buildings share the same
   cool purple-blue ramp.
3. Break up repetition in Bevy with **deterministic tile-variant selection** (e.g., seeded hash per
   tile coordinate) + **transparent scatter decals** (cracks, small stones, dead grass tufts,
   rubble) rather than stretching one giant `1984×992` texture.

---

### Track D: Bevy 0.20 Rendering Upgrades (The Missing Half of the Ambiance)

Even studio-grade sprites will look flat without four targeted upgrades in `apps/end-of-times/`:

1. **Nearest-Neighbor Texture Sampling (`src/lib.rs`):**
   Add `.set(ImagePlugin::default_nearest())` to `DefaultPlugins`. This single change removes all
   bilinear blur from pixel art.
2. **Consistent Pixel Scale & Atlas Animation (`src/world.rs`):**
   - Replace the 8 loose irregular PNGs with a single `TextureAtlasLayout::from_grid(...)` per unit
     (rows = 8 directions, columns = animation frames).
   - Display sprites at their canonical pixel size × integer camera zoom (avoid arbitrary
     fractional `ENEMY_SIZE_VARIANCE` scaling that creates uneven pixel widths; differentiate enemy
     sizes with distinct tiers/models or integer scale steps).
3. **Grounding Contact Shadows:**
   - Spawn a subtle dark-purple/black elliptical pixel shadow child sprite beneath every unit and
     building (`z` just above the ground tile). Instantly grounds sprites onto the isometric floor.
4. **Dynamic 2D Lighting & Torchlight Pools (*Inmost* Look):**
   - Darken the global ambient light to deep purple-blue (`#141024`), and place warm orange-pink
     2D point lights on the main building doorway, campfires, torches, and purple-magenta lights on
     Dark Essence nodes.
   - Pair with the **normal maps** exported by the Blender/PixelOver rig via a lightweight custom
     WGSL `Material2d` fragment shader (or a Bevy 2D lighting crate such as
     `bevy_2d_screen_space_lightmaps` / `bevy_fast_light`) using **stepped cel attenuation** so
     light pools tightly and drops abruptly into crushed black — recreating `main_menu_background.png`
     live in-game!

---

## 4. Starter Blueprint: Headless Blender 8-Direction Pixel-Art Render Rig

Save a master scene (`tools/art-rig/iso_rig.blend`) with:
- **Render Engine:** `BLENDER_EEVEE_NEXT` (Blender 4.2+), `Samples = 4`
- **Film:** `Transparent = True`, `Filter Size = 0.01` (hard pixel edges, zero anti-aliasing)
- **Color Management:** `View Transform = Standard` (prevents Filmic desaturation)
- **Camera (`IsoCam`):** Type `ORTHO`, Rotation `(60°, 0°, 45°)` (true 2:1 isometric dimetric),
  `ortho_scale` calibrated so 1 Blender meter = `32 px` (a 2 m × 2 m tile = `64 × 32 px` diamond)
- **Lighting:** Cool purple-blue ambient world (`#181426`) + high-contrast directional rim light
  from top-left + material using `Diffuse BSDF -> Shader to RGB -> Constant ColorRamp` (3 hard
  steps: crushed black, mid purple-gray, rim highlight)
- **Compositor / View Layer:** Enable the `Normal` pass (or a secondary normal-override material
  pass) to export a matching `*_normal.png` sheet alongside `*_albedo.png`.

Run headlessly from macOS terminal:
```bash
blender -b tools/art-rig/iso_rig.blend -P tools/art-rig/render_sheet.py -- \
  --model assets_src/monster_grunt.glb \
  --out apps/end-of-times/assets/images/units/monster_grunt_walk.png \
  --frame-size 64 \
  --frames 6
```

Minimal structure of `render_sheet.py` (aligned with `src/world.rs::direction_sector` order):

```python
import bpy, math, os, sys
from PIL import Image  # or pack in a separate Python post-process script

# Matches apps/end-of-times/src/world.rs::ENEMY_DIRECTION_SPRITES order:
DIRECTIONS = [
    ("e", 0), ("ne", 45), ("n", 90), ("nw", 135),
    ("w", 180), ("sw", 225), ("s", 270), ("se", 315),
]

def render_8dir_animation(root_obj, frame_start, frame_end, num_samples, out_dir, frame_px):
    scene = bpy.context.scene
    scene.render.resolution_x = frame_px
    scene.render.resolution_y = frame_px
    scene.render.film_transparent = True
    scene.render.filter_size = 0.01  # Hard pixel edges, no anti-aliasing
    scene.view_settings.view_transform = "Standard"

    step = (frame_end - frame_start) / max(num_samples, 1)
    for row, (name, deg) in enumerate(DIRECTIONS):
        root_obj.rotation_euler[2] = math.radians(deg)
        for col in range(num_samples):
            scene.frame_set(int(round(frame_start + col * step)))
            scene.render.filepath = os.path.join(out_dir, f"r{row}_{name}_c{col:02d}.png")
            bpy.ops.render.render(write_still=True)
```

A companion post-process script then:
1. Stitches the `8 × N` frames into a single `TextureAtlas` PNG (`(N * frame_px) × (8 * frame_px)`).
2. Quantizes every non-transparent pixel to the locked Master Palette (with optional 1px dark
   outline pass `#06050a`).
3. Emits a `.ron` manifest (`frame_size`, `columns`, `rows`, `fps`, `pivot`) that Bevy loads
   directly.

---

## 5. Practical Cost & Tooling Summary (macOS Apple Silicon)

| Stack Tier | Tools | Recurring Cost | One-Time Cost | Best When |
|---|---|---|---|---|
| **Lean Studio Stack** *(Recommended)* | **Blender** (free) + **Tripo3D Pro** or **Meshy Pro** + **Aseprite** (or free **LibreSprite**) + Nano Banana Pro (existing) | **$20/mo** *(only during art sprints; pause/cancel anytime)* | **$0–$19.99** | You want maximum automation, full CLI repeatability, normal maps, and lowest long-term cost |
| **GUI-First Stack** *(No Blender Scripting)* | **Tripo3D Pro** or **Meshy Pro** + **PixelOver** + **Aseprite** | **$20/mo** | **$39.98** (`$19.99` × 2) | You want visual sliders for pixelation/dithering/outlines instead of maintaining a `.blend` script |
| **Hybrid + AI Tiles** | Lean Studio Stack + **PixelLab** (or **Retro Diffusion** credits) | **+$12/mo** *(during tile sprint)* | Same | You also want fast AI-generated seamless isometric ground tilesets and 2D UI icons |

---

## 6. Recommended 1-Day Validation Spike (Before Rebuilding Everything)

Validate the entire pipeline on **one monster (`monster_grunt`)** and **one building
(`main_building`)** before migrating the whole game:

1. **Install local tools:** `brew install --cask blender` (and optionally test the free PixelOver
   demo).
2. **Generate 1 rigged animated monster:** Take a clean concept of the xenomorph-style grunt from
   `main_menu_background.png` → upload to **Tripo3D** (free tier test) → auto-rig + apply a walk
   cycle → export `.glb`.
3. **Render & pack:** Run the 8-dir × 6-frame Blender rig at `64×64 px`, quantize to the Master
   Palette extracted from `main_menu_background.png`.
4. **Wire into Bevy:** Enable `ImagePlugin::default_nearest()` in `src/lib.rs`, load the new
   `TextureAtlasLayout` walk sheet in `src/world.rs`, and test live in-game.
5. **Evaluate:** If the walk cycle, 8-direction turns, silhouette, and crispness feel right, lock
   the `.blend` rig and palette into `tools/art-rig/`, then rebuild `main_building`, `ground_tile`
   (64×32 native variants), `palisade_wall_segment`, and `dark_essence_node` through the same
   pipeline.

---

## 7. Primary Sources & References

- **Motion Twin / *Dead Cells* 3D-to-2D + Normal Map Pipeline:** Thomas Vasseur art-pipeline
  breakdown on Game Developer (`gamedeveloper.com`, "Art Design Deep Dive: Using a 3D pipeline for
  2D animation in Dead Cells").
- **Tripo3D Auto-Rigging, Non-Humanoid Skeletons & Pricing:** Tripo3D official documentation and
  pricing (`tripo3d.ai`, `tripo3d.com` — v2.5/v3.0 multi-creature rig types, Rig Check API, Pro
  plan $20/mo commercial ownership).
- **Meshy Auto-Rigging, Animation Library & Pricing:** Meshy official documentation (`meshy.ai` —
  600+ animations, Humanoid/Quadruped/Smart Rig, Pro plan $20/mo commercial ownership).
- **PixelOver:** Official itch.io / Steam product pages (`pixelover.io`, `itch.io` — 3D `.glb`/`.fbx`
  import, isometric multi-angle rotation, normal maps, palette indexation, native macOS, $19.99).
- **PixelLab:** Official docs & API reference (`pixellab.ai` — 8-dir characters, isometric tileset
  endpoints, Aseprite plugin, MCP server, paid tiers) and community evaluations on non-humanoid
  8-dir limitations.
- **Retro Diffusion:** Official platform & itch.io Aseprite extension (`retrodiffusion.ai`,
  `itch.io` — native pixel-grid models, `RD Pro` style locking, pricing).
- **Blender Orthographic Isometric Toon Rendering:** Blender 4.x manual & technical-art workflows
  (2:1 dimetric `(60°, 0°, 45°)` orthographic camera, Eevee `Shader to RGB` + Constant ColorRamp,
  `Film -> Filter Size = 0.01`, `Transparent`, `Standard` view transform, Rigify non-humanoid
  meta-rigs).
- **Bevy 2D Pixel Art & Lighting:** Bevy `ImagePlugin::default_nearest()`, `TextureAtlasLayout`,
  and community 2D lighting crates (`bevy_2d_screen_space_lightmaps`, `bevy_fast_light`, custom
  WGSL `Material2d` normal-map shaders).
