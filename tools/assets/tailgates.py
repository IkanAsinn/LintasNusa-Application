"""Paints the tailgate pictures to choose from in the garage, in two shapes: for
a high wooden gate and for a low steel one. Everything on them is our own.

    python tools/assets/tailgates.py          writes godot/assets/cars/tailgates
    python tools/assets/tailgates.py FILE     all of them on one sheet, to look at
"""

import pathlib
import sys

import numpy as np
from PIL import Image, ImageDraw
from scipy.ndimage import gaussian_filter

from truckart import BLACK, FINE, RED, SETTINGS, WHITE, YELLOW, blend, rough, words

# Pixels of the two shapes, like the places for them on the trucks.
HIGH, LOW = (1024, 704), (1536, 392)
FOLDER = pathlib.Path(__file__).resolve().parents[2] / "godot/assets/cars/tailgates"
INK = (24, 16, 22)


class Brush:
    """Draws around a middle, in parts of the height of the picture: x to the
    right, y down. Shapes look round, as from an airbrush, and have an outline."""

    def __init__(self, image, x, y, size):
        self.image, self.x, self.y, self.size = image, x, y, size

    def at(self, points):
        return [(self.x + px * self.size, self.y + py * self.size) for px, py in points]

    def mask(self, *shapes):
        h, w = self.image.shape[:2]
        layer = Image.new("L", (w, h))
        d = ImageDraw.Draw(layer)
        for kind, *what in shapes:
            if kind == "o":
                x, y, rx, ry, *turn = what
                a = np.linspace(0, 2 * np.pi, 60)
                p = np.stack([rx * np.cos(a), ry * np.sin(a)], 1)
                t = turn[0] if turn else 0.0
                p = p @ np.array([[np.cos(t), np.sin(t)], [-np.sin(t), np.cos(t)]])
                d.polygon(self.at(p + (x, y)), fill=255)
            elif kind == "p":
                d.polygon(self.at(what[0]), fill=255)
            elif kind == "s":
                d.polygon(self.at(smooth(what[0])), fill=255)
            elif kind == "l":
                points, wide = what
                line = self.at(smooth(points, closed=False))
                r = wide * self.size / 2
                d.line(line, fill=255, width=max(1, int(2 * r)), joint="curve")
                for x, y in (line[0], line[-1]):
                    d.ellipse((x - r, y - r, x + r, y + r), fill=255)
        return np.asarray(layer, float) / 255

    def __call__(self, color, *shapes, outline=0.007, round_=0.045, inside=None):
        m = self.mask(*shapes)
        if inside is not None:
            m = m * inside
        k = self.size
        if outline:
            blend(self.image, INK, np.clip(gaussian_filter(m, outline * k * 0.8) * 5, 0, 1))
        if round_:
            hill = gaussian_filter(m, round_ * k)
            dy, dx = np.gradient(hill)
            light = -(0.55 * dx + 0.85 * dy) * round_ * k * 2.6
            shade = np.clip(0.93 + light * -1.0, 0.50, 1.45)
        else:
            shade = np.ones(m.shape)
        tone = np.asarray(color, float)[None, None] * shade[..., None]
        tone = tone + np.clip(shade - 1.12, 0, 1)[..., None] * 160
        self.image += (np.clip(tone, 0, 255) - self.image) * m[..., None]
        return m


def smooth(points, closed=True, steps=8):
    p = np.asarray(points, float)
    n = len(p)
    out = []
    for i in range(n if closed else n - 1):
        pick = lambda j: p[j % n] if closed else p[min(max(j, 0), n - 1)]
        a, b, c, d = pick(i - 1), pick(i), pick(i + 1), pick(i + 2)
        for t in np.arange(steps) / steps:
            out.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t**2 + (3 * b - a - 3 * c + d) * t**3))
    if not closed:
        out.append(p[-1])
    return [tuple(q) for q in out]


# --- Grounds ---------------------------------------------------------------------


def field(w, h):
    y, x = np.mgrid[0:h, 0:w]
    return x / h, y / h, np.empty((h, w, 3))


