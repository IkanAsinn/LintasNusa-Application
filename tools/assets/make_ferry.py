"""Models the double-ended car ferry "Selat Mayang" of the made-up operator
Lintas Nusa.

usage: python tools/assets/make_ferry.py [--draft]   (needs the bpy module and Pillow)
Writes godot/assets/ferry/ferry.glb and signs.webp. Origin in the middle of the
ship at the waterline; x starboard, y up, -z ahead. Only one half is modelled:
everything appears a second time, turned by 180 degrees, so the ship looks the
same whichever way she sails.

Measures the game relies on: car deck at 3.3 m, 14.4 m wide and 4.9 m high;
passenger deck at 8.9 m; sun deck at 11.9 m; ramps hinged at z = +-52.
"""

import math
import sys

import numpy as np

from shipkit import *

CAR, PASS, SUN = 3.3, 8.9, 11.9
SILL, NOSE = 52.0, 54.0
CLEAR, CASING = 7.2, 7.5
DOOR = 4.05
SALOON_X, SALOON_Z, RECESS_X = 6.9, 37.0, 5.9
RECESS = (17.5, 30.0)
# Stairs on the starboard side: from, run, steps, and the opening above them.
STAIR_X = (7.65, 9.0)
LOWER = (15.0, 0.26, 28, (18.9, 22.02))
UPPER = (24.5, 0.26, 15, (25.3, 28.14))
SUN_END, PASS_END = 44.5, 50.9
DECK_GREEN, HOLD_GREY = (0.24, 0.43, 0.35), (0.40, 0.46, 0.45)
CEILING = (0.80, 0.81, 0.78)
DRAFT = "--draft" in sys.argv


def lifebuoy_picture(draw, w, h, ink):
    r = h * 0.36
    x, y = h * 0.5, h * 0.5
    draw.ellipse((x - r, y - r, x + r, y + r), fill=ink)
    draw.ellipse((x - r / 2, y - r / 2, x + r / 2, y + r / 2), fill=(200, 40, 20))
    return h * 0.95


def ban_picture(draw, w, h, ink):
    r, x, y, t = h * 0.36, h * 0.5, h * 0.5, int(h * 0.07)
    draw.rectangle((x - r * 0.75, y - h * 0.04, x + r * 0.75, y + h * 0.05), fill=(30, 30, 30))
    draw.ellipse((x - r, y - r, x + r, y + r), outline=(200, 20, 20), width=t)
    draw.line((x - r * 0.68, y - r * 0.68, x + r * 0.68, y + r * 0.68), fill=(200, 20, 20), width=t)
    return h * 0.95


def warn_picture(draw, w, h, ink):
    x, y, r = h * 0.5, h * 0.5, h * 0.38
    draw.polygon([(x, y - r), (x + r * 1.05, y + r * 0.8), (x - r * 1.05, y + r * 0.8)], fill=(20, 20, 20))
    draw.polygon([(x, y - r * 0.72), (x + r * 0.76, y + r * 0.64), (x - r * 0.76, y + r * 0.64)], fill=(245, 200, 30))
    draw.rectangle((x - r * 0.08, y - r * 0.3, x + r * 0.08, y + r * 0.25), fill=(20, 20, 20))
    draw.ellipse((x - r * 0.1, y + r * 0.36, x + r * 0.1, y + r * 0.56), fill=(20, 20, 20))
    return h * 0.95


def arrow_picture(side):
    def draw_it(draw, w, h, ink):
        # A running figure would be nicer; an arrow is read from further away.
        x, y, r = h * 0.55, h * 0.5, h * 0.33
        s = side
        draw.polygon([(x + s * r, y), (x, y - r), (x, y - r * 0.4), (x - s * r, y - r * 0.4), (x - s * r, y + r * 0.4), (x, y + r * 0.4), (x, y + r)], fill=ink)
        return h * 1.05
    return draw_it


GREEN_SIGN, BLUE_SIGN, RED_SIGN = (8, 110, 62), (16, 66, 128), (176, 24, 20)
PAPER, INK = (242, 242, 236), (24, 26, 30)
PANELS = {
    "smoke": (500, 150, PAPER, (180, 20, 20), ["DILARANG", "MEROKOK"], ban_picture),
    "engine": (500, 150, PAPER, (180, 20, 20), ["MATIKAN", "MESIN"], warn_picture),
    "brake": (500, 150, (245, 200, 30), INK, ["PASANG", "REM TANGAN"], warn_picture),
    "stay": (620, 150, PAPER, (180, 20, 20), ["DILARANG TINGGAL", "DI DALAM KENDARAAN"], ban_picture),
    "speed": (300, 300, PAPER, (180, 20, 20), ["MAKS", "10", "km/jam"]),
    "height": (420, 150, (245, 200, 30), INK, ["TINGGI MAKS", "4,8 m"]),
    "up": (620, 130, GREEN_SIGN, PAPER, ["TANGGA KE", "RUANG PENUMPANG"], arrow_picture(1)),
    "up_left": (620, 130, GREEN_SIGN, PAPER, ["TANGGA KE", "RUANG PENUMPANG"], arrow_picture(-1)),
    "down": (560, 130, GREEN_SIGN, PAPER, ["KE GELADAK", "KENDARAAN"], arrow_picture(-1)),
    "sun": (560, 130, GREEN_SIGN, PAPER, ["KE GELADAK", "ATAS"], arrow_picture(1)),
    "muster": (420, 150, GREEN_SIGN, PAPER, ["TITIK", "KUMPUL A"], arrow_picture(1)),
    "vest": (620, 110, RED_SIGN, PAPER, ["BAJU PELAMPUNG"]),
    "ring": (420, 110, PAPER, (180, 60, 20), ["PELAMPUNG"], lifebuoy_picture),
    "hydrant": (330, 90, RED_SIGN, PAPER, ["HIDRAN"]),
    "extinguisher": (330, 90, RED_SIGN, PAPER, ["APAR"]),
    "crew": (520, 110, PAPER, (180, 20, 20), ["KHUSUS AWAK KAPAL"], ban_picture),
    "engine_room": (520, 110, PAPER, INK, ["KAMAR MESIN"]),
    "rail": (620, 110, (245, 200, 30), INK, ["JANGAN BERSANDAR", "DI PAGAR"], warn_picture),
    "saloon": (520, 110, BLUE_SIGN, PAPER, ["RUANG PENUMPANG"]),
    "toilet": (300, 110, BLUE_SIGN, PAPER, ["TOILET"]),
    "prayer": (330, 110, GREEN_SIGN, PAPER, ["MUSHOLLA"]),
    "canteen": (800, 130, (8, 92, 98), PAPER, ["KANTIN SELAT"]),
    "boat": (520, 130, PAPER, INK, ["SEKOCI", "50 ORANG"]),
    "raft": (420, 110, PAPER, INK, ["RAKIT PENOLONG"]),
    "map": (420, 520, (225, 238, 242), (20, 70, 110), ["DENAH", "KAPAL", "", ""]),
    "screen": (480, 270, (14, 40, 60), (190, 230, 240), ["KMP SELAT MAYANG", "Selamat datang", "di atas kapal"]),
    "step": (520, 90, (245, 200, 30), INK, ["AWAS TANGGA"], warn_picture),
    "head": (520, 90, (245, 200, 30), INK, ["AWAS KEPALA"], warn_picture),
    "queue": (900, 130, (8, 92, 98), PAPER, ["ANTREAN KENDARAAN"]),
    "ticket": (900, 130, (8, 92, 98), PAPER, ["LOKET KENDARAAN"]),
    "hall": (1000, 130, (8, 92, 98), PAPER, ["RUANG TUNGGU"]),
    "terminal": (1500, 180, (8, 92, 98), PAPER, ["PENYEBERANGAN"]),
    "terminal_small": (900, 90, (237, 153, 31), INK, ["LINTAS NUSA"]),
    "exit": (420, 130, GREEN_SIGN, PAPER, ["KELUAR"], arrow_picture(-1)),
    "ship": (620, 130, BLUE_SIGN, PAPER, ["KE KAPAL"], arrow_picture(1)),
    "stop": (420, 150, RED_SIGN, PAPER, ["BERHENTI", "DI GARIS"]),
    "closed": (300, 110, (30, 34, 38), (255, 120, 60), ["TUTUP"]),
    "open": (300, 110, (30, 34, 38), (90, 255, 130), ["BUKA"]),
    "price": (420, 520, PAPER, (8, 92, 98), ["TARIF", "Motor", "Mobil", "Bus", "Truk"]),
    "edge": (620, 130, (245, 200, 30), INK, ["AWAS TEPI DERMAGA"], warn_picture),
    "bay": (300, 130, BLUE_SIGN, PAPER, ["MASUK"], arrow_picture(-1)),
    "times": (620, 360, (20, 24, 28), (255, 190, 70), ["KEBERANGKATAN", "08.00  10.00  12.00", "14.00  16.00  18.00", "20.00  22.00  00.00"]),
}


def breadth(z):
    """Half the width of the slab sides."""
    return 9.3 - 1.7 * min(max(abs(z) - 36.0, 0.0) / 16.0, 1.0) ** 2


def edge(z):
    return breadth(z) + 0.1


def underwater(a, y):
    """Point of the lower hull; a runs from -1 to 1 along the ship."""
    k = 1.0 if y > 0.35 else 1 - 0.26 * ((0.35 - y) / 4.35) ** 1.4
    z = a * NOSE
    f = SILL
    h = breadth(z) if abs(z) <= f else breadth(f) * math.sqrt(max(0.0, 1 - ((abs(z) - f) / (NOSE - f)) ** 2))
    if y < -2.5:
        h -= 1.5 - math.sqrt(max(0.0, 1.5**2 - (-2.5 - y) ** 2))
    return max(h, 0.0), y, z * k


class Zone:
    """One node: painted parts, prints and glass."""

    def __init__(self):
        self.steel, self.sign, self.glass = Mesh(), Mesh(), Mesh()
        self.all = (self.steel, self.sign, self.glass)

    def room(self, room):
        for m in self.all:
            m.room = room


hull, hold, saloon, deck, top = (Zone() for _ in range(5))
solid = Mesh()
signs = Signs(PANELS)
lamps = []


def sign(zone, name, center, along, width, up=(0, 1, 0), glow=0.0, board=0.02):
    """A panel with a thin plate behind it."""
    height = width * PANELS[name][1] / PANELS[name][0]
    n = np.cross(along, up)
    signs.put(zone.sign, name, np.array(center, float) + n * (board + 0.004), along, up, width, height, glow)
    if board:
        zone.steel.beam(np.array(center, float) + n * board, center, width + 0.03, height + 0.03, GREY, up=up, bevel=0)


def lamp(zone, at, along, power=8.0, reach=9.0, size=(1.2, 0.14), drop=0.0, strength=0.6):
    """Tube lamp in a tray under a ceiling at `at`, seen from below."""
    m = zone.steel
    a, d = np.array(at, float), np.array(along, float)
    w, t = size
    c = a - (0, drop + 0.035, 0)
    m.beam(c - d * (w / 2 + 0.03), c + d * (w / 2 + 0.03), t, 0.07, WHITE, bevel=0)
    side = np.cross(d, (0, 1, 0)) * (t / 2 - 0.02)
    low = c - (0, 0.041, 0)
    m.poly([low - d * w / 2 - side, low + d * w / 2 - side, low + d * w / 2 + side, low - d * w / 2 + side], (0.98, 0.98, 0.95), LAMP, strength, (0, -1, 0))
    for s in (-1, 1) if drop > 0.05 else ():
        p = a + d * s * w * 0.35
        m.tube([p, p - (0, drop, 0)], 0.008, GREY, sides=4, caps=False)
    lamps.append((*(low - (0, 0.05, 0)), power, reach))


def flood(zone, at, way, power, reach):
    """Small floodlight on a wall at `at`, shining along `way`."""
    a, d = np.array(at, float), norm(np.array(way, float))
    side = norm(np.cross(d, (0, 1.0, 0)))
    up = np.cross(side, d)
    zone.steel.beveled(a + d * 0.12, np.array([0.17, 0.12, 0.07]), np.stack([side, up, -d]), 0.02, DARK, PAINT, 0.2)
    f = a + d * 0.194
    zone.steel.poly([f - side * 0.14 - up * 0.09, f + side * 0.14 - up * 0.09, f + side * 0.14 + up * 0.09, f - side * 0.14 + up * 0.09], WHITE, LAMP, 0.9, d)
    lamps.append((*(a + d * 0.5), power, reach))


# --- Hull -------------------------------------------------------------------------


PORTS = [(z - 1.3, z + 1.3, 6.45, 7.55, 0.30) for z in (-42, -36, -30, -24, -18, -12, -6, 0, 6, 28, 34, 40)]


