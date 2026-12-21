"""The ground: one seamless tile of moonlit cracked earth that the game repeats under the map.

The tile is periodic on the screen lattice ``TILE_PX`` (1024 px right, 512 px down). On the ground
that lattice is a ``TILE_M`` (32 m) square turned 45°: ``u = (X + Y) / sqrt2`` runs screen-right
and ``v = (X - Y) / sqrt2`` screen-down. Textures repeat through ``Toon.periodic``; the stones and
dead grass are scattered in that square and copied across its edges, so the tile wraps without
a seam (``bake`` renders past the edges and checks it).

The world origin sits on a tile corner. That is where the game puts the Main building, whose
ground layer (``main_building.py``) re-renders this same ground lit by its torches: the two
match pixel for pixel, so only the pixels the building changes need to be drawn over the tile.
"""

from __future__ import annotations

import math
import random
from pathlib import Path

import bpy
import numpy as np
from mathutils import Euler, Vector

from .. import mesh, palette, render, scene, toon

NAME = "ground"
OUTPUT = "assets/images/world/ground.png"

TILE_PX = (1024, 512)
TILE_M = TILE_PX[0] / scene.PPM
"""Side of the tile's ground square in metres (32 m: 1024 px along u, 512 px along v)."""
_H = TILE_M * math.sqrt(0.5)
LATTICE_A = (_H, _H)
"""Ground vector of one tile step right on screen (+u)."""
LATTICE_B = (_H, -_H)
"""Ground vector of one tile step down on screen (+v)."""
RADIUS = TILE_M / (2.0 * math.pi)
"""Torus radius that makes ``Toon.periodic`` coordinates come out in metres."""

MOON = (math.cos(math.radians(scene.MOON_AZIMUTH)), math.sin(math.radians(scene.MOON_AZIMUTH)))
"""Horizontal unit vector toward the moon."""

PLATE_SCALE = 0.55
"""Voronoi scale of the dried-earth plates, per metre (plates about 1.5-2.5 m across)."""
BEVEL = 0.06
"""How far (m) the lit lip of a plate runs back from its crack: about one pixel."""

BUILDING_CLEARANCE = 3.0
"""No stone or grass within this half-width (m, square, around each tile corner): the Main
building's plinth covers it, and a tuft poking out in front of the plinth would be drawn under
the building sprite."""

VOTE = render.Vote(coverage=0.0, weights={"earth0": 1.3, "earth4": 2.0, "earth5": 2.0, "purple5": 2.0, "purple4": 1.4, "purple3": 1.2})


def uv_to_xy(u: float, v: float) -> tuple[float, float]:
    return ((u + v) * math.sqrt(0.5), (u - v) * math.sqrt(0.5))


def xy_to_uv(x: float, y: float) -> tuple[float, float]:
    return ((x + y) * math.sqrt(0.5), (x - y) * math.sqrt(0.5))


# -- materials ----------------------------------------------------------------------------------

# Colour per detail level, darkest first: crack, crack lip in shade, dark plate, plate, lit lip.
# The ground is the backdrop units are read against, so it keeps to a narrow band of mid-dark
# values: no `void` in its cracks (the monsters' bodies and every unit's outline are `void`) and
# its plates a step above the near-black grunts, which then stand out as silhouettes.
EARTH = ["earth0", "earth0", "earth1", "earth2", "earth3"]
DUST = ["purple0", "purple0", "purple1", "purple2", "purple3"]
MOSS = ["earth0", "earth0", "moss0", "moss1", "moss2"]
SHADE = ["void", "void", "void2", "void2", "purple0"]
FIRE = [
    ["earth0", "earth1", "earth2", "earth3", "earth4"],
    ["earth0", "ember0", "earth3", "earth4", "earth5"],
    ["ember0", "ember1", "earth4", "earth5", "earth5"],
    ["ember0", "ember1", "earth5", "earth5", "ember4"],
]
"""Per firelight band, outermost first. Plates stay earth; near the fire the shaded lips of the
cracks smoulder red, as in the main menu art. (Whole plates in ember read as spilt blood.)"""


def _torus(t: toon.Toon, position: toon.Socket) -> tuple[toon.Socket, toon.Socket]:
    return t.periodic(position, LATTICE_A, LATTICE_B, RADIUS)


