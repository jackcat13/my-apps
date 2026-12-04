# german-teacher

Context for agents working in `apps/german-teacher/`. The shared rules in the root `AGENTS.md`
and `docs/` apply too; this file only adds what's specific to this app.

## Purpose

Endless German-English vocabulary drill: a level picker (CEFR A1-C2) leads to a Drill screen
that keeps drawing random word prompts in either direction until the learner stops. For the
user only, run locally. No settings, stats or history screens; mastery tracking is session-only
and resets on restart.

## Kind and stack

- Kind: gui, also built for `wasm32-unknown-unknown` (browser)
- Stack guide: `docs/stacks/gui.md`, plus `docs/stacks/wasm.md` for the browser build
- Deviations from `docs/stack.md` and why: `rand` (0.10.4) is added for weighted-random prompt
  selection and direction choice. `docs/stack.md` doesn't prescribe an RNG crate yet — this is
  the first app in the repo that needs one; `rand` isn't banned in `deny.toml`/`clippy.toml`.
- `eframe` is pinned to `0.37.0` (matching `design-system`'s `egui = "0.37"`) and built without
  its default `accesskit` feature, mirroring `apps/life-dashboard`'s workaround for the
  unmaintained `zbus`/`zvariant` RUSTSEC chain `accesskit` pulls in on Linux.
- This is also the first wasm app in the repo (`docs/stacks/wasm.md`, written alongside this
  app). `eframe`'s desktop-only features (`system_fonts`, `wayland`, `x11`) are native-only
  dependencies (`[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`); the wasm32 build
  adds `wasm-bindgen`, `wasm-bindgen-futures`, `web-sys`, `console_error_panic_hook`,
  `tracing-wasm`, and `getrandom` (`wasm_js` feature, for `rand`'s RNG backend — see that guide's
  "Pitfalls" for why it's in `cargo-machete`'s ignore list).

## Architecture

`main.rs` sets up tracing and calls `german_teacher::run()`, which loads the embedded vocabulary
(`vocab::load`) and opens a single `eframe`/`egui` window (`app::App`). This is native-only
(`#[cfg(not(target_arch = "wasm32"))]`); the shared `new_app()` in `lib.rs` that builds `App` is
also called by `web::WebHandle::start()`, the `wasm32` entry point the browser build's
`index.html` drives (`docs/stacks/wasm.md`).

- `vocab`: domain data. `Level` (A1-C2), `Gender` (der/die/das), `VocabularyEntry` (German
  headword, English translations, level, optional gender), loaded from `src/data/vocabulary.json`
  (embedded via `include_str!`) and given a synthetic `id` in file order at load time.
- `drill`: pure game logic, kept free of `eframe`/`egui` so it's unit-testable without a display.
  `Mastery` tracks session-only `(times_wrong, last_seen_tick)` per entry id. `Drill` draws a
  weighted-random `Prompt` (weight `1 + times_wrong`, excluding the last-shown word unless it's
  the only eligible one) with a random `Direction`, and judges an `Answer`: umlaut/case
  insensitive, plus a definite-article check for `EnToDe` when the entry has a `Gender`.
- `app`: the `eframe::App` shell. Owns the vocabulary, the `Mastery` map (created once at
  startup, survives a Drill stop/restart but not an app restart) and a `Screen` that switches
  between the level picker and the Drill screen.
- `ui::level_picker`: a stateless free function rendering the 2x3 level grid; tiles for
  zero-word levels are disabled via `egui`'s own `add_enabled_ui`, not hand-rolled.
- `ui::drill_screen`: the `DrillScreen` struct (current `Drill`, in-progress answer, last
  `Outcome`) and its card UI, tinted via `ColorRole::Success`/`Danger` once judged.

Keyboard operability (Tab order, Enter/Space activation, disabled-tile greying) relies entirely
on `egui`'s defaults; the only custom behavior is the Drill screen's answer field treating Enter
as Submit before an `Outcome` is shown and as Next afterward.

## Commands

```bash
cargo run                        # from apps/german-teacher/: native desktop build
trunk serve                       # from apps/german-teacher/: browser build, live at the printed localhost URL
just check apps/german-teacher  # from the repo root: the full gate, what CI runs

# from the repo root (needs ../../crates/design-system in the build context):
docker build -f apps/german-teacher/Dockerfile -t german-teacher-web .
docker run --rm -p 8080:80 german-teacher-web   # open http://localhost:8080
```

## Deployment

`.github/workflows/publish-german-teacher.yml` builds the image (the same `Dockerfile` as above,
multi-arch: `linux/amd64` + `linux/arm64`) and pushes it to Docker Hub as
`<DOCKERHUB_USERNAME>/german-teacher` (the account name comes from the `DOCKERHUB_USERNAME`
secret, not a literal in the workflow), tagged `latest` and with the short commit SHA. It's a
separate workflow from `ci.yml`
(`docs/workflows/ci.md`: deployment is out of the quality gate's scope), triggered by a push to
`main` touching `apps/german-teacher/` or `crates/design-system/`, or by hand
(`workflow_dispatch`). It needs two repo secrets that aren't set by this change and must be added
by hand (Settings → Secrets and variables → Actions, or `gh secret set`): `DOCKERHUB_USERNAME` and
`DOCKERHUB_TOKEN` (a Docker Hub access token — Account Settings → Security on hub.docker.com —
not the account password).

## Quality settings

- `ci.env`: `TARGETS="wasm32-unknown-unknown"` — adds the wasm32 clippy pass (defaults otherwise:
  `--all-features`, no system packages). `trunk build`/`trunk serve` aren't part of the automated
  gate (`docs/stacks/wasm.md`); run them yourself after touching `lib.rs`, `web.rs`, `index.html`
  or `Trunk.toml`.
- `ci.sh`: none
- Opt-in crate-root lints (`indexing_slicing`, `arithmetic_side_effects`): none. Required if this
  app parses untrusted input (docs/workflows/quality.md).

## Notes and pitfalls

<!-- Things learned while working on this app. If one turns out to be general, propose moving it to docs/. -->

- `src/data/vocabulary.json` is real vocabulary, not hand-curated: A1/A2/B1 headwords come from
  the `ilkermeliksitki/goethe-institute-wordlist` GitHub repo's CEFR wordlists (license on that
  repo isn't explicit — revisit if this app is ever redistributed), cross-referenced against
  kaikki.org's German Wiktextract dump for real translations and noun gender. No redistributable
  CEFR-tagged B2-C2 wordlist was found, so those three levels use a hand-picked proxy headword
  list instead, with translations/gender still pulled from the same kaikki cross-reference (not
  invented). 4233 entries total (A1=607, A2=1025, B1=2505, B2=31, C1=29, C2=36).
- `Dockerfile` (repo-root build context, see Commands): builds the wasm bundle and serves it from
  nginx. Two things that don't work in a plain `rust:*-slim-bookworm` builder image, found while
  making this: `cargo install trunk` compiles trunk from source and its link step gets
  OOM-killed under typical Docker build memory limits (trunk pulls in a lot — an embedded web
  server, a file watcher, an HTML/JS minifier), so the Dockerfile instead downloads the
  `trunk-rs/trunk` GitHub release's prebuilt musl binary for `$TARGETARCH`, matching the version
  pinned in the root `tools.txt`; and that binary (and the `wasm-bindgen`/`wasm-opt` binaries
  trunk itself then downloads) needs a newer glibc than bookworm ships, hence `-slim-trixie`
  instead of `-slim-bookworm` for the builder stage.
- The builder stage is pinned to `--platform=$BUILDPLATFORM`: its output (a `trunk`-built wasm32
  bundle) is architecture-independent, so there's no reason to let buildx run the Rust compile
  under QEMU emulation for the `arm64` leg of the multi-arch build — that emulation was the
  reason a push to Docker Hub took ~30 minutes. Only the final `nginx:alpine` stage varies by
  target platform now, which is cheap (it just copies static files in). `trunk`'s own prebuilt
  binary is picked by `$BUILDARCH` (the runner's real arch), not `$TARGETARCH`, since it has to
  run on the build host, not the target platform.
