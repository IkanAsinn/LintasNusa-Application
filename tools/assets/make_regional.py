"""Models houses that are typical of one region, and its prayer room.

usage: python tools/assets/make_regional.py   (needs the bpy module and Pillow)
Writes godot/assets/buildings/regional.glb. Same frame, surface codes and pairs
of meshes as make_buildings.py; the prayer room has the plan of make_places.py,
so what people do in it stays in its place.

These are types, not copies of houses that exist: a house on high stilts from
Lampung (nuwo), a Sundanese one of plaited bamboo under a winged roof (julang
ngapak), and a Minangkabau one (rumah gadang) whose ridge rises to four horns
(gonjong). Which of them a map uses is written in its region.toml.
"""

import math

import bpy
import numpy as np

import make_places
from make_buildings import (
    ACCENT, BAMBOO, BROWN, CLAY, CONCRETE, DARK, METAL, OUT, PLASTER, SHEET, STONE, TEAK, TILES, WALL, WHITE, WOOD,
    House, Wall, antenna, bamboo_bench, bird_cage, bulb, gable_wall, laundry, norm, plant_pot, ridge, sky_seen,
    small_things, tile_ends, walls,
)

GOLD, SOOT, BRICK = (0.80, 0.58, 0.20), (0.16, 0.12, 0.10), (0.50, 0.17, 0.10)


def post(b, x, y, top, thick=0.11, tint=(0.52, 0.38, 0.28), foot=0.22):
    """Wooden post on a stone."""
    b.box((x - thick, y - thick, foot - 0.04), (x + thick, y + thick, top), WOOD, tint)
    b.box((x - thick - 0.1, y - thick - 0.1, -1.6), (x + thick + 0.1, y + thick + 0.1, foot), CONCRETE, (0.60, 0.58, 0.54))


def balusters(b, a, c, floor, tint=WHITE, kind=ACCENT, high=0.82):
    """Railing with two bars; the thin rods are drawn nearby only."""
    a, c = np.array((*a, 0.0)), np.array((*c, 0.0))
    length = np.linalg.norm(c - a)
    low, top = np.minimum(a, c) - (0.03, 0.03, 0), np.maximum(a, c) + (0.03, 0.03, 0)
    for z in (0.12, high - 0.04):
        b.box((*low[:2], floor + z), (*top[:2], floor + z + 0.07), WOOD, tint, kind)
    # A board between them, so that the railing is seen from afar.
    b.box((*(low[:2] + 0.02), floor + 0.19), (*(top[:2] - 0.02), floor + 0.42), WOOD, tint, kind)
    n = max(int(length / 0.15), 2)
    for i in range(1, n):
        p = a + (c - a) * i / n
        b.detail.box((p[0] - 0.018, p[1] - 0.018, floor + 0.42), (p[0] + 0.018, p[1] + 0.018, floor + high), WOOD, tint, kind)


def side_stairs(b, x0, x1, y0, y1, floor, tint=(0.62, 0.47, 0.36)):
    """Steps along the front, up from x0 to the landing at x1."""
    n = max(round(floor / 0.21), 2)
    for i in range(n):
        z = floor * (i + 1) / (n + 1)
        x = x0 + (x1 - x0) * i / n
        step = (x1 - x0) / n
        low, high = sorted((x, x + step * 1.12))
        b.box((low, y0, z - 0.05), (high, y1, z), WOOD, tint)
    for y in (y0, y1):
        for lift, thick, t in ((-0.10, 0.20, 0.03), (0.85, 0.07, 0.03)):
            q = [(x0, y - t, lift - 0.05), (x1, y - t, floor + lift - 0.05), (x1, y - t, floor + lift + thick), (x0, y - t, lift + thick)]
            r = [(x, y + 2 * t, z) for x, y, z in q]
            for f in (q, r[::-1], [q[3], q[2], r[2], r[3]]):
                b.polygon(f, WOOD, tint)
                b.polygon(f[::-1], WOOD, tint)
        for t in (0.06, 0.52):
            x, z = x0 + (x1 - x0) * t, floor * t
            b.box((x - 0.035, y - 0.035, z - 0.25), (x + 0.035, y + 0.035, z + 0.88), WOOD, tint)