def _plates(t: toon.Toon, position: toon.Socket) -> tuple[toon.Socket, bpy.types.Node, toon.Socket, toon.Socket, toon.Socket]:
    """``(crack mask, plate cell node, crack distance, torus vector, w)`` at ``position``."""
    vec, w = _torus(t, position)
    warped = t.warp(vec, 0.8, 0.3, w=w)
    edge = t.voronoi(warped, PLATE_SCALE, "DISTANCE_TO_EDGE", w=w).outputs["Distance"]
    # Crack half-width wanders between hairline and about 6 cm.
    width = t.math("MULTIPLY", t.noise(t.offset(vec, (3.1, -7.7, 5.3)), 0.35, detail=1.0, w=w), 0.1 * PLATE_SCALE)
    crack = t.math("LESS_THAN", edge, t.math("SUBTRACT", width, 0.015 * PLATE_SCALE))
    cell = t.voronoi(warped, PLATE_SCALE, "F1", w=w)
    return crack, cell, edge, vec, w


def earth_material() -> bpy.types.Material:
    """The ground: cracked dried-earth plates, dust and moss patches, grit; moonlit, shaded or
    firelit from the light channels."""
    t = toon.Toon("earth")
    position = t.coords("World")
    crack, cell, edge, vec, w = _plates(t, position)
    toward = _plates(t, t.offset(position, (BEVEL * MOON[0], BEVEL * MOON[1], 0.0)))[0]
    away = _plates(t, t.offset(position, (-BEVEL * MOON[0], -BEVEL * MOON[1], 0.0)))[0]
    plate = t.split(cell.outputs["Color"])[0]

    def per_plate(seed: tuple[float, float, float], scale: float, threshold: float) -> toon.Socket:
        """Whole plates chosen by broad noise sampled at each plate's centre."""
        site = t.offset(cell.outputs["Position"], seed)
        return t.step(t.noise(site, scale, detail=1.0, w=cell.outputs["W"]), threshold)

    solid = t.invert(crack)
    lit_lip = t.both(solid, toward)  # the crack lies toward the moon: this edge faces it
    shade_lip = t.both(t.both(solid, away), t.invert(toward))
    # Fine hairline cracks inside some plates.
    hair_vec = t.warp(t.offset(vec, (11.0, 4.0, -6.0)), 2.0, 0.08, w=w)
    hair_edge = t.voronoi(hair_vec, 2.2, "DISTANCE_TO_EDGE", w=w).outputs["Distance"]
    hair_zone = t.step(t.noise(t.offset(vec, (-5.0, 9.0, 2.0)), 0.4, detail=1.0, w=w), 0.6)
    hair = t.both(t.both(t.math("LESS_THAN", hair_edge, 0.04), hair_zone), solid)
    # Plate tone: each plate its own shade, pulled darker or lighter by broad regions.
    region = t.noise(t.offset(vec, (7.0, 1.0, -3.0)), 0.16, detail=1.0, w=w)
    tone = t.math("ADD", t.math("MULTIPLY", plate, 0.5), region)
    level = t.math("ADD", 2.0, t.step(tone, 0.82))
    mottle = t.noise(t.offset(vec, (-2.0, -13.0, 8.0)), 2.4, detail=2.0, w=w)
    level = t.math("ADD", level, t.step(mottle, 0.67))
    level = t.math("SUBTRACT", level, t.math("LESS_THAN", mottle, 0.31))
    level = t.math("MAXIMUM", t.math("MINIMUM", level, 3.0), 2.0)
    level = t.select(lit_lip, level, t.math("ADD", level, 1.0))
    grit = t.step(t.noise(t.offset(vec, (19.0, -3.0, 1.0)), 9.0, detail=0.0, w=w), 0.75)
    level = t.select(grit, level, 4.0)
    level = t.select(t.either(shade_lip, hair), level, 1.0)
    level = t.select(crack, level, 0.0)
    # Families: bare earth, cool dust, moss; then shadow, then the firelight bands on top.
    # Plates in some regions are dusted pale purple; moss takes whole plates in damp hollows and
    # creeps out of the cracks around them.
    dust = per_plate((31.0, 17.0, -11.0), 0.2, 0.61)
    damp = t.noise(t.offset(vec, (-23.0, 5.0, 29.0)), 0.25, detail=1.0, w=w)
    creep = t.math("LESS_THAN", edge, t.math("MULTIPLY", t.step(damp, 0.6), 0.14 * PLATE_SCALE))
    moss = t.either(t.both(per_plate((-23.0, 5.0, 29.0), 0.25, 0.66), t.step(damp, 0.52)), creep)
    colour = t.level_ramp(level, EARTH)
    colour = t.mix(dust, colour, t.level_ramp(level, DUST))
    colour = t.mix(moss, colour, t.level_ramp(level, MOSS))
    colour = t.mix(t.math("LESS_THAN", t.key, 0.4), colour, t.level_ramp(level, SHADE))
    band = t.warm_band()
    for i, names in enumerate(FIRE, start=1):
        colour = t.mix(t.step(band, i - 0.5), colour, t.level_ramp(level, names))
    return t.finish(colour)


