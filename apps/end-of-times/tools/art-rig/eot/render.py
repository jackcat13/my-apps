"""Turning EEVEE renders into game-ready pixel art.

Every frame is rendered ``SUPERSAMPLE`` times larger than the sprite with one sample and no
filtering, so each render pixel is exactly one palette colour (materials emit palette colours,
see ``toon.py``) or a marker colour. ``downsample`` then picks one palette colour per sprite
pixel by weighted vote, which keeps 1 px features (eyes, rims) without ever inventing an
in-between colour. ``outline`` adds the 1 px outline, and ``to_rgba`` turns the shadow
catcher's marker pixels into the translucent contact shadow.
"""

from __future__ import annotations

import struct
import tempfile
import zlib
from dataclasses import dataclass
from pathlib import Path

import bpy
import numpy as np

from . import palette

SUPERSAMPLE = 4

# Marker colours for ground-catcher passes. Not in the palette, so they never collide.
MARK_LIT = (0.0, 1.0, 1.0)
MARK_SHADOW = (1.0, 0.0, 1.0)

TRANSPARENT = -1
LIT_GROUND = -2
SHADOW = -3

_TMP = Path(tempfile.mkdtemp(prefix="eot-render-"))


def render(scene: bpy.types.Scene) -> np.ndarray:
    """Render the scene's camera; return (H, W, 4) float32 RGBA, top row first."""
    path = _TMP / "frame.png"
    scene.render.filepath = str(path)
    bpy.ops.render.render(write_still=True)
    image = bpy.data.images.load(str(path), check_existing=False)
    try:
        w, h = image.size
        buffer = np.empty(w * h * 4, dtype=np.float32)
        image.pixels.foreach_get(buffer)
    finally:
        bpy.data.images.remove(image)
    return buffer.reshape(h, w, 4)[::-1].copy()


def classify(rgba: np.ndarray, markers: bool = True) -> np.ndarray:
    """Map each render pixel to a palette index, or TRANSPARENT / LIT_GROUND / SHADOW."""
    rgb = rgba[..., :3]
    alpha = rgba[..., 3]
    candidates = palette.as_array()
    extra = [MARK_LIT, MARK_SHADOW] if markers else []
    table = np.concatenate([candidates, np.array(extra, dtype=np.float32).reshape(-1, 3)])
    every = rgb.reshape(-1, 3)
    # Toon renders are long runs of one flat colour: match each run once, not each pixel.
    starts = np.flatnonzero(np.r_[True, np.any(every[1:] != every[:-1], axis=1)])
    flat = every[starts]
    best = np.zeros(flat.shape[0], dtype=np.int32)
    best_d = np.full(flat.shape[0], np.inf, dtype=np.float32)
    for i, colour in enumerate(table):
        d = np.sum((flat - colour) ** 2, axis=1)
        closer = d < best_d
        best[closer] = i
        best_d[closer] = d[closer]
    out = np.repeat(best, np.diff(np.r_[starts, len(every)])).reshape(alpha.shape)
    n = len(candidates)
    if markers:
        out = np.where(out == n, LIT_GROUND, out)
        out = np.where(out == n + 1, SHADOW, out)
    out = np.where(alpha < 0.5, TRANSPARENT, out)
    worst = float(np.sqrt(best_d.max())) if best_d.size else 0.0
    if worst > 0.02:
        # A colour the palette does not hold reached the image: a material blended instead of
        # choosing. Tolerate it (snapped above) but say so, since it means shading noise.
        print(f"[eot] warning: off-palette render colour (distance {worst:.3f}) snapped")
    return out


@dataclass(frozen=True)
class Vote:
    coverage: float = 0.45
    """Minimum share of a block's samples that must be model for the pixel to be opaque."""
    weights: dict[str, float] | None = None
    """Extra vote weight per palette name (emissive details), default 1."""
    shadow_share: float = 0.5
    """Minimum share of a block's ground samples that must be in shadow to draw shadow."""