def build_hull():
    b = hull.steel
    along = np.unique(np.concatenate([np.arange(-SILL, SILL + 0.1, 2.0), np.arange(-51, 52, 1.0)[np.abs(np.arange(-51, 52, 1.0)) > 38]]))
    side = lambda u, v: (breadth(u), v, u)
    rust = lambda q: 0.25 + 0.5 * math.exp(-max(0.0, q[1] - 2.9) / 0.8)
    b.sheet(side, along, [2.95, CAR + 0.1, 4.5, 5.75], TEAL, HULL, rust, flip=True)
    b.sheet(side, along, [5.75, 6.05], AMBER, HULL, 0.25, flip=True)
    b.sheet(side, along, [6.05, 7.0, 8.0, PASS], CREAM, HULL, 0.35, PORTS, flip=True)
    # Around the nose and below the water.
    ends = SILL / NOSE + (1 - SILL / NOSE) * np.sin(np.linspace(0, math.pi / 2, 9))
    a = np.concatenate([-ends[::-1], np.linspace(-SILL / NOSE, SILL / NOSE, 54)[1:-1], ends])
    low = lambda u, v: underwater(u, v)
    b.sheet(low, a, [0.72, 1.5, 2.45, 2.95], TEAL, HULL, 0.6, flip=True, drop=lambda u, v: abs(u) > SILL / NOSE and v > 2.45)
    b.sheet(low, a, [0.35, 0.72], (0.90, 0.90, 0.86), HULL, 0.8, flip=True)
    b.sheet(low, a, [-4.0, -3.6, -3.0, -2.5, -1.2, 0.0, 0.35], (0.50, 0.16, 0.13), ANTIFOUL, 0.5, flip=True)
    for hole in PORTS:
        b.tunnel(hole, side, lambda u, v: (CASING, v, u), CREAM, HULL, 0.5)
        b.frame(hole, lambda u, v, o: (breadth(u) + o, v, u), 0.07, 0.03, CREAM, PAINT, 0.4, (1, 0, 0))

    # Rubbing strakes with uprights between them.
    def strake(y, r, reach, tint):
        zs = np.concatenate([np.arange(-reach, reach, 2.0), [reach]])
        path = [(breadth(z) + 0.02, y, z) for z in zs]
        b.tube(path, r, tint, PAINT, 0.75, 6)
    strake(2.82, 0.17, SILL - 0.1, (0.20, 0.21, 0.22))
    strake(1.15, 0.14, SILL - 4, (0.20, 0.21, 0.22))
    strake(PASS - 0.12, 0.06, SILL - 0.1, CREAM)
    for z in np.arange(-45, 45.1, 3.0):
        b.tube([(breadth(z) + 0.02, 1.15, z), (breadth(z) + 0.02, 2.82, z)], 0.10, (0.20, 0.21, 0.22), PAINT, 0.8, 6, False)
    # Freeing ports at the edge of the car deck and the rust below them.
    for z in np.arange(-46.5, 47, 6.0):
        x = breadth(z)
        for k in (-0.22, 0.22):
            b.box((x - 0.02, CAR + 0.02, z + k - 0.16), (x + 0.012, CAR + 0.15, z + k + 0.16), (0.05, 0.05, 0.05), RUBBER, skip="x")
        for k, wide, long in ((-0.25, 0.16, 0.42), (0.18, 0.22, 0.44), (0.02, 0.10, 0.36)):
            h = CAR + 0.02 - long
            for s in (-1, 1):
                q = [(x + 0.006, CAR + 0.02, z + k), (x + 0.006, CAR + 0.02, z + k + s * wide), (x + 0.006, h, z + k + s * wide), (x + 0.006, h, z + k)]
                b.poly(q, TEAL, HULL, [1, 0.3, 0.3, 0.6] , (1, 0, 0))
    # Overboard discharges.
    for z, y in ((-21, 1.9), (-9, 2.1), (3, 1.9), (13, 2.1), (25, 1.9)):
        b.tube([(9.2, y, z), (9.42, y, z)], 0.10, (0.28, 0.22, 0.18), PAINT, 1.0, 10, False)
        b.disc((9.40, y, z), (1, 0, 0), 0.085, (0.03, 0.03, 0.03), RUBBER, sides=10)
    # Load line, draught marks, name and operator.
    x = breadth(0) + 0.005
    ring = np.linspace(0, 2 * math.pi, 25)
    for t0, t1 in zip(ring, ring[1:]):
        q = [(x + 0.006, 1.95 + r * math.sin(t), 1.0 + r * math.cos(t)) for r, t in ((0.15, t0), (0.18, t0), (0.18, t1), (0.15, t1))]
        b.poly(q, WHITE, HULL, 0.2, (1, 0, 0))
    b.box((x, 1.935, 0.75), (x + 0.007, 1.965, 1.25), WHITE, HULL, 0.2, skip="x")
    for s in (-1, 1):
        for i, text in enumerate(("2", "4", "6", "8", "1M", "2", "4")):
            z = s * 47.2
            b.letters(text, (breadth(z), 0.8 + 0.2 * i, z), (0, 0, -1), (0, 1, 0), 0.10, WHITE, HULL, 0.2, 0.02)
    forward = (0, 0, -1)
    b.letters("LINTAS NUSA", (9.3, 3.72, 0), forward, (0, 1, 0), 1.45, CREAM, HULL, 0.25, 0.010, space=1.06)
    for s in (-1, 1):
        z = s * 45.6
        slope = norm((breadth(z - 1) - breadth(z + 1), 0, -2.0))
        out = np.cross(slope, (0, 1, 0))
        base = np.array((breadth(z), 7.35, z)) + out * 0.035
        b.letters("SELAT MAYANG", base, slope, (0, 1, 0), 0.52, TEAL, HULL, 0.2, 0.0, space=1.04)
        b.letters("TANJUNG CONTOH", base - (0, 0.45, 0), slope, (0, 1, 0), 0.24, TEAL, HULL, 0.2, 0.0, space=1.08)
        anchor(b, s * 49.0)
    ends_of_hull(b)


def anchor(b, z):
    """Stockless anchor in its pocket."""
    x = breadth(z)
    t = (0.17, 0.17, 0.18)
    b.tube([(x + 0.02, 5.25, z), (x + 0.16, 5.12, z)], 0.20, t, PAINT, 0.9, 12)
    b.beam((x + 0.16, 5.15, z), (x + 0.20, 4.05, z), 0.16, 0.13, t, PAINT, 0.8, up=(1, 0, 0), bevel=0.02)
    b.beam((x + 0.18, 4.05, z - 0.48), (x + 0.18, 4.05, z + 0.48), 0.22, 0.24, t, PAINT, 0.9, bevel=0.04)
    for s in (-1, 1):
        b.beam((x + 0.18, 4.02, z + s * 0.42), (x + 0.26, 4.78, z + s * 0.52), 0.20, 0.07, t, PAINT, 0.7, up=(1, 0, 0), bevel=0.02)
    for s in (-1, 1):
        for k, wide in ((0.0, 0.32), (0.2, 0.2)):
            b.poly([(x + 0.008, 3.95, z + s * k), (x + 0.008, 3.95, z + s * (k + wide)), (x + 0.008, 3.0, z + s * (k + wide)), (x + 0.008, 3.0, z + s * k)], TEAL, HULL, [1, 0.4, 0.3, 0.5], (1, 0, 0))


def ends_of_hull(b):
    """What closes the ship at z = +52: nose, posts, and the beam over the door."""
    t = np.linspace(-math.pi / 2, math.pi / 2, 17)
    w = breadth(SILL)
    nose = [(w * math.sin(k), 2.45, SILL + (NOSE - SILL) * math.cos(k)) for k in t]
    b.poly(nose, DECK_GREEN, DECK, 0.3, (0, 1, 0))
    b.patch((-w, 2.45, SILL), (w, 2.45, SILL), (w, 2.95, SILL), (-w, 2.95, SILL), TEAL, HULL, 0.8, (0, 0, 1))
    b.patch((-w, 2.95, SILL), (w, 2.95, SILL), (w, CAR, SILL), (-w, CAR, SILL), TEAL, HULL, 0.9, (0, 0, 1))
    # Hinges of the ramp.
    for x in np.arange(-3.6, 3.7, 0.9):
        b.beam((x - 0.10, CAR - 0.16, SILL + 0.06), (x + 0.10, CAR - 0.16, SILL + 0.06), 0.16, 0.20, DARK, ZINC, 0.8, bevel=0.02)
    b.tube([(-4.0, CAR - 0.13, SILL + 0.07), (4.0, CAR - 0.13, SILL + 0.07)], 0.045, STEEL, ZINC, 0.4, 8)
    back = 51.2
    for s in (-1, 1):
        x0, x1 = s * DOOR, s * w
        for y0, y1, tint in ((CAR, 5.75, TEAL), (5.75, 6.05, AMBER), (6.05, PASS, CREAM)):
            b.patch((x0, y0, SILL), (x1, y0, SILL), (x1, y1, SILL), (x0, y1, SILL), tint, HULL, 0.6, (0, 0, 1), 1.5)
        b.patch((x0, CAR, back), (x0, CAR, SILL), (x0, PASS, SILL), (x0, PASS, back), CREAM, PAINT, 0.5, (-s, 0, 0), 1.5)
        b.patch((x0, CAR, back), (s * CASING, CAR, back), (s * CASING, 8.7, back), (x0, 8.7, back), CREAM, PAINT, 0.4, (0, 0, -1), 1.5)
        # Striped edges of the doorway, outside and in.
        b.patch((x0, CAR, SILL + 0.006), (x0 + s * 0.32, CAR, SILL + 0.006), (x0 + s * 0.32, 8.2, SILL + 0.006), (x0, 8.2, SILL + 0.006), YELLOW, HAZARD, 0.3, (0, 0, 1))
        b.patch((x0, CAR, back - 0.006), (x0 + s * 0.32, CAR, back - 0.006), (x0 + s * 0.32, 8.2, back - 0.006), (x0, 8.2, back - 0.006), YELLOW, HAZARD, 0.3, (0, 0, -1))
        b.patch((x0 - s * 0.004, CAR, back), (x0 - s * 0.004, CAR, SILL), (x0 - s * 0.004, 4.6, SILL), (x0 - s * 0.004, 4.6, back), YELLOW, HAZARD, 0.4, (-s, 0, 0))
        # Rollers and wires that lift the ramp, a floodlight, fairleads.
        x = s * 4.75
        b.beveled((x, 8.05, SILL + 0.14), np.array([0.22, 0.30, 0.16]), np.eye(3), 0.03, DARK, PAINT, 0.6)
        b.tube([(x - 0.10, 7.98, SILL + 0.32), (x + 0.10, 7.98, SILL + 0.32)], 0.17, STEEL, ZINC, 0.4, 14)
        b.beveled((s * 5.9, 8.35, SILL + 0.16), np.array([0.20, 0.13, 0.14]), np.eye(3), 0.02, DARK, PAINT, 0.2)
        b.poly([(s * 5.9 - 0.16, 8.25, SILL + 0.305), (s * 5.9 + 0.16, 8.25, SILL + 0.305), (s * 5.9 + 0.16, 8.45, SILL + 0.305), (s * 5.9 - 0.16, 8.45, SILL + 0.305)], WHITE, LAMP, 0.9, (0, 0, 1))
        for y in (4.2, 5.0):
            b.tube([(s * 6.2, y, SILL - 0.05), (s * 6.2, y, SILL + 0.03)], 0.26, DARK, PAINT, 0.9, 14, False)
            b.disc((s * 6.2, y, SILL + 0.012), (0, 0, 1), 0.2, BLACK, RUBBER, sides=14)
        # Ladder up the post.
        for q in np.arange(3.6, 8.7, 0.3):
            b.tube([(s * 7.05, q, SILL + 0.10), (s * 7.4, q, SILL + 0.10)], 0.011, WHITE, sides=5, caps=False)
        for q in (7.05, 7.4):
            b.tube([(s * q, 3.5, SILL + 0.10), (s * q, 8.8, SILL + 0.10)], 0.018, WHITE, sides=5)
        sign(hull, "speed", (s * 5.55, 6.9, SILL), (1, 0, 0), 0.62)
    # Beam over the door, set back so the raised ramp fits in front of it.
    front = 51.42
    b.patch((-DOOR, 8.22, front), (DOOR, 8.22, front), (DOOR, PASS, front), (-DOOR, PASS, front), CREAM, HULL, 0.6, (0, 0, 1))
    b.patch((-DOOR, 8.22, front + 0.004), (DOOR, 8.22, front + 0.004), (DOOR, 8.40, front + 0.004), (-DOOR, 8.40, front + 0.004), YELLOW, HAZARD, 0.3, (0, 0, 1))
    b.patch((-DOOR, 8.22, back - 0.3), (DOOR, 8.22, back - 0.3), (DOOR, 8.22, front), (-DOOR, 8.22, front), CREAM, PAINT, 0.5, (0, -1, 0))
    b.patch((-DOOR, 8.22, back - 0.3), (DOOR, 8.22, back - 0.3), (DOOR, 8.7, back - 0.3), (-DOOR, 8.7, back - 0.3), CREAM, PAINT, 0.4, (0, 0, -1))
    sign(hull, "height", (0, 8.62, front), (1, 0, 0), 1.0)
    lamps.append((0, 8.0, SILL + 1.2, 14.0, 14.0))
    lamps.append((-5.9, 8.2, SILL + 0.8, 8.0, 14.0))
    lamps.append((5.9, 8.2, SILL + 0.8, 8.0, 14.0))


# --- Car deck ---------------------------------------------------------------------


def build_hold():
    hold.room(HOLD)
    b = hold.steel
    b.patch((-CASING, CAR, 0), (CASING, CAR, 0), (CASING, CAR, SILL), (-CASING, CAR, SILL), HOLD_GREY, DECK, 0.5, (0, 1, 0), 1.3)
    doorway = (13.7, 14.9, CAR, 5.45, 0)
    wall = lambda u, v: (CASING, v, u)
    zs = np.arange(-51.2, 51.3, 1.6)
    b.sheet(wall, zs, [CAR, 4.45], (0.38, 0.52, 0.53), PAINT, 0.6, [(13.7, 14.9, CAR, 4.45, 0)])
    b.sheet(wall, zs, [4.45, 5.45, 6.45, 7.55, 8.7], CREAM, PAINT, 0.35, [(13.7, 14.9, 4.45, 5.45, 0), *PORTS])
    b.patch((-CASING, 8.7, 0), (CASING, 8.7, 0), (CASING, 8.7, 50.9), (-CASING, 8.7, 50.9), CEILING, PAINT, 0.3, (0, -1, 0), 1.5)
    # Frames on the sides; the beams under the deck stand on every second one.
    door_free = lambda z: not 13.4 < z < 15.2
    for i, z in enumerate(np.arange(-49.5, 50, 1.5)):
        if not door_free(z):
            continue
        port = any(h[0] - 0.12 < z < h[1] + 0.12 for h in PORTS)
        for y0, y1 in ((CAR, 6.3), (7.7, 8.7)) if port else ((CAR, 8.7),):
            for yy0, yy1, tint in ((y0, min(y1, 4.45), (0.38, 0.52, 0.53)), (max(y0, 4.45), y1, CREAM)):
                if yy1 > yy0:
                    b.box((7.235, yy0, z - 0.006), (CASING, yy1, z + 0.006), tint, PAINT, 0.45, skip="XyY", step=1.6)
                    b.box((7.215, yy0, z - 0.065), (7.235, yy1, z + 0.065), tint, PAINT, 0.45, skip="XyY", step=1.6)
    for z in np.arange(1.5, 50, 3.0):
        b.box((-7.24, 8.44, z - 0.007), (7.24, 8.7, z + 0.007), CEILING, PAINT, 0.4, skip="YxX", step=1.6)
        b.box((-7.24, 8.42, z - 0.09), (7.24, 8.44, z + 0.09), CEILING, PAINT, 0.4, skip="xX", step=1.6)
        for s in (-1, 1):
            # Knees in the corners.
            for side in (-1, 1):
                b.poly([(s * 7.24, 7.75, z + side * 0.007), (s * 7.24, 8.43, z + side * 0.007), (s * 6.6, 8.43, z + side * 0.007)], CEILING, PAINT, 0.5, (0, 0, side))
    bays = np.concatenate([[0], np.arange(1.5, 50, 3.0), [50.9]])
    for x in np.arange(-6.75, 7, 0.75):
        if abs(x) < 0.01:
            continue
        for z0, z1 in zip(bays, bays[1:]):
            b.box((x - 0.007, 8.57, z0), (x + 0.007, 8.7, z1), CEILING, PAINT, 0.45, skip="zZY", step=3.1)
    # Pipes: drenchers, fire main, cables in their tray, air trunks.
    pipes = [(1.95, 8.36, 0.040, RED), (5.05, 8.36, 0.040, RED), (6.12, 8.35, 0.057, (0.16, 0.42, 0.28)), (6.0, 8.33, 0.03, GREY), (0.42, 8.36, 0.022, DARK), (0.48, 8.36, 0.016, BLACK), (0.36, 8.36, 0.02, BLACK), (0.54, 8.36, 0.022, DARK)]
    zs = np.linspace(-50.5, 50.5, 14)
    for x, y, r, tint in pipes:
        b.tube([(x, y, z) for z in zs], r, tint, PAINT, 0.35, 8 if r > 0.03 else 5)
        if r > 0.035:
            for z in np.arange(-49.5, 50, 3.0):
                b.tube([(x, y, z - 0.03), (x, y, z + 0.03)], r + 0.012, GREY, ZINC, 0.4, 6)
        if tint is RED:
            for z in np.arange(-48, 49, 3.0):
                b.lathe((x, y - 0.13, z), [(0.028, 0), (0.026, 0.02), (0.012, 0.10)], (0.70, 0.52, 0.25), ZINC, 0.1, 5)
    for z in np.arange(-49.5, 50, 1.5):
        b.box((0.30, 8.325, z - 0.02), (0.60, 8.335, z + 0.02), STEEL, ZINC, 0.2, skip="Yxz")
    for x in (0.29, 0.61):
        b.box((x - 0.004, 8.325, -50), (x + 0.004, 8.40, 50), STEEL, ZINC, 0.2, skip="YzZ", step=4.5)
    for z0, z1 in ((-46, -20), (-14, 12), (17, 46)):
        b.box((6.42, 8.21, z0), (6.98, 8.42, z1), STEEL, ZINC, 0.3, step=2.6)
        for z in np.arange(z0 + 1.3, z1, 2.6):
            b.box((6.40, 8.205, z - 0.02), (7.0, 8.425, z + 0.02), GREY, ZINC, 0.4, skip="Y")
            if int(z * 10) % 3 != 1:
                b.box((6.408, 8.24, z + 0.5), (6.42, 8.39, z + 1.1), DARK, PAINT, 0.3, skip="X")
                for k in range(4):
                    b.box((6.40, 8.255 + 0.034 * k, z + 0.52), (6.412, 8.27 + 0.034 * k, z + 1.08), GREY, PAINT, 0.2, skip="XzZ")
    for z in np.arange(-48, 49, 6.0):
        lamp(hold, (3.5, 8.42, z), (0, 0, 1), 9.0, 11.0, drop=0.08, strength=0.75)
    markings(b)
    walls_of_hold(b)
    stairwell(b)


