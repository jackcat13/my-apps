#!/usr/bin/env python3
"""Headless Blender 4.x isometric pixel-art renderer for End of Times.

Imports a rigged/animated 3D model (.glb/.gltf/.fbx/.obj), builds a locked 2:1
isometric dimetric orthographic camera + Inmost-style high-contrast toon lighting
rig, and renders crisp, anti-aliasing-free transparent PNG frames across 8, 4,
or 1 compass directions.

Usage:
    blender -b -P apps/end-of-times/tools/art-rig/render_sheet.py -- \\
        --model path/to/monster_grunt.glb \\
        --out-dir /tmp/grunt_frames \\
        --frame-size 64 \\
        --frames 6 \\
        --directions 8 \\
        --toon
"""

from __future__ import annotations

import argparse
import math
import os
import sys

import bpy
from mathutils import Vector

# Matches apps/end-of-times/src/world.rs::ENEMY_DIRECTION_SPRITES order:
# 0: E, 1: NE, 2: N, 3: NW, 4: W, 5: SW, 6: S, 7: SE
DIRECTIONS_8 = [
    ("e", 0.0),
    ("ne", 45.0),
    ("n", 90.0),
    ("nw", 135.0),
    ("w", 180.0),
    ("sw", 225.0),
    ("s", 270.0),
    ("se", 315.0),
]

DIRECTIONS_4 = [
    ("e", 0.0),
    ("n", 90.0),
    ("w", 180.0),
    ("s", 270.0),
]

DIRECTIONS_1 = [
    ("iso", 0.0),
]


def parse_args() -> argparse.Namespace:
    argv = sys.argv
    if "--" in argv:
        argv = argv[argv.index("--") + 1 :]
    else:
        argv = []

    parser = argparse.ArgumentParser(
        description="Render 2:1 isometric pixel-art sprite frames in headless Blender."
    )
    parser.add_argument("--model", required=True, help="Path to .glb/.gltf/.fbx/.obj model")
    parser.add_argument("--out-dir", required=True, help="Output directory for raw PNG frames")
    parser.add_argument("--frame-size", type=int, default=64, help="Square frame size in px (default: 64)")
    parser.add_argument(
        "--frames",
        type=int,
        default=6,
        help="Number of animation frames to sample (0 = every frame of the clip, e.g. native 60fps)",
    )
    parser.add_argument(
        "--directions",
        type=int,
        choices=(1, 4, 8),
        default=8,
        help="Compass directions to render: 8 (units), 4 (walls), 1 (buildings)",
    )
    parser.add_argument("--frame-start", type=int, default=None, help="Override animation start frame")
    parser.add_argument("--frame-end", type=int, default=None, help="Override animation end frame")
    parser.add_argument("--action", type=str, default=None, help="Optional Blender Action name to activate")
    parser.add_argument(
        "--target-height",
        type=float,
        default=1.6,
        help="Normalize imported model height to this many Blender meters (default: 1.6; 0 = keep raw scale)",
    )
    parser.add_argument(
        "--ppu",
        type=float,
        default=32.0,
        help="Pixels per Blender meter (default: 32.0 -> 2m tile = 64x32 px diamond)",
    )
    parser.add_argument(
        "--yaw-offset",
        type=float,
        default=0.0,
        help="Extra Z rotation in degrees if the imported model does not face +X (East) by default",
    )
    parser.add_argument(
        "--toon",
        action="store_true",
        help="Apply hard cel-shaded toon ramps (Inmost crushed-black shadow look) to imported materials",
    )
    parser.add_argument(
        "--tint",
        type=str,
        default=None,
        help="Optional #RRGGBB color tint to darken/recolor materials under --toon (e.g. '#261d3d' for dark silhouette monsters)",
    )
    parser.add_argument(
        "--normal-map",
        action="store_true",
        help="Also render matching tangent/camera-space normal map frames into <out-dir>/normals/",
    )
    parser.add_argument(
        "--keep-root-motion",
        action="store_true",
        help="Do not auto-center the subject horizontally per frame (default: auto-center so non-In-Place Mixamo clips never walk out of frame)",
    )
    return parser.parse_args(argv)


def clear_scene() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)


