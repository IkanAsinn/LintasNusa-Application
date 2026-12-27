"""Models the landmark Menara Siger on its hill at Bakauheni.

usage: python tools/assets/make_siger.py   (needs the bpy module)
Writes godot/assets/landmarks/siger_tower.glb. x is right, y is the front, z up;
the paving around the tower is at 0.

Published facts: 32 m high, 50 by 11 m, six storeys, nine cones in a row that
make the crown of a Lampung bride, painted yellow and red with patterns of tapis
cloth, and a parasol of white, yellow and red on top. The rest, among it the
terraces and the floodlights, is a guess that fits them.

Four meshes: SigerTower, SigerTower_mid and SigerTower_far are drawn near, from
some hundred metres and from kilometres away; SigerTower_solid stops people.
Codes of the surfaces are those of make_buildings.py, except that the part of
UV2.x behind the layer says how much light of the floodlights arrives.
"""

import math

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

from make_buildings import CONCRETE, GLASS, LAMP, OUT, PLASTER, SHEET, TILE, Model, norm

GOLD, PALE, RED = (0.88, 0.62, 0.16), (0.94, 0.79, 0.40), (0.60, 0.09, 0.07)
CREAM, PAVED, STONE = (0.90, 0.84, 0.70), (0.66, 0.62, 0.56), (0.58, 0.55, 0.50)
WHITE, DARK = (0.95, 0.94, 0.90), (0.10, 0.09, 0.08)

# The terraces: height, half length and half depth.
PLAZA = (17.0, 29.5)
LOW, HIGH = 3.6, 7.2
LOW_HALF, HIGH_HALF = (25.0, 5.5), (23.6, 4.7)
# The nine cones from the middle outwards: where, top above the terrace, half
# width, half depth and how far the tip leans out.
CONES = [(0.0, 20.0, 3.7, 4.1, 0.0), (5.0, 17.3, 3.35, 3.8, 0.5), (9.9, 14.4, 3.1, 3.5, 1.2),
         (14.4, 11.6, 2.8, 3.1, 2.0), (18.6, 9.0, 2.5, 2.7, 2.9)]
TOP = HIGH + CONES[0][1]


def cones():
    for k, (x, top, wide, deep, lean) in enumerate(CONES):
        for side in (1,) if k == 0 else (1, -1):
            yield side * x, top, wide, deep, side * lean


def swell(t):
    """Radius of a cone at the share t of its height: a flame, not a funnel."""
    return (1 - t) ** 0.62 * (1 + 0.42 * math.sin(math.pi * min(t * 1.25, 1)) * (1 - t)) * (1 - 0.25 * t)


def cone_point(cone, t, turn, out=0.0):
    """On the skin of a cone; `turn` counts from the front."""
    x, top, wide, deep, lean = cone
    r = swell(t)
    c, s = math.cos(turn), math.sin(turn)
    way = norm((s / max(wide, 0.1), c / max(deep, 0.1), 0))
    return np.array((x + s * wide * r + lean * t**2.2, c * deep * r, HIGH + top * t)) + way * out


def skin(b, cone, sides, rows, tint, flutes=0.0):
    turn = lambda i: 2 * math.pi * i / sides
    out = lambda i: flutes if i % 2 else 0.0
    for a, c in zip(rows, rows[1:]):
        for i in range(sides):
            q = [cone_point(cone, t, turn(j), out(j) * (1 - t)) for t, j in ((a, i + 1), (a, i), (c, i), (c, i + 1))]
            if c >= 1:
                q = [q[0], q[1], q[2]] if np.linalg.norm(np.subtract(q[2], q[3])) < 1e-6 else q
            shade = tint if not callable(tint) else tint((a + c) / 2, i)
            polygon(b, q, PLASTER, shade)


def polygon(b, q, layer, tint, kind=0):
    """Two triangles where four corners do not lie in one plane."""
    q = [np.array(p, float) for p in q]
    clean = [p for i, p in enumerate(q) if np.linalg.norm(p - q[i - 1]) > 1e-4]
    if len(clean) < 3:
        return
    if len(clean) == 4:
        n = np.cross(clean[1] - clean[0], clean[2] - clean[0])
        if abs(np.dot(n, clean[3] - clean[0])) > 1e-3 * np.linalg.norm(n):
            b.polygon(clean[:3], layer, tint, kind)
            b.polygon([clean[0], clean[2], clean[3]], layer, tint, kind)
            return
    b.polygon(clean, layer, tint, kind)