def markings(b):
    y = CAR + 0.007
    def line(x, z0, z1, wide, tint):
        b.patch((x - wide / 2, y, z0), (x + wide / 2, y, z0), (x + wide / 2, y, z1), (x - wide / 2, y, z1), tint, MARKING, 0.6, (0, 1, 0), 3.0)
    for x in (3.5, 7.0):
        line(x, -44, 44, 0.10, YELLOW if x > 5 else WHITE)
    line(0, 0, 44, 0.10, WHITE)
    b.patch((-7.0, y, 44), (7.0, y, 44), (7.0, y, 44.25), (-7.0, y, 44.25), YELLOW, MARKING, 0.6, (0, 1, 0))
    for i, x in enumerate((-5.25, -1.75, 1.75, 5.25)):
        # Read by drivers who come in at this end.
        b.letters(str(i + 1), (x, y, 41.6), (1, 0, 0), (0, 0, -1), 1.3, WHITE, MARKING, 0.5, 0.0)
        b.poly([(x - 0.08, y, 47.4), (x + 0.08, y, 47.4), (x + 0.08, y, 45.6), (x - 0.08, y, 45.6)], WHITE, MARKING, 0.6, (0, 1, 0))
        b.poly([(x - 0.35, y, 45.7), (x + 0.35, y, 45.7), (x, y, 44.7)], WHITE, MARKING, 0.6, (0, 1, 0))
    # A walkway to the stairs across the lanes.
    for x in np.arange(0.3, 6.9, 0.75):
        b.poly([(x, y, 13.7), (x + 0.4, y, 13.7), (x + 0.4, y, 14.9), (x, y, 14.9)], YELLOW, MARKING, 0.7, (0, 1, 0))
    b.letters("PEJALAN KAKI", (3.6, y, 15.35), (1, 0, 0), (0, 0, -1), 0.28, YELLOW, MARKING, 0.5, 0.0)
    # Pots to lash trucks to.
    for z in np.arange(-42, 43, 3.0):
        for x in (0.45, 3.05, 3.95, 6.55):
            if 13 < z < 15.5:
                continue
            at = np.array((x, y - 0.002, z))
            b.disc(at, (0, 1, 0), 0.115, (0.30, 0.31, 0.30), ZINC, 0.8, 8, 0.075)
            b.disc(at - (0, 0.004, 0), (0, 1, 0), 0.075, (0.07, 0.065, 0.06), RUBBER, 0.5, 8)
            b.beam(at + (-0.085, 0.003, 0), at + (0.085, 0.003, 0), 0.022, 0.012, STEEL, ZINC, 0.6, bevel=0)


def closed_door(zone, at, along, out, tint, width=0.8, height=1.95, wheel=False, window=True, sill=0.18):
    """Steel door on a wall: frame, leaf, dogs, handle. `at` is on the floor."""
    b = zone.steel
    a, u, n, up = np.array(at, float), norm(along), norm(out), np.array((0, 1.0, 0))
    p = lambda x, y, o: a + u * x + up * y + n * o
    w = width / 2
    for x in (-w - 0.04, w + 0.04):
        b.beam(p(x, sill, 0.03), p(x, height + 0.04, 0.03), 0.07, 0.06, tint, PAINT, 0.5, up=n)
    for y in (sill - 0.03, height + 0.04):
        b.beam(p(-w - 0.07, y, 0.03), p(w + 0.07, y, 0.03), 0.06, 0.07, tint, PAINT, 0.5)
    b.beam(p(0, sill, 0.025), p(0, height, 0.025), width, 0.03, tint, PAINT, 0.35, up=n, bevel=0.008)
    for y in (0.5, 1.6):
        b.beam(p(-w - 0.03, y, 0.06), p(-w + 0.16, y, 0.06), 0.03, 0.05, GREY, PAINT, 0.6)
        b.beam(p(w - 0.10, y, 0.065), p(w + 0.05, y + 0.05, 0.065), 0.025, 0.03, STEEL, ZINC, 0.4)
    if wheel:
        b.ring(p(0, 1.05, 0.10), n, 0.16, 0.012, STEEL, ZINC, 0.3, 12, 5)
        b.tube([p(0, 1.05, 0.03), p(0, 1.05, 0.10)], 0.016, STEEL, ZINC, 0.3, 6)
        for t in (0.5, 0.5 + math.pi / 2):
            d = (u * math.cos(t) + up * math.sin(t)) * 0.16
            b.tube([p(0, 1.05, 0.10) - d, p(0, 1.05, 0.10) + d], 0.008, STEEL, ZINC, 0.3, 5, False)
    else:
        b.tube([p(w - 0.12, 0.98, 0.04), p(w - 0.12, 0.98, 0.09), p(w - 0.26, 0.98, 0.09)], 0.011, STEEL, ZINC, 0.2, 6)
    if window:
        q = [p(x, y, 0.046) for x, y in outline((-0.16, 0.16, 1.32, 1.70, 0.07))]
        b.poly(q, (0.05, 0.07, 0.08), GELCOAT, 0, n)
        ring = [p(x, y, 0.046) for x, y in outline((-0.18, 0.18, 1.30, 1.72, 0.09))]
        b.tube(ring, 0.014, DARK, RUBBER, 0, 5, closed=True)


def hydrant(zone, at, along, out, label=True):
    b = zone.steel
    a, u, n = np.array(at, float), norm(along), norm(out)
    axes = np.stack([u, (0, 1.0, 0), np.cross(u, (0, 1.0, 0))])
    b.beveled(a + n * 0.12, np.array([0.33, 0.40, 0.12]), axes, 0.015, RED, PAINT, 0.35)
    b.beveled(a + n * 0.245, np.array([0.29, 0.36, 0.008]), axes, 0.004, (0.78, 0.13, 0.09), PAINT, 0.2)
    b.tube([a + u * 0.22 + n * 0.25, a + u * 0.22 + n * 0.28 , a + u * 0.22 + n * 0.28 - np.array((0, 0.10, 0))], 0.009, STEEL, ZINC, 0, 5)
    if label:
        signs.put(zone.sign, "hydrant", a + n * 0.256 + (0, 0.12, 0), np.cross((0, 1.0, 0), n), (0, 1, 0), 0.42)


def extinguisher(zone, at, out):
    b = zone.steel
    a, n = np.array(at, float), norm(out)
    c = a + n * 0.10
    b.lathe(c, [(0.02, 0), (0.075, 0.01), (0.078, 0.05), (0.078, 0.42), (0.05, 0.49), (0.022, 0.51), (0.022, 0.56)], RED, GELCOAT, 0.1, 8)
    b.beam(c + (0, 0.58, 0) - n * 0.03, c + (0, 0.60, 0) + n * 0.10, 0.022, 0.03, BLACK, RUBBER, bevel=0)
    side = np.cross((0, 1.0, 0), n)
    b.tube([c + (0, 0.55, 0), c + side * 0.10 + (0, 0.48, 0), c + side * 0.10 + (0, 0.22, 0)], 0.010, BLACK, RUBBER, sides=5)
    signs.put(zone.sign, "extinguisher", a + n * 0.012 + (0, 0.86, 0), np.cross((0, 1.0, 0), n), (0, 1, 0), 0.30)


def walls_of_hold(b):
    inward, x = (-1, 0, 0), CASING
    along = (0, 0, 1)
    # In the gaps between the frames, 1.5 m apart.
    for z in (-38.25, -20.25, 0.75, 24.75, 42.75):
        hydrant(hold, (x, 4.95, z), along, inward)
        b.tube([(x - 0.08, 5.35, z), (x - 0.08, 6.2 if abs(z) > 30 else 6.3, z), (x - 0.02, 6.35, z)], 0.032, RED, PAINT, 0.4, 7)
    for z in (-44.25, -32.25, -26.25, -8.25, 9.75, 30.75, 36.75):
        extinguisher(hold, (x, 4.35, z), inward)
    for z, tint in ((-15.75, GREY), (39.75, GREY), (-47.25, GREY)):
        closed_door(hold, (x, CAR, z), along, inward, tint, 0.76, 1.95, wheel=True, window=False)
        sign(hold, "crew" if z < 0 else "engine_room", (x, 5.72, z), along, 0.8)
    # Sockets for reefer trucks, and boxes of switches.
    for z in (-35.25, -14.25, 21.75, 27.75):
        b.beveled((x - 0.08, 4.75, z), np.array([0.08, 0.26, 0.20]), np.eye(3), 0.012, GREY, PAINT, 0.3)
        for k in (-0.09, 0.09):
            b.tube([(x - 0.15, 4.68, z + k), (x - 0.21, 4.65, z + k)], 0.045, BLUE, RUBBER, 0, 8)
        b.tube([(x - 0.06, 5.0, z), (x - 0.06, 6.2, z)], 0.014, GREY, PAINT, 0.2, 5, False)
    for name, places, wide in (("smoke", (-41.25, -11.25, 7.0, 33.75), 1.0), ("engine", (-29.25, 3.75, 45.75), 1.0), ("brake", (-23.25, 19.0, 48.4), 1.0), ("stay", (-5.25, 31.8, -50.2), 1.1)):
        for z in places:
            sign(hold, name, (7.235, 6.02, z), along, wide)
    sign(hold, "up", (7.235, 5.78, 12.6), along, 1.25)
    sign(hold, "up_left", (7.235, 5.78, 16.1), along, 1.25)
    # Lashing chains on hooks, wheel chocks, a coiled hose.
    for z in (-32.6, -26.6, -2.2, 5.3, 11.3, 45.3):
        for k in range(3):
            q = z + 0.18 * k
            b.tube([(7.44, 5.0, q - 0.05), (7.40, 4.4 - 0.1 * (k % 2), q - 0.045), (7.38, 4.2 - 0.1 * (k % 2), q), (7.40, 4.4 - 0.1 * (k % 2), q + 0.045), (7.44, 5.0, q + 0.05)], 0.013, STEEL, ZINC, 0.7, 5)
        b.beam((7.46, 5.02, z - 0.12), (7.46, 5.02, z + 0.56), 0.04, 0.05, DARK, PAINT, 0.4)
    for z in (-28.9, -10.6, 8.3, 29.6, 46.6):
        for k in range(3):
            q = z + 0.24 * k
            for s in (-1, 1):
                b.poly([(7.26, CAR, q + s * 0.08), (7.48, CAR, q + s * 0.08), (7.48, CAR + 0.17, q + s * 0.08)], YELLOW, PAINT, 0.5, (0, 0, s))
            b.poly([(7.26, CAR, q - 0.08), (7.26, CAR, q + 0.08), (7.48, CAR + 0.17, q + 0.08), (7.48, CAR + 0.17, q - 0.08)], YELLOW, HAZARD, 0.5, (-1, 1, 0))


def stairwell(b):
    """Behind the starboard casing: up from the car deck to the promenade."""
    x0, x1 = STAIR_X
    z0, run, count, (h0, h1) = LOWER
    in_x, out_x, a, e = CASING + 0.05, 9.12, 13.5, 23.0
    # The doorway, with a yellow rim.
    for z in (13.7, 14.9):
        b.patch((CASING, CAR, z), (in_x, CAR, z), (in_x, 5.45, z), (CASING, 5.45, z), YELLOW, PAINT, 0.4, (0, 0, 14.3 - z))
        b.beam((7.49, CAR, z), (7.49, 5.5, z), 0.10, 0.05, YELLOW, PAINT, 0.5, up=(1, 0, 0))
    b.patch((CASING, 5.45, 13.7), (in_x, 5.45, 13.7), (in_x, 5.45, 14.9), (CASING, 5.45, 14.9), YELLOW, PAINT, 0.4, (0, -1, 0))
    b.beam((7.49, 5.48, 13.65), (7.49, 5.48, 14.95), 0.05, 0.10, YELLOW, PAINT, 0.5)
    b.sheet(lambda u, v: (in_x, v, u), np.arange(a, e + 0.1, 1.1).tolist() + [e], [CAR, 4.6, 6.0, 7.4, 8.7], CREAM, PAINT, 0.3, [(13.7, 14.9, CAR, 5.45, 0)], flip=True)
    b.patch((out_x, CAR, a), (out_x, CAR, e), (out_x, PASS, e), (out_x, PASS, a), CREAM, PAINT, 0.3, (-1, 0, 0), 1.3)
    b.patch((in_x, CAR, a), (out_x, CAR, a), (out_x, 8.7, a), (in_x, 8.7, a), CREAM, PAINT, 0.3, (0, 0, 1), 1.3)
    b.patch((in_x, CAR, e), (out_x, CAR, e), (out_x, 8.7, e), (in_x, 8.7, e), CREAM, PAINT, 0.3, (0, 0, -1), 1.3)
    b.patch((CASING, CAR, a), (out_x, CAR, a), (out_x, CAR, e), (CASING, CAR, e), HOLD_GREY, DECK, 0.3, (0, 1, 0), 1.3)
    b.patch((in_x, 8.7, a), (out_x, 8.7, a), (out_x, 8.7, h0), (in_x, 8.7, h0), CREAM, PAINT, 0.3, (0, -1, 0), 1.3)
    b.stairs(x0, x1, z0, CAR, 0.2, run, count, DARK)
    lamp(hold, (8.3, 8.7, 14.6), (1, 0, 0), 6.0, 9.0, (0.6, 0.14))
    lamp(hold, (8.3, 8.7, 17.6), (1, 0, 0), 5.0, 9.0, (0.6, 0.14))
    sign(hold, "step", (8.3, 5.0, a), (-1, 0, 0), 0.7)
    sign(hold, "saloon", (out_x, 5.0, 14.6), (0, 0, 1), 0.9)


