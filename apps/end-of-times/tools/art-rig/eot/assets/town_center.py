"""The Town center: a primitive settlement's heart, and what every run defends. A village square of
trodden earth round a campfire, on a low platform edged with fieldstone: a tall hall of daub under
a hipped thatch roof stands at the back, and an open thatched shed runs out from it down each side,
one for food, one for timber. Two torches light the square and a totem watches over it.
Deliberately early-age: no masonry walls, slate, glass or metal.

Three outputs, all drawn with the world origin at the centre of the building's footprint:

- ``town_center.png``: the building alone (y-sorted with the units in the game).
- ``town_center_ground.png``: what the building changes on the ground (its moon shadow, the
  light pools of its fires), drawn just above the ground tile and under every unit. It is
  rendered as the difference between the ground with and without the building, on the tile's
  own pixel grid, so it lines up with the tile exactly.
- ``torch_flame.png``: a looping flame animation the game draws over each torch and on the campfire.

``town_center.ron`` records the pixel origins and the flame positions for ``world.rs``.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Sequence
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

from .. import mesh, render, scene, sheet, toon
from . import ground

NAME = "town_center"
FLAME = "assets/images/world/torch_flame.png"

CANVAS = (560, 400)
ORIGIN = (280, 250)
"""Render area and the pixel corner the world origin lands on: room for the roof above and the
torch pools and moon shadow around. A taller building asks ``bake_village`` for headroom."""

# -- dimensions (metres) ------------------------------------------------------------------------
# The hall fills the back corner (-X, +Y: up the screen) and turns its -Y and +X walls to the
# square, which opens towards the camera (+X, -Y). The food shed runs from the hall along the -X
# side with its gable to the lower left; the timber shed mirrors it along +Y, to the lower right.

FOOTPRINT_HALF = 2.9
"""Half-width of the platform's square base: the building's footprint. ``run.rs`` mirrors it as
``BUILDING_FOOTPRINT_HALF_M`` for enemy contact."""
PLATFORM_TOP_HALF = 2.82
FLOOR_Z = 0.25

HALL_X = (-2.5, 0.1)
HALL_Y = (-0.1, 2.5)
WALL_Z = 2.35
HALL_EAVE = (0.4, 2.12)
"""How far the hall's roof hangs past its walls, and the height of the underside of its edge."""
RIDGE_HALF = 0.42
"""Half the length of the hall's ridge, which runs along X."""
RIDGE_Z = 4.35
HORN_Z = 0.85
"""How far the crossed poles at the ridge's ends stand above it."""

DOOR_FROM_CORNER = (0.5, 1.08)
"""Where each of the hall's two doorways starts and ends, from the corner on the square."""
DOOR_Z = 1.7

SHED_ACROSS = (-2.62, -0.95)
SHED_ALONG = (-2.72, -0.3)
SHED_EAVE_Z = 1.5
SHED_RIDGE_Z = 2.3
SHED_EAVE_OUT = 0.18

TORCHES = ((0.6, -0.6), (2.55, -0.25))
TORCH_Z = 1.45
"""Base of each torch flame: the top of its post."""
TORCH_POOL = 3.2
HEARTH = (1.35, -1.35)
HEARTH_FLAMES = ((-0.12, 0.12), (0.12, 0.02), (0.02, -0.12))
"""Where the campfire's flames burn, from its centre: back to front, as the game draws them."""
HEARTH_RADIUS = 0.5
HEARTH_POOL = 4.2
TOTEM = (0.3, -2.5)
TOTEM_Z = 2.5

HALL_THATCH = 0.2
SHED_THATCH = 0.17
"""Thickness of the thatch on each roof."""

DAUB_FIRE_SCALE = 24.0
"""The daub warms later than the timber framing it, so posts and wall stay apart."""
YARD_FIRE_SCALE = 5.5
"""The same for the yard, which holds the campfire."""
LIP = 0.04
"""Width (m) of the lit or shaded lip along a block's edge: about one pixel."""

KEY_STEPS = (0.1, 0.4, 0.8)
"""Moonlight bands: shadow, dim (+X walls), lit (-Y walls), bright (faces turned to the moon)."""
WALL_FIRE_SCALE = 14.0
"""Thatch, posts and hides need this much more light per firelight band (``Toon.warm_band``):
they stand so close to the torches that the ground's bands would wash them orange all over."""

SPRITE_VOTE = render.Vote(
    coverage=0.45,
    weights={"ember3": 3.0, "ember4": 3.0, "ember5": 3.0, "purple5": 1.6, "purple4": 1.3, "earth4": 1.3, "moss2": 1.2},
)

# -- materials ----------------------------------------------------------------------------------
# Every surface material works out a detail *level* per point (0 joint or crack, 1 shaded lip or
# dark grain, 2 dark block, 3 block, 4 lit lip), then looks its colour up in its family's table
# for the moonlight band, or the firelight band when a torch reaches it.

