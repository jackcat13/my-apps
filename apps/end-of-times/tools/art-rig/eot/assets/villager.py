"""The villager: a hooded survivor who gathers wood, stone, ore and food for the Town center.

About 1.75 m tall, in a hood and mantle over a short tunic, a pick in the right hand. Modelled
facing +X with its origin on the ground between the feet; every clip is in place (the game moves
the entity). The carry clip swaps the pick for a sack hugged to the chest, and the farm clip for a
hoe worked with both hands.

The walk is matched to ``VILLAGER_WALK_SPEED_M`` in ``src/economy.rs`` (1.5 m/s): a planted foot
slides back ``2 * HALF_STRIDE`` metres in ``STANCE * CYCLE`` seconds, so the feet don't skate.
"""

from __future__ import annotations

import math
from pathlib import Path

import bpy
from mathutils import Vector

from .. import mesh, render, rig, scene, sheet, toon
from ..rig import BoneSpec, Clip, Pose

NAME = "villager"
OUTPUT = "assets/images/units/villager.png"

HIP_Z = 0.92
LEG_Y = 0.1
SHOULDER_Y = 0.2


def _leg(side: str, y: float) -> list[BoneSpec]:
    s = f".{side}"
    return [
        BoneSpec("thigh" + s, (0.0, y, HIP_Z), (0.03, y, 0.50), "hips"),
        BoneSpec("shin" + s, (0.03, y, 0.50), (0.0, y, 0.09), "thigh" + s),
        BoneSpec("foot" + s, (0.0, y, 0.09), (0.15, y, 0.03), "shin" + s),
    ]


def _arm(side: str, y: float) -> list[BoneSpec]:
    s = f".{side}"
    return [
        BoneSpec("upperarm" + s, (0.0, y, 1.38), (0.0, y * 1.08, 1.10), "spine2"),
        BoneSpec("forearm" + s, (0.0, y * 1.08, 1.10), (0.03, y * 1.08, 0.87), "upperarm" + s),
        BoneSpec("hand" + s, (0.03, y * 1.08, 0.87), (0.05, y * 1.08, 0.79), "forearm" + s),
    ]


BONES = [
    BoneSpec("root", (0.0, 0.0, 0.0), (0.0, 0.0, 0.3)),
    BoneSpec("hips", (0.0, 0.0, HIP_Z), (0.0, 0.0, 1.08), "root"),
    BoneSpec("spine1", (0.0, 0.0, 1.08), (0.0, 0.0, 1.24), "hips"),
    BoneSpec("spine2", (0.0, 0.0, 1.24), (0.0, 0.0, 1.42), "spine1"),
    BoneSpec("neck", (0.0, 0.0, 1.42), (0.01, 0.0, 1.52), "spine2"),
    BoneSpec("head", (0.01, 0.0, 1.52), (0.02, 0.0, 1.74), "neck"),
    *_leg("L", LEG_Y),
    *_leg("R", -LEG_Y),
    *_arm("L", SHOULDER_Y),
    *_arm("R", -SHOULDER_Y),
]
SPEC = {b.name: b for b in BONES}

HOE = BoneSpec("hoe", (0.0, 0.0, 1.0), (0.3, 0.0, 1.0), "root")
"""The hoe goes its own way and the hands follow it, so both can hold it. Its bone starts at the
butt of the haft."""

CLOTH, TUNIC, SKIN, LEGS, BOOT, WOOD, METAL, SACK = range(8)


def _shade(name: str, stops: list[tuple[float, str]], rim: str) -> bpy.types.Material:
    t = toon.Toon(name)
    tone = t.ramp(t.key, stops)
    return t.finish(t.mix(t.rim_edge(0.25, 0.45), tone, t.colour(rim)))


