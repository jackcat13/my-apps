"""The Town center once Middle age is bought: the first age's village square (``town_center.py``),
rebuilt. The footprint, the yard, its fires, the doors and the two sheds stay where they were;
the hall now has a fieldstone ground floor, timber-framed walls above it and a steep shingle
gable, with a small watchtower rising behind.

It shares the first age's flames (``torch_flame.png``), which burn in the same places.
"""

from __future__ import annotations

from pathlib import Path

import bpy
from mathutils import Vector

from .. import mesh, toon
from . import town_center as village
from .town_center import FLOOR_Z, HALL_X, HALL_Y, M_CLOTH, M_DAUB, M_LOG, M_VOID, pole, roof_plane

NAME = "town_center_middle_age"
M_SHINGLE, M_MASONRY = 11, 12

STONE_Z = 1.95
"""Top of the stone ground floor, just over the doors."""
WALL_Z = 3.05
RIDGE_Z = 4.75
EAVE = 0.32
HEADROOM = 50
"""Extra canvas for the watchtower, in pixels."""
TOWER_X = (-2.45, -1.25)
TOWER_Y = (1.25, 2.45)
TOWER_Z = 5.35
"""The watchtower's floor; its roof stands on posts above."""

SHINGLE = {
    "moon": [
        ["void", "void", "void2", "void2", "purple0"],
        ["void", "void2", "purple0", "purple1", "purple2"],
        ["void", "purple0", "purple1", "purple2", "purple3"],
        ["void2", "purple1", "purple2", "purple3", "purple4"],
    ],
    "fire": village.STONE["fire"],
}


def shingle_material() -> bpy.types.Material:
    """Split shingles in staggered courses, each dropping a shadow on the one below it."""
    t = toon.Toon("shingle")
    uv = t.coords("UV")
    joint, tint = t.blocks(uv, 0.26, 0.24, 0.03)
    above = t.blocks(t.offset(uv, (0.0, village.LIP, 0.0)), 0.26, 0.24, 0.03)[0]
    level = t.math("ADD", 2.0, t.step(tint, 0.5))
    level = t.select(t.math("LESS_THAN", tint, 0.12), level, 1.0)
    level = t.select(t.step(tint, 0.9), level, 4.0)
    level = t.select(above, level, 1.0)
    level = t.select(joint, level, 0.0)
    return t.finish(village._surface(t, level, SHINGLE, village.WALL_FIRE_SCALE))


def materials() -> list[bpy.types.Material]:
    return [*village.materials(), shingle_material(), village.stone_material("masonry", (0.46, 0.26), 0.05, 0.5)]


def _framing(b: mesh.Body, place, span: float, z0: float, z1: float, bays: int) -> None:
    """Timber framing over one wall: sill, plate, posts and a brace leaning across each bay.
    ``place`` puts a point given its distance along the wall and its height."""
    for z in (z0, z1):
        pole(b, [place(-0.05, z), place(span + 0.05, z)], 0.075)
    for k in range(bays + 1):
        along = span * k / bays
        pole(b, [place(along, z0), place(along, z1)], 0.075)
    for k in range(bays):
        near, far = span * k / bays, span * (k + 1) / bays
        if k % 2 == 0:
            near, far = far, near
        pole(b, [place(near, z0 + 0.06), place(far, z1 - 0.06)], 0.05)


