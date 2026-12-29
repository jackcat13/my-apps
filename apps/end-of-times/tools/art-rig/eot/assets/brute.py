"""The brute: a broad, hunched slab of a monster about 2 m tall that wades in on heavy arms and
breaks what it reaches with both fists.

The walk is matched to ``BRUTE.speed`` in ``src/balance.rs`` (0.8 m/s), and the attack lasts
``ENEMY_STRIKE_TIME`` in ``src/monsters.rs``, its blow landing on the last frames.
"""

from __future__ import annotations

import math
from pathlib import Path

from mathutils import Vector

from .. import biped, mesh, render, rig, sheet
from ..rig import Clip, Pose
from . import grunt

NAME = "brute"
OUTPUT = "assets/images/units/brute.png"
BODY, HORN, EYE = range(3)

RIG = biped.Biped(
    biped.Build(
        hip=(-0.12, 0.86), knee=(0.04, 0.50), ankle=(-0.10, 0.11), toe=(0.16, 0.05), leg_y=0.24,
        waist=(-0.06, 1.10), chest=(0.06, 1.42), neck=(0.30, 1.62), skull=(0.44, 1.60), snout=(0.68, 1.48),
        shoulder=(0.12, 1.56), elbow=(0.06, 1.06), wrist=(0.20, 0.58), fist=(0.24, 0.34), arm_y=0.52,
    )
)  # fmt: skip


def model() -> mesh.Body:
    b, spec = mesh.Body(), RIG.spec
    # A wedge of a torso: narrow hips under a chest and hunch wider than it is tall.
    b.tube(
        [(-0.14, 0, 0.78), (-0.10, 0, 0.98), (0.0, 0, 1.24), (0.10, 0, 1.48), (0.26, 0, 1.62)],
        [(0.24, 0.20), (0.27, 0.22), (0.38, 0.28), (0.44, 0.30), (0.20, 0.18)],
        weights=mesh.chain_weights(["hips", "spine1", "spine1", "spine2"]),
        segments=14,
        up=(1.0, 0.0, 0.0),
    )
    b.ellipsoid((-0.04, 0, 1.62), (0.32, 0.44, 0.28), weights={"spine2": 1.0}, segments=14, rings=8)
    # The head hangs low in front of the hunch, a blunt brow over the jaw.
    b.ellipsoid((0.46, 0, 1.56), (0.19, 0.16, 0.16), weights={"head": 1.0}, segments=12, rings=7)
    b.ellipsoid((0.58, 0, 1.46), (0.14, 0.14, 0.09), weights={"head": 1.0}, segments=10, rings=6)
    for sign in (-1.0, 1.0):
        b.ellipsoid((0.625, sign * 0.075, 1.58), (0.035, 0.032, 0.03), material=EYE, weights={"head": 1.0}, segments=8, rings=5)
        tusk = [(0.64, sign * 0.1, 1.44), (0.74, sign * 0.13, 1.47), (0.76, sign * 0.13, 1.58)]
        b.tube(tusk, [0.035, 0.028, 0.003], material=HORN, weights=mesh.rigid("head"), segments=6, caps=("flat", "point"))
    for side, sign in (("L", 1.0), ("R", -1.0)):
        s = f".{side}"
        hip, knee, ankle, toe = spec["thigh" + s].head, spec["shin" + s].head, spec["foot" + s].head, spec["foot" + s].tail
        b.tube([hip, knee, ankle], [0.19, 0.14, 0.12], weights=mesh.chain_weights(["thigh" + s, "shin" + s]), segments=10)
        b.tube([(ankle[0] - 0.06, ankle[1], 0.10), (toe[0], toe[1], 0.08)], [(0.13, 0.09), (0.15, 0.07)], weights=mesh.rigid("foot" + s), segments=8)
        for spread in (-0.09, 0.0, 0.09):
            b.tube([(toe[0] + 0.08, toe[1] + spread, 0.06), (toe[0] + 0.20, toe[1] + spread, 0.015)], [0.04, 0.01], material=HORN, weights=mesh.rigid("foot" + s), segments=6, caps=("flat", "point"))
        # Arms as thick as its legs, ending in fists that hang by its knees.
        shoulder, elbow, wrist, fist = spec["upperarm" + s].head, spec["forearm" + s].head, spec["hand" + s].head, spec["hand" + s].tail
        b.ellipsoid(shoulder, (0.24, 0.21, 0.24), weights={"spine2": 0.4, "upperarm" + s: 0.6}, segments=12, rings=7)
        b.tube([shoulder, elbow, wrist], [0.17, 0.14, 0.17], weights=mesh.chain_weights(["upperarm" + s, "forearm" + s]), segments=10)
        b.ellipsoid(Vector(wrist).lerp(Vector(fist), 0.5), (0.17, 0.16, 0.18), weights={"hand" + s: 1.0}, segments=10, rings=6)
        for spread in (-0.08, 0.0, 0.08):
            knuckle = Vector((fist[0] + 0.10, fist[1] + spread, fist[2] + 0.06))
            b.tube([knuckle, knuckle + Vector((0.10, 0.0, -0.05))], [0.045, 0.01], material=HORN, weights=mesh.rigid("hand" + s), segments=6, caps=("flat", "point"))
    # Plates down the hunched back.
    for x, z, length, bone in ((-0.32, 1.42, 0.22, "spine1"), (-0.27, 1.68, 0.30, "spine2"), (-0.10, 1.86, 0.26, "spine2")):
        for y in (-0.16, 0.16):
            base = Vector((x, y, z))
            b.tube([base, base + Vector((-0.6, y, 0.8)).normalized() * length], [0.075, 0.004], material=HORN, weights=mesh.rigid(bone), segments=6, caps=("flat", "point"))
    return b