def _lit_by(t: toon.Toon, moon: list[tuple[float, str]], fire: list[str], rim: str | None) -> bpy.types.Material:
    colour = t.ramp(t.key, moon)
    if rim is not None:
        colour = t.mix(t.rim_edge(0.3, 0.5), colour, t.colour(rim))
    band = t.warm_band()
    for i, name in enumerate(fire, start=1):
        colour = t.mix(t.step(band, i - 0.5), colour, t.colour(name))
    return t.finish(colour)


def stone_material() -> bpy.types.Material:
    t = toon.Toon("stone")
    return _lit_by(t, [(0.0, "purple0"), (0.2, "purple2"), (0.5, "purple3"), (0.8, "purple4")], ["earth3", "earth4", "earth5", "earth5"], None)


def grass_material() -> bpy.types.Material:
    t = toon.Toon("dead_grass")
    return _lit_by(t, [(0.0, "earth1"), (0.2, "earth2"), (0.5, "earth3"), (0.8, "earth4")], ["earth4", "earth5", "earth5", "ember4"], "purple5")


# -- props --------------------------------------------------------------------------------------


def _scatter(seed: int = 7) -> list[tuple[str, float, float, float, float]]:
    """Props in one tile square: ``(kind, u, v, size, angle)``, u/v in [0, TILE_M)."""
    rng = random.Random(seed)
    props = []
    for _ in range(26):  # stone clusters, often with a tuft of dead grass sheltering by them
        cu, cv = rng.uniform(0, TILE_M), rng.uniform(0, TILE_M)
        for _ in range(rng.randint(1, 4)):
            props.append(("stone", cu + rng.gauss(0, 0.45), cv + rng.gauss(0, 0.45), rng.uniform(0.08, 0.22), rng.uniform(0, math.tau)))
        if rng.random() < 0.55:
            props.append(("tuft", cu + rng.gauss(0, 0.5), cv + rng.gauss(0, 0.5), rng.uniform(0.8, 1.2), rng.uniform(0, math.tau)))
    for _ in range(36):  # lone pebbles
        props.append(("stone", rng.uniform(0, TILE_M), rng.uniform(0, TILE_M), rng.uniform(0.06, 0.12), rng.uniform(0, math.tau)))
    for _ in range(12):  # lone tufts
        props.append(("tuft", rng.uniform(0, TILE_M), rng.uniform(0, TILE_M), rng.uniform(0.7, 1.1), rng.uniform(0, math.tau)))
    return [(kind, u % TILE_M, v % TILE_M, size, angle) for kind, u, v, size, angle in props]


def _clear_of_building(u: float, v: float) -> bool:
    du = (u + TILE_M / 2) % TILE_M - TILE_M / 2
    dv = (v + TILE_M / 2) % TILE_M - TILE_M / 2
    x, y = uv_to_xy(du, dv)
    return max(abs(x), abs(y)) > BUILDING_CLEARANCE


def _stone(body: mesh.Body, x: float, y: float, size: float, angle: float, rng: random.Random) -> None:
    radii = (size, size * rng.uniform(0.6, 0.95), size * rng.uniform(0.45, 0.7))
    rotation = Euler((rng.uniform(-0.25, 0.25), rng.uniform(-0.25, 0.25), angle)).to_matrix()
    body.ellipsoid((x, y, radii[2] * 0.35), radii, weights={}, segments=8, rings=5, rotation=rotation)


def _tuft(body: mesh.Body, x: float, y: float, size: float, angle: float, rng: random.Random) -> None:
    for i in range(rng.randint(6, 10)):
        heading = angle + i * 2.4 + rng.uniform(-0.4, 0.4)
        lean = math.radians(rng.uniform(12, 50))
        length = size * rng.uniform(0.25, 0.45)
        out = Vector((math.cos(heading), math.sin(heading), 0.0))
        base = Vector((x, y, 0.0)) + out * rng.uniform(0.0, 0.05)
        mid = base + out * (math.sin(lean) * length * 0.45) + Vector((0, 0, math.cos(lean) * length * 0.55))
        tip = base + out * (math.sin(lean) * length * 1.15) + Vector((0, 0, math.cos(lean) * length * 0.8))
        body.tube([base, mid, tip], [0.035, 0.024, 0.006], weights=lambda _u: {}, segments=5, samples=3, caps=("flat", "point"))


