"""The Scavenger, the first boss: a vulture-like giant about 7 m tall, taller than any tree or
building, its long arms hung with ragged feathers and the bones of what it has picked clean
swinging from its back. Every boss is massive (``docs/design.md``).

Joints, meshes and poses below are written in *design metres*, for a creature 2.9 m tall, and
``SCALE`` turns them into the metres it stands in. Change its size there.

The walk is matched to ``SCAVENGER.speed`` in ``src/balance.rs`` (the grunt's 1.23 m/s), and the
attack lasts ``ENEMY_STRIKE_TIME`` in ``src/monsters.rs``.
"""

from __future__ import annotations

import math
from dataclasses import fields
from pathlib import Path

from mathutils import Vector

from .. import biped, mesh, props, render, rig, sheet
from ..rig import Clip, Pose
from . import grunt

NAME = "scavenger"
OUTPUT = "assets/images/units/scavenger.png"
BODY, HORN, EYE, BONE = range(4)

SCALE = 2.5
"""Metres per design metre: what makes it massive."""

DESIGN = biped.Build(
    hip=(-0.18, 1.42), knee=(0.10, 0.80), ankle=(-0.12, 0.10), toe=(0.14, 0.04), leg_y=0.25,
    waist=(-0.10, 1.66), chest=(0.0, 2.08), neck=(0.12, 2.50), skull=(0.52, 2.74), snout=(0.98, 2.52),
    shoulder=(0.04, 2.36), elbow=(-0.20, 1.72), wrist=(0.10, 1.10), fist=(0.18, 0.86), arm_y=0.50,
)  # fmt: skip


def _scaled(build: biped.Build) -> biped.Build:
    values = {f.name: getattr(build, f.name) for f in fields(build)}
    return biped.Build(**{k: v * SCALE if isinstance(v, float) else (v[0] * SCALE, v[1] * SCALE) for k, v in values.items()})


RIG = biped.Biped(_scaled(DESIGN))
PLAN = biped.Biped(DESIGN)
"""The same skeleton in design metres, for ``model`` to hang its parts on."""


def _feather(b: mesh.Body, base: Vector, droop: Vector, width: float, bone: str) -> None:
    """One ragged feather: a flat, tapering blade."""
    b.tube([base, base + droop * 0.55 + Vector((-0.04, 0, 0)), base + droop], [(width, 0.03), (width * 0.8, 0.025), (0.01, 0.005)], weights=mesh.rigid(bone), segments=6, up=(0.0, 1.0, 0.0), caps=("flat", "point"))


