"""Models the ferry terminal: yard, ticket booths, queue lanes, waiting hall, link
span and the dolphins of the berth.

usage: python tools/assets/make_port.py [--draft]   (needs the bpy module and Pillow)
Writes godot/assets/ferry/terminal.glb. Origin on the quay edge at sea level, in
the middle of the berth; x to the right of somebody who looks at the sea, y up,
-z out to sea. The yard lies 3 m above the water. Signs come from the picture that
make_ferry.py draws, so run that one first after changing them.

The name on the front is TERMINAL below; it is a word, not the name of a real port.
"""

import math
import sys

import numpy as np

import make_ferry as ferry
from make_ferry import Zone, bench, closed_door, extinguisher, hydrant, lamp, lamps, life_ring, mushroom, put_box, rail, sign, signs, solid, twin_bollard
from shipkit import *

TERMINAL = "PENYEBERANGAN"
TOP = 3.0
LEFT, RIGHT, DEPTH = -52.0, 28.0, 150.0
ENTRY = (-5.0, -11.0)
QUEUE = (-6.0, -9.5, -13.0, -16.5)
STOP_LINE, QUEUE_END, BOOTH, BARRIER = 32.0, 98.0, 122.0, 117.0
SPAN = 16.0
HALL = (-50.0, -28.0, 62.0, 98.0)
# Kinds of port_ground.gdshader.
ASPHALT, CONCRETE, WHITE_LINE, YELLOW_LINE, QUAY, PAVING, GREEN_WAY = range(7)
ROOF = (0.47, 0.20, 0.145)
DRAFT = "--draft" in sys.argv

ground, yard, buildings, link = Mesh(), Zone(), Zone(), Zone()


# --- Ground -----------------------------------------------------------------------


def area(x0, x1, z0, z1, kind, lift=0.0, value=0.0, step=3.0, tint=(1, 1, 1)):
    y = TOP + lift
    ground.patch((x0, y, z0), (x1, y, z0), (x1, y, z1), (x0, y, z1), tint, kind, value, (0, 1, 0), step)


def paint(points, kind=WHITE_LINE, value=0.3):
    ground.poly([(x, TOP + 0.008, z) for x, z in points], (1, 1, 1), kind, value, (0, 1, 0))


def line(x0, z0, x1, z1, wide=0.12, kind=WHITE_LINE, dash=None):
    a, b = np.array((x0, z0), float), np.array((x1, z1), float)
    size = np.linalg.norm(b - a)
    d = (b - a) / size
    n = np.array((-d[1], d[0])) * wide / 2
    on, off = dash or (6.0, 0.0)
    s = 0.0
    while s < size - 0.01:
        p, q = a + d * s, a + d * min(s + on, size)
        paint([p - n, q - n, q + n, p + n], kind)
        s += on + off


def arrow(x, z, turn=0.0, size=1.0, bend=0):
    """Lane arrow that points to the sea; bend -1 or 1 for a turn to that side."""
    c, s = math.cos(turn), math.sin(turn)
    put = lambda q: paint([(x + (c * u - s * v) * size, z + (s * u + c * v) * size) for u, v in q])
    if bend:
        put([(-0.08, 1.8), (0.08, 1.8), (0.08, -0.4), (-0.08, -0.4)])
        put([(0, -0.4), (0, -0.56), (bend * 0.7, -0.56), (bend * 0.7, -0.4)][:: bend])
        put([(bend * 0.7, -0.1), (bend * 0.7, -0.86), (bend * 1.35, -0.48)])
    else:
        put([(-0.08, 2.0), (0.08, 2.0), (0.08, -0.6), (-0.08, -0.6)])
        put([(-0.32, -0.6), (0.32, -0.6), (0.0, -1.9)])


def text(words, x, z, height, kind=WHITE_LINE, facing=1):
    """Read by somebody who looks at the sea (1) or comes from it (-1)."""
    ground.letters(words, (x, TOP + 0.008, z), (facing, 0, 0), (0, 0, -facing), height, (1, 1, 1), kind, 0.3, 0.0)


def zebra(x0, x1, z0, z1, along_x=True):
    if along_x:
        for z in np.arange(z0 + 0.2, z1 - 0.3, 0.9):
            paint([(x0, z), (x1, z), (x1, z + 0.45), (x0, z + 0.45)])
    else:
        for x in np.arange(x0 + 0.2, x1 - 0.3, 0.9):
            paint([(x, z0), (x + 0.45, z0), (x + 0.45, z1), (x, z1)])


def kerb(points, high=0.15, wide=0.18, striped=False):
    """Kerb stones along a path; black and yellow where tyres come close."""
    for (x0, z0), (x1, z1) in zip(points, points[1:]):
        a, b = np.array((x0, TOP + high / 2, z0), float), np.array((x1, TOP + high / 2, z1), float)
        size = np.linalg.norm(b - a)
        n = max(1, round(size / 1.0))
        if striped:
            yard.steel.beam(a, b, wide, high, YELLOW, HAZARD, 0.3, bevel=0.02)
        else:
            for i in range(0, n, 3):
                j = min(i + 3, n)
                yard.steel.beam(a + (b - a) * i / n, a + (b - a) * j / n - (b - a) / size * 0.012, wide, high, (0.74, 0.73, 0.70), WALL, 0.4, bevel=0.025)
        solid.beam(a, b, wide, high, WHITE, bevel=0)


def build_ground():
    # Concrete along the water, paving where people walk, asphalt for the rest.
    area(LEFT, RIGHT, 0, 6, CONCRETE)
    area(-25, RIGHT, 6, DEPTH, ASPHALT)
    area(LEFT, -25, 6, 104, PAVING)
    area(LEFT, -25, 104, DEPTH, ASPHALT)
    solid.poly([(LEFT, TOP, 0), (RIGHT, TOP, 0), (RIGHT, TOP, DEPTH), (LEFT, TOP, DEPTH)], WHITE, out=(0, 1, 0))

    # Quay wall and skirt.
    for q, out, low in (
        (((LEFT, 0), (RIGHT, 0)), (0, 0, -1), -8.0), (((LEFT, 0), (LEFT, 60)), (-1, 0, 0), -8.0), (((RIGHT, 0), (RIGHT, 60)), (1, 0, 0), -8.0),
        (((LEFT, 60), (LEFT, DEPTH)), (-1, 0, 0), 1.8), (((RIGHT, 60), (RIGHT, DEPTH)), (1, 0, 0), 1.8), (((LEFT, DEPTH), (RIGHT, DEPTH)), (0, 0, 1), 1.8),
    ):
        (xa, za), (xb, zb) = q
        for y0, y1 in ((low, -0.5), (-0.5, TOP)) if low < 0 else ((low, TOP),):
            ground.patch((xa, y0, za), (xb, y0, zb), (xb, y1, zb), (xa, y1, za), (1, 1, 1), QUAY, 0.5, out, 3.0)
        solid.poly([(xa, low, za), (xb, low, zb), (xb, TOP, zb), (xa, TOP, za)], WHITE, out=out)

    # Lanes from the road to the booths.
    line(0, DEPTH, 0, 131, 0.12, YELLOW_LINE)
    line(0.18, DEPTH, 0.18, 131, 0.08, YELLOW_LINE)
    line(-3.5, DEPTH, -3.5, 147, 0.12)
    line(-3.5, 147, -13.0, 131, 0.12)
    line(3.5, DEPTH, 3.5, 146, 0.12)
    line(3.5, 146, 11.0, 128, 0.12)
    line(0, 131, 6.9, 124, 0.12, YELLOW_LINE)
    line(-2.0, 144, -8.0, 130, 0.12, dash=(1.5, 1.5))
    for x in ENTRY:
        arrow(x, 131.5)
        line(x - 1.75, 128, x - 1.75, 113, 0.10)
        line(x + 1.75, 128, x + 1.75, 113, 0.10)
        paint([(x - 1.6, 120.0), (x + 1.6, 120.0), (x + 1.6, 120.3), (x - 1.6, 120.3)])
        text("LOKET", x, 127.0, 0.9)
    # Queue.
    edges = [q + 1.75 for q in QUEUE] + [QUEUE[-1] - 1.75]
    for i, x in enumerate(edges):
        solid_line = i in (0, len(edges) - 1)
        line(x, STOP_LINE, x, QUEUE_END, 0.12, dash=None if solid_line else (4.0, 2.0))
    paint([(edges[-1], STOP_LINE), (edges[0], STOP_LINE), (edges[0], STOP_LINE + 0.4), (edges[-1], STOP_LINE + 0.4)])
    for i, x in enumerate(QUEUE):
        for z in (QUEUE_END - 3.5, 64.0, STOP_LINE + 7.0):
            text(str(i + 1), x, z, 2.0, YELLOW_LINE)
        for z in (88.0, 57.0, 46.0):
            arrow(x, z)
    text("BERHENTI DI GARIS", -11.25, STOP_LINE + 2.4, 0.55)
    # Guide lines to the link span, exit lane back to the road.
    line(-4.1, 3.0, -4.1, 0.2, 0.15, YELLOW_LINE)
    line(4.1, 14.0, 4.1, 0.2, 0.15, YELLOW_LINE)
    line(0, 9.0, 0, 0.3, 0.12, YELLOW_LINE, dash=(1.0, 1.0))
    line(4.1, 14.0, 5.2, 22.0, 0.12)
    line(5.2, 22.0, 5.2, 124.0, 0.12)
    line(12.8, 20.0, 12.8, 126.0, 0.12)
    line(4.1, 3.0, 12.8, 20.0, 0.12, dash=(2.0, 2.0))
    for z in (30, 58, 86, 114):
        arrow(9.0, z, math.pi)
    text("KELUAR", 9.0, 72, 1.1, facing=-1)
    text("PELAN", 9.0, 22.5, 0.9, facing=-1)
    # People: a green way from the hall to the ship, with zebras over the lanes.
    area(-25.0, -4.7, 24.0, 26.4, GREEN_WAY, 0.006)
    area(-6.9, -4.7, 0.6, 24.0, GREEN_WAY, 0.006)
    line(-25, 24.0, -6.9, 24.0, 0.10)
    line(-25, 26.4, -4.7, 26.4, 0.10)
    line(-6.9, 24.0, -6.9, 0.6, 0.10)
    line(-4.7, 26.4, -4.7, 0.6, 0.10)
    zebra(-18.0, -4.9, 24.1, 26.3, False)
    zebra(-24.8, -18.6, 72.2, 75.0, False)
    text("PEJALAN KAKI", -21.6, 24.9, 0.5)
    # Hatched areas nobody parks on.
    for z in np.arange(100.5, 111, 1.8):
        line(-23.5, z, -19.2, z - 1.7, 0.18, YELLOW_LINE)
    line(-23.6, 98.5, -19.1, 98.5, 0.12, YELLOW_LINE)
    line(-23.6, 111, -19.1, 111, 0.12, YELLOW_LINE)
    line(-23.6, 98.5, -23.6, 111, 0.12, YELLOW_LINE)
    line(-19.1, 98.5, -19.1, 111, 0.12, YELLOW_LINE)
    # Parking for staff on the far right.
    for z in np.arange(40, 101, 2.6):
        line(20.0, z, 25.6, z, 0.10)
    line(25.6, 40, 25.6, 100.1, 0.10)
    # Channels with gratings and lids of manholes.
    b = yard.steel
    for z, x0, x1 in ((9.0, -24, 26), (108.0, 14, 27)):
        for x in np.arange(x0, x1, 1.0):
            b.poly([(x + 0.01, TOP + 0.004, z - 0.17), (x + 0.99, TOP + 0.004, z - 0.17), (x + 0.99, TOP + 0.004, z + 0.17), (x + 0.01, TOP + 0.004, z + 0.17)], (0.07, 0.07, 0.07), RUBBER, 0, (0, 1, 0))
            for k in range(6):
                q = x + 0.09 + 0.16 * k
                b.poly([(q, TOP + 0.007, z - 0.17), (q + 0.06, TOP + 0.007, z - 0.17), (q + 0.06, TOP + 0.007, z + 0.17), (q, TOP + 0.007, z + 0.17)], STEEL, ZINC, 0.7, (0, 1, 0))
    for x, z in ((-2.0, 60), (15.5, 48), (15.0, 104), (-22, 90), (-30, 118)):
        b.disc((x, TOP + 0.006, z), (0, 1, 0), 0.36, (0.36, 0.35, 0.34), ZINC, 0.9, 18)