def materials() -> list[bpy.types.Material]:
    # docs/design.md: villagers read warm and earthen against the near-black monsters. Against
    # the ground (earth0-earth2, ground.py) they need their own values: a tunic and face lighter
    # than any plate, a cool hood, and dark cool legs, so no part of the body is the ground's
    # colour.
    return [
        _shade("villager_cloth", [(0.0, "purple1"), (0.15, "purple2"), (0.45, "purple3"), (0.75, "purple4")], "purple6"),
        _shade("villager_tunic", [(0.0, "earth1"), (0.15, "earth3"), (0.45, "earth4"), (0.75, "earth5")], "earth5"),
        _shade("villager_skin", [(0.0, "earth2"), (0.15, "earth3"), (0.45, "earth4"), (0.75, "earth5")], "earth5"),
        _shade("villager_legs", [(0.0, "void2"), (0.15, "purple0"), (0.45, "purple1"), (0.75, "purple2")], "purple4"),
        _shade("villager_boot", [(0.0, "void"), (0.15, "void2"), (0.45, "earth0"), (0.75, "earth1")], "earth2"),
        _shade("villager_wood", [(0.0, "earth1"), (0.15, "earth2"), (0.45, "earth3"), (0.75, "earth4")], "earth5"),
        _shade("villager_metal", [(0.0, "purple1"), (0.15, "purple2"), (0.45, "purple4"), (0.75, "purple5")], "purple6"),
        _shade("villager_sack", [(0.0, "earth1"), (0.15, "earth2"), (0.45, "earth4"), (0.75, "earth5")], "earth5"),
    ]


def model() -> mesh.Body:
    b = mesh.Body()
    forward = (1.0, 0.0, 0.0)  # vertical tubes: their "up" radius is the depth along +X
    # Torso and tunic: a tube from the hem to the neck, wider at the shoulders.
    b.tube(
        [(0.0, 0, 0.74), (0.0, 0, 0.92), (0.0, 0, 1.10), (0.0, 0, 1.28), (0.0, 0, 1.42), (0.01, 0, 1.50)],
        [(0.17, 0.13), (0.15, 0.11), (0.15, 0.10), (0.18, 0.11), (0.15, 0.09), (0.06, 0.06)],
        material=TUNIC,
        weights=mesh.chain_weights(["hips", "hips", "spine1", "spine2", "neck"]),
        segments=12,
        up=forward,
        caps=("flat", "round"),
    )
    # Mantle over the shoulders and the hood round the head, the face open to the front.
    b.ellipsoid((-0.02, 0, 1.39), (0.14, 0.24, 0.11), material=CLOTH, weights={"spine2": 1.0}, segments=12, rings=7)
    b.ellipsoid((0.035, 0, 1.62), (0.095, 0.085, 0.105), material=SKIN, weights={"head": 1.0}, segments=10, rings=7)
    b.ellipsoid((-0.025, 0, 1.65), (0.11, 0.105, 0.125), material=CLOTH, weights={"head": 1.0}, segments=12, rings=8)
    b.tube(
        [(-0.07, 0, 1.70), (-0.15, 0, 1.62), (-0.18, 0, 1.50)],
        [0.06, 0.045, 0.01],
        material=CLOTH,
        weights=mesh.rigid("head"),
        segments=8,
        caps=("round", "point"),
    )
    # Legs and boots.
    for side, y in (("L", LEG_Y), ("R", -LEG_Y)):
        s = f".{side}"
        hip, knee, ankle = SPEC["thigh" + s].head, SPEC["thigh" + s].tail, SPEC["shin" + s].tail
        b.tube(
            [hip, knee, ankle],
            [0.075, 0.06, 0.05],
            material=LEGS,
            weights=mesh.chain_weights(["thigh" + s, "shin" + s]),
            segments=10,
        )
        b.tube(
            [(-0.05, y, 0.06), (0.06, y, 0.05), (0.15, y, 0.04)],
            [(0.05, 0.05), (0.05, 0.045), (0.04, 0.03)],
            material=BOOT,
            weights=mesh.rigid("foot" + s),
            segments=8,
        )
    # Arms and hands.
    for side in ("L", "R"):
        s = f".{side}"
        shoulder, elbow = SPEC["upperarm" + s].head, SPEC["upperarm" + s].tail
        wrist, hand = SPEC["hand" + s].head, SPEC["hand" + s].tail
        b.tube(
            [shoulder, elbow, wrist],
            [0.055, 0.045, 0.038],
            material=TUNIC,
            weights=mesh.chain_weights(["upperarm" + s, "forearm" + s]),
            segments=8,
        )
        b.ellipsoid(hand, (0.04, 0.035, 0.05), material=SKIN, weights={"hand" + s: 1.0}, segments=8, rings=5)
    return b