WALK_FRAMES = 8
SPEED = 0.8
"""Metres per second: ``BRUTE.speed`` in ``src/balance.rs``."""
CYCLE = 1.28
STANCE = 0.62
HALF_STRIDE = SPEED * STANCE * CYCLE / 2.0


def walk(i: int) -> Pose:
    t, pose = i / WALK_FRAMES, Pose()
    swing = RIG.stride(pose, t, math.radians(-4), HALF_STRIDE, STANCE, 0.03, 0.11)
    sway = math.sin(2 * math.pi * t)
    pose.rot("spine1", z=math.radians(5) * sway)
    pose.rot("spine2", z=math.radians(5) * sway)
    pose.rot("neck", z=-math.radians(8) * sway)
    for side, sign in (("L", -1.0), ("R", 1.0)):
        pose.rot(f"upperarm.{side}", x=math.radians(20) * swing * sign)
        pose.rot(f"forearm.{side}", x=math.radians(8) + max(0.0, swing * sign) * math.radians(14))
    return pose


def _standing(pose: Pose, dx: float, dz: float, pitch_d: float) -> None:
    pitch = math.radians(pitch_d)
    hip = RIG.body(pose, dx, dz, pitch)
    RIG.leg(pose, "L", hip, pitch, 0.16)
    RIG.leg(pose, "R", hip, pitch, RIG.trailing(hip, -0.26, 0.15))


def idle(i: int) -> Pose:
    breath, pose = math.sin(2 * math.pi * i / 6), Pose()
    _standing(pose, 0.0, -0.04 + 0.012 * breath, -2)
    biped.turn(pose, spine2=2 * breath, head=3 * breath, upperarm=3 * breath, forearm=8)
    return pose


# Attack keys: hips dx, dz, pitch; spine, upper arms, forearms, head. Both fists go up over the
# head, then come down in front.
ATTACK = [
    (-0.04, -0.02, 6, 8, 80, 50, 8),
    (-0.08, 0.0, 12, 14, 165, 50, 14),
    (-0.02, -0.02, 4, 6, 170, 30, 8),
    (0.12, -0.12, -14, -14, 70, 5, -8),
    (0.16, -0.18, -20, -20, 52, 14, -8),
    (0.08, -0.10, -10, -8, 25, 8, -2),
]


def attack(i: int) -> Pose:
    dx, dz, pitch, spine, arm, fore, head = ATTACK[i]
    pose = Pose()
    _standing(pose, dx, dz, pitch)
    biped.turn(pose, spine1=spine / 2, spine2=spine / 2, upperarm=arm, forearm=fore, head=head)
    return pose


# Death keys: hips dx, dz, pitch; spine, arms, head. It drops to its knees and pitches forward.
DEATH = [
    (-0.05, -0.02, 10, 8, -20, 16),
    (-0.06, -0.08, 8, 6, -10, 12),
    (-0.02, -0.22, -4, -4, 15, -4),
    (0.02, -0.38, -18, -10, 40, -10),
    (0.08, -0.48, -36, -14, 65, -10),
    (0.12, -0.54, -54, -14, 85, -6),
    (0.14, -0.56, -62, -14, 95, -4),
    (0.14, -0.56, -62, -14, 95, -4),
]
LANDING = [
    ("neck", 0.26, 0.0),
    ("head", 0.17, 0.10),
    *[(f"{bone}.{side}", margin, reach) for side in ("L", "R") for bone, margin, reach in (("upperarm", 0.19, 0.0), ("forearm", 0.19, 0.0), ("hand", 0.19, 0.08))],
]


def death(i: int) -> Pose:
    dx, dz, pitch, spine, arm, head = DEATH[i]
    pose = Pose()
    _standing(pose, dx, dz, pitch)
    biped.turn(pose, spine1=spine / 2, spine2=spine / 2, upperarm=arm, forearm=15, head=head)
    rig.settle(pose, RIG.bones, LANDING)
    return pose


SHEET = sheet.SheetSpec(
    canvas=(224, 176),
    origin=(112, 116),
    vote=render.Vote(coverage=0.45, weights={"essence3": 8.0, "essence1": 8.0, "purple5": 1.6, "purple6": 1.6}),
    outline="void",
)


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    sc = biped.new_scene()
    mats = grunt.materials()
    clips = [
        Clip("idle", 6, 6.0, True, idle),
        Clip("walk", WALK_FRAMES, WALK_FRAMES / CYCLE, True, walk),
        Clip("attack", 6, 12.0, False, attack),
        Clip("death", biped.DEATH_FRAMES, 10.0, False, death, effects=biped.dying_eyes(mats[EYE])),
    ]
    biped.bake(NAME, OUTPUT, RIG, model(), mats, clips, SHEET, sc, app_dir, cache, save_blend)