def build_quay():
    """Edge of the quay: bull rail, bollards, fenders, ladders, life rings."""
    b = yard.steel
    for x0, x1 in ((LEFT + 0.2, -4.6), (4.6, RIGHT - 0.2)):
        kerb([(x0, 0.25), (x1, 0.25)], 0.30, 0.35, True)
        rail(yard, [(x0 + 0.2, TOP, 1.0), (x1, TOP, 1.0)], spacing=2.0)
    for x in (LEFT + 0.25, RIGHT - 0.25):
        kerb([(x, 0.4), (x, 59.8)], 0.30, 0.35, True)
        rail(yard, [(x - np.sign(x) * 0.75, TOP, 1.0), (x - np.sign(x) * 0.75, TOP, 59.8)], spacing=2.0)
    for x in (-46, -36, -26, -16, 16, 25):
        twin_bollard(b, (x, TOP, 2.0), 1.5)
    for x in np.concatenate([np.arange(-50, -9, 5.0), np.arange(11, 28, 5.0)]):
        # Upright rubber tubes on chains.
        b.tube([(x, 0.3, -0.30), (x, 2.7, -0.30)], 0.26, (0.16, 0.16, 0.17), RUBBER, 0, 12)
        for s in (-0.15, 0.15):
            b.tube([(x + s, 2.7, -0.28), (x + s * 2.4, 2.92, -0.02)], 0.018, STEEL, ZINC, 0.9, 5, False)
    for x in (-6.4, 6.4):
        # Big fenders the nose of a ship leans on if she comes too far.
        b.beam((x, 0.6, -0.55), (x, 2.8, -0.55), 1.7, 0.24, (0.15, 0.15, 0.16), RUBBER, up=(0, 0, 1), bevel=0.03)
        for y in (1.0, 2.3):
            b.tube([(x, y, 0.0), (x, y, -0.45)], 0.36, (0.13, 0.13, 0.13), RUBBER, 0, 14)
        put_box((x, 1.5, -0.35), (0.85, 1.4, 0.32))
    for x in (-21, 20):
        for y in np.arange(-0.5, 3.0, 0.3):
            b.tube([(x - 0.2, y, -0.12), (x + 0.2, y, -0.12)], 0.014, YELLOW, PAINT, 0.8, 5, False)
        for s in (-0.2, 0.2):
            b.tube([(x + s, -0.8, -0.12), (x + s, 4.0, -0.12), (x + s, 4.0, 0.6)], 0.022, YELLOW, PAINT, 0.7, 6)
    for x in (-41, -21, 14, 23):
        b.beam((x, TOP, 1.3), (x, TOP + 1.7, 1.3), 0.07, 0.07, WHITE, PAINT, 0.5, up=(0, 0, 1))
        life_ring(yard, (x, TOP + 1.25, 1.34), (0, 0, 1))
        put_box((x, TOP + 0.85, 1.35), (0.4, 0.85, 0.12))
    for x in (-31, 10.2):
        sign(yard, "edge", (x, TOP + 0.62, 1.03), (1, 0, 0), 1.3)


def build_fence():
    b = yard.steel
    gate = 7.2
    runs = [((LEFT + 0.35, 60.5), (LEFT + 0.35, DEPTH - 0.35)), ((LEFT + 0.35, DEPTH - 0.35), (-gate, DEPTH - 0.35)), ((gate, DEPTH - 0.35), (RIGHT - 0.35, DEPTH - 0.35)), ((RIGHT - 0.35, DEPTH - 0.35), (RIGHT - 0.35, 60.5))]
    for (x0, z0), (x1, z1) in runs:
        a, c = np.array((x0, TOP, z0), float), np.array((x1, TOP, z1), float)
        size = np.linalg.norm(c - a)
        d = (c - a) / size
        n = round(size / 3.0)
        solid.beam(a + (0, 1.0, 0), c + (0, 1.0, 0), 0.16, 2.0, WHITE, bevel=0)
        for i in range(n):
            p, q = a + (c - a) * i / n, a + (c - a) * (i + 1) / n
            b.beam(p + (0, 0.28, 0), q + (0, 0.28, 0), 0.14, 0.56, CREAM, WALL, 0.7, bevel=0)
            b.beam(p, p + (0, 2.05, 0), 0.20, 0.20, CREAM, WALL, 0.6, up=(1, 0, 0), bevel=0.02)
            for h in (0.78, 1.90):
                b.beam(p + (0, h, 0), q + (0, h, 0), 0.04, 0.05, TEAL, PAINT, 0.6, bevel=0, ends=False)
            for k in range(1, 12):
                r = p + (q - p) * k / 12
                b.beam(r + (0, 0.60, 0), r + (0, 2.0, 0), 0.022, 0.022, TEAL, PAINT, 0.5, up=(1, 0, 0), bevel=0, ends=False)
        b.beam(c, c + (0, 2.05, 0), 0.20, 0.20, CREAM, WALL, 0.6, up=(1, 0, 0), bevel=0.02)
    # Pillars of the gate and the name beside it.
    for s in (-1, 1):
        x = s * gate
        b.box((x - 0.35, TOP, DEPTH - 0.8), (x + 0.35, TOP + 2.7, DEPTH - 0.1), CREAM, WALL, 0.5, bevel=0.03)
        b.box((x - 0.42, TOP + 2.7, DEPTH - 0.87), (x + 0.42, TOP + 2.85, DEPTH - 0.03), TEAL, PAINT, 0.3, bevel=0.03)
        put_box((x, TOP + 1.4, DEPTH - 0.45), (0.38, 1.4, 0.38))
    x0, x1, z = 11.5, 26.0, 143.0
    b.box((x0, TOP, z - 0.35), (x1, TOP + 0.5, z + 0.75), (0.70, 0.69, 0.66), WALL, 0.5, bevel=0.04)
    b.box((x0 + 0.3, TOP + 0.5, z - 0.15), (x1 - 0.3, TOP + 2.9, z + 0.15), CREAM, WALL, 0.4, bevel=0.04)
    b.box((x0 + 0.3, TOP + 2.9, z - 0.22), (x1 - 0.3, TOP + 3.05, z + 0.22), AMBER, PAINT, 0.3, bevel=0.02)
    mid = (x0 + x1) / 2
    b.letters(TERMINAL, (mid, TOP + 1.55, z + 0.15), (1, 0, 0), (0, 1, 0), 0.92, TEAL, PAINT, 0.0, 0.03, space=1.03)
    signs.put(yard.sign, "terminal_small", (mid, TOP + 0.98, z + 0.165), (1, 0, 0), (0, 1, 0), 4.2)
    solid.box((x0, TOP, z - 0.35), (x1, TOP + 3.0, z + 0.75), WHITE)
    lamps.extend((x, TOP + 0.7, z + 1.6, 1.6, 6.0) for x in (14.5, 18.7, 23.0))
    for x in (14.5, 18.7, 23.0):
        b.beveled((x, TOP + 0.6, z + 0.55), np.array([0.14, 0.09, 0.09]), np.eye(3), 0.02, DARK)
    # Flag poles.
    for k, x in enumerate((13.0, 15.0, 17.0)):
        zz = 139.5
        b.lathe((x, TOP, zz), [(0.16, 0), (0.16, 0.25), (0.05, 0.3), (0.035, 8.6), (0.06, 8.65), (0.0, 8.75)], WHITE, PAINT, 0.2, 8)
        put_box((x, TOP + 1.5, zz), (0.12, 1.5, 0.12))
        tints = ((0.80, 0.07, 0.06), (0.94, 0.94, 0.92)) if k == 1 else (TEAL, AMBER)
        for i, tint in enumerate(tints):
            y1 = TOP + 8.4 - 0.55 * i
            for flip in (False, True):
                b.sheet(lambda u, v: (x + 0.03, v, zz + 0.04 + u), np.linspace(0, 1.7, 9), [y1 - 0.55, y1], tint, CLOTH, lambda q: min(1.0, (q[2] - zz) / 1.7), flip=flip)