# --- Passenger deck ---------------------------------------------------------------


def deck_plate(b, y, end, hole, color, drop=None):
    """Top of a deck on the starboard half, with the opening for the stairs."""
    at = lambda u, v: (min(v, edge(u)), y, u)
    x0, x1 = hole[0]
    inner = np.array([0, 1.5, 3.0, 4.5, RECESS_X, SALOON_X, 7.65, 8.4, 9.4])
    zs = np.concatenate([np.arange(-36, 36.1, 1.5), RECESS, (-SALOON_Z, SALOON_Z), np.linspace(36, end, max(3, int((end - 36) / 1.4))), -np.linspace(36, end, max(3, int((end - 36) / 1.4)))])
    b.sheet(at, zs, inner, color, DECK, 0.4, [(hole[1][0], hole[1][1], x0, x1, 0)], look=(0, 1, 0), flip=False, drop=drop)


def hatch(b, y, thick, hole):
    """Lining and rim of a stair opening."""
    (x0, x1), (z0, z1) = hole
    for q, out in (([(x0, z0), (x0, z1)], (1, 0, 0)), ([(x1, z0), (x1, z1)], (-1, 0, 0)), ([(x0, z0), (x1, z0)], (0, 0, 1)), ([(x0, z1), (x1, z1)], (0, 0, -1))):
        (xa, za), (xb, zb) = q
        b.patch((xa, y - thick, za), (xb, y - thick, zb), (xb, y, zb), (xa, y, za), CREAM, PAINT, 0.4, out)
    b.box((x0 - 0.05, y, z0 - 0.05), (x0, y + 0.10, z1), YELLOW, PAINT, 0.4)
    b.box((x0 - 0.05, y, z0 - 0.05), (x1, y + 0.10, z0), YELLOW, PAINT, 0.4)


def saloon_wall():
    """Starboard half of the plan of the saloon, outward side to the left."""
    a, b = RECESS
    return [(SALOON_X, -SALOON_Z), (SALOON_X, a), (RECESS_X, a), (RECESS_X, b), (SALOON_X, b), (SALOON_X, SALOON_Z), (-SALOON_X, SALOON_Z)]


def glazed_wall(a, c, windows, doors):
    """Wall between two corners (x, z), outside and in."""
    a, c = np.array((a[0], 0, a[1]), float), np.array((c[0], 0, c[1]), float)
    size = np.linalg.norm(c - a)
    u = (c - a) / size
    n = np.cross((0, 1.0, 0), u)
    at = lambda s, y, o=0.0: a + u * s + (0, y, 0) + n * o
    out, inside = lambda s, y: at(s, y), lambda s, y: at(s, y, -0.09)
    b, m = deck.steel, saloon.steel
    grid = np.linspace(0, size, max(2, int(size / 1.6) + 1))
    b.sheet(out, grid, [PASS, 9.35], TEAL, HULL, 0.35, look=n, flip=np.dot(np.cross(u, (0, 1, 0)), n) < 0)
    flip = np.dot(np.cross(u, (0, 1, 0)), n) < 0
    b.sheet(out, grid, [9.35, 10.3, 11.65], CREAM, HULL, 0.3, windows, look=n, flip=flip)
    m.sheet(inside, grid, [8.93, 10.3, 11.45], (0.86, 0.84, 0.76), PANEL, 0, windows, look=-n, flip=not flip)
    for w in windows:
        b.tunnel(w, out, inside, CREAM, PAINT, 0.4)
        b.frame(w, at, 0.055, 0.018, DARK, RUBBER, 0, n)
        saloon.glass.poly([at(*q, -0.045) for q in outline(w)], WHITE, out=n)
    for s, name in doors:
        closed_door(deck, at(s, PASS), u, n, (0.80, 0.52, 0.14), 0.86, 1.98)
        if name:
            sign(deck, name, at(s, 11.17), np.cross((0, 1.0, 0), n), 0.9 if name in ("saloon", "crew") else 0.6)


def build_saloon():
    saloon.room(SALOON)
    b = deck.steel
    points = saloon_wall()
    row = lambda s0, s1, w=1.35, gap=0.62: [(s, s + w, 9.85, 10.95, 0.20) for s in np.arange(s0, s1 - w + 0.01, w + gap)]
    # Distances run from the corner each wall starts at.
    layout = [
        (row(0.9, 14.0) + row(16.6, 33.8) + row(36.4, 53.6), [(15.0, "saloon"), (35.0, "toilet")]),
        ([], []),
        (row(2.3, 12.0), [(1.2, "prayer")]),
        ([], []),
        (row(0.8, 6.6), []),
        (row(0.7, 4.5) + row(9.7, 13.5), [(5.6, "saloon"), (8.2, None)]),
    ]
    for (p, q), (windows, doors) in zip(zip(points, points[1:]), layout):
        glazed_wall(p, q, windows, doors)
    m = saloon.steel
    x, z = SALOON_X - 0.09, SALOON_Z - 0.09
    m.patch((-x, 8.93, 0), (x, 8.93, 0), (x, 8.93, z), (-x, 8.93, z), (0.62, 0.66, 0.66), FLOOR, 0, (0, 1, 0), 1.6)
    m.patch((-x, 11.45, 0), (x, 11.45, 0), (x, 11.45, z), (-x, 11.45, z), (0.90, 0.90, 0.86), PANEL, 0, (0, -1, 0), 1.6)
    for q in np.arange(3, 36, 3.0):
        for k in (-4.4, 0, 4.4):
            lamp(saloon, (k, 11.45, q), (0, 0, 1), 5.0, 7.0, (1.2, 0.30), 0, 0.55)
    seats = seat_row()
    for q in np.arange(5.2, 34.5, 1.36):
        m.add(seats[8], (0, 8.93, q))
        for s in (-1, 1):
            if s < 0 or not RECESS[0] - 0.6 < q < RECESS[1] + 0.6:
                m.add(seats[5], (s * 4.55, 8.93, q))
            else:
                m.add(seats[3], (4.25, 8.93, q))
    for q in (10, 24):
        for s in (-1, 1):
            m.tube([(s * 2.5, 8.93, q), (s * 2.5, 11.45, q)], 0.09, (0.80, 0.80, 0.76), PANEL, sides=10, caps=False)
    # Canteen amidships.
    m.box((-2.6, 8.93, 2.0), (2.6, 9.98, 2.6), TEAL, PANEL, bevel=0.03)
    m.box((-2.7, 9.98, 1.95), (2.7, 10.03, 2.72), TEAK, WOOD, bevel=0.01)
    m.box((-2.9, 8.93, 0.0), (2.9, 11.45, 0.06), (0.75, 0.73, 0.64), PANEL)
    signs.put(saloon.sign, "canteen", (0, 11.05, 0.10), (1, 0, 0), (0, 1, 0), 3.4, glow=0.7)
    rng = np.random.default_rng(5)
    for y in (9.5, 9.95, 10.4):
        m.box((-2.5, y - 0.03, 0.06), (2.5, y, 0.36), TEAK, WOOD)
        for k in np.arange(-2.4, 2.4, 0.13):
            tint = [(0.75, 0.15, 0.1), (0.9, 0.7, 0.2), (0.15, 0.4, 0.65), (0.2, 0.5, 0.25), (0.9, 0.88, 0.8)][rng.integers(5)]
            m.box((k, y, 0.10), (k + 0.095, y + 0.16 + 0.12 * rng.random(), 0.28), tint, PANEL, skip="yz")
    signs.put(saloon.sign, "screen", (0, 10.75, SALOON_Z - 0.12), (-1, 0, 0), (0, 1, 0), 1.5, glow=0.9)
    signs.put(saloon.sign, "map", (3.0, 10.3, SALOON_Z - 0.10), (-1, 0, 0), (0, 1, 0), 0.8)


def seat_row():
    """Moulded seats on a rail: rows of 3, 5 and 8, looking to -z."""
    made = {}
    shape = np.array([(-0.24, 0.40), (-0.20, 0.44), (0.10, 0.41), (0.20, 0.47), (0.27, 0.72), (0.31, 0.95)])
    for count in (3, 5, 8):
        m = Mesh()
        m.room = SALOON
        wide = 0.52
        for i in range(count):
            x = (i - (count - 1) / 2) * wide
            tint = (0.10, 0.34, 0.50)
            for flip in (False, True):
                m.sheet(lambda u, v: (x + u, np.interp(v, range(6), shape[:, 1]) - 0.025 * flip, np.interp(v, range(6), shape[:, 0]) + 0.02 * flip), [-0.225, 0.225], range(6), tint, VINYL, 0, flip=not flip)
        half = count * wide / 2
        m.beam((-half, 0.36, 0.06), (half, 0.36, 0.06), 0.05, 0.05, GREY, bevel=0)
        for x in (-half + 0.35, half - 0.35):
            m.beam((x, 0, 0.06), (x, 0.36, 0.06), 0.05, 0.05, GREY, bevel=0)
            m.box((x - 0.03, 0, -0.16), (x + 0.03, 0.03, 0.28), GREY)
        made[count] = m
    return made


def bench(length=1.8):
    """Slatted seat along x with its back towards +z."""
    m = Mesh()
    w = length / 2
    for z in (-0.155, 0.0, 0.155):
        m.box((-w, 0.42, z - 0.065), (w, 0.455, z + 0.065), TEAK, WOOD, 0.3, bevel=0.010)
    for y, z in ((0.63, 0.24), (0.82, 0.28)):
        m.beam((-w, y, z), (w, y, z), 0.03, 0.13, TEAK, WOOD, 0.3, up=(0, 1, 0.2), bevel=0)
    for x in (-w + 0.2, w - 0.2):
        m.beam((x, 0, -0.17), (x, 0.41, -0.17), 0.04, 0.04, WHITE, PAINT, 0.5, bevel=0)
        m.beam((x, 0, 0.17), (x, 0.42, 0.19), 0.04, 0.04, WHITE, PAINT, 0.5, bevel=0)
        m.beam((x, 0.42, 0.22), (x, 0.94, 0.33), 0.04, 0.03, WHITE, PAINT, 0.4, bevel=0)
        m.beam((x, 0.40, -0.2), (x, 0.40, 0.23), 0.04, 0.035, WHITE, PAINT, 0.4, bevel=0)
    return m


def life_ring(zone, at, out):
    """Orange and white ring in an orange holder."""
    b = zone.steel
    a, n = np.array(at, float), norm(out)
    u = np.cross((0, 1.0, 0), n)
    axes = np.stack([u, (0, 1.0, 0), np.cross(u, (0, 1.0, 0))])
    b.beveled(a + n * 0.02, np.array([0.42, 0.44, 0.02]), axes, 0.012, ORANGE, GELCOAT, 0.2)
    b.beveled(a + n * 0.08 - (0, 0.41, 0), np.array([0.40, 0.03, 0.08]), axes, 0.012, ORANGE, GELCOAT, 0.2)
    c = a + n * 0.095
    b.ring(c, n, 0.29, 0.058, ORANGE, GELCOAT, 0.1, 24, 5, colors=[ORANGE, WHITE] * 4)
    line = [c + (u * math.cos(t) + np.array((0, 1.0, 0)) * math.sin(t)) * (0.345 + 0.02 * math.cos(4 * t)) + n * 0.03 for t in np.linspace(0, 2 * math.pi, 17)[:-1]]
    b.tube(line, 0.007, WHITE, ROPE, 0, 3, closed=True)


def vest_locker():
    m = Mesh()
    m.box((-0.75, 0.05, -0.28), (0.75, 0.86, 0.28), ORANGE, GELCOAT, 0.2, bevel=0.03)
    m.box((-0.78, 0.86, -0.31), (0.78, 0.92, 0.31), ORANGE, GELCOAT, 0.1, bevel=0.02)
    for x in (-0.6, 0.6):
        m.box((x - 0.05, 0, -0.24), (x + 0.05, 0.05, 0.24), DARK)
    for x in (-0.4, 0.4):
        m.box((x - 0.04, 0.78, -0.31), (x + 0.04, 0.88, -0.28), STEEL, ZINC, bevel=0.004)
    return m


def put_box(center, half, turn=0.0):
    """A block people and cars bump into."""
    c, h = np.array(center, float), np.array(half, float)
    if turn:
        cs, sn = math.cos(turn), math.sin(turn)
        axes = np.array([[cs, 0, -sn], [0, 1, 0], [sn, 0, cs]])
        solid.beam(c - axes[2] * h[2], c + axes[2] * h[2], 2 * h[0], 2 * h[1], WHITE, bevel=0)
    else:
        solid.box(c - h, c + h, WHITE)


def rail(zone, path, **more):
    """A railing one can lean on."""
    zone.steel.railing(path, **more)
    for a, b in zip(path, path[1:]):
        a, b = np.array(a, float), np.array(b, float)
        solid.beam(a + (0, 0.55, 0), b + (0, 0.55, 0), 0.06, 1.1, WHITE, bevel=0)


def side_path(y, end, inset=0.12, step=2.0):
    zs = [-end, *[-z for z in np.arange(36, end, step)[::-1]], *np.arange(36, end, step), end]
    return [(edge(z) - inset, y, z) for z in zs]


