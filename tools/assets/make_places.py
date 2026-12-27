"""Models the places to stop at: filling station, toilets and prayer room.

usage: python tools/assets/make_places.py   (needs the bpy module and Pillow)
Writes godot/assets/buildings/places.glb and signs.webp. Same frame and surface
codes as make_buildings.py, plus the kinds 0.25 (never wet), 0.5 (ceramic tiles),
0.75 (prayer carpet) and 1.5 (lamp).
The name on the signs is that of the game; no real brand is shown.
"""

import math

import bpy
import numpy as np
from PIL import Image, ImageDraw, ImageFont

from make_buildings import BAMBOO, CLAY, CONCRETE, METAL, OLD_PLASTER, OUT, PLASTER, WOOD, Model, ridge, sky_seen

DRY, TILE, CARPET, WALL, LAMP, GLASS = 0.25, 0.5, 0.75, 1, 1.5, 2
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
SIZE = 1024
TEAL, AMBER, CREAM = (0.04, 0.36, 0.38), (0.90, 0.55, 0.08), (0.90, 0.88, 0.82)
STEEL, DARK = (0.55, 0.56, 0.57), (0.10, 0.11, 0.12)

# name: (x, y, width, height), background, text colour, lines
SIGNS = {
    "totem": ((0, 0, 320, 330), (8, 92, 98), (255, 255, 255), ["SPBU", "LINTAS", "NUSA"]),
    "solar": ((330, 0, 330, 90), (245, 242, 232), (30, 90, 40), ["SOLAR"]),
    "bensin": ((330, 100, 330, 90), (245, 242, 232), (190, 60, 20), ["BENSIN 92"]),
    "open": ((330, 200, 330, 90), (232, 150, 20), (30, 30, 30), ["BUKA 24 JAM"]),
    "facilities": ((670, 0, 330, 290), (12, 60, 120), (255, 255, 255), ["TOILET", "MUSHOLLA", "TOKO", "ANGIN"]),
    "canopy": ((0, 340, 1000, 90), (8, 92, 98), (255, 255, 255), ["SPBU LINTAS NUSA"]),
    "shop": ((0, 440, 660, 90), (232, 150, 20), (30, 30, 30), ["TOKO SINGGAH"]),
    "toilet": ((670, 440, 330, 90), (12, 60, 120), (255, 255, 255), ["TOILET"]),
    "men": ((0, 540, 240, 80), (12, 60, 120), (255, 255, 255), ["PRIA"]),
    "women": ((250, 540, 240, 80), (150, 30, 80), (255, 255, 255), ["WANITA"]),
    "prayer": ((500, 540, 500, 90), (12, 96, 60), (255, 255, 255), ["MUSHOLLA"]),
    "shoes": ((0, 640, 660, 60), (250, 205, 40), (30, 30, 30), ["BATAS SUCI"]),
    "wudu": ((670, 640, 330, 70), (12, 96, 60), (255, 255, 255), ["TEMPAT WUDU"]),
    "smoke": ((0, 710, 500, 80), (240, 240, 235), (190, 20, 20), ["DILARANG MEROKOK"]),
    "engine": ((510, 720, 490, 80), (240, 240, 235), (190, 20, 20), ["MATIKAN MESIN"]),
    "display": ((0, 800, 330, 110), (16, 22, 18), (120, 255, 140), ["00.00 L"]),
    "air": ((340, 810, 330, 90), (12, 60, 120), (255, 255, 255), ["ANGIN & AIR"]),
}


def draw_signs():
    image = Image.new("RGB", (SIZE, SIZE), (128, 128, 128))
    draw = ImageDraw.Draw(image)
    for (x, y, w, h), back, ink, lines in SIGNS.values():
        draw.rectangle((x - 4, y - 4, x + w + 3, y + h + 3), fill=back)
        row = h / len(lines)
        for i, text in enumerate(lines):
            size = int(row * 0.74)
            while ImageFont.truetype(FONT, size).getlength(text) > w * 0.90:
                size -= 1
            draw.text((x + w / 2, y + row * (i + 0.5)), text, fill=ink, font=ImageFont.truetype(FONT, size), anchor="mm")
    image.save(OUT / "signs.webp", quality=92, method=6)