def import_model(path: str) -> list[bpy.types.Object]:
    ext = os.path.splitext(path)[1].lower()
    before = set(bpy.data.objects)
    if ext in (".glb", ".gltf"):
        bpy.ops.import_scene.gltf(filepath=path)
    elif ext == ".fbx":
        bpy.ops.import_scene.fbx(filepath=path)
    elif ext == ".obj":
        bpy.ops.wm.obj_import(filepath=path)
    else:
        raise ValueError(f"Unsupported model extension: {ext}")
    return [obj for obj in bpy.data.objects if obj not in before]


def build_pivot_and_normalize(
    imported: list[bpy.types.Object], target_height: float
) -> tuple[bpy.types.Object, list[bpy.types.Object]]:
    pivot = bpy.data.objects.new("ArtRigPivot", None)
    bpy.context.scene.collection.objects.link(pivot)

    roots = [obj for obj in imported if obj.parent is None]
    for obj in roots:
        obj.parent = pivot

    bpy.context.view_layer.update()

    meshes = [obj for obj in imported if obj.type == "MESH"]
    if not meshes:
        raise RuntimeError("Imported model contains no mesh objects.")

    min_v = Vector((math.inf, math.inf, math.inf))
    max_v = Vector((-math.inf, -math.inf, -math.inf))
    for obj in meshes:
        for corner in obj.bound_box:
            world_c = obj.matrix_world @ Vector(corner)
            min_v.x = min(min_v.x, world_c.x)
            min_v.y = min(min_v.y, world_c.y)
            min_v.z = min(min_v.z, world_c.z)
            max_v.x = max(max_v.x, world_c.x)
            max_v.y = max(max_v.y, world_c.y)
            max_v.z = max(max_v.z, world_c.z)

    center_x = 0.5 * (min_v.x + max_v.x)
    center_y = 0.5 * (min_v.y + max_v.y)
    height = max(max_v.z - min_v.z, 1e-4)
    scale = (target_height / height) if target_height > 0.0 else 1.0

    for obj in roots:
        obj.location.x -= center_x
        obj.location.y -= center_y
        obj.location.z -= min_v.z
    pivot.scale = (scale, scale, scale)
    bpy.context.view_layer.update()
    return pivot, meshes


def _parse_hex_rgba(hex_color: str) -> tuple[float, float, float, float]:
    s = hex_color.strip().lstrip("#")
    if len(s) != 6:
        raise ValueError(f"Expected #RRGGBB hex color, got: {hex_color!r}")
    return (int(s[0:2], 16) / 255.0, int(s[2:4], 16) / 255.0, int(s[4:6], 16) / 255.0, 1.0)