# --- Booths and queue -------------------------------------------------------------


def island(x0, x1, z0, z1):
    b = yard.steel
    b.box((x0, TOP, z0), (x1, TOP + 0.18, z1), (0.72, 0.71, 0.68), WALL, 0.4, bevel=0.04)
    for z, s in ((z0, -1), (z1, 1)):
        b.poly([(x0 + 0.05, TOP + 0.01, z + s * 0.006), (x1 - 0.05, TOP + 0.01, z + s * 0.006), (x1 - 0.05, TOP + 0.15, z + s * 0.006), (x0 + 0.05, TOP + 0.15, z + s * 0.006)], YELLOW, HAZARD, 0.3, (0, 0, s))
        for x in (x0 + 0.35, x1 - 0.35):
            b.lathe((x, TOP + 0.18, z - s * 0.4), [(0.09, 0), (0.09, 0.85), (0.05, 0.93), (0, 0.95)], YELLOW, PAINT, 0.4, 12)
            for y in (0.35, 0.65):
                b.lathe((x, TOP + 0.18 + y, z - s * 0.4), [(0.093, 0), (0.093, 0.12)], BLACK, PAINT, 0.2, 12)
            put_box((x, TOP + 0.6, z - s * 0.4), (0.1, 0.6, 0.1))
    for x, s in ((x0, -1), (x1, 1)):
        b.poly([(x + s * 0.004, TOP + 0.01, z0 + 0.05), (x + s * 0.004, TOP + 0.01, z1 - 0.05), (x + s * 0.004, TOP + 0.15, z1 - 0.05), (x + s * 0.004, TOP + 0.15, z0 + 0.05)], YELLOW, HAZARD, 0.4, (s, 0, 0))
    solid.box((x0, TOP, z0), (x1, TOP + 0.18, z1), WHITE)


def booth(x, z):
    """Ticket booth; its window looks to the lane on the left."""
    b = buildings.steel
    y, w, d, h = TOP + 0.18, 0.85, 1.35, 2.55
    ring = [(x - w, z + d), (x - w, z - d), (x + w, z - d), (x + w, z + d)]
    for i, (p, q) in enumerate(zip(ring, ring[1:] + ring[:1])):
        a, c = np.array((p[0], 0, p[1]), float), np.array((q[0], 0, q[1]), float)
        size = np.linalg.norm(c - a)
        u = (c - a) / size
        n = np.cross(u, (0, 1.0, 0))
        if n @ ((a + c) / 2 - (x, 0, z)) < 0:
            n = -n
        flip = np.dot(np.cross(u, (0, 1, 0)), n) < 0
        at = lambda s, v, o=0.0: a + u * s + (0, v, 0) + n * o
        hole = (0.18, size - 0.18, y + 1.0, y + 2.1, 0.06)
        b.sheet(at, [0, size], [y, y + 0.9], TEAL, PAINT, 0.35, look=n, flip=flip)
        b.sheet(at, [0, size], [y + 0.9, y + h], CREAM, PAINT, 0.25, [hole], look=n, flip=flip)
        b.room = BRIDGE
        b.sheet(lambda s, v: at(s, v, -0.06), [0, size], [y, y + h], (0.80, 0.79, 0.74), PANEL, 0, [hole], look=-n, flip=not flip)
        b.room = OPEN
        b.tunnel(hole, at, lambda s, v: at(s, v, -0.06), GREY, ZINC, 0.1)
        b.frame(hole, at, 0.04, 0.015, GREY, ZINC, 0.1, n)
        buildings.glass.poly([at(*q, -0.03) for q in outline(hole)], (0.85, 0.85, 0.85), out=n)
    b.room = BRIDGE
    b.box((x - w + 0.06, y, z - d + 0.06), (x + w - 0.06, y + 0.02, z + d - 0.06), (0.4, 0.42, 0.44), FLOOR)
    b.box((x - w + 0.06, y + 0.82, z - 0.8), (x - w + 0.55, y + 0.87, z + 0.8), TEAK, PANEL, bevel=0.01)
    b.box((x - w + 0.16, y + 0.92, z + 0.1), (x - w + 0.2, y + 1.25, z + 0.55), BLACK, PANEL)
    b.box((x - 0.05, y + 0.45, z - 0.25), (x + 0.4, y + 0.55, z + 0.2), DARK, VINYL, bevel=0.03)
    b.box((x + 0.36, y + 0.55, z - 0.25), (x + 0.42, y + 1.05, z + 0.2), DARK, VINYL, bevel=0.02)
    b.poly([(x - w + 0.06, y + h - 0.02, z - d + 0.06), (x + w - 0.06, y + h - 0.02, z - d + 0.06), (x + w - 0.06, y + h - 0.02, z + d - 0.06), (x - w + 0.06, y + h - 0.02, z + d - 0.06)], WHITE, PANEL, 0, (0, -1, 0))
    b.room = OPEN
    b.box((x - w - 0.2, y + h, z - d - 0.2), (x + w + 0.2, y + h + 0.16, z + d + 0.2), AMBER, PAINT, 0.3, bevel=0.03)
    b.beam((x - w - 0.13, y + 0.98, z - 0.55), (x - w - 0.13, y + 0.98, z + 0.55), 0.26, 0.035, STEEL, ZINC, 0.1)
    lamps.append((x, y + h - 0.35, z, 1.2, 4.0))
    b.room = BRIDGE
    b.box((x - 0.1, y + h - 0.07, z - 0.5), (x + 0.1, y + h - 0.03, z + 0.5), WHITE, LAMP, 0.35)
    b.room = OPEN
    sign(buildings, "open", (x, y + 2.33, z + d), (1, 0, 0), 0.62, glow=0.8)
    solid.box((x - w, TOP, z - d), (x + w, y + h + 0.16, z + d), WHITE)
    # Air conditioner on the back.
    b.box((x + w, y + 0.35, z - 0.45), (x + w + 0.30, y + 0.95, z + 0.40), WHITE, PAINT, 0.4, bevel=0.03)
    b.disc((x + w + 0.302, y + 0.65, z - 0.08), (1, 0, 0), 0.23, DARK, RUBBER, 0, 16)
    b.ring((x + w + 0.305, y + 0.65, z - 0.08), (1, 0, 0), 0.24, 0.012, GREY, PAINT, 0.2, 16, 4)


