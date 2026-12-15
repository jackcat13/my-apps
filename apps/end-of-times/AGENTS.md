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
- Design reference: `apps/end-of-times/docs/design.md` (locked decisions, art direction, open
  threads).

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

Art (static sprites and backgrounds) is produced **manually with Nano Banana Pro** (Google's
Gemini image model), not by a script. There is no `tools/gen-assets/` anymore: an earlier local
pipeline (Stable Diffusion XL + a pixel-art LoRA, run through `diffusers` on-device) was tried
and dropped — it faked pixel art by pixelating genuinely blurry diffusion output, which left
noisy/antialiased edges no post-process fully fixed. See git history on this file for that
pipeline if it's ever worth revisiting.

- **Where:** the Gemini app (gemini.google.com, or its desktop/mobile app), Nano Banana Pro
  image generation, under a **Google AI Pro or Ultra subscription** (flat monthly fee).
  Deliberately *not* the Gemini API, `gemini-cli`, or an MCP connector: Google bills those
  pay-as-you-go, separately from the subscription (subscription plan benefits only apply inside
  the AI Studio/Gemini app web UI, per Google's own docs) — wiring this back into a script would
  reintroduce open-ended per-call cost, which is exactly what moving off the local pipeline was
  meant to avoid. Don't script this without first agreeing an explicit Cloud Billing budget cap
  with the user.
- **Process:** describe the subject, reusing `apps/end-of-times/docs/design.md`'s "Art direction"
  wording so every asset reads as one game. Generate every asset for this app in the *same*
  chat thread, not a fresh one per asset — Gemini uses that shared context to keep assets
  stylistically related, and it's what makes variants (below) work. Iterate by chatting ("make
  it darker", "simplify the silhouette") until the result reads well. Use the `sprite-prompt`
  skill to draft the prompt text itself — it enforces reusing the exact wording of prior
  approved assets instead of letting phrasing drift between them, and logs each approved
  prompt to `assets/images/generated/PROMPTS.md` (the nearest thing to a seed/prompt file now
  that generation is manual).
- **Variants** (e.g. different monster colors per tier): ask for a recolor of the
  already-approved image in the same thread, rather than a fresh prompt — reusing the approved
  image is what keeps a variant recognizably the same creature instead of a different one, and
  is Nano Banana Pro's actual strength over the old pipeline.
- **Transparency:** the model doesn't output a transparent PNG directly. Generate on a plain
  single-color background and key it out afterward by hand (any image editor's background
  removal/magic-wand tool) — keep this step manual too, there's no script for it.
- Save the result to `assets/images/generated/<asset>.png` and commit it like any other asset,
  same as before.

## Monster sprite facing

The enemy currently renders as one of 8 static, pre-rendered compass-direction poses — not an
animated walk cycle. `src/world.rs`'s `update_enemy_facing_sprite` buckets the enemy's current
movement direction (always straight toward the building, per `run::move_enemies`) into one of 8
45-degree sectors and swaps `Sprite.image` to the matching file in
`assets/images/generated/monster_directions/` (`monster_grunt_{n,ne,e,se,s,sw,w,nw}.png`), only
reloading when the sector actually changes (tracked by the `EnemyFacing` component).

These 8 images were produced freehand in the Gemini app (not via the `sprite-prompt` skill) by
asking Nano Banana Pro for an 8-direction sprite sheet and splitting it into individual files;
no prompt is logged for them in `PROMPTS.md` since they weren't drafted through that skill's
flow. Their art style (detailed anatomy, painterly shading) deliberately does not match
`docs/design.md`'s documented near-black-silhouette monster look — that's a gameplay-sprite
exception the main-menu/background art direction doesn't apply to; don't "fix" this by editing
`docs/design.md` without asking first.

Per-direction poses are static; there's no walk-cycle animation yet (each direction still shows
only one frame while moving). `assets/images/generated/monster_grunt_walk.png` is an orphaned
leftover from an earlier walk-cycle-sheet approach (`TextureAtlasLayout`-based frame cycling,
since removed from `world.rs`) and is not currently loaded by any code — revisit it if/when
per-direction walk animation is actually built.

## Main building art

`assets/images/generated/main_building.png` (loaded by `world.rs`'s `apply_building_sprite`, the
`MainBuilding`/"town center" sprite) is a gothic haunted-house illustration the user supplied
directly, replacing an earlier plain stone-tower asset. Like the `monster_directions` art above,
it wasn't drafted through the `sprite-prompt` skill, so no prompt is logged in `PROMPTS.md`.
Downscaled to 512px on its long edge and had its already-transparent background's stray
low-alpha noise (webp compression artifacts) zeroed out before committing — both done
programmatically, not through the manual Gemini-app process `## Asset generation` above
describes, since this image didn't come from that pipeline.

## UI fonts

- `assets/fonts/PressStart2P-Regular.ttf` — the menu's pixel-style UI font (title and button
  labels), chosen to match the pixel-art backgrounds; Bevy's built-in default font reads as
  generic/inconsistent next to them. "Press Start 2P" by The Press Start 2P Project Authors,
  SIL Open Font License 1.1, downloaded from Google Fonts' public GitHub repo
  (`github.com/google/fonts`, `ofl/pressstart2p/`). `assets/fonts/OFL.txt` is its license text,
  kept alongside the font as the OFL requires. Not generated like the image assets above since
  a pixel *font* with full glyph coverage isn't something the image-generation process above
  reliably produces; an existing open, permissively-licensed one was reused instead.
  Because the font is dense/blocky per pixel, UI text using it runs noticeably smaller than
  the same text would in a normal font (e.g. the title is 32px, button labels 14px).

## Verification

AI agents must not run the application (`cargo run`, launching the built binary, the `run`
skill, or any simulator/screenshot tooling) to verify a change. The game needs a window, GPU
and audio device, and running it would require granting an agent broad access to the machine —
not something to do automatically. Verify with `just check apps/end-of-times`, headless tests
under `MinimalPlugins` (see Architecture above), and code review instead; if visual/gameplay
confirmation is actually needed, ask the user to run it and report back.

## Notes and pitfalls

- Nothing Nano-Banana-Pro-specific has been learned yet — add findings here as the manual
  process above gets used for real (prompt phrasings that work, where it needs re-rolls, etc.).
  Earlier notes about LoRA framing bias, CLIP color overrides, and distant-subject placement
  were specific to the dropped local SDXL+LoRA pipeline; see git history on this file if that's
  ever relevant again.
<!-- Things learned while working on this app. If one turns out to be general, propose moving it to docs/. -->