def fringe(b, a, c, z, deep, count, tint=WHITE, kind=ACCENT):
    """Carved board under an eave: a row of points, seen from both sides."""
    a, c = np.array((*a, z), float), np.array((*c, z), float)
    for q in ([a - (0, 0, deep * 0.45), c - (0, 0, deep * 0.45), c, a],):
        b.polygon(q, WOOD, tint, kind)
        b.polygon(q[::-1], WOOD, tint, kind)
    for i in range(count):
        p, q = a + (c - a) * i / count, a + (c - a) * (i + 1) / count
        t = [(p + q) / 2 - (0, 0, deep), q - (0, 0, deep * 0.45), p - (0, 0, deep * 0.45)]
        b.detail.polygon(t, WOOD, tint, kind)
        b.detail.polygon(t[::-1], WOOD, tint, kind)


def hipped(b, x, y0, y1, low, x_top, high, layer=CLAY):
    """Hipped roof with a ridge from -x_top to x_top. Returns its two ends."""
    m = (y0 + y1) / 2
    o = [(-x, y0, low), (x, y0, low), (x, y1, low), (-x, y1, low)]
    left, right = (-x_top, m, high), (x_top, m, high)
    b.slab([o[0], o[1], right, left], layer, edge=WOOD)
    b.slab([o[1], o[2], right], layer, edge=WOOD)
    b.slab([o[2], o[3], left, right], layer, edge=WOOD)
    b.slab([o[3], o[0], left], layer, edge=WOOD)
    ridge(b, left, right, 0.14, layer)
    for corner, end in zip(o, (left, right, right, left)):
        ridge(b, corner, end, 0.10, layer)
    for i in range(4):
        tile_ends(b.detail, o[i], o[(i + 1) % 4], layer)
    return left, right


