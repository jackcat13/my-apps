#!/usr/bin/env python3
"""Procedural low-poly 3D dark-gothic asset generator for End of Times (Blender 4.x/5.x).

Builds clean, silhouette-driven isometric 3D models tailored to End of Times's dark
survival-horror ambiance (cool desaturated purple-blue weathered stone/timber with warm
torch-orange doorways/braziers and purple-magenta Dark Essence crystals), then exports
standard .glb files ready for render_sheet.py + pack_atlas.py.

Usage:
    blender -b -P apps/end-of-times/tools/art-rig/build_procedural.py -- \
        --asset all --out-dir /tmp/eot_meshes
"""

from __future__ import annotations

import argparse
import math
import random
import sys

import bmesh
import bpy
from mathutils import Euler, Matrix, Vector


def parse_args() -> argparse.Namespace:
    argv = sys.argv
    argv = argv[argv.index("--") + 1 :] if "--" in argv else []
    parser = argparse.ArgumentParser(description="Build procedural dark-gothic .glb assets in Blender.")
    parser.add_argument(
        "--asset",
        choices=("main_building", "palisade_wall", "dark_essence_node", "all"),
        default="all",
        help="Which procedural asset to generate (default: all)",
    )
    parser.add_argument("--out-dir", required=True, help="Output directory for generated .glb files")
    return parser.parse_args(argv)


def clear_scene() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)


def make_principled_mat(name: str, rgba: tuple[float, float, float, float], roughness: float = 0.85) -> bpy.types.Material:
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    bsdf.inputs["Base Color"].default_value = rgba
    bsdf.inputs["Roughness"].default_value = roughness
    return mat


def make_emissive_mat(name: str, rgba: tuple[float, float, float, float], strength: float = 2.2) -> bpy.types.Material:
    """Pure Emission material — preserved by render_sheet.py --toon so glows stay bright."""
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()
    em = nt.nodes.new("ShaderNodeEmission")
    em.inputs["Color"].default_value = rgba
    em.inputs["Strength"].default_value = strength
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    nt.links.new(em.outputs["Emission"], out.inputs["Surface"])
    return mat