def pick() -> mesh.Body:
    """The pick, held by the end of its haft in the right hand, head forward."""
    b = mesh.Body()
    grip = Vector(SPEC["hand.R"].tail)
    rigid = mesh.rigid("hand.R")
    b.tube([grip - Vector((0.06, 0, 0)), grip + Vector((0.56, 0, 0))], [0.02, 0.02], material=WOOD, weights=rigid, segments=6)
    head = grip + Vector((0.52, 0, 0))
    b.tube(
        [head + Vector((-0.04, 0, -0.17)), head, head + Vector((-0.04, 0, 0.17))],
        [0.006, 0.035, 0.006],
        material=METAL,
        weights=rigid,
        segments=6,
        caps=("point", "point"),
    )
    return b


HOE_LENGTH = 1.3
HOE_BLADE = 0.17


def hoe() -> mesh.Body:
    """The hoe: a long haft ahead of its bone, the blade square to its far end."""
    b = mesh.Body()
    butt = Vector(HOE.head)
    end = butt + Vector((HOE_LENGTH, 0, 0))
    rigid = mesh.rigid("hoe")
    b.tube([butt, end + Vector((0.03, 0, 0))], [0.02, 0.02], material=WOOD, weights=rigid, segments=6)
    b.tube(
        [end + Vector((0, 0, 0.03)), end + Vector((0, 0, -0.06)), end + Vector((0, 0, -HOE_BLADE))],
        [(0.03, 0.03), (0.08, 0.02), (0.1, 0.01)],
        material=METAL,
        weights=rigid,
        segments=8,
        up=(1.0, 0.0, 0.0),
        caps=("flat", "flat"),
    )
    return b


def sack() -> mesh.Body:
    """The load, hugged to the chest on the way back to the Town center."""
    b = mesh.Body()
    b.ellipsoid((0.25, 0, 1.12), (0.14, 0.17, 0.15), material=SACK, weights={"spine2": 1.0}, segments=10, rings=7)
    b.tube(
        [(0.25, 0, 1.24), (0.25, 0, 1.31)],
        [0.05, 0.02],
        material=SACK,
        weights=mesh.rigid("spine2"),
        segments=6,
        caps=("flat", "point"),
    )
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


def leg(pose: Pose, side: str, hip: Vector, hips_delta: float, ankle: Vector, foot_deg: float) -> None:
    """Place the ankle at ``ankle`` (x, z), the foot pitched ``foot_deg`` (0 = flat, + = toe up)."""
    s = f".{side}"
    knee = rig.two_bone_ik(hip, ankle, _length("thigh" + s), _length("shin" + s))
    d_thigh = _wrap(_angle(knee - hip) - _rest("thigh" + s))
    d_shin = _wrap(_angle(ankle - knee) - _rest("shin" + s))
    d_foot = math.radians(foot_deg)  # relative to the foot's rest pitch, which lies flat
    pose.rot("thigh" + s, x=d_thigh - hips_delta)
    pose.rot("shin" + s, x=d_shin - d_thigh)
    pose.rot("foot" + s, x=d_foot - d_shin)


def body(pose: Pose, dz: float, pitch: float) -> Vector:
    """Lower and pitch the hips; return the hip joint (x, z) the legs hang from."""
    pose.move("hips", (0.0, 0.0, dz))
    pose.rot("hips", x=pitch)
    return Vector((0.0, HIP_Z + dz))


def smooth(x: float) -> float:
    x = max(0.0, min(1.0, x))
    return x * x * (3 - 2 * x)


ANKLE_Z = 0.09
SPEED = 1.5
"""Metres per second: ``VILLAGER_WALK_SPEED_M`` in ``src/economy.rs``."""
WALK_FRAMES = 8
CYCLE = 0.8
"""Seconds per walk cycle (two steps): ``WALK_FRAMES`` at 10 fps."""
STANCE = 0.6
HALF_STRIDE = SPEED * STANCE * CYCLE / 2.0


def foot_track(phase: float) -> tuple[Vector, float]:
    """Ankle position and foot pitch over one walk cycle (0 = heel strike)."""
    phase %= 1.0
    if phase < STANCE:
        s = phase / STANCE
        x = HALF_STRIDE - 2 * HALF_STRIDE * s
        roll = 12.0 * (1 - smooth(s * 4)) - 18.0 * smooth((s - 0.7) / 0.3)  # heel strike .. toe off
        return Vector((x, ANKLE_Z + 0.03 * max(0.0, -roll) / 18.0)), roll
    s = (phase - STANCE) / (1.0 - STANCE)
    lift = math.sin(math.pi * s)
    return Vector((-HALF_STRIDE + 2 * HALF_STRIDE * smooth(s), ANKLE_Z + 0.12 * lift)), -10.0 * (1 - s) + 12.0 * s