STONE = {
    "moon": [
        ["void", "void", "void2", "void2", "purple0"],
        ["void", "void2", "purple0", "purple1", "purple2"],
        ["void2", "purple1", "purple2", "purple3", "purple4"],
        ["void2", "purple2", "purple3", "purple4", "purple5"],
    ],
    "fire": [
        ["void2", "earth0", "earth1", "earth2", "earth3"],
        ["earth0", "earth1", "earth2", "earth3", "earth4"],
        ["earth1", "earth2", "earth3", "earth4", "earth5"],
        ["ember0", "ember1", "ember2", "ember3", "ember4"],
    ],
}
MOSS = {
    "moon": [
        ["void", "void", "void2", "moss0", "moss0"],
        ["void", "void2", "moss0", "moss0", "moss1"],
        ["void2", "moss0", "moss1", "moss1", "moss2"],
        ["void2", "moss0", "moss1", "moss2", "moss2"],
    ],
    "fire": STONE["fire"],
}
WOOD_FIRE = [
    ["void2", "earth1", "earth2", "earth3", "earth4"],
    ["earth0", "earth2", "earth3", "earth4", "earth5"],
    ["earth1", "earth3", "earth4", "earth5", "ember4"],
    ["ember0", "ember2", "ember3", "ember4", "ember5"],
]
"""Firelight on timber, straw and cloth alike."""
THATCHING = {
    "moon": [
        ["void", "void2", "earth0", "earth1", "earth2"],
        ["earth0", "earth1", "earth2", "earth3", "earth4"],
        ["earth0", "earth2", "earth3", "earth4", "earth5"],
        ["earth1", "earth2", "earth4", "earth5", "earth5"],
    ],
    "fire": WOOD_FIRE,
}
DAUB = {
    "moon": [
        ["void", "void2", "purple0", "purple0", "purple1"],
        ["void2", "purple0", "purple1", "purple2", "purple3"],
        ["purple0", "purple2", "purple3", "purple4", "purple5"],
        ["purple1", "purple3", "purple4", "purple5", "purple6"],
    ],
    "fire": [
        ["earth0", "earth2", "earth3", "earth4", "earth5"],
        ["earth1", "earth3", "earth4", "earth5", "ember4"],
        ["earth2", "ember1", "ember2", "ember3", "ember4"],
        ["ember1", "ember2", "ember3", "ember4", "ember5"],
    ],
}
YARD = {
    "moon": [
        ["void", "void2", "void2", "earth0", "earth0"],
        ["void2", "earth0", "earth0", "earth1", "earth1"],
        ["earth0", "earth0", "earth1", "earth1", "earth2"],
        ["earth0", "earth1", "earth1", "earth2", "earth2"],
    ],
    "fire": [
        ["earth1", "earth1", "earth2", "earth2", "earth3"],
        ["earth2", "earth3", "earth3", "earth4", "earth4"],
        ["earth3", "earth4", "earth4", "earth5", "earth5"],
        ["earth3", "earth4", "ember2", "ember3", "ember4"],
    ],
}
LOG = {
    "moon": [
        ["void", "earth0", "earth1", "earth2", "earth3"],
        ["void2", "earth1", "earth2", "earth3", "earth4"],
        ["earth0", "earth2", "earth3", "earth4", "earth5"],
        ["earth1", "earth3", "earth4", "earth5", "earth5"],
    ],
    "fire": WOOD_FIRE,
}
CLOTH = {
    "moon": [
        ["void2", "ember0", "ember0", "ember0", "ember0"],
        ["ember0", "ember0", "ember0", "ember0", "ember1"],
        ["ember0", "ember0", "ember0", "ember1", "ember1"],
        ["ember0", "ember0", "ember1", "ember1", "ember1"],
    ],
    "fire": WOOD_FIRE,
}
"""The totem's banner, dyed a dull red ochre: the village's colour, unlit."""
HIDE = {
    "moon": [
        ["void2", "earth1", "earth2", "earth3", "earth4"],
        ["earth0", "earth2", "earth3", "earth4", "earth5"],
        ["earth0", "earth2", "earth4", "earth4", "earth5"],
        ["earth1", "earth3", "earth4", "earth5", "earth5"],
    ],
    "fire": DAUB["fire"],
}


def _surface(t: toon.Toon, level: toon.Socket, family: dict, fire_scale: float) -> toon.Socket:
    band = t.bands(t.key, KEY_STEPS)
    colour = t.level_ramp(level, family["moon"][0])
    for i, names in enumerate(family["moon"][1:], start=1):
        colour = t.mix(t.step(band, i - 0.5), colour, t.level_ramp(level, names))
    fire = t.warm_band(fire_scale)
    for i, names in enumerate(family["fire"], start=1):
        colour = t.mix(t.step(fire, i - 0.5), colour, t.level_ramp(level, names))
    return colour


def _cracks(t: toon.Toon, vector: toon.Socket, scale: float, width: float, zone: float) -> toon.Socket:
    """Sparse branching cracks: Voronoi edges kept only where a broad noise allows."""
    warped = t.warp(vector, 3.0, 0.05)
    edge = t.voronoi(warped, scale, "DISTANCE_TO_EDGE").outputs["Distance"]
    allowed = t.step(t.noise(t.offset(vector, (4.0, -2.0, 7.0)), 0.9, detail=1.0), zone)
    return t.both(t.math("LESS_THAN", edge, width * scale), allowed)