def build_booths():
    b = buildings.steel
    islands = ((-3.2, -0.9), (-9.2, -6.8), (-15.2, -12.8))
    for x0, x1 in islands:
        island(x0, x1, 114.5, 128.5)
    for lane in ENTRY:
        booth(lane + 3.05, BOOTH)
        height_sign = lane + 3.05
        sign(yard, "stop", (height_sign - 0.3, TOP + 1.75, 126.9), (1, 0, 0), 0.75)
        yard.steel.beam((height_sign - 0.3, TOP + 0.18, 126.87), (height_sign - 0.3, TOP + 2.0, 126.87), 0.06, 0.06, GREY, ZINC, 0.4, up=(0, 0, 1))
    # Roof over the lanes on slender posts.
    x0, x1, z0, z1, low, high = -15.6, -0.5, 115.6, 127.4, TOP + 5.25, TOP + 5.95
    for x in (-2.05, -8.0, -14.0):
        for z in (117.6, 125.6):
            b.box((x - 0.14, TOP + 0.18, z - 0.14), (x + 0.14, low, z + 0.14), WHITE, PAINT, 0.4, bevel=0.03)
            b.box((x - 0.17, TOP + 0.18, z - 0.17), (x + 0.17, TOP + 1.2, z + 0.17), TEAL, PAINT, 0.3, bevel=0.03)
            for s in (-1, 1):
                b.beam((x, low - 0.9, z), (x + s * 1.1, low + 0.02, z), 0.10, 0.10, WHITE, PAINT, 0.3)
            put_box((x, TOP + 2.7, z), (0.17, 2.6, 0.17))
    b.patch((x0, low, z0), (x1, low, z0), (x1, low, z1), (x0, low, z1), (0.90, 0.90, 0.87), PANEL, 0, (0, -1, 0), 1.6)
    for x in np.arange(x0 + 1.2, x1, 1.26):
        b.beam((x, low - 0.03, z0 + 0.1), (x, low - 0.03, z1 - 0.1), 0.05, 0.06, WHITE, PAINT, 0.1, bevel=0)
    b.patch((x0, high - 0.12, z0), (x1, high - 0.12, z0), (x1, high - 0.12, z1), (x0, high - 0.12, z1), (0.62, 0.64, 0.63), SHEET, 0.5, (0, 1, 0), 3.0)
    for q, out in ((((x0, z0), (x1, z0)), (0, 0, -1)), (((x0, z1), (x1, z1)), (0, 0, 1)), (((x0, z0), (x0, z1)), (-1, 0, 0)), (((x1, z0), (x1, z1)), (1, 0, 0))):
        (xa, za), (xb, zb) = q
        o = np.array(out, float) * 0.06
        b.beam(np.array((xa, (low + high) / 2, za)) + o, np.array((xb, (low + high) / 2, zb)) + o, 0.12, high - low, TEAL, PAINT, 0.2, bevel=0.02)
        b.beam(np.array((xa, low + 0.07, za)) + o * 2.1, np.array((xb, low + 0.07, zb)) + o * 2.1, 0.03, 0.10, AMBER, PAINT, 0.2, bevel=0)
    solid.box((x0, low, z0), (x1, high, z1), WHITE)
    for x in ENTRY:
        for z in (118.8, 121.6, 124.4):
            lamp(buildings, (x, low - 0.0, z), (1, 0, 0), 7.0, 11.0, (1.2, 0.3), 0, 0.5)
    mid = (x0 + x1) / 2
    signs.put(buildings.sign, "ticket", (mid, (low + high) / 2 + 0.02, z1 + 0.125), (1, 0, 0), (0, 1, 0), 3.4, glow=0.6)
    # The name stands on the roof in single letters, with a frame behind.
    b.letters(TERMINAL, (mid, high + 0.22, z1 - 0.5), (1, 0, 0), (0, 1, 0), 1.25, AMBER, PAINT, 0.0, 0.06, space=1.05)
    b.letters(TERMINAL, (mid, high + 0.22, z1 - 0.5), (1, 0, 0), (0, 1, 0), 1.25, (0.10, 0.12, 0.13), PAINT, 0.0, 0.0, space=1.05)
    b.letters(TERMINAL, (mid, high + 0.22, z1 - 0.62), (-1, 0, 0), (0, 1, 0), 1.25, TEAL, PAINT, 0.0, 0.0, space=1.05)
    for y in (0.42, 1.2):
        b.beam((x0 + 1.4, high + y, z1 - 0.60), (x1 - 1.4, high + y, z1 - 0.60), 0.05, 0.05, GREY, ZINC, 0.3, bevel=0)
    for x in np.arange(x0 + 1.6, x1 - 1.2, 2.3):
        b.beam((x, high - 0.1, z1 - 0.64), (x, high + 1.4, z1 - 0.64), 0.05, 0.05, GREY, ZINC, 0.3, up=(0, 0, 1), bevel=0)
        b.beam((x, high - 0.1, z1 - 1.5), (x, high + 1.2, z1 - 0.66), 0.04, 0.04, GREY, ZINC, 0.3, bevel=0)
    lamps.append((mid, high + 0.8, z1 + 1.2, 1.5, 6.0))
    lamps.append((mid - 4, high + 0.8, z1 + 1.2, 1.5, 6.0))
    lamps.append((mid + 4, high + 0.8, z1 + 1.2, 1.5, 6.0))


def barrier_arm():
    """Boom in its own frame: hinge at 0, reaching to -x."""
    m = Mesh()
    m.box((-0.18, -0.09, -0.07), (0.42, 0.09, 0.07), DARK, PAINT, 0.2, bevel=0.02)
    long = 3.55
    n = 9
    for i in range(n):
        a, c = -0.15 - (long - 0.15) * i / n, -0.15 - (long - 0.15) * (i + 1) / n
        m.beam((a, 0, 0), (c, 0, 0), 0.05, 0.10, RED if i % 2 == 0 else WHITE, GELCOAT, 0.1, bevel=0.008)
    m.box((-long - 0.02, -0.055, -0.03), (-long, 0.055, 0.03), BLACK, RUBBER)
    for x in (-1.2, -2.6):
        m.disc((x, 0, 0.028), (0, 0, 1), 0.045, (0.95, 0.10, 0.06), BULB, 0.3, 10)
    return m


def build_barriers():
    for lane in ENTRY:
        x = lane + 1.95
        b = yard.steel
        b.box((x - 0.17, TOP + 0.18, BARRIER - 0.55), (x + 0.19, TOP + 1.22, BARRIER - 0.13), AMBER, PAINT, 0.3, bevel=0.03)
        b.box((x - 0.19, TOP + 1.22, BARRIER - 0.57), (x + 0.21, TOP + 1.27, BARRIER - 0.11), DARK, PAINT, 0.2, bevel=0.015)
        b.tube([(x, TOP + 1.0, BARRIER - 0.16), (x, TOP + 1.0, BARRIER + 0.06)], 0.05, STEEL, ZINC, 0.1, 10)
        put_box((x, TOP + 0.7, BARRIER - 0.34), (0.2, 0.55, 0.22))
        # A rest for the tip.
        r = lane - 1.82
        b.beam((r, TOP + 0.18, BARRIER), (r, TOP + 0.93, BARRIER), 0.06, 0.06, DARK, PAINT, 0.3, up=(0, 0, 1))
        b.box((r - 0.05, TOP + 0.9, BARRIER - 0.07), (r + 0.05, TOP + 0.94, BARRIER + 0.07), DARK)


def lit_lens(at, tint):
    m = Mesh()
    # The kind for lamps that burn by day as well.
    m.room = HOLD
    x, y, z = at
    m.disc((x, y, z), (0, 0, 1), 0.135, tint, LAMP, 0.8, 18)
    return m


def build_gantry():
    """Portal over the stop line with one set of lights for each lane."""
    b = yard.steel
    z, y = 29.6, TOP + 6.3
    x0, x1 = -20.6, -2.6
    lights = {"LampRed": Mesh(), "LampAmber": Mesh(), "LampGreen": Mesh()}
    for x in (x0, x1):
        b.box((x - 0.45, TOP - 0.05, z - 0.45), (x + 0.45, TOP + 0.35, z + 0.45), (0.70, 0.69, 0.66), WALL, 0.4, bevel=0.04)
        b.tube([(x, TOP + 0.35, z), (x, y + 0.75, z)], [0.17, 0.14], STEEL, ZINC, 0.3, 14)
        b.lathe((x, TOP + 0.35, z), [(0.30, 0), (0.30, 0.03), (0.18, 0.05)], STEEL, ZINC, 0.5, 14)
        put_box((x, TOP + 3.0, z), (0.22, 3.4, 0.22))
        put_box((x, TOP + 0.17, z), (0.45, 0.18, 0.45))
        for h in np.arange(0.4, 1.9, 0.5):
            b.lathe((x, TOP + h, z), [(0.178, 0), (0.177, 0.25)], YELLOW, PAINT, 0.3, 14)
            b.lathe((x, TOP + h + 0.25, z), [(0.177, 0), (0.176, 0.25)], BLACK, PAINT, 0.3, 14)
    for h in (0.0, 0.7):
        b.beam((x0, y + h, z), (x1, y + h, z), 0.09, 0.09, STEEL, ZINC, 0.3, bevel=0)
    for i in range(18):
        a, c = x0 + (x1 - x0) * i / 18, x0 + (x1 - x0) * (i + 1) / 18
        b.beam((a, y + 0.7 * (i % 2), z), (c, y + 0.7 * (1 - i % 2), z), 0.045, 0.045, STEEL, ZINC, 0.3, bevel=0)
    for i, x in enumerate(QUEUE):
        c = np.array((x, y - 0.62, z + 0.16))
        b.box((x - 0.30, y - 1.24, z + 0.05), (x + 0.30, y + 0.02, z + 0.08), BLACK, PAINT, 0.1, bevel=0.01)
        b.box((x - 0.19, y - 1.15, z + 0.08), (x + 0.19, y - 0.07, z + 0.26), BLACK, PAINT, 0.1, bevel=0.03)
        for k, (name, tint, dim) in enumerate((("LampRed", (1.0, 0.10, 0.05), (0.26, 0.05, 0.05)), ("LampAmber", (1.0, 0.62, 0.08), (0.26, 0.17, 0.05)), ("LampGreen", (0.10, 1.0, 0.55), (0.05, 0.22, 0.14)))):
            at = (x, y - 0.25 - 0.36 * k, z + 0.264)
            b.disc(at, (0, 0, 1), 0.14, dim, GELCOAT, 0, 18)
            lights[name].add(lit_lens((at[0], at[1], at[2] + 0.012), tint))
            # Visor, half a tube.
            t = np.linspace(-0.15 * math.pi, 1.15 * math.pi, 9)
            for t0, t1 in zip(t, t[1:]):
                q = [(at[0] + 0.155 * math.cos(v), at[1] + 0.155 * math.sin(v), at[2] + o) for v, o in ((t0, 0), (t1, 0), (t1, 0.22 if 0 < t1 < math.pi else 0.08), (t0, 0.22 if 0 < t0 < math.pi else 0.08))]
                out = np.array((math.cos((t0 + t1) / 2), math.sin((t0 + t1) / 2), 0))
                b.poly(q, BLACK, PAINT, 0, out)
                b.poly([np.array(v) - out * 0.004 for v in q], BLACK, RUBBER, 0, -out)
        b.box((x + 0.42, y - 0.75, z + 0.05), (x + 1.02, y - 0.05, z + 0.09), BLUE, PAINT, 0.1, bevel=0.01)
        b.letters(str(i + 1), (x + 0.72, y - 0.63, z + 0.09), (1, 0, 0), (0, 1, 0), 0.46, WHITE, PAINT, 0, 0.012)
    signs.put(yard.sign, "queue", (-11.25, y + 1.25, z + 0.06), (1, 0, 0), (0, 1, 0), 5.2, glow=0.4)
    b.box((-13.9, y + 0.86, z), (-8.6, y + 1.64, z + 0.05), DARK, PAINT, 0.2, bevel=0.01)
    return lights


