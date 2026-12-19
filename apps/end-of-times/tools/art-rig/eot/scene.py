"""Scene setup shared by every asset: render settings, the locked isometric camera and lights.

Conventions (see ``docs/asset-pipeline.md`` for the derivations):

* Blender units are metres, +Z is up, and a model faces +X in its rest pose.
* The camera is orthographic with rotation (60°, 0°, 45°): 30° elevation, so the ground grid
  projects as a 2:1 diamond. ``PPM`` output pixels span one metre along the camera's right axis.
* Lights never carry colour into the image. Each light shines pure red, green or blue, so
  ``toon.py`` can read every light back separately from one diffuse "Shader to RGB" sample:
  red = warm fire light, green = rim light, blue = moon key light.
"""

from __future__ import annotations

import math

import bpy
from mathutils import Euler, Vector

PPM = 32
"""Output pixels per metre. A 1.414 m ground cell becomes a 64x32 px diamond."""

CAMERA_ROTATION = Euler((math.radians(60.0), 0.0, math.radians(45.0)))
CAM_RIGHT = Vector((math.sqrt(0.5), math.sqrt(0.5), 0.0))
CAM_UP = Vector((-0.5 * math.sqrt(0.5), 0.5 * math.sqrt(0.5), math.sqrt(0.75)))
CAM_FORWARD = Vector((-math.sqrt(0.375), math.sqrt(0.375), -0.5))

DIRECTIONS = ("e", "ne", "n", "nw", "w", "sw", "s", "se")
"""Sprite rows, in the order `world.rs::direction_sector` indexes them (screen angle 45° * row)."""

WARM = (1.0, 0.0, 0.0)
RIM = (0.0, 1.0, 0.0)
KEY = (0.0, 0.0, 1.0)

MOON_AZIMUTH = -72.5
"""Moon direction (world azimuth, toward the light): in front of the camera, a little to its left,
so roofs and left-facing walls are lit, right-facing walls are in shade and shadows fall up-right."""
MOON_ELEVATION = 50.0
RIM_TOWARD = (-0.5, 0.6, 0.6)
"""Rim light from behind the subject as the camera sees it."""


def facing_yaw(row: int) -> float:
    """Yaw (radians) that makes a +X-facing model *look* along screen angle ``45° * row``.

    Equal ground angles do not stay equal on screen: a ground direction (dx, dy) projects to
    ((dx + dy) / sqrt2, (dy - dx) / (2 sqrt2)), so the ground angle for screen angle t is
    45° + atan2(2 sin t, cos t), not 45° * row.
    """
    t = math.radians(45.0 * row)
    return math.radians(45.0) + math.atan2(2.0 * math.sin(t), math.cos(t))


def project(point: Vector) -> tuple[float, float]:
    """Screen offset in output pixels (x right, y down) of a world point from the world origin."""
    p = Vector(point)
    return (p.dot(CAM_RIGHT) * PPM, -p.dot(CAM_UP) * PPM)


def ground_point(sx: float, sy: float) -> Vector:
    """The ground point (z = 0) that ``project`` maps to ``(sx, sy)`` output pixels."""
    along = sx / (PPM * math.sqrt(0.5))  # X + Y
    across = sy / (PPM * 0.5 * math.sqrt(0.5))  # X - Y
    return Vector(((along + across) / 2.0, (along - across) / 2.0, 0.0))


