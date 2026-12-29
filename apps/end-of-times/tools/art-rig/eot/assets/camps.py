"""The three camps villagers unload at, each on a 2 m square, and the staked ground they all start
from: a mining camp (a hide lean-to over a rock heap), a food storage (a thatched hut on stilts
among sacks and baskets) and a lumberjack camp (a thatched lean-to over stacked logs).

They are built from the first Town center's own materials and parts (``town_center.py``), so they
read as the same village. The game looks each clip up by name in ``src/art.rs``.
"""

from __future__ import annotations

import math
import random
from pathlib import Path

import bpy
from mathutils import Vector

from .. import mesh, props, render, sheet
from . import town_center as village
from .town_center import M_HIDE, M_LOG, M_STONE, M_THATCH, M_VOID, M_YARD, pole, roof_plane, rigid

NAME = "camps"
OUTPUT = "assets/images/world/camps.png"
HALF = 1.0
"""Half a camp's side: ``CAMP`` in ``src/balance.rs`` makes it 2 m."""


def yard(s: mesh.Solid, half: float) -> None:
    s.box((-half, -half, 0.0), (half, half, 0.04), M_YARD)


def staked_ground(half: float, mats: list[bpy.types.Material]) -> list[bpy.types.Object]:
    """A building not raised yet: trodden ground, corner posts of a frame, and timber laid ready."""
    s, b = mesh.Solid(), mesh.Body()
    yard(s, half * 0.95)
    h = half * 0.85
    for x, y, top in ((-h, h, 1.1), (h, h, 0.8), (-h, -h, 0.7), (h, -h, 0.45)):
        pole(b, [(x, y, 0.0), (x, y, top)], 0.07)
    pole(b, [(-h, -h, 0.62), (-h, h, 0.95)], 0.055)
    pole(b, [(-h, h, 0.98), (h, h, 0.72)], 0.055)
    for k in range(4):
        y = -h * 0.15 + 0.17 * (k % 3) - 0.17
        pole(b, [(-h * 0.6, y + 0.08 * (k // 3), 0.1 + 0.15 * (k // 3)), (h * 0.65, y + 0.12 * (k // 3), 0.1 + 0.15 * (k // 3))], 0.075)
    b.ellipsoid((h * 0.45, -h * 0.65, 0.09), (0.16, 0.14, 0.12), material=M_STONE, weights={}, segments=7, rings=4, smooth=False)
    b.ellipsoid((h * 0.15, -h * 0.75, 0.08), (0.13, 0.12, 0.1), material=M_STONE, weights={}, segments=7, rings=4, smooth=False)
    return [s.build("site_yard", mats), b.build("site_frame", mats)]


def _lean_to(s: mesh.Solid, b: mesh.Body, cover: int) -> None:
    """A roof on four posts, high towards the camera's right (+X) and low at the back."""
    x0, x1, y0, y1 = -0.85, 0.35, -0.8, 0.85
    low, high = 0.95, 1.5
    for x, y, top in ((x0, y0, low), (x0, y1, low), (x1, y0, high), (x1, y1, high)):
        pole(b, [(x, y, 0.0), (x, y, top)], 0.07)
    pole(b, [(x1, y0 - 0.15, high - 0.03), (x1, y1 + 0.12, high - 0.03)], 0.06)
    slope = (high - low) / (x1 - x0)
    left, right = x0 - 0.1, x1 + 0.22
    under = [(right, y0 - 0.15, high + 0.22 * slope), (right, y1 + 0.12, high + 0.22 * slope), (left, y1 + 0.12, low - 0.1 * slope), (left, y0 - 0.15, low - 0.1 * slope)]
    roof_plane(s, under, 0.12, cover)


def _basket(b: mesh.Body, x: float, y: float, r: float, h: float, heap: int) -> None:
    b.tube([(x, y, 0.03), (x, y, h)], [r * 0.75, r], material=M_THATCH, weights=rigid, segments=10, up=(1.0, 0.0, 0.0), caps=("flat", "flat"))
    b.ellipsoid((x, y, h), (r * 0.86, r * 0.86, r * 0.5), material=heap, weights={}, segments=8, rings=4, smooth=False)


def _tool(b: mesh.Body, foot: tuple[float, float, float], head: tuple[float, float, float], blade: float) -> None:
    """A long-handled tool leaning, a stone head across its top."""
    pole(b, [foot, head], 0.035)
    x, y, z = head
    b.tube([(x, y - blade, z - 0.06), (x, y, z), (x, y + blade, z - 0.06)], [0.02, 0.05, 0.02], material=M_STONE, weights=rigid, segments=6)


def mining_camp(mats: list[bpy.types.Material]) -> list[bpy.types.Object]:
    s, b = mesh.Solid(), mesh.Body()
    yard(s, HALF * 0.95)
    _lean_to(s, b, M_HIDE)
    rng = random.Random(5)
    for k in range(13):
        a = k * 2.4
        r = 0.09 * math.sqrt(k) * 1.35
        size = rng.uniform(0.15, 0.23)
        b.ellipsoid((-0.2 + r * math.cos(a), 0.1 + r * 1.3 * math.sin(a), 0.42 - 0.8 * r), (size, size * 0.9, size * 0.85), material=M_STONE, weights={}, segments=7, rings=4, smooth=False)
    _basket(b, 0.68, -0.6, 0.22, 0.34, M_STONE)
    _basket(b, 0.7, 0.62, 0.2, 0.32, M_STONE)
    _tool(b, (0.66, 0.02, 0.02), (0.4, -0.02, 1.0), 0.26)
    return [s.build("mining_solid", mats), b.build("mining", mats)]


def food_storage(mats: list[bpy.types.Material]) -> list[bpy.types.Object]:
    s, b = mesh.Solid(), mesh.Body()
    yard(s, HALF * 0.95)
    # The hut stands on stilts, out of reach of damp and rats.
    x0, x1, y0, y1 = -0.72, 0.42, -0.42, 0.72
    floor, wall = 0.42, 1.08
    for x in (x0, x1):
        for y in (y0, y1):
            pole(b, [(x, y, 0.0), (x, y, wall)], 0.075)
    s.box((x0 - 0.1, y0 - 0.1, floor - 0.08), (x1 + 0.1, y1 + 0.1, floor), M_LOG)
    s.box((x0, y0, floor), (x1, y1, wall), village.M_DAUB, skip="b")
    middle = (y0 + y1) / 2
    s.poly([(x1 + 0.02, middle - 0.2, floor), (x1 + 0.02, middle + 0.2, floor), (x1 + 0.02, middle + 0.2, wall - 0.08), (x1 + 0.02, middle - 0.2, wall - 0.08)], M_VOID, (1.0, 0.0, 0.0))
    top = Vector(((x0 + x1) / 2, middle, 1.78))
    over = 0.24
    rim = [Vector((x, y, wall - 0.08)) for x, y in ((x0 - over, y0 - over), (x1 + over, y0 - over), (x1 + over, y1 + over), (x0 - over, y1 + over))]
    for a, c in zip(rim, rim[1:] + rim[:1], strict=True):
        roof_plane(s, [a, c, top], 0.13)
    for corner in rim[:3]:
        village.straw_roll(b, corner + Vector((0, 0, 0.1)), top + Vector((0, 0, 0.12)), 0.07)
    for x, y, r in ((0.78, 0.35, 0.18), (0.76, 0.72, 0.2), (0.3, -0.76, 0.19)):
        b.ellipsoid((x, y, r * 0.9), (r, r * 0.9, r), material=M_HIDE, weights={}, segments=10, rings=6)
        b.ellipsoid((x, y, r * 1.95), (r * 0.35, r * 0.35, r * 0.25), material=M_HIDE, weights={}, segments=6, rings=4)
    _basket(b, 0.74, -0.7, 0.22, 0.32, village.M_CLOTH)
    _basket(b, -0.2, -0.76, 0.19, 0.28, M_YARD)
    return [s.build("food_solid", mats), b.build("food", mats)]


def lumberjack_camp(mats: list[bpy.types.Material]) -> list[bpy.types.Object]:
    s, b = mesh.Solid(), mesh.Body()
    yard(s, HALF * 0.95)
    _lean_to(s, b, M_THATCH)
    for row, count in enumerate((5, 4, 3)):
        for k in range(count):
            y, z = -0.5 + 0.25 * k + 0.125 * row, 0.15 + 0.215 * row
            b.tube([(-0.7, y, z), (0.52, y, z)], [0.12, 0.12], material=M_LOG, weights=rigid, segments=8, caps=("flat", "flat"))
            b.ellipsoid((0.52, y, z), (0.05, 0.085, 0.085), material=M_HIDE, weights={}, segments=8, rings=4)
    # A chopping block with the axe left in it.
    b.tube([(0.72, -0.6, 0.0), (0.72, -0.6, 0.32)], [0.2, 0.18], material=M_LOG, weights=rigid, segments=9, up=(1.0, 0.0, 0.0), caps=("flat", "flat"))
    pole(b, [(0.72, -0.62, 0.36), (0.62, -0.95, 0.78)], 0.03)
    b.ellipsoid((0.72, -0.6, 0.38), (0.035, 0.12, 0.09), material=M_STONE, weights={}, segments=6, rings=4, smooth=False)
    return [s.build("lumber_solid", mats), b.build("lumber", mats)]


SHEET = sheet.SheetSpec(
    canvas=(176, 160),
    origin=(88, 104),
    directions=1,
    vote=render.Vote(coverage=0.45, weights={"purple5": 1.6, "purple4": 1.3, "earth5": 1.3, "earth4": 1.3}),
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

    variants = [
        ("site", make(lambda m: staked_ground(HALF, m))),
        ("mining_camp", make(mining_camp)),
        ("food_storage", make(food_storage)),
        ("lumberjack_camp", make(lumberjack_camp)),
    ]
    props.bake(NAME, OUTPUT, variants, SHEET, app_dir, cache, save_blend)