def props(sc: bpy.types.Scene, u_range: tuple[float, float], v_range: tuple[float, float]) -> list[bpy.types.Object]:
    """Stones and dead grass covering ``u_range`` x ``v_range`` (metres), tile copies included."""
    stones, tufts = mesh.Body(), mesh.Body()
    margin = 1.5
    for index, (kind, u, v, size, angle) in enumerate(_scatter()):
        if not _clear_of_building(u, v):
            continue
        for i in range(math.floor((u_range[0] - margin - u) / TILE_M), math.ceil((u_range[1] + margin - u) / TILE_M) + 1):
            for j in range(math.floor((v_range[0] - margin - v) / TILE_M), math.ceil((v_range[1] + margin - v) / TILE_M) + 1):
                cu, cv = u + i * TILE_M, v + j * TILE_M
                if not (u_range[0] - margin <= cu <= u_range[1] + margin and v_range[0] - margin <= cv <= v_range[1] + margin):
                    continue
                x, y = uv_to_xy(cu, cv)
                rng = random.Random(1000 + index)  # same shape in every copy
                if kind == "stone":
                    _stone(stones, x, y, size, angle, rng)
                else:
                    _tuft(tufts, x, y, size, angle, rng)
    objects = []
    if stones.verts:
        objects.append(stones.build("stones", [stone_material()]))
    if tufts.verts:
        objects.append(tufts.build("dead_grass", [grass_material()]))
    return objects


def ground_plane(sc: bpy.types.Scene, u_range: tuple[float, float], v_range: tuple[float, float]) -> bpy.types.Object:
    """A flat quad with the earth material covering ``u_range`` x ``v_range`` plus a margin."""
    (u0, u1), (v0, v1) = u_range, v_range
    corners = [uv_to_xy(u, v) for u, v in ((u0 - 2, v0 - 2), (u1 + 2, v0 - 2), (u1 + 2, v1 + 2), (u0 - 2, v1 + 2))]
    data = bpy.data.meshes.new("ground")
    data.from_pydata([(x, y, 0.0) for x, y in corners], [], [(0, 1, 2, 3)])
    if data.polygons[0].normal.z < 0:
        data.flip_normals()
    data.materials.append(earth_material())
    obj = bpy.data.objects.new("Ground", data)
    obj.visible_shadow = False  # receives shadows only: no self-shadowing acne
    sc.collection.objects.link(obj)
    return obj


# -- bake ---------------------------------------------------------------------------------------

SEAM_CHECK_PX = (32, 16)
"""Extra render past the right and bottom edges, compared with the tile's start to prove it wraps."""


def build(u_range: tuple[float, float], v_range: tuple[float, float]) -> bpy.types.Scene:
    sc = scene.reset()
    scene.moonlight(sc, contact_shadow=False)
    ground_plane(sc, u_range, v_range)
    props(sc, u_range, v_range)
    return sc


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    w, h = TILE_PX
    ew, eh = w + SEAM_CHECK_PX[0], h + SEAM_CHECK_PX[1]
    sc = build((0.0, ew / scene.PPM), (0.0, eh * 2.0 / scene.PPM))
    if save_blend:
        cache.mkdir(parents=True, exist_ok=True)
        bpy.ops.wm.save_as_mainfile(filepath=str(cache / f"{NAME}.blend"), check_existing=False)
    scene.iso_camera(sc, ew, eh, (0, 0), render.SUPERSAMPLE)
    small = render.downsample(render.classify(render.render(sc), markers=False), VOTE)
    right = np.argwhere(small[:, w:] != small[:, : ew - w])
    below = np.argwhere(small[h:, :] != small[: eh - h, :])
    seam = len(right) + len(below)
    print(f"[eot] seam check: {seam} mismatched pixels across the tile's wrap {right[:6].tolist()} {below[:6].tolist()}")
    if seam > 8:
        raise SystemExit(f"[eot] the ground tile does not wrap ({seam} pixels differ): check the props' tile copies")
    tile = render.to_rgba(small[:h, :w])
    render.write_png(app_dir / OUTPUT, tile)
    print(f"[eot] wrote {app_dir / OUTPUT} ({w}x{h})")
    counts = np.bincount(small[:h, :w].ravel(), minlength=len(palette.PALETTE))
    used = {palette.PALETTE[i]: int(c) for i, c in enumerate(counts) if c}
    print(f"[eot] ground colours: {used}")
    render.write_png(cache / "preview" / f"{NAME}.png", np.tile(tile, (2, 2, 1)))
