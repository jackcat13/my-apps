"""Armatures and keyframed clips, built from code.

Bone convention: every bone is rolled so its local X axis points to the model's right (-Y in the
rest pose, the model facing +X). A positive local-X rotation therefore turns a bone
counter-clockwise in the side view (x forward, z up): legs swing forward, a spine pitches up.

A clip is a function from a frame index to a ``Pose`` (bone -> rotation/location); ``bake_clip``
keyframes one Blender Action per clip, one key per sprite frame, so the .blend's Action editor
shows exactly the frames the sprite sheet will contain.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field

import bpy
from mathutils import Euler, Matrix, Vector


@dataclass(frozen=True)
class BoneSpec:
    name: str
    head: tuple[float, float, float]
    tail: tuple[float, float, float]
    parent: str | None = None


@dataclass
class Pose:
    """Local pose-bone transforms: Euler XYZ rotations (radians) and armature-space offsets."""

    rotation: dict[str, tuple[float, float, float]] = field(default_factory=dict)
    offset: dict[str, tuple[float, float, float]] = field(default_factory=dict)

    def rot(self, bone: str, x: float = 0.0, y: float = 0.0, z: float = 0.0) -> None:
        rx, ry, rz = self.rotation.get(bone, (0.0, 0.0, 0.0))
        self.rotation[bone] = (rx + x, ry + y, rz + z)

    def move(self, bone: str, delta: Sequence[float]) -> None:
        dx, dy, dz = self.offset.get(bone, (0.0, 0.0, 0.0))
        self.offset[bone] = (dx + delta[0], dy + delta[1], dz + delta[2])


@dataclass(frozen=True)
class Clip:
    name: str
    frames: int
    fps: float
    looping: bool
    pose: Callable[[int], Pose]
    effects: Callable[[int], None] | None = None
    """Non-skeletal changes per frame (a glow dying out); called with -1 to restore the rest state."""


def build_armature(name: str, bones: Sequence[BoneSpec]) -> bpy.types.Object:
    data = bpy.data.armatures.new(name)
    obj = bpy.data.objects.new(name, data)
    bpy.context.scene.collection.objects.link(obj)
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    side = Vector((0.0, -1.0, 0.0))
    for spec in bones:
        edit = data.edit_bones.new(spec.name)
        edit.head = spec.head
        edit.tail = spec.tail
        direction = (edit.tail - edit.head).normalized()
        z_axis = side.cross(direction)
        if z_axis.length < 1e-6:  # vertical bone pointing along Y: any lateral roll works
            z_axis = Vector((0.0, 0.0, 1.0))
        edit.align_roll(z_axis.normalized())
        if spec.parent:
            edit.parent = data.edit_bones[spec.parent]
            edit.use_connect = False
    bpy.ops.object.mode_set(mode="OBJECT")
    for bone in obj.pose.bones:
        bone.rotation_mode = "XYZ"
    return obj


def side_angle(vector: Sequence[float]) -> float:
    """Angle of a vector in the side view (x forward, z up), counter-clockwise from +X."""
    return math.atan2(vector[2], vector[0])


def rest_angle(armature: bpy.types.Object, bone: str) -> float:
    b = armature.data.bones[bone]
    return side_angle(b.tail_local - b.head_local)


def two_bone_ik(root: Vector, target: Vector, upper: float, lower: float) -> Vector:
    """Middle joint (x, z) of a two-bone chain from ``root`` reaching ``target``, bending forward."""
    delta = target - root
    distance = max(min(delta.length, upper + lower - 1e-4), abs(upper - lower) + 1e-4)
    cos_a = (upper * upper + distance * distance - lower * lower) / (2.0 * upper * distance)
    a = math.acos(max(-1.0, min(1.0, cos_a)))
    base = math.atan2(delta.y, delta.x)
    angle = base + a  # counter-clockwise: the knee ends up in front of the root-target line
    return Vector((root.x + upper * math.cos(angle), root.y + upper * math.sin(angle)))


def apply(armature: bpy.types.Object, pose: Pose) -> None:
    """Reset the rig, then set ``pose``. Offsets are armature-space; they are converted to local."""
    for bone in armature.pose.bones:
        bone.rotation_euler = (0.0, 0.0, 0.0)
        bone.location = (0.0, 0.0, 0.0)
        bone.scale = (1.0, 1.0, 1.0)
    for name, rotation in pose.rotation.items():
        armature.pose.bones[name].rotation_euler = Euler(rotation, "XYZ")
    for name, delta in pose.offset.items():
        rest: Matrix = armature.data.bones[name].matrix_local.to_3x3()
        armature.pose.bones[name].location = rest.inverted() @ Vector(delta)


def bake_clip(armature: bpy.types.Object, clip: Clip) -> bpy.types.Action:
    """Keyframe ``clip`` into a new Action (frame i of the clip at scene frame i)."""
    action = bpy.data.actions.new(clip.name)
    action.use_fake_user = True
    if armature.animation_data is None:
        armature.animation_data_create()
    armature.animation_data.action = action
    for frame in range(clip.frames):
        apply(armature, clip.pose(frame))
        for bone in armature.pose.bones:
            bone.keyframe_insert("rotation_euler", frame=frame, group=bone.name)
            bone.keyframe_insert("location", frame=frame, group=bone.name)
    action.use_frame_range = True
    action.frame_start = 0
    action.frame_end = max(clip.frames - 1, 1)
    action.use_cyclic = clip.looping
    return action


def use_action(armature: bpy.types.Object, action: bpy.types.Action) -> None:
    armature.animation_data.action = action
    if armature.animation_data.action_slot is None and len(action.slots) > 0:
        armature.animation_data.action_slot = action.slots[0]


def _wrap(angle: float) -> float:
    return (angle + math.pi) % (2.0 * math.pi) - math.pi


def side_fk(bones: Sequence[BoneSpec], pose: Pose) -> dict[str, tuple[Vector, Vector, float]]:
    """Side-view forward kinematics: posed (head, tail, rotation) of each bone in (x, z).

    Only the X rotations (the side-view swing, see the module docstring) are followed, so this
    is exact for a pose in the model's plane and close enough for one with some sideways sway.
    ``bones`` must list parents before children.
    """
    spec = {b.name: b for b in bones}
    out: dict[str, tuple[Vector, Vector, float]] = {}
    for b in bones:
        head = Vector((b.head[0], b.head[2]))
        tail = Vector((b.tail[0], b.tail[2]))
        own = pose.rotation.get(b.name, (0.0, 0.0, 0.0))[0]
        dx, _, dz = pose.offset.get(b.name, (0.0, 0.0, 0.0))
        if b.parent is None:
            parent_turn = 0.0
            posed_head = head + Vector((dx, dz))
        else:
            parent = spec[b.parent]
            p_head, _, parent_turn = out[b.parent]
            rel = head - Vector((parent.head[0], parent.head[2]))
            posed_head = p_head + Matrix.Rotation(parent_turn, 2) @ rel + Matrix.Rotation(parent_turn, 2) @ Vector((dx, dz))
        turn = parent_turn + own
        posed_tail = posed_head + Matrix.Rotation(turn, 2) @ (tail - head)
        out[b.name] = (posed_head, posed_tail, turn)
    return out


def _rest_frame(spec: BoneSpec) -> Matrix:
    """The bone's rest axes as columns, rolled as ``build_armature`` rolls them."""
    along = (Vector(spec.tail) - Vector(spec.head)).normalized()
    front = Vector((0.0, -1.0, 0.0)).cross(along).normalized()
    return Matrix((along.cross(front), along, front)).transposed()


