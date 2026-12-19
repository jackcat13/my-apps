"""The grunt: the basic monster that walks at the Main building and claws it.

A hunched digitigrade predator about 1.35 m tall: long skull swept back into a crest, glowing
essence eyes, a ridge of dorsal spines, long clawed arms and a heavy tail. Modelled facing +X with
its origin on the ground between the feet; every clip is in place (the game moves the entity).
"""

from __future__ import annotations

import math
from pathlib import Path

import bpy
from mathutils import Vector

from .. import mesh, render, rig, scene, sheet, toon
from ..rig import BoneSpec, Clip, Pose

NAME = "grunt"
OUTPUT = "assets/images/units/grunt.png"

HIP_Z = 0.86

TAIL = [(-0.06, 0.86), (-0.28, 0.81), (-0.50, 0.71), (-0.70, 0.59), (-0.88, 0.50), (-1.05, 0.46), (-1.20, 0.48)]


def _leg(side: str, y: float) -> list[BoneSpec]:
    s = f".{side}"
    return [
        BoneSpec("thigh" + s, (0.0, y, HIP_Z), (0.17, y * 1.12, 0.55), "hips"),
        BoneSpec("shin" + s, (0.17, y * 1.12, 0.55), (-0.05, y * 1.05, 0.25), "thigh" + s),
        BoneSpec("foot" + s, (-0.05, y * 1.05, 0.25), (0.05, y, 0.035), "shin" + s),
        BoneSpec("toe" + s, (0.05, y, 0.035), (0.19, y, 0.0), "foot" + s),
    ]


def _arm(side: str, y: float) -> list[BoneSpec]:
    s = f".{side}"
    return [
        BoneSpec("upperarm" + s, (0.30, y, 1.06), (0.25, y * 1.25, 0.80), "spine2"),
        BoneSpec("forearm" + s, (0.25, y * 1.25, 0.80), (0.42, y * 1.15, 0.60), "upperarm" + s),
        BoneSpec("hand" + s, (0.42, y * 1.15, 0.60), (0.50, y * 1.1, 0.52), "forearm" + s),
    ]


BONES = [
    BoneSpec("root", (0.0, 0.0, 0.0), (0.0, 0.0, 0.3)),
    BoneSpec("hips", (0.0, 0.0, HIP_Z), (0.14, 0.0, 0.97), "root"),
    BoneSpec("spine1", (0.14, 0.0, 0.97), (0.28, 0.0, 1.05), "hips"),
    BoneSpec("spine2", (0.28, 0.0, 1.05), (0.38, 0.0, 1.10), "spine1"),
    BoneSpec("neck", (0.38, 0.0, 1.10), (0.46, 0.0, 1.13), "spine2"),
    BoneSpec("head", (0.46, 0.0, 1.13), (0.68, 0.0, 1.06), "neck"),
    BoneSpec("jaw", (0.47, 0.0, 1.06), (0.65, 0.0, 0.99), "head"),
    *[
        BoneSpec(f"tail{i + 1}", (a[0], 0.0, a[1]), (b[0], 0.0, b[1]), "hips" if i == 0 else f"tail{i}")
        for i, (a, b) in enumerate(zip(TAIL, TAIL[1:], strict=False))
    ],
    *_leg("L", 0.13),
    *_leg("R", -0.13),
    *_arm("L", 0.19),
    *_arm("R", -0.19),
]
SPEC = {b.name: b for b in BONES}

BODY, HORN, EYE = 0, 1, 2


def materials() -> list[bpy.types.Material]:
    body = toon.Toon("grunt_body")
    # docs/design.md: near-black silhouettes, one thin rim, minimal internal detail.
    tone = body.ramp(body.key, [(0.0, "void"), (0.15, "void2"), (0.45, "purple0"), (0.75, "purple1")])
    body.finish(body.mix(body.rim_edge(0.25, 0.45), tone, body.colour("purple5")))
    horn = toon.Toon("grunt_horn")
    tone = horn.ramp(horn.key, [(0.0, "void2"), (0.15, "purple0"), (0.45, "purple1"), (0.75, "purple2")])
    horn.finish(horn.mix(horn.rim_edge(0.25, 0.45), tone, horn.colour("purple6")))
    eye = toon.flat("grunt_eye", "essence3")
    return [body.material, horn.material, eye]


