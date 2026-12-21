# 0007 — Warm worktree builds from the main checkout

- Status: Accepted
- Date: 2026-12-21

## Context
`AGENTS.md` rule 11 runs every task in its own git worktree, each with its own `target/` per
project (0001). A new worktree therefore rebuilt every dependency: `just check apps/end-of-times`
took 11 min 18 s from cold, most of it building Bevy several times over (clippy, coverage
instrumentation, docs). The main checkout already holds those builds.

Options weighed:
- **One shared `target-dir` or `build-dir`** for all checkouts: cargo locks it for each build, so
  parallel worktrees would wait on each other, which is what the worktrees are for. Already rejected
  in `.cargo/config.toml`.
- **sccache** as `RUSTC_WRAPPER`: content-addressed and parallel safe, but one more tool to pin and
  install, it cannot cache incremental builds of the project's own crates, and each worktree still
  writes its own full `target/` (about 32 GB for end-of-times).
- **Clone the main checkout's `target/` copy-on-write** into the new worktree.

## Decision
`scripts/warm-target.sh` (`just warm [project…]`) clones the main checkout's `target/` for each
project into the worktree with `cp -c` (APFS) or `cp --reflink=always` (btrfs/XFS). Rule 11 runs it
right after creating a worktree. It never overwrites an existing `target/`, and it never falls back
to a full copy: on a filesystem that cannot clone, the project just builds from scratch.

Cargo reuses every unit whose fingerprint still matches. Dependencies from the registry live at the
same paths in every checkout, so they match. The project's own crates do not (their paths changed)
and rebuild. Build scripts' absolute `OUT_DIR` paths are rewritten by cargo when a target directory
moves.

Measured on `apps/end-of-times` (Apple Silicon, APFS): the clone of 32 GB took 25 s with no
measurable change in free disk. `just check` then took 1 min 2 s, against 11 min 18 s cold,
recompiling only `end-of-times` itself.

## Consequences
- A new worktree is about as fast to check as the main checkout.
- Disk use grows only with what each worktree changes, not by a full `target/` per worktree.
- The cache is the main checkout's last build: the further `main` has moved since, the more
  rebuilds. Keep the main checkout's `target/` folders, and build there after pulling `main`.
- Cloning while a build runs in the main checkout can copy half-written files; cargo's
  fingerprints catch most of it, and deleting the worktree's `target/` and warming again fixes the
  rest.
- Helps local work only. CI keeps its own cache.
