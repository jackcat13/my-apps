"""The barracks, on a 3 m square: a low longhouse of stacked logs under a thatched gable, the
village's red banner by its door and a rack of spears and shields outside; and the staked ground
it starts from. Built from the first Town center's materials, like the camps."""

from __future__ import annotations

from pathlib import Path

import bpy

from .. import mesh, props, render, sheet
from . import camps
from . import town_center as village
from .town_center import M_BONE, M_CLOTH, M_HIDE, M_LOG, M_STONE, M_VOID, pole, rigid, roof_plane

NAME = "barracks"
OUTPUT = "assets/images/world/barracks.png"
HALF = 1.5
"""Half the barracks' side: ``BARRACKS`` in ``src/balance.rs`` makes it 3 m."""


def barracks(mats: list[bpy.types.Material]) -> list[bpy.types.Object]:
    s, b = mesh.Solid(), mesh.Body()
    camps.yard(s, HALF * 0.96)
    # The longhouse runs along Y at the back, its long wall and door on the yard (+X).
    x0, x1, y0, y1 = -1.3, 0.45, -1.2, 1.3
    wall, ridge = 1.05, 2.1
    s.box((x0, y0, 0.0), (x1, y1, wall), M_VOID, skip="b")
    courses = 6
    for k in range(courses):
        z = 0.1 + k * (wall - 0.12) / (courses - 1)
        jut = 0.12 if k % 2 else 0.04
        for a, c in (((x0 - jut, y0, z), (x1 + jut, y0, z)), ((x1, y0 - 0.16 + jut, z), (x1, y1 + 0.1, z))):
            b.tube([a, c], [0.1, 0.1], material=M_LOG, weights=rigid, segments=8, caps=("flat", "flat"))
    middle = (x0 + x1) / 2
    # The gable at the near end, boarded with hides, and the door in the long wall.
    s.poly([(x0, y0 - 0.03, wall), (x1, y0 - 0.03, wall), (middle, y0 - 0.03, ridge)], M_HIDE, (0.0, -1.0, 0.0))
    door0, door1 = -0.05, 0.55
    s.box((x1 + 0.04, door0, 0.0), (x1 + 0.13, door1, wall - 0.05), M_VOID, skip="b")
    for y in (door0 - 0.04, door1 + 0.04):
        pole(b, [(x1 + 0.13, y, 0.0), (x1 + 0.13, y, wall + 0.02)], 0.065)
    over = 0.28
    drop = over * (ridge - wall) / (middle - x0)
    for edge in (x0 - over, x1 + over):
        roof_plane(s, [(edge, y0 - 0.25, wall - drop + 0.05), (edge, y1 + 0.15, wall - drop + 0.05), (middle, y1 + 0.15, ridge), (middle, y0 - 0.25, ridge)], 0.16)
        inward = 1.0 if edge < middle else -1.0
        pole(b, [(edge, y0 - 0.28, wall - drop + 0.1), (middle + inward * 0.22, y0 - 0.28, ridge + 0.38)], 0.06, tip="point")
    b.tube([(middle, y0 - 0.22, ridge + 0.13), (middle, y1 + 0.15, ridge + 0.13)], [0.12, 0.12], material=M_HIDE, weights=rigid, segments=8)
    # The banner on its pole, at the corner of the yard.
    px, py = 1.2, -1.2
    pole(b, [(px, py, 0.0), (px, py, 2.1)], 0.055, tip="point")
    pole(b, [(px - 0.06, py - 0.03, 1.92), (px + 0.0, py + 0.6, 1.92)], 0.035)
    s.poly([(px + 0.04, py + 0.06, 1.9), (px + 0.04, py + 0.56, 1.9), (px + 0.04, py + 0.56, 1.15), (px + 0.04, py + 0.31, 0.95), (px + 0.04, py + 0.06, 1.15)], M_CLOTH, (1.0, 0.0, 0.0))
    # The spear rack, with two shields leaning on it.
    rx = 1.15
    for y in (0.35, 1.25):
        pole(b, [(rx, y, 0.0), (rx, y, 0.85)], 0.05)
    pole(b, [(rx, 0.27, 0.75), (rx, 1.33, 0.75)], 0.045)
    for y in (0.5, 0.72, 0.94, 1.14):
        pole(b, [(rx + 0.16, y, 0.03), (rx - 0.05, y, 1.25)], 0.03)
        b.tube([(rx - 0.05, y, 1.22), (rx - 0.06, y, 1.3), (rx - 0.1, y, 1.52)], [0.02, 0.05, 0.004], material=M_BONE, weights=rigid, segments=6, caps=("flat", "point"))
    for y, cover in ((0.55, M_CLOTH), (1.05, M_HIDE)):
        b.ellipsoid((rx + 0.2, y, 0.28), (0.05, 0.25, 0.25), material=cover, weights={}, segments=14, rings=6)
        b.ellipsoid((rx + 0.25, y, 0.28), (0.04, 0.07, 0.07), material=M_STONE, weights={}, segments=8, rings=4)
    return [s.build("barracks_solid", mats), b.build("barracks_parts", mats)]


SHEET = sheet.SheetSpec(
    canvas=(256, 208),
    origin=(128, 136),
    directions=1,
    vote=render.Vote(coverage=0.45, weights={"purple6": 2.0, "purple5": 1.6, "purple4": 1.3, "earth5": 1.3, "earth4": 1.3, "ember1": 1.5}),
    outline="void",
)


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    mats: list[bpy.types.Material] = []

    def make(stage):
        def build() -> list[bpy.types.Object]:
            if not mats:
                mats.extend(village.materials())
            return stage(mats)

        return build

    variants = [("site", make(lambda m: camps.staked_ground(HALF, m))), ("barracks", make(barracks))]
    props.bake(NAME, OUTPUT, variants, SHEET, app_dir, cache, save_blend)