def _moss_mask(t: toon.Toon, height: float, density: float) -> toon.Socket:
    """Moss creeping up from the ground to about ``height`` metres, patchy."""
    world = t.coords("World")
    z = t.split(world)[2]
    reach = t.math("ADD", height, t.math("MULTIPLY", t.noise(t.offset(world, (9.0, 3.0, 0.0)), 1.6, detail=1.0), 0.6))
    low = t.math("LESS_THAN", z, reach)
    patch = t.step(t.noise(t.offset(world, (-3.0, 8.0, 1.0)), 2.2, detail=2.0), density)
    return t.both(low, patch)


def stone_material(name: str, block: tuple[float, float], mortar: float, moss_height: float, fire_scale: float = WALL_FIRE_SCALE) -> bpy.types.Material:
    """Coursed rubble stone: per-block tint, a moonlit top lip and a shaded bottom lip on every
    block, sparse cracks, moss creeping up from the base."""
    t = toon.Toon(name)
    uv = t.coords("UV")
    bw, bh = block
    joint, tint = t.blocks(uv, bw, bh, mortar)
    joint_above = t.blocks(t.offset(uv, (0.0, LIP, 0.0)), bw, bh, mortar)[0]
    joint_below = t.blocks(t.offset(uv, (0.0, -LIP, 0.0)), bw, bh, mortar)[0]
    solid = t.invert(joint)
    level = t.math("ADD", 2.0, t.step(tint, 0.5))
    level = t.select(t.math("LESS_THAN", tint, 0.08), level, 1.0)  # a few sooty stones
    level = t.select(t.both(solid, joint_above), level, 4.0)
    level = t.select(t.both(solid, joint_below), level, 1.0)
    level = t.select(t.both(solid, _cracks(t, uv, 1.3, 0.02, 0.6)), level, 0.0)
    level = t.select(joint, level, 0.0)
    colour = _surface(t, level, STONE, fire_scale)
    colour = t.mix(_moss_mask(t, moss_height, 0.5), colour, _surface(t, level, MOSS, fire_scale))
    return t.finish(colour)


def thatch_material() -> bpy.types.Material:
    """Straw laid in courses: streaks running down the slope, each course's ragged lower edge
    catching the moon over the shadow it drops on the next, with moss in the damp patches."""
    t = toon.Toon("thatch")
    uv = t.coords("UV")
    u, v, _ = t.split(uv)
    ragged = t.math("MULTIPLY", t.noise(t.combine(t.math("MULTIPLY", u, 3.5), t.math("MULTIPLY", v, 0.6)), 1.0, detail=3.0), 0.9)
    course = t.math("FRACT", t.math("MULTIPLY", t.math("ADD", v, ragged), 1.0 / 0.8))
    straw = t.noise(t.combine(t.math("MULTIPLY", u, 11.0), t.math("MULTIPLY", v, 1.6)), 1.0, detail=2.0)
    level = t.math("ADD", 2.0, t.step(straw, 0.47))
    level = t.select(t.step(straw, 0.64), level, 4.0)
    level = t.select(t.math("LESS_THAN", straw, 0.36), level, 1.0)
    level = t.select(t.math("MULTIPLY", t.math("LESS_THAN", course, 0.1), t.step(straw, 0.5)), level, 4.0)
    level = t.select(t.step(course, 0.93), level, 1.0)
    world = t.coords("World")
    moss = t.step(t.noise(t.offset(world, (5.0, 2.0, 0.0)), 1.1, detail=2.0), 0.6)
    return t.finish(t.mix(moss, _surface(t, level, THATCHING, WALL_FIRE_SCALE), _surface(t, level, MOSS, WALL_FIRE_SCALE)))


def patchy_material(name: str, family: dict, scale: float, fire_scale: float, cracked: bool = False) -> bpy.types.Material:
    """An uneven, unjointed surface (daub, trodden earth, hide, a peeled log), blotched by noise."""
    t = toon.Toon(name)
    world = t.coords("World")
    blotch = t.noise(world, scale, detail=2.0)
    level = t.math("ADD", 2.0, t.step(blotch, 0.47))
    level = t.select(t.step(blotch, 0.62), level, 4.0)
    level = t.select(t.math("LESS_THAN", blotch, 0.36), level, 1.0)
    if cracked:
        level = t.select(_cracks(t, world, 1.6, 0.025, 0.48), level, 0.0)
    return t.finish(_surface(t, level, family, fire_scale))


def glow_material(name: str, stops: list[tuple[float, str]], axis: str = "Z", lo: float = 0.0, hi: float = 1.0) -> bpy.types.Material:
    """Self-lit firelight seen through an opening: a hard gradient along a world axis."""
    t = toon.Toon(name)
    x, y, z = t.split(t.coords("World"))
    value = {"X": x, "Y": y, "Z": z}[axis]
    span = t.math("MULTIPLY", t.math("SUBTRACT", value, lo), 1.0 / (hi - lo))
    return t.finish(t.ramp(span, stops))


# -- geometry -----------------------------------------------------------------------------------

M_STONE, M_YARD, M_DAUB, M_LOG, M_THATCH, M_HIDE, M_BONE, M_HEARTH, M_EMBERS, M_VOID, M_CLOTH = range(11)