def model() -> mesh.Body:
    b = mesh.Body()
    # Torso: pelvis to neck, deep hunched chest.
    b.tube(
        [(-0.14, 0, 0.85), (0.0, 0, 0.88), (0.14, 0, 0.98), (0.28, 0, 1.06), (0.38, 0, 1.10), (0.47, 0, 1.13)],
        [(0.09, 0.08), (0.13, 0.12), (0.15, 0.14), (0.15, 0.15), (0.10, 0.10), (0.065, 0.065)],
        weights=mesh.chain_weights(["hips", "hips", "spine1", "spine2", "neck"]),
        segments=12,
    )
    b.ellipsoid((0.24, 0, 0.99), (0.17, 0.15, 0.15), weights={"spine1": 0.5, "spine2": 0.5}, segments=12, rings=8)
    # Skull: snout forward, swept back into a long crest.
    b.tube(
        [(0.71, 0, 1.03), (0.63, 0, 1.07), (0.53, 0, 1.13), (0.42, 0, 1.19), (0.29, 0, 1.26), (0.16, 0, 1.31)],
        [(0.03, 0.025), (0.055, 0.045), (0.072, 0.065), (0.068, 0.062), (0.045, 0.04), (0.012, 0.01)],
        weights=mesh.rigid("head"),
        segments=10,
        caps=("round", "point"),
    )
    b.tube(
        [(0.47, 0, 1.04), (0.57, 0, 1.01), (0.67, 0, 0.98)],
        [(0.05, 0.03), (0.042, 0.025), (0.022, 0.014)],
        weights=mesh.rigid("jaw"),
        segments=8,
    )
    for y in (0.045, -0.045):
        b.ellipsoid((0.585, y, 1.10), (0.03, 0.022, 0.024), material=EYE, weights={"head": 1.0}, segments=8, rings=5)
    # Tail.
    b.tube(
        [(x, 0, z) for x, z in TAIL],
        [(0.085, 0.08), (0.07, 0.068), (0.055, 0.052), (0.04, 0.038), (0.028, 0.026), (0.017, 0.016), (0.008, 0.008)],
        weights=mesh.chain_weights([f"tail{i}" for i in range(1, 7)]),
        segments=10,
        caps=("flat", "point"),
    )
    # Legs: muscular thigh, digitigrade shin, three toes.
    for side, y in (("L", 0.13), ("R", -0.13)):
        s = f".{side}"
        hip, knee = SPEC["thigh" + s].head, SPEC["thigh" + s].tail
        hock, ball, tip = SPEC["foot" + s].head, SPEC["foot" + s].tail, SPEC["toe" + s].tail
        b.tube(
            [hip, knee, hock, ball],
            [(0.085, 0.1), 0.06, 0.042, 0.036],
            weights=mesh.chain_weights(["thigh" + s, "shin" + s, "foot" + s]),
            segments=10,
        )
        mid = Vector(hip).lerp(Vector(knee), 0.45)
        axis = (Vector(knee) - Vector(hip)).normalized()
        rot = axis.to_track_quat("Z", "X").to_matrix()
        b.ellipsoid(mid + Vector((0.02, 0, 0)), (0.1, 0.08, 0.2), weights={"thigh" + s: 1.0}, rotation=rot, segments=10, rings=6)
        for spread in (-0.05, 0.0, 0.05):
            end = Vector(tip) + Vector((-abs(spread) * 0.4, spread, 0.012))  # tips rest on the ground
            b.tube([ball, end], [0.03, 0.012], material=HORN, weights=mesh.rigid("toe" + s), segments=6, caps=("flat", "point"))
    # Arms: shoulder mass, long forearm, three hooked claws.
    for side, y in (("L", 0.19), ("R", -0.19)):
        s = f".{side}"
        shoulder, elbow = SPEC["upperarm" + s].head, SPEC["upperarm" + s].tail
        wrist, hand = SPEC["hand" + s].head, SPEC["hand" + s].tail
        b.tube(
            [shoulder, elbow, wrist, hand],
            [0.065, 0.045, 0.032, 0.03],
            weights=mesh.chain_weights(["upperarm" + s, "forearm" + s, "hand" + s]),
            segments=8,
        )
        b.ellipsoid(Vector(shoulder) + Vector((0.0, 0.0, -0.02)), (0.09, 0.075, 0.1), weights={"spine2": 0.4, "upperarm" + s: 0.6}, segments=10, rings=6)
        sign = 1.0 if side == "L" else -1.0
        for spread in (-0.035, 0.0, 0.035):
            h = Vector(hand)
            claw = [h, h + Vector((0.07, spread * sign, -0.04)), h + Vector((0.12, spread * sign * 1.3, -0.12))]
            b.tube(claw, [0.016, 0.012, 0.002], material=HORN, weights=mesh.rigid("hand" + s), segments=6, caps=("flat", "point"))
    # Dorsal spines along the hunched back, then smaller ones down the tail.
    for x, z, length, bone in (
        (-0.02, 0.98, 0.20, "hips"),
        (0.08, 1.06, 0.26, "spine1"),
        (0.19, 1.13, 0.30, "spine1"),
        (0.30, 1.18, 0.26, "spine2"),
    ):
        base = Vector((x, 0.0, z))
        tip = base + Vector((-0.55, 0.0, 0.83)).normalized() * length
        b.tube([base, base.lerp(tip, 0.5) + Vector((0.02, 0, 0)), tip], [0.035, 0.02, 0.002], material=HORN, weights=mesh.rigid(bone), segments=6, caps=("flat", "point"))
    for i, (x, z) in enumerate(TAIL[1:5]):
        base = Vector((x, 0.0, z + 0.06 - i * 0.012))
        tip = base + Vector((-0.7, 0.0, 0.7)).normalized() * (0.12 - i * 0.02)
        b.tube([base, tip], [0.02, 0.002], material=HORN, weights=mesh.rigid(f"tail{i + 1}"), segments=6, caps=("flat", "point"))
    return b