def house_lampung():
    """Nuwo: a wooden house on stilts a person can walk under, with a wide
    veranda, a hipped roof and a gable over the stairs."""
    b, rng = House(), np.random.default_rng(41)
    w, back, front, porch, floor, height = 4.9, -4.3, 1.5, 3.9, 1.95, 4.75
    plank = dict(layer=WOOD, tint=(0.80, 0.62, 0.48), kind=0, depth=0.08)
    pale = (0.88, 0.84, 0.74)
    for x in (-w + 0.15, -w / 3, w / 3, w - 0.15):
        for y in (back + 0.15, (back + front) / 2, front - 0.1, porch - 0.15):
            post(b, x, y, floor - 0.12, 0.13)
    # Beams, and the floor on them.
    for y in (back + 0.15, (back + front) / 2, front - 0.1, porch - 0.15):
        b.box((-w - 0.2, y - 0.08, floor - 0.34), (w + 0.2, y + 0.08, floor - 0.14), WOOD, (0.55, 0.40, 0.30))
    b.box((-w - 0.06, back - 0.06, floor - 0.14), (w + 0.06, porch, floor), WOOD, (0.68, 0.52, 0.40))
    f, r, k, l = walls(b, w, back, front, floor, height, **plank)
    f.door(w, floor, 1.5, 2.15, 2, (0.62, 0.42, 0.28), pale)
    for a in (w - 2.75, w + 2.75):
        f.window(a, floor + 0.55, 1.3, 1.5, 2, "slats", False, frame=pale)
    for wall in (r, l):
        for a in (1.6, 4.2):
            wall.window(a, floor + 0.65, 1.05, 1.35, 2, "slats", False, frame=pale)
    for a in (2.3, 7.3):
        k.window(a, floor + 0.8, 1.0, 1.1, 2, "none", False, frame=pale)
    for wall in (f, r, k, l):
        wall.close()
        for a in (0.0, wall.length - 0.13):
            wall.block(a, a + 0.13, floor, height, 0, 0.035, WOOD, WHITE, ACCENT)
        # A carved band below the windows and one under the roof.
        wall.block(0.13, wall.length - 0.13, floor + 0.02, floor + 0.20, 0, 0.03, WOOD, WHITE, ACCENT)
        wall.block(0.13, wall.length - 0.13, height - 0.30, height - 0.12, 0, 0.03, WOOD, WHITE, ACCENT)
        n = int(wall.length / 0.45)
        for i in range(1, n):
            a = wall.length * i / n
            if not any(h[0] - 0.1 < a < h[1] + 0.1 for h in wall.holes):
                wall.block(a - 0.02, a + 0.02, floor + 0.2, height - 0.3, 0, 0.02, WOOD, (0.64, 0.49, 0.38), 0, b.detail)
    # Veranda with a stair along the front, up to its middle.
    for x in (-w + 0.12, -1.0, 1.0, w - 0.12):
        b.box((x - 0.08, porch - 0.21, floor), (x + 0.08, porch - 0.05, 4.35), WOOD, (0.64, 0.47, 0.35))
        for s in (-1, 1):
            q = [(x + s * 0.08, porch - 0.13, 3.72), (x + s * 0.08, porch - 0.13, 3.90), (x + s * 0.55, porch - 0.13, 4.28), (x + s * 0.36, porch - 0.13, 4.28)]
            b.detail.polygon(q, WOOD, WHITE, ACCENT)
            b.detail.polygon(q[::-1], WOOD, WHITE, ACCENT)
    b.box((-w, porch - 0.21, 4.26), (w, porch - 0.05, 4.42), WOOD, (0.64, 0.47, 0.35))
    y = porch - 0.13
    for a, c in (((-w + 0.1, y), (-1.0, y)), ((1.0, y), (w - 0.1, y)), ((-w + 0.1, front), (-w + 0.1, y)), ((w - 0.1, front), (w - 0.1, y))):
        balusters(b, a, c, floor)
    b.box((-1.05, porch, floor - 0.12), (1.05, porch + 1.15, floor), WOOD, (0.68, 0.52, 0.40))
    for x in (-0.98, 0.98):
        post(b, x, porch + 1.05, 4.05 if x else floor, 0.07)
    balusters(b, (-0.98, porch + 1.08), (0.98, porch + 1.08), floor)
    side_stairs(b, 4.0, 1.05, porch + 0.10, porch + 1.05, floor)
    # The main roof, and the gable over the landing.
    left, right = hipped(b, w + 0.75, back - 0.75, porch + 0.45, 4.28, 2.2, 7.35)
    slope = 1.0
    peak, eave, half = 5.55, 4.10, 1.45
    for s in (-1, 1):
        q = [(s * half, porch + 1.55, eave), (s * half, porch - 0.4, eave + 0.02), (0, porch - 1.55, peak), (0, porch + 1.55, peak)]
        b.slab(q[::-1] if s > 0 else q, CLAY, 0.06, edge=WOOD)
    ridge(b, (0, porch - 1.5, peak), (0, porch + 1.55, peak), 0.10)
    b.polygon([(half - 0.2, porch + 1.40, eave + 0.06), (-half + 0.2, porch + 1.40, eave + 0.06), (0, porch + 1.40, peak - 0.14)], WOOD, WHITE, ACCENT)
    for s in (-1, 1):
        # Boards that cross above the gable.
        p, q = np.array((s * half, porch + 1.60, eave - 0.14)), np.array((-s * 0.30, porch + 1.60 + 0.02 * s, peak + 0.42))
        n = np.cross(norm(q - p), (0, 1, 0)) * 0.085
        f0 = [p - n, q - n * 0.5, q + n * 0.5, p + n]
        b.polygon(f0, WOOD, WHITE, ACCENT)
        b.polygon(f0[::-1], WOOD, WHITE, ACCENT)
        # Turned-up ends of the ridge.
        e = np.array(right if s > 0 else left)
        b.tube([e + (0, 0, 0.02), e + (s * 0.35, 0, 0.18), e + (s * 0.50, 0, 0.60)], [0.13, 0.10, 0.02], 6, WOOD, WHITE, ACCENT)
    x, y0, y1 = w + 0.77, back - 0.77, porch + 0.47
    for a, c, n in (((x, y1), (-x, y1), 34), ((-x, y0), (x, y0), 34), ((x, y0), (x, y1), 28), ((-x, y1), (-x, y0), 28)):
        fringe(b, a, c, 4.26, 0.30, n)
    # Life under the floor: a bench, firewood, a motorbike's worth of space.
    d = b.detail
    bamboo_bench(d, -2.2, 0.6, 0.0, 2.0, 0.8)
    for row in range(5):
        for i in range(12 - row):
            px = 1.2 + i * 0.14 + row * 0.07
            d.tube([(px, -3.4, 0.08 + row * 0.12), (px, -2.6, 0.08 + row * 0.12)], [0.065, 0.06], 5, WOOD, (0.7, 0.55, 0.42))
    for x in (-3.9, -3.0, -1.9):
        plant_pot(d, x, porch + 0.45, 0.0, rng.uniform(1.0, 1.5), rng, rng.uniform() < 0.5)
    for x in (-w + 0.6, w - 0.7):
        plant_pot(d, x, porch - 0.45, floor, 1.0, rng)
    laundry(d, (-w - 1.3, back + 0.2), (-w - 1.2, 1.0), 1.85, rng)
    antenna(d, -1.3, (y0 + y1) / 2 - 0.5, 7.0)
    bulb(d, 0, 2.8, 4.0, 0.5)
    return b