# --- Link span and berth ----------------------------------------------------------


def build_link_span():
    b = link.steel
    w = 4.0
    b.patch((-w, TOP, -SPAN), (w, TOP, -SPAN), (w, TOP, 0), (-w, TOP, 0), (0.40, 0.42, 0.41), DECK, 0.8, (0, 1, 0), 1.0)
    for z in np.arange(-15.5, -0.2, 0.45):
        b.box((-w + 0.35, TOP - 0.002, z - 0.018), (w - 0.35, TOP + 0.010, z + 0.018), (0.36, 0.37, 0.36), DECK, 0.9, skip="yxX", step=2.0)
    b.box((-w, TOP - 0.10, -SPAN), (w, TOP, 0), DARK, PAINT, 0.7, skip="Yy")
    b.patch((-w, TOP - 0.10, -SPAN), (w, TOP - 0.10, -SPAN), (w, TOP - 0.10, 0), (-w, TOP - 0.10, 0), DARK, PAINT, 0.8, (0, -1, 0), 2.0)
    # Main girders outside, cross beams below.
    for s in (-1, 1):
        x = s * (w + 0.16)
        b.beam((x, TOP - 0.45, -SPAN + 0.3), (x, TOP - 0.45, 0), 0.03, 1.1, TEAL, PAINT, 0.7, bevel=0)
        for y in (TOP - 1.0, TOP + 0.10):
            b.beam((x, y, -SPAN + 0.3), (x, y, 0), 0.32, 0.05, TEAL, PAINT, 0.7, bevel=0.01)
        for z in np.arange(-SPAN + 1, 0, 1.5):
            b.beam((x + s * 0.02, TOP - 0.98, z), (x + s * 0.02, TOP + 0.08, z), 0.26, 0.02, TEAL, PAINT, 0.7, up=(0, 0, 1), bevel=0)
        rail(link, [(s * w, TOP + 0.02, -0.1), (s * w, TOP + 0.02, -13.9)], spacing=1.5, color=YELLOW)
        b.poly([(s * (w - 0.25), TOP + 0.006, -SPAN), (s * w, TOP + 0.006, -SPAN), (s * w, TOP + 0.006, 0), (s * (w - 0.25), TOP + 0.006, 0)], YELLOW, HAZARD, 0.4, (0, 1, 0))
        solid.box((s * w, TOP - 1.0, -SPAN), (s * (w + 0.32), TOP + 0.12, 0), WHITE)
    for z in np.arange(-SPAN + 1.0, 0, 2.0):
        b.beam((-w, TOP - 0.40, z), (w, TOP - 0.40, z), 0.16, 0.6, DARK, PAINT, 0.8, bevel=0)
    for z in np.arange(-15, -1, 2.0):
        b.poly([(-0.06, TOP + 0.013, z), (0.06, TOP + 0.013, z), (0.06, TOP + 0.013, z + 1.1), (-0.06, TOP + 0.013, z + 1.1)], WHITE, MARKING, 0.6, (0, 1, 0))
    solid.box((-w, TOP - 0.4, -SPAN), (w, TOP, 0), WHITE)
    # Cover plate over the hinge.
    b.box((-w, TOP + 0.002, -0.35), (w, TOP + 0.014, 0.35), STEEL, ZINC, 0.7, skip="y", step=2.0)
    # Towers with cylinders that carry the seaward end.
    z = -12.6
    for s in (-1, 1):
        x = s * 5.7
        for dz in (-0.8, 0.8):
            b.beam((x, -8, z + dz), (x, TOP + 8.6, z + dz), 0.42, 0.42, TEAL, PAINT, 0.5, up=(0, 0, 1), bevel=0.03)
        for y0 in np.arange(-0.5, 10, 2.1):
            b.beam((x, y0, z - 0.8), (x, y0 + 2.1, z + 0.8), 0.12, 0.12, TEAL, PAINT, 0.5, bevel=0)
            b.beam((x, y0, z - 0.8), (x, y0, z + 0.8), 0.14, 0.14, TEAL, PAINT, 0.5, bevel=0)
        b.box((x - 0.55, -8, z - 1.4), (x + 0.55, 1.3, z + 1.4), (0.60, 0.59, 0.56), WALL, 0.9, bevel=0.05)
        # Cylinder, rod, and the lug on the girder.
        c = s * 4.95
        b.tube([(c, TOP + 7.9, z), (c, TOP + 3.7, z)], 0.17, YELLOW, PAINT, 0.4, 16)
        b.tube([(c, TOP + 3.7, z), (c, TOP - 0.2, z)], 0.085, (0.86, 0.87, 0.88), ZINC, 0.0, 12)
        b.tube([(c, TOP + 3.65, z), (c, TOP + 3.80, z)], 0.21, DARK, PAINT, 0.3, 16)
        b.beam((s * 4.2, TOP - 0.35, z), (s * 5.15, TOP - 0.35, z), 0.36, 0.30, TEAL, PAINT, 0.6, bevel=0.02)
        b.beam((s * 4.75, TOP + 7.95, z), (s * 5.9, TOP + 7.95, z), 0.5, 0.36, TEAL, PAINT, 0.5, bevel=0.03)
        for k in (-0.10, 0.10):
            b.tube([(c + s * 0.2, TOP + 7.6, z + k), (c + s * 0.35, TOP + 5.0, z + k * 2), (x - s * 0.24, TOP + 1.6, z + k * 2), (x - s * 0.24, TOP + 0.5, z + 1.2)], 0.022, BLACK, RUBBER, 0, 6)
        put_box((x, TOP + 3.0, z), (0.9, 5.4, 1.05))
        # Hydraulic pump and its control stand on the quay.
        q = s * 9.0
        b.box((q - 0.7, TOP, 1.6), (q + 0.7, TOP + 1.15, 2.6), TEAL, PAINT, 0.4, bevel=0.04)
        b.box((q - 0.74, TOP + 1.15, 1.56), (q + 0.74, TOP + 1.2, 2.64), DARK, PAINT, 0.4, bevel=0.015)
        for k in range(6):
            b.box((q - 0.5, TOP + 0.3 + 0.11 * k, 2.6), (q + 0.1, TOP + 0.36 + 0.11 * k, 2.62), DARK, PAINT, 0.2)
        b.tube([(q - s * 0.6, TOP + 0.10, 1.5), (q - s * 1.2, TOP + 0.05, 1.35), (x, TOP + 0.05, 1.35), (x, TOP + 0.05, 0.0)], 0.04, BLACK, RUBBER, 0, 6)
        put_box((q, TOP + 0.6, 2.1), (0.72, 0.6, 0.52))
        # Catwalk from the quay to the tower.
        b.box((s * 5.05, TOP + 0.02, z + 1.4), (s * 6.1, TOP + 0.07, -0.0), STEEL, ZINC, 0.4, step=2.0)
        solid.box((s * 5.05, TOP - 0.05, z + 1.4), (s * 6.1, TOP + 0.07, 0), WHITE)
        rail(link, [(s * 6.12, TOP + 0.05, 0.6), (s * 6.12, TOP + 0.05, z + 1.4)], spacing=1.8, color=YELLOW)
    b.beam((-5.9, TOP + 8.4, z), (5.9, TOP + 8.4, z), 0.55, 0.65, TEAL, PAINT, 0.4, bevel=0.03)
    solid.box((-5.9, TOP + 8.0, z - 0.3), (5.9, TOP + 8.7, z + 0.3), WHITE)
    for s in (-1, 1):
        b.poly([(s * 3.2, TOP + 8.10, z + 0.281), (s * 5.4, TOP + 8.10, z + 0.281), (s * 5.4, TOP + 8.30, z + 0.281), (s * 3.2, TOP + 8.30, z + 0.281)], YELLOW, HAZARD, 0.2, (0, 0, 1))
        lamp(link, (s * 2.6, TOP + 8.06, z), (1, 0, 0), 14.0, 16.0, (1.0, 0.3), 0, 0.6)
    signs.put(link.sign, "ship", (0, TOP + 8.42, z + 0.285), (1, 0, 0), (0, 1, 0), 2.4, glow=0.4)
    signs.put(link.sign, "height", (0, TOP + 8.42, z - 0.285), (-1, 0, 0), (0, 1, 0), 1.6, glow=0.3)