def leaf(b, cone, middle, wide, low, high, out, rim, tint, rows=12, kind=0):
    """A pointed panel bent over the skin of a cone, with a golden rim."""
    ts = np.linspace(low, high, rows + 1)

    def half(t):
        s = (t - low) / (high - low)
        return wide * (min(1.0, 0.72 + 1.1 * s) if s < 0.25 else 1.0) * max(1 - max(s - 0.45, 0) / 0.55, 0) ** 0.75

    for t0, t1 in zip(ts, ts[1:]):
        h0, h1 = half(t0), half(t1)
        p = lambda t, a, o: cone_point(cone, t, middle + a, o)
        # In pieces around the cone, or its skin would come through.
        for k in range(4):
            u, v = 1 - k / 2, 0.5 - k / 2
            polygon(b, [p(t0, u * h0, out), p(t0, v * h0, out), p(t1, v * h1, out), p(t1, u * h1, out)], PLASTER, tint, kind)
        for s in (-1, 1):
            q = [p(t0, s * h0, out + 0.10), p(t0, s * (h0 + rim), out + 0.10), p(t1, s * (h1 + rim), out + 0.10), p(t1, s * h1, out + 0.10)]
            polygon(b, q[::-s], PLASTER, PALE)
            heart = p(t0, s * (h0 + rim / 2), out)
            for e in (h0, h1), (h0 + rim, h1 + rim):
                q = [p(t0, s * e[0], out - 0.12), p(t1, s * e[1], out - 0.12), p(t1, s * e[1], out + 0.10), p(t0, s * e[0], out + 0.10)]
                away = np.cross(q[1] - q[0], q[2] - q[0]) @ (q[0] - heart) > 0
                polygon(b, q if away else q[::-1], PLASTER, GOLD)


def windows(b, cone, middle, t0, t1, half, out):
    """Slit of glass in a panel."""
    p = lambda t, a, o: cone_point(cone, t, middle + a, o)
    for l, r in ((half, 0), (0, -half)):
        polygon(b, [p(t0, l, out), p(t0, r, out), p(t1, r, out), p(t1, l, out)], PLASTER, (0.10, 0.12, 0.13), GLASS)
    for a in (-half, half):
        polygon(b, [p(t0, a + 0.02, out + 0.05), p(t0, a - 0.02, out + 0.05), p(t1, a - 0.02, out + 0.05), p(t1, a + 0.02, out + 0.05)], PLASTER, PALE)


def shoots(b, a, c, low, high, count, tint, out=0.05, under=None):
    """Pucuk rebung: the row of triangles of tapis cloth, along a wall from a to
    c, seen from outside with a on the left."""
    a, c = np.array(a, float), np.array(c, float)
    n = norm(np.cross(c - a, (0, 0, 1))) * out
    if under:
        q = [a + (0, 0, low), c + (0, 0, low), c + (0, 0, high), a + (0, 0, high)]
        b.polygon([p + n * 0.5 for p in q], PLASTER, under)
    for i in range(count):
        p, q = a + (c - a) * i / count, a + (c - a) * (i + 1) / count
        m = (p + q) / 2
        b.polygon([p + n + (0, 0, low), q + n + (0, 0, low), m + n + (0, 0, high)], PLASTER, tint)


def ring_of(half, z=0.0):
    x, y = half
    # Counterclockwise from above: front, left, back, right, each seen from outside.
    corners = [(x, y), (-x, y), (-x, -y), (x, -y)]
    return [((*corners[i], z), (*corners[(i + 1) % 4], z)) for i in range(4)]


def railing(b, half, z, gap=None, fine=True):
    """Balustrade of posts and two bars. `gap` leaves the stairs open."""
    for k, (a, c) in enumerate(ring_of(half, z)):
        a, c = np.array(a), np.array(c)
        length = np.linalg.norm(c - a)
        u = (c - a) / length
        pieces = [(0, length)]
        if gap and k % 2 == 0:
            pieces = [(0, length / 2 - gap), (length / 2 + gap, length)]
        for s0, s1 in pieces:
            for low, high, thick, tint in ((0.0, 0.16, 0.12, CREAM), (0.92, 1.06, 0.11, GOLD)):
                bar(b, a + u * s0, a + u * s1, low, high, thick, tint)
            n = max(int((s1 - s0) / (1.1 if fine else 3.0)), 1)
            # The next side begins with the post in the corner.
            for i in range(n + (s1 < length)):
                p = a + u * (s0 + (s1 - s0) * i / n)
                w = 0.09 if i % 4 else 0.15
                b.box((p[0] - w, p[1] - w, z), (p[0] + w, p[1] + w, z + (0.92 if i % 4 else 1.25)), PLASTER, RED if i % 4 else PALE)