def fade(image, v, stops):
    for c in range(3):
        image[..., c] = np.interp(v, [s[0] for s in stops], [s[1][c] for s in stops])


def rays(image, u, v, middle, color, count, strength):
    angle = np.arctan2(v - middle[1], u - middle[0])
    away = np.hypot(u - middle[0], v - middle[1])
    blend(image, color, np.clip(np.sin(angle * count) * 8 + 0.5, 0, 1) * strength * np.clip(1.3 - away * 0.8, 0.25, 1))
    blend(image, (255, 250, 220), np.exp(-((away / 0.33) ** 2)) * 0.6)


def stars(image, u, v, count, seed, below=1.0):
    h, w = v.shape
    rng = np.random.default_rng(seed)
    for _ in range(count):
        a, b, r = int(rng.random() * below * h), int(rng.random() * w), (0.0022 + 0.005 * rng.random() ** 3) * h
        cut = (slice(max(0, a - 15), a + 15), slice(max(0, b - 15), b + 15))
        blend(image[cut], (255, 246, 220), np.clip(1.4 - np.hypot(u[cut] * h - b, v[cut] * h - a) / r, 0, 1))


def hills(image, v, level, tall, color, seed, wide=0.9):
    h, w = v.shape
    ridge = level - tall * gaussian_filter(np.random.default_rng(seed).random(w + 800), wide * h / 6)[400 : 400 + w]
    ridge = level - tall * (level - ridge - (level - ridge).min()) / max(1e-9, np.ptp(ridge))
    blend(image, color, np.clip((v - ridge) * h / 2, 0, 1))


def border(image, u, v, color, second):
    h, w = v.shape
    rim = np.minimum(np.minimum(u, w / h - u), np.minimum(v, 1 - v))
    blend(image, color, np.clip((0.028 - rim) * h / 2, 0, 1))
    blend(image, second, np.clip((0.006 - np.abs(rim - 0.028)) * h / 2, 0, 1))


# --- Who is on them --------------------------------------------------------------


def cat(b):
    """A cat with sunglasses, a gold chain, and its elbows on the wheel."""
    fur, dark, pale = (232, 140, 44), (170, 84, 20), (250, 232, 206)
    b(fur, ("s", [(-0.27, 0.44), (-0.24, 0.16), (-0.10, 0.06), (0.10, 0.06), (0.24, 0.16), (0.27, 0.44)]))
    b(pale, ("o", 0, 0.32, 0.12, 0.16), outline=0)
    for s in (-1, 1):
        b(fur, ("s", [(s * 0.07, -0.29), (s * 0.24, -0.45), (s * 0.27, -0.15)]))
        b((226, 140, 130), ("s", [(s * 0.13, -0.29), (s * 0.215, -0.385), (s * 0.23, -0.20)]), outline=0)
    head = b(fur, ("s", [(-0.27, -0.10), (-0.21, -0.27), (0.0, -0.32), (0.21, -0.27), (0.27, -0.10), (0.18, 0.08), (0.0, 0.12), (-0.18, 0.08)]))
    for x, y in ((0, -0.30), (-0.07, -0.29), (0.07, -0.29)):
        b(dark, ("l", [(x, y), (x * 0.8, y + 0.09)], 0.022), outline=0, round_=0, inside=head)
    for s in (-1, 1):
        for k in (-0.06, 0.0):
            b(dark, ("l", [(s * 0.28, k), (s * 0.19, k + 0.01)], 0.020), outline=0, round_=0, inside=head)
    b(pale, ("o", -0.055, 0.025, 0.070, 0.058), ("o", 0.055, 0.025, 0.070, 0.058), outline=0)
    b((206, 80, 86), ("s", [(-0.030, -0.020), (0.030, -0.020), (0.0, 0.012)]), outline=0.003)
    b(INK, ("l", [(-0.055, 0.045), (-0.02, 0.060), (0, 0.035), (0.03, 0.062), (0.075, 0.035)], 0.009), outline=0, round_=0)
    for s in (-1, 1):
        for k in (-0.02, 0.02, 0.06):
            b(WHITE, ("l", [(s * 0.10, 0.02 + k * 0.4), (s * 0.31, k)], 0.005), outline=0, round_=0)
    glass = b((20, 22, 34), ("s", [(-0.215, -0.155), (-0.03, -0.150), (-0.045, -0.055), (-0.17, -0.045)]), ("s", [(0.215, -0.155), (0.03, -0.150), (0.045, -0.055), (0.17, -0.045)]), ("l", [(-0.24, -0.145), (0.24, -0.145)], 0.022))
    b((120, 190, 240), ("p", [(-0.17, -0.16), (-0.13, -0.16), (-0.18, -0.03), (-0.22, -0.03)]), ("p", [(0.08, -0.16), (0.12, -0.16), (0.07, -0.03), (0.03, -0.03)]), outline=0, round_=0, inside=glass)
    b((250, 196, 50), ("l", [(-0.13, 0.10), (-0.08, 0.20), (0, 0.24), (0.08, 0.20), (0.13, 0.10)], 0.026), outline=0.005)
    b((250, 196, 50), ("o", 0, 0.285, 0.048, 0.048), outline=0.005)
    b((40, 40, 46), ("l", [(-0.34, 0.50), (-0.25, 0.36), (0, 0.33), (0.25, 0.36), (0.34, 0.50)], 0.036))
    for s in (-1, 1):
        b(fur, ("o", s * 0.235, 0.355, 0.075, 0.060, s * 0.4))