def build_berth():
    """Dolphins beside the ship, clear of |x| < 11, joined by a catwalk."""
    b = link.steel
    for s in (-1, 1):
        for z in (-30.0, -58.0, -86.0, -114.0):
            x = s * 13.4
            for dx, dz in ((-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)):
                b.tube([(x + dx * 1.25, -8, z + dz * 1.25), (x + dx, 2.2, z + dz)], 0.36, (0.42, 0.40, 0.37), ANTIFOUL, 0.5, 12, False)
            b.box((x - 1.7, 2.2, z - 1.7), (x + 1.7, 3.4, z + 1.7), (0.68, 0.67, 0.64), WALL, 0.8, bevel=0.08)
            solid.box((x - 1.7, -8, z - 1.7), (x + 1.7, 3.4, z + 1.7), WHITE)
            # Fender: steel frame with dark plates on rubber cones.
            f = s * 11.1
            b.box((f, 0.2, z - 1.25), (f + s * 0.12, 4.3, z + 1.25), (0.12, 0.12, 0.13), RUBBER, 0, bevel=0.02)
            b.box((f + s * 0.12, 0.3, z - 1.15), (f + s * 0.30, 4.2, z + 1.15), TEAL, PAINT, 0.8, bevel=0.02)
            for k in (-0.6, 0.6):
                b.tube([(f + s * 0.3, 2.8, z + k), (s * 11.75, 2.8, z + k)], [0.26, 0.42], (0.12, 0.12, 0.12), RUBBER, 0, 14)
            solid.box((f, 0.2, z - 1.25), (s * 11.8, 4.3, z + 1.25), WHITE)
            twin_bollard(b, (x + s * 0.3, 3.4, z), 1.5)
            for y in np.arange(0.3, 3.4, 0.3):
                b.tube([(x - 0.2, y, z + 1.78), (x + 0.2, y, z + 1.78)], 0.014, YELLOW, PAINT, 0.8, 4, False)
            for k in (-0.2, 0.2):
                b.tube([(x + k, 0, z + 1.78), (x + k, 4.3, z + 1.78)], 0.022, YELLOW, PAINT, 0.8, 5, False)
            # Beacon.
            q = x + s * 1.3
            b.tube([(q, 3.4, z - 1.3), (q, 5.2, z - 1.3)], 0.05, WHITE, PAINT, 0.4, 8)
            b.lathe((q, 5.2, z - 1.3), [(0.08, 0), (0.08, 0.16), (0.04, 0.22)], (0.05, 0.95, 0.4) if s > 0 else (1.0, 0.08, 0.05), BULB, 0.7, 10)
        # Catwalk along the dolphins, back to the quay.
        x = s * 14.6
        stops = [0.0, -28.4, -31.6, -56.4, -59.6, -84.4, -87.6, -112.4]
        for z0, z1 in zip(stops[::2], stops[1::2]):
            y = 3.42
            b.box((x - 0.55, y - 0.05, z1), (x + 0.55, y, z0), STEEL, ZINC, 0.4, step=2.5)
            for k in (-0.5, 0.5):
                b.beam((x + k, y - 0.2, z0), (x + k, y - 0.2, z1), 0.10, 0.34, TEAL, PAINT, 0.6, bevel=0)
                rail(link, [(x + k * 1.06, y, z0 - 0.1), (x + k * 1.06, y, z1 + 0.1)], spacing=2.4, bars=(0.55,), color=WHITE)
            solid.box((x - 0.55, y - 0.2, z1), (x + 0.55, y, z0), WHITE)
        # Two steps up from the quay.
        b.box((x - 0.6, TOP, 0.0), (x + 0.6, TOP + 0.21, 0.35), (0.7, 0.69, 0.66), WALL, 0.5, bevel=0.02)


# --- Waiting hall -----------------------------------------------------------------


def build_hall():
    """Hall with a two-tier hip roof, open to the yard."""
    b = buildings.steel
    x0, x1, z0, z1 = HALL
    floor, wall, eave = TOP + 0.15, TOP + 3.6, TOP + 4.0
    gx0, gx1, gz0, gz1 = x0 + 1.4, x1 - 1.6, z0 + 1.6, z1 - 1.6
    b.box((x0, TOP - 0.05, z0), (x1, floor, z1), (0.70, 0.69, 0.66), WALL, 0.4, skip="yY")
    b.patch((x0, floor, z0), (x1, floor, z0), (x1, floor, z1), (x0, floor, z1), (0.80, 0.79, 0.74), TILE, 0, (0, 1, 0), 1.8)
    solid.box((x0, TOP, z0), (x1, floor, z1), WHITE)
    # Columns on the outer line.
    xs, zs = np.linspace(gx0, gx1, 5), np.linspace(gz0, gz1, 8)
    columns = [(x, z) for x in xs for z in zs if x in (xs[0], xs[-1]) or z in (zs[0], zs[-1])] + [(x, z) for x in (xs[1], xs[3]) for z in (zs[2], zs[5])]
    for x, z in columns:
        b.box((x - 0.18, floor, z - 0.18), (x + 0.18, wall + 0.5, z + 0.18), CREAM, WALL, 0.2, bevel=0.03)
        b.box((x - 0.23, floor, z - 0.23), (x + 0.23, floor + 0.7, z + 0.23), TEAL, WALL, 0.3, bevel=0.03)
        b.box((x - 0.26, wall - 0.1, z - 0.26), (x + 0.26, wall + 0.08, z + 0.26), TEAK, WOOD, 0, bevel=0.03)
        put_box((x, floor + 1.9, z), (0.2, 1.9, 0.2))

    # Walls: closed at the back (west) and in part at the ends; glass in front.
    def panel(a, c, kind):
        a, c = np.array((a[0], 0, a[1]), float), np.array((c[0], 0, c[1]), float)
        size = np.linalg.norm(c - a)
        u = (c - a) / size
        middle = np.array(((gx0 + gx1) / 2, 0, (gz0 + gz1) / 2))
        n = np.cross(u, (0, 1.0, 0))
        if n @ ((a + c) / 2 - middle) < 0:
            n = -n
        at = lambda s, y, o=0.0: a + u * s + (0, y, 0) + n * o
        flip = np.dot(np.cross(u, (0, 1, 0)), n) < 0
        if kind == "open":
            return
        low = floor + (0.9 if kind == "glass" else 1.0)
        holes = [(0.35, size - 0.35, low, wall - 0.45, 0.0)] if kind in ("glass", "window") else []
        for sign_, o in ((1, 0.08), (-1, -0.08)):
            b.room = OPEN if sign_ > 0 else SALOON
            for y0, y1, tint, k in ((floor, floor + 0.85, (0.62, 0.70, 0.68), TILE), (floor + 0.85, wall + 0.5, CREAM, WALL)):
                b.sheet(lambda s, y: at(s, y, o), np.linspace(0, size, 3), [y0, y1], tint, k, 0.4 if sign_ > 0 else 0.0, holes if y0 > floor else (), look=n * sign_, flip=flip if sign_ > 0 else not flip)
        b.room = OPEN
        for h in holes:
            b.tunnel(h, lambda s, y: at(s, y, 0.08), lambda s, y: at(s, y, -0.08), CREAM, WALL, 0.2)
            buildings.glass.poly([at(*q) for q in outline(h)], (0.95, 0.95, 0.95), out=n)
            count = max(2, round((h[1] - h[0]) / 1.2))
            for i in range(count + 1):
                s = h[0] + (h[1] - h[0]) * i / count
                b.beam(at(s, h[2]), at(s, h[3]), 0.05, 0.08, DARK, PAINT, 0.1, up=n, bevel=0)
            for y in (h[2], h[3], h[3] - 0.5):
                b.beam(at(h[0], y), at(h[1], y), 0.08, 0.05, DARK, PAINT, 0.1, bevel=0)
        mid = at(size / 2, (floor + wall) / 2 + 0.2)
        solid.beam(at(0, 0) * (1, 0, 1) + (0, mid[1], 0), at(size, 0) * (1, 0, 1) + (0, mid[1], 0), 0.2, wall - floor + 0.4, WHITE, bevel=0)
    for i in range(7):
        panel((gx0, zs[i]), (gx0, zs[i + 1]), "window" if i % 2 else "closed")
        panel((gx1, zs[i]), (gx1, zs[i + 1]), "open" if i in (1, 3, 5) else "glass")
    for i in range(4):
        panel((xs[i], gz0), (xs[i + 1], gz0), "window" if i != 2 else "open")
        panel((xs[i], gz1), (xs[i + 1], gz1), "window" if i != 2 else "open")
    # Ring beam, ceiling with coffers and lamps.
    for p, q in (((gx0, gz0), (gx1, gz0)), ((gx0, gz1), (gx1, gz1)), ((gx0, gz0), (gx0, gz1)), ((gx1, gz0), (gx1, gz1))):
        b.beam((p[0], wall + 0.28, p[1]), (q[0], wall + 0.28, q[1]), 0.30, 0.44, TEAK, WOOD, 0.1, bevel=0.03)
    b.room = SALOON
    b.patch((gx0, wall + 0.45, gz0), (gx1, wall + 0.45, gz0), (gx1, wall + 0.45, gz1), (gx0, wall + 0.45, gz1), (0.92, 0.91, 0.87), PANEL, 0, (0, -1, 0), 2.0)
    for z in zs[1:-1]:
        b.beam((gx0, wall + 0.36, z), (gx1, wall + 0.36, z), 0.16, 0.18, TEAK, WOOD, 0, bevel=0)
    b.room = OPEN
    for x in (xs[0] + 2.4, (gx0 + gx1) / 2, xs[-1] - 2.4):
        for z in (zs[:-1] + zs[1:]) / 2:
            buildings.steel.room = SALOON
            lamp(buildings, (x, wall + 0.42, z), (0, 0, 1), 5.0, 9.0, (1.2, 0.3), 0.02, 0.5)
            buildings.steel.room = OPEN

    # Roof: wide skirt, a band of vents, steep top.
    def hip(low, high, ring_low, ring_high, tint):
        (a0, a1, c0, c1), (d0, d1, e0, e1) = ring_low, ring_high
        for q, out in (([(a0, c0), (a1, c0), (d1, e0), (d0, e0)], (0, 1, -1)), ([(a1, c1), (a0, c1), (d0, e1), (d1, e1)], (0, 1, 1)), ([(a0, c1), (a0, c0), (d0, e0), (d0, e1)], (-1, 1, 0)), ([(a1, c0), (a1, c1), (d1, e1), (d1, e0)], (1, 1, 0))):
            p = [(q[0][0], low, q[0][1]), (q[1][0], low, q[1][1]), (q[2][0], high, q[2][1]), (q[3][0], high, q[3][1])]
            b.patch(*p, tint, SHEET, 0.35, out, 2.5)
            b.patch(*[np.array(v) - (0, 0.06, 0) for v in p], (0.80, 0.78, 0.72), PANEL, 0, -np.array(out, float), 2.5)
        for (px, pz), (qx, qz) in (((a0, c0), (d0, e0)), ((a1, c0), (d1, e0)), ((a1, c1), (d1, e1)), ((a0, c1), (d0, e1))):
            b.tube([(px, low + 0.02, pz), (qx, high + 0.02, qz)], 0.09, tint, PAINT, 0.2, 8)
        for p, q in (((a0, c0), (a1, c0)), ((a0, c1), (a1, c1)), ((a0, c0), (a0, c1)), ((a1, c0), (a1, c1))):
            b.beam((p[0], low - 0.06, p[1]), (q[0], low - 0.06, q[1]), 0.05, 0.22, TEAL, PAINT, 0.3, bevel=0.01)
    cx, cz = (x0 + x1) / 2, (z0 + z1) / 2
    hip(eave - 0.1, eave + 2.3, (x0 - 0.4, x1 + 0.4, z0 - 0.4, z1 + 0.4), (cx - 5.0, cx + 5.0, cz - 12.0, cz + 12.0), ROOF)
    for s in (-1, 1):
        for q in (((cx + s * 4.7, cz - 11.7), (cx + s * 4.7, cz + 11.7), (s, 0, 0)), ((cx - 4.7, cz + s * 11.7), (cx + 4.7, cz + s * 11.7), (0, 0, s))):
            (xa, za), (xb, zb), out = q
            b.patch((xa, eave + 2.2, za), (xb, eave + 2.2, zb), (xb, eave + 3.0, zb), (xa, eave + 3.0, za), CREAM, WALL, 0.3, out, 3.0)
            size = math.hypot(xb - xa, zb - za)
            for i in range(1, int(size / 1.6)):
                t = i * 1.6 / size
                c = np.array((xa + (xb - xa) * t, eave + 2.62, za + (zb - za) * t)) + np.array(out) * 0.02
                b.beam(c - np.array((out[2], 0, out[0])) * 0.5, c + np.array((out[2], 0, out[0])) * 0.5, 0.03, 0.42, (0.30, 0.24, 0.18), WOOD, 0, bevel=0)
    hip(eave + 2.95, eave + 6.4, (cx - 5.7, cx + 5.7, cz - 12.7, cz + 12.7), (cx - 0.05, cx + 0.05, cz - 7.5, cz + 7.5), ROOF)
    b.tube([(cx, eave + 6.45, cz - 7.6), (cx, eave + 6.45, cz + 7.6)], 0.12, ROOF, PAINT, 0.2, 8)
    for s in (-1, 1):
        b.lathe((cx, eave + 6.45, cz + s * 7.5), [(0.12, 0), (0.18, 0.12), (0.08, 0.3), (0.13, 0.42), (0.0, 0.85)], TEAL, PAINT, 0.2, 10)
    solid.box((x0 - 0.4, eave - 0.2, z0 - 0.4), (x1 + 0.4, eave, z1 + 0.4), WHITE)
    # Lamps under the eaves on the side of the yard and at both ends.
    for z in (65.0, 72.5, 87.5, 95.0):
        lamp(buildings, (x1 - 0.7, eave - 0.02, z), (0, 0, 1), 5.0, 9.0, (0.9, 0.2), 0.0, 0.5)
    for z in (z0 + 0.7, z1 - 0.7):
        lamp(buildings, (cx + 2.7, eave - 0.02, z), (1, 0, 0), 5.0, 9.0, (0.9, 0.2), 0.0, 0.5)
    # Inside: seats, counters, departures. Outside: the name.
    seats = ferry.seat_row()
    m = buildings.steel
    for x in (-46.0, -42.6, -39.2, -35.8):
        for z in (70.0, 75.5, 80.5, 86.0):
            m.add(seats[8], (x, floor, z), math.pi / 2)
            put_box((x, floor + 0.45, z), (0.35, 0.45, 2.1))
    b.room = SALOON
    z = gz1 - 2.2
    m.box((gx0 + 0.6, floor, z - 0.35), (gx0 + 8.0, floor + 1.1, z + 0.35), TEAL, PANEL, bevel=0.03)
    m.box((gx0 + 0.5, floor + 1.1, z - 0.45), (gx0 + 8.1, floor + 1.15, z + 0.45), TEAK, WOOD, bevel=0.01)
    b.room = OPEN
    put_box((gx0 + 4.3, floor + 0.55, z), (3.8, 0.58, 0.45))
    signs.put(buildings.sign, "ticket", (gx0 + 4.3, wall - 0.35, z - 0.2), (-1, 0, 0), (0, 1, 0), 3.6, glow=0.6)
    signs.put(buildings.sign, "times", (gx1 - 4.5, wall - 0.95, gz1 - 0.12), (-1, 0, 0), (0, 1, 0), 2.6, glow=0.9)
    signs.put(buildings.sign, "times", (gx0 + 0.10, wall - 1.0, zs[2] + 2.3), (0, 0, -1), (0, 1, 0), 2.6, glow=0.9)
    signs.put(buildings.sign, "hall", (x1 + 0.46, eave - 0.62, cz), (0, 0, -1), (0, 1, 0), 5.6, glow=0.5)
    m.box((x1 + 0.38, eave - 1.0, cz - 2.9), (x1 + 0.44, eave - 0.24, cz + 2.9), DARK, PAINT, 0.1)
    for z in (gz0 + 3.0, gz1 - 5.0):
        extinguisher(buildings, (gx0 + 0.09, floor + 0.35, z), (1, 0, 0))
    seat = bench(1.8)
    for z in (66.0, 80.0, 94.5):
        b.add(seat, (gx1 + 0.75, floor, z), -math.pi / 2)
        put_box((gx1 + 0.7, floor + 0.3, z), (0.26, 0.3, 0.9))
    for z in (69.0, 91.0):
        bin_(b, (gx1 + 0.8, floor, z))


