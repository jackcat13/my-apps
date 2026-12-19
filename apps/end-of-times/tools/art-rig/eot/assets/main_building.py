"""The Main building: a stone keep on a battered plinth, with a jettied timber upper storey, a
steep hip roof and a stone chimney, lit by two torches and a glowing doorway.

Three outputs, all drawn with the world origin at the centre of the building's footprint:

- ``main_building.png``: the building alone (y-sorted with the units in the game).
- ``main_building_ground.png``: what the building changes on the ground (its moon shadow, the
  torch and doorway light pools), drawn just above the ground tile and under every unit. It is
  rendered as the difference between the ground with and without the building, on the tile's
  own pixel grid, so it lines up with the tile exactly.
- ``torch_flame.png``: a looping flame animation the game draws over each sconce.

``main_building.ron`` records the pixel origins and the torch positions for ``world.rs``.
"""

from __future__ import annotations

import math
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

from .. import mesh, palette, render, scene, sheet, toon
from . import ground

NAME = "main_building"
SPRITE = "assets/images/world/main_building.png"
GROUND_LAYER = "assets/images/world/main_building_ground.png"
FLAME = "assets/images/world/torch_flame.png"
MANIFEST = "assets/images/world/main_building.ron"

CANVAS = (560, 400)
ORIGIN = (280, 250)
"""Render area and the pixel corner the world origin lands on: room for the roof above and the
torch pools and moon shadow around."""

# -- dimensions (metres) ------------------------------------------------------------------------

FOOTPRINT_HALF = 2.15
"""Half-width of the plinth's square base: the building's footprint. ``run.rs`` mirrors it as
``BUILDING_FOOTPRINT_HALF_M`` for enemy contact."""
PLINTH_TOP_HALF = 2.05
PLINTH_Z = 0.45
WALL_HALF = 1.8
JETTY_Z = 3.0
JETTY_HALF = 1.98
EAVES_Z = 4.5
EAVES_HALF = 2.35
APEX_Z = 7.0

DOOR_HALF = 0.5
DOOR_SPRING = 1.9
"""Height where the door's round arch springs from its jambs."""
DOOR_DEPTH = 0.35
ARCH_WIDTH = 0.24

TORCH_X = 1.2
TORCH_Y = -WALL_HALF - 0.32
TORCH_Z = 2.2
"""Base of each torch flame: the top of the sconce's cup (x = +-TORCH_X)."""
TORCH_POOL = 3.8
DOOR_POOL = 3.0

LIP = 0.04
"""Width (m) of the lit or shaded lip along a block's edge: about one pixel."""