def reset() -> bpy.types.Scene:
    """Empty the file and set the render settings every bake uses."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    render = scene.render
    render.engine = "BLENDER_EEVEE"
    render.film_transparent = True
    render.dither_intensity = 0.0
    render.filter_size = 0.0
    render.use_compositing = False
    render.use_sequencer = False
    render.resolution_percentage = 100
    render.image_settings.file_format = "PNG"
    render.image_settings.color_mode = "RGBA"
    render.image_settings.color_depth = "8"
    render.image_settings.compression = 0
    scene.view_settings.view_transform = "Standard"
    scene.view_settings.look = "None"
    scene.view_settings.exposure = 0.0
    scene.view_settings.gamma = 1.0
    eevee = scene.eevee
    # One sample: no anti-aliasing and no jitter, so every material's emitted palette colour
    # reaches the PNG untouched. Supersampling plus the vote in render.py does the smoothing.
    eevee.taa_render_samples = 1
    eevee.use_shadows = True
    eevee.shadow_ray_count = 1
    eevee.shadow_step_count = 1
    eevee.use_raytracing = False
    eevee.use_fast_gi = False
    eevee.shadow_resolution_scale = 1.0
    world = bpy.data.worlds.new("Black")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0
    scene.world = world
    return scene


def iso_camera(
    scene: bpy.types.Scene,
    width: int,
    height: int,
    origin_px: tuple[int, int],
    supersample: int,
    target: Vector | None = None,
) -> bpy.types.Object:
    """Point the locked camera so ``target`` (default: world origin) lands on ``origin_px``.

    ``width``/``height``/``origin_px`` are in output pixels (origin measured from the frame's
    top-left corner); the render itself is ``supersample`` times larger.
    """
    data = bpy.data.cameras.new("IsoCamera")
    data.type = "ORTHO"
    data.sensor_fit = "HORIZONTAL"
    data.ortho_scale = width / PPM
    data.clip_start = 0.1
    data.clip_end = 400.0
    camera = bpy.data.objects.new("IsoCamera", data)
    scene.collection.objects.link(camera)
    camera.rotation_euler = CAMERA_ROTATION
    target = Vector((0.0, 0.0, 0.0)) if target is None else Vector(target)
    ox, oy = origin_px
    centre = target + CAM_RIGHT * ((width / 2 - ox) / PPM) + CAM_UP * ((oy - height / 2) / PPM)
    camera.location = centre - CAM_FORWARD * 150.0
    scene.camera = camera
    scene.render.resolution_x = width * supersample
    scene.render.resolution_y = height * supersample
    return camera


def _aim(obj: bpy.types.Object, toward_light: Vector) -> None:
    """Rotate a light so it shines along ``-toward_light`` (lights emit along their local -Z)."""
    obj.rotation_euler = Vector(toward_light).normalized().to_track_quat("Z", "Y").to_euler()


def direction(azimuth_deg: float, elevation_deg: float) -> Vector:
    """Unit vector toward a light at a world azimuth (0° = +X, 90° = +Y) and elevation."""
    az = math.radians(azimuth_deg)
    el = math.radians(elevation_deg)
    return Vector((math.cos(az) * math.cos(el), math.sin(az) * math.cos(el), math.sin(el)))


def sun(
    scene: bpy.types.Scene,
    name: str,
    channel: tuple[float, float, float],
    toward_light: Vector,
    strength: float = 1.0,
    shadow: bool = True,
) -> bpy.types.Object:
    """A sun lamp writing ``strength * cos(angle)`` into one colour channel."""
    data = bpy.data.lights.new(name, "SUN")
    data.color = channel
    data.energy = math.pi * strength  # pi cancels the diffuse BSDF's 1/pi
    data.angle = 0.0
    data.use_shadow = shadow
    obj = bpy.data.objects.new(name, data)
    scene.collection.objects.link(obj)
    _aim(obj, toward_light)
    return obj


def point(
    scene: bpy.types.Scene,
    name: str,
    channel: tuple[float, float, float],
    location: Vector,
    strength_at_1m: float,
    cutoff: float,
    shadow: bool = True,
) -> bpy.types.Object:
    """A point lamp writing ``strength_at_1m * cos / r^2`` into one channel, zero past ``cutoff``.

    The hard cutoff is what lets a lit area end exactly where the plain ground tile takes over.
    """
    data = bpy.data.lights.new(name, "POINT")
    data.color = channel
    data.energy = 4.0 * math.pi * math.pi * strength_at_1m
    data.shadow_soft_size = 0.0
    data.use_shadow = shadow
    data.use_soft_falloff = False
    data.use_custom_distance = True
    data.cutoff_distance = cutoff
    obj = bpy.data.objects.new(name, data)
    scene.collection.objects.link(obj)
    obj.location = location
    return obj


WARM_STEPS = (0.06, 0.15, 0.35, 0.8)
"""Warm irradiance thresholds of the four firelight bands (``toon.Toon.warm_band``)."""


def firelight(scene: bpy.types.Scene, name: str, location: Vector, pool_radius: float, shadow: bool = True) -> bpy.types.Object:
    """A torch or doorway glow at ``location`` whose outermost firelight band reaches
    ``pool_radius`` metres across the ground, and stops there: the cutoff lies just past it."""
    height = location.z
    reach = math.hypot(height, pool_radius)
    # Ground irradiance is strength * height / r^3 (cosine over inverse square).
    strength = WARM_STEPS[0] * reach**3 / height
    return point(scene, name, WARM, location, strength, cutoff=reach * 1.08, shadow=shadow)


def moonlight(scene: bpy.types.Scene, contact_shadow: bool) -> None:
    """The standard light rig: moon key (blue), back rim (green).

    With ``contact_shadow`` a steeper sun on the red channel casts the short shadow units throw on
    a ``toon.shadow_catcher`` ground; unit materials ignore red, so it never lights them.
    """
    sun(scene, "Moon", KEY, direction(MOON_AZIMUTH, MOON_ELEVATION))
    sun(scene, "Rim", RIM, Vector(RIM_TOWARD), shadow=False)
    if contact_shadow:
        sun(scene, "ContactShadow", WARM, direction(MOON_AZIMUTH, 66.0))
