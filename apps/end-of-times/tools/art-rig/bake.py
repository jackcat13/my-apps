"""Build, rig, animate and render End of Times assets with Blender, headless.

Run from anywhere (paths are resolved from this file):

    blender -b --factory-startup -P apps/end-of-times/tools/art-rig/bake.py -- grunt
    blender -b --factory-startup -P apps/end-of-times/tools/art-rig/bake.py -- all --save-blend

Each asset writes its PNG (and, for animated assets, a ``.atlas.ron`` manifest) under
``apps/end-of-times/assets/images/``, plus an enlarged preview sheet under ``.cache/preview/``.
``--save-blend`` also saves the generated scene (mesh, rig, Actions) to ``.cache/<asset>.blend``
for inspection in Blender; the scripts stay the source of truth.
"""

from __future__ import annotations

import argparse
import importlib
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
APP_DIR = HERE.parent.parent
CACHE = HERE / ".cache"
ASSETS = (
    "ground",
    "town_center",
    "town_center_middle_age",
    "grunt",
    "brute",
    "scavenger",
    "villager",
    "fighter",
    "trees",
    "ores",
    "farm",
    "camps",
    "barracks",
    "palisade",
    "cursors",
)

sys.dont_write_bytecode = True  # keep __pycache__ out of the repo
sys.path.insert(0, str(HERE))


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="bake.py", description=__doc__.splitlines()[0])
    parser.add_argument("asset", choices=(*ASSETS, "all"))
    parser.add_argument("--save-blend", action="store_true", help="also save .cache/<asset>.blend")
    args = parser.parse_args(argv)
    for name in ASSETS if args.asset == "all" else (args.asset,):
        start = time.perf_counter()
        module = importlib.import_module(f"eot.assets.{name}")
        module.bake(APP_DIR, CACHE, args.save_blend)
        print(f"[eot] {name} baked in {time.perf_counter() - start:.1f}s")
    return 0


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    sys.exit(main(argv))