class Place(Model):
    def __init__(self):
        super().__init__()
        self.signs = []

    def sign(self, name, center, along, width, height=None):
        """Printed panel. `along` is the reading direction."""
        (x, y, w, h), *_ = SIGNS[name]
        height = height or width * h / w
        c, u = np.array(center, float), np.array(along, float)
        up = np.array([0, 0, 1.0])
        corners = [c - u * width / 2 - up * height / 2, c + u * width / 2 - up * height / 2,
                   c + u * width / 2 + up * height / 2, c - u * width / 2 + up * height / 2]
        self.signs.append(len(self.faces))
        self.polygon(corners, PLASTER, along=along)
        self.uvs[-4:] = [(px / SIZE, 1 - py / SIZE) for px, py in ((x, y + h), (x + w, y + h), (x + w, y), (x, y))]

    def wall(self, axis, at, a0, a1, z0, z1, openings=(), thick=0.14, layer=PLASTER, tint=CREAM, kind=0):
        """Wall along x or y with rectangular openings (a0, a1, z0, z1)."""
        def put(b0, b1, c0, c1):
            if b1 - b0 < 1e-4 or c1 - c0 < 1e-4:
                return
            if axis == "x":
                self.box((b0, at - thick / 2, c0), (b1, at + thick / 2, c1), layer, tint, kind)
            else:
                self.box((at - thick / 2, b0, c0), (at + thick / 2, b1, c1), layer, tint, kind)
        x = a0
        for o0, o1, low, high in sorted(openings):
            put(x, o0, z0, z1)
            put(o0, o1, z0, low)
            put(o0, o1, high, z1)
            x = o1
        put(x, a1, z0, z1)

    def make(self, name, material, sign):
        o = super().make(name, material)
        o.data.materials.append(sign)
        for i in self.signs:
            o.data.polygons[i].material_index = 1
        return o


def dispenser(b, x, y, fuel):
    z = 0.18
    b.box((x - 0.46, y - 0.27, z), (x + 0.46, y + 0.27, z + 0.12), CONCRETE, DARK)
    b.box((x - 0.44, y - 0.25, z + 0.12), (x + 0.44, y + 0.25, z + 1.32), PLASTER, (0.86, 0.87, 0.86))
    b.box((x - 0.48, y - 0.29, z + 1.32), (x + 0.48, y + 0.29, z + 1.82), PLASTER, TEAL)
    b.box((x - 0.50, y - 0.31, z + 1.82), (x + 0.50, y + 0.31, z + 1.88), PLASTER, AMBER)
    for side in (-1, 1):
        face = y + side * 0.25
        along = (-side, 0, 0)
        b.sign("display", (x, y + side * 0.297, z + 1.56), along, 0.74, 0.30)
        b.sign(fuel, (x, face + side * 0.006, z + 1.12), along, 0.66)
        b.box(*sorted_box((x - 0.36, face, z + 0.25), (x + 0.36, face + side * 0.012, z + 0.92)), PLASTER, (0.66, 0.68, 0.68))
        # Nozzle in its holder and the hose in a loop.
        nx = x + side * 0.47
        color = (0.08, 0.32, 0.12) if fuel == "solar" else (0.55, 0.14, 0.06)
        b.box(*sorted_box((nx, y - 0.10, z + 0.80), (nx + side * 0.10, y + 0.10, z + 1.12)), PLASTER, DARK)
        grip = [(nx + side * 0.13, y, z + 0.84), (nx + side * 0.15, y, z + 1.02), (nx + side * 0.10, y + 0.06, z + 1.14)]
        b.tube(grip, [0.026, 0.030, 0.016], 8, PLASTER, color)
        loop = [(nx + side * 0.13, y, z + 0.84)]
        for t in np.linspace(0, 1, 9)[1:]:
            loop.append((nx + side * (0.13 + 0.10 * math.sin(t * math.pi)), y - 0.18 * t, z + 0.84 - 0.62 * math.sin(t * math.pi) + 0.50 * t))
        b.tube(loop, [0.017] * len(loop), 7, PLASTER, (0.04, 0.04, 0.045))


def sorted_box(a, b):
    a, b = np.array(a, float), np.array(b, float)
    return tuple(np.minimum(a, b)), tuple(np.maximum(a, b))