def rooster(b):
    red, body, tail = (214, 34, 28), (206, 92, 26), (18, 92, 86)
    for i, (x, y) in enumerate(((-0.45, -0.18), (-0.50, -0.02), (-0.47, 0.12), (-0.34, -0.29), (-0.40, 0.22))):
        b(((18, 92, 86), (24, 60, 120), (30, 120, 70), (28, 74, 140), (20, 54, 80))[i], ("s", [(-0.10, 0.08), (x * 0.65, y - 0.10), (x, y), (x * 0.72, y + 0.05)]))
    b((236, 176, 40), ("l", [(-0.02, 0.26), (-0.03, 0.45), (0.07, 0.46)], 0.024), ("l", [(0.07, 0.26), (0.08, 0.44), (0.18, 0.45)], 0.024), ("l", [(-0.03, 0.45), (-0.10, 0.46)], 0.02))
    b(body, ("s", [(-0.20, 0.06), (-0.06, 0.02), (0.06, -0.20), (0.16, -0.22), (0.23, -0.02), (0.18, 0.20), (0.03, 0.31), (-0.13, 0.24)]))
    for i in range(6):
        t = i / 5
        b((246, 186, 60), ("s", [(0.055 + 0.03 * i, -0.17), (0.02 + 0.042 * i, 0.02 + 0.03 * np.sin(3 * t)), (0.055 + 0.038 * i, 0.0)]), outline=0.004)
    b(tail, ("s", [(-0.14, 0.06), (0.05, 0.04), (0.08, 0.13), (-0.05, 0.22), (-0.18, 0.17)]))
    for k in (0.10, 0.15):
        b((60, 160, 130), ("l", [(-0.12, k), (0.02, k + 0.01)], 0.012), outline=0, round_=0)
    b(red, ("s", [(0.04, -0.30), (0.03, -0.42), (0.085, -0.37), (0.11, -0.47), (0.15, -0.375), (0.20, -0.44), (0.20, -0.31)]))
    b((236, 168, 56), ("o", 0.13, -0.27, 0.085, 0.090))
    b((250, 206, 70), ("s", [(0.195, -0.31), (0.36, -0.345), (0.215, -0.265)]), ("s", [(0.205, -0.25), (0.32, -0.215), (0.19, -0.215)]), outline=0.005)
    b(red, ("s", [(0.15, -0.21), (0.21, -0.20), (0.20, -0.09), (0.15, -0.11)]), outline=0.005)
    b(WHITE, ("o", 0.145, -0.295, 0.028, 0.030), outline=0.004, round_=0)
    b(INK, ("o", 0.153, -0.292, 0.012, 0.014), outline=0, round_=0)
    for x, y in ((0.42, -0.42), (0.48, -0.32), (0.45, -0.22)):
        b(WHITE, ("l", [(0.385, -0.31 + (y + 0.32) * 0.3), (x, y)], 0.012), outline=0.004, round_=0)