def bar(b, a, c, low, high, thick, tint, layer=PLASTER, kind=0):
    p, q = np.minimum(a, c), np.maximum(a, c)
    along = q - p > 0.5
    pad = np.where(along, 0, thick)
    b.box((p[0] - pad[0], p[1] - pad[1], a[2] + low), (q[0] + pad[0], q[1] + pad[1], a[2] + high), layer, tint, kind)


def arcade(b, half, z0, z1, bays, glass=True):
    """Outer wall of a storey: pointed arches between pillars on all sides."""
    for k, (a, c) in enumerate(ring_of(half)):
        a, c = np.array(a, float), np.array(c, float)
        n = bays if k % 2 == 0 else max(round(bays * half[1] / half[0]), 2)
        u = (c - a) / n
        long = np.linalg.norm(u)
        out = norm(np.cross(u, (0, 0, 1)))
        up = lambda p, z, o=0.0: p + out * o + np.array((0, 0, z))
        for i in range(n):
            l, r = a + u * i, a + u * (i + 1)
            pillar = 0.17
            p0, p1 = l + u * pillar, r - u * pillar
            spring, tip = z0 + (z1 - z0) * 0.52, z0 + (z1 - z0) * 0.84
            m = (p0 + p1) / 2
            # An ogee from the pillar to the point of the arch.
            curve = [(0.0, 0.0), (0.05, 0.35), (0.22, 0.62), (0.40, 0.78), (0.5, 1.0)]
            left = [p0 + (p1 - p0) * s for s, _ in curve]
            right = [p1 + (p0 - p1) * s for s, _ in curve]
            rise = [spring + (tip - spring) * h for _, h in curve]
            for side in ((l, p0), (p1, r)):
                b.polygon([up(side[0], z0), up(side[1], z0), up(side[1], z1), up(side[0], z1)], PLASTER, CREAM)
            for line, flip in ((left, 1), (right, -1)):
                for (s0, h0), (s1, h1) in zip(zip(line, rise), zip(line[1:], rise[1:])):
                    q = [up(s0, h0), up(s1, h1), up(s1, z1), up(s0, z1)]
                    b.polygon(q[::flip], PLASTER, CREAM)
                    rim = [up(s0, h0, 0.05), up(s1, h1, 0.05), up(s1, h1 + 0.16, 0.05), up(s0, h0 + 0.16, 0.05)]
                    b.polygon(rim[::flip], PLASTER, GOLD)
                    deep = [up(s0, h0, -0.45), up(s1, h1, -0.45), up(s1, h1), up(s0, h0)]
                    b.polygon(deep[::flip], PLASTER, CREAM)
            for p, flip in ((p0, 1), (p1, -1)):
                b.polygon([up(p, z0), up(p, z0, -0.45), up(p, spring, -0.45), up(p, spring)][::flip], PLASTER, CREAM)
            # Glass behind the arch, and in every third one a door.
            b.polygon([up(p0, z0, -0.45), up(p1, z0, -0.45), up(p1, tip, -0.45), up(p0, tip, -0.45)], PLASTER, (0.10, 0.12, 0.13), GLASS)
            for s in (1 / 3, 2 / 3):
                q = p0 + (p1 - p0) * s
                w = norm(u) * 0.035
                b.polygon([up(q - w, z0, -0.41), up(q + w, z0, -0.41), up(q + w, tip - 0.35, -0.41), up(q - w, tip - 0.35, -0.41)], PLASTER, GOLD)
            # Pillars stand out, in red with a golden head.
            for p in ((l, l + u * 0.07), (r - u * 0.07, r)):
                b.polygon([up(p[0], z0, 0.07), up(p[1], z0, 0.07), up(p[1], z1 - 0.5, 0.07), up(p[0], z1 - 0.5, 0.07)], PLASTER, RED)
        shoots(b, up(a, 0), up(c, 0), z1 - 0.42, z1 - 0.02, round(n * long / 0.42), RED, 0.09, PALE)


