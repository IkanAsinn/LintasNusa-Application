"""Models "Raizan", a fictional mid-size SUV with a cabin.

usage: python tools/assets/make_car.py [mask|plate|seats]   (needs bpy, numpy, scipy, scikit-image)
Writes model.glb of godot/assets/cars/raizan, or with `mask` its mask.webp, and
plate, dials and beam of godot/assets/car. The shape is our own
and copies no real car. Axes are those of the game: x right, y up, z back, with
the centre of mass at the origin and the ground at about y = -0.68.

The body is one smooth surface. Windows, lamps, shut lines and black trim are
not modelled into it but painted as distances into mask.webp, seen from the
side, front, back and top, and cut out by the shader.
"""

import pathlib
import sys
import types

import bpy
import numpy as np
from PIL import Image, ImageDraw, ImageFont
from scipy.ndimage import distance_transform_edt

from sdf import *

# What all cars share, and what is only for this one.
OUT = pathlib.Path(__file__).resolve().parents[2] / "godot/assets/car"
CAR = OUT.parent / "cars/raizan"
FRONT, REAR, HUB = -1.32, 1.43, -0.27
ARCH = 0.455


def smoothstep(a, b, v):
    t = np.clip((v - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


# --- Body ------------------------------------------------------------------


def body(p):
    x, y, z = np.abs(p[:, 0]), p[:, 1], p[:, 2]
    side = 0.900 - 0.060 * np.maximum(0, (y - 0.02) / 0.42) ** 2 - 0.035 * np.maximum(0, (0.02 - y) / 0.42) ** 2
    side -= 0.055 * np.maximum(0, (-z - 1.45) / 0.8) ** 2 + 0.040 * np.maximum(0, (z - 1.5) / 0.8) ** 2
    # A soft crease along the doors, and wide shoulders over the wheels.
    side -= 0.014 * smoothstep(0.02, 0.15, y) * smoothstep(0.27, 0.17, y) * smoothstep(-0.95, -0.5, z) * smoothstep(1.15, 0.8, z)
    for axle in (FRONT, REAR):
        reach = np.hypot(z - axle, y - HUB)
        side += 0.016 * np.exp(-(((z - axle) / 0.40) ** 2)) * smoothstep(0.42, 0.1, y)
        side += 0.026 * smoothstep(0.530, 0.505, reach)
    bonnet = 0.415 - 0.085 * np.maximum(0, (-0.95 - z) / 1.30) ** 1.8 - 0.050 * (x / 0.85) ** 2.5
    bonnet += 0.016 * smoothstep(0.56, 0.47, x + 0.05 * (z + 1.6))
    belt = 0.435 + 0.018 * (z - 0.4)
    top = np.where(z < -0.95, bonnet, belt + (bonnet - belt) * smoothstep(-0.75, -0.95, z))
    nose = 2.265 - 0.115 * (x / 0.9) ** 2.6 - 0.16 * np.maximum(0, y - 0.06) ** 1.6 - 0.10 * np.maximum(0, -0.10 - y)
    tail = 2.235 - 0.070 * (x / 0.9) ** 3 - 0.10 * np.maximum(0, y - 0.10) - 0.10 * np.maximum(0, -0.12 - y)
    floor = -0.40 + 0.15 * smoothstep(-1.80, -2.25, z) + 0.13 * smoothstep(1.90, 2.25, z)
    low = smooth_max(x - side, y - top, 0.055)
    ends = smooth_max(-z - nose, z - tail, 0.02)
    low = smooth_max(low, ends, 0.13)
    low = smooth_max(low, floor - y, 0.05)

    rise = np.maximum(0, y - 0.42)
    glass_side = 0.838 - 0.05 * rise - 0.30 * rise**1.8 - 0.030 * np.maximum(0, (z - 1.2) / 0.9) ** 2
    screen = (0.80 * (y - 0.405) - 0.64 * (z + 1.015 - 0.115 * (x / 0.7) ** 2)) / 1.0245
    roof = y - (1.085 - 0.045 * ((z - 0.55) / 1.3) ** 2 - 0.035 * (x / 0.6) ** 2.4)
    back = (z - (2.085 - 0.24 * rise - 0.050 * (x / 0.7) ** 2.6)) / 1.03
    high = smooth_max(x - glass_side, roof, 0.085)
    high = smooth_max(high, smooth_max(screen, back, 0.02), 0.060)
    high = smooth_max(high, 0.10 - y, 0.02)
    out = smooth_min(low, high, 0.022)

    # Bumpers stand out a little, and a lip ends the roof.
    front = box((0, -0.185, -2.13), (0.80, 0.105, 0.150), 0.06)(p)
    rear = box((0, -0.175, 2.12), (0.80, 0.095, 0.135), 0.05)(p)
    out = smooth_min(out, smooth_min(front, rear, 0.01), 0.05)
    lip = box((0, 1.035, 1.955), (0.56, 0.020, 0.125), 0.018, turn=0.10)(p)
    return smooth_min(out, lip, 0.03)


def surface(axis, sign, a, b, start=2.6):
    """Where a line along an axis meets the body: at (a, b) in the other two."""
    lo, hi = 0.0, start
    others = [i for i in range(3) if i != axis]
    if axis == 1:
        lo = -0.2
    for _ in range(40):
        middle = (lo + hi) / 2
        p = np.zeros((1, 3))
        p[0, axis], p[0, others[0]], p[0, others[1]] = sign * middle, a, b
        if body(p)[0] < 0:
            lo = middle
        else:
            hi = middle
    return sign * lo


def many(surface):
    """The same for arrays."""
    def along(axis, sign, a, b):
        a, b = np.broadcast_arrays(np.asarray(a, float), np.asarray(b, float))
        out = np.reshape([surface(axis, sign, u, v) for u, v in zip(a.ravel(), b.ravel())], a.shape)
        return out if out.shape else float(out)

    return along


# How far the tall pipes lean back for every metre up, and how high they go.
LEAN, TALL = 0.20, 1.15


def seats(surface, half, roof, wing, nose, tail, cab_end, end):
    """Where the extras of the garage touch a car, in the axes of the game: heights
    of its top every 0.1 m at four widths, the line of its chin, and room on the
    roof. roof, wing and tail are (y, z); behind cab_end the top is as high as the wing."""
    wide = half / 0.90
    from_z = round(roof[1] - 0.6, 1)
    count = int(np.floor((end - from_z) / 0.1)) + 1
    zs = from_z + 0.1 * np.arange(count)
    top = surface(1, 1, *np.meshgrid(np.array((0.0, 0.2, 0.4, 0.6)) * wide, zs))
    top[zs > cab_end - 0.02] = wing[0]
    top = np.maximum(top, top[:, :1] - 0.15)
    # Of the box on the roof: how long it can be, and how far it moves.
    lie = zs[(top[:, 0] > roof[0] - 0.045) & (zs < cab_end)]
    long = min(1.0, max(0.6, (lie[-1] - lie[0]) / 1.76))
    room = max(0.0, (lie[-1] - lie[0]) / 2 - 0.88 * long)
    middle = (lie[0] + lie[-1]) / 2
    middle += min(room, max(-room, roof[1] + 0.32 - middle))
    # The lip hangs under the chin, and ends where the flank begins.
    low = float(surface(1, -1, 0.0, nose + 0.12))
    flank = float(surface(0, 1, low + 0.06, nose + 0.33))
    chin = surface(2, -1, np.linspace(0, 0.84, 7) * flank / 0.88, low + 0.05) - nose
    for i in range(1, 7):
        chin[i] = min(max(chin[i], chin[i - 1]), chin[i - 1] + 0.12)
    # Pipes that lean back from the tail clear the body everywhere.
    ups = np.linspace(0.05, TALL, 23)
    back = surface(2, 1, 0.45 * wide, tail[0] + ups)
    behind = np.isfinite(back) & (back > 0.5)
    rear = (back - LEAN * ups)[behind].max() if behind.any() else tail[1]
    return {
        "top_from": from_z,
        "top": np.round(top, 3).tolist(),
        "chin": np.round(chin, 3).tolist(),
        "chin_low": round(low, 3),
        "chin_wide": round(flank / 0.88, 3),
        "load": [round(float(middle - 0.32 - roof[1]), 3), round(float(long), 3)],
        "rear": round(float(rear - tail[1]), 3),
    }


# --- Mask ------------------------------------------------------------------

SIZE = 2048
SCALE = SIZE / 4.8
LOW = -0.5
# Painted at three times the size, so the distances have no jagged steps.
FINE = 3
RANGE = 0.04


class View:
    """One flat view of the car. Coordinates are metres from its corner."""

    def __init__(self, u0, width, v0, height):
        self.u0, self.v0 = u0, v0
        self.shape = (round(height * SCALE), round(width * SCALE))
        self.glass = np.full(self.fine(), 1.0)
        self.trim = np.full(self.fine(), 1.0)
        self.cut = np.full(self.fine(), 1.0)
        self.seam = np.full(self.fine(), 1.0)

    def fine(self):
        return self.shape[0] * FINE, self.shape[1] * FINE

    def pixels(self, points):
        k = SCALE * FINE
        return [((u - self.u0) * k, self.shape[0] * FINE - (v - self.v0) * k) for u, v in points]

    def signed(self, inside):
        d = distance_transform_edt(~inside) - distance_transform_edt(inside)
        return d / (SCALE * FINE)

    def polygon(self, points, r=0.0):
        im = Image.new("1", self.fine()[::-1])
        ImageDraw.Draw(im).polygon(self.pixels(points), fill=1)
        d = self.signed(np.array(im))
        return self.signed(d < -r) - r if r else d

    def circle(self, u, v, radius):
        im = np.indices(self.fine()).astype(np.float32)
        (cu, cv), = self.pixels([(u, v)])
        return (np.hypot(im[1] - cu, im[0] - cv) / (SCALE * FINE)) - radius

    def line(self, *points, r=0.0):
        im = Image.new("1", self.fine()[::-1])
        ImageDraw.Draw(im).line(self.pixels(points), fill=1)
        self.seam = np.minimum(self.seam, distance_transform_edt(~np.array(im)) / (SCALE * FINE))

    def outline(self, points, r):
        """Shut line all around a panel."""
        self.seam = np.minimum(self.seam, np.abs(self.polygon(points, r)))

    def add(self, name, d):
        setattr(self, name, np.minimum(getattr(self, name), d))

    def pack(self):
        def shrink(a):
            h, w = self.shape
            return a.reshape(h, FINE, w, FINE).mean((1, 3))

        signed = [np.clip(0.5 + shrink(a) / (2 * RANGE), 0, 1) for a in (self.glass, self.trim)]
        seam = np.clip(shrink(self.seam) / RANGE, 0, 1)
        cut = np.clip(0.5 + shrink(self.cut) / (2 * RANGE), 0, 1)
        return (np.stack([*signed, seam, cut], -1) * 255 + 0.5).astype(np.uint8)


def side_view():
    v = View(-2.4, 4.8, LOW, 1.8)
    panes = [
        [(-0.74, 0.475), (-0.70, 0.53), (-0.17, 0.955), (0.355, 0.985), (0.355, 0.475)],
        [(0.455, 0.475), (0.455, 0.985), (1.27, 0.965), (1.27, 0.475)],
        [(1.36, 0.475), (1.36, 0.96), (1.72, 0.935), (1.90, 0.52), (1.88, 0.475)],
    ]
    for pane in panes:
        v.add("glass", v.polygon(pane, 0.028))
    band = [(-0.84, 0.450), (-0.80, 0.54), (-0.20, 0.99), (0.5, 1.015), (1.74, 0.97), (1.94, 0.52), (1.92, 0.450)]
    v.add("trim", v.polygon(band, 0.02))
    for axle in (FRONT, REAR):
        v.add("cut", v.circle(axle, HUB, ARCH))
        v.add("trim", v.circle(axle, HUB, 0.520))
    v.add("trim", v.polygon([(-1.5, -0.6), (-1.5, -0.235), (1.5, -0.235), (1.5, -0.6)]))
    v.add("trim", v.polygon([(-2.5, -0.6), (-2.5, -0.175), (-1.7, -0.165), (-1.7, -0.6)]))
    v.add("trim", v.polygon([(2.5, -0.6), (2.5, -0.165), (1.8, -0.155), (1.8, -0.6)]))
    # Lamps wrap around the corners.
    v.add("glass", v.polygon([(-2.5, 0.090), (-2.5, 0.235), (-2.00, 0.255), (-2.03, 0.17), (-2.11, 0.09)], 0.012))
    v.add("glass", v.polygon([(2.5, 0.10), (2.5, 0.395), (2.10, 0.395), (2.06, 0.30), (2.05, 0.17), (2.12, 0.10)], 0.012))
    # Doors.
    v.line((-0.80, 0.45), (-0.765, 0.30), (-0.755, 0.05), (-0.70, -0.14), (-0.62, -0.225), (0.98, -0.225))
    v.line((0.405, 1.0), (0.405, -0.225))
    angles = np.radians(np.linspace(196, 118, 12))
    v.line((0.88, -0.225), *[(REAR + 0.565 * np.cos(a), HUB + 0.565 * np.sin(a)) for a in angles], (1.305, 0.47), (1.315, 0.99))
    # Bumpers and fuel flap.
    v.line((-1.835, -0.16), (-1.90, 0.02), (-2.10, 0.075), (-2.4, 0.075))
    v.line((1.955, -0.16), (2.02, 0.02), (2.12, 0.075), (2.4, 0.075))
    v.line((-1.00, 0.36), (-0.90, 0.40), (-0.80, 0.45))
    v.outline([(1.66, 0.13), (1.66, 0.29), (1.84, 0.29), (1.84, 0.13)], 0.03)
    return v


def front_view():
    v = View(0, 1, LOW, 1.8)
    v.add("glass", v.polygon([(0.475, 0.115), (0.50, 0.215), (1.1, 0.238), (1.1, 0.090), (0.62, 0.090)], 0.012))
    v.add("trim", v.polygon([(-0.5, -0.045), (-0.5, 0.205), (0.445, 0.205), (0.42, 0.06), (0.36, -0.045)], 0.02))
    v.add("trim", v.polygon([(-1.1, -0.6), (-1.1, -0.165), (0.46, -0.165), (0.54, -0.105), (0.80, -0.085), (1.1, -0.165), (1.1, -0.6)], 0.015))
    v.line((0, 0.248), (0.60, 0.252), (1.0, 0.262))
    return v


def rear_view():
    v = View(0, 1, LOW, 1.8)
    v.add("glass", v.polygon([(-0.5, 0.530), (0.665, 0.530), (0.560, 0.930), (0.45, 0.945), (-0.5, 0.955)], 0.035))
    v.add("trim", v.polygon([(-0.5, 0.500), (0.705, 0.500), (0.585, 0.965), (-0.5, 0.985)], 0.03))
    v.add("glass", v.polygon([(0.560, 0.10), (0.590, 0.215), (0.735, 0.235), (0.735, 0.395), (1.1, 0.395), (1.1, 0.10)], 0.012))
    v.add("trim", v.polygon([(-0.4, 0.045), (-0.4, 0.215), (0.300, 0.215), (0.300, 0.045)], 0.02))
    v.add("trim", v.polygon([(-1.1, -0.6), (-1.1, -0.155), (1.1, -0.155), (1.1, -0.6)]))
    v.line((-0.1, -0.03), (0.60, -0.03), (0.700, 0.05), (0.718, 0.42), (0.725, 0.50), (0.60, 0.99))
    v.line((0.70, 0.075), (1.1, 0.075))
    return v


def top_view():
    """u runs back along the car, v to the right."""
    v = View(-2.4, 4.8, 0, 1)
    bend = lambda x, z: z + 0.115 * (x / 0.7) ** 2
    xs = np.linspace(0, 0.70, 8)
    v.add("glass", v.polygon([(-0.945, -0.5), *[(bend(x, -0.945), x) for x in xs], *[(bend(x * 0.80, -0.285), x * 0.80) for x in xs[::-1]], (-0.285, -0.5)], 0.02))
    v.add("trim", v.polygon([(-1.075, -0.5), *[(bend(x * 1.08, -1.06), x * 1.08) for x in xs], *[(bend(x * 0.83, -0.255), x * 0.83) for x in xs[::-1]], (-0.255, -0.5)], 0.01))
    v.line(*[(bend(x * 1.05, -1.085), x * 1.05) for x in xs], (-1.6, 0.765), (-2.02, 0.730), (-2.14, 0.66))
    return v


def paint_mask():
    sheet = np.full((SIZE, SIZE, 4), 255, np.uint8)
    for view, row, column in ((side_view(), 0, 0), (front_view(), 768, 0), (rear_view(), 768, 427), (top_view(), 1536, 0)):
        a = view.pack()
        sheet[row : row + a.shape[0], column : column + a.shape[1]] = a
    Image.fromarray(sheet, "RGBA").save(CAR / "mask.webp", lossless=True, exact=True)


def paint_plate():
    im = Image.new("RGB", (860, 270), (228, 228, 222))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((8, 8, 851, 261), 22, outline=(24, 24, 24), width=7)
    font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 104)
    # LN is no Indonesian registration area.
    d.text((430, 112), "LN 2026 NUS", font=font, fill=(18, 18, 18), anchor="mm")
    small = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 44)
    d.text((430, 226), "CONTOH", font=small, fill=(18, 18, 18), anchor="mm")
    im.save(OUT / "plate.webp", lossless=True)
    paint_plate_letters()


