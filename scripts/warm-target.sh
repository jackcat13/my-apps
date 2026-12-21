#!/usr/bin/env bash
# Give a worktree a warm build: clone the main checkout's `target/` for each project, so the first
# cargo run in the worktree reuses every dependency instead of building it again. See
# docs/adr/0007-warm-worktree-builds.md.
#
#   scripts/warm-target.sh                     every project the main checkout has built
#   scripts/warm-target.sh apps/<name> ...     only these projects
#
# The clone is copy-on-write (APFS `cp -c`, or `cp --reflink=always` on btrfs/XFS): near instant,
# and it takes no disk until a file changes. A project is left alone, with a note, when:
# - this is the main checkout itself;
# - the project already has a `target/` here (never overwritten: delete it first to re-warm);
# - the main checkout has no `target/` for it;
# - the filesystem cannot clone: a full copy of tens of GB would cost more than building.
# Cargo then rebuilds only what differs: the project's own crates (their paths changed) and
# anything the worktree's Cargo.lock or toolchain changed.
set -euo pipefail
here=$(git rev-parse --show-toplevel)
cd "$here"
# shellcheck source=scripts/lib.sh
. scripts/lib.sh

# The main checkout is the first entry `git worktree list` prints.
main=$(git worktree list --porcelain | awk '/^worktree / { print substr($0, 10); exit }')
if [ "$(cd "$main" && pwd -P)" = "$(pwd -P)" ]; then
  echo "warm: this is the main checkout; nothing to warm"
  exit 0
fi

clone() {
  case "$(uname -s)" in
    Darwin) cp -c -R -p "$1" "$2" ;;
    *) cp --reflink=always -a "$1" "$2" ;;
  esac
}

# macOS ships bash 3.2: no mapfile.
if [ "$#" -eq 0 ]; then
  while IFS= read -r project; do set -- "$@" "$project"; done < <(all_projects)
fi

partial=""
trap 'if [ -n "$partial" ]; then rm -rf "$partial"; fi' EXIT

for project in "$@"; do
  project=${project%/}
  source="$main/$project/target"
  dest="$project/target"
  if [ ! -f "$project/Cargo.toml" ]; then
    echo "warm: no Cargo.toml in $project" >&2
    exit 2
  elif [ -e "$dest" ]; then
    echo "warm: $project already has a target/; left as is"
  elif [ ! -d "$source" ]; then
    echo "warm: the main checkout has not built $project; it builds from scratch"
  else
    # Clone next to the destination and rename once complete, so an interrupted clone never
    # leaves a half-copied target/ behind (the EXIT trap removes it).
    partial="$project/.target.warming.$$"
    if clone "$source" "$partial" 2>/dev/null; then
      mv "$partial" "$dest"
      echo "warm: $project: cloned the main checkout's target/"
    else
      echo "warm: $project: this filesystem cannot clone; it builds from scratch"
    fi
    rm -rf "$partial"
    partial=""
  fi
done