def fuel_station():
    b = Place()
    # Two islands with four pumps and the pillars of the roof.
    for y in (5.6, 0.0):
        b.box((-6.6, y - 0.6, -0.3), (6.6, y + 0.6, 0.18), CONCRETE, (0.74, 0.73, 0.70))
        for side in (-1, 1):
            for i in range(22):
                x = -6.6 + i * 0.6
                b.box(*sorted_box((x, y + side * 0.6, 0.0), (x + 0.6, y + side * 0.606, 0.182)), PLASTER, (0.86, 0.64, 0.06) if i % 2 else DARK)
        for end in (-1, 1):
            b.tube([(end * 6.95, y, -0.2), (end * 6.95, y, 0.95)], [0.055, 0.055], 10, PLASTER, (0.86, 0.64, 0.06))
        for x, fuel in ((-3.0, "solar"), (3.0, "bensin")):
            dispenser(b, x, y, fuel)
        for x in (-5.7, 5.7):
            b.box((x - 0.19, y - 0.19, 0.18), (x + 0.19, y + 0.19, 5.0), PLASTER, (0.88, 0.88, 0.86))
            b.box((x - 0.20, y - 0.20, 0.18), (x + 0.20, y + 0.20, 1.10), PLASTER, TEAL)
            for side in (-1, 1):
                b.sign("smoke" if x < 0 else "engine", (x, y + side * 0.205, 1.55), (-side, 0, 0), 0.36)
        # Extinguisher and a bin.
        b.tube([(0.0, y, 0.18), (0.0, y, 0.66), (0.0, y, 0.72)], [0.085, 0.085, 0.03], 12, PLASTER, (0.62, 0.05, 0.04))
        b.tube([(1.0, y, 0.18), (1.0, y, 0.78)], [0.17, 0.20], 12, PLASTER, TEAL)
    # Roof with lamps below and a printed edge.
    x0, x1, y0, y1, low, high = -9.5, 9.5, -3.6, 9.2, 5.0, 5.75
    b.box((x0, y0, low + 0.08), (x1, y1, high - 0.05), PLASTER, (0.86, 0.87, 0.86))
    b.box((x0 - 0.04, y0 - 0.04, low), (x1 + 0.04, y0, high), PLASTER, TEAL)
    b.box((x0 - 0.04, y1, low), (x1 + 0.04, y1 + 0.04, high), PLASTER, TEAL)
    b.box((x0 - 0.04, y0, low), (x0, y1, high), PLASTER, TEAL)
    b.box((x1, y0, low), (x1 + 0.04, y1, high), PLASTER, TEAL)
    for f in (y0 - 0.045, y1 + 0.041):
        b.box((x0 - 0.05, f, low), (x1 + 0.05, f + 0.006, low + 0.10), PLASTER, AMBER)
    b.sign("canopy", (0, y1 + 0.05, low + 0.42), (-1, 0, 0), 5.4)
    b.sign("canopy", (x0 - 0.05, 2.8, low + 0.42), (0, -1, 0), 5.4)
    b.sign("canopy", (x1 + 0.05, 2.8, low + 0.42), (0, 1, 0), 5.4)
    for x in np.arange(-8.5, 9, 1.0):
        b.box((x - 0.012, y0, low + 0.066), (x + 0.012, y1, low + 0.08), PLASTER, (0.6, 0.6, 0.6))
    for x in (-7, -2.4, 2.4, 7):
        for y in (-1.6, 2.8, 7.2):
            b.box((x - 0.62, y - 0.22, low + 0.02), (x + 0.62, y + 0.22, low + 0.08), PLASTER, (0.95, 0.96, 1.0), LAMP)
    shop(b)
    totem(b)
    # Air for tyres.
    b.box((-14.2, -14.6, 0), (-13.6, -14.1, 1.35), PLASTER, TEAL)
    b.sign("air", (-13.9, -14.09, 1.05), (-1, 0, 0), 0.54)
    b.tube([(-13.55, -14.35, 1.0), (-13.35, -14.3, 0.4), (-13.4, -14.0, 0.05), (-13.0, -13.7, 0.03)], [0.02] * 4, 6, PLASTER, DARK)
    # Low walls close the sides and the back.
    for q in (((-23.9, -16.9, -0.6), (23.9, -16.7, 1.9)), ((-23.9, -16.9, -0.6), (-23.7, 4.0, 1.9)), ((23.7, -16.9, -0.6), (23.9, 4.0, 1.9))):
        b.box(*q, OLD_PLASTER, (0.86, 0.84, 0.78))
    # Planted strip towards the road, between the two entrances.
    b.box((-9.5, 12.6, -0.3), (9.5, 14.4, 0.22), CONCRETE, (0.74, 0.73, 0.70))
    b.box((-9.35, 12.75, 0.0), (9.35, 14.25, 0.235), OLD_PLASTER, (0.24, 0.15, 0.09))
    return b


def shop(b):
    w, back, front, height = 7.5, -16.2, -10.6, 3.5
    b.box((-w - 0.2, back, -0.4), (w + 0.2, front + 1.9, 0.15), CONCRETE, (0.70, 0.69, 0.66))
    b.wall("x", front, -w, w, 0.15, height, [(-6.9, -1.4, 0.55, 2.75), (-1.2, 1.2, 0.15, 2.55), (1.4, 6.9, 0.55, 2.75)])
    b.wall("x", back + 0.07, -w, w, 0.15, height)
    for x in (-w + 0.07, w - 0.07):
        b.wall("y", x, back, front, 0.15, height)
    b.box((-w - 0.1, back - 0.02, height), (w + 0.1, front + 0.1, height + 0.55), PLASTER, CREAM)
    b.box((-w - 0.14, front + 0.1, height - 0.1), (w + 0.14, front + 1.9, height + 0.06), PLASTER, TEAL)
    b.sign("shop", (0, front + 0.112, height + 0.31), (-1, 0, 0), 3.2)
    for x in (-w, w):
        b.tube([(x, front + 1.75, 0.15), (x, front + 1.75, height - 0.1)], [0.06, 0.06], 10, PLASTER, STEEL)
    # Panes with goods painted on nothing: they stay dark by day, lit at night.
    for a, c in ((-6.9, -1.4), (1.4, 6.9)):
        b.box((a, front - 0.02, 0.55), (c, front + 0.01, 2.75), PLASTER, DARK, GLASS)
        for x in np.linspace(a, c, 5):
            b.box((x - 0.03, front - 0.05, 0.55), (x + 0.03, front + 0.05, 2.75), PLASTER, STEEL)
    b.box((-1.2, front - 0.03, 0.15), (1.2, front, 2.55), PLASTER, DARK, GLASS)
    for x in (-1.2, 0.0, 1.2):
        b.box((x - 0.035, front - 0.06, 0.15), (x + 0.035, front + 0.04, 2.55), PLASTER, STEEL)
    for x in (-0.12, 0.12):
        b.tube([(x, front + 0.09, 0.9), (x, front + 0.09, 1.5)], [0.018, 0.018], 6, PLASTER, STEEL)
    b.box((-4.6, front + 0.45, 0.55), (-2.6, front + 0.85, 0.60), WOOD, (0.7, 0.5, 0.35))
    for x in (-4.4, -2.8):
        b.box((x - 0.04, front + 0.5, 0.15), (x + 0.04, front + 0.8, 0.55), PLASTER, DARK)
    for x in (-5.2, 5.2):
        b.box((x - 0.5, front + 0.9, height - 0.12), (x + 0.5, front + 1.05, height - 0.1), PLASTER, WHITE_LAMP, LAMP)