def bin_(b, at):
    b.lathe(at, [(0.19, 0.02), (0.24, 0.62), (0.26, 0.64), (0.26, 0.70), (0.12, 0.78)], (0.08, 0.36, 0.22), GELCOAT, 0.2, 14)
    put_box(np.array(at) + (0, 0.39, 0), (0.22, 0.39, 0.22))


# --- Masts and small things -------------------------------------------------------


MASTS = [(-21.6, 58.0), (-21.6, 114.0), (15.8, 34.0), (15.8, 92.0), (-22.5, 7.5), (22.0, 128.0), (24.5, 8.5)]


def build_masts():
    b = yard.steel
    for x, z in MASTS:
        b.box((x - 0.55, TOP - 0.05, z - 0.55), (x + 0.55, TOP + 0.6, z + 0.55), (0.70, 0.69, 0.66), WALL, 0.5, bevel=0.06)
        b.lathe((x, TOP + 0.6, z), [(0.36, 0), (0.36, 0.04), (0.23, 0.06)], STEEL, ZINC, 0.4, 12)
        b.tube([(x, TOP + 0.6, z), (x, TOP + 9, z), (x, TOP + 17.6, z)], [0.22, 0.16, 0.10], STEEL, ZINC, 0.2, 12)
        b.box((x - 0.10, TOP + 1.0, z + 0.17), (x + 0.10, TOP + 1.5, z + 0.235), GREY, PAINT, 0.2, bevel=0.01)
        put_box((x, TOP + 0.3, z), (0.55, 0.3, 0.55))
        put_box((x, TOP + 5, z), (0.2, 5, 0.2))
        b.ring((x, TOP + 17.4, z), (0, 1, 0), 0.75, 0.05, STEEL, ZINC, 0.2, 16, 6)
        for k in range(6):
            t = k * math.pi / 3 + 0.3
            d = np.array((math.cos(t), 0, math.sin(t)))
            c = np.array((x, TOP + 17.35, z)) + d * 0.95
            if k % 2 == 0:
                b.beam((x, TOP + 17.4, z), c - d * 0.2, 0.05, 0.05, STEEL, ZINC, 0.2, bevel=0)
            tilt = norm(d * 0.55 - np.array((0, 0.85, 0)))
            side = np.cross(tilt, (0, 1.0, 0))
            side = norm(side)
            up = np.cross(side, tilt)
            b.beveled(c, np.array([0.26, 0.20, 0.08]), np.stack([side, up, -tilt]), 0.02, DARK, PAINT, 0.2)
            f = c + tilt * 0.084
            b.poly([f - side * 0.22 - up * 0.16, f + side * 0.22 - up * 0.16, f + side * 0.22 + up * 0.16, f - side * 0.22 + up * 0.16], WHITE, LAMP, 0.9, tilt)
        lamps.append((x, TOP + 17.0, z, 170.0, 60.0))


def cone(b, x, z):
    b.box((x - 0.19, TOP, z - 0.19), (x + 0.19, TOP + 0.03, z + 0.19), (0.14, 0.14, 0.14), RUBBER)
    b.lathe((x, TOP + 0.03, z), [(0.14, 0), (0.105, 0.22)], ORANGE, GELCOAT, 0.2, 12)
    b.lathe((x, TOP + 0.25, z), [(0.105, 0), (0.075, 0.18)], WHITE, GELCOAT, 0.2, 12)
    b.lathe((x, TOP + 0.43, z), [(0.075, 0), (0.03, 0.27), (0, 0.28)], ORANGE, GELCOAT, 0.2, 12)
    put_box((x, TOP + 0.35, z), (0.1, 0.35, 0.1))


