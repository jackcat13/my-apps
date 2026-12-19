"""Ore nodes: stone, coal, copper, iron and gold. Static, one sprite per kind, about 1 m across.

Each node is a heap of faceted rock on one 1 m nav cell, centred on it. Stone is bare rock; the
others show their ore as chunks set into the rock, each in its own colour so a vein reads at a
glance (docs/design.md keeps warm colours rare, so only copper and gold use the ember ramp).
"""

from __future__ import annotations

import math
import random
from pathlib import Path

import bpy
from mathutils import Vector

from .. import mesh, props, render, sheet

NAME = "ores"
OUTPUT = "assets/images/world/ores.png"
ROOT = {"root": 1.0}
ROCK, DARK_ROCK, IRON, COPPER, GOLD, COAL = range(6)


def materials() -> list[bpy.types.Material]:
    return [
        props.shade("ore_rock", [(0.0, "purple0"), (0.15, "purple1"), (0.45, "purple3"), (0.75, "purple4")], "purple6"),
        props.shade("ore_dark_rock", [(0.0, "void"), (0.15, "void2"), (0.45, "purple0"), (0.75, "purple1")], "purple3"),
        props.shade("ore_iron", [(0.0, "earth1"), (0.15, "earth2"), (0.45, "earth4"), (0.75, "earth5")], "earth5"),
        props.shade("ore_copper", [(0.0, "ember0"), (0.15, "ember0"), (0.45, "ember1"), (0.75, "ember2")], "ember3"),
        props.shade("ore_gold", [(0.0, "ember1"), (0.15, "ember2"), (0.45, "ember4"), (0.75, "ember5")], "ember5"),
        props.shade("ore_coal", [(0.0, "void"), (0.15, "void"), (0.45, "void2"), (0.75, "purple2")], "purple5"),
    ]


def heap(seed: int, rock: int, ore: int | None, chunks: int) -> mesh.Body:
    rng = random.Random(seed)
    b = mesh.Body()
    stones = [(Vector((0.0, 0.0, 0.18)), (0.42, 0.38, 0.36))]
    for k in range(4):
        a = k * math.pi / 2 + rng.uniform(-0.5, 0.5)
        r = rng.uniform(0.22, 0.32)
        size = rng.uniform(0.18, 0.26)
        stones.append((Vector((math.cos(a) * r, math.sin(a) * r, size * 0.45)), (size, size * 0.9, size * 0.8)))
    for centre, radii in stones:
        b.ellipsoid(centre, radii, material=rock, weights=ROOT, segments=7, rings=4, smooth=False)
    if ore is not None:
        for _ in range(chunks):
            a = rng.uniform(0, 2 * math.pi)
            up = rng.uniform(0.15, 1.1)
            direction = Vector((math.cos(a) * math.cos(up), math.sin(a) * math.cos(up), math.sin(up)))
            centre = Vector((0.0, 0.0, 0.18)) + Vector((direction.x * 0.4, direction.y * 0.36, direction.z * 0.34))
            size = rng.uniform(0.07, 0.12)
            b.ellipsoid(centre, (size, size, size * 0.8), material=ore, weights=ROOT, segments=6, rings=4, smooth=False)
    return b


# Clip names are ``economy::ResourceKind::name`` in lower case: the game picks a sprite by kind.
VARIANTS = [
    ("stone", 2, ROCK, None, 0),
    ("coal", 4, DARK_ROCK, COAL, 9),
    ("copper", 6, ROCK, COPPER, 8),
    ("iron", 8, ROCK, IRON, 8),
    ("gold", 10, ROCK, GOLD, 7),
]

SHEET = sheet.SheetSpec(
    canvas=(96, 80),
    origin=(48, 56),
    directions=1,
    vote=render.Vote(coverage=0.45, weights={"ember5": 3.0, "ember4": 3.0, "ember2": 2.5, "ember1": 2.0, "earth5": 2.0, "earth4": 2.0, "purple2": 1.5}),
    outline="void",
)


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    mats: list[bpy.types.Material] = []

    def make(name: str, seed: int, rock: int, ore: int | None, chunks: int):
        def build() -> list[bpy.types.Object]:
            if not mats:
                mats.extend(materials())
            return [heap(seed, rock, ore, chunks).build(f"ore_{name}", mats)]

        return build

    props.bake(NAME, OUTPUT, [(v[0], make(*v)) for v in VARIANTS], SHEET, app_dir, cache, save_blend)