def house_sunda():
    """Imah: plaited bamboo on low stones; both sides of the roof bend outward
    like wings, with crossed horns on the ridge."""
    b, rng = House(), np.random.default_rng(52)
    w, back, front, porch, floor, height = 4.2, -3.7, 1.6, 3.5, 0.55, 3.2
    for x in (-w + 0.12, -w / 3, w / 3, w - 0.12):
        for y in (back + 0.12, -1.0, front - 0.1, porch - 0.14):
            post(b, x, y, floor - 0.1, 0.09)
    b.box((-w - 0.05, back - 0.05, floor - 0.13), (w + 0.05, porch, floor), WOOD, (0.66, 0.52, 0.38))
    plait = dict(layer=BAMBOO, tint=(0.97, 0.90, 0.76), kind=0, depth=0.06)
    dark = (0.50, 0.35, 0.24)
    f, r, k, l = walls(b, w, back, front, floor, height, **plait)
    f.door(w + 0.9, floor, 1.1, 2.0, 2, (0.62, 0.45, 0.30), dark)
    f.window(w - 1.9, floor + 0.7, 1.9, 1.15, 3, "up", False, frame=dark)
    f.window(w + 3.0, floor + 0.7, 1.1, 1.15, 2, "up", False, frame=dark)
    for wall in (r, l):
        for a in (1.4, 3.9):
            wall.window(a, floor + 0.8, 1.0, 1.0, 2, "up", False, frame=dark)
    k.window(2.4, floor + 0.9, 0.9, 0.8, 2, "none", False, frame=dark)
    k.door(6.4, floor, 0.8, 1.9, 1, (0.55, 0.40, 0.28), dark)
    for wall in (f, r, k, l):
        # The lower part is boards; frames hold the mats.
        wall.close(0.62, (0.62, 0.47, 0.34), WOOD)
        n = max(round(wall.length / 1.4), 2)
        for i in range(n + 1):
            a = min(wall.length * i / n, wall.length - 0.09)
            if not any(h[0] - 0.05 < a + 0.045 < h[1] + 0.05 for h in wall.holes):
                wall.block(a, a + 0.09, floor, height, 0, 0.035, WOOD, dark)
        for z in (floor + 0.60, height - 0.12):
            cut = [h for h in sorted(wall.holes) if h[2] < z + 0.09 and h[3] > z]
            a = 0.0
            for a0, a1, *_ in cut:
                wall.block(a, a0, z, z + 0.09, 0, 0.045, WOOD, dark)
                a = a1
            wall.block(a, wall.length, z, z + 0.09, 0, 0.045, WOOD, dark)
    for x in (-w + 0.12, -0.75, 1.9, w - 0.12):
        b.box((x - 0.06, porch - 0.18, floor), (x + 0.06, porch - 0.06, 2.75), WOOD, dark)
    b.box((-w, porch - 0.19, 2.68), (w, porch - 0.05, 2.80), WOOD, dark)
    for a, c in (((-w + 0.1, porch - 0.12), (-0.75, porch - 0.12)), ((1.9, porch - 0.12), (w - 0.1, porch - 0.12))):
        balusters(b, a, c, floor, (0.66, 0.50, 0.34), 0, 0.62)
    b.box((0.0, porch, -0.6), (1.2, porch + 0.36, floor * 0.5), CONCRETE, STONE)
    # Steep in the middle, then flatter over the porch and the kitchen.
    m, x = -0.9, w + 0.6
    top, knee, out_front, out_back = 5.65, 3.55, porch + 0.65, back - 1.0
    k0, k1 = m - 2.05, m + 2.05
    for y_knee, y_out, low in ((k1, out_front, 2.62), (k0, out_back, 2.72)):
        s = 1 if y_out > 0 else -1
        for (ya, za, xa), (yb, zb, xb) in (((y_knee, knee, x), (m, top, x)), ((y_out, low, x + 0.35), (y_knee, knee, x))):
            q = [(xa, ya, za), (xb, yb, zb), (-xb, yb, zb), (-xa, ya, za)]
            b.slab(q[::-1] if s > 0 else q, TILES, edge=WOOD)
        tile_ends(b.detail, (s * (x + 0.35), y_out, low), (-s * (x + 0.35), y_out, low), TILES)
    ridge(b, (-x, m, top), (x, m, top), 0.13, TILES)
    roof = lambda y: (top - (top - knee) * abs(y - m) / 2.05 if abs(y - m) < 2.05 else
                      knee - (knee - 2.62) * (y - k1) / (out_front - k1) if y > m else knee - (knee - 2.72) * (k0 - y) / (k0 - out_back)) - 0.10
    for s in (-1, 1):
        line = [(back, height - 0.02), (front, height - 0.02), (front, roof(front)), (k1, roof(k1)), (m, roof(m)), (k0, roof(k0)), (back, roof(back))]
        gable_wall(b, s, w, line, BAMBOO, (0.93, 0.84, 0.68), 0)
        # Capit hurang: crossed boards at each end of the ridge.
        for t in (-1, 1):
            p, q = np.array((s * (x + 0.04), m - t * 1.0, top - 1.03)), np.array((s * (x + 0.04 + 0.01 * t), m + t * 0.48, top + 0.52))
            n = np.cross(norm(q - p), (1, 0, 0)) * 0.08
            f0 = [p - n, q - n * 0.4, q + n * 0.4, p + n]
            b.polygon(f0, WOOD, dark)
            b.polygon(f0[::-1], WOOD, dark)
        b.tube([(s * w, m, top - 1.2), (s * (w + 0.55), m, top - 1.2)], [0.05, 0.05], 6, WOOD, dark)
    d = b.detail
    bamboo_bench(d, -2.6, 2.6, floor, 1.9, 0.75)
    bird_cage(d, 2.9, porch - 0.6, 1.8)
    bulb(d, 0.6, 2.6, 2.35, 0.4)
    for x in (-3.8, -3.0, -2.1, 2.4, 3.5):
        plant_pot(d, x, porch + 0.35, 0.0, rng.uniform(0.9, 1.5), rng, rng.uniform() < 0.5)
    laundry(d, (w + 1.4, back + 0.2), (w + 1.5, 1.2), 1.8, rng)
    # Rice mortar, a basket for the hens and firewood.
    d.box((-w - 1.5, -1.6, 0.0), (-w - 1.1, 0.1, 0.42), WOOD, (0.52, 0.38, 0.28))
    d.tube([(-w - 1.3, 1.3, h) for h in (0.0, 0.25, 0.50, 0.60)], [0.42, 0.40, 0.24, 0.10], 12, BAMBOO)
    for row in range(4):
        for i in range(9 - row):
            y = back + 0.4 + i * 0.13 + row * 0.065
            d.tube([(w + 0.15, y, 0.07 + row * 0.115), (w + 0.75, y, 0.07 + row * 0.115)], [0.06, 0.055], 5, WOOD, (0.7, 0.55, 0.42))
    return b