def build_deck():
    b = deck.steel
    hole = (STAIR_X, LOWER[3])
    inside = lambda u, v: abs(u) < SALOON_Z and v < (RECESS_X if RECESS[0] < u < RECESS[1] else SALOON_X)
    deck_plate(b, PASS, PASS_END, hole, DECK_GREEN, inside)
    hatch(b, PASS, 0.2, hole)
    # Waterway along the edge, railing, and the solid ends above the doors.
    path = side_path(PASS, PASS_END)
    for p, q in zip(path, path[1:]):
        b.beam(np.array(p) + (0.06, 0.05, 0), np.array(q) + (0.06, 0.05, 0), 0.10, 0.10, CREAM, PAINT, 0.6)
    rail(deck, path)
    w = edge(PASS_END) - 0.12
    z = PASS_END
    b.patch((-w, PASS, z), (w, PASS, z), (w, PASS + 1.08, z), (-w, PASS + 1.08, z), CREAM, PAINT, 0.5, (0, 0, -1), 1.6)
    b.patch((-w - 0.02, PASS - 0.02, z + 0.02), (w + 0.02, PASS - 0.02, z + 0.02), (w + 0.02, PASS + 1.08, z + 0.02), (-w - 0.02, PASS + 1.08, z + 0.02), CREAM, HULL, 0.5, (0, 0, 1), 1.6)
    b.beam((-w - 0.05, PASS + 1.11, z + 0.01), (w + 0.05, PASS + 1.11, z + 0.01), 0.16, 0.07, TEAK, WOOD, 0.3, bevel=0.015)
    for x in np.arange(-6.8, 6.9, 1.36):
        for s in (-1, 1):
            b.poly([(x + s * 0.006, PASS, z), (x + s * 0.006, PASS + 0.95, z), (x + s * 0.006, PASS, z - 0.42)], CREAM, PAINT, 0.5, (s, 0, 0))
    solid.box((-w, PASS, z - 0.04), (w, PASS + 1.1, z + 0.06), WHITE)
    # From the posts of the hull back to this plate.
    b.patch((-breadth(SILL), PASS, z + 0.02), (breadth(SILL), PASS, z + 0.02), (breadth(SILL), PASS, SILL), (-breadth(SILL), PASS, SILL), CREAM, PAINT, 0.5, (0, 1, 0), 2.0)

    # Rails around the stairs.
    x0, (h0, h1) = STAIR_X[0], LOWER[3]
    rail(deck, [(x0 - 0.04, PASS, h1), (x0 - 0.04, PASS, h0 - 0.04), (9.2, PASS, h0 - 0.04)])
    z0, run, count, _ = UPPER
    b.stairs(*STAIR_X, z0, PASS, 0.2, run, count, DECK_GREEN)
    for z in (h1 + 0.35, z0 - 0.35):
        b.letters("AWAS LICIN", (8.32, PASS + 0.004, z + 0.1), (1, 0, 0), (0, 0, -1), 0.13, YELLOW, MARKING, 0.4, 0.0)
    sign(deck, "down", (8.32, PASS + 0.62, h0 - 0.08), (1, 0, 0), 0.9)
    sign(deck, "sun", (8.32, 11.38, UPPER[3][0] - 0.03), (-1, 0, 0), 0.8)

    # Pillars and beams under the sun deck, lamps, loudspeakers.
    for z in np.arange(-42, 42.1, 4.2):
        x = edge(z) - 0.12
        b.tube([(x, PASS, z), (x, 11.66, z)], 0.055, WHITE, PAINT, 0.4, 10, False)
        b.lathe((x, PASS, z), [(0.10, 0), (0.10, 0.015), (0.06, 0.05)], WHITE, PAINT, 0.6, 10)
    b.sheet(lambda u, v: (min(v, edge(u)), 11.65, u), np.concatenate([np.arange(-36, 36.1, 1.8), RECESS, (-SALOON_Z, SALOON_Z), np.linspace(36, SUN_END, 6), -np.linspace(36, SUN_END, 6)]), [0, 2, 4, RECESS_X, SALOON_X, 7.65, 8.4, 9.4], CEILING, PAINT, 0.35, [(*UPPER[3], *STAIR_X, 0)], flip=True, look=(0, -1, 0), drop=inside)
    for z in np.arange(-44, 44.1, 1.6):
        low = SALOON_X if abs(z) < SALOON_Z else 0.0
        if UPPER[3][0] - 0.1 < z < UPPER[3][1] + 0.1:
            continue
        if RECESS[0] < z < RECESS[1]:
            low = RECESS_X
        b.box((low, 11.53, z - 0.006), (edge(z) - 0.1, 11.65, z + 0.006), CEILING, PAINT, 0.5, skip="YxX", step=2.2)
    for z in np.arange(-34, 34.1, 5.3):
        x = 7.9 if not RECESS[0] < z < RECESS[1] else 6.75
        lamp(deck, (x, 11.56, z), (0, 0, 1), 4.0, 8.0, (0.6, 0.16), 0, 0.5)
    for x in (-5.0, 0.0, 5.0):
        lamp(deck, (x, 11.56, 41.0), (1, 0, 0), 5.0, 9.0, (0.6, 0.16), 0, 0.5)
    furnish_promenade(b)
    build_sun_deck(b)


def furnish_promenade(b):
    seat = bench(1.8)
    seats = [z for z in np.arange(-34.6, 35, 3.94)]
    blocked = [(-23.2, -20.8), (-3.2, -0.8), (16.0, 31.6)]
    for z in seats:
        if any(p - 0.9 < z < q + 0.9 for p, q in blocked):
            continue
        # Back to the wall, looking at the sea.
        b.add(seat, (7.28, PASS, z), -math.pi / 2)
        put_box((7.22, PASS + 0.3, z), (0.24, 0.3, 0.9))
    locker = vest_locker()
    for z, x in ((-19.2, 7.23), (9.0, 7.23), (31.9, 7.23)):
        b.add(locker, (x, PASS, z), -math.pi / 2)
        put_box((x, PASS + 0.46, z), (0.3, 0.46, 0.76))
        signs.put(deck.sign, "vest", (x + 0.292, PASS + 0.46, z), (0, 0, -1), (0, 1, 0), 1.1)
    for x in (-3.4, 3.4):
        b.add(locker, (x, PASS, 37.36), math.pi)
        put_box((x, PASS + 0.46, 37.36), (0.76, 0.46, 0.3))
        signs.put(deck.sign, "vest", (x, PASS + 0.46, 37.652), (1, 0, 0), (0, 1, 0), 1.1)
    for z in np.arange(-40, 40.1, 8.0):
        life_ring(deck, (edge(z) - 0.17, PASS + 0.62, z), (-1, 0, 0))
    # On the terrace: rows of benches that look forward.
    for z in (40.3, 42.3, 44.6):
        for x in (-4.1, -2.1, 2.1, 4.1):
            b.add(seat, (x, PASS, z), math.pi)
            put_box((x, PASS + 0.3, z), (0.9, 0.3, 0.25))
    for x, name in ((-6.0, "muster"), (6.0, "smoke"), (4.75, "rail")):
        sign(deck, name, (x, 10.6, SALOON_Z + 0.0), (1, 0, 0), 0.9)
    for z in (-20.0, 13.4):
        hydrant(deck, (6.9, PASS + 0.75, z - 1.8), (0, 0, 1), (1, 0, 0))
    for z in (-28.6, 1.2, 35.6):
        extinguisher(deck, (6.9, PASS + 0.35, z), (1, 0, 0))
    # Mooring gear behind the bulwark.
    winch = Mesh()
    winch.box((-0.9, 0, -0.35), (0.9, 0.12, 0.35), DARK, PAINT, 0.7, bevel=0.02)
    winch.tube([(-0.45, 0.48, 0), (0.35, 0.48, 0)], 0.17, (0.80, 0.76, 0.62), ROPE, 0.3, 14)
    for x in (-0.47, 0.37):
        winch.tube([(x - 0.02, 0.48, 0), (x + 0.02, 0.48, 0)], 0.33, TEAL, PAINT, 0.5, 18)
    winch.tube([(-0.95, 0.48, 0), (-0.86, 0.48, 0), (-0.74, 0.48, 0), (-0.6, 0.48, 0), (-0.47, 0.48, 0)], [0.17, 0.13, 0.11, 0.14, 0.10], STEEL, ZINC, 0.5, 12)
    winch.box((0.45, 0.12, -0.28), (0.85, 0.78, 0.28), TEAL, PAINT, 0.5, bevel=0.04)
    winch.tube([(0.65, 0.5, 0.28), (0.65, 0.5, 0.55)], 0.13, TEAL, PAINT, 0.3, 12)
    for s in (-1, 1):
        b.add(winch, (s * 4.6, PASS, 48.6), 0 if s > 0 else math.pi)
        put_box((s * 4.6, PASS + 0.45, 48.6), (0.95, 0.45, 0.45))
        for x in (1.6, 6.6):
            twin_bollard(b, (s * x, PASS, 49.4))
        b.beveled((s * 3.2, PASS + 0.42, PASS_END + 0.02), np.array([0.42, 0.20, 0.12]), np.eye(3), 0.05, DARK, PAINT, 0.7)
        for k in (0.13, -0.13):
            b.poly([(s * 3.2 + x, PASS + 0.42 + y, PASS_END + 0.02 + k) for x, y in outline((-0.28, 0.28, -0.10, 0.10, 0.09))], (0.02, 0.02, 0.02), RUBBER, 0, (0, 0, k))
    # A coil of rope.
    for k in range(4):
        b.ring((0.0, PASS + 0.05 + 0.08 * k, 48.9), (0, 1, 0), 0.38 - 0.02 * k, 0.042, (0.72, 0.66, 0.50), ROPE, 0.3, 18, 6)
    # Muster marks on the deck.
    b.letters("A", (0, PASS + 0.004, 46.9), (1, 0, 0), (0, 0, -1), 0.9, WHITE, MARKING, 0.4, 0.0)
    b.disc((0, PASS + 0.002, 46.45), (0, 1, 0), 0.92, (0.05, 0.42, 0.25), MARKING, 0.3, 28)


def twin_bollard(b, at, size=1.0):
    x, y, z = at
    b.box((x - 0.42 * size, y, z - 0.17 * size), (x + 0.42 * size, y + 0.04, z + 0.17 * size), DARK, PAINT, 0.8, bevel=0.01)
    for s in (-1, 1):
        b.lathe((x + s * 0.24 * size, y, z), [(0.115 * size, 0.03), (0.115 * size, 0.40 * size), (0.14 * size, 0.42 * size), (0.14 * size, 0.47 * size), (0.10 * size, 0.49 * size)], DARK, PAINT, 0.6, 14)
    put_box((x, y + 0.25 * size, z), (0.38 * size, 0.25 * size, 0.14 * size))


# --- Sun deck ---------------------------------------------------------------------


def build_sun_deck(b):
    hole = (STAIR_X, UPPER[3])
    deck_plate(b, SUN, SUN_END, hole, DECK_GREEN)
    hatch(b, SUN, 0.25, hole)
    side = lambda u, v: (edge(u), v, u)
    zs = np.concatenate([np.arange(-36, 36.1, 3.0), np.linspace(36, SUN_END, 6), -np.linspace(36, SUN_END, 6)])
    b.sheet(side, zs, [11.52, 11.72], AMBER, HULL, 0.4, flip=True)
    b.sheet(side, zs, [11.72, SUN], CREAM, HULL, 0.5, flip=True)
    b.sheet(lambda u, v: (edge(u) - 0.10, v, u), zs, [11.52, 11.65], CEILING, PAINT, 0.4)
    w = edge(SUN_END)
    for y0, y1, tint in ((11.52, 11.72, AMBER), (11.72, SUN, CREAM)):
        b.patch((-w, y0, SUN_END), (w, y0, SUN_END), (w, y1, SUN_END), (-w, y1, SUN_END), tint, HULL, 0.5, (0, 0, 1), 2.5)
    b.patch((-w, 11.52, SUN_END - 0.1), (w, 11.52, SUN_END - 0.1), (w, 11.65, SUN_END - 0.1), (-w, 11.65, SUN_END - 0.1), CEILING, PAINT, 0.5, (0, 0, -1), 2.5)
    # The boats take the place of the railing.
    path = side_path(SUN, SUN_END - 0.1)
    straight = 9.28
    ends = [p for p in path if p[2] <= -36], [p for p in path if p[2] >= 36]
    for a, c in ((-36, -17.8), (-9.2, 9.2), (17.8, 36)):
        rail(deck, [(straight, SUN, a), (straight, SUN, c)])
    for q in ends:
        rail(deck, q)
    z = SUN_END - 0.1
    x = edge(z) - 0.12
    rail(deck, [(x, SUN, z), (-x, SUN, z)])
    x0, (h0, h1) = STAIR_X[0], UPPER[3]
    rail(deck, [(x0 - 0.04, SUN, h1), (x0 - 0.04, SUN, h0 - 0.04), (9.28, SUN, h0 - 0.04)])
    sign(deck, "down", (8.32, SUN + 0.62, h0 - 0.08), (1, 0, 0), 0.9)
    seat = bench(1.8)
    # Shade over the benches.
    for z in np.arange(11.2, 27.5, 3.1):
        for s, turn in ((1, -math.pi / 2), (-1, math.pi / 2)):
            for x in (0.32, 2.5):
                b.add(seat, (s * x, SUN, z), turn)
                put_box((s * (x - 0.04), SUN + 0.3, z), (0.26, 0.3, 0.9))
    for z in (9.4, 15.4, 21.4, 27.4):
        for s in (-1, 1):
            b.tube([(s * 3.4, SUN, z), (s * 3.4, 14.34, z)], 0.05, WHITE, PAINT, 0.4, 10, False)
            b.lathe((s * 3.4, SUN, z), [(0.11, 0), (0.11, 0.015), (0.055, 0.04)], WHITE, PAINT, 0.6, 8)
            put_box((s * 3.4, SUN + 1.2, z), (0.06, 1.2, 0.06))
        b.tube([(-3.7, 14.30, z), (0, 14.62, z), (3.7, 14.30, z)], 0.04, WHITE, PAINT, 0.3, 8)
    for s in (-1, 1):
        b.beam((s * 3.4, 14.34, 8.9), (s * 3.4, 14.34, 27.9), 0.06, 0.08, WHITE, PAINT, 0.3, bevel=0)
        q = [(0, 14.68, 8.8), (0, 14.68, 28.0), (s * 3.85, 14.35, 28.0), (s * 3.85, 14.35, 8.8)]
        b.patch(*q, (0.86, 0.87, 0.84), SHEET, 0.4, (0, 1, 0), 2.4)
        b.patch(*[(x, y - 0.03, z) for x, y, z in q], (0.80, 0.81, 0.78), SHEET, 0.2, (0, -1, 0), 2.4)
    for z in (12.4, 18.4, 24.4):
        lamp(deck, (0, 14.60, z), (0, 0, 1), 5.0, 8.0, (0.9, 0.14), 0.03, 0.5)
    for z in np.arange(-32, 33, 8.0):
        if abs(abs(z) - 13.5) > 5 and not UPPER[3][0] - 1 < z < UPPER[3][1] + 1:
            life_ring(deck, (9.24, SUN + 0.62, z), (-1, 0, 0))


def mushroom(b, at, r=0.32, h=0.9, tint=CREAM):
    b.lathe(at, [(r, 0), (r * 0.62, 0.05), (r * 0.6, h * 0.62), (r * 1.25, h * 0.64), (r * 1.32, h * 0.72), (r * 1.1, h * 0.92), (r * 0.5, h), (0, h * 1.01)], tint, PAINT, 0.5, 12)
    put_box(np.array(at) + (0, h / 2, 0), (r, h / 2, r))


