"""One metre of palisade: sharpened stakes lashed to rails. A section is drawn by how it joins its
neighbours: along X, along Y, or as a corner that meets walls on every side; ``site`` is a section
staked out but not raised yet."""

from __future__ import annotations

import random
from pathlib import Path

import bpy

from .. import mesh, props, render, sheet
from . import town_center as village
from .town_center import M_HIDE, M_LOG, pole, rigid

NAME = "palisade"
OUTPUT = "assets/images/world/palisade.png"
HALF = 0.5
"""Half a section's length: ``PALISADE`` in ``src/balance.rs`` makes it 1 m."""
STAKES = (-0.375, -0.125, 0.125, 0.375)
"""Where stakes stand along a section, so the spacing carries on into the next one."""
STAKE_RADIUS = 0.125
HEIGHT = 1.4


def _stake(b: mesh.Body, x: float, y: float, height: float) -> None:
    b.tube([(x, y, 0.0), (x, y, height - 0.28), (x, y, height)], [STAKE_RADIUS, STAKE_RADIUS * 0.92, 0.01], material=M_LOG, weights=rigid, segments=8, samples=3, up=(1.0, 0.0, 0.0), caps=("flat", "point"))


def _wall(b: mesh.Body, along_x: bool) -> None:
    rng = random.Random(7 if along_x else 11)
    for along in STAKES:
        x, y = (along, 0.0) if along_x else (0.0, along)
        _stake(b, x, y, HEIGHT + rng.uniform(-0.1, 0.08))
    out = STAKE_RADIUS + 0.02
    for z in (0.42, 0.95):
        ends = [(-HALF, -out, z), (HALF, -out, z)] if along_x else [(out, -HALF, z), (out, HALF, z)]
        b.tube(ends, [0.045, 0.045], material=M_HIDE, weights=rigid, segments=6)


def _corner(b: mesh.Body) -> None:
    """A stout post with stakes towards all four sides, so any bend, tee or end closes up."""
    b.tube([(0, 0, 0.0), (0, 0, HEIGHT - 0.12), (0, 0, HEIGHT + 0.2)], [0.18, 0.165, 0.01], material=M_LOG, weights=rigid, segments=9, samples=3, up=(1.0, 0.0, 0.0), caps=("flat", "point"))
    for x, y in ((0.36, 0.0), (-0.36, 0.0), (0.0, 0.36), (0.0, -0.36)):
        _stake(b, x, y, HEIGHT - 0.06)
    for z in (0.42, 0.95):
        b.tube([(0, 0, z - 0.06), (0, 0, z + 0.06)], [0.2, 0.2], material=M_HIDE, weights=rigid, segments=9, up=(1.0, 0.0, 0.0))


def _site(b: mesh.Body) -> None:
    _stake(b, -0.3, 0.3, 0.55)
    _stake(b, 0.3, -0.3, 0.4)
    for k in range(3):
        pole(b, [(-0.42, -0.2 + 0.18 * k, 0.09), (0.42, -0.1 + 0.18 * k, 0.09)], 0.075, tip="point")


SHEET = sheet.SheetSpec(
    canvas=(112, 112),
    origin=(56, 76),
    directions=1,
    vote=render.Vote(coverage=0.45, weights={"earth5": 1.4, "earth4": 1.2}),
    outline="void",
)


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    mats: list[bpy.types.Material] = []

    def make(name: str, part):
        def build() -> list[bpy.types.Object]:
            if not mats:
                mats.extend(village.materials())
            b = mesh.Body()
            part(b)
            return [b.build(f"palisade_{name}", mats)]

        return build

    variants = [("site", _site), ("along_x", lambda b: _wall(b, True)), ("along_y", lambda b: _wall(b, False)), ("corner", _corner)]
    props.bake(NAME, OUTPUT, [(name, make(name, part)) for name, part in variants], SHEET, app_dir, cache, save_blend)