WHITE_LAMP = (0.95, 0.96, 1.0)


def totem(b):
    x, y = 20.5, 14.2
    b.box((x - 0.35, y - 1.2, -0.4), (x + 0.35, y + 1.2, 0.25), CONCRETE, (0.72, 0.71, 0.68))
    for dy in (-0.85, 0.85):
        b.box((x - 0.09, y + dy - 0.09, 0.2), (x + 0.09, y + dy + 0.09, 6.6), PLASTER, STEEL)
    b.box((x - 0.16, y - 1.08, 1.9), (x + 0.16, y + 1.08, 6.75), PLASTER, (0.86, 0.87, 0.86))
    for side in (-1, 1):
        along = (0, side, 0)
        f = x + side * 0.165
        b.sign("totem", (f, y, 5.65), along, 2.0, 2.0)
        for name, z in (("solar", 4.36), ("bensin", 3.88), ("open", 3.40)):
            b.sign(name, (f, y, z), along, 1.7, 0.44)
        b.sign("facilities", (f, y, 2.55), along, 1.4, 1.2)


def basin(b, x0, x1, y0, y1, z0, z1, tint):
    """Tub with thick rims, filled with water."""
    t = 0.07
    b.box((x0, y0, z0), (x1, y0 + t, z1), PLASTER, tint, TILE)
    b.box((x0, y1 - t, z0), (x1, y1, z1), PLASTER, tint, TILE)
    b.box((x0, y0 + t, z0), (x0 + t, y1 - t, z1), PLASTER, tint, TILE)
    b.box((x1 - t, y0 + t, z0), (x1, y1 - t, z1), PLASTER, tint, TILE)
    b.box((x0 + t, y0 + t, z0), (x1 - t, y1 - t, z1 - 0.09), PLASTER, (0.10, 0.15, 0.15), GLASS)


def tap(b, x, y, z, dy=1):
    b.tube([(x, y, z), (x, y + 0.10 * dy, z), (x, y + 0.13 * dy, z - 0.05)], [0.013, 0.013, 0.010], 8, PLASTER, (0.72, 0.73, 0.74))
    b.box((x - 0.03, y + 0.045 * min(dy, 1) - 0.008, z + 0.02), (x + 0.03, y + 0.045 * dy + 0.012, z + 0.035), PLASTER, (0.72, 0.73, 0.74))