def paint_plate_letters():
    """An empty plate, and the letters for the numbers that players write. The
    game puts them together in crates/game/src/plate.rs."""
    cell, row, letters = 112, 7, "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
    im = Image.new("RGBA", (860, 270 + cell * -(-len(letters) // row)), (18, 18, 18, 0))
    d = ImageDraw.Draw(im)
    d.rectangle((0, 0, 859, 269), fill=(228, 228, 222, 255))
    d.rounded_rectangle((8, 8, 851, 261), 22, outline=(24, 24, 24, 255), width=7)
    font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 104)
    small = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 44)
    # Month and year, as below the number of real ones.
    d.text((430, 226), "12 · 31", font=small, fill=(18, 18, 18, 255), anchor="mm")
    for i, c in enumerate(letters):
        x, y = (i % row + 0.5) * cell, 270 + (i // row + 0.5) * cell
        d.text((x, y), c, font=font, fill=(18, 18, 18, 255), anchor="mm")
    im.save(OUT.parents[2] / "crates/game/assets/plate_letters.webp", lossless=True, exact=True)


def paint_plates():
    """Numbers for other vehicles, 4 by 8. The last two rows are yellow, for
    trucks and buses."""
    sheet = Image.new("RGB", (1720, 1080))
    font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 52)
    small = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 22)
    random = np.random.default_rng(4)
    for i in range(32):
        back = (228, 228, 222) if i < 24 else (222, 160, 20)
        im = Image.new("RGB", (430, 135), back)
        d = ImageDraw.Draw(im)
        d.rounded_rectangle((4, 4, 425, 130), 11, outline=(24, 24, 24), width=4)
        letters = "".join(random.choice(list("BCDFGHJKLRTWXZ"), random.integers(2, 4)))
        d.text((215, 56), f"LN {random.integers(1000, 9999)} {letters}", font=font, fill=(18, 18, 18), anchor="mm")
        month, year = random.integers(1, 13), random.integers(27, 32)
        d.text((215, 113), f"{month:02}.{year}", font=small, fill=(18, 18, 18), anchor="mm")
        sheet.paste(im, (i % 4 * 430, i // 4 * 135))
    sheet.save(OUT / "plates.webp", lossless=True)


def paint_dials(name="dials", top_speed=180, top_rpm=5):
    """Speed on the left, engine speed on the right. White on black; the shader
    adds needles and light."""
    big = Image.new("L", (4096, 1404))
    d = ImageDraw.Draw(big)
    font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 104)
    small = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 74)
    for cx, top, step, per, unit in ((1050, top_speed, 40 if top_speed > 260 else 20, 2, "km/j"), (3046, top_rpm, 2 if top_rpm > 12 else 1, 2, "x1000 rpm")):
        d.ellipse((cx - 640, 62, cx + 640, 1342), outline=120, width=9)
        count = top // step * per
        for i in range(count + 1):
            a = np.radians(225 - 270 * i / count)
            c, s = np.cos(a), -np.sin(a)
            long = i % per == 0
            r = 520 if long else 560
            d.line((cx + c * r, 702 + s * r, cx + c * 610, 702 + s * 610), fill=255, width=20 if long else 10)
            if long:
                d.text((cx + c * 420, 702 + s * 420), str(i // per * step), font=font, fill=255, anchor="mm")
        d.text((cx, 1010), unit, font=small, fill=190, anchor="mm")
    big.resize((1024, 351), Image.LANCZOS).save(OUT / f"{name}.webp", lossless=True)


def paint_beam():
    """Dipped headlamps for driving on the left: a sharp upper edge that rises
    towards the left verge and spares oncoming drivers on the right."""
    v, u = np.mgrid[1:-1:512j, -1:1:512j]
    edge = np.where(u < 0, -u * 0.26, 0.0) - 0.01
    below = smoothstep(0.02, -0.03, v - edge)
    hot = np.exp(-((u / 0.42) ** 2) - ((v - edge + 0.06) / 0.16) ** 2)
    wide = np.exp(-((u / 0.75) ** 2) - ((v + 0.22) / 0.42) ** 2)
    light = below * (hot + 0.42 * wide) + 0.012 * np.exp(-(u**2 + v**2) / 0.5)
    light *= smoothstep(1.0, 0.8, np.hypot(u, v))
    Image.fromarray((np.clip(light, 0, 1) ** (1 / 2.2) * 255).astype(np.uint8)).convert("RGB").save(OUT / "beam.webp", lossless=True)


# --- Parts -----------------------------------------------------------------

BLACK, DARK, SOFT, GREY, LIGHT = (0.030,) * 3, (0.055, 0.055, 0.058), (0.10, 0.10, 0.105), (0.20, 0.20, 0.205), (0.52, 0.51, 0.49)
LEATHER, CHROME, ALLOY = (0.125, 0.095, 0.075), (0.80, 0.80, 0.81), (0.62, 0.63, 0.65)
RUBBER = (0.028, 0.028, 0.030)


def mirrored(f):
    """The same shape on both sides."""

    def g(p):
        q = p.copy()
        q[:, 0] = np.abs(q[:, 0])
        return f(q)

    return g


class Part:
    """Shapes that become one mesh. Colours are linear."""

    def __init__(self, name):
        self.name = name
        self.points, self.faces, self.normals, self.colors, self.finish, self.uvs = [], [], [], [], [], []
        self.count = 0

    def add(self, f, low, high, cell, triangles, color=(1, 1, 1), rough=0.7, metal=0.0, inwards=False, above=None):
        p, t, n = mesh(f, low, high, cell, triangles, inwards)
        if above is not None:
            t = t[p[t][:, :, 1].mean(1) > above]
        self.raw(p, t, n, color, rough, metal)
        return self

    def raw(self, p, t, n, color=(1, 1, 1), rough=0.7, metal=0.0, uv=None):
        self.uvs.append(np.zeros((len(p), 2)) if uv is None else np.array(uv, float))
        self.points.append(p)
        self.faces.append(np.array(t) + self.count)
        self.normals.append(n)
        self.colors.append(np.broadcast_to((*color, 1.0), (len(p), 4)))
        # The exporter turns v upside down.
        self.finish.append(np.broadcast_to((rough, 1 - metal), (len(p), 2)))
        self.count += len(p)

    def make(self, pivot=(0, 0, 0)):
        turn = lambda a: np.stack([a[:, 0], -a[:, 2], a[:, 1]], 1)
        p = turn(np.concatenate(self.points) - np.array(pivot))
        n = turn(np.concatenate(self.normals))
        faces = np.concatenate(self.faces)
        m = bpy.data.meshes.new(self.name)
        m.from_pydata(p.tolist(), [], faces.tolist())
        m.polygons.foreach_set("use_smooth", np.ones(len(m.polygons), bool))
        loops = np.empty(len(m.loops), np.int64)
        m.loops.foreach_get("vertex_index", loops)
        m.uv_layers.new(name="UVMap").data.foreach_set("uv", np.concatenate(self.uvs)[loops].ravel())
        m.uv_layers.new(name="UV2").data.foreach_set("uv", np.concatenate(self.finish)[loops].ravel())
        m.color_attributes.new("Color", "FLOAT_COLOR", "POINT").data.foreach_set("color", np.concatenate(self.colors).ravel())
        m.normals_split_custom_set_from_vertices(n.tolist())
        o = bpy.data.objects.new(self.name, m)
        o.location = turn(np.array([pivot], float))[0]
        bpy.context.scene.collection.objects.link(o)
        print(f"{self.name}: {len(faces)} triangles")


ALL = ((-1.02, -0.48, -2.42), (1.02, 1.16, 2.40))


def wheel():
    r, half = 0.37, 0.125
    tyre = Part("Wheel")

    def rubber(p):
        a = np.arctan2(p[:, 2], p[:, 1])
        rho, x = np.hypot(p[:, 1], p[:, 2]), p[:, 0]
        d = cylinder((0, 0, 0), 0, r, half, 0.035)(p)
        bulge = 0.006 * np.exp(-(((rho - 0.31) / 0.03) ** 2))
        d = d - bulge
        d = smooth_max(d, 0.262 - rho, 0.008)
        # Grooves around the tyre, and blocks along both shoulders.
        groove = np.minimum(np.abs(np.abs(x) - 0.030), np.abs(np.abs(x) - 0.072)) - 0.0045
        step = 2 * np.pi / 60
        cross = (np.abs((a + np.sign(x) * step / 4) % step - step / 2)) * rho - 0.004
        cross = np.maximum(cross, 0.080 - np.abs(x))
        zig = np.abs((a + x * 1.6) % step - step / 2) * rho - 0.0025
        zig = np.maximum(zig, np.abs(x) - 0.070)
        cut = np.maximum(np.minimum(np.minimum(groove, cross), zig), r - 0.009 - rho)
        return np.maximum(d, -cut)

    size = ((-0.14, -0.38, -0.38), (0.14, 0.38, 0.38))
    tyre.add(rubber, *size, 0.0055, 9000, RUBBER, 0.88)

    def rim(p):
        rho, x = np.hypot(p[:, 1], p[:, 2]), p[:, 0]
        shell = np.maximum(np.abs(rho - 0.257) - 0.007, np.abs(x) - 0.112)
        lip = np.hypot(rho - 0.262, x - 0.110) - 0.010
        step = 2 * np.pi / 6
        a = (np.arctan2(p[:, 2], p[:, 1]) + np.pi) % step - step / 2
        face = 0.088 - 0.055 * np.clip(1 - rho / 0.25, 0, 1) ** 1.5
        width = 0.017 + 0.010 * rho / 0.25
        fork = np.abs(np.abs(a) * rho - 0.040 * smoothstep(0.05, 0.24, rho)) - width
        spokes = smooth_max(fork, np.abs(x - face) - 0.016, 0.010)
        spokes = smooth_max(spokes, rho - 0.258, 0.004)
        hub = cylinder((0.050, 0, 0), 0, 0.066, 0.030, 0.010)(p)
        return np.minimum(np.minimum(shell, lip), smooth_min(spokes, hub, 0.015))

    tyre.add(rim, *size, 0.0055, 8500, ALLOY, 0.26, 0.85)
    tyre.add(cylinder((0.086, 0, 0), 0, 0.032, 0.006), (0.05, -0.05, -0.05), (0.11, 0.05, 0.05), 0.004, 260, BLACK, 0.3)
    bolts = [cylinder((0.078, 0.050 * np.cos(a), 0.050 * np.sin(a)), 0, 0.009, 0.010, 0.002) for a in np.radians(np.arange(30, 390, 60))]
    tyre.add(union(*bolts), (0.05, -0.08, -0.08), (0.11, 0.08, 0.08), 0.003, 700, CHROME, 0.3, 1.0)
    disc = minus(cylinder((0.0, 0, 0), 0, 0.168, 0.012), cylinder((0, 0, 0), 0, 0.075, 0.05))
    tyre.add(disc, (-0.03, -0.18, -0.18), (0.03, 0.18, 0.18), 0.008, 700, (0.42, 0.41, 0.40), 0.35, 0.9)
    tyre.make()


def outside():
    """Everything fixed to the outside except lamps."""
    o = Part("Outside")
    # Wheel wells and floor.
    for axle in (FRONT, REAR):
        well = cylinder((0.71, HUB, axle), 0, ARCH + 0.035, 0.235, 0.03)
        o.add(mirrored(well), (-0.98, -0.80, axle - 0.52), (0.98, 0.26, axle + 0.52), 0.025, 5000, BLACK, 0.95, inwards=True, above=-0.27)
    floor = lambda p: smooth_max(body(p) + 0.03, p[:, 1] + 0.30, 0.02)
    wells = mirrored(union(*[cylinder((0.80, HUB, a), 0, ARCH + 0.02, 0.34) for a in (FRONT, REAR)]))
    o.add(minus(floor, wells), ALL[0], (1.02, -0.2, 2.4), 0.035, 1800, BLACK, 0.95)
    axles = [capsule((-0.60, HUB - 0.03, a), (0.60, HUB - 0.03, a), 0.045) for a in (FRONT, REAR)]
    o.add(union(*axles, box((0, HUB - 0.03, REAR), (0.14, 0.13, 0.15), 0.06), capsule((0.45, -0.36, 0.2), (0.45, -0.36, 2.10), 0.032)),
          (-0.7, -0.5, -1.6), (0.7, -0.05, 2.2), 0.018, 1400, DARK, 0.8)
    # Side steps and roof rails.
    step = box((0.885, -0.335, 0.05), (0.055, 0.022, 0.80), 0.018)
    rail = union(capsule((0.600, 1.110, -0.02), (0.600, 1.115, 0.8), 0.014), capsule((0.600, 1.115, 0.8), (0.575, 1.085, 1.72), 0.014),
                 box((0.60, 1.080, 0.02), (0.016, 0.035, 0.06), 0.012), box((0.60, 1.085, 0.85), (0.016, 0.035, 0.05), 0.012), box((0.575, 1.065, 1.68), (0.016, 0.035, 0.06), 0.012), r=0.012)
    o.add(mirrored(step), (-0.96, -0.38, -0.8), (0.96, -0.29, 0.9), 0.012, 900, DARK, 0.6)
    o.add(mirrored(rail), (-0.66, 1.0, -0.1), (0.66, 1.15, 1.8), 0.009, 2200, (0.45, 0.45, 0.46), 0.35, 0.8)
    fin = lambda p: np.maximum(np.linalg.norm((p - (0, 1.045, 1.62)) / (0.030, 0.075, 0.095), axis=1) - 1, 0) * 0.03 + np.minimum(np.linalg.norm((p - (0, 1.045, 1.62)) / (0.030, 0.075, 0.095), axis=1) - 1, 0) * 0.03
    o.add(fin, (-0.05, 0.99, 1.5), (0.05, 1.14, 1.75), 0.008, 260, DARK, 0.3)
    # Door handles.
    handles = []
    for z in (0.235, 1.10):
        x = surface(0, 1, 0.315, z)
        handles.append(union(box((x + 0.018, 0.315, z), (0.010, 0.014, 0.090), 0.009), box((x, 0.315, z - 0.07), (0.022, 0.012, 0.016), 0.006), box((x, 0.315, z + 0.07), (0.022, 0.012, 0.016), 0.006), r=0.006))
    o.add(mirrored(union(*handles)), (-0.96, 0.28, 0.1), (0.96, 0.35, 1.25), 0.006, 1500, CHROME, 0.22, 0.95)
    # Chrome line under the windows.
    def line(p):
        return np.maximum(np.maximum(np.abs(body(p) - 0.002) - 0.006, np.abs(p[:, 1] - 0.452) - 0.0075), np.maximum(-0.80 - p[:, 2], p[:, 2] - 1.88))
    o.add(mirrored(line), (-0.95, 0.43, -0.85), (0.95, 0.475, 1.92), 0.005, 3600, CHROME, 0.2, 0.95)
    # Grille: a frame, three bars and a mesh behind them.
    z = surface(2, -1, 0, 0.08)
    follow = lambda p: p[:, 2] - (z + 0.115 * (np.abs(p[:, 0]) / 0.9) ** 2.6)
    def grille(p):
        x, y, d = np.abs(p[:, 0]), p[:, 1], follow(p)
        wide = 0.375 + 0.30 * (y + 0.03)
        bars = np.abs((y - 0.005 + 0.0325) % 0.065 - 0.0325) - 0.011
        inside = np.maximum(np.maximum(x - wide, np.abs(y - 0.075) - 0.105), np.abs(d - 0.002) - 0.012)
        return np.maximum(bars, inside)
    def frame(p):
        x, y, d = np.abs(p[:, 0]), p[:, 1], follow(p)
        edge = smooth_max(x - (0.385 + 0.30 * (y + 0.03)), np.abs(y - 0.078) - 0.120, 0.03)
        return np.hypot(edge, d + 0.002) - 0.009
    region = ((-0.52, -0.08, -2.32), (0.52, 0.24, -2.16))
    o.add(grille, *region, 0.0065, 4200, (0.10, 0.10, 0.105), 0.32, 0.6)
    o.add(frame, *region, 0.006, 3600, CHROME, 0.2, 0.95)
    # Badge: three rising strokes, for the hills of the archipelago.
    strokes = [capsule((-0.040 + 0.030 * i, 0.050, z - 0.018), (-0.010 + 0.030 * i, 0.112 - 0.012 * i, z - 0.018), 0.007) for i in range(3)]
    o.add(union(*strokes, r=0.004), (-0.07, 0.03, z - 0.04), (0.09, 0.14, z), 0.0035, 900, CHROME, 0.15, 1.0)
    # Skid plates.
    for at in ((0, -0.245, surface(2, -1, 0, -0.20) + 0.012), (0, -0.235, surface(2, 1, 0, -0.19) - 0.012)):
        o.add(box(at, (0.36, 0.045, 0.028), 0.02), (-0.4, -0.31, at[2] - 0.05), (0.4, -0.17, at[2] + 0.05), 0.010, 600, (0.42, 0.42, 0.43), 0.42, 0.7)
    # Tailgate garnish.
    y = 0.262
    zr = surface(2, 1, 0, y)
    bar = lambda p: smooth_max(np.abs(p[:, 2] - (zr + 0.010 - 0.070 * (np.abs(p[:, 0]) / 0.9) ** 3)) - 0.010, smooth_max(np.abs(p[:, 0]) - 0.50, np.abs(p[:, 1] - y) - 0.016, 0.008), 0.006)
    o.add(bar, (-0.55, 0.23, zr - 0.05), (0.55, 0.29, zr + 0.04), 0.007, 900, CHROME, 0.2, 0.95)
    # Mirrors.
    house = box((0.985, 0.515, -0.612), (0.108, 0.076, 0.095), 0.050)
    arm = capsule((0.80, 0.455, -0.66), (0.93, 0.470, -0.645), 0.022)
    o.add(mirrored(arm), (-1.0, 0.41, -0.72), (1.0, 0.52, -0.6), 0.010, 500, DARK, 0.5)
    glass = box((0.985, 0.515, -0.560), (0.092, 0.060, 0.004), 0.003)
    o.add(mirrored(glass), (-1.1, 0.44, -0.575), (1.1, 0.59, -0.545), 0.005, 400, (0.34, 0.36, 0.37), 0.02, 1.0)
    o.make()
    m = Part("Mirrors")
    m.add(mirrored(minus(house, box((0.985, 0.515, -0.520), (0.093, 0.061, 0.040), 0.012), r=0.006)), (-1.12, 0.42, -0.74), (1.12, 0.62, -0.50), 0.008, 2600)
    m.make()


def lamps():
    """Housings, and one mesh per lamp so each can be lit on its own."""
    housing = Part("Housings")
    head = lambda p: np.maximum(body(p) + 0.045, np.maximum(np.maximum(0.44 - np.abs(p[:, 0]), p[:, 2] + 1.93), np.abs(p[:, 1] - 0.165) - 0.11))
    tail = lambda p: np.maximum(body(p) + 0.040, np.maximum(np.maximum(0.52 - np.abs(p[:, 0]), 1.98 - p[:, 2]), np.abs(p[:, 1] - 0.25) - 0.175))
    housing.add(head, (-0.95, 0.02, -2.3), (0.95, 0.30, -1.9), 0.014, 2200, (0.05, 0.05, 0.055), 0.28, 0.4)
    housing.add(tail, (-0.95, 0.04, 1.95), (0.95, 0.46, 2.3), 0.014, 2200, (0.10, 0.012, 0.012), 0.25, 0.3)
    main, rings, day, turn = [], [], [], []
    for x in (0.605, 0.735):
        z = surface(2, -1, x, 0.170) + 0.052
        main.append(lambda p, c=(x, 0.170, z - 0.004): np.linalg.norm((p - c) / (1, 1, 0.55), axis=1) * 0.7 - 0.036 * 0.7)
        rings.append(minus(cylinder((x, 0.170, z + 0.01), 2, 0.049, 0.028), cylinder((x, 0.170, z), 2, 0.038, 0.06), r=0.004))
    xs = np.linspace(0.53, 0.865, 9)
    ends = [(x, 0.114, surface(2, -1, x, 0.114) + 0.030) for x in xs]
    day = [capsule(a, b, 0.0065) for a, b in zip(ends, ends[1:])]
    corner = [(0.845, 0.150, surface(2, -1, 0.845, 0.15) + 0.045), (0.850, 0.215, surface(2, -1, 0.850, 0.215) + 0.045)]
    turn = [capsule(*corner, 0.012)]
    region = ((-0.95, 0.06, -2.3), (0.95, 0.26, -1.95))
    housing.add(mirrored(union(*rings)), *region, 0.006, 2600, CHROME, 0.12, 1.0)
    # Fog lamps.
    zf = surface(2, -1, 0.665, -0.135)
    housing.add(mirrored(minus(cylinder((0.665, -0.135, zf + 0.012), 2, 0.047, 0.022), cylinder((0.665, -0.135, zf), 2, 0.037, 0.05))), (-0.75, -0.2, -2.32), (0.75, -0.07, -2.05), 0.007, 900, CHROME, 0.25, 0.9)
    main.append(cylinder((0.665, -0.135, zf + 0.012), 2, 0.036, 0.010))
    housing.make()
    for name, shapes, low, high, cell, count in (
        ("LampMain", main, (-0.8, -0.2, -2.32), (0.8, 0.23, -2.0), 0.007, 1500),
        ("LampDay", day, *region, 0.006, 1300),
        ("LampTurn", turn, *region, 0.007, 300),
    ):
        part = Part(name)
        part.add(mirrored(union(*shapes)), low, high, cell, count)
        part.make()

    def strip(points, r):
        path = [(x, y, surface(2, 1, x, y) - 0.032) for x, y in points]
        return [capsule(a, b, r) for a, b in zip(path, path[1:])]

    back = ((-0.95, 0.06, 1.95), (0.95, 0.43, 2.3))
    outline = strip([(0.60, 0.125), (0.70, 0.125), (0.80, 0.125), (0.85, 0.14), (0.86, 0.25), (0.855, 0.365), (0.80, 0.370), (0.762, 0.365), (0.760, 0.235)], 0.0085)
    brake = strip([(0.62, 0.170), (0.71, 0.170), (0.81, 0.175)], 0.017)
    white = strip([(0.795, 0.225), (0.835, 0.225)], 0.015)
    amber = strip([(0.795, 0.300), (0.835, 0.300)], 0.018)
    for name, shapes, count in (("LampTail", outline, 1800), ("LampBrake", brake, 700), ("LampReverse", white, 300), ("LampTurnRear", amber, 300)):
        part = Part(name)
        part.add(mirrored(union(*shapes)), *back, 0.007, count)
        if name == "LampBrake":
            zt = surface(2, 1, 0, 0.99)
            part.add(box((0, 1.005, 2.062), (0.13, 0.006, 0.008), 0.004), (-0.16, 0.98, 2.0), (0.16, 1.03, 2.1), 0.005, 200)
        part.make()
    plates = Part("Plates")
    for sign, y in ((-1, -0.105), (1, 0.130)):
        z = surface(2, sign, 0, y) + sign * (0.022 if sign < 0 else 0.008)
        w, h = 0.215, 0.0675
        p = np.array([(-w, y - h, z), (w, y - h, z), (w, y + h, z), (-w, y + h, z)], float)
        t = [(0, 1, 2), (0, 2, 3)] if sign > 0 else [(0, 2, 1), (0, 3, 2)]
        plates.raw(p, t, np.tile((0.0, 0.0, float(sign)), (4, 1)),
                   uv=[(0, 0), (1, 0), (1, 1), (0, 1)] if sign > 0 else [(1, 0), (0, 0), (0, 1), (1, 1)])
    plates.make()


DASH_TOP = 0.475


def cabin():
    """The cabin of cabinkit.py in the axes of this car."""
    import cabinkit

    along = many(surface)
    car = types.SimpleNamespace(
        body=body, surface=along, flank=lambda h, z: along(0, 1, h, z), front=lambda x, h: along(2, -1, x, h),
        half=0.92, nose=-2.32, end=2.26, middle=0.3, floor=-0.36, belt=0.45, top=1.10,
        screen=([(0.0, 0.42), (0.70, 0.42), (0.58, 0.955), (0.0, 0.975)],),
        axles=(FRONT, REAR), arch=ARCH, track=1.56, wheel_r=HUB, wheel_w=0.25,
        seat=(0.37, 0.045, 0.27), rows=[0.79], seat_move=(0, 0, 0), dash_move=(0, 0, 0), dash_wide=1.0, more_cabin=None,
        cabin=dict(style="modern", trim="wood", dark=(0.050, 0.047, 0.044), low=(0.085, 0.074, 0.062), sides=(0.115, 0.078, 0.052), middle=(0.125, 0.086, 0.058), cover="leather", inlay="leather", thread=(0.55, 0.42, 0.28)),
    )
    part = lambda name, own=False: Part(name)
    cabinkit.make_cabin(car, part)
    cabinkit.make_wheel(car, part)

    # The dial plate is drawn by the shader: u and v run over its face.
    dials = Part("Dials")
    w, h, y, z = 0.140, 0.048, 0.447, -0.535
    p = np.array([(0.37 - w, y - h, z + 0.012), (0.37 + w, y - h, z + 0.012), (0.37 + w, y + h, z - 0.012), (0.37 - w, y + h, z - 0.012)])
    dials.raw(p, [(0, 1, 2), (0, 2, 3)], np.tile((0, 0.24, 0.97), (4, 1)), uv=[(0, 0), (1, 0), (1, 1), (0, 1)])
    dials.make()

    wiper()


def wiper(length=0.55, new=Part):
    k = length / 0.55
    part = new("Wiper")
    arm = union(capsule((0, 0, 0), (0, 0.30 * k, 0.004), 0.007, 0.005), cylinder((0, 0, 0), 2, 0.016, 0.012))
    blade = box((0, 0.30 * k, -0.004), (0.006, 0.255 * k, 0.008), 0.004)
    part.add(union(arm, blade), (-0.03, -0.03, -0.03), (0.03, 0.58 * k, 0.03), 0.005, 700, BLACK, 0.6)
    part.make()


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if "seats" in sys.argv:
        # For raizan/fit.toml, which is written by hand.
        for k, v in seats(many(surface), 0.90, (1.084, 0.40), (1.055, 1.93), -2.265, (-0.30, 2.211), 9.0, 2.25).items():
            print(f"{k} = {v}")
        return
    if "plate" in sys.argv:
        paint_plate_letters()
        return
    if "mask" in sys.argv:
        paint_mask()
        paint_plate()
        paint_plates()
        paint_dials()
        paint_dials("dials_petrol", 240, 8)
        paint_dials("dials_moped", 140, 10)
        paint_dials("dials_sport", 320, 18)
        paint_beam()
        return
    outer = Part("Body")
    outer.add(body, *ALL, 0.018, 26000)
    outer.make()
    lining = Part("Lining")
    lining.add(lambda p: body(p) + 0.032, *ALL, 0.030, 7000, inwards=True)
    lining.make()
    wheel()
    outside()
    lamps()
    cabin()
    bpy.ops.export_scene.gltf(
        filepath=str(CAR / "model.glb"), export_yup=True, export_normals=True,
        export_vertex_color="ACTIVE", export_materials="NONE", export_animations=False,
    )


if __name__ == "__main__":
    main()