KEY_STEPS = (0.1, 0.4, 0.8)
"""Moonlight bands: shadow, dim (+X walls), lit (-Y walls), bright (roof turned to the moon)."""
WALL_FIRE_SCALE = 20.0
"""Walls beside the torches need this much more light per firelight band (``Toon.warm_band``):
a torch 0.34 m off the wall would otherwise light a disc of it 4 m across, where the art
wants a halo about a metre wide (band edges at 0.25, 0.43, 0.66 and 0.94 m from the torch)."""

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
TIMBER = {
    "moon": [
        ["void", "void", "void2", "earth0", "earth0"],
        ["void", "void2", "earth0", "earth1", "earth1"],
        ["void2", "earth0", "earth1", "earth2", "earth3"],
        ["void2", "earth1", "earth2", "earth3", "earth4"],
    ],
    "fire": [
        ["void2", "earth1", "earth2", "earth3", "earth4"],
        ["earth0", "earth2", "earth3", "earth4", "earth5"],
        ["earth1", "earth3", "earth4", "earth5", "ember4"],
        ["ember0", "ember2", "ember3", "ember4", "ember5"],
    ],
}
SLATE = {
    "moon": [
        ["void", "void", "void", "void2", "purple0"],
        ["void", "void2", "purple0", "purple1", "purple2"],
        ["void", "purple0", "purple1", "purple2", "purple3"],
        ["void2", "purple1", "purple2", "purple3", "purple4"],
    ],
    "fire": STONE["fire"],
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


def arch_material() -> bpy.types.Material:
    """Dressed stone round the doorway: voussoirs fanning round the arch, long and short blocks
    down the jambs (the door is centred on x = 0 of the -Y wall)."""
    t = toon.Toon("door_arch")
    x, _, z = t.split(t.coords("World"))
    rise = t.math("SUBTRACT", z, DOOR_SPRING)
    angle = t.math("ARCTAN2", rise, x)
    voussoirs = 9.0
    along = t.math("MULTIPLY", angle, voussoirs / math.pi)
    course = t.math("MULTIPLY", t.math("SUBTRACT", z, PLINTH_Z), 1.0 / 0.36)
    index = t.select(t.step(rise, 0.0), t.math("FLOOR", course), t.math("ADD", t.math("FLOOR", along), 50.0))
    part = t.select(t.step(rise, 0.0), t.math("FRACT", course), t.math("FRACT", along))
    joint = t.either(t.math("LESS_THAN", part, 0.08), t.math("GREATER_THAN", part, 0.92))
    keystone = t.both(t.step(rise, 0.0), t.thin(along, 4.5, 0.5))
    tint = t.noise(t.combine(index, 0.31, 0.77), 1.37, detail=0.0)  # off the lattice, where Perlin is flat
    level = t.math("ADD", 2.0, t.step(tint, 0.5))
    level = t.select(keystone, level, 4.0)
    level = t.select(joint, level, 0.0)
    return t.finish(_surface(t, level, STONE, WALL_FIRE_SCALE))


def timber_material(name: str, plank: float | None) -> bpy.types.Material:
    """Weathered boards (vertical seams every ``plank`` m) or, with ``None``, a solid beam;
    streaky grain and a few knots either way."""
    t = toon.Toon(name)
    uv = t.coords("UV")
    u, v, _ = t.split(uv)
    level: toon.Socket | float
    if plank is not None:
        joint, tint = t.blocks(t.combine(u, v), plank, 40.0, 0.035)
        level = t.math("ADD", 2.0, t.step(tint, 0.45))
        seam_left = t.blocks(t.combine(t.math("SUBTRACT", u, LIP), v), plank, 40.0, 0.035)[0]
        level = t.select(t.both(t.invert(joint), seam_left), level, 4.0)
        grain = t.step(t.noise(t.combine(t.math("MULTIPLY", u, 9.0), t.math("MULTIPLY", v, 0.6), 0.0), 1.0, detail=2.0), 0.64)
    else:
        joint = t.math("MULTIPLY", u, 0.0)  # no seams
        level = t.math("ADD", 2.0, t.step(t.noise(uv, 0.8, detail=1.0), 0.55))
        grain = t.step(t.noise(t.combine(t.math("MULTIPLY", u, 0.6), t.math("MULTIPLY", v, 9.0), 0.0), 1.0, detail=2.0), 0.66)
    knots = t.math("LESS_THAN", t.voronoi(uv, 2.5, "F1").outputs["Distance"], 0.035)
    level = t.select(t.either(grain, t.both(knots, t.step(t.noise(uv, 0.7), 0.6))), level, 1.0)
    level = t.select(joint, level, 0.0)
    return t.finish(_surface(t, level, TIMBER, WALL_FIRE_SCALE))


def slate_material() -> bpy.types.Material:
    """Staggered slates: each course's lower edge catches the moon, the slate below sits in its
    shadow; a few slipped or missing slates, moss in the damp lower courses."""
    t = toon.Toon("roof")
    uv = t.coords("UV")
    size = (0.34, 0.2)
    joint, tint = t.blocks(uv, *size, 0.03)
    joint_above = t.blocks(t.offset(uv, (0.0, LIP, 0.0)), *size, 0.03)[0]
    joint_below = t.blocks(t.offset(uv, (0.0, -LIP, 0.0)), *size, 0.03)[0]
    solid = t.invert(joint)
    level = t.math("ADD", 2.0, t.step(tint, 0.55))
    level = t.select(t.both(solid, joint_below), level, 4.0)
    level = t.select(t.both(solid, joint_above), level, 1.0)
    level = t.select(t.math("LESS_THAN", tint, 0.05), level, 0.0)  # missing slates
    level = t.select(joint, level, 0.0)
    colour = _surface(t, level, SLATE, 1.0)
    world = t.coords("World")
    z = t.split(world)[2]
    damp = t.math("LESS_THAN", t.math("ADD", z, t.math("MULTIPLY", t.noise(world, 0.7, detail=1.0), 1.6)), EAVES_Z + 1.1)
    moss = t.both(damp, t.step(t.noise(t.offset(world, (5.0, 5.0, 0.0)), 1.4, detail=2.0), 0.5))
    colour = t.mix(moss, colour, _surface(t, level, MOSS, 1.0))
    return t.finish(colour)


def metal_material(name: str, rim: str) -> bpy.types.Material:
    """Lead ridge caps and black iron: dark, with a moonlit sheen and the back rim light."""
    t = toon.Toon(name)
    colour = t.ramp(t.key, [(0.0, "void"), (0.4, "void2"), (0.8, "purple1")])
    colour = t.mix(t.rim_edge(0.3, 0.6), colour, t.colour(rim))
    fire = t.warm_band(1.0)
    colour = t.mix(t.step(fire, 1.5), colour, t.colour("earth1"))
    colour = t.mix(t.step(fire, 3.5), colour, t.colour("ember1"))
    return t.finish(colour)


def glow_material(name: str, stops: list[tuple[float, str]], axis: str = "Z", lo: float = 0.0, hi: float = 1.0) -> bpy.types.Material:
    """Self-lit firelight seen through an opening: a hard gradient along a world axis."""
    t = toon.Toon(name)
    x, y, z = t.split(t.coords("World"))
    value = {"X": x, "Y": y, "Z": z}[axis]
    span = t.math("MULTIPLY", t.math("SUBTRACT", value, lo), 1.0 / (hi - lo))
    return t.finish(t.ramp(span, stops))


# -- geometry -----------------------------------------------------------------------------------

M_PLINTH, M_WALL, M_REVEAL, M_ARCH, M_PLANKS, M_BEAM, M_ROOF, M_LEAD, M_IRON, M_HEARTH, M_WINDOW, M_SLIT, M_VOID = range(13)


def _materials() -> list[bpy.types.Material]:
    return [
        stone_material("plinth", (0.8, 0.45), 0.06, 0.35, fire_scale=1.0),  # lit like the ground
        stone_material("wall", (0.55, 0.3), 0.06, 0.75),
        stone_material("reveal", (0.55, 0.3), 0.06, 0.0, fire_scale=1.0),  # inside the doorway, by its fire
        arch_material(),
        timber_material("planks", 0.26),
        timber_material("beam", None),
        slate_material(),
        metal_material("lead", "purple5"),
        metal_material("iron", "purple4"),
        glow_material("hearth", [(0.0, "ember3"), (0.45, "ember2"), (0.8, "ember1"), (0.95, "ember0")], lo=PLINTH_Z, hi=DOOR_SPRING + DOOR_HALF),
        glow_material("window", [(0.0, "ember4"), (0.5, "ember3")], lo=3.45, hi=4.15),
        glow_material("slit", [(0.0, "ember3"), (0.6, "ember2")], lo=1.4, hi=2.1),
        toon.flat("void", "void"),
    ]


def _arch_points(radius: float, segments: int = 14) -> list[tuple[float, float]]:
    """(x, z) round the door arch, from the left springing to the right one."""
    return [(-radius * math.cos(math.pi * i / segments), DOOR_SPRING + radius * math.sin(math.pi * i / segments)) for i in range(segments + 1)]


def _front_wall(s: mesh.Solid) -> None:
    """The -Y wall of the lower storey with its arched doorway, recess and dressed surround."""
    y = -WALL_HALF
    z0, z1 = PLINTH_Z, JETTY_Z
    s.quad_y(y, -WALL_HALF, -DOOR_HALF, z0, z1, M_WALL, -1.0)
    s.quad_y(y, DOOR_HALF, WALL_HALF, z0, z1, M_WALL, -1.0)
    arch = _arch_points(DOOR_HALF)
    s.poly([(x, y, z) for x, z in arch] + [(DOOR_HALF, y, z1), (-DOOR_HALF, y, z1)], M_WALL, (0.0, -1.0, 0.0))
    # Dressed surround standing 4 cm proud of the wall: jambs, then a ring of voussoirs.
    front = y - 0.04
    outer = DOOR_HALF + ARCH_WIDTH
    for sign in (-1.0, 1.0):
        x0, x1 = sorted((sign * DOOR_HALF, sign * outer))
        s.quad_y(front, x0, x1, z0, DOOR_SPRING, M_ARCH, -1.0)
    inner_ring, outer_ring = _arch_points(DOOR_HALF), _arch_points(outer)
    for (ax, az), (bx, bz), (cx, cz), (dx, dz) in zip(inner_ring, inner_ring[1:], outer_ring[1:], outer_ring, strict=False):
        s.poly([(ax, front, az), (bx, front, bz), (cx, front, cz), (dx, front, dz)], M_ARCH, (0.0, -1.0, 0.0))
        s.poly([(dx, front, dz), (cx, front, cz), (cx, y, cz), (dx, y, dz)], M_ARCH, (dx + cx, 0.0, dz + cz - 2 * DOOR_SPRING))
    for sign in (-1.0, 1.0):
        s.quad_x(sign * outer, front, y, z0, DOOR_SPRING, M_ARCH, sign)
    # The recess: reveals, the soffit under the arch, and the firelit hall beyond.
    back = y + DOOR_DEPTH
    for sign in (-1.0, 1.0):
        s.quad_x(sign * DOOR_HALF, front, back, z0, DOOR_SPRING, M_REVEAL, -sign)
    for (ax, az), (bx, bz) in zip(arch, arch[1:], strict=False):
        s.poly([(ax, front, az), (bx, front, bz), (bx, back, bz), (ax, back, az)], M_REVEAL, (-(ax + bx), 0.0, -(az + bz - 2 * DOOR_SPRING)))
    s.poly([(-DOOR_HALF, back, z0), *[(x, back, z) for x, z in arch], (DOOR_HALF, back, z0)], M_HEARTH, (0.0, -1.0, 0.0))
    s.quad_z(z0 + 0.001, -DOOR_HALF, DOOR_HALF, front, back, M_PLINTH)


def _lower_storey(s: mesh.Solid) -> None:
    w, z0, z1 = WALL_HALF, PLINTH_Z, JETTY_Z
    _front_wall(s)
    s.quad_x(w, -w, w, z0, z1, M_WALL, 1.0)
    s.quad_x(-w, -w, w, z0, z1, M_WALL, -1.0)
    s.quad_y(w, -w, w, z0, z1, M_WALL, 1.0)
    # Two lit arrow slits in the +X wall, each in a dark splayed reveal.
    for yc in (-0.75, 0.75):
        s.quad_x(w + 0.004, yc - 0.14, yc + 0.14, 1.32, 2.18, M_VOID, 1.0)
        s.quad_x(w + 0.008, yc - 0.07, yc + 0.07, 1.4, 2.1, M_SLIT, 1.0)
    # Joist ends under the jetty.
    for c in np.arange(-1.6, 1.61, 0.4):
        s.box((c - 0.06, -JETTY_HALF, JETTY_Z - 0.13), (c + 0.06, -w, JETTY_Z), M_BEAM, skip="bt")
        s.box((w, c - 0.06, JETTY_Z - 0.13), (JETTY_HALF, c + 0.06, JETTY_Z), M_BEAM, skip="bt")


def _plinth(s: mesh.Solid) -> None:
    s.frustum(0.0, PLINTH_Z, FOOTPRINT_HALF, PLINTH_TOP_HALF, M_PLINTH)
    # Three steps up to the door.
    for i, (depth, z0) in enumerate(((0.6, 0.0), (0.42, 0.15), (0.24, 0.3))):
        half = 0.72 - 0.04 * i
        s.box((-half, -FOOTPRINT_HALF + 0.05 - depth, z0), (half, -FOOTPRINT_HALF + 0.1, z0 + 0.15), M_PLINTH, skip="bY")


def _window(s: mesh.Solid, face: str) -> None:
    """A lit window with an iron cross and a timber frame, centred on the -Y or +X jetty wall."""
    h = JETTY_HALF
    z0, z1, half = 3.45, 4.15, 0.3

    def box(a: float, b: float, depth0: float, depth1: float, za: float, zb: float, material: int) -> None:
        if face == "-Y":
            s.box((a, -h - depth1, za), (b, -h - depth0, zb), material, skip="Y")
        else:
            s.box((h + depth0, a, za), (h + depth1, b, zb), material, skip="x")

    if face == "-Y":
        s.quad_y(-h - 0.004, -half, half, z0, z1, M_WINDOW, -1.0)
    else:
        s.quad_x(h + 0.004, -half, half, z0, z1, M_WINDOW, 1.0)
    box(-0.025, 0.025, 0.0, 0.02, z0, z1, M_IRON)
    box(-half, half, 0.0, 0.02, (z0 + z1) / 2 - 0.025, (z0 + z1) / 2 + 0.025, M_IRON)
    box(-half - 0.08, half + 0.08, 0.0, 0.07, z0 - 0.08, z0, M_BEAM)  # sill
    box(-half - 0.06, half + 0.06, 0.0, 0.05, z1, z1 + 0.07, M_BEAM)  # head
    for a in (-half - 0.06, half):
        box(a, a + 0.06, 0.0, 0.05, z0, z1, M_BEAM)


def _upper_storey(s: mesh.Solid) -> None:
    h, z0, z1 = JETTY_HALF, JETTY_Z + 0.12, EAVES_Z - 0.1
    s.box((-h, -h, z0), (h, h, z1), M_PLANKS, skip="t")
    s.box((-h - 0.04, -h - 0.04, JETTY_Z), (h + 0.04, h + 0.04, z0), M_BEAM)  # sill beam
    # Corner and mid posts with braces: the frame the boards are nailed to.
    for sx in (-1.0, 1.0):
        for sy in (-1.0, 1.0):
            cx, cy = sx * (h - 0.06), sy * (h - 0.06)
            s.box((cx - 0.09, cy - 0.09, z0), (cx + 0.09, cy + 0.09, z1), M_BEAM, skip="bt")
    for c in (-1.0, 1.0):
        s.box((c - 0.07, -h - 0.03, z0), (c + 0.07, -h + 0.02, z1), M_BEAM, skip="bY")
        s.box((h - 0.02, c - 0.07, z0), (h + 0.03, c + 0.07, z1), M_BEAM, skip="bx")
    for sign in (-1.0, 1.0):
        a, b = sign * (h - 0.15), sign * 1.07
        lo, hi = z0, z0 + 0.95
        y = -h - 0.025
        s.poly([(a, y, lo), (a + sign * -0.14, y, lo), (b, y, hi), (b + sign * 0.14, y, hi)], M_BEAM, (0.0, -1.0, 0.0))
        x = h + 0.025
        s.poly([(x, a, lo), (x, a + sign * -0.14, lo), (x, b, hi), (x, b + sign * 0.14, hi)], M_BEAM, (1.0, 0.0, 0.0))
    _window(s, "-Y")
    _window(s, "+X")


def _roof(s: mesh.Solid) -> None:
    s.frustum(EAVES_Z, APEX_Z, EAVES_HALF, 0.0, M_ROOF)
    s.frustum(EAVES_Z - 0.1, EAVES_Z, EAVES_HALF, EAVES_HALF, M_BEAM, top=False)  # fascia
    s.quad_z(EAVES_Z - 0.1, -EAVES_HALF, EAVES_HALF, -EAVES_HALF, EAVES_HALF, M_BEAM, -1.0)  # soffit
    # Chimney rising through the +X roof plane, toward the back.
    lo, hi = (0.45, 0.35, 5.0), (1.0, 0.9, 7.2)
    s.box(lo, hi, M_WALL, skip="bt")
    s.box((lo[0] - 0.07, lo[1] - 0.07, hi[2]), (hi[0] + 0.07, hi[1] + 0.07, hi[2] + 0.12), M_PLINTH, skip="b")
    s.quad_z(hi[2] + 0.121, lo[0] + 0.07, hi[0] - 0.07, lo[1] + 0.07, hi[1] - 0.07, M_VOID)


def _hips(body: mesh.Body) -> None:
    """Lead caps along the four hips and an iron finial on the apex."""
    rise = APEX_Z - EAVES_Z
    for sx, sy in ((1, 1), (1, -1), (-1, -1), (-1, 1)):
        eave = Vector((sx * (EAVES_HALF + 0.03), sy * (EAVES_HALF + 0.03), EAVES_Z + 0.02))
        apex = Vector((0.0, 0.0, APEX_Z + 0.04))
        out = Vector((sx, sy, (2 * EAVES_HALF) / rise)).normalized() * 0.03
        body.tube([eave + out, (eave + apex) / 2 + out, apex + out], [0.06, 0.06, 0.06], material=0, weights=lambda _u: {}, segments=6, samples=6, caps=("flat", "flat"))
    body.tube([Vector((0, 0, APEX_Z - 0.05)), Vector((0, 0, APEX_Z + 0.3)), Vector((0, 0, APEX_Z + 0.62))], [0.05, 0.035, 0.0], material=1, weights=lambda _u: {}, segments=6, samples=4, caps=("flat", "point"))
    body.ellipsoid((0.0, 0.0, APEX_Z + 0.2), (0.08, 0.08, 0.08), material=1, weights={}, segments=8, rings=6)


def _sconces(s: mesh.Solid) -> None:
    """Iron wall brackets each holding a torch whose cup top is the flame's base."""
    y = -WALL_HALF
    for x in (-TORCH_X, TORCH_X):
        s.box((x - 0.05, y - 0.03, 1.78), (x + 0.05, y, 2.12), M_IRON, skip="Y")  # wall strap
        s.box((x - 0.025, TORCH_Y - 0.02, 1.95), (x + 0.025, y - 0.03, 2.0), M_IRON, skip="Y")  # arm
        s.box((x - 0.035, TORCH_Y - 0.035, 1.82), (x + 0.035, TORCH_Y + 0.035, TORCH_Z - 0.06), M_BEAM)  # stick
        s.box((x - 0.06, TORCH_Y - 0.06, TORCH_Z - 0.08), (x + 0.06, TORCH_Y + 0.06, TORCH_Z), M_IRON, skip="")  # cup


def building() -> tuple[list[bpy.types.Object], list[bpy.types.Object]]:
    """Build the keep. Returns (shadow-casting parts, sconces): sconces sit right by their own
    torch flame, so they cast no shadow (the moon's would be a speck)."""
    materials = _materials()
    walls = mesh.Solid()
    _plinth(walls)
    _lower_storey(walls)
    _upper_storey(walls)
    _roof(walls)
    keep = walls.build("keep", materials)
    caps = mesh.Body()
    _hips(caps)
    leads = caps.build("hips", [materials[M_LEAD], materials[M_IRON]])
    fittings = mesh.Solid()
    _sconces(fittings)
    sconces = fittings.build("sconces", materials)
    sconces.visible_shadow = False
    return [keep, leads], [sconces]


def lights(sc: bpy.types.Scene) -> list[bpy.types.Object]:
    torches = [scene.firelight(sc, f"Torch{i}", Vector((x, TORCH_Y - 0.02, TORCH_Z + 0.16)), TORCH_POOL) for i, x in enumerate((-TORCH_X, TORCH_X))]
    door = scene.firelight(sc, "Doorway", Vector((0.0, -WALL_HALF + 0.12, 1.05)), DOOR_POOL)
    return [*torches, door]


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
    sheet.write(atlas, manifest, app_dir / FLAME, "main_building")
    return atlas, manifest


# -- bake ---------------------------------------------------------------------------------------


def _canvas_ranges() -> tuple[tuple[float, float], tuple[float, float]]:
    """The ground (u, v) range the canvas shows, in metres."""
    (w, h), (ox, oy) = CANVAS, ORIGIN
    return (-ox / scene.PPM, (w - ox) / scene.PPM), (-oy * 2.0 / scene.PPM, (h - oy) * 2.0 / scene.PPM)


def build() -> tuple[bpy.types.Scene, dict[str, list[bpy.types.Object]]]:
    sc = scene.reset()
    scene.moonlight(sc, contact_shadow=False)
    u_range, v_range = _canvas_ranges()
    parts, sconces = building()
    soil = [ground.ground_plane(sc, u_range, v_range), *ground.props(sc, u_range, v_range)]
    return sc, {"building": parts, "sconces": sconces, "ground": soil, "lights": lights(sc)}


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


def _tile_check(plain: np.ndarray, app_dir: Path) -> None:
    """The ground without the building must be the ground tile itself, on the same pixel grid."""
    tile_path = app_dir / ground.OUTPUT
    if not tile_path.exists():
        print("[eot] ground tile not baked yet: skipping the alignment check")
        return
    tile = render.read_png(tile_path)
    h, w = plain.shape
    ys = (np.arange(h) - ORIGIN[1]) % ground.TILE_PX[1]
    xs = (np.arange(w) - ORIGIN[0]) % ground.TILE_PX[0]
    expected = tile[ys[:, None], xs[None, :], :3]
    got = render.to_rgba(plain)[..., :3]
    wrong = int(np.any(expected != got, axis=2).sum())
    print(f"[eot] ground layer alignment: {wrong} of {w * h} plain-ground pixels differ from the tile")
    if wrong > 0.001 * w * h:
        raise SystemExit("[eot] the building's ground does not line up with the ground tile")


def _manifest(sprite: tuple[np.ndarray, tuple[int, int]], layer: tuple[np.ndarray, tuple[int, int]]) -> str:
    torches = [scene.project(Vector((x, TORCH_Y, TORCH_Z))) for x in (-TORCH_X, TORCH_X)]
    lines = [
        "// Generated by tools/art-rig/bake.py (main_building). Do not edit: re-run the bake.",
        "// Pixel origins are where the building's centre (world origin) falls, from each image's",
        "// top-left; torch offsets are from that centre, in pixels, x right and y down.",
        "(",
        f"    sprite: (width: {sprite[0].shape[1]}, height: {sprite[0].shape[0]}, origin: ({sprite[1][0]}, {sprite[1][1]})),",
        f"    ground: (width: {layer[0].shape[1]}, height: {layer[0].shape[0]}, origin: ({layer[1][0]}, {layer[1][1]})),",
        "    torches: [" + ", ".join(f"({round(x)}, {round(y)})" for x, y in torches) + "],",
        ")",
        "",
    ]
    return "\n".join(lines)


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    sc, groups = build()
    if save_blend:
        cache.mkdir(parents=True, exist_ok=True)
        bpy.ops.wm.save_as_mainfile(filepath=str(cache / f"{NAME}.blend"), check_existing=False)
    scene.iso_camera(sc, *CANVAS, ORIGIN, render.SUPERSAMPLE)
    # 1. The building alone, lit by moon and torches.
    _show(groups["ground"], camera=False)
    sprite = render.downsample(render.classify(render.render(sc), markers=False), SPRITE_VOTE)
    sprite = render.outline(sprite, "void")
    # 2. The ground it shadows and lights, the building itself unseen.
    _show(groups["ground"], camera=True)
    _show(groups["building"] + groups["sconces"], camera=False)
    lit = render.downsample(render.classify(render.render(sc), markers=False), ground.VOTE)
    # 3. The ground with no building and no fire: the plain tile.
    _show(groups["building"] + groups["sconces"] + groups["lights"], render_on=False)
    plain = render.downsample(render.classify(render.render(sc), markers=False), ground.VOTE)
    _tile_check(plain, app_dir)
    layer = np.where((lit != plain) & (sprite < 0), lit, render.TRANSPARENT)
    sprite_img, layer_img = _crop(sprite, ORIGIN), _crop(layer, ORIGIN)
    render.write_png(app_dir / SPRITE, sprite_img[0])
    render.write_png(app_dir / GROUND_LAYER, layer_img[0])
    (app_dir / MANIFEST).write_text(_manifest(sprite_img, layer_img), encoding="utf-8")
    print(f"[eot] wrote {app_dir / SPRITE} {sprite_img[0].shape[1]}x{sprite_img[0].shape[0]}, {app_dir / GROUND_LAYER} {layer_img[0].shape[1]}x{layer_img[0].shape[0]}, {app_dir / MANIFEST}")
    flame, flame_manifest = bake_flame(app_dir)
    # Preview: the whole scene composed as the game draws it, flames on their first frame.
    composed = render.to_rgba(plain)
    for image in (render.to_rgba(layer), render.to_rgba(sprite)):
        composed = np.where(image[..., 3:4] > 0, image, composed)
    fw, fh = flame_manifest["frame_width"], flame_manifest["frame_height"]
    fx, fy = flame_manifest["origin"]
    for tx, ty in (scene.project(Vector((x, TORCH_Y, TORCH_Z))) for x in (-TORCH_X, TORCH_X)):
        x0, y0 = ORIGIN[0] + round(tx) - fx, ORIGIN[1] + round(ty) - fy
        region = composed[y0 : y0 + fh, x0 : x0 + fw]
        composed[y0 : y0 + fh, x0 : x0 + fw] = np.where(flame[:, :fw, 3:4] > 0, flame[:, :fw], region)
    render.write_png(cache / "preview" / f"{NAME}.png", render.upscale(composed, 2))
