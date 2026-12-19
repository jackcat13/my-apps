"""Palette-exact toon materials built from the light channels ``scene.py`` sets up.

A material samples a white diffuse BSDF through "Shader to RGB" and splits the result: red is the
warm fire light, green the rim light and blue the moon key light, each with its cast shadows.
The material then *chooses* a palette colour from those numbers (constant colour ramps and hard
steps, never blends) and emits it at strength 1. With the ``Standard`` view transform an emitted
``palette.linear(c)`` comes out of the renderer as exactly ``c``: shading is decided per pixel by
the art direction encoded here, not by the renderer's light falloff.

Build a material with ``Toon``; every method returns a node socket to wire into the next one::

    t = Toon("stone")
    tone = t.ramp(t.key, [(0.0, "purple0"), (0.1, "purple1"), (0.45, "purple2"), (0.75, "purple3")])
    t.finish(t.mix(t.rim_edge(0.3), tone, t.colour("purple5")))
"""

from __future__ import annotations

import math

import bpy

from . import palette, scene

Socket = bpy.types.NodeSocket



class Toon:
    """A node-graph builder for one material."""

    def __init__(self, name: str) -> None:
        self.material = bpy.data.materials.new(name)
        self.material.use_nodes = True
        self.tree = self.material.node_tree
        self.tree.nodes.clear()
        self._channels: tuple[Socket, Socket, Socket] | None = None
        self._x = 0

    # -- plumbing -------------------------------------------------------------------------------

    def node(self, kind: str, **props: object) -> bpy.types.Node:
        node = self.tree.nodes.new(kind)
        node.location = (self._x, 0)
        self._x += 200
        for key, value in props.items():
            setattr(node, key, value)
        return node

    def link(self, src: Socket | float, dst: Socket) -> None:
        if isinstance(src, (int, float)):
            dst.default_value = float(src)
        else:
            self.tree.links.new(src, dst)

    def _light(self) -> tuple[Socket, Socket, Socket]:
        if self._channels is None:
            diffuse = self.node("ShaderNodeBsdfDiffuse")
            diffuse.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0)
            diffuse.inputs["Roughness"].default_value = 0.0
            to_rgb = self.node("ShaderNodeShaderToRGB")
            self.link(diffuse.outputs["BSDF"], to_rgb.inputs["Shader"])
            split = self.node("ShaderNodeSeparateColor")
            self.link(to_rgb.outputs["Color"], split.inputs["Color"])
            self._channels = (split.outputs[0], split.outputs[1], split.outputs[2])
        return self._channels

    # -- light channels -------------------------------------------------------------------------

    @property
    def warm(self) -> Socket:
        """Warm fire light irradiance (red lights), with shadows."""
        return self._light()[0]

    @property
    def rim(self) -> Socket:
        """Rim light irradiance (green lights), with shadows."""
        return self._light()[1]

    @property
    def key(self) -> Socket:
        """Moon key light irradiance (blue lights): cos(angle to the moon), 0 in shadow."""
        return self._light()[2]

    # -- values ---------------------------------------------------------------------------------

    def math(self, op: str, a: Socket | float, b: Socket | float = 0.0, clamp: bool = False) -> Socket:
        node = self.node("ShaderNodeMath", operation=op, use_clamp=clamp)
        self.link(a, node.inputs[0])
        self.link(b, node.inputs[1])
        return node.outputs[0]

    def step(self, value: Socket, threshold: float) -> Socket:
        """1 where ``value > threshold``, else 0."""
        return self.math("GREATER_THAN", value, threshold)

    def both(self, a: Socket, b: Socket) -> Socket:
        """Logical and of two 0/1 masks."""
        return self.math("MULTIPLY", a, b)

    def either(self, a: Socket, b: Socket) -> Socket:
        """Logical or of two 0/1 masks."""
        return self.math("MAXIMUM", a, b)

    def invert(self, mask: Socket) -> Socket:
        return self.math("SUBTRACT", 1.0, mask)

    def select(self, mask: Socket | float, base: Socket | float, over: Socket | float) -> Socket:
        """The number ``over`` where ``mask`` is 1, ``base`` where it is 0."""
        node = self.node("ShaderNodeMix", data_type="FLOAT", clamp_factor=True)
        self.link(mask, node.inputs[0])
        self.link(base, node.inputs[2])
        self.link(over, node.inputs[3])
        return node.outputs[0]

    def thin(self, value: Socket, centre: float, half_width: float) -> Socket:
        """1 where ``value`` lies within ``half_width`` of ``centre``: a line along a contour."""
        return self.math("LESS_THAN", self.math("ABSOLUTE", self.math("SUBTRACT", value, centre)), half_width)

    def bands(self, value: Socket, thresholds: tuple[float, ...]) -> Socket:
        """How many of ``thresholds`` ``value`` exceeds: 0 .. len(thresholds)."""
        total: Socket | float = 0.0
        for threshold in thresholds:
            total = self.math("ADD", total, self.step(value, threshold))
        return total

    def warm_band(self, scale: float = 1.0) -> Socket:
        """Firelight band 0 (unlit) .. 4 (at the flame), from ``scene.WARM_STEPS``.

        ``scale`` > 1 needs more light for each band: walls right beside a torch use it so the
        brightest bands stay a small halo instead of washing the whole facade orange."""
        return self.bands(self.warm, tuple(step * scale for step in scene.WARM_STEPS))

    def level_ramp(self, level: Socket, names: list[str]) -> Socket:
        """Colour ``names[level]`` for an integer ``level`` socket (0-based)."""
        return self.ramp(self.math("ADD", self.math("MULTIPLY", level, 0.1), 0.05), [(i * 0.1, n) for i, n in enumerate(names)])

    def facing(self, blend: float = 0.5) -> Socket:
        """0 where the surface faces the camera, towards 1 at the silhouette."""
        node = self.node("ShaderNodeLayerWeight")
        node.inputs["Blend"].default_value = blend
        return node.outputs["Facing"]

    def rim_edge(self, threshold: float = 0.3, facing: float = 0.55) -> Socket:
        """Mask of the thin silhouette band the rim light hits."""
        return self.both(self.step(self.rim, threshold), self.step(self.facing(), facing))

    def normal_z(self) -> Socket:
        """World-space normal Z: 1 on flat ground, 0 on walls."""
        geometry = self.node("ShaderNodeNewGeometry")
        split = self.node("ShaderNodeSeparateXYZ")
        self.link(geometry.outputs["Normal"], split.inputs[0])
        return split.outputs["Z"]

    def coords(self, kind: str = "Object") -> Socket:
        """Texture coordinates: ``Object`` (metres, follows deformation) or ``Generated``."""
        if kind == "World":
            return self.node("ShaderNodeNewGeometry").outputs["Position"]
        return self.node("ShaderNodeTexCoord").outputs[kind]

    def scale(self, vector: Socket, factors: tuple[float, float, float]) -> Socket:
        node = self.node("ShaderNodeVectorMath", operation="MULTIPLY")
        self.link(vector, node.inputs[0])
        node.inputs[1].default_value = factors
        return node.outputs[0]

    def offset(self, vector: Socket, delta: tuple[float, float, float] | Socket) -> Socket:
        node = self.node("ShaderNodeVectorMath", operation="ADD")
        self.link(vector, node.inputs[0])
        if isinstance(delta, tuple):
            node.inputs[1].default_value = delta
        else:
            self.link(delta, node.inputs[1])
        return node.outputs[0]

    def split(self, vector: Socket) -> tuple[Socket, Socket, Socket]:
        node = self.node("ShaderNodeSeparateXYZ")
        self.link(vector, node.inputs[0])
        return node.outputs["X"], node.outputs["Y"], node.outputs["Z"]

    def combine(self, x: Socket | float, y: Socket | float, z: Socket | float = 0.0) -> Socket:
        node = self.node("ShaderNodeCombineXYZ")
        for socket, value in zip(node.inputs, (x, y, z), strict=True):
            self.link(value, socket)
        return node.outputs[0]

    def dot(self, vector: Socket, constant: tuple[float, float, float]) -> Socket:
        node = self.node("ShaderNodeVectorMath", operation="DOT_PRODUCT")
        self.link(vector, node.inputs[0])
        node.inputs[1].default_value = constant
        return node.outputs["Value"]

    def normal(self) -> Socket:
        """World-space shading normal."""
        return self.node("ShaderNodeNewGeometry").outputs["Normal"]

    def noise(
        self,
        vector: Socket,
        scale: float,
        detail: float = 2.0,
        roughness: float = 0.5,
        distortion: float = 0.0,
        w: Socket | float | None = None,
    ) -> Socket:
        """Perlin noise factor, roughly 0.2..0.8 around a 0.5 mean."""
        node = self.node("ShaderNodeTexNoise", noise_dimensions="4D" if w is not None else "3D")
        self.link(vector, node.inputs["Vector"])
        if w is not None:
            self.link(w, node.inputs["W"])
        node.inputs["Scale"].default_value = scale
        node.inputs["Detail"].default_value = detail
        node.inputs["Roughness"].default_value = roughness
        node.inputs["Distortion"].default_value = distortion
        return node.outputs["Factor"]

    def warp(self, vector: Socket, scale: float, amount: float, w: Socket | float | None = None) -> Socket:
        """``vector`` pushed around by smooth noise, up to about ``amount`` units: straight
        Voronoi edges become wandering cracks."""
        node = self.node("ShaderNodeTexNoise", noise_dimensions="4D" if w is not None else "3D")
        self.link(vector, node.inputs["Vector"])
        if w is not None:
            self.link(w, node.inputs["W"])
        node.inputs["Scale"].default_value = scale
        node.inputs["Detail"].default_value = 2.0
        centred = self.node("ShaderNodeVectorMath", operation="SUBTRACT")
        self.link(node.outputs["Color"], centred.inputs[0])
        centred.inputs[1].default_value = (0.5, 0.5, 0.5)
        return self.offset(vector, self.scale(centred.outputs[0], (2.0 * amount,) * 3))

    def voronoi(
        self,
        vector: Socket,
        scale: float,
        feature: str = "F1",
        randomness: float = 1.0,
        w: Socket | float | None = None,
    ) -> bpy.types.Node:
        """A Voronoi texture node (read ``outputs["Distance"]``, ``["Color"]`` ...)."""
        node = self.node(
            "ShaderNodeTexVoronoi",
            voronoi_dimensions="4D" if w is not None else "3D",
            feature=feature,
        )
        self.link(vector, node.inputs["Vector"])
        if w is not None:
            self.link(w, node.inputs["W"])
        node.inputs["Scale"].default_value = scale
        node.inputs["Randomness"].default_value = randomness
        return node

    def brick(
        self,
        vector: Socket,
        brick_width: float,
        row_height: float,
        mortar: float,
        offset: float = 0.5,
    ) -> Socket:
        """1 on mortar lines, 0 on bricks (vector in metres)."""
        node = self.node("ShaderNodeTexBrick", offset=offset, offset_frequency=2)
        self.link(vector, node.inputs["Vector"])
        node.inputs["Scale"].default_value = 1.0
        node.inputs["Brick Width"].default_value = brick_width
        node.inputs["Row Height"].default_value = row_height
        node.inputs["Mortar Size"].default_value = mortar
        node.inputs["Mortar Smooth"].default_value = 0.0
        node.inputs["Color1"].default_value = (0.0, 0.0, 0.0, 1.0)
        node.inputs["Color2"].default_value = (0.0, 0.0, 0.0, 1.0)
        node.inputs["Mortar"].default_value = (1.0, 1.0, 1.0, 1.0)
        return node.outputs["Factor"]

    def blocks(
        self,
        vector: Socket,
        block_width: float,
        row_height: float,
        mortar: float,
        offset: float = 0.5,
    ) -> tuple[Socket, Socket]:
        """Masonry, planks or shingles: ``(joint mask, per-block random 0..1)``.

        Rows run along the vector's X and stack along its Y, sizes in the vector's units (metres
        for ``coords("UV")`` on a ``mesh.Solid``). The random value lets each block take its
        own shade; it is 0 on the joints.
        """
        node = self.node("ShaderNodeTexBrick", offset=offset, offset_frequency=2)
        self.link(vector, node.inputs["Vector"])
        node.inputs["Scale"].default_value = 1.0
        node.inputs["Brick Width"].default_value = block_width
        node.inputs["Row Height"].default_value = row_height
        node.inputs["Mortar Size"].default_value = mortar
        node.inputs["Mortar Smooth"].default_value = 0.0
        node.inputs["Bias"].default_value = 0.0
        node.inputs["Color1"].default_value = (0.0, 0.0, 0.0, 1.0)
        node.inputs["Color2"].default_value = (1.0, 1.0, 1.0, 1.0)
        node.inputs["Mortar"].default_value = (0.0, 0.0, 0.0, 1.0)
        tint = self.math("ADD", node.outputs["Color"], 0.0)  # colour -> number (grey: exact)
        return node.outputs["Factor"], tint

    def periodic(self, position: Socket, period_a: tuple[float, float], period_b: tuple[float, float], radius: float) -> tuple[Socket, Socket]:
        """Map ground XY onto a 4D torus so textures repeat exactly on the lattice (a, b).

        Returns ``(vector, w)`` for 4D noise/voronoi. One lattice cell wraps once around each
        circle; ``radius`` sets how many texture units a cell spans (circumference / 2pi).
        """
        (ax, ay), (bx, by) = period_a, period_b
        det = ax * by - ay * bx
        split = self.node("ShaderNodeSeparateXYZ")
        self.link(position, split.inputs[0])
        x, y = split.outputs["X"], split.outputs["Y"]
        # Lattice coordinates (s, t) solve s*a + t*b = (x, y).
        s = self.math("ADD", self.math("MULTIPLY", x, by / det), self.math("MULTIPLY", y, -bx / det))
        t = self.math("ADD", self.math("MULTIPLY", x, -ay / det), self.math("MULTIPLY", y, ax / det))
        u = self.math("MULTIPLY", s, 2.0 * math.pi)
        v = self.math("MULTIPLY", t, 2.0 * math.pi)
        combine = self.node("ShaderNodeCombineXYZ")
        self.link(self.math("MULTIPLY", self.math("COSINE", u), radius), combine.inputs[0])
        self.link(self.math("MULTIPLY", self.math("SINE", u), radius), combine.inputs[1])
        self.link(self.math("MULTIPLY", self.math("COSINE", v), radius), combine.inputs[2])
        w = self.math("MULTIPLY", self.math("SINE", v), radius)
        return combine.outputs[0], w

    # -- colours --------------------------------------------------------------------------------

    def colour(self, name: str) -> Socket:
        node = self.node("ShaderNodeRGB")
        node.outputs[0].default_value = palette.linear(name)
        return node.outputs[0]

    def ramp(self, value: Socket, stops: list[tuple[float, str]]) -> Socket:
        """Constant colour ramp: the colour of the highest stop at or below ``value``."""
        node = self.node("ShaderNodeValToRGB")
        ramp = node.color_ramp
        ramp.interpolation = "CONSTANT"
        ramp.color_mode = "RGB"
        while len(ramp.elements) < len(stops):
            ramp.elements.new(1.0)
        for element, (position, name) in zip(ramp.elements, sorted(stops), strict=True):
            element.position = position
            element.color = palette.linear(name)
        self.link(value, node.inputs[0])
        return node.outputs["Color"]

    def mix(self, mask: Socket | float, base: Socket, over: Socket) -> Socket:
        """``over`` where ``mask`` is 1, ``base`` where it is 0."""
        node = self.node("ShaderNodeMix", data_type="RGBA", blend_type="MIX", clamp_factor=True)
        self.link(mask, node.inputs[0])
        self.link(base, node.inputs[6])
        self.link(over, node.inputs[7])
        return node.outputs[2]

    def pick(self, mask: Socket | float, base: Socket | str, over: Socket | str) -> Socket:
        """``mix`` that also accepts palette names."""
        base_socket = self.colour(base) if isinstance(base, str) else base
        over_socket = self.colour(over) if isinstance(over, str) else over
        return self.mix(mask, base_socket, over_socket)

    def finish(self, colour: Socket) -> bpy.types.Material:
        """Emit ``colour`` unlit at strength 1 and return the material."""
        emission = self.node("ShaderNodeEmission")
        emission.inputs["Strength"].default_value = 1.0
        self.link(colour, emission.inputs["Color"])
        out = self.node("ShaderNodeOutputMaterial")
        self.link(emission.outputs["Emission"], out.inputs["Surface"])
        return self.material


def flat(name: str, colour: str) -> bpy.types.Material:
    """A single unlit palette colour (glowing eyes, windows, flames)."""
    toon = Toon(name)
    return toon.finish(toon.colour(colour))


def marker(name: str, rgb: tuple[float, float, float]) -> bpy.types.Material:
    """An unlit non-palette colour used as a mask in a render pass."""
    toon = Toon(name)
    node = toon.node("ShaderNodeRGB")
    node.outputs[0].default_value = (*rgb, 1.0)
    return toon.finish(node.outputs[0])


def shadow_catcher(name: str, channel: str, lit: tuple[float, float, float], dark: tuple[float, float, float]) -> bpy.types.Material:
    """Ground that shows ``lit`` where light ``channel`` (warm/rim/key) reaches it, else ``dark``."""
    toon = Toon(name)
    value = getattr(toon, channel)
    lit_node = toon.node("ShaderNodeRGB")
    lit_node.outputs[0].default_value = (*lit, 1.0)
    dark_node = toon.node("ShaderNodeRGB")
    dark_node.outputs[0].default_value = (*dark, 1.0)
    return toon.finish(toon.mix(toon.step(value, 0.5), dark_node.outputs[0], lit_node.outputs[0]))