def astronaut(b):
    """Homeward bound, with rice cakes and a cardboard box on a string."""
    suit, trim = (232, 234, 240), (222, 92, 34)
    b((190, 194, 206), ("s", [(-0.20, -0.06), (0.20, -0.06), (0.21, 0.22), (-0.21, 0.22)]))
    b(suit, ("l", [(-0.08, 0.20), (-0.13, 0.33), (-0.10, 0.44)], 0.115), ("l", [(0.08, 0.20), (0.15, 0.31), (0.20, 0.42)], 0.115))
    b(trim, ("l", [(-0.15, 0.45), (-0.05, 0.45)], 0.055), ("l", [(0.16, 0.45), (0.27, 0.42)], 0.055))
    b(suit, ("s", [(-0.17, -0.05), (0.17, -0.05), (0.16, 0.22), (0, 0.26), (-0.16, 0.22)]))
    b(suit, ("l", [(-0.15, 0.0), (-0.28, 0.08), (-0.33, 0.19)], 0.095), ("l", [(0.15, 0.0), (0.29, -0.06), (0.32, -0.20)], 0.095))
    b(trim, ("o", -0.335, 0.205, 0.050, 0.050), ("o", 0.325, -0.225, 0.052, 0.052))
    b((60, 70, 90), ("p", [(-0.09, 0.05), (0.09, 0.05), (0.09, 0.16), (-0.09, 0.16)]), outline=0.004)
    for i, c in enumerate(((220, 50, 40), (250, 200, 60), (60, 190, 110))):
        b(c, ("o", -0.05 + 0.05 * i, 0.105, 0.016, 0.016), outline=0, round_=0.01)
    b(suit, ("o", 0, -0.215, 0.195, 0.190))
    visor = b((26, 40, 84), ("o", 0, -0.205, 0.150, 0.130))
    b((236, 160, 70), ("s", [(-0.17, -0.16), (0.0, -0.13), (0.17, -0.18), (0.12, -0.03), (-0.12, -0.03)]), outline=0, inside=visor)
    b((214, 232, 255), ("l", [(-0.10, -0.27), (-0.03, -0.305)], 0.020), outline=0, round_=0)
    # The box.
    b((186, 134, 78), ("p", [(-0.46, 0.27), (-0.20, 0.27), (-0.20, 0.46), (-0.46, 0.46)]), round_=0.03)
    b((206, 40, 50), ("l", [(-0.33, 0.24), (-0.33, 0.46)], 0.012), ("l", [(-0.46, 0.365), (-0.20, 0.365)], 0.012), outline=0, round_=0)
    # Rice cakes in woven leaves.
    for x, y in ((0.37, -0.06), (0.43, 0.06)):
        b((236, 214, 120), ("l", [(0.33, -0.22), (x, y)], 0.006), outline=0, round_=0)
        cake = b((92, 168, 52), ("p", [(x, y - 0.01), (x + 0.065, y + 0.055), (x, y + 0.12), (x - 0.065, y + 0.055)]), outline=0.005, round_=0.02)
        for k in range(-3, 4):
            b((206, 226, 110), ("l", [(x - 0.07, y + 0.055 + 0.030 * k), (x + 0.07, y + 0.055 + 0.030 * k + 0.13)], 0.006), ("l", [(x - 0.07, y + 0.055 + 0.030 * k), (x + 0.07, y + 0.055 + 0.030 * k - 0.13)], 0.006), outline=0, round_=0, inside=cake)