def slab(b, half, z, thick, over, tint=GOLD):
    x, y = half[0] + over, half[1] + over
    b.box((-x, -y, z - thick), (x, y, z), PLASTER, tint)
    b.polygon([(-x + 0.1, -y + 0.1, z + 0.01), (x - 0.1, -y + 0.1, z + 0.01), (x - 0.1, y - 0.1, z + 0.01), (-x + 0.1, y - 0.1, z + 0.01)], CONCRETE, (0.76, 0.70, 0.62), TILE)


def stairs(b, side, from_z, y0, half, steps, run):
    """Up to a terrace, in the middle of a long side."""
    for i in range(steps):
        z = from_z * (steps - i) / steps
        near, far = side * (y0 + i * run), side * (y0 + (i + 1) * run)
        b.box((-half, min(near, far), z - from_z / steps - 0.02), (half, max(near, far), z), CONCRETE, (0.78, 0.74, 0.68))
    for x in (-half - 0.16, half + 0.16):
        end = y0 + steps * run
        top, foot = np.array((x, side * y0, from_z)), np.array((x, side * end, 0.0))
        for dx in (-0.16, 0.16):
            q = [top + (dx, 0, 0.95), foot + (dx, 0, 0.95), foot + (dx, 0, 0), top + (dx, 0, -from_z)]
            polygon(b, q[::-1] if (dx > 0) == (side > 0) else q, PLASTER, CREAM)
        q = [top + (-0.16, 0, 0.95), top + (0.16, 0, 0.95), foot + (0.16, 0, 0.95), foot + (-0.16, 0, 0.95)]
        polygon(b, q if side > 0 else q[::-1], PLASTER, GOLD)
        low, high = sorted((side * end, side * (end + 0.5)))
        b.box((x - 0.3, low, 0), (x + 0.3, high, 1.5), PLASTER, RED)
        b.box((x - 0.36, low - 0.06, 1.5), (x + 0.36, high + 0.06, 1.68), PLASTER, GOLD)


def parasol(b, x, z, sides, fine):
    """Payung agung: three tiers, white above yellow above red, to 32 m."""
    b.tube([(x, 0, z - 1.0), (x, 0, 31.4)], [0.16, 0.09], 8 if fine else 4, PLASTER, GOLD)
    for tint, low, r in ((RED, 28.2, 1.9), (GOLD, 29.35, 1.45), (WHITE, 30.4, 1.0)):
        ring = lambda q, h: [(x + q * math.cos(2 * math.pi * i / sides), q * math.sin(2 * math.pi * i / sides), h) for i in range(sides)]
        rim, waist = ring(r, low), ring(r * 0.55, low + r * 0.34)
        hem, tip = ring(r * 0.99, low - 0.24), (x, 0, low + r * 0.52)
        for i in range(sides):
            j = (i + 1) % sides
            polygon(b, [rim[i], rim[j], waist[j], waist[i]], PLASTER, tint)
            b.polygon([waist[i], waist[j], tip], PLASTER, tint)
            for q in ([hem[i], hem[j], rim[j], rim[i]], [rim[i], rim[j], hem[j], hem[i]]):
                polygon(b, q, PLASTER, PALE if tint != GOLD else RED)
            b.polygon([rim[j], rim[i], tip], PLASTER, tuple(0.7 * c for c in tint))
    b.tube([(x, 0, 31.3), (x, 0, 31.55), (x, 0, 32.0)], [0.10, 0.17, 0.02], 8 if fine else 4, PLASTER, PALE)