def funnel(b, x):
    """Straight, so it looks alike from ahead and astern."""
    base = 12.3
    b.box((x - 1.35, SUN, -2.9), (x + 1.35, base, 2.9), CREAM, PAINT, 0.5, bevel=0.03)
    at = lambda y, s: (x, y, 0, 1.05 * s, 2.45 * s, 0.55 * s)
    b.loft([at(base, 1.0), at(14.2, 0.97), at(15.4, 0.95)], TEAL, HULL, 0.3, False)
    b.loft([at(15.4, 0.95), at(16.0, 0.938)], AMBER, HULL, 0.3, False)
    b.loft([at(16.0, 0.938), at(16.3, 0.932)], WHITE, HULL, 0.3, False)
    b.loft([at(16.3, 0.932), at(17.5, 0.91)], TEAL, HULL, 0.4, False)
    b.loft([at(17.5, 0.96), at(17.62, 0.96)], BLACK, PAINT, 0.6)
    for z in (-1.3, -0.3, 0.8, 1.5):
        r = 0.26 if z != 0.8 else 0.16
        b.tube([(x, 17.5, z), (x, 18.25, z), (x + 0.0, 18.42, z + (0.12 if z > 0 else -0.12))], r, (0.16, 0.14, 0.13), PAINT, 0.9, 14, False)
        b.disc((x, 18.25, z), (0, 1, 0), r * 0.98, (0.01, 0.01, 0.01), RUBBER, sides=14)
    # Three waves in a ring, the mark of a company that does not exist.
    for s in (-1, 1):
        f = x + s * 1.022
        t = np.linspace(0, 2 * math.pi, 33)
        for t0, t1 in zip(t, t[1:]):
            q = [(f + s * 0.02, 14.1 + r * math.sin(k), r * math.cos(k)) for r, k in ((0.78, t0), (0.88, t0), (0.88, t1), (0.78, t1))]
            b.poly(q, CREAM, HULL, 0.1, (s, 0, 0))
        for k in range(3):
            y0 = 13.75 + 0.33 * k
            half = math.sqrt(0.70**2 - (y0 - 14.1) ** 2)
            zz = np.linspace(-half, half, 11)
            wave = lambda z: y0 + 0.07 * math.sin(z * 2 * math.pi / 0.62)
            for z0, z1 in zip(zz, zz[1:]):
                b.poly([(f + s * 0.02, wave(z) + o, z) for z, o in ((z0, -0.055), (z1, -0.055), (z1, 0.055), (z0, 0.055))], AMBER if k == 1 else CREAM, HULL, 0.1, (s, 0, 0))
        # Louvres and a ladder at the ends.
        for k in range(8):
            b.beam((x - 0.42, 12.9 + 0.13 * k, s * 2.45), (x + 0.42, 12.9 + 0.13 * k, s * 2.45), 0.10, 0.02, (0.12, 0.30, 0.33), PAINT, 0.4, up=(0, 1, s * 0.8), bevel=0)
    solid.box((x - 1.35, SUN, -2.9), (x + 1.35, 17.6, 2.9), WHITE)


def lifeboat(b, x, z, number):
    """Closed boat in gravity davits."""
    long, wide, y = 7.4, 2.35, 14.0
    def body(u, v):
        # u along, v around from the keel over the side to the roof.
        k = max(0.0, 1 - abs(u) ** 2.6) ** 0.5
        t = v * math.pi
        w, h = math.sin(t), -math.cos(t)
        w = math.copysign(abs(w) ** 0.72, w) * wide / 2 * k**0.8
        h = (math.copysign(abs(h) ** (0.85 if h < 0 else 0.62), h)) * (1.0 if h < 0 else 1.22) * (0.35 + 0.65 * k)
        return x + w, y + h, z + u * long / 2
    us = np.sin(np.linspace(-math.pi / 2, math.pi / 2, 15)) * 0.9995
    for turn in (0, 1):
        vs = np.linspace(0, 1, 11) if not turn else np.linspace(1, 2, 11)
        half = Mesh()
        shape = lambda u, v: body(u, v)
        half.sheet(shape, us, [v for v in vs if (v <= 0.5 if not turn else v >= 1.5)], ORANGE, GELCOAT, 0.2, flip=True)
        half.sheet(shape, us, [v for v in vs if (v >= 0.5 if not turn else v <= 1.5)], (0.95, 0.40, 0.08), GELCOAT, 0.1, flip=True)
        b.add(half)
    # Fender around the seam, portholes, hatch, cockpit, keel and propeller.
    seam = [body(u, 0.5) for u in us[1:-1]] + [body(u, 1.5) for u in us[1:-1][::-1]]
    b.tube(seam, 0.045, BLACK, RUBBER, 0, 6, closed=True)
    for s in (-1, 1):
        for u in (-0.55, -0.33, -0.11, 0.11, 0.33):
            q = np.array(body(u, 0.70 if s > 0 else 1.30))
            n = norm(np.array((s, 0.42, 0)))
            b.disc(q + n * 0.03, n, 0.13, (0.05, 0.07, 0.08), GELCOAT, 0, 12)
            b.ring(q + n * 0.03, n, 0.14, 0.018, DARK, RUBBER, 0, 12, 4)
        line = [np.array(body(u, 0.5 - 0.055 * abs(math.sin(u * 14)) if s > 0 else 1.5 + 0.055 * abs(math.sin(u * 14)))) + (s * 0.05, 0, 0) for u in np.linspace(-0.85, 0.85, 25)]
        b.tube(line, 0.012, WHITE, ROPE, 0, 3)
        signs.put(top.sign, "boat", (x + s * (wide / 2 + 0.03), y + 0.18, z + 2.35), (0, 0, -s), (0, 1, 0), 0.85)
        b.letters(number, (x + s * (wide / 2 + 0.02), y - 0.55, z - 2.4), (0, 0, -s), (0, 1, 0), 0.34, WHITE, GELCOAT, 0, 0.02)
    b.box((x - 0.45, y + 1.0, z + 1.35), (x + 0.45, y + 1.62, z + 2.25), ORANGE, GELCOAT, 0.1, bevel=0.10)
    b.box((x - 0.36, y + 1.32, z + 1.34), (x + 0.36, y + 1.52, z + 1.36), (0.05, 0.07, 0.08), GELCOAT, bevel=0)
    b.beam((x, y - 1.02, z - 2.9), (x, y - 1.02, z + 2.9), 0.10, 0.14, ORANGE, GELCOAT, 0.2, bevel=0.02)
    b.ring((x, y - 0.75, z + 3.35), (0, 0, 1), 0.22, 0.03, DARK, PAINT, 0.4, 14, 6)
    # Davits: two bent arms on frames, falls with blocks, a cradle below.
    for s in (-1, 1):
        q = z + s * 2.7
        inner = x - 1.75
        b.beam((inner, SUN, q), (inner + 0.25, 13.3, q), 0.26, 0.30, WHITE, PAINT, 0.5, up=(1, 0, 0), bevel=0.02)
        b.beam((inner + 0.05, SUN + 0.06, q), (x + 0.9, SUN + 0.06, q), 0.26, 0.12, WHITE, PAINT, 0.6, bevel=0.02)
        b.beam((inner + 0.2, 13.2, q), (inner + 0.55, 15.6, q), 0.20, 0.26, WHITE, PAINT, 0.4, up=(1, 0, 0), bevel=0.02)
        b.beam((inner + 0.48, 15.55, q), (x + 0.2, 16.1, q), 0.20, 0.24, WHITE, PAINT, 0.4, bevel=0.02)
        b.tube([(x + 0.05, 15.95, q - 0.06), (x + 0.05, 15.95, q + 0.06)], 0.16, YELLOW, PAINT, 0.4, 12)
        for k in (-0.05, 0.05):
            b.tube([(x + 0.05 + k, 15.9, q), (x + k * 0.5, 15.05, q)], 0.010, DARK, ZINC, 0.3, 4, False)
        b.tube([(x + 0.05, 16.08, q), (inner + 0.48, 15.75, q), (inner + 0.1, 13.3, q), (inner - 0.2, 12.5, q - s * 0.3)], 0.010, DARK, ZINC, 0.3, 4, False)
        b.beveled((x, 15.0, q), np.array([0.06, 0.12, 0.05]), np.eye(3), 0.02, YELLOW, PAINT, 0.4)
        b.beam((x - 0.55, SUN + 0.1, q), (x - 0.42, y - 0.78, q), 0.16, 0.08, WHITE, PAINT, 0.5, up=(1, 0, 0))
        b.beam((x + 0.55, SUN + 0.1, q), (x + 0.42, y - 0.78, q), 0.16, 0.08, WHITE, PAINT, 0.5, up=(1, 0, 0))
        put_box((inner + 0.1, 13.6, q), (0.25, 1.7, 0.2))
    b.beveled((x - 1.95, SUN + 0.45, z), np.array([0.30, 0.38, 0.42]), np.eye(3), 0.04, TEAL, PAINT, 0.4)
    b.tube([(x - 1.95, SUN + 0.55, z - 0.75), (x - 1.95, SUN + 0.55, z - 0.4)], 0.22, STEEL, ZINC, 0.4, 14)
    put_box((x - 1.95, SUN + 0.45, z - 0.15), (0.32, 0.45, 0.6))
    solid.box((x - 1.2, SUN + 0.6, z - 3.7), (x + 1.0, 15.2, z + 3.7), WHITE)


def raft(b, at):
    x, y, z = at
    b.tube([(x, y + 0.62, z + k) for k in (-0.70, -0.66, -0.5, -0.03, 0.03, 0.5, 0.66, 0.70)], [0.18, 0.28, 0.33, 0.34, 0.34, 0.33, 0.28, 0.18], WHITE, GELCOAT, 0.2, 12)
    for k in (-0.42, 0.0, 0.42):
        b.ring((x, y + 0.62, z + k), (0, 0, 1), 0.338, 0.014, BLACK, RUBBER, 0, 12, 4)
    for k in (-0.42, 0.42):
        for s in (-1, 1):
            b.beam((x + s * 0.32, y, z + k), (x + s * 0.24, y + 0.42, z + k), 0.05, 0.05, WHITE, PAINT, 0.6)
        b.beam((x - 0.28, y + 0.27, z + k), (x + 0.28, y + 0.27, z + k), 0.05, 0.05, WHITE, PAINT, 0.6)


def build_top():
    b = top.steel
    funnel(b, 5.75)
    lifeboat(b, 8.35, 13.5, "1")
    lifeboat(b, 8.35, -13.5, "3")
    for z in (-21.0, -23.0, -25.0, -27.0):
        raft(b, (8.65, SUN, z))
    solid.box((8.2, SUN, -27.8), (9.1, SUN + 1.0, -20.2), WHITE)
    signs.put(top.sign, "raft", (8.29, SUN + 0.62, -24.0), (0, 0, 1), (0, 1, 0), 0.8)
    # Engine casing between the funnels.
    b.box((-3.2, SUN, 0), (3.2, 14.1, 4.6), CREAM, HULL, 0.4, skip="z", step=1.8)
    b.beam((-3.3, 14.13, 2.3), (3.3, 14.13, 2.3), 4.8, 0.06, DECK_GREEN, PAINT, 0.5)
    solid.box((-3.2, SUN, 0), (3.2, 14.15, 4.6), WHITE, skip="z")
    closed_door(top, (-1.8, SUN, 4.6), (1, 0, 0), (0, 0, 1), CREAM, wheel=True, window=False)
    sign(top, "crew", (-1.8, SUN + 2.08, 4.6), (1, 0, 0), 0.7)
    for x in (0.2, 1.7):
        b.box((x - 0.6, 12.3, 4.58), (x + 0.6, 13.7, 4.63), GREY, PAINT, 0.4)
        for k in range(12):
            b.beam((x - 0.55, 12.38 + 0.11 * k, 4.66), (x + 0.55, 12.38 + 0.11 * k, 4.66), 0.09, 0.012, GREY, PAINT, 0.5, up=(0, 1, 0.9), bevel=0)
    for x, z in ((-1.6, 1.4), (1.7, 3.2)):
        mushroom(b, (x, 14.16, z), 0.40, 1.0)
    for x, z in ((4.6, 6.2), (4.6, 30.6), (-4.6, 31.0), (6.4, 31.2)):
        mushroom(b, (x, SUN, z))
    wheelhouse(b)
    # Floodlights on the funnels, the boats and the open deck.
    for s in (-1, 1):
        flood(top, (3.2, 13.8, 1.0 + s * 0.7), (1, 0.5, s * 0.4), 9.0, 9.0)
        for z in (10.8, 16.2):
            # On the inner side of the davits.
            flood(top, (6.98, 14.6, s * z), (-0.3, -1, 0), 3.5, 8.0)
    # A locker and a bin here and there.
    for x, z in ((-5.6, 24.0), (5.4, 21.5)):
        b.add(vest_locker(), (x, SUN, z), math.pi / 2)
        put_box((x, SUN + 0.46, z), (0.3, 0.46, 0.76))
    b.lathe((-4.2, SUN, 8.2), [(0.19, 0), (0.24, 0.7), (0.26, 0.72), (0.26, 0.78), (0.1, 0.84)], (0.08, 0.36, 0.22), GELCOAT, 0.2, 14)


def panes(b, zone, a, c, y0, y1, lean, count, tint, r=0.10, post=0.12, inside=None):
    """A band of windows between two corners, leaning out at its top."""
    a, c = np.array((a[0], 0, a[1]), float), np.array((c[0], 0, c[1]), float)
    size = np.linalg.norm(c - a)
    u = (c - a) / size
    n = np.cross((0, 1.0, 0), u)
    flip = np.dot(np.cross(u, (0, 1, 0)), n) < 0
    at = lambda s, y, o=0.0: a + u * (s + (s / size - 0.5) * 2 * lean * (y - y0) / (y1 - y0)) + (0, y, 0) + n * (o + lean * (y - y0) / (y1 - y0))
    w = (size - post) / count
    holes = [(post / 2 + w * i + post / 2, post / 2 + w * (i + 1) - post / 2, y0 + 0.10, y1 - 0.12, r) for i in range(count)]
    look = np.cross(at(0, y1) - at(0, y0), at(size, y0) - at(0, y0))
    look = norm(look if look @ n > 0 else -look)
    b.sheet(at, [0, size], [y0, y1], tint, HULL, 0.2, holes, look=look, flip=flip)
    for h in holes:
        b.tunnel(h, at, lambda s, y: at(s, y, -0.07), BLACK, RUBBER)
        zone.glass.poly([at(*q, -0.03) for q in outline(h)], (0.5, 0.5, 0.5), out=look)


