"""Procedural mesh building: swept tubes for organic shapes, plus skin weights for rigging.

A ``Body`` accumulates parts (tubes, ellipsoids, raw geometry) into one mesh. Each vertex carries
bone weights, so the finished object deforms with an armature without any hand painting: a tube
that follows a bone chain blends between neighbouring bones around each joint.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Sequence

import bpy
from mathutils import Matrix, Quaternion, Vector

Weights = dict[str, float]
Radius = float | tuple[float, float]


def catmull_rom(points: Sequence[Vector], samples: int) -> list[tuple[Vector, float]]:
    """Points along a centripetal-ish Catmull-Rom spline, each with its parameter (0..n-1)."""
    pts = [Vector(p) for p in points]
    if len(pts) == 2:
        return [(pts[0].lerp(pts[1], i / samples), i / samples) for i in range(samples + 1)]
    ext = [2 * pts[0] - pts[1], *pts, 2 * pts[-1] - pts[-2]]
    out: list[tuple[Vector, float]] = []
    for seg in range(len(pts) - 1):
        p0, p1, p2, p3 = ext[seg], ext[seg + 1], ext[seg + 2], ext[seg + 3]
        steps = samples if seg < len(pts) - 2 else samples + 1
        for i in range(steps):
            t = i / samples
            t2, t3 = t * t, t * t * t
            p = 0.5 * (
                2 * p1
                + (-p0 + p2) * t
                + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t2
                + (-p0 + 3 * p1 - 3 * p2 + p3) * t3
            )
            out.append((p, seg + t))
    return out


def _lerp_radius(radii: Sequence[Radius], u: float) -> tuple[float, float]:
    i = min(int(u), len(radii) - 2)
    f = u - i
    a, b = radii[i], radii[i + 1]
    a2 = (a, a) if isinstance(a, (int, float)) else a
    b2 = (b, b) if isinstance(b, (int, float)) else b
    s = f * f * (3 - 2 * f)  # smooth between control radii
    return (a2[0] + (b2[0] - a2[0]) * s, a2[1] + (b2[1] - a2[1]) * s)


def chain_weights(bones: Sequence[str], blend: float = 0.3) -> Callable[[float], Weights]:
    """Weights for a tube whose segment ``i`` (control point i to i+1) follows ``bones[i]``.

    Around each joint the weight fades between the two bones over ``blend`` of a segment.
    """

    def weights(u: float) -> Weights:
        i = min(int(u), len(bones) - 1)
        f = u - i
        out: Weights = {bones[i]: 1.0}
        if f < blend and i > 0 and bones[i - 1] != bones[i]:
            w = 0.5 + 0.5 * f / blend
            out = {bones[i]: w, bones[i - 1]: 1.0 - w}
        elif f > 1.0 - blend and i + 1 < len(bones) and bones[i + 1] != bones[i]:
            w = 0.5 + 0.5 * (1.0 - f) / blend
            out = {bones[i]: w, bones[i + 1]: 1.0 - w}
        return out

    return weights


def rigid(bone: str) -> Callable[[float], Weights]:
    return lambda _u: {bone: 1.0}


class Body:
    """Accumulates parts into a single mesh with per-face materials and per-vertex bone weights."""

    def __init__(self) -> None:
        self.verts: list[Vector] = []
        self.weights: list[Weights] = []
        self.faces: list[tuple[int, ...]] = []
        self.face_material: list[int] = []
        self.face_smooth: list[bool] = []

    def _add_vert(self, co: Vector, weights: Weights) -> int:
        self.verts.append(Vector(co))
        self.weights.append(dict(weights))
        return len(self.verts) - 1

    def _add_face(self, face: Sequence[int], material: int, smooth: bool) -> None:
        self.faces.append(tuple(face))
        self.face_material.append(material)
        self.face_smooth.append(smooth)

    def tube(
        self,
        path: Sequence[Sequence[float]],
        radii: Sequence[Radius],
        *,
        material: int = 0,
        weights: Callable[[float], Weights],
        segments: int = 10,
        samples: int = 4,
        up: Sequence[float] = (0.0, 0.0, 1.0),
        caps: tuple[str, str] = ("round", "round"),
        smooth: bool = True,
        twist: float = 0.0,
    ) -> None:
        """Sweep an elliptical section along a smooth path.

        ``radii`` (one per control point) are ``r`` or ``(r_side, r_up)``, where "up" is the
        frame axis that starts closest to ``up``. Caps are ``round``, ``flat`` or ``point``.
        """
        samples_ = catmull_rom([Vector(p) for p in path], samples)
        centres = [p for p, _ in samples_]
        params = [u for _, u in samples_]
        tangents = []
        for i in range(len(centres)):
            a = centres[max(i - 1, 0)]
            b = centres[min(i + 1, len(centres) - 1)]
            tangents.append((b - a).normalized())
        normal = Vector(up) - Vector(up).dot(tangents[0]) * tangents[0]
        if normal.length < 1e-6:
            normal = tangents[0].orthogonal()
        normal.normalize()
        frames = []
        for i, tangent in enumerate(tangents):
            if i > 0:
                normal = tangents[i - 1].rotation_difference(tangent) @ normal
                normal = (normal - normal.dot(tangent) * tangent).normalized()
            spin = Quaternion(tangent, twist * params[i])
            n = spin @ normal
            frames.append((tangent, n, tangent.cross(n)))
        rings: list[list[int]] = []
        for i, centre in enumerate(centres):
            _, n, b = frames[i]
            r_side, r_up = _lerp_radius(radii, params[i])
            w = weights(params[i])
            ring = []
            for j in range(segments):
                phi = 2.0 * math.pi * j / segments
                co = centre + n * (r_up * math.cos(phi)) + b * (r_side * math.sin(phi))
                ring.append(self._add_vert(co, w))
            rings.append(ring)
        for a, b in zip(rings, rings[1:], strict=False):
            for j in range(segments):
                k = (j + 1) % segments
                self._add_face((a[j], a[k], b[k], b[j]), material, smooth)
        self._cap(rings[0], centres[0], -tangents[0], radii[0], weights(params[0]), caps[0], material, smooth, frames[0])
        self._cap(rings[-1], centres[-1], tangents[-1], radii[-1], weights(params[-1]), caps[1], material, smooth, frames[-1], end=True)

    def _cap(self, ring, centre, outward, radius, weights, mode, material, smooth, frame, end=False):
        r = radius if isinstance(radius, (int, float)) else max(radius)
        segments = len(ring)
        if mode == "flat":
            tip = self._add_vert(centre, weights)
            for j in range(segments):
                k = (j + 1) % segments
                face = (ring[j], ring[k], tip) if end else (ring[k], ring[j], tip)
                self._add_face(face, material, smooth)
            return
        if mode == "point":
            tip = self._add_vert(centre + outward * r * 0.25, weights)
            for j in range(segments):
                k = (j + 1) % segments
                face = (ring[j], ring[k], tip) if end else (ring[k], ring[j], tip)
                self._add_face(face, material, smooth)
            return
        # round: two shrinking rings, then a tip, approximating a hemisphere
        _, n, b = frame
        prev = ring
        for angle in (math.radians(40), math.radians(70)):
            scale = math.cos(angle)
            lift = math.sin(angle)
            new = []
            for j in range(segments):
                base = self.verts[ring[j]] - centre
                new.append(self._add_vert(centre + base * scale + outward * r * lift, weights))
            for j in range(segments):
                k = (j + 1) % segments
                face = (prev[j], prev[k], new[k], new[j]) if end else (prev[k], prev[j], new[j], new[k])
                self._add_face(face, material, smooth)
            prev = new
        tip = self._add_vert(centre + outward * r, weights)
        for j in range(segments):
            k = (j + 1) % segments
            face = (prev[j], prev[k], tip) if end else (prev[k], prev[j], tip)
            self._add_face(face, material, smooth)

    def ellipsoid(
        self,
        centre: Sequence[float],
        radii: Sequence[float],
        *,
        material: int = 0,
        weights: Weights,
        segments: int = 10,
        rings: int = 6,
        rotation: Matrix | None = None,
        smooth: bool = True,
    ) -> None:
        rot = rotation or Matrix.Identity(3)
        c = Vector(centre)
        top = self._add_vert(c + rot @ Vector((0, 0, radii[2])), weights)
        bottom = self._add_vert(c + rot @ Vector((0, 0, -radii[2])), weights)
        grid = []
        for i in range(1, rings):
            theta = math.pi * i / rings
            row = []
            for j in range(segments):
                phi = 2 * math.pi * j / segments
                local = Vector((
                    radii[0] * math.sin(theta) * math.cos(phi),
                    radii[1] * math.sin(theta) * math.sin(phi),
                    radii[2] * math.cos(theta),
                ))
                row.append(self._add_vert(c + rot @ local, weights))
            grid.append(row)
        for j in range(segments):
            k = (j + 1) % segments
            self._add_face((top, grid[0][j], grid[0][k]), material, smooth)
            self._add_face((bottom, grid[-1][k], grid[-1][j]), material, smooth)
        for a, b in zip(grid, grid[1:], strict=False):
            for j in range(segments):
                k = (j + 1) % segments
                self._add_face((a[j], b[j], b[k], a[k]), material, smooth)

    def build(self, name: str, materials: Sequence[bpy.types.Material]) -> bpy.types.Object:
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata([tuple(v) for v in self.verts], [], self.faces)
        mesh.validate(clean_customdata=False)
        for material in materials:
            mesh.materials.append(material)
        for poly, mat, smooth in zip(mesh.polygons, self.face_material, self.face_smooth, strict=True):
            poly.material_index = mat
            poly.use_smooth = smooth
        obj = bpy.data.objects.new(name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        groups: dict[str, bpy.types.VertexGroup] = {}
        for index, weights in enumerate(self.weights):
            for bone, weight in weights.items():
                if weight <= 0.0:
                    continue
                group = groups.get(bone)
                if group is None:
                    group = groups[bone] = obj.vertex_groups.new(name=bone)
                group.add([index], weight, "REPLACE")
        return obj


def bind(obj: bpy.types.Object, armature: bpy.types.Object) -> None:
    """Deform ``obj`` with ``armature`` through its vertex groups and parent it to the rig."""
    modifier = obj.modifiers.new("Armature", "ARMATURE")
    modifier.object = armature
    modifier.use_vertex_groups = True
    modifier.use_bone_envelopes = False
    obj.parent = armature


def _newell(points: Sequence[Vector]) -> Vector:
    """Polygon normal by Newell's method (robust for any planar polygon, convex or not)."""
    n = Vector((0.0, 0.0, 0.0))
    for a, b in zip(points, [*points[1:], points[0]], strict=True):
        n.x += (a.y - b.y) * (a.z + b.z)
        n.y += (a.z - b.z) * (a.x + b.x)
        n.z += (a.x - b.x) * (a.y + b.y)
    return n.normalized()


