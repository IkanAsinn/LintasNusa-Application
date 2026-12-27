"""Models the landmarks of the big cities, as they are seen from the road.

usage: python tools/assets/make_landmarks.py [name ...] [--quick]   (needs the bpy module)
Writes godot/assets/landmarks/NAME.glb for each. x is right, y is the front, z
up; the paving around a building is at 0. For the bridges y runs along the road
and 0 is the pavement.

Where they stand and their outlines come from OpenStreetMap, the sizes from
published figures; docs/DECISIONS.md D104 has the sources, and says what is a
guess. No model or photo of anyone else was used.

Each has four meshes, see make_siger.py: Name, Name_mid and Name_far are drawn
near, from some hundred metres and from kilometres away; Name_solid stops people
and cars. The functions take the detail: 2 near, 1 middle, 0 far.
"""

import math
import sys

import bpy
import numpy as np

import make_siger
from make_buildings import CONCRETE, GLASS, LAMP, OUT, PLASTER, SHEET, TILE, Model, norm, sky_seen
from make_siger import finish, polygon

WHITE, CREAM, STONE = (0.93, 0.92, 0.89), (0.88, 0.84, 0.74), (0.62, 0.60, 0.56)
PAVED, GREY, DARK = (0.68, 0.66, 0.61), (0.72, 0.72, 0.70), (0.16, 0.16, 0.17)
GLASSY = (0.10, 0.12, 0.13)
# A pond; the shader has a mirror for it. The others are in make_buildings.py.
WATER = 0.25


# Shapes. Faces are turned outward by a point that lies inside.


def face(b, q, inside, tint, kind=0, layer=PLASTER):
    q = [np.array(p, float) for p in q]
    q = [p for i, p in enumerate(q) if np.linalg.norm(p - q[i - 1]) > 1e-4]
    if len(q) < 3:
        return
    n = sum(np.cross(q[i] - q[0], q[i + 1] - q[0]) for i in range(1, len(q) - 1))
    polygon(b, q if n @ (np.mean(q, 0) - inside) > 0 else q[::-1], layer, tint, kind)


def square(half, deep=None):
    deep = half if deep is None else deep
    return [(half, deep), (-half, deep), (-half, -deep), (half, -deep)]


def circle(r, sides, turn=0.0):
    return [(r * math.cos(2 * math.pi * (i + turn) / sides), r * math.sin(2 * math.pi * (i + turn) / sides)) for i in range(sides)]


def cross(half, steps, depth):
    """A square whose sides step out towards their middle, as temples stand."""
    out = []
    for k in range(4):
        c, s = math.cos(k * math.pi / 2), math.sin(k * math.pi / 2)
        side = []
        for i in range(steps):
            a, d = half * (1 - (i + 1) * 0.24), depth * i
            side.append((half + d, -half * (1 - i * 0.24)))
            if i < steps - 1:
                side.append((half + d, -a))
        side += [(x, -y) for x, y in side[::-1]]
        out += [(x * c - y * s, x * s + y * c) for x, y in side]
    clean = [p for i, p in enumerate(out) if math.dist(p, out[i - 1]) > 1e-6]
    return clean


def stack(b, at, plan, levels, tint, cap=True, kind=0, layer=PLASTER, foot=False):
    """A plan carried up through levels of (scale, z), or of (scale, z, tint)
    for the piece below it. Scale 0 is a tip."""
    x, y = at
    ring = lambda s, z: [np.array((x + p[0] * s, y + p[1] * s, z)) for p in plan]
    for low, high in zip(levels, levels[1:]):
        a, c = ring(*low[:2]), ring(*high[:2])
        shade = high[2] if len(high) > 2 else tint
        if low[1] == high[1]:
            # A step: seen from above where it goes in, from below where it goes out.
            inside = np.array((x, y, low[1] + (-1 if high[0] < low[0] else 1)))
        for i in range(len(plan)):
            j = (i + 1) % len(plan)
            q = [a[i], a[j], c[j], c[i]]
            if low[1] != high[1]:
                e = a[j] - a[i] if low[0] > 1e-9 else c[j] - c[i]
                # Plans run counterclockwise.
                inside = np.mean(q, 0) - norm((e[1], -e[0], 0))
            face(b, q, inside, shade, kind, layer)
    if cap and levels[-1][0] > 1e-3:
        top(b, ring(*levels[-1][:2]), (x, y), tint, layer)


def top(b, ring, middle, tint, layer=PLASTER, kind=0):
    m = np.array((*middle, ring[0][2]))
    for i, p in enumerate(ring):
        face(b, [p, ring[(i + 1) % len(ring)], m], m - (0, 0, 1), tint, kind, layer)


def dome(b, at, z, r, height, tint, d, onion=0.0, rows=None, ribs=None):
    """Half an egg, or an onion that is wider above its foot."""
    sides, rows = ((36, 12), (18, 7), (10, 4))[2 - d] if rows is None else rows
    levels = []
    for i in range(rows + 1):
        t = i / rows
        w = math.cos(t * math.pi / 2) ** (0.85 if not onion else 1.0) + onion * math.sin(math.pi * min(t * 1.5, 1)) * (1 - t)
        if onion:
            w *= 1 - 0.25 * t * t
        levels.append((max(w, 0) if i < rows else 0, z + height * (math.sin(t * math.pi / 2) if not onion else t)))
    shades = [(s, h, tint if ribs is None or i % 2 else ribs) for i, (s, h) in enumerate(levels)]
    stack(b, at, circle(r, sides), shades, tint)


def spike(b, at, z, height, r, tint, d):
    """The rod with balls on top of a dome."""
    n = (8, 5, 3)[2 - d]
    if d == 0:
        b.tube([(*at, z - 0.2), (*at, z + height)], [r * 0.6, 0.02], n, PLASTER, tint)
        return
    path = [(0.35, 0), (0.35, 0.18), (1.0, 0.27), (0.35, 0.36), (0.35, 0.46), (0.75, 0.54), (0.3, 0.62), (0.25, 0.7), (0.02, 1.0)]
    b.tube([(*at, z + height * h) for _, h in path], [r * w for w, _ in path], n, PLASTER, tint)


def wall_marks(b, a, c, z0, z1, count, width, d, tint=GLASSY, kind=GLASS, arch=0.0, out=0.06, frame=None):
    """Windows in a row on a wall from a to c, seen from outside with a on the
    right: the outline of a plan runs so. `arch` is the height of a pointed end."""
    a, c = np.array((*a, 0.0)), np.array((*c, 0.0))
    length = np.linalg.norm(c - a)
    u = (c - a) / length
    n = np.array((u[1], -u[0], 0))
    for i in range(count):
        m = a + u * length * (i + 0.5) / count
        for grow, off, shade, k in ((0.22, 0.6, frame, 0), (0.0, 1.0, tint, kind)):
            if shade is None or (grow and d < 2):
                continue
            w, o = width / 2 + grow, n * out * off
            q = [m + u * w + o + (0, 0, z0 - grow), m - u * w + o + (0, 0, z0 - grow)]
            if arch:
                spring = z1 - arch
                q += [m - u * w + o + (0, 0, spring), m - u * w * 0.62 + o + (0, 0, spring + arch * 0.66),
                      m + o + (0, 0, z1 + grow), m + u * w * 0.62 + o + (0, 0, spring + arch * 0.66), m + u * w + o + (0, 0, spring)]
            else:
                q += [m - u * w + o + (0, 0, z1 + grow), m + u * w + o + (0, 0, z1 + grow)]
            face(b, q, m - n, shade, k)


def sides(plan, at=(0, 0)):
    p = [(x + at[0], y + at[1]) for x, y in plan]
    return [(p[i], p[(i + 1) % len(p)]) for i in range(len(p))]


def hip(b, at, half, deep, z, height, over, tint, ridge=None, under=CREAM):
    """Hipped roof over a rectangle; the ridge runs along the longer side."""
    x, y = at
    w, l = half + over, deep + over
    r = max(abs(w - l), 0.0) if ridge is None else ridge
    ends = [(r, 0), (-r, 0)] if w >= l else [(0, r), (0, -r)]
    e = [np.array((x + p, y + q, z)) for p, q in square(w, l)]
    t = [np.array((x + p, y + q, z + height)) for p, q in ends]
    m = np.array((x, y, z))
    if w >= l:
        faces = [[e[0], e[1], t[1], t[0]], [e[1], e[2], t[1]], [e[2], e[3], t[0], t[1]], [e[3], e[0], t[0]]]
    else:
        faces = [[e[0], e[1], t[0]], [e[1], e[2], t[1], t[0]], [e[2], e[3], t[1]], [e[3], e[0], t[0], t[1]]]
    for q in faces:
        face(b, q, m, tint, SHEET)
    face(b, e, m + (0, 0, 1), under)