def horned_roof(b, half, deep, middle, eave, sag, tip, steps=14, tint=(0.44, 0.42, 0.40), rise=0.55):
    """Roof whose ridge hangs in the middle and runs up to a point at both ends.
    `sag` is the height of the ridge in the middle, `tip` that of the points."""
    xs = [half * math.sin(math.pi / 2 * t) for t in np.linspace(-1, 1, steps + 1)]

    def line(x):
        """Points from the ridge down to the front eave: distance and height."""
        s = abs(x) / half
        z = sag + (tip - sag) * s**3.0
        # Past the walls the roof narrows into the horn and leaves the eave.
        body = 1 - max(s - 0.86, 0) / 0.14
        width = deep * (0.025 + 0.975 * body**0.75)
        low = eave + rise * s**2.5 + (tip - eave - rise - 0.12) * (1 - body**0.55)
        # Steep at the ridge and flatter below, as thatch hangs.
        return [(width * t, low + (z - low) * (1 - t) ** 1.55) for t in (0.0, 0.14, 0.38, 0.68, 1.0)]

    rows = [(x, line(x)) for x in xs]
    for (x0, p), (x1, q) in zip(rows, rows[1:]):
        for s in (1, -1):
            for i in range(4):
                quad = [(x0, middle + s * p[i + 1][0], p[i + 1][1]), (x0, middle + s * p[i][0], p[i][1]), (x1, middle + s * q[i][0], q[i][1]), (x1, middle + s * q[i + 1][0], q[i + 1][1])]
                quad = quad[::-1] if s < 0 else quad
                for t in ([quad[0], quad[1], quad[2]], [quad[0], quad[2], quad[3]]):
                    if np.linalg.norm(np.cross(np.subtract(t[1], t[0]), np.subtract(t[2], t[0]))) < 1e-5:
                        continue
                    b.polygon(t, METAL, tint, SHEET, along=(1, 0, 0))
                    b.polygon([(x, y, z - 0.05) for x, y, z in t[::-1]], WOOD, (0.42, 0.32, 0.25))
            # The board along the eave.
            e = [(x0, middle + s * p[4][0], p[4][1]), (x1, middle + s * q[4][0], q[4][1])]
            f = [(x, y + 0.02 * s, z - 0.16) for x, y, z in e]
            g = [f[0], f[1], (e[1][0], e[1][1] + 0.02 * s, e[1][2] + 0.02), (e[0][0], e[0][1] + 0.02 * s, e[0][2] + 0.02)]
            b.polygon(g if s < 0 else g[::-1], WOOD, WHITE, ACCENT)
            b.polygon(g[::-1] if s < 0 else g, WOOD, WHITE, ACCENT)
    for (x0, p), (x1, q) in zip(rows, rows[1:]):
        b.tube([(x0, middle, p[0][1] + 0.02), (x1, middle, q[0][1] + 0.02)], [0.07, 0.07], 5, METAL, tint, SHEET)
    for s in (-1, 1):
        # Rings of tin on the point.
        b.tube([(s * (half - 0.06), middle, tip - 0.25), (s * (half + 0.04), middle, tip + 0.15), (s * (half + 0.10), middle, tip + 0.5), (s * (half + 0.14), middle, tip + 0.95)],
               [0.10, 0.075, 0.05, 0.008], 6, PLASTER, (0.70, 0.70, 0.68), SHEET)
    return line


