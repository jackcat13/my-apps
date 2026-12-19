"""Static props (trees, ore nodes, farm plots): one sprite per variant, baked into one sheet.

A prop never turns or moves, so its sheet has a single direction and each variant is a one-frame
"clip" of a do-nothing rig: the clip's effect shows only that variant's objects. That keeps the
standard ``.atlas.ron`` manifest, so the game loads props exactly like units, picking a variant by
clip name.
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from pathlib import Path

import bpy

from . import render, rig, scene, sheet, toon
from .rig import BoneSpec, Clip, Pose

Variant = tuple[str, Callable[[], Sequence[bpy.types.Object]]]
"""A variant's clip name and the function that builds its objects in the current scene."""


def shade(name: str, stops: list[tuple[float, str]], rim: str | None = None, rim_threshold: float = 0.3) -> bpy.types.Material:
    """A toon material: ``stops`` on the moon key light, an optional rim colour on the silhouette."""
    t = toon.Toon(name)
    tone = t.ramp(t.key, stops)
    if rim is None:
        return t.finish(tone)
    return t.finish(t.mix(t.rim_edge(rim_threshold, 0.5), tone, t.colour(rim)))


def bake(name: str, output: str, variants: Sequence[Variant], spec: sheet.SheetSpec, app_dir: Path, cache: Path, save_blend: bool) -> None:
    sc = scene.reset()
    scene.moonlight(sc, contact_shadow=spec.shadow)
    if spec.shadow:
        ground = bpy.data.meshes.new("catcher")
        ground.from_pydata([(-12, -12, 0), (12, -12, 0), (12, 12, 0), (-12, 12, 0)], [], [(0, 1, 2, 3)])
        ground_obj = bpy.data.objects.new("ShadowCatcher", ground)
        ground_obj.data.materials.append(toon.shadow_catcher("catcher", "warm", render.MARK_LIT, render.MARK_SHADOW))
        ground_obj.visible_shadow = False
        sc.collection.objects.link(ground_obj)
    # The rig only carries the sheet's (empty) Actions; nothing is parented to it, so the
    # single-direction yaw it is given turns nothing.
    armature = rig.build_armature(f"{name}_rig", [BoneSpec("root", (0.0, 0.0, 0.0), (0.0, 0.0, 0.3))])
    built = {clip_name: list(make()) for clip_name, make in variants}
    everything = [obj for objects in built.values() for obj in objects]

    def showing(clip_name: str) -> Callable[[int], None]:
        def effect(frame: int) -> None:
            for obj in everything:
                obj.hide_render = frame < 0 or obj not in built[clip_name]

        return effect

    for obj in everything:
        obj.hide_render = True
    clips = [Clip(clip_name, 1, 1.0, False, lambda _i: Pose(), effects=showing(clip_name)) for clip_name in built]
    actions = {clip.name: rig.bake_clip(armature, clip) for clip in clips}
    if save_blend:
        cache.mkdir(parents=True, exist_ok=True)
        bpy.ops.wm.save_as_mainfile(filepath=str(cache / f"{name}.blend"), check_existing=False)
    atlas, manifest = sheet.bake(sc, armature, armature, clips, actions, spec)
    sheet.write(atlas, manifest, app_dir / output, name)
    sheet.preview(atlas, manifest, cache / "preview" / f"{name}.png")
