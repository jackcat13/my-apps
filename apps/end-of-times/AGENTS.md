# end-of-times

Context for agents working in `apps/end-of-times/`. The shared rules in the root `AGENTS.md`
and `docs/` apply too; this file only adds what's specific to this app.

## Purpose

Isometric pixel-art base-building survival game with run-based incremental meta-progression

<!-- What problem it solves, for whom, and what is out of scope. -->

## Kind and stack

- Kind: game
- Stack guide: `docs/stacks/game.md`
- Deviations from `docs/stack.md` and why: `DefaultPlugins`' `LogPlugin` is disabled. It tries
  to install its own global `tracing` subscriber, which conflicts with the one `main.rs`
  already installs via `tracing_subscriber::fmt().init()` (the repo's standard for every app);
  left enabled, it logs a confusing "could not set global logger" error on every startup.
  `sys-locale` (already in the tree through Bevy) reads the system's language, to guess whether
  the camera's keys are printed WASD or ZQSD; the standard library has no way to.

## Architecture

- `main.rs` installs the repo's standard `tracing_subscriber`, then hands off to `lib.rs::run`.
- `run` builds a `bevy::app::App` with `DefaultPlugins` (window titled "End of Times",
  `LogPlugin` disabled — see Deviations above) and converts the returned `AppExit` into the
  `anyhow::Result<()>` the rest of the repo's apps expose.
- Game-specific resources and systems are registered by `configure(&mut App)`, kept separate
  from the plugin group so tests can run it under `MinimalPlugins` (headless: no window, GPU,
  or audio device) instead of `DefaultPlugins`.
- Design reference: `apps/end-of-times/docs/design.md` (locked decisions, art direction, open
  threads).
- Modules:
  - `run.rs`: what a run is made of: its start and end, the Town center and its age, `Health`, and
    the order the `Simulation` systems run in. Gameplay entities are spawned with no art, so tests
    need no images.
  - `balance.rs`: every rough number behind fighters, buildings and monsters. Tune here (skills'
    prices and effects are in `assets/skill_tree.json`).
  - `skills.rs`: reads `assets/skill_tree.json` (compiled in), decides what can be bought, and turns
    the ranks bought into the `Upgrades` a run is played with. A `stat` it doesn't know is an error
    a test catches, not a skill that silently does nothing.
  - `skill_screen.rs`: the tree between runs, drawn at the file's own coordinates, scaled to the
    window. A purchase is written to disk at once.
  - `monsters.rs`: spawning, moving and striking for grunts, brutes and the Scavenger, their turning
    on whoever hits them first, and laying down the slain.
  - `buildings.rs`: camps, barracks and palisades: laying them out (`PlaceBuilding`), what each takes
    in or trains (`TrainFighter`), and their fall.
  - `iso.rs`: the projection the art is baked with. Gameplay positions are `GroundPosition`s in
    metres on the ground, and `place_on_screen` derives each `Transform` from them (y-sorted by
    depth; what others stand on, like a farm, is `LiesFlat` and sorts by its rear corner).
  - `art.rs`: which baked sheet or image draws what, and the parsed manifests (compiled in).
  - `world.rs`: dresses entities with that art when their marker appears (`TownCenter`, `Enemy`,
    `Unit`, `ResourceNode`, `Farm`, `Building`, and the menu's `Lurker` and `TorchIcon`), and picks,
    faces and advances their clips, on sprites and UI images alike. It also draws the tiled ground,
    spawned once at startup and laid out under the camera's view each frame: the menu and every run
    stand on it. It runs in every state, so a new marker only needs spawning to be drawn.
  - `menu.rs`: the main menu is a live scene, not a picture. It spawns the run's own Town center
    (`run::town_center`) and idling grunts, frames them at a whole-number zoom, and lays the
    column out on a 2 px grid, using `UiScale` to match the scene's pixels. It opens the skill tree and
    the settings.
  - `settings.rs`: the settings panel, over a run (paused meanwhile) or the menu: every control.
    It lists `control::shortcuts()`, so a new command shows up there by itself.
  - `keys.rs`: which letters were typed (`Typed`) and how the keyboard is laid out (`Layout`).
    Shortcuts go by the letter printed on the key; the camera's keys go by position. A new
    shortcut's letter must be in `LATIN` and not one of WASDZQ (tests check both).
  - `cursor.rs`: draws the mouse cursor `control.rs` picks (`Cursor`: pointer, finger, sword).
  - `map.rs`: the run's map, generated from a seed (logged at run start) with hand-written Perlin
    noise and `SplitMix64`: forests, ore veins of stone, coal, copper, iron and gold, a clearing
    round the Town center with wood and stone guaranteed near it. 384×384 one-metre cells.
  - `nav.rs`: the grid everything solid blocks (`Footprint`s on cells laid along the models' X/Y
    axes), A* for the player's units (`find_path`), and the flow field monsters follow to the Town
    center. Buildings and palisades are *barriers*: monsters can cross one at the cost of a detour
    of so many metres (`detour_m` in `balance.rs`), which is how they choose between walking round
    and breaking through; units walk through palisades only. The grid logs the cells that come free, so the flow field catches
    up on a felled tree in microseconds instead of re-running Dijkstra over all 147k cells (about
    140 ms in a debug build, which showed as a hitch at every felled tree). Blocking a cell, or a
    new grid, still rebuilds it.
  - `economy.rs`: the stock and the player's units. Villagers and fighters are both `Unit`s, told
    apart by `Role`. Villagers gather, carry 10 to the nearest building that takes it, build and
    farm (standing on the plot, which holds 300 food and is gone once reaped); both chase and fight monsters, a blow per swing of the work clip. Also farms and training
    villagers at the Town center. Plays out `Order`, `TrainVillager` and `PlaceFarm` messages, so
    its tests need no mouse.
  - `crowd.rs`: units can't stand in one another. Every unit (0.3 m) and monster (0.35 or 0.5 m, a boss 1.2 m) has
    a round `Body`; after the `Simulation` systems move them, `separate_bodies` pushes apart any
    two that overlap, never onto a blocked cell or against the building's walls. A monster striking
    a wall is `Anchored`: it holds its place and others sidestep round it, so a pack spreads
    along the wall. A unit held back by a crowd (`Body::crowded`) within 1 m of where it is
    walking counts as there. Pushing is the last resort: `separate_bodies` also records in the
    `Crowd` resource where every body is and how fast it goes, and walkers ask `Crowd::steer` for
    a heading that keeps clear of anyone they would meet within a second (velocity-obstacle
    style, never onto blocked ground), so they walk round others instead of sliding through.
    Villagers sent to work something each take their own free cell of its `Footprint::ring`
    (`economy::Spots`, skipping cells where someone stands still: `Crowd::taken`), so several
    on one tree work it side by side. The fallen lose their body. Farms block no cell of the
    `NavGrid`: everyone walks over them, and `site_fits` checks other farms itself.
  - `control.rs`: the mouse and hotkeys (AoE2-style select, box-select, right-click orders, laying
    out farms and buildings, dragging a palisade), the stock bar and the command panel. It turns
    clicks into `economy.rs` and `buildings.rs` messages; a right-click on a monster sends the
    selected units to fight it. A monster, a tree, an ore node or a building can be clicked to look at it; a click tries
    units first, then what stands (buildings, trees, ores), then flat farms. The panel gives the
    exact health of the single thing selected: `HP current/max`, or for a tree or ore node what it
    still holds (`WOOD 41/60`), and what the selected villagers carry (`WOOD 6/10`). It also draws the selection's overlays, among them a faint dotted
    line from each selected busy unit to what it works on (or where it walks), with a cross lying
    flat on the target. `Command::key` holds the
    commands' letters; `H` selects the Town center and `I` the next idle villager. It also picks
    the mouse cursor.
  - `xray.rs`: shows units and monsters through what stands in front of them (trees, ore
    heaps, the Town center, buildings, bosses) as dithered, palette-coloured silhouettes. It measures cover on the
    drawn pixels of the loaded sheets, so like `world.rs` it is added only in `run`, never under
    `MinimalPlugins` (its tests insert the image assets by hand). Bosses get no silhouette.
  - `highlight.rs`: outlines the tree or ore node a right click would send the selected villagers to
    (`AimedNode`, set by `control.rs` with the same picking as the click), over everything in front
    of it. The outline sheets are cut from the loaded sheets on first use, so a sheet needs a clear
    pixel round each frame's art.
  - `health_bar.rs`: AoE2-style bars over every entity that is worn down (hidden when untouched
    or fallen): the Town center, buildings, units and monsters by their `Health`, trees and ore nodes by
    what they still hold (`ResourceNode::health`), farms by how far they are built, then by the food left
    (`Farm::health`, AoE2 construction-site style). Whole-pixel flat-colour sprites parented to
    their owner at a fixed z above the xray silhouettes, spawned only the first time an owner is
    worn down (a map holds ~21k deposits). The fill takes the side's xray tint (torch orange for
    the village, essence purple for monsters, pale ember yellow for resources), since the palette has no
    bright green. Needs no art, so its tests run under `MinimalPlugins`.
  - `boss_bar.rs`: name, health in points and a wide bar at the top centre while a boss stands, and
    a line announcing it. It follows whatever `MonsterKind::is_boss` says is a boss, so a new boss
    needs no work here. Bosses are massive (`docs/design.md`): what is measured to a monster's
    middle must allow for `MonsterStats::extra_width`, and `crowd.rs`'s `BUCKET_M` for its body.
  - `palette.rs`: the UI's exact palette colours, shared by the menu and the run's panels.
  - `hud.rs` (run clock, nearest-enemy marker, FPS counter),
    `camera.rs` (panning, clamped to the spawn ring, `LookAt` for what is out of sight, and the reset to 1:1 over the building
    when a run starts), `save.rs` (Dark essence and the skills bought), and `testing.rs` (what the
    tests of several modules share to drive a run headless). `testing::whole_game` builds the game
    with its real screens, but no window, GPU or sound: a new screen or panel belongs in a test that
    opens it there, since what it spawns can panic (a component twice in one bundle) unseen by
    `MinimalPlugins` tests.

<!-- Main modules and how data flows between them. Keep it short. -->

## Commands

```bash
cargo run                        # from apps/end-of-times/
just check apps/end-of-times  # from the repo root: the full gate, what CI runs
```

## Quality settings

- `ci.env`: `APT_PACKAGES` installs the system dev headers Bevy needs to compile and link on
  Linux CI (`libx11-dev`, `libasound2-dev`, `libudev-dev`, `libxkbcommon-dev`, `libwayland-dev`,
  `pkg-config`, `g++`). No GPU or display is needed to build or run the headless tests.
- `ci.sh`: none
- Opt-in crate-root lints (`indexing_slicing`, `arithmetic_side_effects`): none. Required if this
  app parses untrusted input (docs/workflows/quality.md).

## Art pipeline (in-game sprites)

Every sprite drawn in the game world (ground, buildings, units, monsters, trees, ore heaps
and farms) is **modelled, rigged, animated and rendered by Python in Blender**: `tools/art-rig/`. Read
`docs/asset-pipeline.md` (conventions, why, checks, recipes) before touching art or the code that
draws it, and `tools/art-rig/README.md` for the commands.

- **Bake** from the repo root:
  `blender -b --factory-startup -P apps/end-of-times/tools/art-rig/bake.py -- all` (or one asset:
  `ground`, `town_center`, `town_center_middle_age`, `grunt`, `brute`, `scavenger`, `villager`,
  `fighter`, `trees`, `ores`, `farm`, `camps`, `barracks`, `palisade`, `cursors`). Outputs are committed under
  `assets/images/world/`, `assets/images/units/` and `assets/images/ui/`. A bake runs Blender in background mode (no window); it is how art is
  made, and is separate from running the game, which "Verification" below rules out.
- **Change art in the Python, never in the PNGs or manifests**: the next bake overwrites them.
  After a bake, look at `tools/art-rig/.cache/preview/<asset>.png`, then run the gate.
- **Some numbers live on both sides** (table in `docs/asset-pipeline.md` §5): the projection
  (`src/iso.rs`), every unit's and monster's walk speed, the grunt's strike and death timings, the
  footprints of the Town center, farms, camps, barracks and palisades, and the ground tile size.
  `world.rs` tests catch drift in clip timings, image sizes and the pace of the walk clips. Nothing
  checks the footprints or a stride's length against the Python, so change those on both sides
  together.
- **Monsters follow `docs/design.md`**: near-black bodies picked out by a rim, with essence eyes as
  the only bright pixels. The earlier painterly grunt was an exception to that; it is gone.
- `assets/images/generated/dark_essence_node.png` and `palisade_wall_segment.png` are older concept
  images no code draws: the palisade is drawn from the rig, and a dark essence node would be too.

## Skill tree design

The skill tree bought between runs is **designed by the user in a graph editor**,
`tools/skill-tree/` (`python3 apps/end-of-times/tools/skill-tree/serve.py`), which saves to
`assets/skill_tree.json`. Read `tools/skill-tree/README.md` for the file's format and rules before
implementing or changing the tree. The game reads the file through `src/skills.rs`.

- The file is the user's design. Implement from it; don't add, reprice or rebalance skills unasked.
- `effects[].stat` is free text to the editor, but the game matches it word for word (`skills.rs`):
  renaming one means changing both. Agree what an unclear one means with the user before coding it.
- The editor reloads the file when it changes on disk, so it can stay open while you edit it.
- Its tests aren't part of the gate (it isn't Rust): run
  `node --test apps/end-of-times/tools/skill-tree/model.test.mjs` after changing it.

