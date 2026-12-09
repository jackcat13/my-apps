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

## Architecture

- `main.rs` installs the repo's standard `tracing_subscriber`, then hands off to `lib.rs::run`.
- `run` builds a `bevy::app::App` with `DefaultPlugins` (window titled "End of Times",
  `LogPlugin` disabled — see Deviations above) and converts the returned `AppExit` into the
  `anyhow::Result<()>` the rest of the repo's apps expose.
- Game-specific resources and systems are registered by `configure(&mut App)`, kept separate
  from the plugin group so tests can run it under `MinimalPlugins` (headless: no window, GPU,
  or audio device) instead of `DefaultPlugins`.
- Design reference: `docs/new-game-design.md` (locked decisions, art direction, open threads).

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

## Asset generation

`tools/gen-assets/` is a local, open-source image-generation pipeline for this game's art,
replacing earlier hand-coded procedural placeholder art.

- **Model: Stable Diffusion XL base 1.0 + the `nerijs/pixel-art-xl` LoRA**, run locally through
  `diffusers` on the machine's own GPU (MPS on Apple Silicon). Both are open-weights and
  downloaded once from Hugging Face into the usual `~/.cache/huggingface` cache — no API key,
  no per-image cost, no external service.
- `requirements.txt` + a per-tool `.venv` (gitignored) hold the Python side; nothing here
  touches the Rust build or `just check`. Also local/open-weights: `rembg` (background
  removal, used for `--transparent` sprites — see below).
- `prompts.toml` holds one named prompt per asset under `[assets.<name>]`, plus a shared
  `[style]` prompt/negative-prompt pair. Keep the style wording aligned with
  `docs/new-game-design.md`'s "Art direction" section so every asset reads as one game.
  Add a new sprite by adding a new `[assets.<name>]` entry, not by hand-editing a one-off
  script. Generate at **1024x1024 or another SDXL bucket resolution** (e.g. 1344x768) —
  SDXL composes poorly below ~768px, producing garbled results; the `pixel_size` field (not
  the generation resolution) is what controls the blocky, low-res *look*. For a sprite meant
  to be transparent, describe a single centered subject ("one isolated object, nothing else
  in the scene") — the model reliably ignores instructions about background *color*
  (it keeps the style prompt's own palette), so don't rely on asking for a specific
  background to key out.
- `generate.py <asset>` generates one asset: SDXL+LoRA text-to-image, then post-processing
  (background removal via `rembg` for sprites generated with `--transparent`, a pixelation
  pass, and palette quantization) so raw diffusion output reads as clean pixel art rather
  than a blurry photo. Output goes to `assets/images/generated/<asset>.png`. `--list` shows
  the available asset keys; `--seed` makes a result reproducible.
- Regenerating an asset is a deliberate, reviewed step (new prompt, new seed), not part of
  `cargo build`: generated images are committed like any other asset.
- An asset can have named color/look variants under `[assets.<name>.variants.<variant>]`
  (just a `prompt` override; size/`pixel_size` stay the asset's own). Generate one with
  `generate.py <asset> --variant <variant>`; output goes to
  `assets/images/generated/<asset>_<variant>.png`, next to the asset's own default output.
  Use this for deliberate per-type variety (e.g. different monster colors for different
  enemy tiers), not as a way to walk back the base prompt's art direction.

## UI fonts

- `assets/fonts/PressStart2P-Regular.ttf` — the menu's pixel-style UI font (title and button
  labels), chosen to match the pixel-art backgrounds; Bevy's built-in default font reads as
  generic/inconsistent next to them. "Press Start 2P" by The Press Start 2P Project Authors,
  SIL Open Font License 1.1, downloaded from Google Fonts' public GitHub repo
  (`github.com/google/fonts`, `ofl/pressstart2p/`). `assets/fonts/OFL.txt` is its license text,
  kept alongside the font as the OFL requires. Not locally generated (unlike the image
  pipeline below) since a pixel *font* with full glyph coverage isn't something the SDXL/LoRA
  image pipeline can produce; an existing open, permissively-licensed one was reused instead.
  Because the font is dense/blocky per pixel, UI text using it runs noticeably smaller than
  the same text would in a normal font (e.g. the title is 32px, button labels 14px).

## Notes and pitfalls

- Even with "one isolated object, nothing else in the scene" in the prompt, the LoRA still
  has a strong bias toward multi-panel sprite sheets for some subjects (seen with buildings
  and wall segments) and toward over-tight crops that cut the subject off at the canvas edge.
  Fixes that worked: add `sprite sheet, tileset, multiple objects, grid layout, collage,
  cropped, cut off, out of frame` (etc.) to the negative prompt, and add explicit framing
  margin language ("centered in frame with empty margin around it, small enough to fit fully
  in frame, not cropped") to the asset's own prompt.
- The model also tends to override instructions about a *subject's* color (not just
  background color) with its own palette bias — a monster asked for "near-black silhouette"
  came out solid lavender on the first try. Front-loading the color instruction as the very
  first words of the prompt (before the style tags, ahead of CLIP's 77-token truncation) and
  stating it twice in different words fixed it.
- The model is unreliable at placing a small, clearly-distant secondary subject (e.g. monster
  silhouettes near the horizon) in a wide establishing shot that also has a distinct
  foreground subject. Across a dozen+ seeds and several phrasings ("tiny", "far away", "in the
  midground between the figure and the horizon, clearly smaller and further back") it either
  omits them, turns them into misread rock/tent shapes, crowds them close to the foreground
  subject instead of at a distance, or (with "tiny") collapses the whole composition into a
  single-subject icon layout. One seed got a convincing result once, but it wasn't
  reproducible by seed alone once the surrounding wording changed. `main_menu_background` was
  finalized without distant monsters for this reason — composition quality and night-scene
  mood were prioritized over including them.
<!-- Things learned while working on this app. If one turns out to be general, propose moving it to docs/. -->