def add_box(
    name: str,
    size: tuple[float, float, float],
    loc: tuple[float, float, float],
    mat: bpy.types.Material,
    rot: tuple[float, float, float] = (0.0, 0.0, 0.0),
) -> bpy.types.Object:
    mesh = bpy.data.meshes.new(name)
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.scale(bm, vec=Vector(size), verts=bm.verts)
    bm.to_mesh(mesh)
    bm.free()

    obj = bpy.data.objects.new(name, mesh)
    obj.location = loc
    obj.rotation_euler = Euler(rot, "XYZ")
    obj.data.materials.append(mat)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def add_prism_roof(
    name: str,
    length_x: float,
    width_y: float,
    height_z: float,
    loc: tuple[float, float, float],
    mat: bpy.types.Material,
    rot_z: float = 0.0,
) -> bpy.types.Object:
    """Triangular gable roof prism centered in XY, base at z=0, ridge along X."""
    hx = length_x * 0.5
    hy = width_y * 0.5
    verts = [
        (-hx, -hy, 0.0),
        (hx, -hy, 0.0),
        (hx, hy, 0.0),
        (-hx, hy, 0.0),
        (-hx, 0.0, height_z),
        (hx, 0.0, height_z),
    ]
    faces = [
        (0, 1, 2, 3),  # base
        (0, 1, 5, 4),  # -Y slope
        (2, 3, 4, 5),  # +Y slope
        (0, 4, 3),     # -X gable
        (1, 2, 5),     # +X gable
    ]
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(verts, [], faces)
    mesh.update()

    obj = bpy.data.objects.new(name, mesh)
    obj.location = loc
    obj.rotation_euler = Euler((0.0, 0.0, rot_z), "XYZ")
    obj.data.materials.append(mat)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def add_cone(
    name: str,
    radius1: float,
    radius2: float,
    depth: float,
    segments: int,
    loc: tuple[float, float, float],
    mat: bpy.types.Material,
    rot: tuple[float, float, float] = (0.0, 0.0, 0.0),
) -> bpy.types.Object:
    mesh = bpy.data.meshes.new(name)
    bm = bmesh.new()
    bmesh.ops.create_cone(
        bm,
        cap_ends=True,
        cap_tris=False,
        segments=segments,
        radius1=radius1,
        radius2=radius2,
        depth=depth,
    )
    bm.to_mesh(mesh)
    bm.free()

    obj = bpy.data.objects.new(name, mesh)
    obj.location = loc
    obj.rotation_euler = Euler(rot, "XYZ")
    obj.data.materials.append(mat)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def build_main_building() -> None:
    """Dark gothic fortified survivor hall with belfry, chimney, and warm glowing doorway."""
    clear_scene()
    rng = random.Random(42)

    stone_dark = make_principled_mat("StoneDark", (0.24, 0.21, 0.34, 1.0))
    stone_mid = make_principled_mat("StoneMid", (0.34, 0.30, 0.46, 1.0))
    slate_roof = make_principled_mat("SlateRoof", (0.22, 0.20, 0.35, 1.0))
    slate_alt = make_principled_mat("SlateAlt", (0.29, 0.26, 0.43, 1.0))
    timber = make_principled_mat("Timber", (0.36, 0.27, 0.21, 1.0))
    plaster = make_principled_mat("Plaster", (0.38, 0.35, 0.45, 1.0))
    moss = make_principled_mat("Moss", (0.22, 0.27, 0.18, 1.0))
    iron = make_principled_mat("Iron", (0.10, 0.09, 0.14, 1.0))
    warm_glow = make_emissive_mat("WarmGlow", (1.0, 0.56, 0.18, 1.0), strength=2.6)
    flame_core = make_emissive_mat("FlameCore", (1.0, 0.88, 0.52, 1.0), strength=3.2)

    # 1. Stepped stone foundation plinth (3x3 tile feel)
    add_box("Foundation", (3.6, 2.8, 0.55), (0.0, 0.0, 0.275), stone_dark)
    # Corner stone buttresses
    for sx in (-1.75, 1.75):
        for sy in (-1.35, 1.35):
            add_box(f"Buttress_{sx}_{sy}", (0.42, 0.42, 0.9), (sx, sy, 0.45), stone_mid)

    # 2. Main hall body + recessed plaster walls
    add_box("HallBody", (3.2, 2.4, 1.45), (0.0, 0.0, 1.25), plaster)

    # Half-timber framing beams around walls
    for x in (-1.6, -0.55, 0.55, 1.6):
        for sy in (-1.22, 1.22):
            add_box(f"PostY_{x}_{sy}", (0.16, 0.14, 1.5), (x, sy, 1.25), timber)
    for y in (-1.2, 0.0, 1.2):
        for sx in (-1.62, 1.62):
            add_box(f"PostX_{sx}_{y}", (0.14, 0.16, 1.5), (sx, y, 1.25), timber)
    # Horizontal timber belt + eaves beams
    for z in (0.6, 1.95):
        add_box(f"BeltFront_{z}", (3.4, 0.16, 0.16), (0.0, -1.22, z), timber)
        add_box(f"BeltBack_{z}", (3.4, 0.16, 0.16), (0.0, 1.22, z), timber)
        add_box(f"BeltLeft_{z}", (0.16, 2.55, 0.16), (-1.62, 0.0, z), timber)
        add_box(f"BeltRight_{z}", (0.16, 2.55, 0.16), (1.62, 0.0, z), timber)

    # 3. Cross-wing entrance porch on the -Y (front) face
    add_box("PorchBase", (1.45, 0.95, 0.55), (0.45, -1.55, 0.275), stone_dark)
    add_box("PorchBody", (1.3, 0.85, 1.35), (0.45, -1.52, 1.20), plaster)
    # 3-piece stone doorway arch (left jamb, right jamb, lintel) — no coplanar overlap with DoorGlow
    add_box("DoorJambL", (0.16, 0.22, 1.08), (0.08, -1.96, 1.04), stone_mid)
    add_box("DoorJambR", (0.16, 0.22, 1.08), (0.82, -1.96, 1.04), stone_mid)
    add_box("DoorLintel", (0.94, 0.26, 0.20), (0.45, -1.97, 1.62), stone_mid)
    # Clean warm glowing doorway + bright core (sits proud of PorchBody front face at y=-1.945)
    add_box("DoorGlow", (0.58, 0.08, 0.96), (0.45, -1.99, 1.02), warm_glow)
    add_box("DoorGlowCore", (0.34, 0.06, 0.56), (0.45, -2.01, 0.88), flame_core)
    # Stone entry steps
    add_box("Step1", (1.05, 0.35, 0.22), (0.45, -2.18, 0.11), stone_mid)
    add_box("Step2", (0.90, 0.25, 0.36), (0.45, -2.04, 0.18), stone_mid)

    # Warm glowing framed windows (4-bar surround with glow sitting cleanly inside, zero z-fighting)
    for wx in (-0.95,):
        add_box("WinTopF", (0.56, 0.14, 0.10), (wx, -1.25, 1.56), timber)
        add_box("WinBotF", (0.56, 0.14, 0.10), (wx, -1.25, 1.08), timber)
        add_box("WinSideLF", (0.10, 0.14, 0.44), (wx - 0.23, -1.25, 1.32), timber)
        add_box("WinSideRF", (0.10, 0.14, 0.44), (wx + 0.23, -1.25, 1.32), timber)
        add_box("WinGlowFront", (0.36, 0.06, 0.38), (wx, -1.26, 1.32), warm_glow)
    for wy in (-0.52, 0.52):
        add_box(f"WinTopR_{wy}", (0.14, 0.56, 0.10), (1.65, wy, 1.56), timber)
        add_box(f"WinBotR_{wy}", (0.14, 0.56, 0.10), (1.65, wy, 1.08), timber)
        add_box(f"WinSideLR_{wy}", (0.14, 0.10, 0.44), (1.65, wy - 0.23, 1.32), timber)
        add_box(f"WinSideRR_{wy}", (0.14, 0.10, 0.44), (1.65, wy + 0.23, 1.32), timber)
        add_box(f"WinGlowRight_{wy}", (0.06, 0.36, 0.38), (1.66, wy, 1.32), warm_glow)

    # 4. Steep gothic pitched roofs (main + porch cross-gable)
    add_prism_roof("MainRoof", 3.95, 3.05, 1.65, (0.0, 0.0, 1.95), slate_roof)
    add_prism_roof("PorchRoof", 1.35, 1.65, 1.15, (0.45, -1.45, 1.85), slate_alt, rot_z=math.pi / 2.0)

    # Ridge beam + iron defensive spikes along ridge
    add_box("RidgeBeam", (4.05, 0.20, 0.22), (0.0, 0.0, 3.60), timber)
    for sx in (-1.75, -1.0, -0.25, 0.5, 1.25, 1.75):
        add_cone(f"Spike_{sx}", 0.07, 0.01, 0.42, 4, (sx, 0.0, 3.88), iron)

    # Staggered weathered slate shingles & broken roof ribs for crisp pixel texture on slopes
    slope_angle = math.atan2(1.65, 1.525)
    for row in range(6):
        frac = (row + 0.45) / 6.0
        z_pos = 1.98 + frac * 1.56
        y_off = (1.0 - frac) * 1.48 + 0.05
        for col in range(6):
            if rng.random() < 0.22:
                continue  # occasional missing/broken shingle gap
            sx = -1.55 + col * 0.62 + (0.16 if row % 2 else 0.0)
            mat = slate_alt if (row + col) % 2 == 0 else stone_dark
            add_box(
                f"ShingleF_{row}_{col}",
                (0.50, 0.24, 0.07),
                (sx, -y_off, z_pos),
                mat,
                (slope_angle, 0.0, 0.0),
            )
            add_box(
                f"ShingleB_{row}_{col}",
                (0.50, 0.24, 0.07),
                (sx, y_off, z_pos),
                mat,
                (-slope_angle, 0.0, 0.0),
            )

    # 5. Gothic bell tower / belfry cupola on the -X ridge
    add_box("BelfryBase", (0.85, 0.85, 0.72), (-0.85, 0.0, 3.68), timber)
    for bx in (-1.20, -0.50):
        for by in (-0.35, 0.35):
            add_box(f"BelfryPost_{bx}_{by}", (0.12, 0.12, 0.62), (bx, by, 4.22), timber)
    add_cone("BelfrySpire", 0.76, 0.04, 1.15, 4, (-0.85, 0.0, 5.05), slate_alt, (0.0, 0.0, math.pi / 4.0))
    add_cone("BelfryFinial", 0.05, 0.01, 0.45, 4, (-0.85, 0.0, 5.78), iron)

    # 6. Weathered stone chimney on the +X / +Y slope
    add_box("Chimney", (0.62, 0.62, 1.55), (1.10, 0.72, 3.35), stone_mid)
    add_box("ChimneyCap", (0.76, 0.76, 0.16), (1.10, 0.72, 4.16), stone_dark)

    # 7. Exterior stone brazier / campfire beside the entrance steps
    add_cone("BrazierBowl", 0.36, 0.24, 0.36, 6, (-0.55, -2.05, 0.20), stone_dark)
    add_cone("BrazierFlameOuter", 0.24, 0.03, 0.55, 5, (-0.55, -2.05, 0.58), warm_glow)
    add_cone("BrazierFlameCore", 0.14, 0.02, 0.35, 5, (-0.55, -2.05, 0.52), flame_core)

    # 8. Moss & rubble tufts around foundation base
    for i in range(8):
        ang = rng.uniform(0.0, math.tau)
        rx = math.cos(ang) * rng.uniform(1.55, 1.95)
        ry = math.sin(ang) * rng.uniform(1.15, 1.55)
        add_box(f"Moss_{i}", (rng.uniform(0.25, 0.45), rng.uniform(0.25, 0.45), 0.18), (rx, ry, 0.09), moss)