def catfish(b):
    """With wings, on its way out of the pond."""
    skin, belly = (84, 92, 108), (206, 200, 190)
    for s, c in ((1, (246, 236, 214)),):
        for i in range(5):
            b(c, ("s", [(0.02 - 0.05 * i, -0.06), (-0.04 - 0.085 * i, -0.46 + 0.055 * i), (-0.11 - 0.080 * i, -0.36 + 0.055 * i), (-0.10 - 0.04 * i, -0.04)]))
    b((60, 66, 82), ("s", [(-0.38, 0.12), (-0.56, -0.02), (-0.52, 0.13), (-0.58, 0.28), (-0.40, 0.19)]))
    b((60, 66, 82), ("s", [(0.02, -0.05), (-0.10, -0.15), (-0.30, -0.07), (-0.36, 0.06)]))
    b(skin, ("s", [(-0.44, 0.15), (-0.22, 0.02), (0.05, -0.08), (0.30, -0.10), (0.42, 0.02), (0.36, 0.16), (0.12, 0.25), (-0.18, 0.23)]))
    b(belly, ("s", [(-0.28, 0.185), (0.0, 0.17), (0.25, 0.12), (0.37, 0.09), (0.33, 0.16), (0.10, 0.24), (-0.16, 0.225)]), outline=0)
    b((60, 66, 82), ("s", [(0.10, 0.17), (0.02, 0.34), (0.20, 0.23)]))
    b(INK, ("l", [(0.415, 0.055), (0.33, 0.095), (0.25, 0.075)], 0.012), outline=0, round_=0)
    b(WHITE, ("o", 0.27, -0.035, 0.038, 0.038), outline=0.005, round_=0)
    b(INK, ("o", 0.280, -0.030, 0.018, 0.020), outline=0, round_=0)
    for p in ([(0.40, 0.03), (0.52, -0.08), (0.60, -0.03)], [(0.40, 0.05), (0.54, 0.07), (0.61, 0.16)], [(0.36, 0.10), (0.42, 0.24), (0.52, 0.28)], [(0.32, 0.12), (0.33, 0.27), (0.25, 0.33)]):
        b((60, 66, 82), ("l", p, 0.013), outline=0.004, round_=0)
    # A halo of a chilli ring.
    b((224, 40, 30), ("l", [(0.12, -0.24), (0.20, -0.29), (0.32, -0.28), (0.36, -0.23), (0.28, -0.19), (0.16, -0.20), (0.12, -0.24)], 0.022), outline=0.005)


def buffalo(b):
    """Riding a small old motorcycle in rubber sandals."""
    hide, horn = (86, 78, 84), (236, 220, 184)
    for x in (-0.30, 0.32):
        b((26, 26, 30), ("o", x, 0.33, 0.135, 0.135))
        b((190, 194, 202), ("o", x, 0.33, 0.090, 0.090), outline=0)
        b((26, 26, 30), ("o", x, 0.33, 0.030, 0.030), outline=0)
        for k in range(8):
            a = k * np.pi / 4 + 0.2
            b((90, 94, 104), ("l", [(x, 0.33), (x + 0.088 * np.cos(a), 0.33 + 0.088 * np.sin(a))], 0.006), outline=0, round_=0)
    b((150, 154, 164), ("l", [(0.32, 0.33), (0.23, 0.02), (0.20, -0.06)], 0.030))
    b((206, 34, 40), ("s", [(-0.40, 0.16), (-0.10, 0.12), (0.04, 0.20), (0.20, 0.06), (0.25, 0.14), (0.08, 0.32), (-0.18, 0.33)]))
    b((30, 28, 34), ("s", [(-0.42, 0.10), (-0.06, 0.08), (-0.05, 0.14), (-0.40, 0.17)]))
    b((190, 194, 202), ("l", [(-0.05, 0.36), (-0.30, 0.40), (-0.46, 0.38)], 0.040))
    b((250, 236, 170), ("o", 0.285, 0.03, 0.050, 0.055))
    # The rider.
    b((40, 90, 160), ("s", [(-0.30, 0.10), (-0.26, -0.16), (-0.10, -0.24), (0.04, -0.14), (0.02, 0.10)]))
    b((40, 60, 90), ("l", [(-0.14, 0.08), (0.08, 0.10), (0.04, 0.30)], 0.095))
    b((250, 200, 50), ("l", [(0.0, 0.355), (0.13, 0.355)], 0.026), outline=0.005)
    b(hide, ("l", [(-0.06, -0.12), (0.10, 0.0), (0.21, -0.05)], 0.070))
    b((24, 24, 28), ("l", [(0.14, -0.075), (0.26, -0.055)], 0.022), outline=0.004)
    for s in (-1, 1):
        b(horn, ("s", [(-0.02 + s * 0.09, -0.34), (-0.02 + s * 0.24, -0.33), (-0.02 + s * 0.30, -0.49), (-0.02 + s * 0.20, -0.42), (-0.02 + s * 0.08, -0.41)]))
        b(hide, ("s", [(-0.02 + s * 0.10, -0.31), (-0.02 + s * 0.22, -0.28), (-0.02 + s * 0.13, -0.23)]))
    b(hide, ("s", [(-0.13, -0.40), (0.09, -0.40), (0.12, -0.27), (0.09, -0.12), (-0.02, -0.08), (-0.13, -0.12), (-0.16, -0.27)]))
    b((156, 140, 140), ("o", -0.02, -0.145, 0.095, 0.065), outline=0.004)
    b(INK, ("o", -0.055, -0.155, 0.014, 0.018), ("o", 0.015, -0.155, 0.014, 0.018), ("l", [(-0.06, -0.115), (-0.01, -0.100), (0.04, -0.118)], 0.008), outline=0, round_=0)
    for s in (-1, 1):
        b(WHITE, ("o", -0.02 + s * 0.055, -0.285, 0.030, 0.030), outline=0.004, round_=0)
        b(INK, ("o", -0.012 + s * 0.055, -0.280, 0.013, 0.015), outline=0, round_=0)
    for i, y in enumerate((0.02, 0.10, 0.18)):
        b(WHITE, ("l", [(-0.62 + 0.03 * i, y), (-0.47, y)], 0.011), outline=0, round_=0)