def _hall(s: mesh.Solid, b: mesh.Body) -> None:
    (x0, x1), (y0, y1) = HALL_X, HALL_Y
    s.box((x0, y0, FLOOR_Z), (x1, y1, STONE_Z), M_MASONRY, skip="bt")
    s.box((x0 - 0.05, y0 - 0.05, STONE_Z), (x1 + 0.05, y1 + 0.05, WALL_Z), M_DAUB, skip="b")
    front, side = y0 - 0.07, x1 + 0.07
    _framing(b, lambda along, z: (x0 + along, front, z), x1 - x0, STONE_Z + 0.05, WALL_Z - 0.03, 3)
    _framing(b, lambda along, z: (side, y0 + along, z), y1 - y0, STONE_Z + 0.05, WALL_Z - 0.03, 3)
    village.doorway(s, b, lambda along, out, z: (x1 - along, y0 - out, z), (0.0, -1.0, 0.0))
    village.doorway(s, b, lambda along, out, z: (x1 + out, y0 + along, z), (1.0, 0.0, 0.0))
    # The gable end on the square's right, framed like the walls, two dark windows under its peak.
    middle = (y0 + y1) / 2
    peak = RIDGE_Z - 0.05
    s.poly([(x1 + 0.05, y0 - 0.05, WALL_Z), (x1 + 0.05, y1 + 0.05, WALL_Z), (x1 + 0.05, middle, peak)], M_DAUB, (1.0, 0.0, 0.0))
    pole(b, [(side, middle, WALL_Z), (side, middle, peak)], 0.07)
    for sign in (-1.0, 1.0):
        pole(b, [(side, middle + sign * 0.62, WALL_Z), (side, middle + sign * 0.62, WALL_Z + 0.75)], 0.055)
    for y in (middle - 0.31, middle + 0.31):
        window = [(y - 0.13, WALL_Z + 0.25), (y + 0.13, WALL_Z + 0.25), (y + 0.13, WALL_Z + 0.62), (y - 0.13, WALL_Z + 0.62)]
        s.poly([(x1 + 0.08, wy, z) for wy, z in window], M_VOID, (1.0, 0.0, 0.0))
    # The roof: two steep slopes, their verge boards and a ridge beam.
    left, right = x0 - 0.15, x1 + EAVE
    drop = EAVE * (RIDGE_Z - WALL_Z) / (middle - y0)
    for sign in (-1.0, 1.0):
        eave = middle + sign * (middle - y0 + EAVE)
        low = WALL_Z - drop
        roof_plane(s, [(left, eave, low), (right, eave, low), (right, middle, RIDGE_Z), (left, middle, RIDGE_Z)], 0.13, M_SHINGLE)
        pole(b, [(right + 0.03, eave, low + 0.05), (right + 0.03, middle, RIDGE_Z + 0.06)], 0.07)
    pole(b, [(left - 0.1, middle, RIDGE_Z + 0.13), (right + 0.15, middle, RIDGE_Z + 0.13)], 0.085)


def _watchtower(s: mesh.Solid, b: mesh.Body) -> None:
    (x0, x1), (y0, y1) = TOWER_X, TOWER_Y
    s.box((x0, y0, STONE_Z), (x1, y1, TOWER_Z), M_DAUB, skip="b")
    front, side = y0 - 0.04, x1 + 0.04
    for low, high in ((3.3, 4.35), (4.35, TOWER_Z - 0.05)):
        _framing(b, lambda along, z: (x0 + along, front, z), x1 - x0, low, high, 1)
        _framing(b, lambda along, z: (side, y0 + along, z), y1 - y0, low, high, 1)
    # A jettied lookout: a plank floor, a rail all round and a pyramid roof on four posts.
    o, i = 0.2, 0.14
    s.box((x0 - o, y0 - o, TOWER_Z), (x1 + o, y1 + o, TOWER_Z + 0.12), M_LOG)
    corners = [(x0 - i, y0 - i), (x1 + i, y0 - i), (x1 + i, y1 + i), (x0 - i, y1 + i)]
    eave = TOWER_Z + 1.1
    for (ax, ay), (bx, by) in zip(corners, corners[1:] + corners[:1], strict=True):
        pole(b, [(ax, ay, TOWER_Z), (ax, ay, eave + 0.05)], 0.07)
        for z in (0.3, 0.52):
            pole(b, [(ax, ay, TOWER_Z + z), (bx, by, TOWER_Z + z)], 0.05)
    over = 0.34
    top = Vector(((x0 + x1) / 2, (y0 + y1) / 2, eave + 0.95))
    rim = [Vector((x, y, eave)) for x, y in ((x0 - over, y0 - over), (x1 + over, y0 - over), (x1 + over, y1 + over), (x0 - over, y1 + over))]
    for a, c in zip(rim, rim[1:] + rim[:1], strict=True):
        roof_plane(s, [a, c, top], 0.1, M_SHINGLE)
    pole(b, [top - Vector((0, 0, 0.1)), top + Vector((0, 0, 0.75))], 0.045, tip="point")
    z = top.z + 0.68
    s.poly([(top.x, top.y - 0.05, z), (top.x + 0.62, top.y - 0.05, z - 0.18), (top.x, top.y - 0.05, z - 0.36)], M_CLOTH, (0.0, -1.0, 0.0))


def building() -> tuple[list[bpy.types.Object], list[bpy.types.Object]]:
    """The same parts as ``town_center.building``: (shadow-casting parts, fires)."""
    mats = materials()
    solid, poles, burning = mesh.Solid(), mesh.Body(), mesh.Body()
    village.platform(solid)
    _hall(solid, poles)
    _watchtower(solid, poles)
    village.shed(solid, poles, lambda u, v, z: (u, v, z), M_SHINGLE, M_LOG)
    village.shed(solid, poles, lambda u, v, z: (-v, -u, z), M_SHINGLE, M_LOG)
    village.stores(poles)
    village.square(solid, poles)
    village.fires(burning)
    hearths = burning.build("fires", mats)
    hearths.visible_shadow = False
    return [solid.build(NAME, mats), poles.build("frame", mats)], [hearths]


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    village.bake_village(NAME, building, app_dir, cache, save_blend, HEADROOM)