## Illustrations (Nano Banana Pro)

Illustrations that are never drawn in the game world are produced **manually with Nano Banana
Pro** (Google's Gemini image model), not by a script. An earlier local pipeline
(Stable Diffusion XL + a pixel-art LoRA through `diffusers`) was dropped: it faked pixel art by
pixelating blurry diffusion output. See git history on this file if it is ever worth revisiting.
Image generation is not used for in-game sprites: it cannot hold a creature's proportions across
8 directions and 28 frames, and its colours never land on the palette.

No code draws an illustration today. The main menu used to show
`assets/images/generated/main_menu_background.png` behind its buttons; next to the baked sprites
it looked like a different game, so the menu now stages its scene from the sprites themselves
(`menu.rs`). The image stays as the first approved art reference (`docs/design.md`).

- **Where:** the Gemini app (gemini.google.com, or its desktop/mobile app), Nano Banana Pro
  image generation, under a **Google AI Pro or Ultra subscription** (flat monthly fee).
  Deliberately *not* the Gemini API, `gemini-cli`, or an MCP connector: Google bills those
  pay-as-you-go, separately from the subscription (subscription plan benefits only apply inside
  the AI Studio/Gemini app web UI, per Google's own docs). Wiring this back into a script would
  reintroduce open-ended per-call cost, which is exactly what moving off the local pipeline was
  meant to avoid. Don't script this without first agreeing an explicit Cloud Billing budget cap
  with the user.
- **Process:** describe the subject, reusing `apps/end-of-times/docs/design.md`'s "Art direction"
  wording so every illustration reads as one game. Generate them in the *same* chat thread, not a
  fresh one per image: Gemini uses that shared context to keep them stylistically related. Iterate
  by chatting ("make it darker", "simplify the silhouette") until the result reads well. Use the
  `sprite-prompt` skill to draft the prompt text itself. It enforces reusing the exact wording of
  prior approved images and logs each approved prompt to `assets/images/generated/PROMPTS.md`.
- **Transparency:** the model doesn't output a transparent PNG directly. Generate on a plain
  single-colour background and key it out afterward by hand (any image editor's background
  removal or magic-wand tool). There is no script for this step.
- Save the result to `assets/images/generated/<name>.png` and commit it like any other asset.

## UI fonts

- `assets/fonts/PressStart2P-Regular.ttf` — the menu's pixel-style UI font (title and button
  labels), chosen to match the pixel-art backgrounds; Bevy's built-in default font reads as
  generic/inconsistent next to them. "Press Start 2P" by The Press Start 2P Project Authors,
  SIL Open Font License 1.1, downloaded from Google Fonts' public GitHub repo
  (`github.com/google/fonts`, `ofl/pressstart2p/`). `assets/fonts/OFL.txt` is its license text,
  kept alongside the font as the OFL requires. Not generated like the image assets above since
  a pixel *font* with full glyph coverage isn't something the image-generation process above
  reliably produces; an existing open, permissively-licensed one was reused instead.
  Its glyphs sit on an 8 px grid, so use it only at multiples of 8 px or its pixels come out
  uneven. The menu draws text at 16 px (two screen pixels per font pixel, the menu's grid) and
  its title at 48 px.

## Licence

`LICENSE` covers this folder only: public source, but playing requires a purchased copy.

- Its section 6 names the third-party material in the folder. Bringing in any other (a font, sound,
  image or copied code) means adding it there and keeping its licence text next to it. It must
  allow commercial use.
- Don't change the terms without asking the user.

## Verification

AI agents must not run the application (`cargo run`, launching the built binary, the `run`
skill, or any simulator/screenshot tooling) to verify a change. The game needs a window, GPU
and audio device, and running it would require granting an agent broad access to the machine —
not something to do automatically. Verify with `just check apps/end-of-times`, headless tests
under `MinimalPlugins` (see Architecture above), and code review instead; if visual/gameplay
confirmation is actually needed, ask the user to run it and report back.

## Notes and pitfalls

- Never scale a sprite by a non-integer factor. It breaks the pixel grid: neighbouring texels
  come out 1 and 2 screen pixels wide. Enemy size variance was dropped for this reason; bake size
  variants as separate sheets instead.
- Gameplay measures on the ground in metres (`GroundPosition`), never in screen pixels. A circle
  on the ground is an ellipse on screen (32 px per metre across, 16 deep). Screen-space hit tests
  must use the drawn shape (a `Silhouette`, as `control.rs` picks with), not a ground radius.
- `SpriteImageMode::Tiled` is not shader tiling: Bevy cuts the sprite into one quad per tile on
  the CPU and draws every quad, on screen or not. That is why the ground covers only the view
  (a few dozen tiles) instead of the map (about 500). Keep the tile large rather than drawing a
  huge sprite out of a small tile.
- Bevy already frustum-culls sprites, so trees and ore heaps off screen are not drawn. Every
  sprite still costs a visibility test per frame (about 21k deposits on a map), which is cheap
  next to drawing them. Look for per-frame work elsewhere before adding culling of its own.
- Dev builds optimise every dependency (`[profile.dev.package."*"]` in `Cargo.toml`): Bevy at
  opt-level 0 runs far below frame rate, which makes debug builds useless for judging
  performance. The game's own code stays at 0, so time it with `--release` when it matters.
- Sprites are drawn with nearest sampling (`ImagePlugin::default_nearest()` in `lib.rs`). Baked
  PNGs already hold exact palette colours, so any filtering or mipmapping would blur them.
- UI colours come from the art's palette (`tools/art-rig/palette.hex`) as exact `srgb_u8`
  constants; a `menu.rs` test checks each one is on it. Mixing in off-palette colours is what made
  the old menu look apart from the sprites.
- The menu sets `UiScale` and zooms the camera, and both outlast it unless something undoes
  them: `menu.rs` resets `UiScale` when the menu closes, and `camera.rs` resets the camera when
  a run starts. A new screen that changes either must do the same.
- Nothing Nano-Banana-Pro-specific has been learned yet. Add findings here as the illustration
  process above gets used for real (prompt phrasings that work, where it needs re-rolls, etc.).
<!-- Things learned while working on this app. If one turns out to be general, propose moving it to docs/. -->