def build_palisade_wall() -> None:
    """Modular 2m-wide sharpened timber palisade wall segment with lashed beams & stakes."""
    clear_scene()
    rng = random.Random(7)

    timber_dark = make_principled_mat("TimberDark", (0.26, 0.19, 0.15, 1.0))
    timber_mid = make_principled_mat("TimberMid", (0.38, 0.28, 0.21, 1.0))
    stone_base = make_principled_mat("StoneBase", (0.26, 0.23, 0.36, 1.0))
    iron = make_principled_mat("Iron", (0.11, 0.10, 0.15, 1.0))

    # Row of 7 vertical sharpened logs spanning X in [-1.0, +1.0] (1 tile wide)
    num_logs = 7
    for i in range(num_logs):
        x = -0.90 + i * (1.80 / (num_logs - 1))
        h = rng.uniform(1.45, 1.80)
        r = rng.uniform(0.13, 0.16)
        tilt_x = rng.uniform(-0.05, 0.05)
        tilt_y = rng.uniform(-0.05, 0.05)
        mat = timber_mid if i % 2 == 0 else timber_dark
        add_cone(f"Log_{i}", r, r * 0.92, h, 7, (x, 0.0, h * 0.5), mat, (tilt_x, tilt_y, 0.0))
        add_cone(f"Tip_{i}", r * 0.92, 0.02, 0.34, 7, (x, 0.0, h + 0.16), mat, (tilt_x, tilt_y, 0.0))

    # Two horizontal bracing beams + iron bands
    for z in (0.48, 1.12):
        add_box(f"Crossbeam_{z}", (2.05, 0.16, 0.16), (0.0, 0.14, z), timber_dark)
        add_box(f"IronStrapL_{z}", (0.14, 0.38, 0.20), (-0.65, 0.05, z), iron)
        add_box(f"IronStrapR_{z}", (0.14, 0.38, 0.20), (0.65, 0.05, z), iron)

    # Angled forward defensive stakes + base stones
    for sx in (-0.62, 0.0, 0.62):
        add_cone(f"Stake_{sx}", 0.07, 0.015, 0.95, 6, (sx, -0.32, 0.35), timber_mid, (-0.75, 0.0, 0.0))
        add_box(f"BaseStone_{sx}", (0.38, 0.32, 0.22), (sx, -0.10, 0.11), stone_base)