def model() -> mesh.Body:
    b, spec = mesh.Body(), PLAN.spec
    # A pinched waist under a huge, deep ribcage.
    b.tube(
        [(-0.20, 0, 1.34), (-0.13, 0, 1.62), (-0.05, 0, 1.98), (0.04, 0, 2.30), (0.14, 0, 2.50)],
        [(0.25, 0.20), (0.19, 0.17), (0.32, 0.28), (0.40, 0.30), (0.17, 0.16)],
        weights=mesh.chain_weights(["hips", "spine1", "spine2", "spine2"]),
        segments=18,
        up=(1.0, 0.0, 0.0),
    )
    # A bare vulture's neck, craning forward out of a ruff, and a long hooked beak.
    b.tube([(0.10, 0, 2.46), (0.24, 0, 2.62), (0.38, 0, 2.66), (0.54, 0, 2.76)], [0.16, 0.12, 0.105, 0.12], weights=mesh.chain_weights(["neck", "neck", "neck"]), segments=14)
    b.ellipsoid((0.58, 0, 2.78), (0.20, 0.15, 0.155), weights={"head": 1.0}, segments=16, rings=10)
    b.tube([(0.66, 0, 2.76), (0.86, 0, 2.73), (1.00, 0, 2.62), (0.99, 0, 2.48)], [(0.105, 0.115), (0.075, 0.09), (0.05, 0.06), (0.004, 0.004)], material=HORN, weights=mesh.rigid("head"), segments=8, caps=("flat", "point"))
    for sign in (-1.0, 1.0):
        b.ellipsoid((0.70, sign * 0.115, 2.82), (0.045, 0.036, 0.04), material=EYE, weights={"head": 1.0}, segments=8, rings=5)
    for k in range(15):
        a = math.tau * k / 15
        out = Vector((-0.10 + 0.18 * math.cos(a), 0.32 * math.sin(a), 0.0))
        _feather(b, Vector((0.12, 0, 2.54)) + out * 0.6, out * 0.9 + Vector((0, 0, -0.30 - 0.08 * (k % 2))), 0.09, "spine2")
    for side, sign in (("L", 1.0), ("R", -1.0)):
        s = f".{side}"
        hip, knee, ankle, toe = (Vector(p) for p in (spec["thigh" + s].head, spec["shin" + s].head, spec["foot" + s].head, spec["foot" + s].tail))
        b.tube([hip, hip.lerp(knee, 0.4), knee, ankle], [0.20, 0.18, 0.10, 0.08], weights=lambda u, s=s: {("thigh" if u < 2.0 else "shin") + s: 1.0}, segments=14)
        for dy in (-0.15, 0.0, 0.15):
            tip = Vector((toe.x + 0.16 - abs(dy) * 0.5, toe.y + dy, 0.02))
            b.tube([ankle + Vector((0, 0, -0.03)), Vector((toe.x, toe.y + dy * 0.6, 0.05)), tip], [0.065, 0.048, 0.008], material=HORN, weights=mesh.rigid("foot" + s), segments=6, caps=("flat", "point"))
        b.tube([ankle + Vector((0, 0, -0.04)), Vector((ankle.x - 0.14, ankle.y, 0.02))], [0.05, 0.008], material=HORN, weights=mesh.rigid("foot" + s), segments=6, caps=("flat", "point"))
        shoulder, elbow, wrist, fist = (Vector(p) for p in (spec["upperarm" + s].head, spec["forearm" + s].head, spec["hand" + s].head, spec["hand" + s].tail))
        b.ellipsoid(shoulder, (0.21, 0.19, 0.20), weights={"spine2": 0.4, "upperarm" + s: 0.6}, segments=14, rings=9)
        b.tube([shoulder, elbow, wrist, fist], [0.14, 0.105, 0.085, 0.095], weights=mesh.chain_weights(["upperarm" + s, "forearm" + s, "hand" + s]), segments=12)
        for dy in (-0.09, 0.0, 0.09):
            claw = [fist, fist + Vector((0.10, dy, -0.06)), fist + Vector((0.16, dy * 1.3, -0.24))]
            b.tube(claw, [0.045, 0.036, 0.003], material=HORN, weights=mesh.rigid("hand" + s), segments=6, caps=("flat", "point"))
        # Feathers down the back of each arm: a ruined wing.
        for k in range(6):
            f = (k + 0.4) / 6
            _feather(b, shoulder.lerp(elbow, f), Vector((-0.26, sign * 0.06, -0.44 - 0.05 * k)), 0.10, "upperarm" + s)
            _feather(b, elbow.lerp(wrist, f), Vector((-0.30 + 0.03 * k, sign * 0.04, -0.42 + 0.04 * k)), 0.09, "forearm" + s)
    for dy in (-0.24, -0.12, 0.0, 0.12, 0.24):
        _feather(b, Vector((-0.30, dy * 0.6, 1.46)), Vector((-0.40, dy, -0.52 + abs(dy))), 0.10, "hips")
    # Bones slung across its back: long bones hung in a row from a spar, and a skull at each end.
    spar = 0.72
    b.tube([(-0.32, -spar, 2.42), (-0.32, spar, 2.42)], [0.035, 0.035], material=BONE, weights=mesh.rigid("spine2"), segments=6)
    for k, y in enumerate((-0.66, -0.48, -0.29, -0.10, 0.09, 0.28, 0.47, 0.66)):
        length = 0.34 + 0.12 * ((k * 2) % 3)
        x, top, bottom = -0.36 - 0.03 * (k % 2), 2.38, 2.38 - length
        b.tube([(x, y, top), (x - 0.03, y, bottom)], [0.028, 0.026], material=BONE, weights=mesh.rigid("spine2"), segments=6)
        for z in (top, bottom):
            b.ellipsoid((x - 0.02, y, z), (0.045, 0.055, 0.04), material=BONE, weights={"spine2": 1.0}, segments=6, rings=4)
    for y in (-spar, spar):
        b.ellipsoid((-0.32, y, 2.50), (0.13, 0.12, 0.13), material=BONE, weights={"spine2": 1.0}, segments=12, rings=8)
        b.ellipsoid((-0.43, y, 2.43), (0.10, 0.065, 0.07), material=BONE, weights={"spine2": 1.0}, segments=10, rings=6)
        for dy in (-0.055, 0.055):
            b.ellipsoid((-0.425, y + dy, 2.53), (0.035, 0.035, 0.04), weights={"spine2": 1.0}, segments=8, rings=5)
    b.verts = [v * SCALE for v in b.verts]
    return b


WALK_FRAMES = 12
SPEED = 2.0 * 0.27 / (0.55 * 0.8)
"""Metres per second: ``GRUNT_WALK_SPEED_M`` in ``src/balance.rs``."""
CYCLE = 2.4
"""Slow, long strides: a giant covers the grunt's pace in few steps."""
STANCE = 0.6
HALF_STRIDE = SPEED * STANCE * CYCLE / 2.0


def walk(i: int) -> Pose:
    t, pose = i / WALK_FRAMES, Pose()
    swing = RIG.stride(pose, t, math.radians(-6), HALF_STRIDE, STANCE, 0.045 * SCALE, 0.18 * SCALE)
    nod = math.cos(4 * math.pi * t)
    pose.rot("spine2", z=math.radians(5) * math.sin(2 * math.pi * t))
    pose.rot("neck", x=math.radians(5) * nod)
    pose.rot("head", x=math.radians(6) - math.radians(5) * nod)
    for side, sign in (("L", -1.0), ("R", 1.0)):
        pose.rot(f"upperarm.{side}", x=math.radians(14) * swing * sign, z=math.radians(-6) * sign)
        pose.rot(f"forearm.{side}", x=math.radians(10) + max(0.0, swing * sign) * math.radians(12))
    return pose