# -- animation ----------------------------------------------------------------------------------


def _angle(v: Vector) -> float:
    return math.atan2(v.y, v.x)


def _wrap(a: float) -> float:
    return (a + math.pi) % (2.0 * math.pi) - math.pi


def _rest(name: str) -> float:
    spec = SPEC[name]
    return math.atan2(spec.tail[2] - spec.head[2], spec.tail[0] - spec.head[0])


def _length(name: str) -> float:
    spec = SPEC[name]
    return (Vector(spec.tail) - Vector(spec.head)).length


def leg(pose: Pose, side: str, hip: Vector, hips_delta: float, ball: Vector, meta_deg: float, toe_deg: float) -> None:
    """Place a foot: the ball at ``ball`` (x, z), the metatarsus rising at ``meta_deg``.

    ``meta_deg`` is the side-view angle from the ball up to the hock (90 = straight up, more =
    hock behind the ball). ``toe_deg`` is the toe's absolute angle (about -14 lies flat).
    """
    s = f".{side}"
    lf = _length("foot" + s)
    hock = ball + Vector((math.cos(math.radians(meta_deg)), math.sin(math.radians(meta_deg)))) * lf
    knee = rig.two_bone_ik(hip, hock, _length("thigh" + s), _length("shin" + s))
    d_thigh = _wrap(_angle(knee - hip) - _rest("thigh" + s))
    d_shin = _wrap(_angle(hock - knee) - _rest("shin" + s))
    d_foot = _wrap(_angle(ball - hock) - _rest("foot" + s))
    d_toe = _wrap(math.radians(toe_deg) - _rest("toe" + s))
    pose.rot("thigh" + s, x=d_thigh - hips_delta)
    pose.rot("shin" + s, x=d_shin - d_thigh)
    pose.rot("foot" + s, x=d_foot - d_shin)
    pose.rot("toe" + s, x=d_toe - d_foot)