def materials() -> list[bpy.types.Material]:
    return [
        stone_material("fieldstone", (0.42, 0.25), 0.05, 0.12, fire_scale=1.0),  # lit like the ground
        patchy_material("yard", YARD, 1.7, YARD_FIRE_SCALE),
        patchy_material("daub", DAUB, 1.5, DAUB_FIRE_SCALE, cracked=True),
        patchy_material("log", LOG, 4.0, WALL_FIRE_SCALE),
        thatch_material(),
        patchy_material("hide", HIDE, 2.5, WALL_FIRE_SCALE),
        toon.flat("bone", "purple6"),
        glow_material("hearth", [(0.0, "ember3"), (0.4, "ember2"), (0.75, "ember1"), (0.93, "ember0")], lo=FLOOR_Z, hi=DOOR_Z),
        toon.flat("embers", "ember2"),
        toon.flat("void", "void"),
        patchy_material("cloth", CLOTH, 3.0, WALL_FIRE_SCALE),
    ]


def rigid(_u: float) -> dict[str, float]:
    return {}


def pole(b: mesh.Body, path: Sequence[Sequence[float]], radius: float, tip: str = "flat") -> None:
    """A roughly hewn pole, a little thinner at its far end."""
    vertical = abs(path[-1][2] - path[0][2]) > 0.8 * math.dist(path[0], path[-1])
    radii = [radius * (1.0 - 0.2 * i / (len(path) - 1)) for i in range(len(path))]
    b.tube(path, radii, material=M_LOG, weights=rigid, segments=8, samples=3, up=(1.0, 0.0, 0.0) if vertical else (0.0, 0.0, 1.0), caps=("flat", tip))


def straw_roll(b: mesh.Body, start: Vector, end: Vector, radius: float) -> None:
    """A roll of straw bound over a ridge or a hip, sagging a little."""
    b.tube([start, (start + end) / 2 - Vector((0.0, 0.0, 0.03)), end], [radius] * 3, material=M_HIDE, weights=rigid, segments=8)


def seat(b: mesh.Body, start: tuple[float, float], end: tuple[float, float]) -> None:
    """A log to sit on."""
    b.tube([(*start, FLOOR_Z + 0.13), (*end, FLOOR_Z + 0.13)], [0.14, 0.13], material=M_LOG, weights=rigid, segments=8, caps=("flat", "flat"))


def roof_plane(s: mesh.Solid, underside: Sequence[Sequence[float]], thickness: float, cover: int = M_THATCH) -> None:
    """One roof plane, laid on its ``underside``: the two ends of its eave, then its top (one point
    for a hip's triangle, two for a slope)."""
    under = [Vector(p) for p in underside]
    up = (under[1] - under[0]).cross(under[2] - under[1]).normalized()
    if up.z < 0.0:
        up = -up
    over = [p + up * thickness for p in under]
    s.poly(over, cover, up)
    s.poly(under, M_VOID, -up)
    middle = sum(under, Vector()) / len(under)
    for i, j in ((0, 1), (1, 2), (len(under) - 1, 0)):  # every edge but the ridge
        s.poly([under[i], under[j], over[j], over[i]], cover, (under[i] + under[j]) / 2 - middle)


def platform(s: mesh.Solid) -> None:
    s.frustum(0.0, FLOOR_Z, FOOTPRINT_HALF, PLATFORM_TOP_HALF, M_STONE, top=False)
    s.quad_z(FLOOR_Z, -PLATFORM_TOP_HALF, PLATFORM_TOP_HALF, -PLATFORM_TOP_HALF, PLATFORM_TOP_HALF, M_YARD)


def hall(s: mesh.Solid, b: mesh.Body) -> None:
    (x0, x1), (y0, y1) = HALL_X, HALL_Y
    s.box((x0, y0, FLOOR_Z), (x1, y1, WALL_Z), M_DAUB, skip="bt")
    # Posts sunk at the corners in view, and a wall plate over each wall on the square.
    for x, y in ((x0, y0), (x1, y0), (x1, y1)):
        pole(b, [(x, y, FLOOR_Z), (x, y, WALL_Z + 0.05)], 0.11)
    pole(b, [(x0 - 0.2, y0 - 0.06, WALL_Z - 0.05), (x1 + 0.25, y0 - 0.06, WALL_Z - 0.05)], 0.09)
    pole(b, [(x1 + 0.06, y0 - 0.25, WALL_Z - 0.05), (x1 + 0.06, y1 + 0.2, WALL_Z - 0.05)], 0.09)
    doorway(s, b, lambda along, out, z: (x1 - along, y0 - out, z), (0.0, -1.0, 0.0))
    doorway(s, b, lambda along, out, z: (x1 + out, y0 + along, z), (1.0, 0.0, 0.0))
    # The hipped roof: two slopes, two triangles, and straw rolls over the joints in view.
    over, eave = HALL_EAVE
    left, right, front, back = x0 - over, x1 + over, y0 - over, y1 + over
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    ends = Vector((cx - RIDGE_HALF, cy, RIDGE_Z)), Vector((cx + RIDGE_HALF, cy, RIDGE_Z))
    roof_plane(s, [(left, front, eave), (right, front, eave), ends[1], ends[0]], HALL_THATCH)
    roof_plane(s, [(right, back, eave), (left, back, eave), ends[0], ends[1]], HALL_THATCH)
    roof_plane(s, [(right, front, eave), (right, back, eave), ends[1]], HALL_THATCH)
    roof_plane(s, [(left, back, eave), (left, front, eave), ends[0]], HALL_THATCH)
    lift = Vector((0.0, 0.0, HALL_THATCH))
    for corner, end in (((right, front, eave), ends[1]), ((left, front, eave), ends[0]), ((right, back, eave), ends[1])):
        straw_roll(b, Vector(corner) + lift, end + lift, 0.12)
    past = Vector((0.2, 0.0, 0.0))
    straw_roll(b, ends[0] + lift * 1.3 - past, ends[1] + lift * 1.3 + past, 0.17)
    # Poles crossed at each end of the ridge, like horns.
    for end, sign in zip(ends, (-1.0, 1.0), strict=True):
        for side in (-1.0, 1.0):
            pole(b, [(end.x, end.y - side * 0.3, RIDGE_Z - 0.1), (end.x + sign * 0.06, end.y + side * 0.28, RIDGE_Z + HORN_Z)], 0.06, tip="point")