def plaza(b, fine):
    """Paving on a retaining wall: the ground around falls away."""
    wide, long = PLAZA
    b.box((-long, -wide, -9.0), (long, wide, 0.0), CONCRETE, STONE)
    b.polygon([(-long, -wide, 0.01), (long, -wide, 0.01), (long, wide, 0.01), (-long, wide, 0.01)], CONCRETE, PAVED)
    if not fine:
        return
    # Bands of red stone in the paving.
    for x in range(-28, 29, 8):
        for low, high in ((-wide + 1, -7.6), (7.6, wide - 1)):
            b.polygon([(x - 0.3, low, 0.02), (x + 0.3, low, 0.02), (x + 0.3, high, 0.02), (x - 0.3, high, 0.02)], CONCRETE, (0.52, 0.30, 0.25))
    for y in (-12.0, 12.0):
        b.polygon([(-long + 1, y - 0.3, 0.022), (long - 1, y - 0.3, 0.022), (long - 1, y + 0.3, 0.022), (-long + 1, y + 0.3, 0.022)], CONCRETE, (0.52, 0.30, 0.25))
    # The way up from the main road arrives at the left end.
    for k, (a, c) in enumerate(ring_of((long - 0.35, wide - 0.35))):
        a, c = np.array(a), np.array(c)
        u = norm(c - a)
        length = np.linalg.norm(c - a)
        pieces = [(0, length / 2 - 5), (length / 2 + 5, length)] if k == 1 else [(0, length)]
        for s0, s1 in pieces:
            bar(b, a + u * s0, a + u * s1, 0.0, 0.62, 0.17, CREAM)
            bar(b, a + u * s0, a + u * s1, 0.62, 0.74, 0.23, GOLD)
            count = max(int((s1 - s0) / 5.8), 1)
            for i in range(count + (s1 < length)):
                p = a + u * (s0 + (s1 - s0) * i / count)
                b.box((p[0] - 0.3, p[1] - 0.3, 0), (p[0] + 0.3, p[1] + 0.3, 1.05), PLASTER, RED)
                b.box((p[0] - 0.36, p[1] - 0.36, 1.05), (p[0] + 0.36, p[1] + 0.36, 1.17), PLASTER, GOLD)
                if i % 2 == 0:
                    b.box((p[0] - 0.13, p[1] - 0.13, 1.17), (p[0] + 0.13, p[1] + 0.13, 1.47), PLASTER, (1.0, 0.86, 0.62), LAMP)


def lamps():
    """Floodlights on the paving and on the terraces: place and strength."""
    out = []
    for side in (-1, 1):
        for x in np.linspace(-24, 24, 7):
            out.append(((x, side * 11.5, 0.5), 95.0))
        for x in (-21.0, -16.4, -12.1, -7.4, -2.5, 2.5, 7.4, 12.1, 16.4, 21.0):
            out.append(((x, side * 5.1, HIGH + 0.25), 16.0))
    out += [((x, 0.0, 0.5), 60.0) for x in (-31.0 + 3, 28.0)]
    return out


def flood(parts, share=1.0):
    """Bakes the light of the lamps at each corner, shadows included. Returns it
    in the order of the points."""
    points = [p for m in parts for p in m.points]
    faces, base = [], 0
    for m in parts:
        faces += [tuple(i + base for i in f) for f in m.faces]
        base += len(m.points)
    tree = BVHTree.FromPolygons(points, faces, epsilon=0.0)
    sources = [(np.array(p), power) for p, power in lamps()]
    for m in parts:
        m.light = [0.0] * len(m.points)
        for f in m.faces:
            c = np.array([m.points[i] for i in f])
            n = norm(np.cross(c[1] - c[0], c[2] - c[0]))
            for i, corner in zip(f, c):
                start = corner + (c.mean(0) - corner) * 0.12 + n * 0.03
                total = 0.10
                for p, power in sources:
                    way = p - start
                    d = np.linalg.norm(way)
                    facing = np.dot(n, way) / d
                    if facing <= 0 or power * facing / (d * d) < 0.004:
                        continue
                    if tree.ray_cast(Vector(start), Vector(way / d), d - 0.05)[0] is None:
                        total += power * facing / (d * d + 6.0)
                m.light[i] = 1 - math.exp(-total * share)


def sky(parts, rays=64, reach=40.0, bounce=0.45):
    from make_buildings import sky_seen
    sky_seen(parts, rays, reach, bounce)


