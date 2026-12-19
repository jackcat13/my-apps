"""Forest trees: the woodline wood is cut from. Static, four variants, about 4 m tall.

The forest is dead or dying (docs/design.md): dark moss crowns, black bark, one bare snag. Each
tree stands on one 1 m nav cell (``nav::Footprint::cell``) with its trunk on the cell's centre;
crowns spill over the neighbours, which is what makes a woodline read as a wall.
"""

from __future__ import annotations

import math
import random
from pathlib import Path

import bpy
from mathutils import Vector

from .. import mesh, props, render, sheet

NAME = "trees"
OUTPUT = "assets/images/world/trees.png"
ROOT = {"root": 1.0}
RIGID = mesh.rigid("root")
UP = (1.0, 0.0, 0.0)  # vertical tubes: measure their second radius along +X
BARK, LEAVES, NEEDLES = range(3)


def materials() -> list[bpy.types.Material]:
    return [
        props.shade("tree_bark", [(0.0, "void"), (0.15, "void2"), (0.45, "earth0"), (0.75, "earth1")], "earth3"),
        props.shade("tree_leaves", [(0.0, "void2"), (0.15, "moss0"), (0.45, "moss1"), (0.75, "moss2")], "purple5", 0.35),
        props.shade("tree_needles", [(0.0, "void"), (0.15, "void2"), (0.45, "moss0"), (0.75, "moss1")], "purple4", 0.35),
    ]


def _trunk(b: mesh.Body, rng: random.Random, height: float, base: float) -> list[Vector]:
    lean = Vector((rng.uniform(-0.12, 0.12), rng.uniform(-0.12, 0.12), 0.0))
    path = [Vector((0, 0, -0.05)), Vector((0, 0, 0.4)), Vector((0, 0, height * 0.55)) + lean * 0.5, Vector((0, 0, height)) + lean]
    b.tube(path, [base * 1.35, base, base * 0.8, base * 0.55], material=BARK, weights=RIGID, segments=10, up=UP, caps=("flat", "round"))
    for k in range(4):  # flared roots
        a = k * math.pi / 2 + rng.uniform(-0.4, 0.4)
        out = Vector((math.cos(a), math.sin(a), 0.0))
        b.tube([Vector((0, 0, 0.35)), out * base * 1.8 + Vector((0, 0, 0.05)), out * base * 2.8], [base * 0.5, base * 0.35, 0.02], material=BARK, weights=RIGID, segments=6, caps=("flat", "point"))
    return path


def broadleaf(seed: int) -> mesh.Body:
    rng = random.Random(seed)
    b = mesh.Body()
    height = rng.uniform(2.2, 2.6)
    top = _trunk(b, rng, height, 0.17)[-1]
    centre = top + Vector((0, 0, 0.75))
    for k in range(3):  # limbs into the crown
        a = k * 2 * math.pi / 3 + rng.uniform(-0.5, 0.5)
        tip = centre + Vector((math.cos(a) * 0.6, math.sin(a) * 0.6, rng.uniform(-0.1, 0.3)))
        b.tube([top - Vector((0, 0, 0.5)), top.lerp(tip, 0.5), tip], [0.08, 0.05, 0.02], material=BARK, weights=RIGID, segments=6)
    for _ in range(rng.randint(7, 9)):
        a = rng.uniform(0, 2 * math.pi)
        r = rng.uniform(0.2, 0.75)
        c = centre + Vector((math.cos(a) * r, math.sin(a) * r, rng.uniform(-0.35, 0.55)))
        size = rng.uniform(0.45, 0.65)
        b.ellipsoid(c, (size, size, size * 0.75), material=LEAVES, weights=ROOT, segments=10, rings=6, smooth=False)
    return b


def pine(seed: int) -> mesh.Body:
    rng = random.Random(seed)
    b = mesh.Body()
    _trunk(b, rng, 3.9, 0.13)
    z, radius = 0.9, 0.95
    for _ in range(4):
        h = 1.25
        b.tube([(0, 0, z), (0, 0, z + h)], [(radius, radius), 0.04], material=NEEDLES, weights=RIGID, segments=9, up=UP, caps=("flat", "point"), smooth=False)
        z += h * 0.62
        radius *= 0.76
    return b


def snag(seed: int) -> mesh.Body:
    """A dead tree: bare forked limbs, no crown."""
    rng = random.Random(seed)
    b = mesh.Body()
    path = _trunk(b, rng, 3.1, 0.16)
    for k in range(6):
        base = path[1].lerp(path[3], 0.35 + 0.12 * k)
        a = k * 2.4 + rng.uniform(-0.3, 0.3)
        out = Vector((math.cos(a), math.sin(a), 0.0))
        reach = rng.uniform(0.6, 1.0) * (1.1 - 0.1 * k)
        mid = base + out * reach * 0.5 + Vector((0, 0, reach * 0.35))
        tip = base + out * reach + Vector((0, 0, reach * 0.9))
        b.tube([base, mid, tip], [0.06, 0.035, 0.005], material=BARK, weights=RIGID, segments=6, caps=("flat", "point"))
        twig = mid + (out + Vector((0, 0, 1.4))).normalized() * 0.4 + Vector((rng.uniform(-0.15, 0.15), rng.uniform(-0.15, 0.15), 0))
        b.tube([mid, twig], [0.025, 0.004], material=BARK, weights=RIGID, segments=5, caps=("flat", "point"))
    return b


VARIANTS = [("oak_a", broadleaf, 3), ("oak_b", broadleaf, 11), ("pine", pine, 5), ("snag", snag, 7)]

SHEET = sheet.SheetSpec(
    canvas=(192, 224),
    origin=(96, 184),
    directions=1,
    vote=render.Vote(coverage=0.45, weights={"purple5": 1.5, "purple4": 1.5, "earth3": 1.5}),
    outline="void",
)


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    mats: list[bpy.types.Material] = []

    def make(name: str, kind, seed: int):
        def build() -> list[bpy.types.Object]:
            if not mats:
                mats.extend(materials())
            return [kind(seed).build(f"tree_{name}", mats)]

        return build

    props.bake(NAME, OUTPUT, [(name, make(name, kind, seed)) for name, kind, seed in VARIANTS], SHEET, app_dir, cache, save_blend)
