"""Makes the seamless block of noise that shapes the clouds: 64 slices, 8 x 8.

r: broad billows; g: smaller, rounder ones that eat into the edges.
"""

import pathlib

import numpy as np
from PIL import Image

SIZE = 64
OUT = pathlib.Path(__file__).resolve().parents[2] / "godot/assets/textures/cloud_noise.png"
rng = np.random.default_rng(11)


def billows(cells):
    """Round lumps about one random point in each cell, 1 in their middle."""
    points = rng.random((cells, cells, cells, 3))
    place = (np.stack(np.meshgrid(*[np.arange(SIZE)] * 3, indexing="ij"), -1) + 0.5) * cells / SIZE
    cell = np.floor(place).astype(int)
    nearest = np.full((SIZE,) * 3, 9.0)
    for step in np.ndindex(3, 3, 3):
        other = cell + np.array(step) - 1
        at = points[tuple(np.moveaxis(other % cells, -1, 0))] + other
        nearest = np.minimum(nearest, np.linalg.norm(at - place, axis=-1))
    return 1 - nearest


def spread(values):
    """Even use of the whole range, so a threshold cuts off a known share."""
    rank = np.empty(values.size)
    rank[np.argsort(values, axis=None)] = np.linspace(0, 1, values.size)
    return rank.reshape(values.shape)


broad = spread(billows(3) + 0.5 * billows(6) + 0.25 * billows(12))
small = spread(billows(5) + 0.5 * billows(10) + 0.25 * billows(20))
block = np.dstack([np.concatenate([np.concatenate(c[r * 8 : r * 8 + 8], 1) for r in range(8)], 0) for c in (broad, small)])
picture = np.dstack([block, np.zeros(block.shape[:2])])
Image.fromarray((picture * 255 + 0.5).astype(np.uint8), "RGB").save(OUT, optimize=True)