def restroom():
    b = Place()
    w, back, front, wall, height = 4.0, -2.6, 2.4, 0.5, 2.9
    floor = 0.15
    b.box((-w - 0.1, back - 0.1, -0.8), (w + 0.1, front + 0.1, floor), CONCRETE, (0.70, 0.69, 0.66))
    b.box((-w, back, floor), (w, front, floor + 0.012), PLASTER, (0.62, 0.65, 0.66), TILE)
    # Outside plaster, inside tiles up to 1.8 m.
    b.wall("x", back, -w, w, floor, height, [(x - 0.3, x + 0.3, 2.25, 2.6) for x in (-3, -1, 1, 3)])
    for x in (-w, w):
        b.wall("y", x, back, front if x > 0 else wall, floor, height)
    doors = [(x - 0.40, x + 0.40, floor, 2.1) for x in (-3, -1, 1, 3)]
    b.wall("x", wall, -w, w, floor, height, doors, 0.10)
    for x in (-2, 0, 2):
        b.wall("y", x, back + 0.07, wall - 0.05, floor, 2.5, (), 0.10, tint=(0.80, 0.84, 0.86), kind=TILE)
    b.box((-w + 0.07, back + 0.07, floor), (w - 0.07, back + 0.09, 2.0), PLASTER, (0.80, 0.84, 0.86), TILE)
    for x in (-w + 0.07, w - 0.09):
        b.box((x, back + 0.07, floor), (x + 0.02, wall - 0.05, 2.0), PLASTER, (0.80, 0.84, 0.86), TILE)
    for i, x in enumerate((-3, -1, 1, 3)):
        squat_stall(b, x, back + 0.09, floor)
        # Door, open against the partition.
        hinge = x - 0.40
        b.box((hinge - 0.02, wall - 0.86, floor + 0.05), (hinge + 0.02, wall - 0.06, 2.05), PLASTER, (0.16, 0.34, 0.46))
        b.sign("men" if i < 2 else "women", (x, wall + 0.057, 2.26), (-1, 0, 0), 0.52)
        b.box((x - 0.35, back + 1.2, 2.86), (x + 0.35, back + 1.35, 2.88), PLASTER, WHITE_LAMP, LAMP)
    # Wash basins and mirrors at the closed end.
    for y in (1.05, 1.85):
        b.box((w - 0.55, y - 0.26, 0.86), (w - 0.07, y + 0.26, 1.00), PLASTER, (0.92, 0.93, 0.93))
        b.box((w - 0.48, y - 0.19, 0.985), (w - 0.18, y + 0.19, 1.002), PLASTER, (0.55, 0.58, 0.58))
        b.tube([(w - 0.36, y, 0.9), (w - 0.36, y, 0.15)], [0.05, 0.04], 10, PLASTER, (0.92, 0.93, 0.93))
        b.tube([(w - 0.14, y, 1.0), (w - 0.14, y, 1.16), (w - 0.30, y, 1.15)], [0.014] * 3, 8, PLASTER, (0.72, 0.73, 0.74))
        b.box((w - 0.08, y - 0.24, 1.3), (w - 0.066, y + 0.24, 1.95), PLASTER, (0.25, 0.28, 0.30), GLASS)
    for x in (-w + 0.1, 0.0, w - 0.1):
        b.box((x - 0.08, front - 0.16, floor), (x + 0.08, front, height), PLASTER, CREAM)
    b.slab([(-w - 0.5, back - 0.5, 3.35), (w + 0.5, back - 0.5, 3.35), (w + 0.5, front + 0.6, 2.92), (-w - 0.5, front + 0.6, 2.92)], METAL, 0.05, under=(PLASTER, (0.80, 0.80, 0.78)))
    for x in (-w, w):
        b.wall("y", x, back, front, height, 2.95)
    b.sign("toilet", (0, front + 0.02, 2.62), (-1, 0, 0), 1.5)
    b.box((-0.85, front - 0.02, 2.36), (0.85, front + 0.012, 2.88), PLASTER, STEEL)
    # Low screen in front.
    b.box((-2.6, front - 0.10, floor), (2.6, front, 1.05), PLASTER, CREAM)
    return b


def squat_stall(b, x, back, floor):
    """Kloset jongkok on a step, a tub of water and the scoop."""
    step = floor + 0.18
    y0, y1 = back, back + 1.35
    hole = (x - 0.13, x + 0.13, y0 + 0.45, y0 + 1.02)
    tint = (0.70, 0.74, 0.76)
    for q in (((x - 0.95, y0, floor), (hole[0] - 0.12, y1, step)), ((hole[1] + 0.12, y0, floor), (x + 0.95, y1, step)),
              ((hole[0] - 0.12, y0, floor), (hole[1] + 0.12, hole[2] - 0.12, step)), ((hole[0] - 0.12, hole[3] + 0.12, floor), (hole[1] + 0.12, y1, step))):
        b.box(*q, PLASTER, tint, TILE)
    white = (0.94, 0.95, 0.95)
    # The pan: a rim, two ribbed foot rests and a sloping bowl.
    for q in (((hole[0] - 0.12, hole[2] - 0.12, step - 0.02), (hole[0], hole[3] + 0.12, step + 0.02)), ((hole[1], hole[2] - 0.12, step - 0.02), (hole[1] + 0.12, hole[3] + 0.12, step + 0.02)),
              ((hole[0], hole[2] - 0.12, step - 0.02), (hole[1], hole[2], step + 0.02)), ((hole[0], hole[3], step - 0.02), (hole[1], hole[3] + 0.12, step + 0.02))):
        b.box(*q, PLASTER, white)
    for side in (-1, 1):
        for k in range(6):
            y = hole[2] + 0.12 + k * 0.055
            b.box(*sorted_box((x + side * 0.15, y, step + 0.02), (x + side * 0.24, y + 0.03, step + 0.03)), PLASTER, white)
    a, c, d, e = hole
    deep = step - 0.16
    ring = [(a, d, step), (c, d, step), (c, e, step), (a, e, step)]
    low = [(a + 0.06, d + 0.05, deep), (c - 0.06, d + 0.05, deep), (c - 0.06, e - 0.18, deep), (a + 0.06, e - 0.18, deep)]
    for i in range(4):
        j = (i + 1) % 4
        b.polygon([ring[j], ring[i], low[i], low[j]], PLASTER, (0.86, 0.87, 0.87))
    b.polygon(low, PLASTER, (0.16, 0.19, 0.19), GLASS)
    # Tub in the corner with a tap above it and the scoop on its rim.
    basin(b, x + 0.35, x + 0.93, y1 + 0.02, y1 + 0.62, floor, floor + 0.72, (0.42, 0.60, 0.70))
    tap(b, x + 0.86, y1 + 0.32, floor + 0.95, 1)
    cx, cy, z = x + 0.52, y1 + 0.16, floor + 0.72
    color = (0.80, 0.22, 0.38)
    b.tube([(cx, cy, z), (cx, cy, z + 0.10)], [0.062, 0.072], 12, PLASTER, color)
    b.polygon([(cx + 0.06 * math.cos(t), cy + 0.06 * math.sin(t), z + 0.06) for t in np.linspace(0, 2 * math.pi, 12, endpoint=False)], PLASTER, (0.35, 0.08, 0.16))
    b.box((cx - 0.22, cy - 0.013, z + 0.075), (cx - 0.06, cy + 0.013, z + 0.092), PLASTER, color)