def body(pose: Pose, dx: float, dz: float, pitch: float) -> Vector:
    """Move and pitch the hips; return the hip joint (x, z) the legs hang from."""
    pose.move("hips", (dx, 0.0, dz))
    pose.rot("hips", x=pitch)
    return Vector((dx, HIP_Z + dz))


def tail(pose: Pose, t: float, sway: float, lift: float, lag: float = 0.7, droop: float = 0.0) -> None:
    for i in range(1, 7):
        phase = 2.0 * math.pi * t - lag * i
        pose.rot(f"tail{i}", x=droop + lift * math.sin(2 * phase), z=sway * math.sin(phase) * (0.6 + 0.15 * i))


def smooth(x: float) -> float:
    x = max(0.0, min(1.0, x))
    return x * x * (3 - 2 * x)


STANCE = 0.55
STRIDE = 0.27


def foot_track(phase: float) -> tuple[Vector, float, float]:
    """Ball position, metatarsus angle and toe angle over one walk cycle (0 = heel strike)."""
    phase %= 1.0
    if phase < STANCE:
        s = phase / STANCE
        return Vector((STRIDE - 2 * STRIDE * s, 0.035)), 118.0 - 40.0 * s, -14.0
    s = (phase - STANCE) / (1.0 - STANCE)
    e = smooth(s)
    lift = math.sin(math.pi * s)
    return (
        Vector((-STRIDE + 2 * STRIDE * e, 0.035 + 0.13 * lift)),
        78.0 + 40.0 * e + 28.0 * lift,
        -14.0 - 40.0 * lift * (1 - s),
    )


def walk(i: int) -> Pose:
    t = i / 8
    pose = Pose()
    bob = -0.025 * math.cos(4 * math.pi * t)
    pitch = math.radians(-5 + 2 * math.cos(4 * math.pi * t))
    hip = body(pose, 0.0, -0.02 + bob, pitch)
    for side, offset in (("L", 0.0), ("R", 0.5)):
        ball, meta, toe = foot_track(t + offset)
        leg(pose, side, hip, pitch, ball, meta, toe)
    swing = math.radians(20) * math.cos(2 * math.pi * t)
    pose.rot("upperarm.L", x=-swing)
    pose.rot("upperarm.R", x=swing)
    pose.rot("forearm.L", x=math.radians(10) + max(0.0, -swing) * 0.6)
    pose.rot("forearm.R", x=math.radians(10) + max(0.0, swing) * 0.6)
    pose.rot("spine1", z=math.radians(3) * math.sin(2 * math.pi * t))
    pose.rot("spine2", x=math.radians(2), z=math.radians(4) * math.sin(2 * math.pi * t))
    pose.rot("neck", x=-pitch * 0.5)
    pose.rot("head", x=-pitch * 0.5 + math.radians(2) * math.cos(4 * math.pi * t), z=-math.radians(4) * math.sin(2 * math.pi * t))
    pose.rot("jaw", x=-math.radians(6))
    tail(pose, t, math.radians(7), math.radians(2))
    return pose


def idle(i: int) -> Pose:
    t = i / 6
    breath = math.sin(2 * math.pi * t)
    pose = Pose()
    pitch = math.radians(-3)
    hip = body(pose, 0.0, -0.03 + 0.01 * breath, pitch)
    leg(pose, "L", hip, pitch, Vector((0.12, 0.035)), 112.0, -14.0)
    leg(pose, "R", hip, pitch, Vector((-0.08, 0.035)), 100.0, -14.0)
    pose.rot("spine1", x=math.radians(2) * breath)
    pose.rot("spine2", x=math.radians(2) * breath)
    pose.rot("neck", x=-pitch * 0.5)
    pose.rot("head", x=math.radians(3) * math.sin(2 * math.pi * t + 1.0), z=math.radians(6) * math.sin(2 * math.pi * t))
    pose.rot("jaw", x=-math.radians(4) * (0.5 + 0.5 * breath))
    for side, sign in (("L", 1.0), ("R", -1.0)):
        pose.rot("upperarm." + side, x=math.radians(4) * math.sin(2 * math.pi * t + 0.5 * sign))
        pose.rot("forearm." + side, x=math.radians(8))
    tail(pose, t, math.radians(9), math.radians(2), lag=0.5)
    return pose