def horned_gable(b, x, middle, line_at, low, half, tint, kind=0, layer=WOOD, sides=(-1, 1)):
    """Wall under the end of a horned roof, up to its underside."""
    profile = line_at(x)
    top = [(d, z - 0.08) for d, z in profile if d <= half]
    d0, z0 = top[-1]
    more = [(d, z) for d, z in profile if d > half]
    if more:
        t = (half - d0) / (more[0][0] - d0)
        top.append((half, z0 + (more[0][1] - 0.08 - z0) * t))
    for s in sides:
        for (d, z), (e, y) in zip(top, top[1:]):
            for f in (-1, 1):
                q = [(s * x, middle + f * d, low), (s * x, middle + f * e, low), (s * x, middle + f * e, max(y, low + 0.01)), (s * x, middle + f * d, max(z, low + 0.01))]
                b.polygon(q if s * f > 0 else q[::-1], layer, tint, kind)


def fill_eaves(b, half, middle, away, low_at, line_at, tint, steps=8, layer=WOOD):
    """Long walls from `low_at` up to the underside of a horned roof, which
    leaves the eave towards its ends."""
    def under(x):
        d, z = zip(*line_at(x))
        return np.interp(away, d, z) - 0.06

    xs = np.linspace(-half, half, steps + 1)
    for x0, x1 in zip(xs, xs[1:]):
        for s in (-1, 1):
            y = middle + s * away
            q = [(x1, y, low_at(x1)), (x0, y, low_at(x0)), (x0, y, max(under(x0), low_at(x0) + 0.01)), (x1, y, max(under(x1), low_at(x1) + 0.01))]
            b.polygon(q if s > 0 else q[::-1], layer, tint)


def carving(b, wall, a0, a1, z0, z1, step=0.34):
    """Panels of carved wood in red, black and gold; the pattern is small and
    only drawn nearby."""
    wall.block(a0, a1, z0, z1, 0, 0.03, WOOD, BRICK)
    n = max(int((a1 - a0) / step), 1)
    d = b.detail
    for i in range(n):
        x0, x1 = a0 + (a1 - a0) * i / n, a0 + (a1 - a0) * (i + 1) / n
        m, h = (x0 + x1) / 2, (z0 + z1) / 2
        rows = max(round((z1 - z0) / step), 1)
        for k in range(rows):
            y0, y1 = z0 + (z1 - z0) * k / rows, z0 + (z1 - z0) * (k + 1) / rows
            h = (y0 + y1) / 2
            for grow, out, tint in ((0.46, 0.036, SOOT if (i + k) % 2 else GOLD), (0.27, 0.042, GOLD if (i + k) % 2 else (0.20, 0.33, 0.22)), (0.11, 0.048, WHITE)):
                u, v = (x1 - x0) * grow, (y1 - y0) * grow
                d.polygon([wall.at(m - u, h, out), wall.at(m, h - v, out), wall.at(m + u, h, out), wall.at(m, h + v, out)], WOOD, tint)


