"""Packs source textures into the texture arrays the shaders read.

*_color: rgb albedo, a height. *_detail: rg normal, b roughness, a occlusion.
usage: python tools/assets/pack_textures.py [array ...]   (needs Pillow and numpy)
"""

import glob
import pathlib
import sys

import numpy as np
from PIL import Image

Image.MAX_IMAGE_PIXELS = None
ROOT = pathlib.Path(__file__).resolve().parents[2]
RAW = ROOT / "data/raw/assets"
OUT = ROOT / "godot/assets/textures"

# Array: columns, size of a layer, then per layer its source and the tint of the
# albedo. A single number removes the colour and sets the mean brightness.
ARRAYS = {
    "terrain": (
        3,
        2048,
        [
            ("Grass004", (0.95, 1.0, 0.85)),
            ("leafy_grass", (0.80, 0.95, 0.70)),
            ("mud_forest", (1.15, 1.30, 1.25)),
            ("coast_sand_01", (1.45, 1.38, 1.25)),
            ("aerial_rocks_02", (0.95, 0.95, 0.95)),
            ("gravelly_sand", (0.72, 0.72, 0.70)),
        ],
    ),
    "road": (
        2,
        2048,
        [
            ("clean_asphalt", (1.15, 1.13, 1.08)),
            ("asphalt_02", (0.85, 0.84, 0.82)),
            ("tarred_gravel", (1.25, 1.22, 1.18)),
            ("brushed_concrete", (1.25, 1.24, 1.2)),
        ],
    ),
    "building": (
        4,
        1024,
        [
            ("clay_roof_tiles_02", (0.85, 0.85, 0.85)),
            ("roof_tiles", (0.72, 0.60, 0.55)),
            ("worn_corrugated_iron", (1.1, 1.1, 1.1)),
            ("white_plaster_rough_01", 0.74),
            ("worn_plaster_wall", 0.62),
            ("wood_planks_dirt", (1.2, 1.1, 1.0)),
            ("bamboo_wall_02", (1.0, 1.0, 1.0)),
            ("brushed_concrete", (1.25, 1.24, 1.2)),
        ],
    ),
    "bark": (
        2,
        1024,
        [
            ("palm_tree_bark", (0.68, 0.64, 0.58)),
            ("bark_brown_02", (0.9, 0.9, 0.9)),
        ],
    ),
    # Inside the cars. The colour comes from the parts, so all but the wood are grey.
    "cabin": (
        3,
        1024,
        [
            ("Leather037", 0.5),
            ("Fabric061", 0.5),
            ("Fabric030", 0.5),
            ("Carpet016", 0.5),
            ("Wood048", (0.85, 0.75, 0.66)),
            ("Metal009", 0.5),
        ],
    ),
}


def load(name, *patterns, mode="L", size=2048):
    for pattern in patterns:
        found = sorted(glob.glob(str(RAW / name / pattern)))
        if found:
            image = Image.open(found[0])
            if image.mode.startswith("I") or image.mode == "F":
                a = np.asarray(image, np.float32)
                image = Image.fromarray((a / a.max() * 255).astype(np.uint8))
            image = image.convert(mode).resize((size, size), Image.LANCZOS)
            return np.asarray(image, np.float32) / 255
    raise SystemExit(f"{name}: none of {patterns}; run fetch.py first")


def layer(name, tint, size):
    color = load(name, "diffuse.jpg", "*_Color.jpg", mode="RGB", size=size)
    if isinstance(tint, float):
        color = color * 0.25 + color.mean(axis=-1, keepdims=True) * 0.75
        color = 1 - (1 - tint) * (1 - color) / (1 - color.mean())
    else:
        color = color * np.array(tint)
    height = load(name, "displacement.jpg", "*_Displacement.jpg", size=size)
    low, high = np.percentile(height, [0.5, 99.5])
    height = np.clip((height - low) / max(high - low, 1e-3), 0, 1)
    normal = load(name, "nor_gl.jpg", "*_NormalGL.jpg", mode="RGB", size=size)
    if (RAW / name / "arm.jpg").exists():
        arm = load(name, "arm.jpg", mode="RGB", size=size)
        rough, ao = arm[..., 1], arm[..., 0]
    else:
        rough = load(name, "*_Roughness.jpg", size=size)
        found = any((RAW / name).glob("*_AmbientOcclusion.jpg"))
        ao = load(name, "*_AmbientOcclusion.jpg", size=size) if found else np.ones_like(rough)
    first = np.dstack([np.clip(color, 0, 1), height])
    second = np.dstack([normal[..., 0], normal[..., 1], rough, ao])
    return first, second


def grid(tiles, columns):
    rows = [np.hstack(tiles[i : i + columns]) for i in range(0, len(tiles), columns)]
    return Image.fromarray((np.vstack(rows) * 255 + 0.5).astype(np.uint8), "RGBA")


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for array, (columns, size, layers) in ARRAYS.items():
        if sys.argv[1:] and array not in sys.argv[1:]:
            continue
        pairs = [layer(name, tint, size) for name, tint in layers]
        for i, suffix in enumerate(("color", "detail")):
            path = OUT / f"{array}_{suffix}.webp"
            grid([p[i] for p in pairs], columns).save(path, quality=72, alpha_quality=55, exact=True)
            print(path.name, path.stat().st_size // 1024, "KB")