def tower():
    b = Model()
    plaza(b, True)
    # Two storeys below the crown.
    arcade(b, LOW_HALF, 0.0, LOW - 0.25, 18)
    slab(b, LOW_HALF, LOW, 0.25, 0.35)
    railing(b, (LOW_HALF[0] + 0.15, LOW_HALF[1] + 0.15), LOW, 2.2)
    inner = (HIGH_HALF[0], HIGH_HALF[1] - 0.6)
    arcade(b, inner, LOW, HIGH - 0.25, 16)
    slab(b, inner, HIGH, 0.25, 0.9)
    railing(b, (inner[0] + 0.7, inner[1] + 0.7), HIGH)
    for side in (-1, 1):
        stairs(b, side, LOW, LOW_HALF[1] + 0.35, 2.0, 20, 0.29)
    for cone in cones():
        big = cone[1] / CONES[0][1]
        rows = [0, *np.linspace(0.05, 0.90, 15), 0.95, 0.985, 1.0]
        skin(b, cone, 28, rows, GOLD, 0.10)
        # Belts, as on the crown.
        for t, out in ((0.0, 0.30), (0.045, 0.16), (0.12, 0.13)):
            belt(b, cone, t, 0.028 / big, out, RED if out > 0.2 else PALE, 28)
        points_on(b, cone, 0.125, 0.185, 0.14, RED, 20)
        for middle in (0.0, math.pi):
            leaf(b, cone, middle, 0.62, 0.20, 0.80, 0.22, 0.085, RED)
            for t0, t1, half in ((0.24, 0.36, 0.17), (0.40, 0.51, 0.13), (0.55, 0.63, 0.085)):
                if t1 < 0.6 or big > 0.6:
                    windows(b, cone, middle, t0, t1, half, 0.33)
            # Studs of the crown up the edge of the panel.
            for s in (-1, 1):
                for t in np.linspace(0.24, 0.52, 6):
                    p = cone_point(cone, t, middle + s * 0.83, 0.16)
                    ball(b, p, 0.17 * (0.6 + 0.4 * big), PALE)
        for middle in (math.pi / 2, -math.pi / 2):
            leaf(b, cone, middle, 0.40, 0.22, 0.66, 0.18, 0.08, RED, 8)
        tip = cone_point(cone, 1.0, 0)
        if cone[0]:
            finial(b, tip, 0.55 + 0.45 * big, np.sign(cone[0]))
    curls(b, True)
    parasol(b, 0.0, TOP, 16, True)
    for p, _ in lamps():
        b.box((p[0] - 0.22, p[1] - 0.16, p[2] - 0.45), (p[0] + 0.22, p[1] + 0.16, p[2] - 0.08), PLASTER, DARK, SHEET)
    return b


def belt(b, cone, t, height, out, tint, sides):
    for i in range(sides):
        a, c = 2 * math.pi * i / sides, 2 * math.pi * (i + 1) / sides
        p = lambda turn, s, o: cone_point(cone, t + s * height, turn, o)
        polygon(b, [p(c, 0, out), p(a, 0, out), p(a, 1, out), p(c, 1, out)], PLASTER, tint)
        polygon(b, [p(c, 1, out), p(a, 1, out), p(a, 1, 0), p(c, 1, 0)], PLASTER, tint)
        if t > 0:
            polygon(b, [p(a, 0, out), p(c, 0, out), p(c, 0, 0), p(a, 0, 0)], PLASTER, tint)


def points_on(b, cone, low, high, out, tint, count):
    """The triangles of tapis cloth around a cone."""
    for i in range(count):
        a, c = 2 * math.pi * i / count, 2 * math.pi * (i + 1) / count
        q = [cone_point(cone, low, c, out), cone_point(cone, low, a, out), cone_point(cone, high, (a + c) / 2, out)]
        polygon(b, q, PLASTER, tint)


def ball(b, p, r, tint):
    x, y, z = p
    b.tube([(x, y, z - r), (x, y, z - r * 0.5), (x, y, z + r * 0.5), (x, y, z + r)], [0.01, r * 0.87, r * 0.87, 0.01], 6, PLASTER, tint)


def finial(b, tip, size, side):
    x, y, z = tip
    path = [(0, -0.5), (0, 0.0), (0.02, 0.22), (0.06, 0.42), (0.12, 0.72), (0.26, 1.35)]
    b.tube([(x + side * a * size, y, z + h * size) for a, h in path], [r * size for r in (0.34, 0.24, 0.32, 0.20, 0.13, 0.015)], 8, PLASTER, PALE)


def curls(b, fine):
    """The crown ends on both sides in a wing that turns up."""
    n = 9 if fine else 4
    for side in (-1, 1):
        path = [(22.0 + 3.1 * math.sin(t * 1.9), HIGH + 0.1 + 6.4 * t ** 1.5) for t in np.linspace(0, 1, n + 1)]
        wide = [1.7 * (1 - t) ** 0.7 + 0.04 for t in np.linspace(0, 1, n + 1)]
        for (p, w), (q, v) in zip(zip(path, wide), zip(path[1:], wide[1:])):
            for front in (-1, 1):
                a = [(side * p[0] - side * w * 0.6, front * w, p[1]), (side * p[0] + side * w * 0.6, front * w * 0.5, p[1])]
                c = [(side * q[0] - side * v * 0.6, front * v, q[1]), (side * q[0] + side * v * 0.6, front * v * 0.5, q[1])]
                f = [a[0], a[1], c[1], c[0]]
                polygon(b, f[::-1] if side * front > 0 else f, PLASTER, GOLD)
            a = [(side * p[0] + side * w * 0.6, s * w * 0.5, p[1]) for s in (-1, 1)]
            c = [(side * q[0] + side * v * 0.6, s * v * 0.5, q[1]) for s in (-1, 1)]
            f = [a[0], a[1], c[1], c[0]]
            polygon(b, f if side > 0 else f[::-1], PLASTER, RED)
            a = [(side * p[0] - side * w * 0.6, s * w, p[1]) for s in (-1, 1)]
            c = [(side * q[0] - side * v * 0.6, s * v, q[1]) for s in (-1, 1)]
            f = [a[1], a[0], c[0], c[1]]
            polygon(b, f if side > 0 else f[::-1], PLASTER, PALE)


