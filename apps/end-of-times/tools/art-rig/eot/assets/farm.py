"""The farm: a 3 x 3 m plot of tilled rows. Static, two stages: a staked-out site, then the field.

The plot covers ``FARM_CELLS`` x ``FARM_CELLS`` nav cells (``src/economy.rs``) and is modelled
centred on the origin, square to the model X/Y axes as the nav grid is. The game draws it under
units, at ground level, since villagers walk onto it to work it.
"""

from __future__ import annotations

from pathlib import Path

import bpy

from .. import mesh, props, render, sheet

NAME = "farm"
OUTPUT = "assets/images/world/farm.png"
HALF = 1.5
"""Half the plot's side in metres: ``FARM_CELLS / 2``."""
ROOT = {"root": 1.0}
RIGID = mesh.rigid("root")
SOIL, RIDGE, CROP, WOOD = range(4)
ROWS = 5


def materials() -> list[bpy.types.Material]:
    return [
        props.shade("farm_soil", [(0.0, "earth0"), (0.15, "earth0"), (0.45, "earth1"), (0.75, "earth1")]),
        props.shade("farm_ridge", [(0.0, "earth0"), (0.15, "earth1"), (0.45, "earth2"), (0.75, "earth3")]),
        props.shade("farm_crop", [(0.0, "void2"), (0.15, "moss0"), (0.45, "moss1"), (0.75, "moss2")], "earth5"),
        props.shade("farm_wood", [(0.0, "void2"), (0.15, "earth1"), (0.45, "earth3"), (0.75, "earth4")], "earth5"),
    ]


def _bed(s: mesh.Solid, half: float) -> None:
    s.box((-half, -half, 0.0), (half, half, 0.03), SOIL)


def _stake(b: mesh.Body, x: float, y: float, height: float) -> None:
    b.tube([(x, y, 0.0), (x, y, height)], [0.035, 0.03], material=WOOD, weights=RIGID, segments=6, up=(1.0, 0.0, 0.0), caps=("flat", "point"))


def site(mats: list[bpy.types.Material]) -> list[bpy.types.Object]:
    """Staked corners, a cord between them and the first patch of turned earth."""
    s = mesh.Solid()
    s.box((-HALF * 0.9, -HALF * 0.9, 0.0), (-HALF * 0.05, HALF * 0.9, 0.025), SOIL)
    b = mesh.Body()
    corners = [(-HALF, -HALF), (HALF, -HALF), (HALF, HALF), (-HALF, HALF)]
    for x, y in corners:
        _stake(b, x * 0.97, y * 0.97, 0.5)
    for (x0, y0), (x1, y1) in zip(corners, corners[1:] + corners[:1], strict=True):
        b.tube([(x0 * 0.97, y0 * 0.97, 0.4), (x1 * 0.97, y1 * 0.97, 0.4)], [0.022, 0.022], material=WOOD, weights=RIGID, segments=4)
    for k in range(2):
        y = -HALF * 0.6 + k * HALF * 0.6
        b.tube([(-HALF * 0.85, y, 0.02), (-HALF * 0.1, y, 0.02)], [(0.12, 0.06), (0.12, 0.06)], material=RIDGE, weights=RIGID, segments=6)
    return [s.build("farm_site_bed", mats), b.build("farm_site", mats)]


def field(mats: list[bpy.types.Material]) -> list[bpy.types.Object]:
    """Ridged rows of low crops, the corner stakes kept."""
    s = mesh.Solid()
    _bed(s, HALF * 0.97)
    b = mesh.Body()
    for x, y in ((-HALF, -HALF), (HALF, -HALF), (HALF, HALF), (-HALF, HALF)):
        _stake(b, x * 0.97, y * 0.97, 0.45)
    pitch = 2 * HALF * 0.85 / ROWS
    for row in range(ROWS):
        y = -HALF * 0.85 + pitch * (row + 0.5)
        b.tube([(-HALF * 0.88, y, 0.02), (HALF * 0.88, y, 0.02)], [(0.16, 0.07), (0.16, 0.07)], material=RIDGE, weights=RIGID, segments=6)
        for k in range(6):
            x = -HALF * 0.75 + k * HALF * 0.3 + (0.05 if row % 2 else -0.05)
            b.ellipsoid((x, y, 0.16), (0.13, 0.12, 0.14), material=CROP, weights=ROOT, segments=7, rings=4, smooth=False)
    return [s.build("farm_field_bed", mats), b.build("farm_field", mats)]


SHEET = sheet.SheetSpec(
    canvas=(176, 112),
    origin=(88, 60),
    directions=1,
    vote=render.Vote(coverage=0.45, weights={"earth4": 1.5, "earth5": 1.5, "moss2": 1.3}),
    outline="void",
)


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    mats: list[bpy.types.Material] = []

    def make(stage):
        def build() -> list[bpy.types.Object]:
            if not mats:
                mats.extend(materials())
            return stage(mats)

        return build

    props.bake(NAME, OUTPUT, [("site", make(site)), ("field", make(field))], SHEET, app_dir, cache, save_blend)
