#!/usr/bin/env python3
"""Zero-dependency sprite-sheet packer and Master Palette quantizer for End of Times.

Reads raw per-frame RGBA PNGs emitted by render_sheet.py (`r{row}_{dir}_c{col:02d}.png`),
quantizes non-transparent pixels to the locked Master Palette (`palette.hex`), optionally
adds a crisp 1px dark silhouette outline, packs all frames into a single Bevy-ready
TextureAtlas PNG, and emits a matching `.atlas.ron` manifest.

Uses only the Python 3 standard library (struct + zlib), so no virtualenv or Pillow
installation is required on macOS/Linux.
"""

from __future__ import annotations

import argparse
import os
import re
import struct
import zlib
from pathlib import Path

FRAME_RE = re.compile(r"^r(\d+)_([a-z]+)_c(\d+)\.png$")
PNG_SIG = b"\x89PNG\r\n\x1a\n"


def load_palette(path: Path) -> list[tuple[int, int, int]]:
    colors: list[tuple[int, int, int]] = []
    for raw_line in path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#") and len(line) != 7:
            continue
        if line.startswith("#"):
            line = line[1:]
        if len(line) == 6:
            colors.append((int(line[0:2], 16), int(line[2:4], 16), int(line[4:6], 16)))
    if not colors:
        raise ValueError(f"No valid #RRGGBB colors found in {path}")
    return colors


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa = abs(p - a)
    pb = abs(p - b)
    pc = abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    return b if pb <= pc else c


def read_png_rgba(path: Path) -> tuple[int, int, bytearray]:
    """Decode an 8-bit RGB or RGBA non-interlaced PNG into packed RGBA bytes."""
    data = path.read_bytes()
    if data[:8] != PNG_SIG:
        raise ValueError(f"{path}: not a PNG file")

    pos = 8
    width = height = bit_depth = color_type = 0
    idat_chunks: list[bytes] = []
    while pos < len(data):
        length, chunk_type = struct.unpack(">I4s", data[pos : pos + 8])
        chunk_data = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if chunk_type == b"IHDR":
            width, height, bit_depth, color_type, comp, flt, interlace = struct.unpack(
                ">IIBBBBB", chunk_data
            )
            if bit_depth != 8 or color_type not in (2, 6) or comp != 0 or flt != 0 or interlace != 0:
                raise ValueError(
                    f"{path}: unsupported PNG format (bit_depth={bit_depth}, "
                    f"color_type={color_type}, interlace={interlace})"
                )
        elif chunk_type == b"IDAT":
            idat_chunks.append(chunk_data)
        elif chunk_type == b"IEND":
            break

    bpp = 4 if color_type == 6 else 3
    stride = width * bpp
    raw = zlib.decompress(b"".join(idat_chunks))

    prev_row = bytearray(stride)
    rgba = bytearray(width * height * 4)
    src = 0
    for y in range(height):
        flt_type = raw[src]
        src += 1
        row = bytearray(raw[src : src + stride])
        src += stride

        if flt_type == 1:
            for i in range(bpp, stride):
                row[i] = (row[i] + row[i - bpp]) & 0xFF
        elif flt_type == 2:
            for i in range(stride):
                row[i] = (row[i] + prev_row[i]) & 0xFF
        elif flt_type == 3:
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + ((left + prev_row[i]) >> 1)) & 0xFF
        elif flt_type == 4:
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                up = prev_row[i]
                up_left = prev_row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + _paeth(left, up, up_left)) & 0xFF
        elif flt_type != 0:
            raise ValueError(f"{path}: unknown PNG filter type {flt_type}")

        dst_base = y * width * 4
        if bpp == 4:
            rgba[dst_base : dst_base + width * 4] = row
        else:
            for x in range(width):
                s = x * 3
                d = dst_base + x * 4
                rgba[d] = row[s]
                rgba[d + 1] = row[s + 1]
                rgba[d + 2] = row[s + 2]
                rgba[d + 3] = 255
        prev_row = row

    return width, height, rgba


def _png_chunk(chunk_type: bytes, payload: bytes) -> bytes:
    crc = zlib.crc32(chunk_type + payload) & 0xFFFFFFFF
    return struct.pack(">I", len(payload)) + chunk_type + payload + struct.pack(">I", crc)


def write_png_rgba(path: Path, width: int, height: int, rgba: bytearray) -> None:
    """Encode packed RGBA bytes into a standard 8-bit RGBA PNG."""
    rows = bytearray()
    row_len = width * 4
    for y in range(height):
        rows.append(0)  # Filter type 0 (None)
        start = y * row_len
        rows.extend(rgba[start : start + row_len])

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    compressed = zlib.compress(bytes(rows), level=9)
    png = (
        PNG_SIG
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", compressed)
        + _png_chunk(b"IEND", b"")
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(png)


def quantize_rgba(
    rgba: bytearray,
    palette: list[tuple[int, int, int]],
    alpha_threshold: int = 128,
) -> None:
    """Snap every opaque pixel to the nearest perceptual color in palette; binarize alpha."""
    cache: dict[tuple[int, int, int], tuple[int, int, int]] = {}
    for i in range(0, len(rgba), 4):
        if rgba[i + 3] < alpha_threshold:
            rgba[i] = rgba[i + 1] = rgba[i + 2] = rgba[i + 3] = 0
            continue
        rgb = (rgba[i], rgba[i + 1], rgba[i + 2])
        mapped = cache.get(rgb)
        if mapped is None:
            r, g, b = rgb
            # Redmean perceptual RGB distance keeps dark purples from collapsing to gray
            best = palette[0]
            best_d = 1 << 60
            for pr, pg, pb in palette:
                rmean = (r + pr) >> 1
                dr = r - pr
                dg = g - pg
                db = b - pb
                d = (((512 + rmean) * dr * dr) >> 8) + 4 * dg * dg + (((767 - rmean) * db * db) >> 8)
                if d < best_d:
                    best_d = d
                    best = (pr, pg, pb)
            cache[rgb] = best
            mapped = best
        rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3] = mapped[0], mapped[1], mapped[2], 255


