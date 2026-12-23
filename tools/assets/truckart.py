"""Paints the pictures on the cargo body of a truck, in the manner of the
tailgates on Java's north coast. The scene and the words are our own.

    python tools/assets/truckart.py FILE.webp   (a look at the sheet)
"""

import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont
from scipy.ndimage import zoom

FONTS = "/usr/share/fonts/truetype/dejavu/"
YELLOW, RED, WHITE, BLACK, NAVY, TEAL = (255, 205, 40), (196, 28, 20), (246, 240, 224), (16, 15, 18), (16, 26, 74), (22, 104, 108)
FINE = 2


def noise(shape, size, seed):
    """Smooth noise from 0 to 1."""
    rng = np.random.default_rng(seed)
    h, w = shape
    small = rng.random((int(h / size) + 4, int(w / size) + 4))
    big = zoom(small, size, order=3)[int(size) : int(size) + h, int(size) : int(size) + w]
    return np.clip(big, 0, 1)


def rough(shape, size, seed):
    return sum(noise(shape, size / 2**i, seed + i) * 0.5**i for i in range(4)) / 1.875


def blend(image, color, share):
    image += (np.asarray(color, float) - image) * np.clip(share, 0, 1)[..., None]


def words(image, text, center, size, fill, line, shadow=NAVY, font="DejaVuSerif-Bold.ttf", wide=None, arc=0.0):
    """Brush letters: lighter at the top, outlined, with a shadow. They are
    stretched to `wide` pixels and lifted in the middle by `arc`."""
    face = ImageFont.truetype(FONTS + font, 220)
    edge = 20
    l, t, r, b = face.getbbox(text)
    pad = 60
    box = (r - l + 2 * pad, b - t + 2 * pad)
    layers = []
    for stroke in (edge, 0):
        m = Image.new("L", box)
        ImageDraw.Draw(m).text((pad - l, pad - t), text, font=face, fill=255, stroke_width=stroke)
        layers.append(m)
    k = size / (b - t)
    target = (int((wide or (r - l) * k) * box[0] / (r - l)), int(box[1] * k))
    outer, inner = (np.array(m.resize(target, Image.LANCZOS), float) / 255 for m in layers)
    h, w = outer.shape
    x0, y0 = int(center[0] - w / 2), int(center[1] - h / 2)
    lift = (arc * (1 - (np.linspace(-1, 1, w)) ** 2)).astype(int)

    def put(mask, color, dx=0, dy=0):
        full = np.zeros(image.shape[:2])
        for i in range(w):
            x, y = x0 + i + dx, y0 - lift[i] + dy
            if 0 <= x < full.shape[1]:
                a, b2 = max(0, y), min(full.shape[0], y + h)
                full[a:b2, x] = mask[a - y : b2 - y, i]
        color = np.asarray(color, float)
        if color.ndim == 2:
            tone = np.linspace(0, 1, h)[:, None] * (color[1] - color[0]) + color[0]
            colors = np.zeros(image.shape)
            for i in range(w):
                x, y = x0 + i + dx, y0 - lift[i] + dy
                if 0 <= x < full.shape[1]:
                    a, b2 = max(0, y), min(full.shape[0], y + h)
                    colors[a:b2, x] = tone[a - y : b2 - y]
            image[:] = image + (colors - image) * full[..., None]
        else:
            blend(image, color, full)

    drop = max(3, int(size * 0.07))
    put(outer, shadow, drop, drop)
    put(outer, line)
    put(inner, (np.minimum(255, np.array(fill) * 1.12), np.array(fill) * 0.82))