def wheelhouse(b):
    """Cabins on the sun deck, the bridge with its wings on top, and the mast."""
    front, back, w = 41.6, 33.4, 5.0
    floor = 14.6
    ring = [(w, back), (w, front), (-w, front), (-w, back)]
    windows = {0: (1.2, 3.2, 5.2, 7.0), 1: (1.4, 3.2, 5.0, 6.8, 8.6), 2: (1.2, 3.0, 5.0, 7.0), 3: (1.5, 8.5)}
    for i, (p, q) in enumerate(zip(ring, ring[1:] + ring[:1])):
        a, c = np.array((p[0], 0, p[1]), float), np.array((q[0], 0, q[1]), float)
        size = np.linalg.norm(c - a)
        u = (c - a) / size
        n = np.cross((0, 1.0, 0), u)
        flip = np.dot(np.cross(u, (0, 1, 0)), n) < 0
        at = lambda s, y, o=0.0: a + u * s + (0, y, 0) + n * o
        holes = [(s - 0.36, s + 0.36, 13.05, 13.77, 0.12) for s in windows[i]]
        grid = np.linspace(0, size, 6)
        b.sheet(at, grid, [SUN, 12.35], TEAL, HULL, 0.4, look=n, flip=flip)
        b.sheet(at, grid, [12.35, 13.4, floor], CREAM, HULL, 0.35, holes, look=n, flip=flip)
        for h in holes:
            b.frame(h, at, 0.05, 0.02, STEEL, ZINC, 0.1, n)
            b.tunnel(h, at, lambda s, y: at(s, y, -0.10), DARK, RUBBER)
            # Curtains behind dark glass.
            m = top.glass
            m.poly([at(*q, -0.06) for q in outline(h)], (0.5, 0.5, 0.5), out=n)
            b.room = SALOON
            b.poly([at(*q, -0.10) for q in outline(h)], [(0.62, 0.52, 0.36), (0.30, 0.42, 0.45), (0.55, 0.30, 0.22)][int(h[0] * 7) % 3], LAMP if int(h[0] * 5) % 3 else CLOTH, 0.30, n)
            b.room = OPEN
    for s in (-1, 1):
        flood(top, (s * 3.4, floor - 0.2, front), (0, -1, 1.1), 7.0, 12.0)
        flood(top, (s * w, floor - 0.2, 35.6), (s, -1.2, 0), 5.0, 10.0)
    closed_door(top, (2.9, SUN, back), (-1, 0, 0), (0, 0, -1), (0.80, 0.52, 0.14))
    sign(top, "crew", (2.9, SUN + 2.1, back), (-1, 0, 0), 0.8)
    solid.box((-w, SUN, back), (w, floor, front), WHITE)
    lamps.append((0, 14.2, back - 0.5, 3.0, 8.0))
    b.beveled((0, 14.25, back - 0.06), np.array([0.3, 0.07, 0.06]), np.eye(3), 0.01, WHITE)
    b.poly([(-0.27, 14.19, back - 0.122), (0.27, 14.19, back - 0.122), (0.27, 14.31, back - 0.122), (-0.27, 14.31, back - 0.122)], WHITE, LAMP, 0.5, (0, 0, -1))

    # Bridge deck and wings.
    f0, f1, wing = 34.0, 42.2, 8.9
    b.box((-w - 0.35, floor - 0.12, back - 0.3), (w + 0.35, floor + 0.05, f1), CREAM, PAINT, 0.5, step=2.5)
    for s in (-1, 1):
        b.box((s * (w + 0.35), floor - 0.12, 37.6), (s * wing, floor + 0.05, 40.6), CREAM, PAINT, 0.5, step=2.5)
        b.beam((s * (w + 0.1), 13.2, 39.1), (s * (wing - 0.4), floor - 0.15, 39.1), 0.14, 0.18, CREAM, PAINT, 0.5)
        # Solid bulwark around the wing.
        z0, z1, h = 37.6, 40.6, floor + 1.1
        x0, x1 = s * (w + 0.35), s * wing
        for q, out in (([(x0, z1), (x1, z1)], (0, 0, 1)), ([(x1, z1), (x1, z0)], (s, 0, 0)), ([(x1, z0), (x0, z0)], (0, 0, -1))):
            (xa, za), (xb, zb) = q
            for k, side in ((0.0, 1), (-0.05, -1)):
                o = np.array(out) * k
                b.patch(np.array((xa, floor + 0.05, za)) + o, np.array((xb, floor + 0.05, zb)) + o, np.array((xb, h, zb)) + o, np.array((xa, h, za)) + o, CREAM, HULL if side > 0 else PAINT, 0.3, np.array(out) * side, 2.0)
            b.beam((xa, h, za), (xb, h, zb), 0.10, 0.05, TEAK, WOOD, 0.2)
        # Side light in its box: green to starboard, red to port.
        tint = (0.05, 0.9, 0.35) if s > 0 else (0.95, 0.08, 0.05)
        b.box((s * wing, h - 0.35, 39.0), (s * (wing + 0.24), h - 0.05, 39.4), BLACK, PAINT, 0.2, bevel=0.01)
        b.tube([(s * (wing + 0.12), h - 0.05, 39.2), (s * (wing + 0.12), h + 0.10, 39.2)], 0.06, tint, BULB, 0.8, 10)
        b.beveled((s * (wing - 0.7), floor + 0.75, 40.2), np.array([0.25, 0.70, 0.18]), np.eye(3), 0.03, GREY, PAINT, 0.2)
    rail(top, [(w + 0.3, floor + 0.05, 37.5), (w + 0.3, floor + 0.05, back - 0.2), (-w - 0.3, floor + 0.05, back - 0.2), (-w - 0.3, floor + 0.05, 37.5)])

    # The bridge itself.
    hw, zb, zf = 4.4, 35.2, 41.4
    y0, y1, y2 = floor + 0.05, floor + 1.05, floor + 2.25
    ring = [(hw, zb), (hw, zf - 1.1), (hw - 1.1, zf), (1.1 - hw, zf), (-hw, zf - 1.1), (-hw, zb)]
    counts = [4, 1, 5, 1, 4, 5]
    for (p, q), count in zip(zip(ring, ring[1:] + ring[:1]), counts):
        b.patch((p[0], y0, p[1]), (q[0], y0, q[1]), (q[0], y1, q[1]), (p[0], y1, p[1]), CREAM, HULL, 0.3, ((p[0] + q[0]) / 2, 0, (p[1] + q[1]) / 2 - 38.3), 1.6)
        panes(b, top, p, q, y1, y2, 0.20, count, CREAM)
    b.letters("SELAT MAYANG", (0, y0 + 0.36, zf + 0.01), (1, 0, 0), (0, 1, 0), 0.40, TEAL, HULL, 0.1, 0.01, space=1.05)
    grow = lambda e: [(x + e * np.sign(x), z + (e if z > 38 else -e)) for x, z in ring]
    top_y = y2 + 0.22
    edge_ = grow(0.55)
    b.poly([(x, y2 - 0.01, z) for x, z in edge_], CEILING, PAINT, 0.3, (0, -1, 0))
    b.poly([(x, top_y, z) for x, z in edge_], DECK_GREEN, DECK, 0.3, (0, 1, 0))
    for p, q in zip(edge_, edge_[1:] + edge_[:1]):
        b.patch((p[0], y2 - 0.01, p[1]), (q[0], y2 - 0.01, q[1]), (q[0], top_y, q[1]), (p[0], top_y, p[1]), AMBER, HULL, 0.4, ((p[0] + q[0]) / 2, 0, (p[1] + q[1]) / 2 - 38.3), 2.5)
    b.room = BRIDGE
    b.poly([(x, y0 + 0.02, z) for x, z in grow(-0.06)], (0.25, 0.30, 0.34), FLOOR, 0, (0, 1, 0))
    b.box((-3.2, y0, 39.6), (3.2, y0 + 0.95, 40.5), (0.30, 0.32, 0.34), PANEL, bevel=0.05)
    for x in np.arange(-2.6, 2.7, 0.87):
        b.beam((x - 0.32, y0 + 1.10, 40.15), (x + 0.32, y0 + 1.10, 40.15), 0.04, 0.40, (0.08, 0.25, 0.20) if int(x * 3) % 2 else (0.06, 0.16, 0.30), PANEL, up=(0, 1, 0.35))
    for x in (-1.3, 1.3):
        b.box((x - 0.28, y0 + 0.5, 38.5), (x + 0.28, y0 + 0.62, 39.05), BLACK, VINYL, bevel=0.03)
        b.box((x - 0.26, y0 + 0.6, 38.42), (x + 0.26, y0 + 1.35, 38.52), BLACK, VINYL, bevel=0.03)
        b.tube([(x, y0, 38.75), (x, y0 + 0.5, 38.75)], 0.05, STEEL, ZINC, sides=8)
    b.poly([(x, y2 - 0.03, z) for x, z in grow(-0.02)], (0.80, 0.80, 0.76), PANEL, 0, (0, -1, 0))
    b.room = OPEN
    lamps.append((0, y2 - 0.3, 38.0, 2.0, 6.0))
    # What the floodlights below throw back on the name.
    lamps.append((0, y0 + 0.4, zf + 1.6, 2.5, 7.0))
    # Wipers on the front panes.
    for i in range(5):
        x = (i - 2) * 1.3
        b.beam((x - 0.25, y2 - 0.12, zf + 0.21), (x + 0.12, y1 + 0.35, zf + 0.08), 0.015, 0.03, BLACK, RUBBER, bevel=0)
    mast(b, (0, top_y, 37.0))
    for x, z in ((3.4, 36.2), (-3.4, 36.2)):
        b.lathe((x, top_y, z), [(0.10, 0), (0.10, 0.35), (0.34, 0.42), (0.42, 0.62), (0.40, 0.86), (0.26, 1.08), (0, 1.16)], WHITE, GELCOAT, 0.1, 16)
    # Searchlight and horn.
    b.tube([(2.2, top_y, 40.8), (2.2, top_y + 0.4, 40.8)], 0.04, WHITE, sides=8)
    b.tube([(2.2, top_y + 0.55, 40.6), (2.2, top_y + 0.55, 40.95)], [0.15, 0.20], DARK, PAINT, 0.2, 14)
    b.disc((2.2, top_y + 0.55, 40.96), (0, 0, 1), 0.18, WHITE, LAMP, 0.15, 14)
    for x in (-2.0, -2.35):
        b.tube([(x, top_y + 0.25, 40.4), (x, top_y + 0.25, 40.9), (x, top_y + 0.25, 41.1)], [0.05, 0.06, 0.15], RED, GELCOAT, 0.1, 12)


def mast(b, at):
    x, y, z = at
    h = 6.2
    for s in (-1, 1):
        b.tube([(x + s * 0.75, y, z - 0.5), (x + s * 0.16, y + h * 0.72, z)], [0.09, 0.07], CREAM, PAINT, 0.4, 10)
    b.tube([(x, y, z + 0.8), (x, y + h * 0.72, z), (x, y + h, z)], [0.10, 0.09, 0.05], CREAM, PAINT, 0.4, 12)
    # Radars on platforms.
    for level, off, wide in ((2.4, 1.0, 2.6), (3.6, 0.9, 1.9)):
        b.box((x - 0.45, y + level, z + 0.1), (x + 0.45, y + level + 0.05, z + off + 0.45), CREAM, PAINT, 0.5, bevel=0.01)
        b.beam((x, y + level - 0.5, z + 0.35), (x, y + level, z + off + 0.2), 0.08, 0.08, CREAM, PAINT, 0.4)
        b.lathe((x, y + level + 0.05, z + off), [(0.20, 0), (0.22, 0.2), (0.12, 0.28), (0.06, 0.36)], WHITE, GELCOAT, 0.2, 14)
        b.beam((x - wide / 2, y + level + 0.46, z + off), (x + wide / 2, y + level + 0.46, z + off), 0.10, 0.16, WHITE, GELCOAT, 0.1, bevel=0.03)
        b.beam((x - wide / 2, y + level + 0.46, z + off + 0.055), (x + wide / 2, y + level + 0.46, z + off + 0.055), 0.006, 0.05, RED, GELCOAT, 0.1, bevel=0)
    # Yard with halyards, lights in a row, aerials, wind vane.
    b.tube([(x - 1.9, y + 4.6, z), (x + 1.9, y + 4.6, z)], 0.035, CREAM, sides=8)
    for s in (-1.8, 1.8):
        b.tube([(x + s, y + 4.6, z), (x + s * 1.2, y + 0.1, z - 0.6)], 0.006, DARK, ROPE, sides=3, caps=False)
        b.tube([(x + s, y + 4.6, z), (x + s, y + 7.4, z)], [0.015, 0.006], WHITE, GELCOAT, sides=5)
    for k, tint in ((5.0, (1, 0.95, 0.85)), (5.4, (0.95, 0.08, 0.05)), (5.8, (1, 0.95, 0.85))):
        b.tube([(x, y + k, z + 0.07), (x, y + k, z + 0.24)], 0.02, DARK, sides=5)
        b.tube([(x, y + k - 0.02, z + 0.22), (x, y + k + 0.12, z + 0.22)], 0.055, tint, BULB, 0.8, 10)
    b.tube([(x, y + h, z), (x, y + h + 1.6, z)], [0.02, 0.008], WHITE, GELCOAT, sides=6)
    b.beveled((x, y + 1.7, z + 0.75), np.array([0.16, 0.14, 0.14]), np.eye(3), 0.03, DARK, PAINT, 0.2)
    b.poly([(x - 0.13, y + 1.6, z + 0.895), (x + 0.13, y + 1.6, z + 0.895), (x + 0.13, y + 1.8, z + 0.895), (x - 0.13, y + 1.8, z + 0.895)], WHITE, LAMP, 0.6, (0, 0, 1))
    # The flag at the yard, red over white.
    fx, fy, long, high = x + 1.8, y + 4.35, 1.15, 0.74
    for k, tint in ((0, (0.80, 0.07, 0.06)), (1, (0.94, 0.94, 0.92))):
        for flip in (False, True):
            b.sheet(lambda u, v: (fx + 0.05 * math.sin(4 * u), v, z - 0.03 - u), np.linspace(0, long, 8), [fy - high * (k + 1) / 2, fy - high * k / 2], tint, CLOTH, lambda q: (z - 0.03 - q[2]) / long, flip=flip)


# --- Ramps ------------------------------------------------------------------------


# Thin edge of the ramp that lies on the link span, so nothing trips over it.
LIP = (6.35, -0.298)