def face_axes(normal: Vector) -> tuple[Vector, Vector]:
    """UV axes for a face: ``u`` runs horizontally along it, ``v`` up its slope (or +Y on a flat face)."""
    if abs(normal.z) > 0.999:
        return Vector((1.0, 0.0, 0.0)), Vector((0.0, 1.0, 0.0))
    u = Vector((-normal.y, normal.x, 0.0)).normalized()
    return u, normal.cross(u)


class Solid:
    """Hard-surface geometry for buildings and props: flat-shaded polygons with per-face materials
    and UVs in metres (``u`` along the face, ``v`` up it, see ``face_axes``), so a brick or plank
    texture keeps the same real size on every wall, roof plane and step."""

    def __init__(self) -> None:
        self.verts: list[Vector] = []
        self.faces: list[tuple[int, ...]] = []
        self.face_material: list[int] = []
        self.loop_uvs: list[tuple[float, float]] = []

    def poly(self, points: Sequence[Sequence[float]], material: int, outward: Sequence[float] | None = None) -> None:
        """Add one planar polygon; with ``outward`` its winding is fixed so the normal points that way."""
        pts = [Vector(p) for p in points]
        normal = _newell(pts)
        if outward is not None and normal.dot(Vector(outward)) < 0.0:
            pts.reverse()
            normal = -normal
        u, v = face_axes(normal)
        start = len(self.verts)
        self.verts.extend(pts)
        self.faces.append(tuple(range(start, start + len(pts))))
        self.face_material.append(material)
        self.loop_uvs.extend((p.dot(u), p.dot(v)) for p in pts)

    def quad_x(self, x: float, y0: float, y1: float, z0: float, z1: float, material: int, sign: float) -> None:
        """A wall rectangle in the plane x = const, facing ``sign`` * X."""
        self.poly([(x, y0, z0), (x, y1, z0), (x, y1, z1), (x, y0, z1)], material, (sign, 0.0, 0.0))

    def quad_y(self, y: float, x0: float, x1: float, z0: float, z1: float, material: int, sign: float) -> None:
        """A wall rectangle in the plane y = const, facing ``sign`` * Y."""
        self.poly([(x0, y, z0), (x1, y, z0), (x1, y, z1), (x0, y, z1)], material, (0.0, sign, 0.0))

    def quad_z(self, z: float, x0: float, x1: float, y0: float, y1: float, material: int, sign: float = 1.0) -> None:
        """A flat rectangle at height z, facing ``sign`` * Z."""
        self.poly([(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)], material, (0.0, 0.0, sign))

    def box(
        self,
        lo: Sequence[float],
        hi: Sequence[float],
        material: int,
        skip: str = "b",
    ) -> None:
        """An axis-aligned box. ``skip`` lists faces to leave out: x/X (min/max x), y/Y, b(ottom)/t(op)."""
        (x0, y0, z0), (x1, y1, z1) = lo, hi
        if "x" not in skip:
            self.quad_x(x0, y0, y1, z0, z1, material, -1.0)
        if "X" not in skip:
            self.quad_x(x1, y0, y1, z0, z1, material, 1.0)
        if "y" not in skip:
            self.quad_y(y0, x0, x1, z0, z1, material, -1.0)
        if "Y" not in skip:
            self.quad_y(y1, x0, x1, z0, z1, material, 1.0)
        if "b" not in skip:
            self.quad_z(z0, x0, x1, y0, y1, material, -1.0)
        if "t" not in skip:
            self.quad_z(z1, x0, x1, y0, y1, material, 1.0)

    def frustum(self, z0: float, z1: float, half0: float, half1: float, material: int, top: bool = True) -> None:
        """A square frustum centred on the Z axis: battered plinths, pyramid roofs (``half1`` = 0)."""
        corners = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
        bottom = [Vector((sx * half0, sy * half0, z0)) for sx, sy in corners]
        upper = [Vector((sx * half1, sy * half1, z1)) for sx, sy in corners]
        for i in range(4):
            j = (i + 1) % 4
            mid = (bottom[i] + bottom[j]) / 2.0
            outward = (mid.x, mid.y, 0.0)
            if half1 <= 1e-6:
                self.poly([bottom[i], bottom[j], upper[i]], material, outward)
            else:
                self.poly([bottom[i], bottom[j], upper[j], upper[i]], material, outward)
        if top and half1 > 1e-6:
            self.poly(upper, material, (0.0, 0.0, 1.0))

    def build(self, name: str, materials: Sequence[bpy.types.Material]) -> bpy.types.Object:
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata([tuple(v) for v in self.verts], [], self.faces)
        mesh.validate(clean_customdata=False)
        for material in materials:
            mesh.materials.append(material)
        for poly, mat in zip(mesh.polygons, self.face_material, strict=True):
            poly.material_index = mat
            poly.use_smooth = False
        uv = mesh.uv_layers.new(name="UVMap")
        uv.data.foreach_set("uv", [c for pair in self.loop_uvs for c in pair])
        obj = bpy.data.objects.new(name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        return obj