def space_fk(bones: Sequence[BoneSpec], pose: Pose) -> dict[str, tuple[Vector, Matrix]]:
    """Forward kinematics in 3D: each bone's posed head, and how far it has turned from rest.

    ``bones`` must list parents before children.
    """
    spec = {b.name: b for b in bones}
    out: dict[str, tuple[Vector, Matrix]] = {}
    for b in bones:
        rest = _rest_frame(b)
        own = Euler(pose.rotation.get(b.name, (0.0, 0.0, 0.0)), "XYZ").to_matrix()
        head = Vector(b.head) + Vector(pose.offset.get(b.name, (0.0, 0.0, 0.0)))
        turn = rest @ own @ rest.transposed()
        if b.parent is not None:
            parent_head, parent_turn = out[b.parent]
            head = parent_head + parent_turn @ (head - Vector(spec[b.parent].head))
            turn = parent_turn @ turn
        out[b.name] = (head, turn)
    return out


def reach(pose: Pose, bones: Sequence[BoneSpec], upper: str, lower: str, target: Vector, bend: Vector, extra: float = 0.0) -> None:
    """Turn a two-bone limb so its end (``extra`` metres past ``lower``'s tail) comes to
    ``target``, its middle joint pushed towards ``bend``. Too far a target is reached for."""
    spec = {b.name: b for b in bones}
    upper_length = (Vector(spec[upper].tail) - Vector(spec[upper].head)).length
    lower_length = (Vector(spec[lower].tail) - Vector(spec[lower].head)).length + extra
    root = space_fk(bones, pose)[upper][0]
    delta = target - root
    along = delta.normalized()
    distance = max(min(delta.length, upper_length + lower_length - 1e-4), abs(upper_length - lower_length) + 1e-4)
    forward = (upper_length**2 + distance**2 - lower_length**2) / (2.0 * distance)
    side = (bend - along * bend.dot(along)).normalized()
    middle = root + along * forward + side * math.sqrt(max(0.0, upper_length**2 - forward**2))
    for name, direction in ((upper, middle - root), (lower, root + along * distance - middle)):
        parent_turn = space_fk(bones, pose)[spec[name].parent][1]
        local = (parent_turn @ _rest_frame(spec[name])).transposed() @ direction
        pose.rotation[name] = tuple(Vector((0.0, 1.0, 0.0)).rotation_difference(local).to_euler("XYZ"))