# Attack keys: (hips dx, hips dz, pitch, spine, arms, forearms, head, jaw), degrees and metres.
ATTACK = [
    (-0.06, 0.02, 12, 8, 95, 35, 10, -22),
    (-0.08, 0.04, 18, 10, 135, 40, 14, -32),
    (0.16, -0.06, -14, -10, -10, -5, -8, -38),
    (0.22, -0.08, -20, -12, -45, -10, -12, -24),
    (0.12, -0.04, -9, -4, -5, 5, -4, -10),
    (0.04, -0.02, -5, 0, 10, 10, 0, -6),
]


def attack(i: int) -> Pose:
    dx, dz, pitch_d, spine_d, arm_d, fore_d, head_d, jaw_d = ATTACK[i]
    pose = Pose()
    pitch = math.radians(pitch_d)
    hip = body(pose, dx, dz, pitch)
    leg(pose, "L", hip, pitch, Vector((0.30, 0.035)), 115.0 - 10 * (i >= 2), -14.0)
    leg(pose, "R", hip, pitch, Vector((-0.16, 0.035)), 92.0, -14.0)
    pose.rot("spine1", x=math.radians(spine_d) * 0.5)
    pose.rot("spine2", x=math.radians(spine_d) * 0.5)
    pose.rot("neck", x=-pitch * 0.4)
    pose.rot("head", x=math.radians(head_d) - pitch * 0.3)
    pose.rot("jaw", x=math.radians(jaw_d))
    lag = 0 if i < 2 else 1
    pose.rot("upperarm.L", x=math.radians(arm_d), z=math.radians(10))
    pose.rot("upperarm.R", x=math.radians(ATTACK[max(i - lag, 0)][4]), z=-math.radians(10))
    pose.rot("forearm.L", x=math.radians(fore_d))
    pose.rot("forearm.R", x=math.radians(ATTACK[max(i - lag, 0)][5]))
    tail(pose, i / 6, math.radians(5), math.radians(1), droop=-math.radians(pitch_d) * 0.4)
    return pose


# Death keys: (hips dx, hips dz, pitch, spine, head, arms, jaw, tail droop).
DEATH = [
    (-0.05, 0.02, 16, 8, 24, -35, -30, -6),
    (-0.06, -0.06, 8, 4, 14, -20, -24, 0),
    (-0.02, -0.22, -10, -6, -6, 10, -16, 6),
    (0.04, -0.38, -24, -12, -16, 30, -10, 12),
    (0.10, -0.48, -38, -16, -14, 45, -6, 16),
    (0.14, -0.53, -48, -18, -8, 55, -4, 18),
    (0.15, -0.55, -50, -18, -6, 58, -2, 19),
    (0.15, -0.55, -50, -18, -6, 58, -2, 19),
]


def death(i: int) -> Pose:
    dx, dz, pitch_d, spine_d, head_d, arm_d, jaw_d, droop_d = DEATH[i]
    pose = Pose()
    pitch = math.radians(pitch_d)
    hip = body(pose, dx, dz, pitch)
    # The legs buckle as the hips drop: the knees give way forward and the metatarsi fold flat
    # on the ground (a digitigrade lying down), instead of the knees driving into the floor.
    fold = max(0.0, min(1.0, (-dz - 0.06) / 0.49))
    leg(pose, "L", hip, pitch, Vector((0.10 + 0.26 * fold, 0.035)), 108.0 + 62.0 * fold, -14.0)
    leg(pose, "R", hip, pitch, Vector((-0.10 + 0.43 * fold, 0.035)), 100.0 + 68.0 * fold, -14.0)
    pose.rot("spine1", x=math.radians(spine_d) * 0.5)
    pose.rot("spine2", x=math.radians(spine_d) * 0.5)
    pose.rot("neck", x=math.radians(head_d) * 0.5)
    pose.rot("head", x=math.radians(head_d) * 0.5)
    pose.rot("jaw", x=math.radians(jaw_d))
    pose.rot("upperarm.L", x=math.radians(arm_d), z=math.radians(15))
    pose.rot("upperarm.R", x=math.radians(arm_d * 0.8), z=-math.radians(20))
    pose.rot("forearm.L", x=math.radians(20))
    pose.rot("forearm.R", x=math.radians(30))
    tail(pose, 0.0, 0.0, 0.0, droop=math.radians(droop_d))
    rig.settle(pose, BONES, LANDING)
    return pose