def heart(b):
    """A broken one with plasters, wings, and an unpaid bill."""
    for s in (-1, 1):
        for i in range(5):
            b((244, 240, 232), ("s", [(s * 0.16, 0.02 + 0.03 * i), (s * (0.38 + 0.03 * i), -0.27 + 0.085 * i), (s * (0.50 - 0.02 * i), -0.19 + 0.09 * i), (s * 0.20, 0.12 + 0.03 * i)]))
    shape = [(0, -0.17), (0.10, -0.29), (0.25, -0.26), (0.29, -0.09), (0.18, 0.12), (0, 0.33), (-0.18, 0.12), (-0.29, -0.09), (-0.25, -0.26), (-0.10, -0.29)]
    whole = b((214, 24, 48), ("s", shape), round_=0.07)
    b(INK, ("l", [(0.0, -0.18), (-0.05, -0.08), (0.05, 0.0), (-0.04, 0.09), (0.03, 0.18), (0.0, 0.31)], 0.020), outline=0, round_=0, inside=whole)
    for x, y, t in ((-0.01, -0.045, 0.35), (0.0, 0.125, -0.30)):
        c, s = np.cos(t), np.sin(t)
        turn = lambda px, py: (x + px * c - py * s, y + px * s + py * c)
        b((236, 196, 150), ("l", [turn(-0.09, 0), turn(0.09, 0)], 0.052), outline=0.004)
        b((214, 160, 110), ("p", [turn(-0.028, -0.024), turn(0.028, -0.024), turn(0.028, 0.024), turn(-0.028, 0.024)]), outline=0, round_=0)
    b((250, 248, 240), ("p", [(0.17, 0.10), (0.41, 0.05), (0.46, 0.33), (0.22, 0.38)]), round_=0.02)
    for i in range(4):
        b((70, 70, 90), ("l", [(0.215 + 0.010 * i, 0.150 + 0.05 * i), (0.375 + 0.008 * i, 0.118 + 0.05 * i)], 0.008), outline=0, round_=0)
    b((214, 24, 48), ("l", [(0.31, 0.325), (0.42, 0.302)], 0.014), outline=0, round_=0)


# --- Pictures ---------------------------------------------------------------------


def dusk(w, h):
    u, v, image = field(w, h)
    fade(image, v, [(0, (30, 30, 96)), (0.35, (150, 50, 120)), (0.62, (246, 120, 60)), (1, (255, 206, 90))])
    rays(image, u, v, (w / h / 2, 0.5), (255, 190, 90), 14, 0.35)
    hills(image, v, 0.92, 0.22, (60, 26, 70), 3)
    return u, v, image


