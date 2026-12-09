#!/usr/bin/env python3
"""Generate End of Times game art with a local, open-weights Stable Diffusion XL
pipeline plus a pixel-art LoRA, then post-process the result into clean pixel art.

Usage (from this directory, with .venv activated or via .venv/bin/python):

    python generate.py --list
    python generate.py main_menu_background
    python generate.py monster_grunt --seed 7 --transparent
    python generate.py monster_grunt --variant purple --transparent

See ../AGENTS.md for the model choice, why it's local/open-source, and how to add
new named prompts (prompts.toml).
"""

from __future__ import annotations

import argparse
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROMPTS_PATH = HERE / "prompts.toml"
OUTPUT_DIR = HERE.parent.parent / "assets" / "images" / "generated"

BASE_MODEL = "stabilityai/stable-diffusion-xl-base-1.0"
LORA_REPO = "nerijs/pixel-art-xl"
# Pinned explicitly: diffusers' filename auto-guess calls `model_info()` without
# forwarding `token=False`, so it picks up a stale/expired cached HF token instead
# (see ../AGENTS.md). Naming the file skips that lookup entirely.
LORA_WEIGHT_NAME = "pixel-art-xl.safetensors"
LORA_TRIGGER = "pixel art"


def load_prompts() -> dict:
    with PROMPTS_PATH.open("rb") as f:
        return tomllib.load(f)


def build_prompt(config: dict, asset: dict, variant: dict | None) -> tuple[str, str]:
    style = config["style"]
    asset_prompt = variant["prompt"] if variant else asset["prompt"]
    return f"{asset_prompt}, {style['prompt']}", style["negative_prompt"]


def generate_image(prompt: str, negative_prompt: str, width: int, height: int, seed: int | None, steps: int, lora_scale: float):
    import torch
    from diffusers import StableDiffusionXLPipeline

    device = "mps" if torch.backends.mps.is_available() else "cpu"
    dtype = torch.float16 if device == "mps" else torch.float32

    # Both repos are public/ungated; pass token=False so a stale cached Hugging Face
    # token (e.g. an expired one from `huggingface-cli login`) can't break this public
    # download with a 401.
    pipe = StableDiffusionXLPipeline.from_pretrained(
        BASE_MODEL, torch_dtype=dtype, variant="fp16" if dtype == torch.float16 else None, token=False
    )
    pipe.load_lora_weights(LORA_REPO, weight_name=LORA_WEIGHT_NAME, token=False)
    pipe.set_adapters(["default_0"], adapter_weights=[lora_scale]) if hasattr(pipe, "set_adapters") else pipe.fuse_lora(lora_scale=lora_scale)
    pipe.to(device)

    generator = torch.Generator(device="cpu")
    if seed is not None:
        generator = generator.manual_seed(seed)

    result = pipe(
        prompt=f"{LORA_TRIGGER}, {prompt}",
        negative_prompt=negative_prompt,
        width=width,
        height=height,
        num_inference_steps=steps,
        generator=generator,
    )
    return result.images[0]


def remove_background(img):
    # Asking the diffusion model itself for a flat chroma-key background is unreliable: the
    # style prompt's own palette consistently wins out over a "magenta background" request.
    # rembg (a local, open-weights background-removal model) works on whatever the model
    # actually drew, so it doesn't depend on the prompt being followed.
    from rembg import remove

    return remove(img.convert("RGBA"))


def pixelate(img, pixel_size: int):
    from PIL import Image

    if pixel_size <= 1:
        return img
    w, h = img.size
    small = img.resize((max(1, w // pixel_size), max(1, h // pixel_size)), Image.BOX)
    return small.resize((w, h), Image.NEAREST)


def upscale_to(img, width: int, height: int):
    from PIL import Image

    # NEAREST, not a smooth filter: the point is to fill the target screen resolution
    # without blurring away the pixel-art blockiness `pixelate()` already baked in.
    return img.resize((width, height), Image.NEAREST)


def quantize_palette(img, colors: int):
    from PIL import Image

    has_alpha = img.mode == "RGBA"
    if not has_alpha:
        return img.convert("RGB").quantize(colors=colors, method=Image.MEDIANCUT).convert("RGB")

    rgb = img.convert("RGB").quantize(colors=colors, method=Image.MEDIANCUT).convert("RGB")
    rgb.putalpha(img.getchannel("A"))
    return rgb


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("asset", nargs="?", help="Key under [assets.*] in prompts.toml")
    parser.add_argument("--variant", default=None, help="Key under [assets.<asset>.variants.*]; overrides the asset's prompt, keeps its size/pixel_size")
    parser.add_argument("--list", action="store_true", help="List available asset keys and exit")
    parser.add_argument("--seed", type=int, default=None)
    parser.add_argument("--steps", type=int, default=30)
    parser.add_argument("--lora-scale", type=float, default=0.9)
    parser.add_argument("--colors", type=int, default=32, help="Palette size for post-process quantization")
    parser.add_argument("--transparent", action="store_true", help="Remove the background and key it out to alpha")
    parser.add_argument("--no-pixelate", action="store_true", help="Skip the extra pixelation pass")
    parser.add_argument("--out", type=Path, default=None, help="Override output path")
    args = parser.parse_args()

    config = load_prompts()

    if args.list or not args.asset:
        print("Available assets:")
        for name in config["assets"]:
            print(f"  {name}")
        return 0

    if args.asset not in config["assets"]:
        print(f"Unknown asset {args.asset!r}. Run with --list to see options.", file=sys.stderr)
        return 1

    asset = config["assets"][args.asset]
    variant = None
    if args.variant is not None:
        variants = asset.get("variants", {})
        if args.variant not in variants:
            print(f"Unknown variant {args.variant!r} for {args.asset!r}. Options: {list(variants)}", file=sys.stderr)
            return 1
        variant = variants[args.variant]

    prompt, negative_prompt = build_prompt(config, asset, variant)
    print(f"Prompt: {prompt}")

    image = generate_image(
        prompt=prompt,
        negative_prompt=negative_prompt,
        width=asset["width"],
        height=asset["height"],
        seed=args.seed,
        steps=args.steps,
        lora_scale=args.lora_scale,
    )

    if args.transparent:
        image = remove_background(image)

    if not args.no_pixelate:
        image = pixelate(image, asset.get("pixel_size", 4))

    image = quantize_palette(image, args.colors)

    if "target_width" in asset and "target_height" in asset:
        image = upscale_to(image, asset["target_width"], asset["target_height"])

    out_name = f"{args.asset}_{args.variant}.png" if args.variant else f"{args.asset}.png"
    out_path = args.out or (OUTPUT_DIR / out_name)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    image.save(out_path)
    print(f"Saved {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
