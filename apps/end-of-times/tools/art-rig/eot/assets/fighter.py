"""The fighter: a villager of the same build, trained at the barracks, with a spear in the right
hand, a round shield on the left arm and an iron cap.

It shares the villager's skeleton and gait (``villager.py``), so it walks at the same speed. Its
``work`` clip is a spear thrust lasting ``FIGHTER_SWING_SECS`` in ``src/balance.rs``.
"""

from __future__ import annotations

import math
from pathlib import Path

import bpy
from mathutils import Vector

from .. import biped, mesh, render, rig, sheet
from ..rig import Clip, Pose, side_fk
from . import villager
from .villager import ANKLE_Z, BONES, CLOTH, CYCLE, METAL, SPEC, WALK_FRAMES, WOOD, _shade

NAME = "fighter"
OUTPUT = "assets/images/units/fighter.png"
SHIELD = 8

THRUST_FPS = 6.0


def materials() -> list[bpy.types.Material]:
    """The villager's, in the village's red: a fighter must stand out in a crowd of villagers."""
    mats = villager.materials()
    mats[CLOTH] = _shade("fighter_cloth", [(0.0, "ember0"), (0.15, "ember0"), (0.45, "ember1"), (0.75, "ember1")], "ember2")
    mats[villager.TUNIC] = _shade("fighter_leather", [(0.0, "earth0"), (0.15, "earth2"), (0.45, "earth3"), (0.75, "earth4")], "earth5")
    return [*mats, _shade("fighter_shield", [(0.0, "ember0"), (0.15, "ember0"), (0.45, "ember1"), (0.75, "ember2")], "ember2")]


def model() -> mesh.Body:
    b = villager.model()
    # An iron cap over the hood.
    b.ellipsoid((-0.005, 0, 1.72), (0.125, 0.118, 0.095), material=METAL, weights={"head": 1.0}, segments=12, rings=7)
    # The spear: held upright by a raised forearm, so along +X at rest.
    grip, right = Vector(SPEC["hand.R"].tail), mesh.rigid("hand.R")
    b.tube([grip - Vector((0.72, 0, 0)), grip + Vector((0.92, 0, 0))], [0.022, 0.02], material=WOOD, weights=right, segments=6)
    b.tube([grip + Vector((0.90, 0, 0)), grip + Vector((0.98, 0, 0)), grip + Vector((1.22, 0, 0))], [0.02, 0.055, 0.004], material=METAL, weights=right, segments=6, caps=("flat", "point"))
    # The shield, strapped outside the left forearm: a rimmed disc with an iron boss.
    left = {"forearm.L": 1.0}
    elbow, wrist = Vector(SPEC["forearm.L"].head), Vector(SPEC["forearm.L"].tail)
    centre = elbow.lerp(wrist, 0.6) + Vector((0, 0.09, 0))
    b.ellipsoid(centre, (0.32, 0.03, 0.32), material=WOOD, weights=left, segments=16, rings=8)
    b.ellipsoid(centre + Vector((0, 0.02, 0)), (0.265, 0.035, 0.265), material=SHIELD, weights=left, segments=16, rings=8)
    b.ellipsoid(centre + Vector((0, 0.05, 0)), (0.085, 0.045, 0.085), material=METAL, weights=left, segments=10, rings=6)
    return b


def _hold(pose: Pose, sway: float) -> None:
    """Spear upright at the right side, shield across the body on the left."""
    deg = math.radians
    pose.rot("upperarm.R", x=deg(-12) + sway * 0.25, z=-deg(10))
    pose.rot("forearm.R", x=deg(102) - sway * 0.25)
    pose.rot("upperarm.L", x=deg(8) - sway * 0.3, z=deg(6))
    pose.rot("forearm.L", x=deg(70), z=-deg(8))


def walk(i: int) -> Pose:
    pose = Pose()
    _hold(pose, villager.stride(pose, i / WALK_FRAMES, math.radians(-3)))
    return pose


def idle(i: int) -> Pose:
    t, pose = i / 6, Pose()
    breath = math.sin(2 * math.pi * t)
    hip = villager.body(pose, -0.015 + 0.006 * breath, 0.0)
    villager.leg(pose, "L", hip, 0.0, Vector((0.08, ANKLE_Z)), 0.0)
    villager.leg(pose, "R", hip, 0.0, Vector((-0.08, ANKLE_Z)), 0.0)
    pose.rot("spine2", x=math.radians(1.5) * breath)
    pose.rot("head", z=math.radians(10) * math.sin(2 * math.pi * t))
    _hold(pose, 0.0)
    return pose


# Thrust keys: hips dz, pitch, right upper arm, right forearm and how
# far above level the spear points, in degrees and metres.
THRUST = [
    (-0.03, 4, -20, 95, 6),
    (-0.04, 8, -45, 110, 4),
    (-0.09, -10, 35, 45, -2),
    (-0.12, -16, 68, 14, -6),
    (-0.08, -8, 30, 60, 0),
    (-0.04, 0, -8, 90, 6),
]


def thrust(i: int) -> Pose:
    dz, pitch_d, arm, fore, level = THRUST[i]
    pose = Pose()
    pitch = math.radians(pitch_d)
    hip = villager.body(pose, dz, pitch)
    villager.leg(pose, "L", hip, pitch, Vector((0.26, ANKLE_Z)), 0.0)
    villager.leg(pose, "R", hip, pitch, Vector((-0.24, ANKLE_Z)), -6.0)
    pose.rot("neck", x=-pitch * 0.5)
    pose.rot("head", x=-pitch * 0.5)
    # The hand turns against everything above it, so the spear stays level as the arm drives.
    biped.turn(pose, **{"upperarm.R": arm, "forearm.R": fore, "hand.R": level - pitch_d - arm - fore})
    biped.turn(pose, **{"upperarm.L": 28, "forearm.L": 62})
    return pose


def death(i: int) -> Pose:
    """The villager's fall, the spear dropping level and the shield turning flat on the ground."""
    pose = villager.fall(i, clear=0.14)
    down = biped.smooth(i / 4)
    _, turned = side_fk(BONES, pose)["hand.R"][1:]
    pose.rot("hand.R", x=-turned * down)
    pose.rot("upperarm.L", y=-math.radians(90) * down)
    return pose


SHEET = sheet.SheetSpec(
    canvas=(208, 144),
    origin=(104, 100),
    vote=render.Vote(coverage=0.45, weights={"earth5": 1.6, "earth4": 1.2, "purple5": 1.8, "purple6": 1.8, "ember2": 1.4}),
    outline="void",
)


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    sc = biped.new_scene()
    mats = materials()
    clips = [
        Clip("idle", 6, 6.0, True, idle),
        Clip("walk", WALK_FRAMES, WALK_FRAMES / CYCLE, True, walk),
        Clip("work", 6, THRUST_FPS, True, thrust),
        Clip("death", len(villager.FALL), 10.0, False, death),
    ]
    armature = rig.build_armature(f"{NAME}_rig", BONES)
    body = model().build(NAME, mats)
    mesh.bind(body, armature)
    biped.bake_rigged(NAME, OUTPUT, armature, body, clips, SHEET, sc, app_dir, cache, save_blend)
