"""The skeleton and gait shared by the bigger monsters: two flat-footed legs, long arms, a spine.

A monster gives its proportions as a ``Build``; ``Biped`` turns them into bones and poses them.
Everything is in the model's side view (x forward, z up), as in ``rig.py``.
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from pathlib import Path

import bpy
from mathutils import Vector

from . import mesh, palette, render, rig, scene, sheet, toon
from .rig import BoneSpec, Clip, Pose

Point = tuple[float, float]
DEATH_FRAMES = 8


@dataclass(frozen=True)
class Build:
    """Joints in metres, as (x, z) in the side view, with how far to each side limbs sit."""

    hip: Point
    knee: Point
    ankle: Point
    toe: Point
    leg_y: float
    waist: Point
    chest: Point
    neck: Point
    skull: Point
    snout: Point
    shoulder: Point
    elbow: Point
    wrist: Point
    fist: Point
    arm_y: float


def smooth(x: float) -> float:
    x = max(0.0, min(1.0, x))
    return x * x * (3 - 2 * x)


def _wrap(a: float) -> float:
    return (a + math.pi) % (2.0 * math.pi) - math.pi


def _angle(v: Vector) -> float:
    return math.atan2(v.y, v.x)


class Biped:
    def __init__(self, build: Build) -> None:
        b = self.build = build

        def bone(name: str, head: Point, tail: Point, parent: str | None, y: float = 0.0) -> BoneSpec:
            return BoneSpec(name, (head[0], y, head[1]), (tail[0], y, tail[1]), parent)

        self.bones = [
            BoneSpec("root", (0.0, 0.0, 0.0), (0.0, 0.0, 0.3)),
            bone("hips", b.hip, b.waist, "root"),
            bone("spine1", b.waist, b.chest, "hips"),
            bone("spine2", b.chest, b.neck, "spine1"),
            bone("neck", b.neck, b.skull, "spine2"),
            bone("head", b.skull, b.snout, "neck"),
        ]
        for side, sign in (("L", 1.0), ("R", -1.0)):
            s, y = f".{side}", sign * b.leg_y
            self.bones += [
                bone("thigh" + s, b.hip, b.knee, "hips", y),
                bone("shin" + s, b.knee, b.ankle, "thigh" + s, y),
                bone("foot" + s, b.ankle, b.toe, "shin" + s, y),
            ]
            y = sign * b.arm_y
            self.bones += [
                bone("upperarm" + s, b.shoulder, b.elbow, "spine2", y),
                bone("forearm" + s, b.elbow, b.wrist, "upperarm" + s, y),
                bone("hand" + s, b.wrist, b.fist, "forearm" + s, y),
            ]
        self.spec = {bone.name: bone for bone in self.bones}

    def _rest(self, name: str) -> float:
        spec = self.spec[name]
        return math.atan2(spec.tail[2] - spec.head[2], spec.tail[0] - spec.head[0])

    def _length(self, name: str) -> float:
        spec = self.spec[name]
        return (Vector(spec.tail) - Vector(spec.head)).length

    def body(self, pose: Pose, dx: float, dz: float, pitch: float) -> Vector:
        """Move and pitch the hips; return the hip joint (x, z) the legs hang from."""
        pose.move("hips", (dx, 0.0, dz))
        pose.rot("hips", x=pitch)
        return Vector((self.build.hip[0] + dx, self.build.hip[1] + dz))

    def leg(self, pose: Pose, side: str, hip: Vector, pitch: float, x: float, lift: float = 0.0, foot_deg: float = 0.0) -> None:
        """Place the ankle ``x`` ahead of the origin and ``lift`` above where it stands flat."""
        s = f".{side}"
        ankle = Vector((x, self.build.ankle[1] + lift))
        knee = rig.two_bone_ik(hip, ankle, self._length("thigh" + s), self._length("shin" + s))
        d_thigh = _wrap(_angle(knee - hip) - self._rest("thigh" + s))
        d_shin = _wrap(_angle(ankle - knee) - self._rest("shin" + s))
        pose.rot("thigh" + s, x=d_thigh - pitch)
        pose.rot("shin" + s, x=d_shin - d_thigh)
        pose.rot("foot" + s, x=math.radians(foot_deg) - d_shin)

    def trailing(self, hip: Vector, x: float, margin: float) -> float:
        """How far back the ankle must slide from ``x`` for the knee to stay ``margin`` clear of
        the ground: a leg folding under a falling body stretches out behind it."""
        upper, lower = self._length("thigh.R"), self._length("shin.R")
        for step in range(250):
            ankle = Vector((x - 0.02 * step, self.build.ankle[1]))
            if rig.two_bone_ik(hip, ankle, upper, lower).y >= margin:
                return ankle.x
        return x

    def stride(self, pose: Pose, t: float, pitch: float, half_stride: float, stance: float, bob: float, lift: float) -> float:
        """The legs and hips of a walk at cycle time ``t``: a planted foot slides back
        ``2 * half_stride`` in ``stance`` of the cycle. Returns the arm swing, -1..1."""
        hip = self.body(pose, 0.0, -bob * (1.5 + math.cos(4 * math.pi * t)), pitch)
        for side, offset in (("L", 0.0), ("R", 0.5)):
            phase = (t + offset) % 1.0
            if phase < stance:
                self.leg(pose, side, hip, pitch, half_stride * (1 - 2 * phase / stance))
            else:
                s = (phase - stance) / (1.0 - stance)
                up = math.sin(math.pi * s)
                self.leg(pose, side, hip, pitch, half_stride * (2 * smooth(s) - 1), lift * up, 8.0 * up)
        return math.cos(2 * math.pi * t)


def turn(pose: Pose, **degrees: float) -> None:
    """Rotate bones in the side view, in degrees; both arms' bones when no side is given."""
    for name, angle in degrees.items():
        if name in ("upperarm", "forearm", "hand"):
            for side in ("L", "R"):
                pose.rot(f"{name}.{side}", x=math.radians(angle))
        else:
            pose.rot(name, x=math.radians(angle))