def paving(b, half, deep, d, tint=PAVED, wall=STONE, down=9.0):
    b.box((-half, -deep, -down), (half, deep, 0.0), CONCRETE, wall)
    b.polygon([(-half, -deep, 0.02), (half, -deep, 0.02), (half, deep, 0.02), (-half, deep, 0.02)], CONCRETE, tint, TILE if d == 2 else 0)


def fence(b, half, deep, gaps, tint, d, height=1.3):
    """Low wall with pillars around the yard. `gaps`: half the gate on the
    front, left, back and right side."""
    if d == 0:
        return
    for (a, c), gap in zip(sides(square(half, deep)), gaps):
        a, c = np.array(a), np.array(c)
        length = np.linalg.norm(c - a)
        u = (c - a) / length
        for s0, s1 in ((0, length / 2 - gap), (length / 2 + gap, length)) if gap else ((0, length),):
            p, q = a + u * s0, a + u * s1
            low, high = np.minimum(p, q) - 0.14, np.maximum(p, q) + 0.14
            b.box((*low, 0), (*high, height * 0.6), PLASTER, tint)
            if d == 2:
                # Without a gate the next side has the last pillar.
                for i in range(max(int((s1 - s0) / 4), 1) + (1 if s1 < length else 0)):
                    m = p + (q - p) * i / max(int((s1 - s0) / 4), 1)
                    b.box((*(m - 0.24), 0), (*(m + 0.24), height), PLASTER, tint)


def minaret(b, at, z, r, height, d, tint, cap, balconies=(0.55, 0.8), head=0.16, sides_=8):
    """Tower of a mosque: a shaft, balconies, and a dome on an open room."""
    n = (sides_ * 2, sides_, max(sides_ - 2, 5))[2 - d]
    shaft = height * (1 - head)
    levels = [(1.35, z), (1.35, z + height * 0.05), (1.0, z + height * 0.06)]
    for k in balconies:
        h = z + shaft * k
        w = 1 - 0.18 * k
        levels += [(w, h - r * 0.8), (w + 0.55, h), (w + 0.55, h + r * 0.35), (w - 0.06, h + r * 0.35)]
    levels += [(0.74, z + shaft - r * 0.6), (1.15, z + shaft), (1.15, z + shaft + r * 0.3), (0.62, z + shaft + r * 0.3), (0.62, z + shaft + height * head * 0.4), (0.95, z + shaft + height * head * 0.42)]
    stack(b, at, circle(r, n, 0.5), levels, tint)
    top_ = z + shaft + height * head * 0.42
    dome(b, at, top_, r * 0.8, height * head * 0.4, cap, min(d, 1), 0.35)
    spike(b, at, top_ + height * head * 0.38, height * head * 0.2, r * 0.13, (0.85, 0.72, 0.35), d)


def beam(b, p, q, wide, tall, tint, kind=0):
    """A box from p to q; `wide` lies level and `tall` stands on it."""
    p, q = np.array(p, float), np.array(q, float)
    u = norm(q - p)
    side = np.cross(u, (0, 0, 1))
    side = norm(side) if np.linalg.norm(side) > 1e-3 else np.array((1.0, 0, 0))
    up = np.cross(side, u)
    e = [side * a * wide / 2 + up * c * tall / 2 for a, c in ((1, 1), (-1, 1), (-1, -1), (1, -1))]
    m = (p + q) / 2
    for i in range(4):
        face(b, [p + e[i], p + e[i - 1], q + e[i - 1], q + e[i]], m, tint, kind)
    face(b, [p + v for v in e], m, tint, kind)
    face(b, [q + v for v in e], m, tint, kind)


# The landmarks.


def monas(d):
    """132 m: the cup 45 m square at 17 m, the deck at 115 m, the flame."""
    b = Model()
    marble, gold = (0.90, 0.89, 0.86), (0.93, 0.70, 0.20)
    paving(b, 47, 47, d)
    corner = [(41, 32), (32, 41), (-32, 41), (-41, 32), (-41, -32), (-32, -41), (32, -41), (41, -32)]
    # The terrace with a stair on each side.
    n = (12, 4, 1)[2 - d]
    levels = [(1.0, 0.0)]
    for i in range(n):
        s = 1 - 0.22 * (i + 1) / n
        levels += [(levels[-1][0], 6 * (i + 1) / n), (s, 6 * (i + 1) / n)]
    stack(b, (0, 0), corner, levels, marble, kind=0)
    cup = [(9.5, 6), (9.8, 8.5), (11.0, 11.5), (13.2, 14.0), (17.0, 16.0), (22.5, 17.0), (22.5, 18.3), (21.9, 18.3), (21.9, 17.2)]
    if d == 0:
        cup = [(9.5, 6), (11.0, 11.5), (22.5, 17.0), (22.5, 18.3)]
    stack(b, (0, 0), square(1.0), cup, marble)
    shaft = [(7.6, 17.2), (6.6, 19), (5.8, 22), (5.1, 27), (4.5, 34), (3.95, 45), (3.5, 60), (3.2, 80), (3.05, 104), (3.3, 107), (6.0, 109.2), (6.0, 111.2), (5.7, 111.2), (5.7, 109.6), (3.9, 109.6), (3.9, 113.2), (4.9, 113.6), (4.9, 115), (3.2, 115)]
    if d == 0:
        shaft = [(7.6, 17.2), (5.1, 27), (3.95, 45), (3.2, 80), (3.05, 105), (6.0, 109.2), (6.0, 111.2), (4.2, 111.2), (4.6, 115)]
    stack(b, (0, 0), square(1.0), shaft, marble)
    if d:
        # A dark seam up each face, where the slabs of marble meet.
        for (x, y) in ((0, 1), (1, 0), (0, -1), (-1, 0)):
            for (w0, z0), (w1, z1) in zip(shaft[:8], shaft[1:9]):
                for s in (-0.42, 0.42):
                    p = lambda w, z, e: np.array((x * (w + 0.03) + y * (s * w + e), y * (w + 0.03) + x * (s * w + e), z))
                    face(b, [p(w0, z0, -0.09), p(w0, z0, 0.09), p(w1, z1, 0.09), p(w1, z1, -0.09)], (0, 0, (z0 + z1) / 2), (0.70, 0.69, 0.66))
        for a, c in sides(square(3.9)):
            wall_marks(b, a, c, 110.2, 112.6, 3, 2.0, 1)
    # The flame, 14 m of bronze under gold leaf, a little twisted.
    around, rows = ((20, 14), (10, 8), (6, 4))[2 - d]
    def tongue(i, k):
        t, a = k / rows, 2 * math.pi * i / around
        w = 3.0 * math.sin(math.pi * min(0.30 + 0.70 * t, 1)) ** 0.8 * (1 - 0.15 * t)
        w *= 1 + 0.13 * math.sin(3 * a + 5 * t) * (1 - t)
        lean = 0.9 * t * t
        return (w * math.cos(a + 0.9 * t) + lean, w * math.sin(a + 0.9 * t), 115.6 + 16.4 * t)
    stack(b, (0, 0), circle(1, around), [(3.0, 115), (2.5, 115.6)], (0.45, 0.33, 0.20))
    for k in range(rows):
        for i in range(around):
            q = [tongue(i, k), tongue(i + 1, k), tongue(i + 1, k + 1), tongue(i, k + 1)]
            face(b, q, (0.9 * ((k + 0.5) / rows) ** 2, 0, 115.6 + 16.4 * (k + 0.5) / rows), gold)
    return b