Place = Callable[[float, float, float], tuple[float, float, float]]


def doorway(s: mesh.Solid, b: mesh.Body, at: Place, outward: tuple[float, float, float]) -> None:
    """A doorway onto the square, firelit from within, a hide tied back across it. ``at`` places a
    point by its distance along the wall from the hall's corner, out from the wall, and height."""
    near, far = DOOR_FROM_CORNER
    s.poly([at(near, 0.02, FLOOR_Z), at(far, 0.02, FLOOR_Z), at(far, 0.02, DOOR_Z), at(near, 0.02, DOOR_Z)], M_HEARTH, outward)
    # The hides hang from the jamb on the screen's right of either door, so the pair don't mirror.
    jamb, across = (near, 1.0) if outward[0] == 0.0 else (far, -1.0)
    hide = ((0.0, DOOR_Z), (0.58, DOOR_Z), (0.22, 1.1), (0.14, 0.5), (0.0, 0.45))
    s.poly([at(jamb + across * along, 0.05, z) for along, z in hide], M_HIDE, outward)
    for along in (near - 0.04, far + 0.04):
        pole(b, [at(along, 0.05, FLOOR_Z), at(along, 0.05, DOOR_Z + 0.1)], 0.065)
    pole(b, [at(near - 0.18, 0.08, DOOR_Z + 0.04), at(far + 0.17, 0.08, DOOR_Z + 0.04)], 0.07)


def shed(s: mesh.Solid, b: mesh.Body, at: Place, cover: int = M_THATCH, ridge_cover: int = M_HIDE) -> None:
    """An open shed: a thatched gable on posts, running into the hall. ``at`` places a point given
    across the shed, along it (its open gable first) and up."""
    (u0, u1), (v0, v1) = SHED_ACROSS, SHED_ALONG
    middle = (u0 + u1) / 2
    for wall, sign in ((u0, -1.0), (u1, 1.0)):
        eave = wall + sign * SHED_EAVE_OUT
        roof_plane(s, [at(eave, v0 - 0.12, SHED_EAVE_Z), at(eave, v1, SHED_EAVE_Z), at(middle, v1, SHED_RIDGE_Z), at(middle, v0 - 0.12, SHED_RIDGE_Z)], SHED_THATCH, cover)
        for v in (v0 + 0.12, (v0 + v1) / 2 - 0.1):
            pole(b, [at(wall, v, FLOOR_Z), at(wall, v, SHED_EAVE_Z + 0.22)], 0.085)
        pole(b, [at(wall, v0 - 0.1, SHED_EAVE_Z + 0.16), at(wall, v1, SHED_EAVE_Z + 0.16)], 0.07)
        # The gable's rafters run on past the ridge and cross above it.
        foot, tip = at(wall + sign * 0.26, v0 - 0.16, SHED_EAVE_Z + 0.02), at(middle - sign * 0.28, v0 - 0.16, SHED_RIDGE_Z + 0.4)
        pole(b, [foot, tip], 0.07, tip="point")
    pole(b, [at(u0 - 0.1, v0 + 0.02, SHED_EAVE_Z + 0.2), at(u1 + 0.1, v0 + 0.02, SHED_EAVE_Z + 0.2)], 0.07)
    ridge = SHED_RIDGE_Z + 0.22
    b.tube([at(middle, v0 - 0.1, ridge), at(middle, v1, ridge)], [0.13, 0.13], material=ridge_cover, weights=rigid, segments=8)


def stores(b: mesh.Body) -> None:
    """What villagers bring back: sacks and baskets in the food shed, cut logs in the timber shed."""
    for x, y, r in ((-2.2, -1.2, 0.28), (-1.75, -0.95, 0.3), (-2.25, -0.7, 0.26)):
        b.ellipsoid((x, y, FLOOR_Z + r * 0.85), (r, r * 0.9, r), material=M_HIDE, weights={}, segments=10, rings=6)
        b.ellipsoid((x, y, FLOOR_Z + r * 1.85), (r * 0.3, r * 0.3, r * 0.25), material=M_HIDE, weights={}, segments=6, rings=4)
    for x, y, r, h in ((-1.45, -2.0, 0.24, 0.4), (-2.05, -2.05, 0.27, 0.4), (-1.35, -1.45, 0.2, 0.32)):
        top = FLOOR_Z + h
        b.tube([(x, y, FLOOR_Z), (x, y, top)], [r * 0.75, r], material=M_THATCH, weights=rigid, segments=10, up=(1.0, 0.0, 0.0), caps=("flat", "flat"))
        b.ellipsoid((x, y, top), (r * 0.86, r * 0.86, r * 0.45), material=M_YARD, weights={}, segments=8, rings=4, smooth=False)
    for row, count in enumerate((4, 3, 2)):
        for k in range(count):
            y, z = 1.35 + 0.26 * k + 0.13 * row, FLOOR_Z + 0.13 + 0.225 * row
            b.tube([(1.2, y, z), (2.45, y, z)], [0.125, 0.125], material=M_LOG, weights=rigid, segments=8, caps=("flat", "flat"))
            b.ellipsoid((2.45, y, z), (0.085, 0.085, 0.085), material=M_HIDE, weights={}, segments=8, rings=4)