def dying_eyes(eye: bpy.types.Material):
    """The glow dies with the monster: bright, then dim, then gone."""
    colour = next(n for n in eye.node_tree.nodes if n.type == "RGB").outputs[0]

    def effect(frame: int) -> None:
        name = "essence3" if frame < 5 else ("essence1" if frame == 5 else "void2")
        colour.default_value = palette.linear(name)

    return effect


def bake(name: str, output: str, biped: Biped, model: mesh.Body, mats: list[bpy.types.Material], clips: list[Clip], spec: sheet.SheetSpec, sc: bpy.types.Scene, app_dir: Path, cache: Path, save_blend: bool) -> None:
    """Rig ``model`` in ``sc`` (already lit, where ``mats`` were made) and bake its sheet."""
    armature = rig.build_armature(f"{name}_rig", biped.bones)
    body = model.build(name, mats)
    mesh.bind(body, armature)
    bake_rigged(name, output, armature, body, clips, spec, sc, app_dir, cache, save_blend)


def bake_rigged(name: str, output: str, armature: bpy.types.Object, body: bpy.types.Object, clips: list[Clip], spec: sheet.SheetSpec, sc: bpy.types.Scene, app_dir: Path, cache: Path, save_blend: bool) -> None:
    ground = bpy.data.meshes.new("catcher")
    ground.from_pydata([(-16, -16, 0), (16, -16, 0), (16, 16, 0), (-16, 16, 0)], [], [(0, 1, 2, 3)])
    catcher = bpy.data.objects.new("ShadowCatcher", ground)
    catcher.data.materials.append(toon.shadow_catcher("catcher", "warm", render.MARK_LIT, render.MARK_SHADOW))
    catcher.visible_shadow = False
    sc.collection.objects.link(catcher)
    actions = {clip.name: rig.bake_clip(armature, clip) for clip in clips}
    if save_blend:
        cache.mkdir(parents=True, exist_ok=True)
        bpy.ops.wm.save_as_mainfile(filepath=str(cache / f"{name}.blend"), check_existing=False)
    atlas, manifest = sheet.bake(sc, armature, armature, clips, actions, spec, meshes=[body])
    sheet.write(atlas, manifest, app_dir / output, name)
    sheet.preview(atlas, manifest, cache / "preview" / f"{name}.png")


def new_scene() -> bpy.types.Scene:
    sc = scene.reset()
    scene.moonlight(sc, contact_shadow=True)
    return sc
