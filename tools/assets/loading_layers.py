"""Cuts a loading picture into the scene and the car with its shadow.

    python tools/assets/loading_layers.py SHOT OUT [LEFT TOP WIDTH HEIGHT]

SHOT.png, SHOT-scene.png and SHOT-shape.png come from the game itself:

    godot --path godot --resolution 2560x1440 -- --screenshot=SHOT.png --layers

Writes OUT_scene.webp and OUT_car.webp. The car laid over the scene gives the
first picture back, so the car can move without leaving a hole or its shadow.
"""

import sys

import numpy as np
from PIL import Image, ImageFilter

SIZE = (1920, 1080)
# Differences this small are noise of the renderer, not shadow.
NOISE = 0.03


def read(path, box):
    image = Image.open(path).convert("RGB")
    if box:
        left, top, width, height = box
        image = image.crop((left, top, left + width, top + height))
    if image.size != SIZE:
        image = image.resize(SIZE, Image.LANCZOS)
    return np.asarray(image, dtype=np.float32) / 255.0


def blur(values, radius):
    image = Image.fromarray(np.uint8(np.clip(values, 0, 1) * 255))
    return np.asarray(image.filter(ImageFilter.GaussianBlur(radius)), np.float32) / 255.0


def cut(full, scene, shape):
    """Colour and alpha of the car, with the shadow as black around it."""
    car = np.clip((shape.max(axis=2) - 0.02) / 0.96, 0, 1)
    safe = np.maximum(car, 0.05)[..., None]
    colour = np.clip((full - scene * (1 - car[..., None])) / safe, 0, 1)
    # What the car takes from the light on the ground around it.
    before = blur(scene.mean(axis=2), 1.5)
    after = blur(full.mean(axis=2), 1.5)
    dark = np.clip(1 - after / np.maximum(before, 0.01), 0, 1)
    dark = np.clip((dark - NOISE) / (1 - NOISE), 0, 1)
    # Only near the car: leaves that moved elsewhere are not its shadow.
    ys, xs = np.nonzero(car > 0.5)
    middle, wide = (xs.min() + xs.max()) / 2, (xs.max() - xs.min()) / 2
    y, x = np.mgrid[0 : car.shape[0], 0 : car.shape[1]]
    side = np.clip(2.6 - np.abs(x - middle) / wide * 1.4, 0, 1)
    tall = ys.max() - ys.min()
    height = np.clip((y - ys.min() - 0.6 * tall) / (0.15 * tall), 0, 1)
    # Specks are leaves and rain, a shadow is wide.
    wide_only = Image.fromarray(np.uint8(dark * 255)).filter(ImageFilter.MinFilter(9))
    wide_only = blur(np.asarray(wide_only.filter(ImageFilter.MaxFilter(15)), np.float32) / 255, 3)
    dark = np.minimum(dark, wide_only * 1.5) * side * height
    alpha = car + dark * (1 - car)
    share = car / np.maximum(alpha, 1e-4)
    return colour * share[..., None], alpha


def main():
    shot, out = sys.argv[1:3]
    box = [int(v) for v in sys.argv[3:7]]
    stem = shot.removesuffix(".png")
    full, scene, shape = (read(stem + end + ".png", box) for end in ("", "-scene", "-shape"))
    colour, alpha = cut(full, scene, shape)
    again = colour * alpha[..., None] + scene * (1 - alpha[..., None])
    print("mean difference from the first picture: %.4f" % np.abs(again - full).mean())
    Image.fromarray(np.uint8(scene * 255 + 0.5)).save(out + "_scene.webp", quality=88, method=6)
    car = np.dstack([colour, alpha])
    Image.fromarray(np.uint8(car * 255 + 0.5)).save(out + "_car.webp", quality=90, method=6)


if __name__ == "__main__":
    main()