def body(b, half, z0, z1, tint, dark):
    """A storey as a box with a dark band for its arches."""
    b.box((-half[0], -half[1], z0), (half[0], half[1], z1), PLASTER, tint)
    for a, c in ring_of(half):
        a, c = np.array(a), np.array(c)
        o = norm(np.cross(c - a, (0, 0, 1))) * 0.06
        n = max(round(np.linalg.norm(c - a) / 5.5), 1) if dark else 0
        for i in range(n):
            p, q = a + (c - a) * (i + 0.14) / n, a + (c - a) * (i + 0.86) / n
            b.polygon([p + o + (0, 0, z0 + 0.1), q + o + (0, 0, z0 + 0.1), q + o + (0, 0, z1 - 1.0), p + o + (0, 0, z1 - 1.0)], PLASTER, (0.10, 0.12, 0.13), GLASS)


def tower_mid():
    """For some hundred metres: the same outline, no bars, studs or stairs."""
    b = Model()
    plaza(b, False)
    body(b, LOW_HALF, 0.0, LOW - 0.25, CREAM, True)
    b.box((-LOW_HALF[0] - 0.35, -LOW_HALF[1] - 0.35, LOW - 0.25), (LOW_HALF[0] + 0.35, LOW_HALF[1] + 0.35, LOW + 0.35), PLASTER, GOLD)
    inner = (HIGH_HALF[0], HIGH_HALF[1] - 0.6)
    body(b, inner, LOW + 0.3, HIGH - 0.25, CREAM, True)
    b.box((-inner[0] - 0.9, -inner[1] - 0.9, HIGH - 0.25), (inner[0] + 0.9, inner[1] + 0.9, HIGH + 0.35), PLASTER, GOLD)
    for side in (-1, 1):
        top, end = side * (LOW_HALF[1] + 0.3), side * (LOW_HALF[1] + 6.2)
        q = [(-2.2, top, LOW), (2.2, top, LOW), (2.2, end, 0), (-2.2, end, 0)]
        b.polygon(q if side > 0 else q[::-1], CONCRETE, (0.78, 0.74, 0.68))
    for cone in cones():
        skin(b, cone, 12, [0, 0.12, 0.3, 0.5, 0.7, 0.88, 1.0], lambda t, i: RED if t < 0.1 else GOLD)
        for middle in (0.0, math.pi):
            blade(b, cone, middle, 0.62, [0.20, 0.35, 0.5, 0.66, 0.82], 0.30)
        for middle in (math.pi / 2, -math.pi / 2):
            blade(b, cone, middle, 0.40, [0.22, 0.44, 0.66], 0.30)
        tip = cone_point(cone, 1.0, 0)
        if cone[0]:
            lean = np.sign(cone[0]) * 0.2
            b.tube([tip - (0, 0, 0.4), tip + (lean, 0, 1.1)], [0.2, 0.02], 4, PLASTER, PALE)
    curls(b, False)
    parasol(b, 0.0, TOP, 8, False)
    return b


def blade(b, cone, middle, wide, ts, out):
    half = [wide * w for w in (0.85, 1.0, 0.9, 0.55, 0.0)[-len(ts):]]
    for (t0, h0), (t1, h1) in zip(zip(ts, half), zip(ts[1:], half[1:])):
        p = lambda t, a: cone_point(cone, t, middle + a, out)
        for l, r in ((1, 0), (0, -1)):
            polygon(b, [p(t0, l * h0), p(t0, r * h0), p(t1, r * h1), p(t1, l * h1)], PLASTER, RED)