def settle(pose: Pose, bones: Sequence[BoneSpec], chain: Sequence[tuple[str, float, float]], floor: float = 0.0) -> None:
    """Swing each bone of ``chain`` (root first) just enough that its far end stays ``margin``
    above the floor: limbs, heads and tails come to rest on the ground instead of sinking in.

    Each entry is ``(bone, margin, reach)``: ``margin`` is the flesh below the bone line,
    ``reach`` how far the mesh carries on past the bone's tail (claws, a snout). A bone already
    clear of the floor is left alone, so a clip only changes from the frame a limb lands.
    """
    spec = {b.name: b for b in bones}
    for name, margin, reach in chain:
        head, tail, turn = side_fk(bones, pose)[name]
        length = (tail - head).length + reach
        rest = math.atan2(spec[name].tail[2] - spec[name].head[2], spec[name].tail[0] - spec[name].head[0])
        angle = rest + turn
        if length <= 0.0 or head.y + length * math.sin(angle) >= floor + margin:
            continue
        lift = max(-1.0, min(1.0, (floor + margin - head.y) / length))
        options = (math.asin(lift), math.pi - math.asin(lift))
        target = min(options, key=lambda a: abs(_wrap(a - angle)))
        pose.rot(name, x=_wrap(target - angle))


def lowest_point(objects: Sequence[bpy.types.Object]) -> float:
    """Lowest world Z of the evaluated (posed, deformed) meshes."""
    depsgraph = bpy.context.evaluated_depsgraph_get()
    low = math.inf
    for obj in objects:
        evaluated = obj.evaluated_get(depsgraph)
        data = evaluated.to_mesh()
        world = evaluated.matrix_world
        for vertex in data.vertices:
            low = min(low, (world @ vertex.co).z)
        evaluated.to_mesh_clear()
    return low