def _standing(pose: Pose, dx: float, dz: float, pitch_d: float) -> None:
    """``dx`` and ``dz`` in design metres."""
    pitch = math.radians(pitch_d)
    hip = RIG.body(pose, dx * SCALE, dz * SCALE, pitch)
    RIG.leg(pose, "L", hip, pitch, 0.18 * SCALE)
    RIG.leg(pose, "R", hip, pitch, RIG.trailing(hip, -0.34 * SCALE, 0.17 * SCALE))


def idle(i: int) -> Pose:
    t, pose = i / 6, Pose()
    breath = math.sin(2 * math.pi * t)
    _standing(pose, 0.0, -0.06 + 0.015 * breath, -3)
    biped.turn(pose, spine2=2 * breath, neck=4 * breath, upperarm=3 * breath, forearm=10)
    pose.rot("head", z=math.radians(12) * math.sin(2 * math.pi * t + 1.0))
    return pose


# Attack keys: hips dx, dz, pitch; spine, upper arms, forearms, neck. It rears back, wings wide,
# then stoops with claws and beak together.
ATTACK = [
    (-0.08, -0.04, 6, 6, 60, 40, 14),
    (-0.14, -0.02, 12, 10, 125, 45, 24),
    (-0.06, -0.06, 4, 2, 120, 25, 10),
    (0.20, -0.20, -18, -14, 65, 0, -22),
    (0.26, -0.26, -24, -18, 40, -5, -28),
    (0.12, -0.14, -12, -8, 25, 8, -10),
]


def attack(i: int) -> Pose:
    dx, dz, pitch, spine, arm, fore, neck = ATTACK[i]
    pose = Pose()
    _standing(pose, dx, dz, pitch)
    biped.turn(pose, spine1=spine / 2, spine2=spine / 2, forearm=fore, neck=neck)
    for side, sign in (("L", 1.0), ("R", -1.0)):
        pose.rot(f"upperarm.{side}", x=math.radians(arm), z=math.radians(12) * sign)
    return pose


# Death keys: hips dx, dz, pitch; spine, arms, neck. Its legs fold under it and it topples
# forward, wings swept back along its sides.
DEATH = [
    (-0.10, -0.04, 12, 8, 40, 24),
    (-0.10, -0.14, 10, 6, 20, 16),
    (-0.04, -0.42, 0, -4, 5, 0),
    (0.04, -0.74, -16, -10, -10, -14),
    (0.10, -0.98, -40, -16, -10, -20),
    (0.14, -1.10, -62, -18, -6, -20),
    (0.16, -1.14, -72, -18, -4, -16),
    (0.16, -1.14, -72, -18, -4, -16),
]
LANDING = [
    ("spine1", 0.28, 0.0),
    ("spine2", 0.37, 0.0),
    ("neck", 0.18, 0.0),
    ("head", 0.17, 0.05),
    *[(f"{bone}.{side}", margin, reach) for side in ("L", "R") for bone, margin, reach in (("upperarm", 0.20, 0.0), ("forearm", 0.16, 0.0), ("hand", 0.14, 0.28))],
]
"""As ``rig.settle`` takes it, in design metres."""


def death(i: int) -> Pose:
    dx, dz, pitch, spine, arm, neck = DEATH[i]
    pose = Pose()
    _standing(pose, dx, dz, pitch)
    biped.turn(pose, spine1=spine / 2, spine2=spine / 2, upperarm=arm, forearm=-4, neck=neck)
    rig.settle(pose, RIG.bones, [(bone, margin * SCALE, reach * SCALE) for bone, margin, reach in LANDING])
    return pose


SHEET = sheet.SheetSpec(
    canvas=(720, 576),
    origin=(360, 376),
    vote=render.Vote(coverage=0.42, weights={"essence3": 8.0, "essence1": 8.0, "purple5": 1.6, "purple6": 1.6, "earth5": 2.5}),
    outline="void",
)


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    sc = biped.new_scene()
    mats = [
        *grunt.materials(),
        props.shade("scavenger_bone", [(0.0, "earth2"), (0.15, "earth3"), (0.45, "earth4"), (0.75, "earth5")], "earth5"),
    ]
    clips = [
        Clip("idle", 6, 4.0, True, idle),
        Clip("walk", WALK_FRAMES, WALK_FRAMES / CYCLE, True, walk),
        Clip("attack", 6, 12.0, False, attack),
        Clip("death", biped.DEATH_FRAMES, 10.0, False, death, effects=biped.dying_eyes(mats[EYE])),
    ]
    biped.bake(NAME, OUTPUT, RIG, model(), mats, clips, SHEET, sc, app_dir, cache, save_blend)