def jam_gadang(d):
    """The clock tower of 1926, 26 m, under a roof with horns."""
    b = Model()
    white, trim, thatch = (0.94, 0.93, 0.90), (0.80, 0.78, 0.72), (0.27, 0.20, 0.15)
    paving(b, 7, 7, d)
    stack(b, (0, 0), square(1.0), [(4.6, 0), (4.6, 0.5), (4.2, 0.5), (4.2, 1.0), (3.3, 1.0), (3.3, 6.0), (3.6, 6.1), (3.6, 6.6), (3.05, 6.6), (2.95, 10.8), (3.25, 10.9), (3.25, 11.4),
          (2.75, 11.4), (2.65, 15.0), (3.0, 15.1), (3.0, 15.7), (2.6, 15.7), (2.6, 19.4), (3.05, 19.6), (3.05, 20.2), (2.3, 20.2), (2.3, 21.6)], white)
    for a, c in sides(square(3.3)):
        wall_marks(b, a, c, 1.0, 4.2, 1, 1.7, d, arch=0.8, frame=trim, tint=(0.35, 0.22, 0.14), kind=0)
    for half, z0, z1 in ((3.0, 7.6, 9.8), (2.7, 12.3, 14.2)):
        for a, c in sides(square(half + 0.03)):
            wall_marks(b, a, c, z0, z1, 1 if d == 0 else 2, 0.85, d, arch=0.5, frame=trim)
    # Four dials, 80 cm across by the books; the ring around them is wider.
    for k in range(4):
        c, s = math.cos(k * math.pi / 2), math.sin(k * math.pi / 2)
        put = lambda u, o, z: np.array((o * s + u * c, o * c - u * s, z))
        for r, out, tint, kind in ((1.45, 2.64, (0.25, 0.24, 0.24), 0), (1.25, 2.68, (0.97, 0.96, 0.90), LAMP if d else 0)):
            m = 20 if d == 2 else 10 if d else 6
            face(b, [put(r * math.cos(2 * math.pi * i / m), out, 17.6 + r * math.sin(2 * math.pi * i / m)) for i in range(m)], (0, 0, 17.6), tint, kind)
        if d == 2:
            for i in range(12):
                a = i * math.pi / 6
                q = [(1.0, -0.04), (1.18, -0.04), (1.18, 0.04), (1.0, 0.04)]
                face(b, [put(x * math.cos(a) - y * math.sin(a), 2.71, 17.6 + x * math.sin(a) + y * math.cos(a)) for x, y in q], (0, 0, 17.6), DARK)
            for a, long, w in ((math.radians(145), 0.62, 0.06), (math.radians(35), 0.95, 0.04)):
                q = [(-0.12, -w), (long, -w * 0.4), (long, w * 0.4), (-0.12, w)]
                face(b, [put(x * math.cos(a) - y * math.sin(a), 2.73, 17.6 + x * math.sin(a) + y * math.cos(a)) for x, y in q], (0, 0, 17.6), DARK)
    # Gonjong: two crossed saddles whose ends sweep up into horns.
    n = (14, 8, 4)[2 - d]
    for turn in (0, 1):
        at = lambda u, v, z: np.array((u, v, z) if turn == 0 else (-v, u, z))
        def rib(k):
            t = -1 + 2 * k / n
            return 3.7 * t, 1.75 * (1 - 0.86 * abs(t) ** 1.6), 21.2 + 1.2 * abs(t) ** 2.2, 23.2 + 2.8 * abs(t) ** 2.4
        for k in range(n):
            (u0, w0, l0, h0), (u1, w1, l1, h1) = rib(k), rib(k + 1)
            m = at((u0 + u1) / 2, 0, (l0 + h0) / 2)
            for s in (-1, 1):
                face(b, [at(u0, s * w0, l0), at(u1, s * w1, l1), at(u1, 0, h1), at(u0, 0, h0)], m, thatch, SHEET)
            face(b, [at(u0, w0, l0), at(u1, w1, l1), at(u1, -w1, l1), at(u0, -w0, l0)], m, white)
        for s in (-1, 1):
            e = 3.7 * s
            face(b, [at(e, 0.25, 22.4), at(e, -0.25, 22.4), at(e, 0, 26.0)], at(0, 0, 23), thatch)
    return b