def square(s: mesh.Solid, b: mesh.Body) -> None:
    hx, hy = HEARTH
    seat(b, (hx - 1.05, hy - 0.45), (hx - 0.95, hy + 0.35))
    seat(b, (hx - 0.35, hy + 1.05), (hx + 0.45, hy + 0.95))
    # The totem: a tall carved post, a horned skull on top and the village's banner below it.
    tx, ty = TOTEM
    rail = TOTEM_Z - 0.4
    pole(b, [(tx, ty, 0.1), (tx, ty, TOTEM_Z)], 0.12)
    for z in (0.95, 1.3):
        b.ellipsoid((tx, ty, z), (0.17, 0.17, 0.07), material=M_HIDE, weights={}, segments=8, rings=4)
    pole(b, [(tx - 0.42, ty - 0.02, rail), (tx + 0.42, ty - 0.02, rail)], 0.05)
    b.ellipsoid((tx, ty - 0.08, TOTEM_Z + 0.1), (0.13, 0.16, 0.17), material=M_BONE, weights={}, segments=8, rings=6)
    for sign in (-1.0, 1.0):
        horn = [(tx + sign * dx, ty - 0.08, TOTEM_Z + 0.1 + dz) for dx, dz in ((0.1, 0.07), (0.34, 0.12), (0.4, 0.43))]
        b.tube(horn, [0.06, 0.05, 0.0], material=M_BONE, weights=rigid, segments=6, caps=("flat", "point"))
    y = ty - 0.14
    s.poly([(tx - 0.3, y, rail - 0.02), (tx + 0.3, y, rail - 0.02), (tx + 0.3, y, rail - 0.75), (tx, y, rail - 0.95), (tx - 0.3, y, rail - 0.75)], M_CLOTH, (0.0, -1.0, 0.0))


def fires(b: mesh.Body) -> None:
    """Torch posts, and the campfire's ring of stones, crossed logs and embers."""
    for x, y in TORCHES:
        pole(b, [(x, y, FLOOR_Z), (x, y, TORCH_Z - 0.18)], 0.055)
        b.tube([(x, y, TORCH_Z - 0.24), (x, y, TORCH_Z)], [0.06, 0.1], material=M_HIDE, weights=rigid, segments=8, up=(1.0, 0.0, 0.0), caps=("flat", "flat"))
    (hx, hy), r = HEARTH, HEARTH_RADIUS
    for k in range(11):
        a = math.tau * k / 11
        b.ellipsoid((hx + r * math.cos(a), hy + r * math.sin(a), FLOOR_Z + 0.06), (0.13, 0.12, 0.11), material=M_STONE, weights={}, segments=7, rings=4, smooth=False)
    b.ellipsoid((hx, hy, FLOOR_Z + 0.02), (r * 0.78, r * 0.78, 0.06), material=M_EMBERS, weights={}, segments=10, rings=4)
    for k in range(3):
        a = math.pi * k / 3 + 0.3
        dx, dy = 0.36 * math.cos(a), 0.36 * math.sin(a)
        pole(b, [(hx - dx, hy - dy, FLOOR_Z + 0.06), (hx + dx, hy + dy, FLOOR_Z + 0.18)], 0.055)


def flame_places() -> list[Vector]:
    """The base of every flame the game burns: the torches, then the campfire's."""
    torches = [Vector((x, y, TORCH_Z)) for x, y in TORCHES]
    return torches + [Vector((HEARTH[0] + dx, HEARTH[1] + dy, FLOOR_Z + 0.12)) for dx, dy in HEARTH_FLAMES]


def building() -> tuple[list[bpy.types.Object], list[bpy.types.Object]]:
    """Build the town center. Returns (shadow-casting parts, fires): torch posts and hearth sit
    right by their own flame, so they cast no shadow (theirs would swallow the firelight)."""
    mats = materials()
    solid, poles, burning = mesh.Solid(), mesh.Body(), mesh.Body()
    platform(solid)
    hall(solid, poles)
    shed(solid, poles, lambda u, v, z: (u, v, z))
    shed(solid, poles, lambda u, v, z: (-v, -u, z))
    stores(poles)
    square(solid, poles)
    fires(burning)
    hearths = burning.build("fires", mats)
    hearths.visible_shadow = False
    return [solid.build("town_center", mats), poles.build("frame", mats)], [hearths]


def lights(sc: bpy.types.Scene) -> list[bpy.types.Object]:
    torches = [scene.firelight(sc, f"Torch{i}", Vector((x, y, TORCH_Z + 0.16)), TORCH_POOL) for i, (x, y) in enumerate(TORCHES)]
    return [*torches, scene.firelight(sc, "Hearth", Vector((*HEARTH, FLOOR_Z + 0.7)), HEARTH_POOL)]