def downsample(indices: np.ndarray, vote: Vote, s: int = SUPERSAMPLE) -> np.ndarray:
    """Collapse s x s blocks of classified samples to one sprite pixel each."""
    h, w = indices.shape[0] // s, indices.shape[1] // s
    blocks = indices[: h * s, : w * s].reshape(h, s, w, s).transpose(0, 2, 1, 3).reshape(h, w, s * s)
    n = len(palette.PALETTE)
    weight = np.ones(n, dtype=np.float32)
    for name, value in (vote.weights or {}).items():
        weight[palette.index(name)] = value
    counts = np.zeros((h, w, n), dtype=np.float32)
    for k in range(n):
        counts[..., k] = (blocks == k).sum(axis=2)
    model = counts.sum(axis=2)
    winner = np.argmax(counts * weight, axis=2)
    out = np.full((h, w), TRANSPARENT, dtype=np.int32)
    # A block also counts as covered when an emissive detail clearly wins it, so a lone glowing
    # eye on the silhouette's edge survives.
    strong = (counts * weight).max(axis=2) >= s * s * vote.coverage
    opaque = (model >= s * s * vote.coverage) | (strong & (model > 0))
    out[opaque] = winner[opaque]
    shadow = (blocks == SHADOW).sum(axis=2)
    ground = shadow + (blocks == LIT_GROUND).sum(axis=2)
    shaded = (~opaque) & (ground > 0) & (shadow >= vote.shadow_share * np.maximum(ground, 1))
    out[shaded] = SHADOW
    return out


def outline(indices: np.ndarray, colour: str = "void", diagonal: bool = False) -> np.ndarray:
    """Draw ``colour`` on every non-model pixel touching the model (4- or 8-neighbourhood)."""
    model = indices >= 0
    grown = np.zeros_like(model)
    shifts = [(-1, 0), (1, 0), (0, -1), (0, 1)]
    if diagonal:
        shifts += [(-1, -1), (-1, 1), (1, -1), (1, 1)]
    padded = np.pad(model, 1)
    h, w = model.shape
    for dy, dx in shifts:
        grown |= padded[1 + dy : 1 + dy + h, 1 + dx : 1 + dx + w]
    out = indices.copy()
    out[grown & ~model] = palette.index(colour)
    return out


SHADOW_RGBA = (*[round(c * 255) for c in palette.srgb("void")], 150)


def to_rgba(indices: np.ndarray, shadow_rgba: tuple[int, int, int, int] = SHADOW_RGBA) -> np.ndarray:
    """Palette indices to (H, W, 4) uint8 RGBA."""
    colours = np.array([[*[round(c * 255) for c in palette.srgb(p)], 255] for p in palette.PALETTE], dtype=np.uint8)
    out = np.zeros((*indices.shape, 4), dtype=np.uint8)
    model = indices >= 0
    out[model] = colours[indices[model]]
    out[indices == SHADOW] = shadow_rgba
    return out


def bbox(images: list[np.ndarray]) -> tuple[int, int, int, int]:
    """Union bounding box (x0, y0, x1, y1), exclusive end, of all non-transparent pixels."""
    x0 = y0 = 1 << 30
    x1 = y1 = -1
    for image in images:
        ys, xs = np.nonzero(image[..., 3] > 0)
        if len(xs):
            x0, x1 = min(x0, int(xs.min())), max(x1, int(xs.max()) + 1)
            y0, y1 = min(y0, int(ys.min())), max(y1, int(ys.max()) + 1)
    if x1 < 0:
        raise ValueError("every frame is empty: the model is outside the camera")
    return x0, y0, x1, y1


def write_png(path: Path, rgba: np.ndarray) -> None:
    """Write (H, W, 4) uint8 RGBA as an unfiltered, losslessly compressed PNG."""
    h, w = rgba.shape[:2]
    raw = b"".join(b"\x00" + rgba[y].tobytes() for y in range(h))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def read_png(path: Path) -> np.ndarray:
    """Read an 8-bit PNG through Blender; return (H, W, 4) uint8, top row first."""
    image = bpy.data.images.load(str(path), check_existing=False)
    try:
        w, h = image.size
        buffer = np.empty(w * h * 4, dtype=np.float32)
        image.pixels.foreach_get(buffer)
    finally:
        bpy.data.images.remove(image)
    return np.round(buffer.reshape(h, w, 4)[::-1] * 255).astype(np.uint8)


def upscale(rgba: np.ndarray, factor: int) -> np.ndarray:
    return rgba.repeat(factor, axis=0).repeat(factor, axis=1)