def prayer_room():
    """Small musholla. Its back, with the niche, looks to Mecca."""
    b = Place()
    w, back, front, floor, height = 3.0, -3.2, 2.2, 0.36, 3.3
    porch = front + 1.5
    green = (0.10, 0.34, 0.22)
    b.box((-w - 0.15, back - 0.15, -0.8), (w + 0.15, porch, floor), CONCRETE, (0.74, 0.73, 0.70))
    b.box((-1.5, porch, -0.8), (1.5, porch + 0.4, floor / 2), CONCRETE, (0.70, 0.69, 0.66))
    b.box((-w, back, floor), (w, porch - 0.02, floor + 0.012), PLASTER, (0.80, 0.80, 0.76), TILE)
    windows = [(-2.2, -1.1, 1.0, 2.5), (0.3, 1.4, 1.0, 2.5)]
    for x in (-w, w):
        b.wall("y", x, back, front, floor, height, windows)
        for a, c, low, high in windows:
            lattice(b, x, a, c, low, high)
    b.wall("x", back, -w, w, floor, height, [(-0.65, 0.65, floor, 2.45)])
    b.wall("x", front, -w, w, floor, height, [(-0.95, 0.95, floor, 2.55), (-2.45, -1.45, 1.0, 2.5), (1.45, 2.45, 1.0, 2.5)])
    for a in (-2.45, 1.45):
        lattice(b, front, a, a + 1.0, 1.0, 2.5, "x")
    niche(b, back, floor, green)
    # Tiles below the windows, inside and out.
    for x, s in ((-w, 1), (w, -1)):
        b.box(*sorted_box((x + s * 0.07, back + 0.07, floor), (x + s * 0.085, front - 0.07, floor + 0.62)), PLASTER, (0.52, 0.68, 0.60), TILE)
    b.box((-w - 0.085, back - 0.085, floor), (w + 0.085, front + 0.085, floor + 0.006), CONCRETE, (0.55, 0.53, 0.50))
    # Rows of carpet, one place next to the other.
    for r in range(3):
        y1 = back + 1.55 + r * 1.22
    b.box((-w + 0.09, back + 0.09, floor + 0.012), (w - 0.09, front - 0.12, floor + 0.024), PLASTER, (1, 1, 1), CARPET)
    b.box((-0.35, back + 0.32, floor + 0.024), (0.35, back + 1.48, floor + 0.030), PLASTER, (0.30, 0.05, 0.06), DRY)
    # Shelf for books and prayer clothes, a clock, and a lamp.
    b.box((2.1, back + 0.09, floor), (2.85, back + 0.42, floor + 1.25), WOOD, (0.55, 0.38, 0.26), DRY)
    for z in (0.12, 0.50, 0.88):
        b.box((2.14, back + 0.36, floor + z), (2.81, back + 0.425, floor + z + 0.30), WOOD, (0.14, 0.09, 0.06), DRY)
        for k in range(7):
            b.box((2.18 + k * 0.085, back + 0.37, floor + z), (2.24 + k * 0.085, back + 0.44, floor + z + 0.22), PLASTER, [(0.10, 0.32, 0.18), (0.42, 0.10, 0.08), (0.12, 0.18, 0.40)][k % 3], DRY)
    b.box((-w + 0.05, back + 0.05, height - 0.14), (w - 0.05, front - 0.05, height - 0.10), PLASTER, (0.92, 0.92, 0.90), DRY)
    b.box((-0.6, -0.75, height - 0.18), (0.6, -0.55, height - 0.14), PLASTER, WHITE_LAMP, LAMP)
    b.box((-0.4, front + 0.8, 3.0), (0.4, front + 0.92, 3.03), PLASTER, WHITE_LAMP, LAMP)
    for x in (-w + 0.1, -1.6, 1.6, w - 0.1):
        b.box((x - 0.09, porch - 0.22, floor), (x + 0.09, porch - 0.04, 3.0), PLASTER, (0.90, 0.90, 0.86))
        b.box((x - 0.12, porch - 0.25, floor), (x + 0.12, porch - 0.01, floor + 0.35), PLASTER, green)
    b.box((-w, porch - 0.2, 3.0), (w, porch - 0.06, 3.2), PLASTER, (0.90, 0.90, 0.86))
    b.sign("prayer", (0, porch - 0.05, 2.78), (-1, 0, 0), 2.1)
    b.box((-1.1, porch - 0.10, 2.56), (1.1, porch - 0.06, 3.0), PLASTER, green)
    b.sign("shoes", (0, porch + 0.006, 0.27), (-1, 0, 0), 1.7)
    # Shoe rack by the steps.
    for z in (0.12, 0.34):
        b.box((1.7, porch + 0.06, z), (2.9, porch + 0.36, z + 0.02), WOOD, (0.6, 0.44, 0.3))
    for x in (1.72, 2.86):
        b.box((x, porch + 0.06, -0.05), (x + 0.03, porch + 0.36, 0.40), WOOD, (0.5, 0.36, 0.25))
    tiered_roof(b, w + 0.75, back - 0.75, porch + 0.55, 2.95)
    wudu(b, w + 0.9)
    return b