def stride(pose: Pose, t: float, pitch: float) -> float:
    """The legs and hips of a walk at cycle time ``t``; returns the arm swing (radians)."""
    bob = -0.03 * math.cos(4 * math.pi * t)
    hip = body(pose, -0.025 + bob, pitch)
    for side, offset in (("L", 0.0), ("R", 0.5)):
        ankle, foot = foot_track(t + offset)
        leg(pose, side, hip, pitch, ankle, foot)
    pose.rot("spine1", z=math.radians(4) * math.sin(2 * math.pi * t))
    pose.rot("spine2", z=math.radians(-6) * math.sin(2 * math.pi * t))
    pose.rot("neck", x=-pitch * 0.5)
    pose.rot("head", x=-pitch * 0.5, z=math.radians(2) * math.sin(2 * math.pi * t))
    return math.radians(24) * math.cos(2 * math.pi * t)


def carry_pick(pose: Pose) -> None:
    """The pick hangs from the right hand, head down and forward."""
    pose.rot("hand.R", x=-math.radians(60))


def walk(i: int) -> Pose:
    t = i / WALK_FRAMES
    pose = Pose()
    swing = stride(pose, t, math.radians(3))
    pose.rot("upperarm.L", x=-swing, z=math.radians(4))
    pose.rot("upperarm.R", x=swing * 0.7, z=-math.radians(6))
    pose.rot("forearm.L", x=math.radians(12) + max(0.0, -swing) * 0.8)
    pose.rot("forearm.R", x=math.radians(18) + max(0.0, swing) * 0.6)
    carry_pick(pose)
    return pose


def carry(i: int) -> Pose:
    t = i / WALK_FRAMES
    pose = Pose()
    stride(pose, t, math.radians(-4))  # leaning back a little under the load
    for side, sign in (("L", 1.0), ("R", -1.0)):
        pose.rot("upperarm." + side, x=math.radians(38), z=-sign * math.radians(6))
        pose.rot("forearm." + side, x=math.radians(62))
    return pose


def idle(i: int) -> Pose:
    t = i / 6
    breath = math.sin(2 * math.pi * t)
    pose = Pose()
    hip = body(pose, -0.015 + 0.006 * breath, 0.0)
    leg(pose, "L", hip, 0.0, Vector((0.05, ANKLE_Z)), 0.0)
    leg(pose, "R", hip, 0.0, Vector((-0.05, ANKLE_Z)), 0.0)
    pose.rot("spine1", x=math.radians(1.5) * breath)
    pose.rot("spine2", x=math.radians(1.5) * breath)
    pose.rot("head", z=math.radians(8) * math.sin(2 * math.pi * t), x=math.radians(2) * math.sin(2 * math.pi * t + 1.0))
    for side, sign in (("L", 1.0), ("R", -1.0)):
        pose.rot("upperarm." + side, x=math.radians(3) * math.sin(2 * math.pi * t + 0.5 * sign), z=sign * math.radians(4))
        pose.rot("forearm." + side, x=math.radians(10))
    carry_pick(pose)
    return pose


# Work keys: (hips dz, pitch, spine, right upper arm, right forearm, right hand, left upper arm),
# degrees and metres. Wind up overhead, strike the ground in front, pull free.
WORK = [
    (-0.03, 4, 2, 120, 30, 10, 20),
    (-0.04, 8, 6, 165, 35, 25, 30),
    (-0.06, -6, -6, 95, 10, -10, 10),
    (-0.10, -16, -12, 40, 5, -40, -5),
    (-0.09, -14, -10, 35, 10, -35, -5),
    (-0.05, -4, -2, 70, 25, -10, 10),
]