def water_barrier(b, x, z, tint, turn=0.0):
    m = Mesh()
    # Hollow plastic block: wide foot, narrow top.
    ring = [(-0.28, 0), (-0.28, 0.20), (-0.12, 0.45), (-0.10, 0.90), (0.10, 0.90), (0.12, 0.45), (0.28, 0.20), (0.28, 0)]
    for (a, h0), (c, h1) in zip(ring, ring[1:]):
        n = (h0 - h1, c - a, 0)
        m.poly([(a, h0, -0.95), (c, h1, -0.95), (c, h1, 0.95), (a, h0, 0.95)], tint, GELCOAT, 0.4, n)
    for s in (-1, 1):
        m.poly([(a, h, s * 0.95) for a, h in ring[:3] + ring[5:]], tint, GELCOAT, 0.4, (0, 0, s))
        m.poly([(a, h, s * 0.95) for a, h in ring[2:6]], tint, GELCOAT, 0.4, (0, 0, s))
    b.add(m, (x, TOP, z), turn)
    c, s = abs(math.cos(turn)), abs(math.sin(turn))
    put_box((x, TOP + 0.45, z), (0.26 * c + 0.95 * s, 0.45, 0.95 * c + 0.26 * s))


def sign_post(name, x, z, along, width, height=2.4):
    sign(yard, name, (x, TOP + height, z), along, width)
    n = np.cross(along, (0, 1.0, 0))
    b = yard.steel
    for k in (-0.3, 0.3):
        p = np.array((x, TOP, z), float) + np.array(along) * width * k - n * 0.03
        b.tube([p, p + (0, height + 0.25, 0)], 0.032, STEEL, ZINC, 0.4, 8)
        put_box(p + (0, 1.2, 0), (0.05, 1.2, 0.05))


def build_yard():
    b = yard.steel
    kerb([(-25, 6.2), (-25, 23.7)], 0.15)
    kerb([(-25, 26.7), (-25, 72.0)], 0.15)
    kerb([(-25, 75.2), (-25, 104.0), (LEFT + 0.6, 104.0)], 0.15)
    kerb([(14.2, 22.0), (14.2, 126.0), (19.0, 126.0)], 0.15)
    kerb([(3.6, 26), (3.6, 112)], 0.15, 0.5)
    # Plastic barriers between queue and exit, a few cones.
    for i, z in enumerate(np.arange(36, 111, 4.2)):
        water_barrier(b, 1.4, z, ORANGE if i % 2 else (0.93, 0.93, 0.90))
    for x, z in ((-19.3, 29), (-20.6, 98.0), (-17.4, 111.5), (0.4, 113.0), (0.6, 129.8)):
        cone(b, x, z)
    sign_post("exit", 4.0, 28.0, (-1, 0, 0), 1.3)
    sign_post("ship", -22.8, 27.6, (1, 0, 0), 1.5)
    sign_post("smoke", -26.3, 58.0, (1, 0, 0), 1.2)
    sign_post("engine", 2.6, 100.0, (1, 0, 0), 1.2)
    sign_post("speed", 6.4, 147.0, (-1, 0, 0), 0.7)
    sign_post("speed", -6.2, 147.6, (1, 0, 0), 0.7)
    sign_post("height", -17.2, 129.5, (1, 0, 0), 1.5)
    sign_post("price", -17.4, 126.0, (1, 0, 0), 1.3, 1.9)
    sign_post("muster", -26.4, 21.0, (0, 0, -1), 1.3)
    sign_post("hall", -26.2, 70.0, (0, 0, -1), 2.2, 2.6)
    seat = bench(1.8)
    for z in (33.0, 39.0, 45.0):
        b.add(seat, (-25.6, TOP, z), -math.pi / 2)
        put_box((-25.65, TOP + 0.3, z), (0.26, 0.3, 0.9))
    bin_(b, (-25.6, TOP, 36.0))
    # Planters along the hall.
    rng = np.random.default_rng(11)
    for z in (64.5, 79.0, 86.5, 101.5):
        x = -26.3
        b.box((x - 0.35, TOP, z - 0.9), (x + 0.35, TOP + 0.5, z + 0.9), (0.72, 0.71, 0.68), WALL, 0.5, bevel=0.03)
        b.box((x - 0.29, TOP + 0.4, z - 0.84), (x + 0.29, TOP + 0.505, z + 0.84), (0.30, 0.22, 0.16), WALL, 0.2, skip="y")
        put_box((x, TOP + 0.4, z), (0.35, 0.4, 0.9))
        for _ in range(26):
            # Long stiff leaves in tufts.
            p = np.array((x + rng.uniform(-0.2, 0.2), TOP + 0.5, z + rng.uniform(-0.7, 0.7)))
            t, h = rng.uniform(0, 2 * math.pi), rng.uniform(0.45, 0.85)
            d = np.array((math.cos(t), 0, math.sin(t)))
            w = np.array((-d[2], 0, d[0])) * 0.05
            q = p + d * 0.10 + (0, h * 0.7, 0)
            e = p + d * 0.32 + (0, h, 0)
            green = (0.24 + 0.1 * rng.random(), 0.46 + 0.1 * rng.random(), 0.18)
            for s in (1, -1):
                b.poly([p - w * 0.5, p + w * 0.5, q + w, q - w], green, CLOTH, 0.0, np.cross(w, (0, 1, 0)) * s)
                b.poly([q - w, q + w, e], green, CLOTH, 0.0, np.cross(w, (0, 1, 0)) * s)
    # Hose reels, a generator behind the masts, a container used as a store.
    b.box((20.2, TOP + 0.1, 107.0), (22.65, TOP + 2.7, 113.1), (0.14, 0.32, 0.50), PAINT, 0.7, step=1.6)
    for z in np.arange(107.15, 113, 0.28):
        for x, s in ((20.2, -1), (22.65, 1)):
            b.box((x, TOP + 0.25, z), (x + s * 0.035, TOP + 2.55, z + 0.14), (0.15, 0.34, 0.52), PAINT, 0.7, skip="yY")
    for x in (20.8, 22.0):
        for k in (-0.35, 0.3):
            b.tube([(x + k * 0.5, TOP + 0.25, 106.95), (x + k * 0.5, TOP + 2.55, 106.95)], 0.02, STEEL, ZINC, 0.6, 6)
    solid.box((20.2, TOP, 107.0), (22.65, TOP + 2.7, 113.1), WHITE)
    for k in range(5):
        b.ring((18.5, TOP + 0.10 + 0.19 * k, 111.0), (0, 1, 0), 0.40, 0.10, (0.13, 0.13, 0.13), RUBBER, 0, 18, 8)
    put_box((18.5, TOP + 0.5, 111.0), (0.45, 0.5, 0.45))


if __name__ == "__main__":
    # Only the helpers of the ship are used, not her lamps.
    lamps.clear()
    build_ground()
    build_quay()
    build_fence()
    build_booths()
    build_barriers()
    lights = build_gantry()
    build_link_span()
    build_berth()
    build_hall()
    build_masts()
    build_yard()
    zones = {"Yard": yard, "Buildings": buildings, "LinkSpan": link}
    prints = Mesh()
    for zone in zones.values():
        prints.add(zone.sign)
    rays = 12 if DRAFT else 48
    arm = barrier_arm()
    meshes = [ground, prints, *(m for z in zones.values() for m in (z.steel, z.glass))]
    bake(meshes, [ground, prints, *(z.steel for z in zones.values())], lamps, rays, reach=12.0, printed=prints)
    bake([arm, *lights.values()], [arm], [(-1.8, 4.0, 1.5, 7.0, 11.0)], rays)
    glb = Glb()
    glb.node("Ground", glb.mesh("Ground", [(ground, "port_ground")]))
    for name, zone in zones.items():
        glb.node(name, glb.mesh(name, [(zone.steel, "ship"), (zone.glass, "ferry_glass")]))
        print(f"{name}: {[m.triangles() for m in (zone.steel, zone.glass)]} triangles, {zone.steel.count} corners")
    glb.node("Signs", glb.mesh("Signs", [(prints, "ferry_sign")]))
    print(f"Ground: {ground.triangles()} triangles")
    boom = glb.mesh("Barrier", [(arm, "ship")])
    for i, lane in enumerate(ENTRY):
        glb.node(f"Barrier{i + 1}", boom, (lane + 1.95, TOP + 1.0, BARRIER))
    for name, m in lights.items():
        glb.node(name, glb.mesh(name, [(m, "ship")]))
    glb.node("Collision", glb.solid("TerminalCollision", solid))
    spots = [(x, TOP + 14.0, z) for x, z in MASTS[:4]] + [(-8.0, TOP + 5.0, 121.5), (0, TOP + 7.8, -12.6), (-39.0, TOP + 3.4, 80.0), (0.0, TOP + 9.0, 12.0)]
    for i, at in enumerate(spots):
        glb.node(f"Light_{i + 1}", at=at)
    glb.save(OUT / "terminal.glb")
    total = sum(m.triangles() for m in meshes) + 2 * arm.triangles() + sum(m.triangles() for m in lights.values())
    print(f"terminal.glb: {(OUT / 'terminal.glb').stat().st_size / 1e6:.2f} MB, {total} triangles, collision {solid.triangles()}")