# -- flame --------------------------------------------------------------------------------------

FLAME_FRAMES = 6
FLAME_FPS = 10.0
FLAME_CANVAS = (20, 30)
FLAME_ORIGIN = (10, 26)


def flame_material() -> bpy.types.Material:
    t = toon.Toon("flame")
    z = t.split(t.coords("Object"))[2]
    facing = t.facing(0.5)
    core = t.both(t.math("LESS_THAN", facing, 0.3), t.math("LESS_THAN", z, 0.13))
    colour = t.ramp(z, [(0.0, "ember4"), (0.17, "ember3"), (0.3, "ember2")])
    colour = t.mix(t.step(facing, 0.85), colour, t.colour("ember2"))
    colour = t.mix(core, colour, t.colour("ember5"))
    return t.finish(colour)


def _flame_frame(material: bpy.types.Material, frame: int) -> bpy.types.Object:
    phase = math.tau * frame / FLAME_FRAMES
    body = mesh.Body()
    height = 0.36 + 0.06 * math.sin(2 * phase + 1.0)
    sway = Vector((0.045 * math.sin(phase), 0.025 * math.cos(phase + 0.7), 0.0))
    path = [Vector((0, 0, -0.02)), Vector((0, 0, height * 0.28)) + sway * 0.2, Vector((0, 0, height * 0.62)) + sway * 0.6, Vector((0, 0, height)) + sway]
    width = 0.075 + 0.01 * math.sin(phase + 2.0)
    body.tube(path, [width * 0.7, width, width * 0.55, 0.0], weights=lambda _u: {}, segments=8, samples=8, caps=("round", "point"))
    if frame % 3 != 2:  # a tongue licking off to one side
        side = Vector((math.cos(phase * 2), math.sin(phase * 2), 0.0)) * 0.035
        start = Vector((0, 0, height * 0.35)) + side
        body.tube([start, start + side + Vector((0, 0, 0.12)), start + side * 1.6 + Vector((0, 0, 0.2))], [0.03, 0.022, 0.0], weights=lambda _u: {}, segments=6, samples=4, caps=("round", "point"))
    return body.build(f"flame{frame}", [material])


def bake_flame(app_dir: Path) -> tuple[np.ndarray, dict]:
    sc = scene.reset()
    scene.iso_camera(sc, *FLAME_CANVAS, FLAME_ORIGIN, render.SUPERSAMPLE)
    material = flame_material()
    frames = []
    vote = render.Vote(coverage=0.35, weights={"ember5": 2.5, "ember4": 1.5})
    for frame in range(FLAME_FRAMES):
        obj = _flame_frame(material, frame)
        frames.append(render.to_rgba(render.downsample(render.classify(render.render(sc), markers=False), vote)))
        bpy.data.objects.remove(obj)
    x0, y0, x1, y1 = render.bbox(frames)
    fw, fh = x1 - x0, y1 - y0
    atlas = np.concatenate([f[y0:y1, x0:x1] for f in frames], axis=1)
    manifest = {
        "frame_width": fw,
        "frame_height": fh,
        "origin": (FLAME_ORIGIN[0] - x0, FLAME_ORIGIN[1] - y0),
        "directions": 1,
        "clips": [{"name": "burn", "start": 0, "frames": FLAME_FRAMES, "fps": FLAME_FPS, "looping": True}],
    }
    sheet.write(atlas, manifest, app_dir / FLAME, "town_center")
    return atlas, manifest


# -- bake ---------------------------------------------------------------------------------------


def _canvas_ranges(headroom: int) -> tuple[tuple[float, float], tuple[float, float]]:
    """The ground (u, v) range the canvas shows, in metres."""
    (w, h), (ox, oy) = (CANVAS[0], CANVAS[1] + headroom), (ORIGIN[0], ORIGIN[1] + headroom)
    return (-ox / scene.PPM, (w - ox) / scene.PPM), (-oy * 2.0 / scene.PPM, (h - oy) * 2.0 / scene.PPM)


Building = Callable[[], tuple[list[bpy.types.Object], list[bpy.types.Object]]]
"""Builds a Town center's (shadow-casting parts, fires), as ``building`` does."""


def build(village: Building, headroom: int = 0) -> tuple[bpy.types.Scene, dict[str, list[bpy.types.Object]]]:
    sc = scene.reset()
    scene.moonlight(sc, contact_shadow=False)
    u_range, v_range = _canvas_ranges(headroom)
    parts, burning = village()
    soil = [ground.ground_plane(sc, u_range, v_range), *ground.props(sc, u_range, v_range)]
    return sc, {"building": parts, "fires": burning, "ground": soil, "lights": lights(sc)}


def _show(objects: list[bpy.types.Object], camera: bool | None = None, render_on: bool | None = None) -> None:
    for obj in objects:
        if camera is not None:
            obj.visible_camera = camera
        if render_on is not None:
            obj.hide_render = not render_on


def _crop(indices: np.ndarray, origin: tuple[int, int]) -> tuple[np.ndarray, tuple[int, int]]:
    rgba = render.to_rgba(indices)
    x0, y0, x1, y1 = render.bbox([rgba])
    return rgba[y0:y1, x0:x1], (origin[0] - x0, origin[1] - y0)