def house_minang():
    """Rumah gadang with four gonjong: long, on posts, wider at the top, with a
    porch in the middle that has a small horned roof of its own."""
    b, rng = House(), np.random.default_rng(63)
    w, back, front, floor, height = 6.6, -3.5, 2.7, 1.55, 4.35
    boards = dict(layer=WOOD, tint=(0.62, 0.36, 0.24), kind=0, depth=0.08)
    for x in np.linspace(-w + 0.2, w - 0.2, 6):
        for y in (back + 0.2, (back + front) / 2, front - 0.2):
            post(b, x, y, floor - 0.12, 0.13)
    b.box((-w - 0.08, back - 0.08, floor - 0.16), (w + 0.08, front + 0.08, floor), WOOD, (0.55, 0.40, 0.30))
    # Upright slats close the room under the floor.
    for i in range(int(2 * w / 0.30)):
        x = -w + 0.2 + i * 0.30
        b.detail.box((x, front - 0.06, 0.05), (x + 0.12, front - 0.02, floor - 0.16), WOOD, (0.50, 0.36, 0.27))
    b.box((-w + 0.1, front - 0.12, 0.35), (w - 0.1, front - 0.055, floor - 0.2), WOOD, (0.34, 0.25, 0.19))
    f, r, k, l = walls(b, w, back, front, floor, height, **boards)
    frame = (0.30, 0.20, 0.14)
    f.door(w, floor, 1.2, 2.05, 2, (0.55, 0.32, 0.20), frame)
    spots = (1.35, 3.55, 9.65, 11.85)
    for a in spots:
        f.window(a, floor + 0.80, 1.0, 1.25, 2, "slats", False, frame=frame)
    for wall in (r, l):
        for a in (1.8, 4.4):
            wall.window(a, floor + 0.85, 0.9, 1.15, 2, "slats", False, frame=frame)
    for a in (2.2, 6.6, 11.0):
        k.window(a, floor + 0.95, 0.9, 0.9, 2, "none", False, frame=frame)
    for wall in (f, r, k, l):
        wall.close()
        for a in (0.0, wall.length - 0.16):
            wall.block(a, a + 0.16, floor, height, 0, 0.05, WOOD, frame)
        if wall is not k:
            carving(b, wall, 0.16, wall.length - 0.16, height - 0.52, height - 0.14, 0.38)
    for a0, a1 in ((0.16, w - 1.35), (w + 1.35, 2 * w - 0.16)):
        carving(b, f, a0, a1, floor + 0.06, floor + 0.62, 0.36)
    for a in (2.45, 10.75, w - 1.15, w + 1.15):
        f.block(a - 0.07, a + 0.07, floor + 0.62, height - 0.5, 0, 0.045, WOOD, GOLD)
    # The back is plaited bamboo between posts, as it always was.
    k.quad(0.16, 1.7, floor + 0.05, height - 0.1, 0.02, BAMBOO, (0.86, 0.72, 0.54))
    k.quad(2.7, 6.1, floor + 0.05, height - 0.1, 0.02, BAMBOO, (0.86, 0.72, 0.54))
    k.quad(7.1, 10.5, floor + 0.05, height - 0.1, 0.02, BAMBOO, (0.86, 0.72, 0.54))
    k.quad(11.5, 13.04, floor + 0.05, height - 0.1, 0.02, BAMBOO, (0.86, 0.72, 0.54))
    # Two roofs, one coming out of the other: four horns.
    m = (back + front) / 2
    outer = horned_roof(b, 7.7, 4.15, m, 4.24, 5.6, 8.3, 16)
    inner = horned_roof(b, 5.3, 3.35, m, 5.02, 6.75, 9.9, 16, rise=0.35)
    horned_gable(b, w - 0.05, m, outer, height - 0.05, 3.1, (0.62, 0.36, 0.24))
    horned_gable(b, 4.5, m, inner, 5.4, 1.7, BRICK)
    fill_eaves(b, w - 0.05, m, 3.09, lambda x: height - 0.05, outer, (0.62, 0.36, 0.24))
    fill_eaves(b, 4.5, m, 1.7, lambda x: np.interp(1.7, *zip(*outer(x))) - 0.1, inner, BRICK)
    for s in (-1, 1):
        q = [(s * w, back, height - 0.02), (s * w, front, height - 0.02), (s * 4.0, front, height - 0.02), (s * 4.0, back, height - 0.02)]
        b.polygon(q if s < 0 else q[::-1], WOOD, (0.45, 0.33, 0.25))
    # Porch with steps of stone.
    p1 = front + 1.55
    b.box((-1.35, front, -1.4), (1.35, p1, floor), CONCRETE, (0.66, 0.63, 0.58))
    for i in range(6):
        b.box((-0.95, p1 + i * 0.27, -1.0), (0.95, p1 + 0.27 + i * 0.27, floor - (i + 1) * floor / 7), CONCRETE, (0.72, 0.69, 0.63))
    for x in (-1.22, 1.22):
        b.box((x - 0.09, p1 - 0.24, floor), (x + 0.09, p1 - 0.06, 3.65), WOOD, frame)
        balusters(b, (x, front), (x, p1 - 0.15), floor, BRICK, 0)
    porch = horned_roof(b, 1.95, 1.35, front + 0.75, 3.62, 4.35, 5.55, 10, rise=0.18)
    horned_gable(b, 1.35, front + 0.75, porch, 3.66, 0.8, BRICK)
    b.box((-1.3, p1 - 0.22, 3.50), (1.3, p1 - 0.08, 3.66), WOOD, BRICK)
    d = b.detail
    for x in (-5.6, -4.2, -2.6, 2.6, 4.2, 5.6):
        plant_pot(d, x, front + 0.55, 0.0, rng.uniform(1.0, 1.6), rng, rng.uniform() < 0.5)
    laundry(d, (-w - 1.6, back + 0.2), (-w - 1.5, 0.6), 1.85, rng)
    bulb(d, 0, front + 0.75, 3.2, 0.4)
    for row in range(4):
        for i in range(11 - row):
            px = 1.0 + i * 0.14 + row * 0.07
            d.tube([(px, -2.9, 0.08 + row * 0.12), (px, -2.1, 0.08 + row * 0.12)], [0.065, 0.06], 5, WOOD, (0.7, 0.55, 0.42))
    return b