def add_pixel_outline(
    width: int, height: int, rgba: bytearray, color: tuple[int, int, int] = (6, 5, 10)
) -> None:
    """Add a 1px 4-neighbor silhouette outline around opaque pixels."""
    to_outline: list[int] = []
    for y in range(height):
        for x in range(width):
            idx = (y * width + x) * 4
            if rgba[idx + 3] != 0:
                continue
            for nx, ny in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
                if 0 <= nx < width and 0 <= ny < height:
                    if rgba[(ny * width + nx) * 4 + 3] != 0:
                        to_outline.append(idx)
                        break
    r, g, b = color
    for idx in to_outline:
        rgba[idx] = r
        rgba[idx + 1] = g
        rgba[idx + 2] = b
        rgba[idx + 3] = 255


def blit_frame(
    sheet: bytearray,
    sheet_w: int,
    frame: bytearray,
    frame_w: int,
    frame_h: int,
    col: int,
    row: int,
) -> None:
    ox = col * frame_w
    oy = row * frame_h
    for y in range(frame_h):
        src_start = y * frame_w * 4
        dst_start = ((oy + y) * sheet_w + ox) * 4
        sheet[dst_start : dst_start + frame_w * 4] = frame[src_start : src_start + frame_w * 4]


def pack_directory(
    frames_dir: Path,
    out_png: Path,
    palette: list[tuple[int, int, int]] | None,
    outline: bool,
    fps: float,
    write_manifest: bool,
) -> tuple[int, int, int, int]:
    entries: list[tuple[int, int, Path]] = []
    for name in sorted(os.listdir(frames_dir)):
        m = FRAME_RE.match(name)
        if m:
            entries.append((int(m.group(1)), int(m.group(3)), frames_dir / name))
    if not entries:
        raise RuntimeError(f"No r{{row}}_{{dir}}_c{{col}}.png frames found in {frames_dir}")

    rows = max(r for r, _, _ in entries) + 1
    cols = max(c for _, c, _ in entries) + 1

    first_w, first_h, _ = read_png_rgba(entries[0][2])
    sheet_w = cols * first_w
    sheet_h = rows * first_h
    sheet = bytearray(sheet_w * sheet_h * 4)

    for row, col, path in entries:
        fw, fh, rgba = read_png_rgba(path)
        if (fw, fh) != (first_w, first_h):
            raise ValueError(f"{path} is {fw}x{fh}, expected {first_w}x{first_h}")
        if palette is not None:
            quantize_rgba(rgba, palette)
        if outline:
            add_pixel_outline(fw, fh, rgba)
        blit_frame(sheet, sheet_w, rgba, fw, fh, col, row)

    write_png_rgba(out_png, sheet_w, sheet_h, sheet)

    if write_manifest:
        ron_path = out_png.with_suffix(".atlas.ron")
        ron_text = (
            "(\n"
            f"    frame_width: {first_w},\n"
            f"    frame_height: {first_h},\n"
            f"    columns: {cols},\n"
            f"    rows: {rows},\n"
            f"    fps: {fps:.1f},\n"
            ")\n"
        )
        ron_path.write_text(ron_text, encoding="utf-8")

    return first_w, first_h, cols, rows


def main() -> None:
    script_dir = Path(__file__).resolve().parent
    parser = argparse.ArgumentParser(description="Pack & quantize rendered frames into a Bevy TextureAtlas.")
    parser.add_argument("--frames-dir", required=True, type=Path, help="Directory containing rendered PNG frames")
    parser.add_argument("--out", required=True, type=Path, help="Output sprite-sheet PNG path")
    parser.add_argument(
        "--palette",
        type=Path,
        default=script_dir / "palette.hex",
        help="Path to #RRGGBB palette file (default: tools/art-rig/palette.hex)",
    )
    parser.add_argument("--no-quantize", action="store_true", help="Skip palette quantization (e.g. for normal maps)")
    parser.add_argument("--outline", action="store_true", help="Add a 1px crushed-black silhouette outline")
    parser.add_argument("--fps", type=float, default=10.0, help="Animation FPS recorded in .atlas.ron (default: 10.0)")
    args = parser.parse_args()

    palette = None if args.no_quantize else load_palette(args.palette)
    fw, fh, cols, rows = pack_directory(
        args.frames_dir,
        args.out,
        palette=palette,
        outline=args.outline,
        fps=args.fps,
        write_manifest=not args.no_quantize,
    )
    print(f"Packed {cols}x{rows} atlas ({fw}x{fh} px/frame) -> {args.out}")

    normals_dir = args.frames_dir / "normals"
    if normals_dir.is_dir():
        normal_out = args.out.with_name(f"{args.out.stem}_normal{args.out.suffix}")
        pack_directory(
            normals_dir,
            normal_out,
            palette=None,
            outline=False,
            fps=args.fps,
            write_manifest=False,
        )
        print(f"Packed normal-map atlas -> {normal_out}")


if __name__ == "__main__":
    main()