def _tile_check(plain: np.ndarray, origin: tuple[int, int], app_dir: Path) -> None:
    """The ground without the building must be the ground tile itself, on the same pixel grid."""
    tile_path = app_dir / ground.OUTPUT
    if not tile_path.exists():
        print("[eot] ground tile not baked yet: skipping the alignment check")
        return
    tile = render.read_png(tile_path)
    h, w = plain.shape
    ys = (np.arange(h) - origin[1]) % ground.TILE_PX[1]
    xs = (np.arange(w) - origin[0]) % ground.TILE_PX[0]
    expected = tile[ys[:, None], xs[None, :], :3]
    got = render.to_rgba(plain)[..., :3]
    wrong = int(np.any(expected != got, axis=2).sum())
    print(f"[eot] ground layer alignment: {wrong} of {w * h} plain-ground pixels differ from the tile")
    if wrong > 0.001 * w * h:
        raise SystemExit("[eot] the building's ground does not line up with the ground tile")


def _manifest(name: str, sprite: tuple[np.ndarray, tuple[int, int]], layer: tuple[np.ndarray, tuple[int, int]]) -> str:
    flames = [scene.project(place) for place in flame_places()]
    lines = [
        f"// Generated by tools/art-rig/bake.py ({name}). Do not edit: re-run the bake.",
        "// Pixel origins are where the building's centre (world origin) falls, from each image's",
        "// top-left; flame offsets are from that centre, in pixels, x right and y down.",
        "(",
        f"    sprite: (width: {sprite[0].shape[1]}, height: {sprite[0].shape[0]}, origin: ({sprite[1][0]}, {sprite[1][1]})),",
        f"    ground: (width: {layer[0].shape[1]}, height: {layer[0].shape[0]}, origin: ({layer[1][0]}, {layer[1][1]})),",
        "    flames: [" + ", ".join(f"({round(x)}, {round(y)})" for x, y in flames) + "],",
        ")",
        "",
    ]
    return "\n".join(lines)


def bake_village(name: str, village: Building, app_dir: Path, cache: Path, save_blend: bool, headroom: int = 0) -> None:
    """Bake one age's Town center: its sprite, ground layer and manifest, all named ``name``. ``headroom`` adds
    pixels above the canvas."""
    width, height = CANVAS[0], CANVAS[1] + headroom
    origin = (ORIGIN[0], ORIGIN[1] + headroom)
    world = app_dir / "assets/images/world"
    sprite_path, layer_path, manifest_path = world / f"{name}.png", world / f"{name}_ground.png", world / f"{name}.ron"
    sc, groups = build(village, headroom)
    if save_blend:
        cache.mkdir(parents=True, exist_ok=True)
        bpy.ops.wm.save_as_mainfile(filepath=str(cache / f"{name}.blend"), check_existing=False)
    scene.iso_camera(sc, width, height, origin, render.SUPERSAMPLE)
    # 1. The building alone, lit by moon and torches.
    _show(groups["ground"], camera=False)
    sprite = render.downsample(render.classify(render.render(sc), markers=False), SPRITE_VOTE)
    sprite = render.outline(sprite, "void")
    # 2. The ground it shadows and lights, the building itself unseen.
    _show(groups["ground"], camera=True)
    _show(groups["building"] + groups["fires"], camera=False)
    lit = render.downsample(render.classify(render.render(sc), markers=False), ground.VOTE)
    # 3. The ground with no building and no fire: the plain tile.
    _show(groups["building"] + groups["fires"] + groups["lights"], render_on=False)
    plain = render.downsample(render.classify(render.render(sc), markers=False), ground.VOTE)
    _tile_check(plain, origin, app_dir)
    layer = np.where((lit != plain) & (sprite < 0), lit, render.TRANSPARENT)
    sprite_img, layer_img = _crop(sprite, origin), _crop(layer, origin)
    render.write_png(sprite_path, sprite_img[0])
    render.write_png(layer_path, layer_img[0])
    manifest_path.write_text(_manifest(name, sprite_img, layer_img), encoding="utf-8")
    print(f"[eot] wrote {sprite_path} {sprite_img[0].shape[1]}x{sprite_img[0].shape[0]}, {layer_path} {layer_img[0].shape[1]}x{layer_img[0].shape[0]}, {manifest_path}")
    flame, flame_manifest = bake_flame(app_dir)
    # Preview: the whole scene composed as the game draws it, flames on their first frame.
    composed = render.to_rgba(plain)
    for image in (render.to_rgba(layer), render.to_rgba(sprite)):
        composed = np.where(image[..., 3:4] > 0, image, composed)
    fw, fh = flame_manifest["frame_width"], flame_manifest["frame_height"]
    fx, fy = flame_manifest["origin"]
    for tx, ty in (scene.project(place) for place in flame_places()):
        x0, y0 = origin[0] + round(tx) - fx, origin[1] + round(ty) - fy
        region = composed[y0 : y0 + fh, x0 : x0 + fw]
        composed[y0 : y0 + fh, x0 : x0 + fw] = np.where(flame[:, :fw, 3:4] > 0, flame[:, :fw], region)
    render.write_png(cache / "preview" / f"{name}.png", render.upscale(composed, 2))


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    bake_village(NAME, building, app_dir, cache, save_blend)