def landscape(w, h):
    """Sunrise between two volcanoes, terraces, and a road that goes there."""
    y, x = np.mgrid[0:h, 0:w]
    u, v = x / w, y / h
    horizon = 0.56
    stops = [(0.0, (22, 38, 110)), (0.18, (58, 60, 150)), (0.34, (180, 78, 128)), (0.46, (244, 126, 62)), (0.56, (255, 214, 96)), (1.0, (255, 214, 96))]
    image = np.stack([np.interp(v, [s[0] for s in stops], [s[1][c] for s in stops]) for c in range(3)], -1)
    # Rays and the sun.
    sun = (0.50, 0.475)
    dx, dy = (u - sun[0]) * w / h, v - sun[1]
    away, angle = np.hypot(dx, dy), np.arctan2(dy, dx)
    rays = np.clip(np.sin(angle * 22) * 6 + 0.5, 0, 1)
    blend(image, (255, 222, 120), rays * np.clip(1 - away / 0.62, 0, 1) * 0.55)
    blend(image, (255, 236, 160), np.exp(-((away / 0.17) ** 2)) * 0.9)
    clouds = rough((h, w), h / 3.2, 4) * 0.55 + rough((h, w), h / 7, 9) * 0.45
    band = np.exp(-(((v - 0.22) / 0.10) ** 2)) + 0.8 * np.exp(-(((v - 0.40) / 0.045) ** 2))
    cover = np.clip((clouds + 0.12 * np.sin(v * 60 + 6 * clouds) - 0.50) * 7, 0, 1) * band
    blend(image, (255, 190, 150), cover * 0.75)
    blend(image, (120, 60, 120), np.clip(np.roll(cover, h // 80, 0) - cover, 0, 1) * 0.8)
    blend(image, (255, 247, 205), np.clip((0.105 - away) * h / 3, 0, 1))
    blend(image, (255, 190, 60), np.clip((0.105 - away) * h / 3, 0, 1) * np.clip(dy / 0.10 + 0.4, 0, 1) * 0.8)

    def mountain(peak, top, slope, dark, light, seed, snow=False):
        side = np.abs(u - peak) * w / h
        ridge = top + slope * side**0.80 + 0.035 * (rough((h, w), h / 9, seed) - 0.5)
        body = np.clip((v - ridge) * h / 3, 0, 1) * (v < horizon + 0.03)
        # Gullies run down from the crater; the side of the sun is lit.
        run = np.arctan2(u - peak, np.maximum(v - top + 0.05, 0.01))
        folds = 0.5 + 0.5 * np.sin(run * 26 + 7 * rough((h, w), h / 6, seed + 3))
        lit = np.clip(0.45 + (0.5 - peak) * np.sign(0.5 - peak) * 0 + (u - peak) * (1 if peak < 0.5 else -1) * 6, 0, 1)
        share = np.clip(lit * 0.75 + folds * 0.4 - 0.15, 0, 1)[..., None]
        image[:] = image + (np.array(dark) * (1 - share) + np.array(light) * share - image) * body[..., None]
        # Haze at the foot.
        blend(image, (250, 180, 110), body * np.clip((v - horizon + 0.14) / 0.16, 0, 1) * 0.55)

    mountain(0.215, 0.205, 0.62, (34, 44, 98), (190, 110, 120), 20)
    mountain(0.80, 0.265, 0.60, (28, 52, 104), (214, 128, 104), 31)
    # Smoke over the crater.
    puff = np.exp(-(((u - 0.225 - 0.35 * (0.20 - v)) / (0.018 + 0.16 * np.clip(0.21 - v, 0, 1))) ** 2)) * (v < 0.215) * np.clip((v - 0.03) * 12, 0, 1)
    blend(image, (236, 214, 214), puff * np.clip(rough((h, w), h / 14, 50) * 2.4 - 0.55, 0, 1))
    # Woods on the hills.
    for i, (level, tall, color) in enumerate((((0.545, 0.05, (30, 84, 84))), ((0.580, 0.055, (22, 92, 56))))):
        edge = level - tall * (noise((1, w), w / 5.3, 60 + i)[0] - 0.3) - 0.012 * noise((1, w), w / 70, 70 + i)[0]
        body = np.clip((v - edge) * h / 2, 0, 1)
        leaf = 0.75 + 0.6 * rough((h, w), h / 40, 80 + i)
        image[:] = image + (np.array(color) * leaf[..., None] - image) * body[..., None]
    # Terraces: steps that follow the slope, some of them under water.
    ground = np.clip((v - 0.60) / 0.40, 0, 1)
    level = (ground**0.72) * 7 + 0.9 * np.sin(u * 5.0 + 1.0) * (1 - 0.4 * ground) + 0.5 * np.sin(u * 11 + 3 * ground)
    step, part = np.floor(level), level % 1
    greens = np.array([(66, 150, 44), (124, 184, 52), (46, 124, 52), (168, 200, 70)])[step.astype(int) % 4]
    rows = 0.88 + 0.16 * np.sin(part * 34) * (part > 0.15)
    field = greens * (rows * (0.86 + 0.3 * rough((h, w), h / 24, 90)))[..., None]
    water = ((step % 3 == 1) & (part > 0.20))[..., None]
    mirror = np.stack([np.interp(part, [0.2, 1], [a, b]) for a, b in ((255, 150), (190, 120), (110, 150))], -1)
    field = np.where(water, mirror * 0.6 + field * 0.4, field)
    field = np.where((part < 0.13)[..., None], (58, 66, 30), field)
    image[:] = image + (field - image) * np.clip((v - 0.600 - 0.012 * np.sin(u * 9)) * h / 2, 0, 1)[..., None]
    # The road, with its dashes.
    t = np.clip((v - 0.585) / 0.415, 0, 1)
    middle = 0.50 + 0.16 * np.sin(t * 4.4 + 0.3) * (1 - t) ** 0.8 + 0.02 * t
    half = 0.004 + 0.165 * t**1.6
    side = np.abs(u - middle)
    on = np.clip((half - side) * w / 2, 0, 1) * (v > 0.590)
    blend(image, (150, 126, 90), np.clip((half * 1.16 + 0.002 - side) * w / 2, 0, 1) * (v > 0.590))
    asphalt = np.array((74, 74, 84)) * (0.9 + 0.2 * rough((h, w), h / 60, 95))[..., None]
    image[:] = image + (asphalt - image) * on[..., None]
    dash = (np.log(t + 0.05) * 7) % 1 < 0.55
    blend(image, WHITE, on * dash * np.clip((half * 0.045 + 0.0006 - side) * w / 2, 0, 1))
    blend(image, WHITE, on * np.clip((half * 0.04 - np.abs(side - half * 0.88)) * w / 2, 0, 1))
    return image


def palms(image, w, h):
    """Coconut palms, birds and a cup of coffee, drawn with a brush."""
    layer = Image.fromarray(np.clip(image, 0, 255).astype(np.uint8))
    d = ImageDraw.Draw(layer)
    rng = np.random.default_rng(3)
    for foot, top, lean, size in ((0.075, 0.42, 0.045, 0.17), (0.150, 0.52, -0.015, 0.12), (0.925, 0.40, -0.040, 0.18), (0.855, 0.535, 0.012, 0.11)):
        base = 0.90 if size > 0.15 else 0.74
        path = [((foot + lean * t**1.7) * w, (base + (top - base) * t) * h) for t in np.linspace(0, 1, 24)]
        for i, (a, b) in enumerate(zip(path, path[1:])):
            r = h * size * (0.052 - 0.024 * i / 24)
            d.line((a, b), fill=(66, 42, 26), width=int(2 * r))
            d.line(((a[0] + r * 0.3, a[1]), (b[0] + r * 0.3, b[1])), fill=(150, 96, 56), width=max(1, int(r * 0.6)))
        head = path[-1]
        for angle in np.linspace(-0.5, np.pi + 0.5, 11) + rng.normal(0, 0.06, 11):
            leaf = []
            for t in np.linspace(0, 1, 16):
                x = head[0] + np.cos(angle) * t * size * h
                y = head[1] - np.sin(angle) * t * size * h * 0.75 + t**2.2 * size * h * 0.62
                leaf.append((x, y))
            tone = (24, 92, 36) if np.cos(angle) * (0.5 - foot) < 0 else (70, 150, 40)
            for i, (a, b) in enumerate(zip(leaf, leaf[1:])):
                d.line((a, b), fill=tone, width=max(2, int(h * 0.004)))
                long = size * h * 0.17 * np.sin(np.pi * (i + 1.5) / 17) * (0.30 + 0.70 * abs(np.cos(angle)))
                d.line((a, (a[0] - long * 0.35 * np.cos(angle), a[1] + long)), fill=tone, width=max(2, int(h * 0.0055)))
        for k in range(4):
            c = (head[0] + (k - 1.5) * size * h * 0.05, head[1] + size * h * 0.05)
            r = size * h * 0.038
            d.ellipse((c[0] - r, c[1] - r, c[0] + r, c[1] + r), fill=(120, 74, 30))
    for x, y, s in ((0.40, 0.335, 0.016), (0.435, 0.30, 0.012), (0.63, 0.32, 0.015), (0.60, 0.355, 0.010)):
        for side in (-1, 1):
            d.line([(w * x + side * t * s * w, h * y - np.sin(t * 2.4) * s * w * 0.45) for t in np.linspace(0, 1, 8)], fill=(40, 28, 48), width=int(h * 0.004))
    return np.asarray(layer, float).copy()


def tailgate(w, h):
    image = landscape(w, h)
    image = palms(image, w, h)
    words(image, "BOLEH NYALIP", (w * 0.5, h * 0.155), h * 0.105, YELLOW, RED, wide=w * 0.76, arc=h * 0.045)
    words(image, "ASAL TRAKTIR KOPI", (w * 0.5, h * 0.880), h * 0.090, WHITE, RED, wide=w * 0.80)
    # Painted frame with a corner ornament.
    y, x = np.mgrid[0:h, 0:w]
    rim = np.minimum(np.minimum(x, w - 1 - x), np.minimum(y, h - 1 - y)) / h
    blend(image, RED, np.clip((0.026 - rim) * h / 2, 0, 1))
    blend(image, YELLOW, np.clip((0.005 - np.abs(rim - 0.026)) * h / 2, 0, 1))
    cx, cy = np.minimum(x, w - 1 - x) / h, np.minimum(y, h - 1 - y) / h
    for k in (0.055, 0.078, 0.101):
        blend(image, YELLOW, np.clip((0.0045 - np.abs(np.hypot(cx - 0.026, cy - 0.026) - k)) * h / 2, 0, 1))
    return image


def harbour(w, h):
    """A ferry leaves at full moon, between two lines of a joke."""
    y, x = np.mgrid[0:h, 0:w]
    u, v = x / h, y / h
    wide = w / h
    sea = 0.60
    stops = [(0.0, (8, 14, 52)), (0.35, (26, 44, 118)), (0.60, (120, 96, 160)), (1.0, (120, 96, 160))]
    image = np.stack([np.interp(v, [s[0] for s in stops], [s[1][c] for s in stops]) for c in range(3)], -1)
    rng = np.random.default_rng(12)
    for _ in range(150):
        sx, sy, r = rng.random() * wide, rng.random() * 0.5, 0.0022 + 0.004 * rng.random() ** 3
        a, b = int(sy * h), int(sx * h)
        cut = (slice(max(0, a - 12), a + 12), slice(max(0, b - 12), b + 12))
        blend(image[cut], (255, 246, 220), np.clip(1.4 - np.hypot(u[cut] - sx, v[cut] - sy) / r, 0, 1))
    clouds = np.clip((rough((h, w), h / 2.2, 14) - 0.52) * 5, 0, 1) * np.exp(-(((v - 0.40) / 0.14) ** 2))
    blend(image, (168, 140, 190), clouds * 0.65)
    moon = (0.62, 0.30)
    away = np.hypot(u - moon[0], v - moon[1])
    blend(image, (255, 236, 180), np.exp(-((away / 0.30) ** 2)) * 0.55)
    blend(image, (255, 243, 205), np.clip((0.165 - away) * h / 3, 0, 1))
    blend(image, (226, 198, 140), np.clip((0.165 - away) * h / 3, 0, 1) * np.clip((rough((h, w), h / 9, 33) - 0.52) * 6, 0, 1) * 0.7)
    # Hills on the other shore.
    for i, (level, tall, color) in enumerate(((0.60, 0.20, (46, 48, 112)), (0.605, 0.11, (20, 30, 72)))):
        edge = level - tall * np.clip(noise((1, w), h * 0.9, 40 + i)[0] - 0.25, 0, 1)
        blend(image, color, np.clip((v - edge) * h / 2, 0, 1))
    # Sea with the light of the moon on it.
    depth = np.clip((v - sea) / (1 - sea), 0, 1)
    waves = np.sin(depth**0.55 * 62 + 1.6 * np.sin(u * 9 + depth * 9) + 5 * rough((h, w), h / 4, 70))
    water = np.array((12, 62, 98)) * (1 - depth)[..., None] + np.array((6, 26, 58)) * depth[..., None]
    water = water + (np.array((74, 160, 186)) - water) * (np.clip(waves - 0.45, 0, 1) * 1.3)[..., None]
    path = np.exp(-(((u - moon[0]) / (0.10 + 0.22 * depth)) ** 2)) * np.clip(waves + 0.35, 0, 1)
    water = water + (np.array((255, 232, 170)) - water) * np.clip(path, 0, 1)[..., None]
    image[:] = image + (water - image) * np.clip((v - sea) * h / 2, 0, 1)[..., None]
    layer = Image.fromarray(np.clip(image, 0, 255).astype(np.uint8))
    d = ImageDraw.Draw(layer)
    at = lambda *points: [(px * h, py * h) for px, py in points]
    # The ferry, on the right.
    f = wide - 0.62
    d.polygon(at((f - 0.44, 0.545), (f + 0.40, 0.545), (f + 0.47, 0.50), (f + 0.40, 0.67), (f - 0.38, 0.67)), fill=(168, 30, 26))
    d.polygon(at((f - 0.42, 0.485), (f + 0.42, 0.485), (f + 0.41, 0.55), (f - 0.44, 0.55)), fill=(240, 236, 224))
    d.polygon(at((f - 0.34, 0.415), (f + 0.27, 0.415), (f + 0.30, 0.49), (f - 0.36, 0.49)), fill=(226, 222, 212))
    d.polygon(at((f + 0.05, 0.350), (f + 0.21, 0.350), (f + 0.25, 0.42), (f + 0.03, 0.42)), fill=(240, 236, 224))
    d.polygon(at((f - 0.22, 0.300), (f - 0.10, 0.300), (f - 0.08, 0.42), (f - 0.23, 0.42)), fill=(30, 96, 110))
    d.polygon(at((f - 0.22, 0.330), (f - 0.10, 0.330), (f - 0.095, 0.36), (f - 0.222, 0.36)), fill=YELLOW)
    for row, (level, first, last) in enumerate(((0.515, -0.38, 0.38), (0.450, -0.30, 0.25), (0.382, 0.08, 0.21))):
        for wx in np.arange(first, last, 0.052):
            d.rectangle((*at((f + wx, level - 0.013))[0], *at((f + wx + 0.030, level + 0.013))[0]), fill=(255, 214, 110))
    d.line(at((f - 0.46, 0.672), (f + 0.46, 0.672)), fill=(200, 230, 236), width=max(2, int(h * 0.012)))
    # A lighthouse on a rock, on the left.
    k = 0.21
    d.polygon(at((0.0, 0.62), (k - 0.10, 0.545), (k + 0.07, 0.555), (k + 0.17, 0.66), (0.0, 0.72)), fill=(26, 24, 40))
    for i in range(5):
        lo, hi = 0.56 - i * 0.068, 0.56 - (i + 1) * 0.068
        half = lambda q: 0.046 - 0.045 * (0.56 - q)
        d.polygon(at((k - half(lo), lo), (k + half(lo), lo), (k + half(hi), hi), (k - half(hi), hi)), fill=RED if i % 2 == 0 else WHITE)
    d.rectangle((*at((k - 0.026, 0.175))[0], *at((k + 0.026, 0.22))[0]), fill=(255, 224, 120))
    d.polygon(at((k - 0.040, 0.176), (k + 0.040, 0.176), (k, 0.130)), fill=(30, 30, 44))
    image = np.asarray(layer, float).copy()
    middle = w * 0.515
    words(image, "MUATAN BERAT", (middle, h * 0.27), h * 0.24, YELLOW, RED, wide=w * 0.44, arc=h * 0.05)
    words(image, "HATI TETAP RINGAN", (middle, h * 0.755), h * 0.20, WHITE, RED, wide=w * 0.56)
    rim = np.minimum(np.minimum(x, w - 1 - x), np.minimum(y, h - 1 - y)) / h
    blend(image, RED, np.clip((0.040 - rim) * h / 2, 0, 1))
    blend(image, YELLOW, np.clip((0.009 - np.abs(rim - 0.040)) * h / 2, 0, 1))
    return image


def ornament(w, h):
    """A band of diamonds between two rows of teeth."""
    y, x = np.mgrid[0:h, 0:w]
    v = y / h
    image = np.empty((h, w, 3))
    image[:] = TEAL
    k = h * 1.28
    u = (x % k) / k - 0.5
    d = np.abs(u) * 1.28 + np.abs(v - 0.5)
    soft = lambda a: np.clip(a * h / 2.5, 0, 1)
    for size, color in ((0.40, WHITE), (0.355, RED), (0.27, YELLOW), (0.20, TEAL), (0.13, WHITE), (0.06, RED)):
        blend(image, color, soft(size - d))
    # Small leaves between the diamonds.
    u2 = ((x + k / 2) % k) / k - 0.5
    for s in (-1, 1):
        leaf = np.hypot(u2 * 1.28 * 2.2, (v - 0.5 - s * 0.165) * 1.0) - 0.14
        blend(image, YELLOW, soft(-leaf))
        blend(image, RED, soft(-leaf - 0.05))
    teeth = np.abs(((x / h * 8) % 1) - 0.5) * 2
    for edge in (v, 1 - v):
        blend(image, YELLOW, soft(0.105 * teeth + 0.035 - edge))
        blend(image, RED, soft(0.030 - edge))
    return image


def banner(w, h, text="SANTAI TAPI SAMPAI"):
    y, x = np.mgrid[0:h, 0:w]
    image = np.empty((h, w, 3))
    image[:] = (18, 74, 92)
    blend(image, (8, 34, 58), y / h * 0.9)
    for side in (0, w):
        angle = np.arctan2(h * 1.0 - y, np.abs(x - side) + 1)
        rays = np.clip(np.sin(angle * 20) * 5 + 0.5, 0, 1)
        far = np.clip(1.15 - np.hypot(x - side, y - h) / (h * 1.5), 0, 1)
        blend(image, YELLOW, rays * np.clip(far * 3, 0, 1))
        blend(image, RED, np.clip((h * 0.42 - np.hypot(x - side, y - h)) / 2, 0, 1))
        blend(image, YELLOW, np.clip((h * 0.03 - np.abs(np.hypot(x - side, y - h) - h * 0.42)) / 2, 0, 1))
    words(image, text, (w * 0.5, h * 0.50), h * 0.44, YELLOW, RED, shadow=BLACK, wide=w * 0.66)
    rim = np.minimum(np.minimum(x, w - 1 - x), np.minimum(y, h - 1 - y)) / h
    blend(image, YELLOW, np.clip((0.045 - rim) * h / 2, 0, 1) * np.clip((rim - 0.015) * h / 2, 0, 1))
    return image


def flap(w, h, text):
    image = np.empty((h, w, 3))
    image[:] = (20, 20, 22)
    y, x = np.mgrid[0:h, 0:w]
    u, v = x / w, y / h
    ridge = np.minimum(0.26 + np.abs(u - 0.38) * 0.75, 0.34 + np.abs(u - 0.70) * 0.70)
    blend(image, WHITE, np.clip((0.013 - np.abs(v - ridge)) * h / 2, 0, 1) * (v < 0.54) * (np.abs(u - 0.5) < 0.445))
    blend(image, YELLOW, np.clip((0.075 - np.hypot(u - 0.56, (v - 0.25) * h / w)) * w / 2, 0, 1) * (v < ridge))
    words(image, text, (w * 0.5, h * 0.72), h * 0.16, WHITE, (20, 20, 22), shadow=(20, 20, 22), font="DejaVuSans-Bold.ttf", wide=w * 0.78)
    rim = np.minimum(np.minimum(u, 1 - u), np.minimum(v, 1 - v) * h / w)
    blend(image, WHITE, np.clip((0.010 - np.abs(rim - 0.05)) * w / 2, 0, 1))
    return image


def flaps(area, left, right):
    """Places for the sheet: the rubber behind the wheels of both sides."""
    a, b, c, d = area
    half = (a + c) // 2
    return [((a, b, half, d), lambda w, h: flap(w, h, left)), ((half, b, c, d), lambda w, h: flap(w, h, right))]


def tape(w, h):
    y, x = np.mgrid[0:h, 0:w]
    image = np.empty((h, w, 3))
    image[:] = np.where(((x // (w / 10)) % 2 == 0)[..., None], (206, 20, 18), (238, 238, 232))
    weave = np.minimum(np.abs((x + y * 0.58) % 26 - 13), np.abs((x - y * 0.58) % 26 - 13))
    return image * (0.88 + 0.12 * np.clip(weave / 2, 0, 1))[..., None]


def sheet(size, places):
    """places: (left, top, right, bottom) in pixels -> painter(width, height)."""
    out = Image.new("RGB", (size, size), (110, 100, 80))
    for (a, b, c, d), painter in places:
        # Painted larger and out over the edge, so nothing bleeds in from afar.
        image = painter((c - a) * FINE, (d - b) * FINE)
        im = Image.fromarray(np.clip(image, 0, 255).astype(np.uint8)).resize((c - a, d - b), Image.LANCZOS)
        out.paste(im.resize((c - a + 12, d - b + 12)), (a - 6, b - 6))
        out.paste(im, (a, b))
    # A brush leaves no edge as sharp as a pixel.
    return out.filter(ImageFilter.GaussianBlur(0.6))


SETTINGS = '[remap]\n\nimporter="texture"\ntype="CompressedTexture2D"\n\n[params]\n\ncompress/mode=2\ncompress/high_quality=true\nmipmaps/generate=true\ndetect_3d/compress_to=0\n'


def save(folder, size, places):
    sheet(size, places).save(folder / "art.webp", quality=92, method=6)
    settings = folder / "art.webp.import"
    if not settings.exists():
        settings.write_text(SETTINGS)


if __name__ == "__main__":
    sheet(1536, [((0, 0, 1536, 1060), tailgate), ((0, 1080, 1536, 1464), harbour)]).save(sys.argv[1])