def apply_toon_shading(meshes: list[bpy.types.Object], tint_hex: str | None = None) -> None:
    """Convert imported materials (textured or vertex-colored) into hard-stepped cel shading."""
    tint_rgba = _parse_hex_rgba(tint_hex) if tint_hex else None
    visited: set[bpy.types.Material] = set()
    for obj in meshes:
        has_vertex_colors = bool(getattr(obj.data, "color_attributes", None))
        if not obj.material_slots:
            mat = bpy.data.materials.new(f"{obj.name}_ToonMat")
            mat.use_nodes = True
            obj.data.materials.append(mat)

        for slot in obj.material_slots:
            mat = slot.material
            if mat is None or mat in visited:
                continue
            visited.add(mat)
            mat.use_nodes = True
            nt = mat.node_tree
            nodes = nt.nodes
            links = nt.links

            principled = next((n for n in nodes if n.type == "BSDF_PRINCIPLED"), None)
            output = next((n for n in nodes if n.type == "OUTPUT_MATERIAL"), None)
            if principled is None or output is None:
                continue

            # Preserve *non-black* emissive materials (torches, glowing doorways, Dark Essence
            # crystals). Mixamo FBX imports often set Emission Strength = 1.0 with Emission Color
            # = (0, 0, 0) (pure black), so we must check that the emission color is actually lit.
            em_strength_input = principled.inputs.get("Emission Strength")
            em_color_input = principled.inputs.get("Emission Color")
            em_color = tuple(em_color_input.default_value) if em_color_input is not None else (0.0, 0.0, 0.0, 1.0)
            if (
                em_strength_input is not None
                and em_strength_input.default_value > 0.0
                and max(em_color[:3]) > 0.05
            ):
                if em_strength_input.default_value >= 2.0:
                    emission = nodes.new("ShaderNodeEmission")
                    emission.inputs["Color"].default_value = em_color
                    emission.inputs["Strength"].default_value = 1.0
                    links.new(emission.outputs["Emission"], output.inputs["Surface"])
                else:
                    diffuse = nodes.new("ShaderNodeBsdfDiffuse")
                    diffuse.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0)
                    s2rgb = nodes.new("ShaderNodeShaderToRGB")
                    ramp = nodes.new("ShaderNodeValToRGB")
                    ramp.color_ramp.interpolation = "CONSTANT"
                    e0 = ramp.color_ramp.elements[0]
                    e0.position = 0.0
                    e0.color = (0.38, 0.22, 0.48, 1.0)
                    e1 = ramp.color_ramp.elements[1]
                    e1.position = 0.30
                    e1.color = (0.76, 0.52, 0.88, 1.0)
                    e2 = ramp.color_ramp.elements.new(0.65)
                    e2.color = (1.15, 0.95, 1.20, 1.0)

                    mix = nodes.new("ShaderNodeMix")
                    mix.data_type = "RGBA"
                    mix.blend_type = "MULTIPLY"
                    mix.inputs["Factor"].default_value = 1.0
                    mix.inputs[6].default_value = em_color

                    emission = nodes.new("ShaderNodeEmission")
                    links.new(diffuse.outputs["BSDF"], s2rgb.inputs["Shader"])
                    links.new(s2rgb.outputs["Color"], ramp.inputs["Fac"])
                    links.new(ramp.outputs["Color"], mix.inputs[7])
                    links.new(mix.outputs[2], emission.inputs["Color"])
                    links.new(emission.outputs["Emission"], output.inputs["Surface"])
                continue

            base_color_input = principled.inputs["Base Color"]
            base_color_link = base_color_input.links[0] if base_color_input.is_linked else None
            base_color_val = tuple(base_color_input.default_value)

            diffuse = nodes.new("ShaderNodeBsdfDiffuse")
            diffuse.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0)
            s2rgb = nodes.new("ShaderNodeShaderToRGB")
            ramp = nodes.new("ShaderNodeValToRGB")
            ramp.color_ramp.interpolation = "CONSTANT"
            # Crushed black shadow -> dark purple-blue mid -> lit highlight
            e0 = ramp.color_ramp.elements[0]
            e0.position = 0.0
            e0.color = (0.04, 0.03, 0.07, 1.0)
            e1 = ramp.color_ramp.elements[1]
            e1.position = 0.28
            e1.color = (0.28, 0.25, 0.42, 1.0)
            e2 = ramp.color_ramp.elements.new(0.68)
            e2.color = (0.85, 0.82, 0.95, 1.0)

            mix = nodes.new("ShaderNodeMix")
            mix.data_type = "RGBA"
            mix.blend_type = "MULTIPLY"
            mix.inputs["Factor"].default_value = 1.0
            if tint_rgba is not None:
                # Override diffuse base with a dark silhouette tint so any Mixamo/CC0 monster
                # matches End of Times's near-black purple-rimmed creature look.
                mix.inputs[6].default_value = tint_rgba
            elif base_color_link is not None:
                links.new(base_color_link.from_socket, mix.inputs[6])
            elif has_vertex_colors:
                # TripoSR .glb exports store colors in the mesh's Color Attribute (COLOR_0)
                vcol = nodes.new("ShaderNodeVertexColor")
                vcol.layer_name = obj.data.color_attributes[0].name
                links.new(vcol.outputs["Color"], mix.inputs[6])
            else:
                mix.inputs[6].default_value = base_color_val

            emission = nodes.new("ShaderNodeEmission")

            links.new(diffuse.outputs["BSDF"], s2rgb.inputs["Shader"])
            links.new(s2rgb.outputs["Color"], ramp.inputs["Fac"])
            links.new(ramp.outputs["Color"], mix.inputs[7])
            links.new(mix.outputs[2], emission.inputs["Color"])
            links.new(emission.outputs["Emission"], output.inputs["Surface"])