def dawn(w, h):
    u, v, image = field(w, h)
    fade(image, v, [(0, (40, 120, 190)), (0.45, (150, 210, 220)), (0.66, (255, 226, 140)), (1, (255, 200, 90))])
    rays(image, u, v, (w / h / 2, 0.62), (255, 246, 190), 18, 0.55)
    hills(image, v, 0.74, 0.20, (54, 96, 120), 5)
    hills(image, v, 0.84, 0.10, (40, 120, 60), 6)
    blend(image, (120, 176, 60), np.clip((v - 0.84) * h / 2, 0, 1) * (0.5 + 0.5 * np.sin(np.sqrt(np.maximum(v - 0.84, 0)) * 60)))
    return u, v, image


def moon(w, h):
    u, v, image = field(w, h)
    fade(image, v, [(0, (6, 8, 34)), (0.6, (30, 28, 90)), (1, (70, 50, 130))])
    blend(image, (120, 70, 170), np.clip((rough((h, w), h / 1.6, 22) - 0.5) * 3, 0, 1) * 0.6)
    stars(image, u, v, int(150 * w / h), 8)
    b = Brush(image, w - 0.24 * h, 0.27 * h, h)
    earth = b((40, 110, 200), ("o", 0, 0, 0.15, 0.15), outline=0)
    b((70, 170, 80), ("s", [(-0.10, -0.08), (0.02, -0.11), (0.05, -0.02), (-0.04, 0.02), (-0.12, 0.0)]), ("s", [(0.02, 0.05), (0.11, 0.02), (0.08, 0.11)]), outline=0, inside=earth)
    ground = 0.86 - 0.06 * np.cos((u - w / h / 2) * 1.3)
    share = np.clip((v - ground) * h / 2, 0, 1)
    blend(image, (176, 172, 184), share)
    blend(image, (110, 106, 124), share * np.clip((rough((h, w), h / 9, 31) - 0.5) * 6, 0, 1) * 0.7)
    return u, v, image


def pond(w, h):
    u, v, image = field(w, h)
    fade(image, v, [(0, (20, 90, 130)), (0.5, (60, 180, 180)), (0.72, (190, 236, 200)), (1, (190, 236, 200))])
    rays(image, u, v, (w / h / 2, 0.45), (220, 255, 226), 16, 0.35)
    waves = np.sin((v - 0.76) * 90 + 1.5 * np.sin(u * 8)) * 0.5 + 0.5
    water = np.clip((v - 0.76 - 0.008 * np.sin(u * 14)) * h / 2, 0, 1)
    blend(image, (20, 96, 110), water)
    blend(image, (150, 226, 220), water * np.clip(waves - 0.75, 0, 1) * 3)
    b = Brush(image, w / 2, h / 2, h)
    rng = np.random.default_rng(4)
    for _ in range(26):
        x, y = rng.normal(-0.30, 0.16), 0.30 - abs(rng.normal(0, 0.13))
        r = 0.006 + 0.012 * rng.random()
        b((210, 246, 250), ("o", x, y, r, r * 1.3), outline=0.002, round_=0.008)
    return u, v, image


def road(w, h):
    u, v, image = field(w, h)
    fade(image, v, [(0, (30, 100, 190)), (0.6, (180, 226, 240)), (1, (250, 240, 200))])
    hills(image, v, 0.70, 0.30, (90, 130, 170), 12, 0.7)
    hills(image, v, 0.78, 0.14, (56, 136, 74), 15)
    blend(image, (72, 72, 80), np.clip((v - 0.80) * h / 2, 0, 1))
    blend(image, (240, 236, 220), np.clip((0.010 - np.abs(v - 0.925)) * h / 2, 0, 1) * (np.sin(u * 14) > 0))
    return u, v, image


