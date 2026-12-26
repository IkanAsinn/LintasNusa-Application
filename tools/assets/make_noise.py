"""Makes the seamless noise texture the shaders use to break up repetition.

r, g: soft fractal noise; b: streaky cracks and stains; a: fine grain.
"""

import pathlib

import numpy as np
from PIL import Image

SIZE = 512
OUT = pathlib.Path(__file__).resolve().parents[2] / "godot/assets/textures/noise.png"
rng = np.random.default_rng(7)


def spectrum(power, low=1.0, stretch=1.0):
    """Noise from random phases; repeats because it is built from whole waves."""
    fy, fx = np.meshgrid(np.fft.fftfreq(SIZE) * SIZE, np.fft.fftfreq(SIZE) * SIZE, indexing="ij")
    f = np.hypot(fx * stretch, fy)
    amplitude = np.where(f >= low, 1 / np.maximum(f, 1) ** power, 0)
    phase = np.exp(2j * np.pi * rng.random((SIZE, SIZE)))
    a = np.fft.ifft2(amplitude * phase).real
    rank = np.empty(a.size)
    rank[np.argsort(a, axis=None)] = np.linspace(0, 1, a.size)
    return rank.reshape(a.shape)


ridges = 1 - np.abs(spectrum(1.7, 3) * 2 - 1)
channels = [spectrum(1.6, 2), spectrum(1.6, 2), ridges, spectrum(0.4, 30)]
Image.fromarray((np.dstack(channels) * 255 + 0.5).astype(np.uint8), "RGBA").save(OUT)