def surau():
    """The prayer room of make_places.py under the roof of West Sumatra: a
    hipped skirt and a horned roof above it."""
    keep = make_places.tiered_roof

    def roof(b, half, y0, y1, low):
        cy, hy = (y0 + y1) / 2, (y1 - y0) / 2
        o = [(-half, y0, low), (half, y0, low), (half, y1, low), (-half, y1, low)]
        x, y = half - 1.7, hy - 1.7
        i = [(-x, cy - y, low + 1.1), (x, cy - y, low + 1.1), (x, cy + y, low + 1.1), (-x, cy + y, low + 1.1)]
        for k in range(4):
            j = (k + 1) % 4
            b.slab([o[k], o[j], i[j], i[k]], METAL, 0.06, (0.36, 0.38, 0.38), SHEET, edge=WOOD)
            ridge(b, o[k], i[k], 0.07, METAL)
        x, y = x - 0.1, y - 0.1
        for q in (((-x, cy - y, low + 0.9), (x, cy - y + 0.1, low + 1.75)), ((-x, cy + y - 0.1, low + 0.9), (x, cy + y, low + 1.75)),
                  ((-x, cy - y, low + 0.9), (-x + 0.1, cy + y, low + 1.75)), ((x - 0.1, cy - y, low + 0.9), (x, cy + y, low + 1.75))):
            b.box(*q, WOOD, BRICK)
        line = horned_roof(b, half - 0.55, hy - 0.95, cy, low + 1.55, low + 2.95, low + 5.1, 14, (0.36, 0.38, 0.38), 0.25)
        horned_gable(b, x, cy, line, low + 1.7, 1.3, BRICK)
        z = low + 2.95
        b.tube([(0, cy, z - 0.1), (0, cy, z + 0.5), (0, cy, z + 0.62), (0, cy, z + 0.85), (0, cy, z + 1.1), (0, cy, z + 1.55)], [0.10, 0.06, 0.20, 0.24, 0.10, 0.01], 10, METAL, (0.80, 0.72, 0.42), SHEET)

    make_places.tiered_roof = roof
    b = make_places.prayer_room()
    make_places.tiered_roof = keep
    return b


MODELS = {"HouseLampung": house_lampung, "HouseSunda": house_sunda, "HouseMinang": house_minang, "Surau": surau}

if __name__ == "__main__":
    bpy.ops.wm.read_factory_settings(use_empty=True)
    materials = [bpy.data.materials.new(name) for name in ("building", "sign")]
    for name, model in MODELS.items():
        built = model()
        sky_seen([m for m in (built, getattr(built, "detail", None)) if m])
        for suffix, part in (("", built), ("_detail", getattr(built, "detail", None))):
            if part and part.faces:
                o = part.make(name + suffix, *(materials if name == "Surau" else materials[:1]))
                low, high = np.min(part.points, 0), np.max(part.points, 0)
                print(f"{name + suffix}: {sum(len(p.vertices) - 2 for p in o.data.polygons)} triangles, {low.round(1)} to {high.round(1)}")
    bpy.ops.export_scene.gltf(
        filepath=str(OUT / "regional.glb"), export_yup=True, export_normals=True,
        export_vertex_color="ACTIVE", export_materials="EXPORT", export_animations=False,
    )