def build_ramp():
    """Lowered ramp in its own frame: hinge at 0, reaching out to z = 6."""
    r = Zone()
    b = r.steel
    y = lambda z: -0.27 * z / 6.0
    w = 3.98
    b.patch((-w, y(0), 0.02), (w, y(0), 0.02), (w, y(6), 6), (-w, y(6), 6), HOLD_GREY, DECK, 0.7, (0, 1, 0), 1.0)
    # Bars across give tyres something to hold on to.
    for z in np.arange(0.35, 5.9, 0.28):
        b.box((-w + 0.2, y(z) - 0.004, z - 0.016), (w - 0.2, y(z) + 0.012, z + 0.016), HOLD_GREY, DECK, 0.9, skip="yxX", step=2.0)
    # From 3.9 m on it lies over the link span, so it gets thin.
    deep = lambda z: float(np.interp(z, (2.6, 3.9, 6.0), (0.29, 0.10, 0.02)))
    zs = [0.02, 1.3, 2.6, 3.9, 6.0]
    for z0, z1 in zip(zs, zs[1:]):
        b.patch((-w, y(z0) - deep(z0), z0), (w, y(z0) - deep(z0), z0), (w, y(z1) - deep(z1), z1), (-w, y(z1) - deep(z1), z1), TEAL, HULL, 0.8, (0, -1, 0.1), 2.0)
        for s in (-1, 1):
            b.poly([(s * w, y(z0) - deep(z0), z0), (s * w, y(z1) - deep(z1), z1), (s * w, y(z1), z1), (s * w, y(z0), z0)], TEAL, PAINT, 0.8, (s, 0, 0))
            b.poly([(s * (w - 0.18), y(z0) + 0.006, z0), (s * w, y(z0) + 0.006, z0), (s * w, y(z1) + 0.006, z1), (s * (w - 0.18), y(z1) + 0.006, z1)], YELLOW, HAZARD, 0.6, (0, 1, 0))
    b.poly([(-w, y(6), 6), (w, y(6), 6), (w, LIP[1], LIP[0]), (-w, LIP[1], LIP[0])], DARK, ZINC, 0.8, (0, 1, 0))
    b.poly([(-w, y(6) - deep(6), 6), (w, y(6) - deep(6), 6), (w, LIP[1], LIP[0]), (-w, LIP[1], LIP[0])], DARK, ZINC, 0.8, (0, -1, 0))
    b.poly([(-w, -0.29, 0.02), (w, -0.29, 0.02), (w, 0, 0.02), (-w, 0, 0.02)], DARK, PAINT, 0.8, (0, 0, -1))
    # Girders below, seen when the ramp is up: they are then the face of the ship.
    for x in np.arange(-3.2, 3.3, 1.6):
        b.beam((x, y(0.3) - 0.33, 0.3), (x, y(2.6) - 0.33, 2.6), 0.10, 0.10, TEAL, PAINT, 0.7, bevel=0.01)
    for z in (0.8, 1.6, 2.4):
        b.beam((-w + 0.1, y(z) - 0.31, z), (w - 0.1, y(z) - 0.31, z), 0.08, 0.07, TEAL, PAINT, 0.7, bevel=0.01)
    for s in (-1, 1):
        # Eyes for the lifting wires, and flaps at the tip.
        b.ring((s * (w + 0.03), y(5.0), 5.0), (1, 0, 0), 0.09, 0.025, STEEL, ZINC, 0.5, 12, 6)
    for x in np.arange(-3.0, 3.1, 2.0):
        b.box((x - 0.004, y(5.4) + 0.001, 5.3), (x + 0.004, y(5.4) + 0.012, 6.0), DARK, RUBBER, skip="y")
    c = Mesh()
    for z0, z1 in ((0.0, 2.6), (2.6, 3.9), (3.9, 6.0)):
        c.poly([(-w, y(z0), z0), (w, y(z0), z0), (w, y(z1), z1), (-w, y(z1), z1)], WHITE, out=(0, 1, 0))
        c.poly([(-w, y(z0) - deep(z0), z0), (w, y(z0) - deep(z0), z0), (w, y(z1) - deep(z1), z1), (-w, y(z1) - deep(z1), z1)], WHITE, out=(0, -1, 0.1))
        for s in (-1, 1):
            c.poly([(s * w, y(z0) - deep(z0), z0), (s * w, y(z1) - deep(z1), z1), (s * w, y(z1), z1), (s * w, y(z0), z0)], WHITE, out=(s, 0, 0))
    c.poly([(-w, y(6), 6), (w, y(6), 6), (w, LIP[1], LIP[0]), (-w, LIP[1], LIP[0])], WHITE, out=(0, 1, 0))
    c.poly([(-w, y(6) - deep(6), 6), (w, y(6) - deep(6), 6), (w, LIP[1], LIP[0]), (-w, LIP[1], LIP[0])], WHITE, out=(0, -1, 0))
    c.poly([(-w, -0.29, 0), (w, -0.29, 0), (w, 0, 0), (-w, 0, 0)], WHITE, out=(0, 0, -1))
    return r, c


# --- Collision --------------------------------------------------------------------


def floor_with_hole(y, end, hole, down):
    """Both faces of a deck on the starboard half; the opening stays open."""
    (x0, x1), (z0, z1) = hole
    zs = sorted({*np.linspace(-end, -36, 5), *np.linspace(36, end, 5), z0, z1})
    for a, c in zip(zs, zs[1:]):
        for height, look in ((y, (0, 1, 0)), (y - down, (0, -1, 0))):
            if a >= z0 and c <= z1:
                solid.poly([(0, height, a), (x0, height, a), (x0, height, c), (0, height, c)], WHITE, out=look)
                solid.poly([(x1, height, a), (edge(a), height, a), (edge(c), height, c), (x1, height, c)], WHITE, out=look)
            else:
                solid.poly([(0, height, a), (edge(a), height, a), (edge(c), height, c), (0, height, c)], WHITE, out=look)
        solid.poly([(edge(a), y - down, a), (edge(c), y - down, c), (edge(c), y, c), (edge(a), y, a)], WHITE, out=(1, 0, 0))
    for q, out in (([(x0, z0), (x0, z1)], (1, 0, 0)), ([(x1, z0), (x1, z1)], (-1, 0, 0)), ([(x0, z0), (x1, z0)], (0, 0, 1)), ([(x0, z1), (x1, z1)], (0, 0, -1))):
        (xa, za), (xb, zb) = q
        solid.poly([(xa, y - down, za), (xb, y - down, zb), (xb, y, zb), (xa, y, za)], WHITE, out=out)


def slope(z0, y0, run, count, x0=7.55, x1=9.12, side_from=None):
    """Stairs as a plane, with closed sides and back."""
    z1, y1 = z0 + run * count, y0 + 0.2 * count
    solid.poly([(x0, y0, z0), (x1, y0, z0), (x1, y1, z1), (x0, y1, z1)], WHITE, out=(0, 1, -0.5))
    for x, s in ((x0, -1), (x1, 1)):
        solid.poly([(x, y0, z0), (x, y0, z1), (x, y1, z1)], WHITE, out=(s, 0, 0))
    solid.poly([(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)], WHITE, out=(0, 0, 1))


def build_collision():
    # Car deck with the casing, and the way through it to the stairs.
    solid.poly([(-CASING, CAR, 0), (CASING, CAR, 0), (CASING, CAR, SILL), (-CASING, CAR, SILL)], WHITE, out=(0, 1, 0))
    solid.poly([(-CASING, 8.42, 0), (CASING, 8.42, 0), (CASING, 8.42, 51.2), (-CASING, 8.42, 51.2)], WHITE, out=(0, -1, 0))
    d0, d1, high = 13.7, 14.9, 5.45
    x, inner, outer = CLEAR + 0.01, 7.55, 9.12
    a, e = 13.5, 23.0
    for z0, z1, y0 in ((-51.2, d0, CAR), (d1, 51.2, CAR), (d0, d1, high)):
        solid.poly([(x, y0, z0), (x, y0, z1), (x, 8.6, z1), (x, 8.6, z0)], WHITE, out=(-1, 0, 0))
    for z, s in ((d0, 1), (d1, -1)):
        solid.poly([(x, CAR, z), (inner, CAR, z), (inner, high, z), (x, high, z)], WHITE, out=(0, 0, s))
    solid.poly([(x, high, d0), (inner, high, d0), (inner, high, d1), (x, high, d1)], WHITE, out=(0, -1, 0))
    solid.poly([(x, CAR, a), (outer, CAR, a), (outer, CAR, e), (x, CAR, e)], WHITE, out=(0, 1, 0))
    for z0, z1, y0 in ((a, d0, CAR), (d1, e, CAR), (d0, d1, high)):
        solid.poly([(inner, y0, z0), (inner, y0, z1), (inner, 8.7, z1), (inner, 8.7, z0)], WHITE, out=(1, 0, 0))
    solid.poly([(outer, CAR, a), (outer, CAR, e), (outer, 8.7, e), (outer, 8.7, a)], WHITE, out=(-1, 0, 0))
    for z, s in ((a, 1), (e, -1)):
        solid.poly([(inner, CAR, z), (outer, CAR, z), (outer, 8.7, z), (inner, 8.7, z)], WHITE, out=(0, 0, s))
    # The slope ends one riser below the deck.
    slope(LOWER[0], CAR, LOWER[1], LOWER[2] - 1)
    # Hull outside, nose and posts.
    zs = [-SILL, -48, -44, -40, -36, 36, 40, 44, 48, SILL]
    for a_, c in zip(zs, zs[1:]):
        solid.poly([(breadth(a_), -4, a_), (breadth(c), -4, c), (breadth(c), PASS, c), (breadth(a_), PASS, a_)], WHITE, out=(1, 0, 0))
        # Ledge of the strake.
        solid.poly([(breadth(a_) + 0.19, 2.6, a_), (breadth(c) + 0.19, 2.6, c), (breadth(c) + 0.19, 3.0, c), (breadth(a_) + 0.19, 3.0, a_)], WHITE, out=(1, 0, 0))
        solid.poly([(breadth(a_), 3.0, a_), (breadth(c), 3.0, c), (breadth(c) + 0.19, 3.0, c), (breadth(a_) + 0.19, 3.0, a_)], WHITE, out=(0, 1, 0))
        solid.poly([(breadth(a_), 2.6, a_), (breadth(c), 2.6, c), (breadth(c) + 0.19, 2.6, c), (breadth(a_) + 0.19, 2.6, a_)], WHITE, out=(0, -1, 0))
    w = breadth(SILL)
    t = np.linspace(-math.pi / 2, math.pi / 2, 9)
    nose = [(w * math.sin(k), SILL + 2.0 * math.cos(k)) for k in t]
    solid.poly([(px, 2.45, pz) for px, pz in nose], WHITE, out=(0, 1, 0))
    for (ax, az), (cx, cz) in zip(nose, nose[1:]):
        solid.poly([(ax, -4, az), (cx, -4, cz), (cx, 2.45, cz), (ax, 2.45, az)], WHITE, out=(ax + cx, 0, 1))
    solid.poly([(-w, 2.45, SILL), (w, 2.45, SILL), (w, CAR, SILL), (-w, CAR, SILL)], WHITE, out=(0, 0, 1))
    for s in (-1, 1):
        solid.box((s * DOOR, CAR, 51.2), (s * w, PASS, SILL), WHITE)
    solid.box((-DOOR, 8.22, 50.9), (DOOR, PASS - 0.001, 51.42), WHITE)
    # Decks above, with stairs through them.
    floor_with_hole(PASS, PASS_END, (STAIR_X, LOWER[3]), 0.2)
    floor_with_hole(SUN, SUN_END, (STAIR_X, UPPER[3]), 0.25)
    solid.poly([(-w, PASS, PASS_END), (w, PASS, PASS_END), (w, PASS, SILL), (-w, PASS, SILL)], WHITE, out=(0, 1, 0))
    we = edge(SUN_END)
    solid.poly([(-we, 11.65, SUN_END), (we, 11.65, SUN_END), (we, SUN, SUN_END), (-we, SUN, SUN_END)], WHITE, out=(0, 0, 1))
    slope(UPPER[0], PASS, UPPER[1], UPPER[2] - 1, 7.65, 9.0)
    points = saloon_wall()
    for p, q in zip(points, points[1:]):
        out = np.cross((0, 1.0, 0), (q[0] - p[0], 0, q[1] - p[1]))
        solid.poly([(p[0], PASS, p[1]), (q[0], PASS, q[1]), (q[0], 11.65, q[1]), (p[0], 11.65, p[1])], WHITE, out=out)
    for z in np.arange(-42, 42.1, 4.2):
        put_box((edge(z) - 0.12, 10.3, z), (0.06, 1.4, 0.06))
    # Roof over the benches and the wheelhouse.
    solid.box((-3.85, 14.35, 8.8), (3.85, 14.66, 28.0), WHITE)
    solid.box((-4.4, 14.65, 35.2), (4.4, 17.1, 41.4), WHITE)
    for s in (-1, 1):
        solid.box((s * 5.35, 14.48, 37.6), (s * 8.9, 15.75, 40.6), WHITE)
    solid.box((-5.35, 14.48, 33.1), (5.35, 14.65, 42.2), WHITE)


# --- All of it --------------------------------------------------------------------


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    signs.draw(OUT / "signs.webp")
    build_hull()
    build_hold()
    build_saloon()
    build_deck()
    build_top()
    build_collision()
    zones = {"Hull": hull, "CarDeck": hold, "Saloon": saloon, "Decks": deck, "Top": top}
    # All prints in one mesh.
    prints = Mesh()
    for zone in zones.values():
        prints.add(zone.sign)
        zone.all = (zone.steel, zone.glass)
    names = ("ship", "ferry_glass")
    meshes = [m for z in zones.values() for m in z.all] + [prints]
    solid.twin()
    lights = lamps + [(-x, y, -z, p, r) for x, y, z, p, r in lamps]
    # One half is stored, but both throw shadows.
    whole = [Mesh() for _ in range(6)]
    for m, half in zip(whole, [z.steel for z in zones.values()] + [prints]):
        m.add(half)
        m.twin()
    rays = 12 if DRAFT else 48
    bake(meshes, whole, lights, rays, printed=prints)
    # The ramps see the open sky; their lamps are those over the doors.
    ramp, ramp_solid = build_ramp()
    sill = np.array((0, CAR, SILL))
    bake([ramp.steel], [ramp.steel], [(*(np.array(l[:3]) - sill), *l[3:]) for l in lights if l[2] > SILL], rays)

    glb = Glb()
    total = 0
    def twice(name, parts):
        """The half and, as its child, the same half turned round."""
        global total
        mesh = glb.mesh(name, parts)
        node = glb.node(name, mesh)
        glb.node(name + "Twin", mesh, parent=node, turned=True)
        total += 2 * sum(m.triangles() for m, _ in parts)
        print(f"{name}: 2 x {[m.triangles() for m, _ in parts]} triangles, {[m.count for m, _ in parts]} corners")
    for name, zone in zones.items():
        twice(name, list(zip(zone.all, names)))
    twice("Signs", [(prints, "ferry_sign")])
    # No turned node here: the game sets the rotation of the ramps itself.
    for name, z in (("RampA", SILL), ("RampB", -SILL)):
        b, c = ramp.steel, ramp_solid
        if z < 0:
            b, c = Mesh(), Mesh()
            b.add(ramp.steel, turn=math.pi)
            c.add(ramp_solid, turn=math.pi)
            b.sky, b.light = ramp.steel.sky, ramp.steel.light
        node = glb.node(name, glb.mesh(name, [(b, "ship")]), (0, CAR, z))
        glb.node("Collision", glb.solid(name + "Collision", c), parent=node)
        total += b.triangles()
    glb.node("Collision", glb.solid("FerryCollision", solid))
    spots = [(0, 7.9, z) for z in (-42.5, -25.5, -8.5, 8.5, 25.5, 42.5)] + [(0, 8.1, 53.4), (0, 8.1, -53.4), (8.2, 11.2, 0), (-8.2, 11.2, 0)]
    for i, at in enumerate(spots):
        glb.node(f"Light_{i + 1}", at=at)
    glb.save(OUT / "ferry.glb")
    print(f"ferry.glb: {(OUT / 'ferry.glb').stat().st_size / 1e6:.2f} MB, {total} triangles, collision {solid.triangles()}")