def gedung_sate(d):
    """Offices of 1920 to 1924: 111 m of stone walls under steep roofs, and the
    tower with six knobs on its spit."""
    b = Model()
    wall, plinth, roof, trim = (0.90, 0.88, 0.82), (0.63, 0.61, 0.57), (0.30, 0.27, 0.25), (0.78, 0.75, 0.68)
    paving(b, 58, 58, d, down=5)
    fence(b, 57.6, 57.6, (7, 0, 0, 0), WHITE, d)
    def block(at, half, deep, height, floors, bays, over=1.6, steep=7.0, ridge=None):
        plan = square(half, deep)
        stack(b, at, plan, [(1, 0), (1, 1.4, plinth), (0.994, 1.4), (0.994, height)], wall, cap=False)
        hip(b, at, half, deep, height, steep, over, roof, ridge)
        each = (height - 1.4) / floors
        for f in range(floors):
            z = 1.4 + f * each
            for a, c in sides(square(half * 0.994, deep * 0.994), at):
                n = max(round(math.dist(a, c) / bays), 1)
                if d == 0:
                    n = max(n // 3, 1)
                wide = math.dist(a, c) / n * (0.52 if d else 0.6)
                wall_marks(b, a, c, z + each * 0.18, z + each * 0.82, n, wide, d, arch=each * 0.22 if f == 0 else 0, frame=trim)
            if d and f:
                stack(b, at, plan, [(1.0, z - 0.2), (1.006, z - 0.2), (1.006, z + 0.12), (0.994, z + 0.12)], trim, cap=False)
    # The long wings, higher in the middle and at the ends.
    block((0, 0), 40, 9.0, 12.4, 3, 4.2)
    block((-46.5, 0), 9.0, 19.0, 13.2, 3, 4.4, steep=8.0)
    block((46.5, 0), 9.0, 19.0, 13.2, 3, 4.4, steep=8.0)
    block((0.5, -34), 19.5, 19.0, 10.4, 2, 4.4, steep=8.0)
    block((0.5, -12), 6.0, 5.0, 10.4, 2, 4.4, steep=3.0)
    block((0, 4), 13.0, 13.5, 16.6, 3, 4.2, steep=6.0, ridge=6.0)
    # The porch.
    block((0, 19.5), 7.5, 3.0, 6.4, 1, 4.6, over=0.9, steep=2.4)
    # The tower: a square shaft, a gallery, and roofs on roofs as on a meru.
    stack(b, (0, 4), square(1), [(6.2, 16), (6.2, 25.4), (6.8, 25.6), (6.8, 26.2)], wall)
    for a, c in sides(square(6.2), (0, 4)):
        wall_marks(b, a, c, 21.6, 24.6, 5 if d else 2, 1.35, d, arch=0.7, frame=trim)
    z, half = 26.2, 6.6
    for k in range(3):
        hip(b, (0, 4), half, half, z, 2.6, 1.4 - 0.3 * k, roof, 0.0)
        half *= 0.66
        stack(b, (0, 4), square(half), [(1, z + 0.6), (1, z + 3.1)], wall, cap=False)
        if d:
            for a, c in sides(square(half), (0, 4)):
                wall_marks(b, a, c, z + 1.7, z + 2.8, 3 if d == 2 else 1, half * 0.42, d)
        z += 3.1
    hip(b, (0, 4), half, half, z, 3.4, 0.8, roof, 0.0)
    # The satay.
    z += 3.0
    b.tube([(0, 4, z), (0, 4, z + 8.6)], [0.14, 0.05], 6 if d else 3, PLASTER, (0.75, 0.68, 0.50))
    for k in range(6):
        h, r = z + 0.9 + 1.15 * k, 0.55 - 0.045 * k
        b.tube([(0, 4, h - r), (0, 4, h - r * 0.5), (0, 4, h + r * 0.5), (0, 4, h + r)], [0.05, r * 0.9, r * 0.9, 0.05], (10, 6, 4)[2 - d], PLASTER, (0.86, 0.80, 0.62))
    return b


def temple(b, at, half, height, d, door, big=False):
    """A temple of andesite: foot, body and roof in tiers with ratna."""
    x, y = at
    rock = lambda k: tuple(c * (0.92 + 0.13 * ((k * 7) % 5) / 4) for c in (0.47, 0.45, 0.42))
    steps = 3 if big else 2
    plan = lambda h: cross(h, steps if d else 1, h * (0.10 if big else 0.12))
    foot, body = height * 0.16, height * 0.46
    lv = [(1.0, 0), (1.0, foot * 0.18), (0.93, foot * 0.26), (0.93, foot * 0.72), (0.99, foot * 0.84), (0.99, foot * 1.18), (0.95, foot * 1.18), (0.95, foot)]
    if d == 0:
        lv = [(1.0, 0), (0.95, foot)]
    stack(b, at, plan(half * 0.84), lv, rock(1))
    core = half * 0.55
    lv = [(1.12, foot), (1.12, foot + height * 0.02), (1.0, foot + height * 0.035), (1.0, body * 0.60), (1.07, body * 0.62), (1.07, body * 0.66), (1.0, body * 0.68), (1.0, body * 0.93), (1.10, body * 0.97), (1.16, body)]
    if d == 0:
        lv = [(1.0, foot), (1.1, body)]
    stack(b, at, plan(core), lv, rock(2))
    if d:
        for k in range(4):
            c, s = math.cos(k * math.pi / 2), math.sin(k * math.pi / 2)
            w = core * (1 + 2 * 0.10 + 0.03)
            a = (x + w * c - core * 0.22 * -s, y + w * s - core * 0.22 * c)
            e = (x + w * c + core * 0.22 * -s, y + w * s + core * 0.22 * c)
            wall_marks(b, a, e, foot * 1.1, body * 0.62, 1, core * 0.30, 1, tint=(0.10, 0.09, 0.09), kind=0, arch=core * 0.12, out=0.3)
    # The stair to the door.
    sx, sy = door
    n = (10, 4, 1)[2 - d]
    for i in range(n):
        near, far = half * 0.80, half * 1.12
        o0, o1 = near + (far - near) * i / n, near + (far - near) * (i + 1) / n
        z, w = foot * (n - i) / (n + 0.5), half * 0.15
        p, q = np.array((x + sx * o0, y + sy * o0)), np.array((x + sx * o1, y + sy * o1))
        wide = np.array((abs(sy) * w, abs(sx) * w))
        b.box((*(np.minimum(p, q) - wide), 0), (*(np.maximum(p, q) + wide), z), PLASTER, rock(3))
    # Roof: each tier smaller, with a row of ratna around it.
    tiers = 5 if big else 4
    z, h, room = body, core * 1.0, height * 0.90 - body
    for k in range(tiers):
        tall = room / tiers * (1.25 - 0.12 * k) * tiers / sum(1.25 - 0.12 * i for i in range(tiers))
        lv = [(1.0, z), (1.0, z + tall * 0.55), (1.10, z + tall * 0.62), (1.10, z + tall * 0.78), (0.8, z + tall * 0.80), (0.8, z + tall)]
        if d == 0:
            lv = [(1.0, z), (0.86, z + tall)]
        stack(b, at, plan(h * 0.92), lv, rock(4 + k))
        if d:
            count = (5, 5, 3, 3, 3)[k] if d == 2 else 3
            r = h * 0.155
            for i in range(count):
                for u in (-1, 1):
                    s = (-1 + 2 * i / (count - 1)) * h
                    for px, py in {(round(s, 3), round(u * h, 3)), (round(u * h, 3), round(s, 3))}:
                        bell(b, (x + px, y + py), z + tall * 0.05, r, tall * 1.05, d, rock(i + k))
        z += tall
        h *= 0.74
    bell(b, at, z - 0.2, h * 0.95, height - z + 0.2, max(d, 1), rock(2))


def bell(b, at, z, r, height, d, tint):
    """Ratna: a ribbed bell with a point."""
    lv = [(0.9, 0), (0.9, 0.12), (1.0, 0.2), (1.0, 0.42), (0.72, 0.60), (0.34, 0.72), (0.40, 0.76), (0.12, 0.86), (0, 1.0)]
    if d < 2:
        lv = [(0.95, 0), (1.0, 0.42), (0.3, 0.74), (0, 1.0)]
    stack(b, at, circle(r, 10 if d == 2 and height > 4 else 8 if d == 2 else 5), [(s, z + h * height) for s, h in lv], tint)


def prambanan(d):
    """The inner yard, 110 m square: Shiva, 47 m, between Vishnu and Brahma, 33
    m, and before them the temples of the three mounts."""
    b = Model()
    paving(b, 55, 55, d, (0.56, 0.52, 0.45), (0.44, 0.42, 0.39), 4)
    fence(b, 54, 54, (4, 4, 4, 4), (0.45, 0.43, 0.40), d, 2.6)
    front = (0, 1)
    temple(b, (0, -24.5), 17, 47, d, front, True)
    for x in (-37, 37):
        temple(b, (x, -24.5), 11, 33, d, front)
        temple(b, (x, 24.5), 7.2, 22, d, (0, -1))
        temple(b, (x * 1.22, 0), 3.6, 16, d, (-math.copysign(1, x), 0))
    temple(b, (0, 24.5), 7.8, 25, d, (0, -1))
    return b


def baiturrahman(d):
    """White walls under seven black domes, and the towers around them."""
    b = Model()
    white, trim, black = (0.96, 0.96, 0.94), (0.80, 0.79, 0.76), (0.13, 0.13, 0.15)
    gold = (0.88, 0.74, 0.34)
    paving(b, 50, 58, d, (0.90, 0.89, 0.86), down=3)
    def hall(at, half, deep, height, wide=3.4, floors=1):
        plan = square(half, deep)
        x, y = at
        lv = [(1, 0), (1, 0.9, trim), (0.995, 0.9), (0.995, height - 0.7), (1.02, height - 0.5), (1.02, height), (0.99, height), (0.99, height - 0.4)]
        stack(b, at, plan, lv, white)
        for a, c in sides(square(half * 0.995, deep * 0.995), at):
            n = max(round(math.dist(a, c) / (wide * 1.35)), 1)
            wall_marks(b, a, c, 0.9, height * 0.80, n if d else max(n // 2, 1), wide if d else wide * 1.5, d, arch=wide * 0.55, frame=trim, tint=(0.20, 0.21, 0.22))
            if d == 2:
                # Points along the parapet.
                a, c = np.array(a), np.array(c)
                u, m = norm((*(c - a), 0)), int(math.dist(a, c) / 1.1)
                for i in range(m):
                    p = np.array((*(a + (c - a) * (i + 0.5) / m), height))
                    face(b, [p - u * 0.35, p + u * 0.35, p + (0, 0, 0.8)], (x, y, height), white)
    def black_dome(at, z, r, d=d):
        n = (24, 12, 8)[2 - d]
        stack(b, at, circle(r * 0.86, n), [(1.06, z), (1.06, z + 0.5), (1.0, z + 0.5), (1.0, z + r * 0.62), (1.10, z + r * 0.66), (1.10, z + r * 0.74)], white)
        if d == 2:
            for a, c in sides(circle(r * 0.86, 12), at):
                wall_marks(b, a, c, z + 0.9, z + r * 0.56, 1, r * 0.2, 1, arch=r * 0.1)
        dome(b, at, z + r * 0.74, r * 0.90, r * 1.42, black, d, 0.42)
        spike(b, at, z + r * 2.12, r * 0.72, r * 0.07, gold, d)
    hall((0, 0), 33, 28, 9.6)
    hall((0, 33), 27, 8, 10.4)
    hall((0, 43.5), 7.5, 5, 12.4, 3.6)
    hall((0, -36), 24, 9, 9.0)
    # Where the seven stand comes from the map.
    for x, y, z, r in ((0, 33, 10.4, 8.0), (-22, 33, 10.2, 6.6), (22, 33, 10.2, 6.6), (-10.3, 12.7, 9.4, 6.6), (10.3, 12.7, 9.4, 6.6), (-11.2, -6.2, 9.4, 6.6), (11.2, -6.2, 9.4, 6.6)):
        black_dome((x, y), z, r)
    for x in (-1, 1):
        for y, h in ((40, 33), (26, 33), (-43, 33)):
            minaret(b, (x * 33, y), 0, 1.9, h, d, white, black)
        minaret(b, (x * 8.6, 47.6), 0, 1.0, 21, d, white, black, (0.7,))
    return b


def monjali(d):
    """Monument Yogya Kembali: a white cone, 31.8 m, in a ring of water."""
    b = Model()
    white, water = (0.95, 0.95, 0.93), (0.12, 0.20, 0.20)
    n = (48, 24, 12)[2 - d]
    paving(b, 41, 41, d)
    ring = circle(1, n)
    stack(b, (0, 0), ring, [(39, 0), (39, 1.0, STONE), (38.2, 1.0, STONE), (38.2, 0.5, STONE)], STONE, cap=False)
    stack(b, (0, 0), ring, [(38.2, 0.5), (27.5, 0.5)], water, cap=False, kind=WATER)
    stack(b, (0, 0), ring, [(27.5, 0.4), (27.5, 2.2), (25.2, 2.2), (25.2, 4.6), (25.8, 4.8), (25.8, 5.4), (23.2, 5.4)], (0.80, 0.78, 0.72), cap=False)
    # The cone is a little hollow, and cut at the top.
    rows = (12, 5, 2)[2 - d]
    lv = []
    for i in range(rows + 1):
        t = i / rows
        lv.append((23.0 * (1 - t) ** 1.12 + 1.1 * t, 5.4 + 24.9 * t))
    lv += [(1.6, 30.4), (1.6, 31.0), (0.25, 31.8)]
    stack(b, (0, 0), ring, lv, white)
    if d == 2:
        for i in range(24):
            a = 2 * math.pi * (i + 0.5) / 24
            for (r0, z0), (r1, z1) in zip(lv[:-3], lv[1:-3]):
                put = lambda r, z, e: np.array((math.cos(a) * (r + 0.06) - math.sin(a) * e, math.sin(a) * (r + 0.06) + math.cos(a) * e, z))
                face(b, [put(r0, z0, -0.07), put(r0, z0, 0.07), put(r1, z1, 0.05), put(r1, z1, -0.05)], (0, 0, z0), (0.78, 0.78, 0.76))
    # Four bridges over the water, each to a door.
    for k in range(4):
        c, s = round(math.cos(k * math.pi / 2)), round(math.sin(k * math.pi / 2))
        put = lambda u, o: np.array((o * c - u * s, o * s + u * c))
        p, q = put(-3.2, 23.0), put(3.2, 41.0)
        b.box((*np.minimum(p, q), 0.0), (*np.maximum(p, q), 1.6), PLASTER, (0.76, 0.73, 0.67))
        p, q = put(-4.0, 20.0), put(4.0, 27.2)
        b.box((*np.minimum(p, q), 0.0), (*np.maximum(p, q), 7.4), PLASTER, white)
        if d:
            wall_marks(b, put(-4.0, 27.2), put(4.0, 27.2), 1.6, 6.2, 1, 4.2, d, arch=1.6, frame=GREY)
    return b


def al_akbar(d):
    """The great mosque of Surabaya: a dome 54 m wide on a cut pyramid, four
    small ones, and a tower of 99 m."""
    b = Model()
    white, trim = (0.93, 0.93, 0.90), (0.70, 0.74, 0.72)
    blue, pale = (0.24, 0.52, 0.58), (0.38, 0.66, 0.68)
    gold = (0.88, 0.76, 0.40)
    paving(b, 108, 88, d, down=4)
    if d:
        for x0, y0, x1, y1 in ((-104, 58, -34, 84), (34, 58, 104, 84), (-88, -84, 104, -58)):
            b.polygon([(x0, y0, 0.05), (x1, y0, 0.05), (x1, y1, 0.05), (x0, y1, 0.05)], PLASTER, (0.20, 0.27, 0.11))
    def hall(at, half, deep, height, bay):
        stack(b, at, square(half, deep), [(1, 0), (1, 1.2, STONE), (0.997, 1.2), (0.997, height - 1), (1.01, height - 0.8), (1.01, height)], white)
        for a, c in sides(square(half * 0.997, deep * 0.997), at):
            n = max(round(math.dist(a, c) / bay), 1)
            wall_marks(b, a, c, 1.2, height * 0.78, n if d else max(n // 2, 1), bay * 0.62 * (1 if d else 2), d, arch=bay * 0.42, frame=trim, tint=(0.16, 0.24, 0.26))
    hall((0, 0), 78, 36, 9.0, 6.0)
    hall((0, 0), 46, 51, 14.0, 7.6)
    hall((0, 0), 34, 34, 20.0, 6.8)
    hall((0, 51), 9, 5, 17.0, 6.0)
    # The covered way to the tower.
    hall((-86, -42), 9, 5, 6.0, 5.0)
    hall((-97, -57), 5, 18, 6.0, 5.0)
    # The cut pyramid, 11 m.
    stack(b, (0, 0), square(1), [(33, 20), (33.6, 20.6), (27.5, 31.0), (28.0, 31.0), (28.0, 32.0)], pale)
    egg(b, (0, 0), 32.0, 27.0, 27.0, blue, pale, d)
    spike(b, (0, 0), 58.6, 7.5, 0.7, gold, d)
    for x in (-1, 1):
        for y in (-1, 1):
            at = (x * 38.5, y * 38.5)
            stack(b, at, square(1), [(7.4, 14), (7.4, 16.6), (7.9, 16.8), (6.2, 20.4)], pale)
            egg(b, at, 20.4, 6.2, 6.6, blue, pale, min(d, 1))
            spike(b, at, 26.8, 2.6, 0.22, gold, d)
    at = (-101, -79)
    n = (8, 8, 6)[2 - d]
    lv = [(7.0, 0), (7.0, 4), (4.2, 5), (3.5, 40), (3.3, 72), (5.6, 76), (5.6, 79), (3.4, 79), (3.4, 83), (4.2, 83.4), (4.2, 84.6)]
    stack(b, at, circle(1, n, 0.5), lv, white)
    if d:
        for a, c in sides(circle(3.4, n, 0.5), at):
            wall_marks(b, a, c, 8, 70, 1, 0.9, 1, tint=(0.20, 0.38, 0.42), out=0.75)
    egg(b, at, 84.6, 3.8, 6.4, blue, pale, min(d, 1))
    spike(b, at, 90.6, 8.4, 0.35, gold, d)
    return b


def egg(b, at, z, r, height, tint, second, d):
    """A dome covered with lozenges in two colours."""
    n, rows = ((40, 16), (20, 8), (12, 4))[2 - d]
    level = lambda t: (r * math.cos(t * math.pi / 2) ** 0.80, z + height * math.sin(t * math.pi / 2))
    def p(i, k):
        w, h = level(k / rows)
        a = 2 * math.pi * (i + (k % 2) / 2) / n
        return np.array((at[0] + w * math.cos(a), at[1] + w * math.sin(a), h))
    inside = np.array((*at, z))
    for k in range(rows):
        for i in range(n):
            j = i if k % 2 == 0 else i + 1
            band = tint if (k + i) % 2 and d == 2 else tuple((a + c) / 2 for a, c in zip(tint, second)) if d < 2 else second
            face(b, [p(i, k), p(i + 1, k), p(j, k + 1)], inside, band)
            face(b, [p(i, k + 1), p(i + 1, k + 1), p(i if k % 2 else i + 1, k)], inside, tint)


def al_jabbar(d):
    """The mosque on a lake: arches behind arches, each higher than the one before
    it, on four sides, and four towers of 99 m in the water."""
    b = Model()
    shell, second, white, gold = (0.66, 0.74, 0.74), (0.55, 0.65, 0.67), (0.92, 0.92, 0.90), (0.88, 0.74, 0.36)
    water, glass = (0.10, 0.17, 0.18), (0.13, 0.20, 0.21)
    paving(b, 94, 94, d, down=4)
    # The lake lies in the paving, with a bridge to each door.
    for x0, y0, x1, y1 in ((-91, 60, 91, 91), (-91, -91, 91, -60), (-91, -60, -60, 60), (60, -60, 91, 60)):
        b.polygon([(x0, y0, 0.06), (x1, y0, 0.06), (x1, y1, 0.06), (x0, y1, 0.06)], PLASTER, water, WATER)
    for k in range(4):
        c, s = round(math.cos(k * math.pi / 2)), round(math.sin(k * math.pi / 2))
        put = lambda u, o: np.array((o * s + u * c, o * c - u * s))
        w = 11 if k == 0 else 4
        p, q = put(-w, 50), put(w, 94)
        b.box((*np.minimum(p, q), 0.0), (*np.maximum(p, q), 0.9), PLASTER, white)
    stack(b, (0, 0), square(1), [(56, 0), (56, 1.6), (53, 1.6), (53, 2.6)], white)
    count, n = ((7, 18), (7, 10), (4, 6))[2 - d]
    for k in range(4):
        c, s = round(math.cos(k * math.pi / 2)), round(math.sin(k * math.pi / 2))
        put = lambda u, o, z: np.array((o * s + u * c, o * c - u * s, z))
        for j in range(count):
            t = j / (count - 1)
            out, wide, high = 49.5 - 37 * t, 45 - 24 * t, 13.0 + 24.0 * t ** 0.8
            def arch(i, shrink=1.0):
                u = -1 + 2 * i / n
                return u * wide * shrink, 2.6 + (high - 2.6) * shrink * (1 - 0.90 * abs(u) ** 1.9 - 0.10 * abs(u))
            back = out * 0.30
            for i in range(n):
                (u0, z0), (u1, z1) = arch(i), arch(i + 1)
                (v0, y0), (v1, y1) = arch(i, 0.95), arch(i + 1, 0.95)
                m = put((u0 + u1) / 2 * 0.6, (out + back) / 2, 0)
                face(b, [put(u0, out + 1.6, z0), put(u1, out + 1.6, z1), put(u1, back, z1 + 1.2), put(u0, back, z0 + 1.2)], m, shell if (i + j) % 2 else second, SHEET)
                front = put((u0 + u1) / 2, 0, (z0 + z1) / 2)
                face(b, [put(u0, out + 1.6, z0), put(u1, out + 1.6, z1), put(v1, out + 1.6, y1), put(v0, out + 1.6, y0)], front, white)
                if d == 2:
                    face(b, [put(v0, out + 1.6, y0), put(v1, out + 1.6, y1), put(v1, out, y1), put(v0, out, y0)], put((u0 + u1) / 2, out, z0 + 30), white)
                face(b, [put(v0, out, 2.6), put(v1, out, 2.6), put(v1, out, y1), put(v0, out, y0)], front, glass if i % 2 or d < 2 else (0.20, 0.28, 0.27), GLASS)
    dome(b, (0, 0), 37.5, 8.5, 5.0, shell, min(d, 1))
    spike(b, (0, 0), 42.0, 7.0, 0.6, gold, d)
    for x in (-1, 1):
        for y in (-1, 1):
            at = (x * 87, y * 87)
            m = (12, 8, 5)[2 - d]
            lv = [(5.0, 0), (5.0, 2.0), (3.4, 2.4), (2.7, 40), (2.5, 74), (3.7, 77), (3.7, 78.6), (2.4, 78.6), (2.4, 84), (3.0, 85), (3.0, 86)]
            stack(b, at, circle(1, m), lv, white)
            if d:
                for z in range(10, 72, 8):
                    w = np.interp(z, [l[1] for l in lv], [l[0] for l in lv])
                    stack(b, at, circle(w, m), [(1.0, z), (1.08, z + 0.4), (1.0, z + 0.8)], second, cap=False)
            dome(b, at, 86, 2.8, 6.0, shell, min(d, 1), 0.2)
            spike(b, at, 91.6, 7.4, 0.35, gold, d)
    return b


def stadium(d):
    """Jakarta International Stadium: 274 by 294 m and 73 m high, the shell
    covered with teeth as on the eaves of a Betawi house."""
    b = Model()
    light, dark, roof, rib = (0.80, 0.78, 0.73), (0.40, 0.37, 0.33), (0.80, 0.81, 0.82), (0.55, 0.56, 0.58)
    paving(b, 142, 152, d, down=3)
    n = (72, 36, 20)[2 - d]
    def ring(scale, i):
        a = 2 * math.pi * i / n
        c, s = math.cos(a), math.sin(a)
        e = 2 / 2.35
        return scale * 137 * math.copysign(abs(c) ** e, c), scale * 147 * math.copysign(abs(s) ** e, s)
    plan = [ring(1.0, i) for i in range(n)]
    # Open floors behind columns.
    stack(b, (0, 0), plan, [(0.90, 0), (0.90, 15.5)], (0.17, 0.19, 0.20), cap=False, kind=GLASS)
    for z in (5.0, 10.0):
        stack(b, (0, 0), plan, [(0.90, z), (0.955, z), (0.955, z + 0.9), (0.90, z + 0.9)], rib, cap=False)
    if d:
        for i in range(0, n, 1 if d == 2 else 2):
            p, q = ring(0.95, i), ring(0.925, i)
            b.tube([(*p, 0), (*q, 15.5)], [0.75, 0.75], 5 if d == 2 else 4, PLASTER, light)
    # The shell leans outward and is higher over the long sides.
    top_ = lambda i: 47.0 + 5.0 * math.cos(4 * math.pi * i / n)
    rows = (4, 3, 1)[2 - d]
    def at(i, k):
        t = k / rows
        i2 = i + 0.5 * (k % 2)
        x, y = ring(0.915 + 0.085 * math.sin(t * math.pi / 2), i2)
        return np.array((x, y, 14.0 + (top_(i2) - 14.0) * t))
    for k in range(rows):
        for i in range(n):
            j = i if k % 2 == 0 else i + 1
            m = np.array((0, 0, 20.0))
            face(b, [at(i, k), at(i + 1, k), at(j, k + 1)], m, light)
            face(b, [at(i, k + 1), at(i + 1, k + 1), at(i if k % 2 else i + 1, k)], m, dark if d else tuple((p + q) / 2 for p, q in zip(light, dark)))
    face_down = [np.array((*ring(0.915, i), 14.0)) for i in range(n)]
    low = [np.array((*ring(0.90, i), 14.0)) for i in range(n)]
    shift = 0.5 * (rows % 2)
    edge = [at(i, rows) for i in range(n)]
    inner = [np.array((*ring(0.56, i + shift), 61.0 + 2.0 * math.cos(4 * math.pi * i / n))) for i in range(n)]
    for i in range(n):
        j = (i + 1) % n
        face(b, [face_down[i], face_down[j], low[j], low[i]], (0, 0, 60), rib)
        face(b, [edge[i], edge[j], inner[j], inner[i]], (0, 0, 0), roof if i % 2 or d < 2 else (0.74, 0.75, 0.76), SHEET)
    top(b, inner, (0, 0), roof, PLASTER, SHEET)
    # The part that slides open, on its long girders.
    for y in (-1, 1):
        b.box((-60, min(y * 1.5, y * 58), 62.0), (60, max(y * 1.5, y * 58), 68.5), PLASTER, (0.87, 0.88, 0.89), SHEET)
    for x in (-62, 62):
        b.box((x - 2.2, -92, 60.0), (x + 2.2, 92, 71.0), PLASTER, rib)
        if d == 2:
            for y in range(-88, 89, 8):
                b.box((x - 2.6, y - 0.4, 60.0), (x + 2.6, y + 0.4, 73.0), PLASTER, light)
    return b


def dirgantara(d):
    """The airman of Pancoran: 11 m of bronze on a bent pillar of 27 m, pointing
    north to where the old airport was."""
    b = Model()
    stone, bronze = (0.70, 0.68, 0.63), (0.25, 0.24, 0.20)
    paving(b, 3.5, 3.5, d, down=2)
    # Depth and middle of the pillar on its way up; it bends back and forth again.
    path = [(0.0, 1.0, 2.7), (4.0, 0.5, 2.3), (9.0, -0.3, 1.9), (14.0, -0.8, 1.7), (19.0, -0.7, 1.6), (23.0, 0.1, 1.8), (25.4, 1.0, 2.4), (27.0, 1.4, 3.1)]
    if d == 0:
        path = path[::3] + path[-1:]
    for (z0, m0, h0), (z1, m1, h1) in zip(path, path[1:]):
        w0, w1 = [1.75 - 0.35 * math.sin(math.pi * z / 27) for z in (z0, z1)]
        a = [(p, m0 + q, z0) for p, q in square(w0, h0)]
        c = [(p, m1 + q, z1) for p, q in square(w1, h1)]
        for i in range(4):
            face(b, [a[i], a[i - 1], c[i - 1], c[i]], (0, (m0 + m1) / 2, (z0 + z1) / 2), stone)
    face(b, c, (0, 0, 0), stone)
    n = (10, 6, 4)[2 - d]
    limb = lambda points, radii: b.tube(points, radii, n, PLASTER, bronze)
    b.box((-1.3, -1.2, 27.0), (1.3, 4.0, 27.35), PLASTER, bronze)
    # Legs in a wide stride.
    limb([(0.45, 3.5, 27.35), (0.45, 3.0, 27.7), (0.48, 2.7, 28.3), (0.5, 2.75, 29.7), (0.45, 2.0, 31.0), (0.30, 1.2, 32.0)], [0.30, 0.34, 0.32, 0.50, 0.55, 0.66])
    limb([(-0.45, -0.4, 27.35), (-0.45, -0.7, 27.8), (-0.5, -0.5, 28.6), (-0.5, 0.0, 29.9), (-0.45, 0.6, 31.0), (-0.30, 1.1, 32.0)], [0.30, 0.34, 0.33, 0.48, 0.55, 0.66])
    limb([(0, 1.1, 31.5), (0, 1.2, 32.3), (0, 1.4, 33.2), (0, 1.65, 34.3), (0, 1.8, 35.0), (0, 1.9, 35.4), (0, 1.95, 35.7)], [0.72, 0.80, 0.70, 1.02, 0.86, 0.36, 0.30])
    limb([(0, 1.95, 35.6), (0, 2.05, 35.9), (0, 2.1, 36.3), (0, 2.1, 36.7), (0, 2.05, 36.95)], [0.26, 0.46, 0.52, 0.42, 0.04])
    limb([(0.75, 1.75, 34.8), (1.05, 2.7, 35.5), (1.0, 3.8, 36.4), (0.9, 4.9, 37.4), (0.85, 5.35, 37.85)], [0.42, 0.36, 0.30, 0.20, 0.05])
    limb([(-0.75, 1.65, 34.8), (-1.25, 0.8, 34.0), (-1.4, -0.3, 33.4), (-1.35, -1.4, 33.0), (-1.3, -1.8, 32.9)], [0.42, 0.36, 0.30, 0.22, 0.05])
    # The cloth that blows behind it.
    ends = [(0.7, 34.9, 0.9), (-0.3, 34.2, 0.8), (-1.6, 33.0, 0.7), (-2.9, 32.6, 0.6), (-4.0, 33.1, 0.35)]
    for (y0, z0, w0), (y1, z1, w1) in zip(ends, ends[1:]):
        for z, m in ((0.09, -1), (-0.09, 1)):
            face(b, [(-w0, y0, z0 + z), (w0, y0, z0 + z), (w1, y1, z1 + z), (-w1, y1, z1 + z)], (0, (y0 + y1) / 2, (z0 + z1) / 2 + m), bronze)
    return b


def ampera(d):
    """The towers of 63 m on both sides of what was once lifted, 75 m apart, and
    the red girders. The road between them is the one of the map."""
    b = Model()
    red, deep, pier = (0.80, 0.16, 0.11), (0.62, 0.12, 0.09), (0.60, 0.58, 0.54)
    water, crown = -AMPERA["above"], 63.0 - AMPERA["above"]
    half, wide = AMPERA["half"], 3.4
    for side in (-1, 1):
        y = side * 37.5
        # The pier in the river.
        stack(b, (0, y), square(half + 6, 6.5), [(1, water - 12), (1, water + 2.5), (0.94, water + 3.2)], pier)
        for x in (-1, 1):
            at = (x * (half + wide), y)
            lv = [(1.0, water + 3), (1.0, 4), (0.93, 24), (0.86, crown - 4)]
            stack(b, at, square(wide * 0.9, 3.6), lv, red)
            if d:
                # Ribs, and a ladder of plates up the faces.
                for (s0, z0), (s1, z1) in zip(lv, lv[1:]):
                    for (a, c), (e, f) in zip(sides(square(wide * 0.9 * s0, 3.6 * s0), at), sides(square(wide * 0.9 * s1, 3.6 * s1), at)):
                        beam(b, (*a, z0), (*e, z1), 0.5, 0.5, deep)
                if d == 2:
                    for z in np.arange(2.0, crown - 5, 3.2):
                        s = np.interp(z, [l[1] for l in lv], [l[0] for l in lv])
                        stack(b, at, square(wide * 0.9 * s, 3.6 * s), [(1.0, z), (1.03, z), (1.03, z + 0.3), (1.0, z + 0.3)], deep, cap=False)
        # Frames across the road, well above every lorry.
        for z, tall in ((14.0, 2.2), (27.0, 1.8), (crown - 5.6, 3.2)):
            for o in ((-2.4, 2.4) if d else (0,)):
                beam(b, (-half - 1, y + o, z), (half + 1, y + o, z), 1.0 if d else 5.0, tall, red)
        if d:
            for lo, hi in ((15.1, 26.1), (27.9, crown - 7.2)):
                for o in (-2.4, 2.4):
                    for s in (-1, 1):
                        beam(b, (-s * (half + 0.4), y + o, lo), (s * (half + 0.4), y + o, hi), 0.45, 0.45, red)
        # The house of the hoist, and the dial of a clock towards the road.
        b.box((-half - 2 * wide, y - 4.2, crown - 4.2), (half + 2 * wide, y + 4.2, crown - 1.0), PLASTER, red)
        b.box((-half - 2 * wide - 0.4, y - 4.6, crown - 1.0), (half + 2 * wide + 0.4, y + 4.6, crown), PLASTER, deep)
        if d:
            m = 24 if d == 2 else 12
            for s in (-1, 1):
                for r, o, tint, kind in ((2.7, 4.75, DARK, 0), (2.4, 4.85, (0.97, 0.96, 0.90), LAMP)):
                    face(b, [(r * math.cos(2 * math.pi * i / m), y + s * o, crown - 3.2 + r * math.sin(2 * math.pi * i / m)) for i in range(m)], (0, y, crown - 3.2), tint, kind)
                for a, long in ((math.radians(60), 1.5), (math.radians(200), 2.1)):
                    c, e = math.cos(a), math.sin(a)
                    q = [(-0.12 * e, 0.12 * c), (0.12 * e, -0.12 * c), (long * c, long * e)]
                    face(b, [(u, y + s * 4.92, crown - 3.2 + v) for u, v in q], (0, y, crown - 3.2), DARK)
    # The footways, and the girders beside them: straight between the towers, arched below on both
    # sides of them.
    for x in (-1, 1):
        for z, up in ((0.12, 1), (-0.5, -1)):
            face(b, [(x * 8.5, -108.5, z), (x * half, -108.5, z), (x * half, 108.5, z), (x * 8.5, 108.5, z)], (x * 10, 0, z - up), PAVED, layer=CONCRETE)
        gx = x * (half + 0.9)
        beam(b, (gx, -34, -1.0), (gx, 34, -1.0), 0.7, 3.4, red)
        spans = [(41, 63.5), (63.5, 86), (86, 108.5)]
        for s in (-1, 1):
            for y0, y1 in spans:
                n = (8, 4, 2)[2 - d]
                for i in range(n):
                    t0, t1 = i / n, (i + 1) / n
                    low = lambda t: -1.6 - 4.6 * (2 * t - 1) ** 2
                    a, c = s * (y0 + (y1 - y0) * t0), s * (y0 + (y1 - y0) * t1)
                    for o in (-0.35, 0.35):
                        face(b, [(gx + o, a, low(t0)), (gx + o, c, low(t1)), (gx + o, c, 0.7), (gx + o, a, 0.7)], (gx - o, a, 0), red)
                    face(b, [(gx - 0.35, a, low(t0)), (gx + 0.35, a, low(t0)), (gx + 0.35, c, low(t1)), (gx - 0.35, c, low(t1))], (gx, a, 0), deep)
                    face(b, [(gx - 0.35, a, 0.7), (gx + 0.35, a, 0.7), (gx + 0.35, c, 0.7), (gx - 0.35, c, 0.7)], (gx, a, 0), red)
                if x > 0:
                    stack(b, (0, s * y1), square(half + 1.6, 1.5), [(1, water - 12), (1, -6.2)], pier)
    return b


def suramadu(d):
    """The middle of the bridge: spans of 192, 434 and 192 m hung from two pairs
    of pylons, 146 m high. The road is the one of the map."""
    b = Model()
    grey, foot, rope = (0.82, 0.82, 0.80), (0.62, 0.61, 0.58), (0.90, 0.89, 0.85)
    sea, crown = -SURAMADU["above"], 146.0 - SURAMADU["above"]
    half = SURAMADU["half"]
    lean = lambda z: half + 3.6 + (3.4 * (sea + 4 - z) / (sea + 4) if z < 0 else 0) - (z / crown * 5.0 if z > 0 else 0)
    for side in (-1, 1):
        y = side * 217.0
        n = 24 if d == 2 else 12
        stack(b, (0, y), [(p[0] * 26, p[1] * 17) for p in circle(1, n)], [(1, sea - 14), (1, sea + 3.2), (0.96, sea + 3.8)], foot)
        zs = [sea + 3.5, -2.0, 0.0, 25.0, 50.0, 75.0, crown]
        for x in (-1, 1):
            for z0, z1 in zip(zs, zs[1:]):
                w0, w1 = [2.0 + 0.6 * (crown - z) / (crown - sea) for z in (z0, z1)]
                l0, l1 = [2.8 + 1.4 * (crown - z) / (crown - sea) for z in (z0, z1)]
                a = [(x * lean(z0) + p, y + q, z0) for p, q in square(w0, l0)]
                c = [(x * lean(z1) + p, y + q, z1) for p, q in square(w1, l1)]
                m = (np.mean(a, 0) + np.mean(c, 0)) / 2
                for i in range(4):
                    face(b, [a[i], a[i - 1], c[i - 1], c[i]], m, grey)
            face(b, c, m, grey)
            b.box((x * lean(crown) - 1.2, y - 1.8, crown), (x * lean(crown) + 1.2, y + 1.8, crown + 1.4), PLASTER, foot)
        # Under the road, and far above it.
        for z, tall in ((-5.2, 4.0), (62.0, 4.6)):
            beam(b, (-lean(z), y, z), (lean(z), y, z), 5.0, tall, grey)
        # Two planes of ropes. How many there are is a guess.
        ropes = (17, 17, 9)[2 - d]
        for x in (-1, 1):
            for way in (-1, 1):
                for i in range(ropes):
                    t = i / (ropes - 1)
                    # The side span is shorter, so its ropes stand closer.
                    out = (18 + (208 - 18) * t) if way == -side else (16 + (186 - 16) * t)
                    z = 58 + (crown - 6 - 58) * t if crown > 70 else crown - 6
                    p = np.array((x * (lean(z) - 1.0), y, z))
                    q = np.array((x * (half + 1.3), y + way * out, 0.2))
                    b.tube([p, q], [0.13 if d else 0.2] * 2, 4 if d == 2 else 3, PLASTER, rope)
    # Lanes for motorcycles beside the road, and the beams the ropes hold.
    for x in (-1, 1):
        q = [(x * 10.6, -409, -0.12), (x * half, -409, -0.12), (x * half, 409, -0.12), (x * 10.6, 409, -0.12)]
        face(b, q, (x * 13, 0, -1), (0.36, 0.36, 0.36), layer=CONCRETE)
        face(b, [np.array(p) - (0, 0, 1.6) for p in q], (x * 13, 0, 0), grey, layer=CONCRETE)
    for x in (-1, 1):
        n = 20
        for i in range(n):
            y0, y1 = -409 + 818 * i / n, -409 + 818 * (i + 1) / n
            beam(b, (x * (half + 1.3), y0, -1.1), (x * (half + 1.3), y1, -1.1), 1.4, 2.4, grey)
    for y in (-409, 409):
        for x in (-1, 1):
            stack(b, (x * half * 0.6, y), square(1.8, 1.8), [(1, sea - 12), (1, -3.2)], grey)
        beam(b, (-half - 1.6, y, -2.4), (half + 1.6, y, -2.4), 3.6, 1.8, grey)
    return b


# How high the road of the map lies above the water, and half its width with the
# railings. Read from the map, see D104.
AMPERA = {"above": 11.5, "half": 11.6}
SURAMADU = {"above": 37.5, "half": 15.0}


def boxes(*list_):
    def solid():
        b = Model()
        for low, high in list_:
            b.box(low, high, CONCRETE)
        return b
    return solid


def around(half, deep, height, x=0.0, y=0.0, low=-3.0):
    return (x - half, y - deep, low), (x + half, y + deep, height)


def temple_solids():
    out = [around(55, 55, 0.0)]
    for x, y, half, h in ((0, -24.5, 15, 47), (-37, -24.5, 9.6, 33), (37, -24.5, 9.6, 33), (-37, 24.5, 6.4, 22), (37, 24.5, 6.4, 22), (0, 24.5, 6.8, 25), (-45, 0, 3.2, 16), (45, 0, 3.2, 16)):
        out += [around(half, half, h * 0.16, x, y), around(half * 0.7, half * 0.7, h * 0.7, x, y)]
    return out


def bridge_solids(kind):
    # Only what stands beside the road.
    out = []
    if kind == "ampera":
        half, sea = AMPERA["half"], -AMPERA["above"]
        for y in (-37.5, 37.5):
            for x in (-1, 1):
                out.append(around(3.0, 3.6, 40, x * (half + 3.4), y, sea))
    else:
        half, sea = SURAMADU["half"], -SURAMADU["above"]
        for y in (-217, 217):
            for x in (-1, 1):
                out.append(around(2.6, 4.2, 60, x * (half + 3.6), y, sea))
    return out


def ring(half, deep, n, z, x=0.0, y=0.0):
    return [(x + half * math.cos(2 * math.pi * i / n), y + deep * math.sin(2 * math.pi * i / n), z) for i in range(n)]


# Name of the meshes: model, solid parts, floodlights (place and strength) and
# the longest way a ray looks for the sky.
ALL = {
    "monas": ("NationalMonument", monas, lambda: [around(47, 47, 0), around(41, 32, 4), around(32, 41, 4), around(32, 32, 6), around(10, 10, 17), around(4.5, 4.5, 110)],
              lambda: [(p, 420.0) for p in ring(36, 36, 8, 7.0)] + [(p, 900.0) for p in ring(14, 14, 4, 19.0)] + [(p, 160.0) for p in ring(5.2, 5.2, 4, 112.0)], 60.0),
    "jam_gadang": ("ClockTower", jam_gadang, lambda: [around(7, 7, 0), around(4.4, 4.4, 1), around(3.2, 3.2, 26)],
                   lambda: [(p, 30.0) for p in ring(6.4, 6.4, 8, 0.4)] + [(p, 5.0) for p in ring(3.4, 3.4, 4, 20.4)], 20.0),
    "gedung_sate": ("GedungSate", gedung_sate, lambda: [around(58, 58, 0), around(40, 9, 14), around(9, 19, 14, -46.5), around(9, 19, 14, 46.5), around(19.5, 24, 12, 0.5, -29), around(13, 13.5, 40, 0, 4), around(7.5, 3, 7, 0, 19.5)],
                    lambda: [((x, 27.0, 0.6), 130.0) for x in range(-52, 53, 13)] + [((x * 9, 4 + y * 9, 17.5), 60.0) for x in (-1, 1) for y in (-1, 1)] + [((x, -25.0, 0.6), 90.0) for x in (-50, -32, 30, 50)], 30.0),
    "prambanan": ("Prambanan", prambanan, temple_solids,
                  lambda: [((x, y, 0.6), p) for x, y, p in ((-19, -2, 420), (19, -2, 420), (-19, -47, 420), (19, -47, 420), (-50, -5, 200), (50, -5, 200), (-52, -45, 200), (52, -45, 200), (-19, 40, 120), (19, 40, 120), (-48, 38, 90), (48, 38, 90))], 40.0),
    "baiturrahman": ("Baiturrahman", baiturrahman, lambda: [around(50, 58, 0), around(33, 28, 10), around(27, 8, 11, 0, 33), around(7.5, 5, 12, 0, 43.5), around(24, 9, 9, 0, -36)] + [around(1.9, 1.9, 33, x * 33, y) for x in (-1, 1) for y in (40, 26, -43)],
                     lambda: [((x, 54.0, 0.6), 110.0) for x in range(-40, 41, 16)] + [((s * 42, y, 0.6), 110.0) for s in (-1, 1) for y in range(-40, 41, 20)] + [((x, 2.0, 10.6), 60.0) for x in (-24, 0, 24)] + [((x, 24.0, 10.6), 60.0) for x in (-24, 0, 24)], 30.0),
    "monjali": ("MonumenJogja", monjali, lambda: [around(41, 41, 0), around(25, 10, 6), around(10, 25, 6), around(19, 19, 6), around(14, 14, 14), around(7, 7, 24)],
                lambda: [(p, 190.0) for p in ring(32, 32, 10, 1.2)], 30.0),
    "al_akbar": ("AlAkbar", al_akbar, lambda: [around(108, 88, 0), around(78, 36, 9), around(46, 51, 14), around(34, 34, 30), around(9, 5, 17, 0, 51), around(9, 5, 6, -86, -42), around(5, 18, 6, -97, -57), around(4.2, 4.2, 99, -101, -79)],
                 lambda: [(p, 260.0) for p in ring(88, 62, 12, 0.8)] + [(p, 420.0) for p in ring(42, 42, 8, 14.8)] + [((-101 + x, -79 + y, 0.8), 300.0) for x, y in ((8, 0), (-6, 0), (0, 9), (0, -8))], 50.0),
    "al_jabbar": ("AlJabbar", al_jabbar, lambda: [around(94, 94, 0), around(53, 53, 2.6), around(46, 46, 9), around(36, 36, 20), around(18, 18, 34)] + [around(3, 3, 90, x * 87, y * 87) for x in (-1, 1) for y in (-1, 1)],
                  lambda: [((s * u * 1.0, k * 56.5, 2.2), 130.0) for s in (-1, 1) for u in (12, 36) for k in (-1, 1)] + [((k * 56.5, s * u * 1.0, 2.2), 130.0) for s in (-1, 1) for u in (12, 36) for k in (-1, 1)] + [((x * 87 + o, y * 87 + e, 0.8), 260.0) for x in (-1, 1) for y in (-1, 1) for o, e in ((-6 * x, 0), (0, -6 * y))], 40.0),
    "stadium": ("JakartaStadium", stadium, lambda: [around(142, 152, 0), around(118, 104, 47), around(92, 128, 47), around(125, 70, 47), around(60, 60, 68)],
                lambda: [((137 * 1.02 * math.cos(math.pi * i / 8) * 0.98, 147 * 1.0 * math.sin(math.pi * i / 8), 0.8), 700.0) for i in range(16)], 40.0),
    "dirgantara": ("AirmanStatue", dirgantara, lambda: [around(3.5, 3.5, 0), around(1.75, 2.6, 27, 0, 0.5)],
                   lambda: [(p, 260.0) for p in ring(3.3, 3.3, 4, 0.5)] + [((0, 5.4, 26.0), 40.0), ((0, -3.6, 26.0), 40.0)], 14.0),
    "ampera": ("AmperaBridge", ampera, lambda: bridge_solids("ampera"),
               lambda: [((x * 9, y + o, 1.6), 210.0) for x in (-1, 1) for y in (-37.5, 37.5) for o in (-9, 9)] + [((x * 24, y, -8), 160.0) for x in (-1, 1) for y in (-37.5, 37.5)], 40.0),
    "suramadu": ("SuramaduBridge", suramadu, lambda: bridge_solids("suramadu"),
                 lambda: [((x * 25, y + o, -4.0), 900.0) for x in (-1, 1) for y in (-217, 217) for o in (-14, 14)], 60.0),
}


def build(file, quick):
    name, model, solid, lamps, reach = ALL[file]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    material = [bpy.data.materials.new("landmark")]
    make_siger.lamps = lamps
    for end, detail in (("", 2), ("_mid", 1), ("_far", 0)):
        b = model(detail)
        if quick:
            b.light = [0.0] * len(b.points)
        else:
            sky_seen([b], 40, reach, 0.45)
            make_siger.flood([b])
        finish(b, name + end, material)
    b = boxes(*solid())()
    b.light = [0.0] * len(b.points)
    finish(b, name + "_solid", material)
    out = OUT.parent / "landmarks"
    bpy.ops.export_scene.gltf(filepath=str(out / f"{file}.glb"), export_yup=True, export_normals=True,
                              export_vertex_color="ACTIVE", export_materials="EXPORT", export_animations=False)


if __name__ == "__main__":
    names = [a for a in sys.argv[1:] if not a.startswith("--")]
    for file in names or ALL:
        build(file, "--quick" in sys.argv)