def lattice(b, at, a0, a1, low, high, axis="y"):
    """Wooden frame with bars; the air goes through."""
    def bar(p0, p1, z0, z1, d=0.03):
        if axis == "y":
            b.box((at - d, p0, z0), (at + d, p1, z1), WOOD, (0.48, 0.33, 0.22))
        else:
            b.box((p0, at - d, z0), (p1, at + d, z1), WOOD, (0.48, 0.33, 0.22))
    for p0, p1, z0, z1 in ((a0, a1, low, low + 0.06), (a0, a1, high - 0.06, high), (a0, a0 + 0.06, low, high), (a1 - 0.06, a1, low, high)):
        bar(p0, p1, z0, z1, 0.085)
    count = 6
    for k in range(1, count):
        p = a0 + (a1 - a0) * k / count
        bar(p - 0.013, p + 0.013, low, high, 0.013)
    for z in (low + 0.5, high - 0.5):
        bar(a0, a1, z - 0.015, z + 0.015, 0.015)


def niche(b, back, floor, green):
    """Mihrab: a shallow room behind an arch in the rear wall."""
    deep = back - 0.75
    b.box((-0.75, deep - 0.12, -0.8), (0.75, back - 0.07, floor + 0.012), CONCRETE, (0.74, 0.73, 0.70))
    b.wall("x", deep, -0.75, 0.75, floor, 2.7, tint=(0.88, 0.88, 0.82))
    for x in (-0.72, 0.72):
        b.wall("y", x, deep, back, floor, 2.7, tint=(0.88, 0.88, 0.82))
    b.slab([(-0.95, deep - 0.25, 2.62), (0.95, deep - 0.25, 2.62), (0.95, back, 2.95), (-0.95, back, 2.95)], CLAY, 0.06)
    b.box((-0.64, deep + 0.07, floor + 0.012), (0.64, deep + 0.09, floor + 1.1), PLASTER, (0.52, 0.68, 0.60), TILE)
    # Arch in front of the opening.
    y = back + 0.075
    steps = 14
    outer = [(-0.80, floor), *[(-0.80 * math.cos(t), 1.72 + 0.86 * math.sin(t)) for t in np.linspace(0, math.pi, steps)], (0.80, floor)]
    inner = [(-0.60, floor), *[(-0.60 * math.cos(t), 1.72 + 0.62 * math.sin(t)) for t in np.linspace(0, math.pi, steps)], (0.60, floor)]
    for i in range(len(outer) - 1):
        o0, o1, i0, i1 = outer[i], outer[i + 1], inner[i], inner[i + 1]
        b.polygon([(i0[0], y + 0.05, i0[1]), (i1[0], y + 0.05, i1[1]), (o1[0], y + 0.05, o1[1]), (o0[0], y + 0.05, o0[1])][::-1], PLASTER, green)
        b.polygon([(i0[0], y - 0.15, i0[1]), (i1[0], y - 0.15, i1[1]), (i1[0], y + 0.05, i1[1]), (i0[0], y + 0.05, i0[1])], PLASTER, (0.70, 0.56, 0.24))
        b.polygon([(o0[0], y, o0[1]), (o1[0], y, o1[1]), (o1[0], y + 0.05, o1[1]), (o0[0], y + 0.05, o0[1])][::-1], PLASTER, (0.70, 0.56, 0.24))
    # Wall above the arch down to its curve.
    for i in range(1, len(inner) - 2):
        (x0, z0), (x1, z1) = inner[i], inner[i + 1]
        b.polygon([(x0, y - 0.02, 2.47), (x1, y - 0.02, 2.47), (x1, y - 0.02, z1), (x0, y - 0.02, z0)][::1], PLASTER, CREAM)
        b.polygon([(x0, y - 0.02, 2.47), (x1, y - 0.02, 2.47), (x1, y - 0.02, z1), (x0, y - 0.02, z0)][::-1], PLASTER, CREAM)