def work(i: int) -> Pose:
    dz, pitch_d, spine_d, arm_d, fore_d, hand_d, left_d = WORK[i]
    pose = Pose()
    pitch = math.radians(pitch_d)
    hip = body(pose, dz, pitch)
    leg(pose, "L", hip, pitch, Vector((0.20, ANKLE_Z)), 0.0)
    leg(pose, "R", hip, pitch, Vector((-0.18, ANKLE_Z)), -6.0)
    pose.rot("spine1", x=-math.radians(spine_d) * 0.5)
    pose.rot("spine2", x=-math.radians(spine_d) * 0.5, z=-math.radians(10))
    pose.rot("neck", x=-pitch * 0.4)
    pose.rot("head", x=-pitch * 0.3 - math.radians(6))
    pose.rot("upperarm.R", x=math.radians(arm_d), z=-math.radians(8))
    pose.rot("forearm.R", x=math.radians(fore_d))
    pose.rot("hand.R", x=math.radians(hand_d))
    pose.rot("upperarm.L", x=math.radians(left_d), z=math.radians(8))
    pose.rot("forearm.L", x=math.radians(35))
    return pose


# Farm keys: (hips dz, pitch, blade, haft angle), metres and degrees. ``blade`` is where the edge of
# the hoe is, as (x, z). Lift the hoe, chop it into the soil well ahead, drag the soil back
# towards the feet.
FARM = [
    (-0.05, -8, (0.92, 0.42), -30),
    (-0.03, -2, (1.12, 1.02), 4),
    (-0.02, 2, (1.02, 1.46), 28),
    (-0.05, -8, (1.16, 0.72), -14),
    (-0.10, -20, (0.98, 0.0), -45),
    (-0.11, -20, (0.86, 0.0), -48),
    (-0.10, -16, (0.72, 0.0), -52),
    (-0.08, -12, (0.64, 0.04), -54),
]


def farm(i: int) -> Pose:
    dz, pitch_d, (blade_x, blade_z), angle_d = FARM[i]
    pose = Pose()
    pitch = math.radians(pitch_d)
    hip = body(pose, dz, pitch)
    leg(pose, "L", hip, pitch, Vector((0.18, ANKLE_Z)), 0.0)
    leg(pose, "R", hip, pitch, Vector((-0.16, ANKLE_Z)), -6.0)
    pose.rot("spine1", x=pitch * 0.4)
    pose.rot("spine2", x=pitch * 0.4)
    pose.rot("neck", x=-pitch * 0.4)
    pose.rot("head", x=-pitch * 0.4 - math.radians(8))
    angle = math.radians(angle_d)
    along = Vector((math.cos(angle), 0.0, math.sin(angle)))
    down = Vector((math.sin(angle), 0.0, -math.cos(angle)))
    butt = Vector((blade_x, 0.0, blade_z)) - along * HOE_LENGTH - down * HOE_BLADE
    pose.move("hoe", butt - Vector(HOE.head))
    pose.rot("hoe", x=angle)
    for side, sign, grip in (("R", -1.0, 0.1), ("L", 1.0, 0.42)):
        elbow = Vector((-0.3, 0.6 * sign, -1.0))
        rig.reach(pose, BONES, f"upperarm.{side}", f"forearm.{side}", butt + along * grip, elbow, extra=_length(f"hand.{side}"))
    return pose


# Fall keys: hips dx, dz, pitch; spine, arms, head. Struck, it staggers, drops to its knees and
# goes down on its face.
FALL = [
    (-0.04, -0.03, 8, 6, 15, 14),
    (-0.05, -0.12, 4, 0, 5, 6),
    (-0.02, -0.34, -8, -10, 10, -10),
    (0.04, -0.52, -30, -14, 40, -12),
    (0.12, -0.66, -60, -8, 85, 0),
    (0.16, -0.74, -80, -4, 120, 6),
    (0.17, -0.76, -84, -2, 130, 8),
    (0.17, -0.76, -84, -2, 130, 8),
]


