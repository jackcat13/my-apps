"""The locked master palette (``palette.hex``) and the colour names the asset scripts use.

Every opaque pixel the pipeline writes is one of these colours: materials emit them exactly (see
``toon.py``) and ``render.py`` snaps whatever the renderer produced back onto them.
"""

from __future__ import annotations

from pathlib import Path

import numpy as np

PALETTE_PATH = Path(__file__).resolve().parent.parent / "palette.hex"

# Names for the palette entries, darkest first within each ramp. Asset scripts refer to these
# names, never to raw hex values, so a palette tweak happens in one place.
NAMED = {
    # Crushed black and void: outlines, deep shadow, monster bodies.
    "void": "#06050a",
    "void2": "#0e0b16",
    # Cool desaturated purple-blue ramp: ambient stone, shade, moonlit rims.
    "purple0": "#161224",
    "purple1": "#201b33",
    "purple2": "#2c2645",
    "purple3": "#3b3459",
    "purple4": "#4e4670",
    "purple5": "#655c8a",
    "purple6": "#847aa8",
    # Weathered earth and timber ramp.
    "earth0": "#1c1718",
    "earth1": "#2b2220",
    "earth2": "#3d3029",
    "earth3": "#524034",
    "earth4": "#6b5544",
    "earth5": "#876e57",
    # Dead moss ramp.
    "moss0": "#22261e",
    "moss1": "#333a2a",
    "moss2": "#4b543b",
    # Warm torch and campfire glow, the only warm saturated accent.
    "ember0": "#4a1510",
    "ember1": "#7d2316",
    "ember2": "#b83d1b",
    "ember3": "#e86f27",
    "ember4": "#ffaa3b",
    "ember5": "#fff0ad",
    # Dark essence glow: resource nodes and monster eyes.
    "essence0": "#3a124d",
    "essence1": "#6e2087",
    "essence2": "#b33fd1",
    "essence3": "#eb94ff",
}


def load_hex(path: Path = PALETTE_PATH) -> list[str]:
    """Read ``#rrggbb`` lines, skipping comments and blank lines."""
    colors = []
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if len(line) == 7 and line.startswith("#"):
            int(line[1:], 16)  # raises on a malformed entry
            colors.append(line.lower())
    if not colors:
        raise ValueError(f"no #rrggbb colours in {path}")
    return colors


PALETTE = load_hex()
_missing = sorted(name for name, value in NAMED.items() if value not in PALETTE)
if _missing:
    raise ValueError(f"palette names not in {PALETTE_PATH.name}: {_missing}")


def srgb(name_or_hex: str) -> tuple[float, float, float]:
    """The sRGB colour (0..1 floats) for a palette name or ``#rrggbb`` value."""
    value = NAMED.get(name_or_hex, name_or_hex)
    return tuple(int(value[i : i + 2], 16) / 255.0 for i in (1, 3, 5))


def _to_linear(c: float) -> float:
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def linear(name_or_hex: str) -> tuple[float, float, float, float]:
    """The scene-linear RGBA colour Blender needs so a ``Standard`` view outputs exactly this colour."""
    r, g, b = srgb(name_or_hex)
    return (_to_linear(r), _to_linear(g), _to_linear(b), 1.0)


def index(name_or_hex: str) -> int:
    """Position of a colour in ``PALETTE``."""
    return PALETTE.index(NAMED.get(name_or_hex, name_or_hex))


def as_array() -> np.ndarray:
    """``PALETTE`` as an ``(n, 3)`` float32 array of sRGB values in 0..1."""
    return np.array([srgb(c) for c in PALETTE], dtype=np.float32)