def tiered_roof(b, half, y0, y1, low):
    """Two stacked hipped roofs, as on old mosques of Java and Sumatra."""
    cy, hy = (y0 + y1) / 2, (y1 - y0) / 2

    def tier(hx, hy, z0, tx, ty, z1, cy=cy):
        o = [(-hx, cy - hy, z0), (hx, cy - hy, z0), (hx, cy + hy, z0), (-hx, cy + hy, z0)]
        i = [(-tx, cy - ty, z1), (tx, cy - ty, z1), (tx, cy + ty, z1), (-tx, cy + ty, z1)]
        for k in range(4):
            j = (k + 1) % 4
            b.slab([o[k], o[j], i[j], i[k]], CLAY, 0.08, edge=WOOD)
            ridge(b, o[k], i[k], 0.09)

    tier(half, hy, low, half - 2.1, hy - 2.1, low + 1.42)
    # Openings between the tiers let hot air out.
    tx, ty = half - 2.2, hy - 2.2
    for q in (((-tx, cy - ty, low + 1.2), (tx, cy - ty + 0.08, low + 1.95)), ((-tx, cy + ty - 0.08, low + 1.2), (tx, cy + ty, low + 1.95)),
              ((-tx, cy - ty, low + 1.2), (-tx + 0.08, cy + ty, low + 1.95)), ((tx - 0.08, cy - ty, low + 1.2), (tx, cy + ty, low + 1.95))):
        b.box(*q, WOOD, (0.42, 0.29, 0.20))
    tier(half - 1.65, hy - 1.65, low + 1.72, 0.06, 0.06, low + 1.72 + 1.75)
    top = low + 3.45
    profile = [(0.0, 0.16), (0.10, 0.20), (0.18, 0.10), (0.26, 0.15), (0.42, 0.19), (0.58, 0.12), (0.74, 0.04), (1.05, 0.008)]
    b.tube([(0, cy, top + z) for z, _ in profile], [r for _, r in profile], 14, METAL, (0.62, 0.62, 0.60))


def wudu(b, x):
    """Taps for the washing before prayer, along the side wall."""
    y0, y1 = -2.6, 1.6
    b.box((x - 0.9, y0 - 0.1, -0.8), (x + 1.15, y1 + 0.1, 0.10), CONCRETE, (0.70, 0.69, 0.66))
    b.box((x - 0.85, y0, 0.10), (x + 1.1, y1, 0.112), PLASTER, (0.62, 0.66, 0.66), TILE)
    b.box((x + 0.95, y0, 0.0), (x + 1.10, y1, 1.65), PLASTER, CREAM)
    b.box((x + 0.93, y0, 0.10), (x + 0.95, y1, 1.35), PLASTER, (0.52, 0.68, 0.72), TILE)
    b.box((x + 0.50, y0, 0.112), (x + 0.60, y1, 0.17), PLASTER, (0.62, 0.66, 0.66), TILE)
    for k in range(5):
        y = y0 + 0.45 + k * 0.82
        b.tube([(x + 0.93, y, 0.95), (x + 0.82, y, 0.95), (x + 0.78, y, 0.89)], [0.014, 0.014, 0.011], 8, PLASTER, (0.72, 0.73, 0.74))
        b.box((x + 0.86, y - 0.035, 0.965), (x + 0.885, y + 0.035, 0.98), PLASTER, (0.72, 0.73, 0.74))
        b.tube([(x + 0.25, y, 0.10), (x + 0.25, y, 0.42)], [0.15, 0.15], 14, PLASTER, (0.78, 0.80, 0.80))
        b.polygon([(x + 0.25 + 0.15 * math.cos(t), y + 0.15 * math.sin(t), 0.42) for t in np.linspace(0, 2 * math.pi, 14, endpoint=False)], PLASTER, (0.78, 0.80, 0.80))
    b.slab([(x - 0.9, y0 - 0.2, 2.72), (x - 0.9, y1 + 0.2, 2.72), (x + 1.4, y1 + 0.2, 2.35), (x + 1.4, y0 - 0.2, 2.35)][::-1], METAL, 0.04, under=(METAL, (0.7, 0.7, 0.7)))
    for y in (y0 + 0.05, y1 - 0.05):
        b.tube([(x + 1.03, y, 1.6), (x + 1.03, y, 2.42)], [0.035, 0.035], 8, PLASTER, STEEL)
        b.tube([(x - 0.80, y, 0.1), (x - 0.80, y, 2.70)], [0.035, 0.035], 8, PLASTER, STEEL)
    b.sign("wudu", (x + 0.925, (y0 + y1) / 2, 1.48), (0, 1, 0), 1.0)
    b.box((x + 0.1, -0.9, 2.44), (x + 0.2, 0.1, 2.46), PLASTER, WHITE_LAMP, LAMP)


if __name__ == "__main__":
    bpy.ops.wm.read_factory_settings(use_empty=True)
    draw_signs()
    materials = [bpy.data.materials.new(n) for n in ("building", "sign")]
    for name, model in {"FuelStation": fuel_station, "Restroom": restroom, "PrayerRoom": prayer_room}.items():
        built = model()
        sky_seen([built])
        o = built.make(name, *materials)
        print(f"{name}: {sum(len(p.vertices) - 2 for p in o.data.polygons)} triangles")
    bpy.ops.export_scene.gltf(
        filepath=str(OUT / "places.glb"), export_yup=True, export_normals=True,
        export_vertex_color="ACTIVE", export_materials="EXPORT", export_animations=False,
    )