def fall(i: int, clear: float = 0.08) -> Pose:
    """``clear`` is how far above the ground the arms come to rest: more for what they hold."""
    dx, dz, pitch_d, spine_d, arm_d, head_d = FALL[i]
    pose = Pose()
    pitch = math.radians(pitch_d)
    hip = body(pose, dz, pitch)
    pose.move("hips", (dx, 0.0, 0.0))
    hip.x += dx
    for side, back in (("L", 0.0), ("R", -0.06)):
        # The ankle slides back until the knee clears the ground: the legs stretch out behind.
        ankle = Vector((back, ANKLE_Z))
        while ankle.x > -0.75 and rig.two_bone_ik(hip, ankle, _length(f"thigh.{side}"), _length(f"shin.{side}")).y < 0.09:
            ankle.x -= 0.02
        # A foot trailing toes down needs its ankle that much higher.
        trailing = smooth(-ankle.x / 0.6)
        ankle.y += 0.12 * trailing
        leg(pose, side, hip, pitch, ankle, -70.0 * trailing)
        pose.rot(f"upperarm.{side}", x=math.radians(arm_d))
        pose.rot(f"forearm.{side}", x=math.radians(20))
    for name in ("spine1", "spine2"):
        pose.rot(name, x=math.radians(spine_d) / 2)
    pose.rot("head", x=math.radians(head_d))
    rig.settle(pose, BONES, [(f"{bone}.{side}", clear, 0.0) for side in ("L", "R") for bone in ("upperarm", "forearm", "hand")])
    return pose


def clips(pick_obj: bpy.types.Object, sack_obj: bpy.types.Object, hoe_obj: bpy.types.Object) -> list[Clip]:
    def holding(held: bpy.types.Object | None):
        """What it has in its hands: nothing as it falls. At rest it holds the pick."""

        def effect(frame: int) -> None:
            shown = held if frame >= 0 else pick_obj
            for thing in (pick_obj, sack_obj, hoe_obj):
                thing.hide_render = thing is not shown

        return effect

    return [
        Clip("idle", 6, 6.0, True, idle, effects=holding(pick_obj)),
        Clip("walk", WALK_FRAMES, WALK_FRAMES / CYCLE, True, walk, effects=holding(pick_obj)),
        Clip("work", 6, 9.0, True, work, effects=holding(pick_obj)),
        Clip("carry", WALK_FRAMES, WALK_FRAMES / CYCLE, True, carry, effects=holding(sack_obj)),
        Clip("farm", len(FARM), 8.0, True, farm, effects=holding(hoe_obj)),
        Clip("death", len(FALL), 10.0, False, fall, effects=holding(None)),
    ]


SHEET = sheet.SheetSpec(
    canvas=(160, 120),
    origin=(80, 92),
    vote=render.Vote(coverage=0.45, weights={"earth5": 2.0, "earth4": 1.4, "purple5": 1.6, "purple6": 1.6}),
    outline="void",
)


def build() -> tuple[bpy.types.Scene, bpy.types.Object, list[Clip], dict[str, bpy.types.Action], list[bpy.types.Object]]:
    sc = scene.reset()
    scene.moonlight(sc, contact_shadow=True)
    mats = materials()
    armature = rig.build_armature("villager_rig", [*BONES, HOE])
    parts = [
        model().build(NAME, mats),
        pick().build("villager_pick", mats),
        hoe().build("villager_hoe", mats),
        sack().build("villager_sack", mats),
    ]
    for part in parts:
        mesh.bind(part, armature)
    parts[2].hide_render = True
    parts[3].hide_render = True
    ground = bpy.data.meshes.new("catcher")
    ground.from_pydata([(-8, -8, 0), (8, -8, 0), (8, 8, 0), (-8, 8, 0)], [], [(0, 1, 2, 3)])
    ground_obj = bpy.data.objects.new("ShadowCatcher", ground)
    ground_obj.data.materials.append(toon.shadow_catcher("catcher", "warm", render.MARK_LIT, render.MARK_SHADOW))
    ground_obj.visible_shadow = False
    sc.collection.objects.link(ground_obj)
    all_clips = clips(parts[1], parts[3], parts[2])
    actions = {clip.name: rig.bake_clip(armature, clip) for clip in all_clips}
    return sc, armature, all_clips, actions, parts


def bake(app_dir: Path, cache: Path, save_blend: bool) -> None:
    sc, armature, all_clips, actions, parts = build()
    if save_blend:
        cache.mkdir(parents=True, exist_ok=True)
        bpy.ops.wm.save_as_mainfile(filepath=str(cache / f"{NAME}.blend"), check_existing=False)
    atlas, manifest = sheet.bake(sc, armature, armature, all_clips, actions, SHEET, meshes=parts[:3])
    sheet.write(atlas, manifest, app_dir / OUTPUT, NAME)
    sheet.preview(atlas, manifest, cache / "preview" / f"{NAME}.png")