# What comes to rest on the ground as the body collapses: (bone, flesh below it, reach past it).
LANDING = [
    *[(f"{bone}.{side}", margin, reach) for side in ("L", "R") for bone, margin, reach in (("upperarm", 0.07, 0.0), ("forearm", 0.05, 0.0), ("hand", 0.02, 0.17))],
    ("neck", 0.15, 0.0),  # the jaw hangs 0.07 below the head joint, its flesh 0.05 more
    ("head", 0.09, 0.03),
    ("jaw", 0.07, 0.02),
    *[(f"tail{i}", margin, 0.0) for i, margin in enumerate((0.08, 0.07, 0.055, 0.04, 0.028, 0.017), start=1)],
]


def clips(eye: bpy.types.Material) -> list[Clip]:
    colour = next(n for n in eye.node_tree.nodes if n.type == "RGB").outputs[0]

    def fade_eyes(frame: int) -> None:
        # The glow dies with the monster: bright, then dim, then gone.
        name = "essence3" if frame < 5 else ("essence1" if frame == 5 else "void2")
        from .. import palette

        colour.default_value = palette.linear(name)

    return [
        Clip("idle", 6, 8.0, True, idle),
        Clip("walk", 8, 10.0, True, walk),
        Clip("attack", 6, 12.0, False, attack),
        Clip("death", 8, 10.0, False, death, effects=fade_eyes),
    ]


SHEET = sheet.SheetSpec(
    canvas=(176, 120),
    origin=(88, 72),
    vote=render.Vote(coverage=0.45, weights={"essence3": 8.0, "essence1": 8.0, "purple5": 1.6, "purple6": 1.6}),
    outline="void",
)


def build() -> tuple[bpy.types.Scene, bpy.types.Object, list[Clip], dict[str, bpy.types.Action]]:
    sc = scene.reset()
    scene.moonlight(sc, contact_shadow=True)
    mats = materials()
    armature = rig.build_armature("grunt_rig", BONES)
    body_obj = model().build("grunt", mats)
    mesh.bind(body_obj, armature)
    ground = bpy.data.meshes.new("catcher")
    ground.from_pydata([(-8, -8, 0), (8, -8, 0), (8, 8, 0), (-8, 8, 0)], [], [(0, 1, 2, 3)])
    ground_obj = bpy.data.objects.new("ShadowCatcher", ground)
    ground_obj.data.materials.append(toon.shadow_catcher("catcher", "warm", render.MARK_LIT, render.MARK_SHADOW))
    ground_obj.visible_shadow = False
    sc.collection.objects.link(ground_obj)
    all_clips = clips(mats[EYE])
    actions = {clip.name: rig.bake_clip(armature, clip) for clip in all_clips}
    return sc, armature, all_clips, actions


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    sc, armature, all_clips, actions = build()
    if save_blend:
        cache.mkdir(parents=True, exist_ok=True)
        bpy.ops.wm.save_as_mainfile(filepath=str(cache / f"{NAME}.blend"), check_existing=False)
    atlas, manifest = sheet.bake(sc, armature, armature, all_clips, actions, SHEET, meshes=[bpy.data.objects[NAME]])
    sheet.write(atlas, manifest, app_dir / OUTPUT, f"{NAME}")
    sheet.preview(atlas, manifest, cache / "preview" / f"{NAME}.png")

