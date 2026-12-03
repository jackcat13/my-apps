# WASM / frontend apps

Decided with the first app of this kind: `german-teacher`, made to also run in a browser as a
second target alongside its native `eframe` desktop build (an `egui` GUI app with no backend,
database or subprocess needs — see that app's `AGENTS.md`). This guide covers an `eframe`/`egui`
app compiled to `wasm32-unknown-unknown`. A non-`egui` frontend (a `leptos`/`yew`/plain-DOM app,
or one that talks to a backend) hasn't been built here yet; revisit this guide rather than
assuming it generalizes.

## Stack

- **Same `eframe`/`egui` UI code as `docs/stacks/gui.md`.** There is no separate web UI crate:
  the native and `wasm32-unknown-unknown` builds share every module except the entry point.
- `wasm-bindgen` + `wasm-bindgen-futures` — the glue between Rust and the browser; generates the
  JS module the host page imports.
- `web-sys` — typed bindings to the DOM/Web APIs actually used (e.g. `HtmlCanvasElement`); add
  features only for the APIs the app calls.
- `console_error_panic_hook` — forwards a Rust panic to the browser console instead of a silent
  abort; call `set_once()` before anything else runs.
- `tracing-wasm` — a `tracing` subscriber that writes to the browser console, the wasm32
  counterpart of the native `tracing-subscriber` setup.
- `getrandom` with the `wasm_js` feature — `wasm32-unknown-unknown` has no OS RNG, so anything
  that needs randomness (directly, or transitively through `rand`) must enable this feature or
  panic at runtime. It's a feature-only dependency: nothing imports it by name, so list it in
  `[package.metadata.cargo-machete] ignored` (`cargo machete` would otherwise flag it as unused).
- `trunk` — builds and bundles the wasm app (runs `wasm-bindgen`, copies `index.html`, serves it
  for local dev). Pinned in `tools.txt`; `scripts/setup.sh` installs it like every other tool.

## Project layout

- `src/main.rs` — the native binary entry point only, `#[cfg(not(target_arch = "wasm32"))]`.
  Still has to compile on `wasm32-unknown-unknown` (CI's extra-target clippy pass builds
  `--bins`), so give it an empty `#[cfg(target_arch = "wasm32")] fn main() {}` — the browser
  never calls it.
- `src/lib.rs` — `run()` (native: builds `eframe::NativeOptions`, calls `eframe::run_native`) is
  `#[cfg(not(target_arch = "wasm32"))]`. A shared, target-agnostic `new_app()` builds the
  `eframe::App` value both entry points hand to their runner, so app construction isn't
  duplicated.
- `src/web.rs` — `#[cfg(target_arch = "wasm32")] pub mod web`, the browser entry point. A
  `#[wasm_bindgen]`-exported struct wrapping `eframe::WebRunner`, with an async `start(canvas)`
  method the host page's JS calls after `init()`. Not a `main`: wasm32 has no process to start,
  the host page drives the lifecycle.
- `index.html` + `Trunk.toml` at the project root (next to `Cargo.toml`) — the web build's entry
  point and config. `dist/` (trunk's output) is git-ignored repo-wide.
- Everything else (`app`, `drill`-style pure logic, `ui`, embedded data) is unchanged and
  unconditionally compiled for both targets.

## Patterns

- **One `Cargo.toml`, two targets, no feature flags for the split.** Native-only and
  wasm32-only dependencies go in `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` and
  `[target.'cfg(target_arch = "wasm32")'.dependencies]` rather than optional Cargo features
  behind an `--all-features` toggle. `eframe`'s desktop windowing features (`wayland`, `x11`,
  `system_fonts`) simply don't build for wasm32 — as target-specific dependency tables, cargo
  resolves each target's own dependency graph, so CI's `--all-features` clippy runs never try to
  build native-only crates for the wasm32 target (or vice versa). Put only what works on *both*
  targets (e.g. `eframe`'s `wgpu` rendering backend, which has a WebGPU/WebGL path) in the plain
  `[dependencies]` table.
- **`[lib] crate-type = ["cdylib", "rlib"]`**: `cdylib` is what `wasm-bindgen`/trunk need to
  produce the `.wasm` module; `rlib` keeps the crate usable as a normal Rust dependency (and lets
  the native binary link against it) on every other target.
- **Shared app construction.** `new_app()` in `lib.rs` loads data and builds the `eframe::App`
  value; both `run()` (native) and `web::WebHandle::start()` (wasm) call it and hand the result
  to their own runner (`eframe::run_native` vs. `eframe::WebRunner::start`). Don't duplicate
  startup logic per entry point.
- **Theme/token setup is identical on both targets**: call `Theme::signal_dark().apply(&cc.egui_ctx)`
  from the `CreationContext` closure either runner passes in, exactly as in `docs/stacks/gui.md`.

## `index.html` / `Trunk.toml`

Trunk needs a `<link data-trunk rel="rust" .../>` tag to know to build the Rust project; because
the project builds *and* exports an explicit `WebHandle` entry point (not an automatic `main`),
the page also needs its own `<script type="module">` that imports the generated JS and drives the
handle itself:

```html
<link data-trunk rel="rust" data-wasm-opt="z" data-target-name="<lib_name_with_underscores>" />
<canvas id="the_canvas_id"></canvas>
<script type="module">
  import init, { WebHandle } from "./<package-name-with-hyphens>.js";
  async function main() {
    await init();
    const handle = new WebHandle();
    await handle.start(document.getElementById("the_canvas_id"));
  }
  main();
</script>
```

- `data-target-name` is required whenever the project has both a `[[bin]]` and a library target
  (the usual app layout): without it, trunk errors with "found more than one target artifact".
  Give it the lib target's name (underscores, matches the crate name as a Rust identifier).
- The JS module trunk emits is named after the **package** name (hyphens kept, e.g.
  `german-teacher.js`), not the target name — the two can differ and the import path must match
  the package name.
- `Trunk.toml` sets `[build] filehash = false` so that JS filename stays stable across builds
  instead of getting a content hash suffix; otherwise the static `import` path above would go
  stale on every rebuild.

## Testing

- Pure logic is unit-tested exactly as in `docs/stacks/gui.md` — it's not behind any
  `target_arch` cfg, so `cargo test` covers it the same way on the host.
- The `web` module (wasm-only glue) isn't unit-tested: like the native `eframe::App` shell, it's
  verified by running the app (`trunk serve`, open the printed `localhost` URL) rather than in
  CI's test step, which only runs on the host target anyway.

## CI and tooling

- `ci.env`: `TARGETS="wasm32-unknown-unknown"` adds the wasm32 clippy pass described in
  `docs/workflows/ci.md` and `quality.md` (`clippy --target wasm32-unknown-unknown --lib --bins`).
  This is what actually catches "doesn't build for wasm" regressions in CI — `just check` does
  not run `trunk build`.
- Local verification that the browser build still works end-to-end is manual: `trunk build` (or
  `trunk serve` to also preview it) from the project folder. Not part of the automated gate; run
  it yourself after a change that touches `lib.rs`, `web.rs`, `index.html` or `Trunk.toml`.
- `trunk` is pinned in `tools.txt` and installed by `scripts/setup.sh` like every other tool.

## Pitfalls

- `cargo machete` flags `getrandom` as unused unless it's listed in
  `[package.metadata.cargo-machete] ignored` — nothing imports it by name, it only exists to pick
  `rand`'s wasm32 backend.
- `#[derive(Debug)]` on a `#[wasm_bindgen]` struct that holds an `eframe::WebRunner` fails:
  `WebRunner` isn't `Debug`. Either don't derive it there, or write a manual
  `impl std::fmt::Debug` (`missing_debug_implementations` is a repo-wide `warn`, escalated to an
  error by `-D warnings`, so it still needs *something*).
- A dependency enabled only through a Cargo feature that's gated to one target (e.g. `eframe`'s
  `wayland`/`x11`) must live in that target's own `[target.'cfg(...)'.dependencies]` table, not
  behind a same-named optional feature of this crate guarded by `#[cfg(feature = "...")]` — the
  CI gate always runs with `--all-features`, which would try to build it for the *other* target
  too and fail.