def setup_camera_and_lights(frame_px: int, ppu: float, target_height: float) -> None:
    scene = bpy.context.scene

    # Eevee engine (Blender 4.2+ uses BLENDER_EEVEE_NEXT, older 4.x uses BLENDER_EEVEE)
    available_engines = {e.identifier for e in bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items}
    scene.render.engine = "BLENDER_EEVEE_NEXT" if "BLENDER_EEVEE_NEXT" in available_engines else "BLENDER_EEVEE"
    scene.eevee.taa_render_samples = 4
    scene.render.resolution_x = frame_px
    scene.render.resolution_y = frame_px
    scene.render.resolution_percentage = 100
    scene.render.film_transparent = True
    scene.render.filter_size = 0.01  # Hard pixel edges, no anti-aliasing
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.view_settings.view_transform = "Standard"
    scene.view_settings.look = "None"

    # Cool desaturated purple-blue ambient world
    world = bpy.data.worlds.new("EndOfTimesWorld")
    scene.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    if bg is not None:
        bg.inputs["Color"].default_value = (0.08, 0.06, 0.14, 1.0)
        bg.inputs["Strength"].default_value = 0.35

    # 2:1 dimetric isometric orthographic camera: elevation 30 deg -> X rot 60 deg, Z rot 45 deg
    cam_data = bpy.data.cameras.new("IsoCam")
    cam_data.type = "ORTHO"
    cam_data.ortho_scale = frame_px / ppu
    cam_obj = bpy.data.objects.new("IsoCam", cam_data)
    scene.collection.objects.link(cam_obj)
    scene.camera = cam_obj

    cam_obj.rotation_euler = (math.radians(60.0), 0.0, math.radians(45.0))
    # Position camera along its rotated local +Z axis looking directly at the subject's center
    look_target = Vector((0.0, 0.0, target_height * 0.45))
    cam_back = cam_obj.rotation_euler.to_matrix() @ Vector((0.0, 0.0, 1.0))
    cam_obj.location = look_target + cam_back * 10.0
    bpy.context.view_layer.update()

    # Key directional light (top-left moonlit rim)
    key_data = bpy.data.lights.new("KeySun", type="SUN")
    key_data.energy = 3.0
    key_data.color = (0.82, 0.80, 1.0)
    key_obj = bpy.data.objects.new("KeySun", key_data)
    key_obj.rotation_euler = (math.radians(42.0), math.radians(15.0), math.radians(-30.0))
    scene.collection.objects.link(key_obj)

    # Subtle cool rim backlight to separate dark silhouettes from crushed shadows
    rim_data = bpy.data.lights.new("RimSun", type="SUN")
    rim_data.energy = 1.4
    rim_data.color = (0.68, 0.58, 0.95)
    rim_obj = bpy.data.objects.new("RimSun", rim_data)
    rim_obj.rotation_euler = (math.radians(55.0), 0.0, math.radians(155.0))
    scene.collection.objects.link(rim_obj)


def detect_animation_range(
    imported: list[bpy.types.Object], action_name: str | None
) -> tuple[int, int]:
    if action_name:
        action = bpy.data.actions.get(action_name)
        if action is None:
            available = [a.name for a in bpy.data.actions]
            raise RuntimeError(f"Action '{action_name}' not found. Available: {available}")
        for obj in imported:
            if obj.type == "ARMATURE":
                if obj.animation_data is None:
                    obj.animation_data_create()
                obj.animation_data.use_nla = False
                obj.animation_data.action = action
        return int(action.frame_range[0]), int(action.frame_range[1])

    for obj in imported:
        if obj.animation_data and obj.animation_data.action:
            start, end = obj.animation_data.action.frame_range
            return int(start), int(end)

    return 1, 1


def build_normal_override_material() -> bpy.types.Material:
    """Encode view-space normals into standard RGB normal-map range [0, 1]."""
    mat = bpy.data.materials.new("NormalMapOverride")
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()

    geom = nt.nodes.new("ShaderNodeNewGeometry")
    vec_trans = nt.nodes.new("ShaderNodeVectorTransform")
    vec_trans.vector_type = "NORMAL"
    vec_trans.convert_from = "WORLD"
    vec_trans.convert_to = "CAMERA"

    scale = nt.nodes.new("ShaderNodeVectorMath")
    scale.operation = "SCALE"
    scale.inputs["Scale"].default_value = 0.5

    add = nt.nodes.new("ShaderNodeVectorMath")
    add.operation = "ADD"
    add.inputs[1].default_value = (0.5, 0.5, 0.5)

    emission = nt.nodes.new("ShaderNodeEmission")
    out = nt.nodes.new("ShaderNodeOutputMaterial")

    nt.links.new(geom.outputs["Normal"], vec_trans.inputs["Vector"])
    nt.links.new(vec_trans.outputs["Vector"], scale.inputs[0])
    nt.links.new(scale.outputs["Vector"], add.inputs[0])
    nt.links.new(add.outputs["Vector"], emission.inputs["Color"])
    nt.links.new(emission.outputs["Emission"], out.inputs["Surface"])
    return mat