def tower_far():
    """For kilometres: boxes and nine spikes."""
    b = Model()
    b.box((-PLAZA[1], -PLAZA[0], -9), (PLAZA[1], PLAZA[0], 0), CONCRETE, STONE)
    b.box((-LOW_HALF[0], -LOW_HALF[1], 0), (LOW_HALF[0], LOW_HALF[1], LOW + 0.3), PLASTER, tuple(0.75 * c for c in CREAM))
    b.box((-HIGH_HALF[0], -HIGH_HALF[1], LOW + 0.3), (HIGH_HALF[0], HIGH_HALF[1], HIGH + 0.2), PLASTER, tuple(0.85 * c for c in GOLD))
    for cone in cones():
        skin(b, cone, 6, [0, 0.35, 0.72, 1.0], GOLD)
        for middle in (0.0, math.pi):
            blade(b, cone, middle, 0.62, [0.18, 0.5, 0.84], 0.55)
    curls(b, False)
    b.tube([(0, 0, TOP - 1), (0, 0, 28.2)], [0.2, 0.2], 3, PLASTER, GOLD)
    b.tube([(0, 0, 28.0), (0, 0, 29.3), (0, 0, 30.3), (0, 0, 32.0)], [1.9, 1.3, 0.8, 0.05], 5, PLASTER, PALE)
    return b


def tower_solid():
    """What people and cars run into. The terraces can be walked on."""
    b = Model()
    b.box((-PLAZA[1], -PLAZA[0], -9), (PLAZA[1], PLAZA[0], 0), CONCRETE)
    wide, long = PLAZA
    for q in (((-long, -wide), (long, -wide + 0.5)), ((-long, wide - 0.5), (long, wide)), ((long - 0.5, -wide), (long, wide)),
              ((-long, -wide), (-long + 0.5, -5)), ((-long, 5), (-long + 0.5, wide))):
        b.box((*q[0], 0), (*q[1], 0.74), CONCRETE)
    b.box((-LOW_HALF[0] - 0.35, -LOW_HALF[1] - 0.35, 0), (LOW_HALF[0] + 0.35, LOW_HALF[1] + 0.35, LOW), CONCRETE)
    inner = (HIGH_HALF[0], HIGH_HALF[1] - 0.6)
    b.box((-inner[0], -inner[1], LOW), (inner[0], inner[1], HIGH), CONCRETE)
    for side in (-1, 1):
        top, end = side * (LOW_HALF[1] + 0.3), side * (LOW_HALF[1] + 6.2)
        for x0, x1, up in ((-2.0, 2.0, 0.0), (-2.4, -2.0, 0.95), (2.0, 2.4, 0.95)):
            q = [(x0, top, LOW + up), (x1, top, LOW + up), (x1, end, up), (x0, end, up)]
            b.polygon(q if side > 0 else q[::-1], CONCRETE)
    for k, (a, c) in enumerate(ring_of((LOW_HALF[0] + 0.15, LOW_HALF[1] + 0.15), LOW)):
        a, c = np.array(a), np.array(c)
        for s0, s1 in ((0, 0.5 - 2.2 / 50.3), (0.5 + 2.2 / 50.3, 1)) if k % 2 == 0 else ((0, 1),):
            bar(b, a + (c - a) * s0, a + (c - a) * s1, 0, 1.05, 0.12, WHITE)
    return b


def finish(b, name, materials):
    # The part behind the layer is the light of the lamps.
    b.kinds = [((math.floor(u * 8) + 0.03 + 0.94 * l) / 8, v) for (u, v), l in zip(b.kinds, b.light)]
    o = b.make(name, *materials)
    print(f"{name}: {sum(len(p.vertices) - 2 for p in o.data.polygons)} triangles")


if __name__ == "__main__":
    out = OUT.parent / "landmarks"
    out.mkdir(parents=True, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    materials = [bpy.data.materials.new("landmark")]
    for name, model in {"SigerTower": tower, "SigerTower_mid": tower_mid, "SigerTower_far": tower_far, "SigerTower_solid": tower_solid}.items():
        built = model()
        if name.endswith("solid"):
            built.light = [0.0] * len(built.points)
        else:
            sky([built])
            flood([built])
        finish(built, name, materials)
    bpy.ops.export_scene.gltf(
        filepath=str(out / "siger_tower.glb"), export_yup=True, export_normals=True,
        export_vertex_color="ACTIVE", export_materials="EXPORT", export_animations=False,
    )