def night(w, h):
    u, v, image = field(w, h)
    fade(image, v, [(0, (50, 8, 60)), (0.5, (150, 30, 100)), (1, (250, 130, 150))])
    rays(image, u, v, (w / h / 2, 0.5), (255, 150, 190), 12, 0.40)
    rng = np.random.default_rng(17)
    b = Brush(image, 0, 0, h)
    for _ in range(int(16 * w / h)):
        x, y, s = rng.random() * w / h, rng.random(), 0.012 + 0.022 * rng.random()
        b((255, 190, 210), ("s", [(x, y - 0.5 * s), (x + 0.6 * s, y - s), (x + s, y - 0.2 * s), (x, y + s), (x - s, y - 0.2 * s), (x - 0.6 * s, y - s)]), outline=0, round_=0)
    return u, v, image


# File, ground, figure, words above and below, colours of the border.
PICTURES = [
    ("kucing", dusk, cat, "BOS KECIL", "CICILAN BESAR", YELLOW, (30, 30, 96)),
    ("jago", dawn, rooster, "BERANGKAT SUBUH", "REZEKI NYUSUL", RED, YELLOW),
    ("astronot", moon, astronaut, "SUDAH KE BULAN", "BELUM SAMPAI RUMAH", (222, 92, 34), WHITE),
    ("lele", pond, catfish, "HIDUP ITU LICIN", "KAYAK LELE", (18, 84, 76), YELLOW),
    ("kerbau", road, buffalo, "JANGAN DIKLAKSON", "LAGI BAWA PERASAAN", (30, 28, 34), YELLOW),
    ("mantan", night, heart, "MANTAN TERINDAH", "UTANG BELUM LUNAS", (120, 12, 50), (255, 206, 90)),
]


def picture(size, ground, figure, above, below, rim, line):
    w, h = (v * FINE for v in size)
    u, v, image = ground(w, h)
    if w / h > 2.5:
        # The figure stands in the middle, the words beside it.
        figure(Brush(image, w / 2, 0.52 * h, 0.94 * h))
        side = 0.335 * w
        for text, x, fill in ((above, 0.185 * w, YELLOW), (below, 0.815 * w, WHITE)):
            a, b = halves(text)
            words(image, a, (x, 0.33 * h), 0.21 * h, fill, RED, shadow=BLACK, wide=min(side, 0.21 * h * len(a) * 0.95))
            words(image, b, (x, 0.68 * h), 0.21 * h, fill, RED, shadow=BLACK, wide=min(side, 0.21 * h * len(b) * 0.95))
    else:
        figure(Brush(image, w / 2, 0.515 * h, 0.68 * h))
        fit = lambda text: min(0.86 * w, 0.115 * h * len(text) * 0.95)
        words(image, above, (w / 2, 0.135 * h), 0.115 * h, YELLOW, RED, shadow=BLACK, wide=fit(above), arc=0.02 * h)
        words(image, below, (w / 2, 0.890 * h), 0.105 * h, WHITE, RED, shadow=BLACK, wide=fit(below))
    border(image, u, v, rim, line)
    out = Image.fromarray(np.clip(image, 0, 255).astype(np.uint8))
    return out.resize(size, Image.LANCZOS)


def halves(text):
    """Two lines of nearly the same length."""
    parts = text.split()
    cuts = [(" ".join(parts[:i]), " ".join(parts[i:])) for i in range(1, len(parts))]
    return min(cuts, key=lambda c: abs(len(c[0]) - len(c[1])))


def main():
    made = [(name, [picture(size, *rest) for size in (HIGH, LOW)]) for name, *rest in PICTURES]
    if sys.argv[1:]:
        sheet = Image.new("RGB", (3 * 680, 4 * 470))
        for i, (_, (high, low)) in enumerate(made):
            sheet.paste(high.resize((670, 460)), (i % 3 * 680, i // 3 * 470))
            sheet.paste(low.resize((670, 171)), (i % 3 * 680, 960 + i // 3 * 190))
        sheet.save(sys.argv[1])
        return
    FOLDER.mkdir(exist_ok=True)
    for name, pair in made:
        for picture_, shape in zip(pair, ("high", "low")):
            file = FOLDER / f"{name}_{shape}.webp"
            picture_.save(file, quality=90, method=6)
            settings = file.with_suffix(".webp.import")
            if not settings.exists():
                settings.write_text(SETTINGS)


if __name__ == "__main__":
    main()