def build_dark_essence_node() -> None:
    """Fractured dark slate rock outcrop with glowing purple-magenta Dark Essence crystals."""
    clear_scene()
    rng = random.Random(13)

    obsidian = make_principled_mat("Obsidian", (0.16, 0.13, 0.24, 1.0))
    slate = make_principled_mat("Slate", (0.28, 0.24, 0.40, 1.0))
    # Semi-emissive (strength < 2.0) tells render_sheet.py to apply a faceted self-lit cel ramp
    crystal_mid = make_emissive_mat("EssenceMid", (0.72, 0.24, 0.88, 1.0), strength=1.2)
    crystal_core = make_emissive_mat("EssenceCore", (0.94, 0.56, 1.0, 1.0), strength=1.5)

    # Craggy dark stone base ring
    add_cone("BaseRock", 0.95, 0.68, 0.42, 7, (0.0, 0.0, 0.21), obsidian)
    for i in range(6):
        ang = i * (math.tau / 6.0) + rng.uniform(-0.2, 0.2)
        rx = math.cos(ang) * 0.68
        ry = math.sin(ang) * 0.68
        add_box(
            f"RimRock_{i}",
            (rng.uniform(0.35, 0.52), rng.uniform(0.32, 0.46), rng.uniform(0.28, 0.48)),
            (rx, ry, 0.22),
            slate if i % 2 == 0 else obsidian,
            (rng.uniform(-0.2, 0.2), rng.uniform(-0.2, 0.2), ang),
        )

    # Central glowing Dark Essence crystal spire + 4 angled shard satellites
    add_cone("MainSpireBase", 0.28, 0.24, 1.05, 6, (0.0, 0.0, 0.78), crystal_mid)
    add_cone("MainSpireTip", 0.24, 0.02, 0.48, 6, (0.0, 0.0, 1.54), crystal_core)

    satellites = [
        (0.34, 0.16, 0.58, 0.14, 0.85, (0.28, -0.35, 0.2)),
        (-0.32, 0.22, 0.54, 0.13, 0.78, (0.32, 0.36, -0.4)),
        (0.18, -0.34, 0.50, 0.12, 0.72, (-0.38, -0.22, 0.5)),
        (-0.24, -0.28, 0.46, 0.11, 0.65, (-0.30, 0.30, 0.1)),
    ]
    for i, (x, y, z, r, h, rot) in enumerate(satellites):
        mat = crystal_core if i == 0 else crystal_mid
        add_cone(f"Shard_{i}", r, 0.02, h, 5, (x, y, z), mat, rot)


def export_glb(path: str) -> None:
    import os

    os.makedirs(os.path.dirname(path), exist_ok=True)
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB")
    print(f"Exported procedural mesh -> {path}")


def main() -> None:
    import os

    args = parse_args()
    builders = {
        "main_building": build_main_building,
        "palisade_wall": build_palisade_wall,
        "dark_essence_node": build_dark_essence_node,
    }
    targets = list(builders.keys()) if args.asset == "all" else [args.asset]
    for name in targets:
        builders[name]()
        export_glb(os.path.join(args.out_dir, f"{name}.glb"))


if __name__ == "__main__":
    main()