def recenter_xy_for_current_frame(
    pivot: bpy.types.Object, meshes: list[bpy.types.Object]
) -> None:
    """Keep the animated character horizontally centered in-frame even if root motion is baked in."""
    pivot.location.x = 0.0
    pivot.location.y = 0.0
    bpy.context.view_layer.update()
    depsgraph = bpy.context.evaluated_depsgraph_get()

    min_x = math.inf
    max_x = -math.inf
    min_y = math.inf
    max_y = -math.inf
    for obj in meshes:
        eval_obj = obj.evaluated_get(depsgraph)
        for corner in eval_obj.bound_box:
            wc = eval_obj.matrix_world @ Vector(corner)
            min_x = min(min_x, wc.x)
            max_x = max(max_x, wc.x)
            min_y = min(min_y, wc.y)
            max_y = max(max_y, wc.y)

    if math.isfinite(min_x) and math.isfinite(min_y):
        pivot.location.x = -0.5 * (min_x + max_x)
        pivot.location.y = -0.5 * (min_y + max_y)
        bpy.context.view_layer.update()


def render_pass(
    pivot: bpy.types.Object,
    meshes: list[bpy.types.Object],
    directions: list[tuple[str, float]],
    yaw_offset: float,
    frame_start: int,
    frame_end: int,
    num_samples: int,
    out_dir: str,
    center_each_frame: bool,
) -> None:
    os.makedirs(out_dir, exist_ok=True)
    for existing in os.listdir(out_dir):
        if existing.startswith("r") and existing.endswith(".png"):
            os.remove(os.path.join(out_dir, existing))
    scene = bpy.context.scene
    span = max(frame_end - frame_start, 0)

    for row, (dir_name, deg) in enumerate(directions):
        pivot.rotation_euler[2] = math.radians(deg + yaw_offset)
        for col in range(num_samples):
            if num_samples <= 1 or span == 0:
                frame = frame_start
            else:
                # Sample evenly across the cycle without duplicating the wrap-around end frame
                frame = frame_start + int(round(col * span / num_samples))
            scene.frame_set(frame)
            if center_each_frame:
                recenter_xy_for_current_frame(pivot, meshes)
            scene.render.filepath = os.path.join(out_dir, f"r{row}_{dir_name}_c{col:02d}.png")
            bpy.ops.render.render(write_still=True)


def main() -> None:
    args = parse_args()
    clear_scene()
    imported = import_model(args.model)
    pivot, meshes = build_pivot_and_normalize(imported, args.target_height)

    if args.toon:
        apply_toon_shading(meshes, tint_hex=args.tint)

    setup_camera_and_lights(args.frame_size, args.ppu, max(args.target_height, 1.0))

    detected_start, detected_end = detect_animation_range(imported, args.action)
    frame_start = args.frame_start if args.frame_start is not None else detected_start
    frame_end = args.frame_end if args.frame_end is not None else detected_end

    directions = {1: DIRECTIONS_1, 4: DIRECTIONS_4, 8: DIRECTIONS_8}[args.directions]
    num_samples = max(frame_end - frame_start, 1) if args.frames == 0 else max(args.frames, 1)
    center_each_frame = not args.keep_root_motion

    render_pass(
        pivot,
        meshes,
        directions,
        args.yaw_offset,
        frame_start,
        frame_end,
        num_samples,
        args.out_dir,
        center_each_frame,
    )

    if args.normal_map:
        normal_mat = build_normal_override_material()
        bpy.context.view_layer.material_override = normal_mat
        render_pass(
            pivot,
            meshes,
            directions,
            args.yaw_offset,
            frame_start,
            frame_end,
            num_samples,
            os.path.join(args.out_dir, "normals"),
            center_each_frame,
        )
        bpy.context.view_layer.material_override = None


if __name__ == "__main__":
    main()
