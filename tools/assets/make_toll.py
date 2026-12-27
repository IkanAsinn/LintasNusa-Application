"""Models the parts of a toll plaza: an island with a booth, one without, a bay of
the roof, its end, a barrier and the light that shows which lane is open.

usage: python tools/assets/make_toll.py [--draft]   (needs the bpy module and Pillow)
Writes godot/assets/toll/toll.glb. The game puts the parts together, because every
plaza has its own number of lanes. Every part has its origin on the pavement, x to
the right of the driver, y up, -z where the traffic goes. An own design: no colours,
names or marks of a real operator.
"""

import math
import pathlib
import sys

import numpy as np

from shipkit import *

DRAFT = "--draft" in sys.argv
FILE = pathlib.Path(__file__).resolve().parents[2] / "godot/assets/toll/toll.glb"

# Middle of one island to the middle of the next; `pitch_m` in road_defaults.toml.
PITCH = 5.1
HALF, FRONT, BACK, KERB = 1.0, 11.5, -10.0, 0.20
ROOF_LOW, ROOF_HIGH, ROOF_FRONT, ROOF_BACK = 5.45, 6.95, 6.75, -6.75
BOOTH, BARRIER = 0.4, -4.6
BRICK, SAND, CHARCOAL = (0.50, 0.17, 0.10), (0.86, 0.81, 0.70), (0.20, 0.21, 0.22)
CONCRETE = (0.66, 0.65, 0.62)

lamps = []


def island():
    """Kerb with a blunt nose towards the traffic."""
    b = Mesh()
    nose = [(HALF * math.sin(t), FRONT - 1.0 + math.cos(t)) for t in np.linspace(math.pi / 2, -math.pi / 2, 9)]
    ring = [(HALF, BACK), *nose, (-HALF, BACK)]
    b.poly([(x, KERB, z) for x, z in ring], CONCRETE, WALL, 0.35, (0, 1, 0))
    for (xa, za), (xb, zb) in zip(ring, ring[1:] + ring[:1]):
        out = ((za - zb), 0, (xb - xa))
        mid = np.array(((xa + xb) / 2, 0, (za + zb) / 2))
        if np.dot(out, mid - (0, 0, 0.5)) < 0:
            out = tuple(-v for v in out)
        size = math.hypot(xb - xa, zb - za)
        cuts = max(1, round(size / 3.0))
        for k in range(cuts):
            p = [(xa + (xb - xa) * t, za + (zb - za) * t) for t in (k / cuts, (k + 1) / cuts)]
            b.poly([(p[0][0], -0.45, p[0][1]), (p[1][0], -0.45, p[1][1]), (p[1][0], KERB, p[1][1]), (p[0][0], KERB, p[0][1])], YELLOW, HAZARD, 0.35, out)
    return b


def crash_block(b):
    """Rounded concrete block that stops who misses the lane."""
    z0, z1 = 7.6, 10.4
    ring = [(0.62, z0), *[(0.62 * math.sin(t), z1 - 0.62 + 0.62 * math.cos(t)) for t in np.linspace(math.pi / 2, -math.pi / 2, 9)], (-0.62, z0)]
    top = 1.05
    b.poly([(x, top, z) for x, z in ring], CONCRETE, WALL, 0.5, (0, 1, 0))
    for (xa, za), (xb, zb) in zip(ring, ring[1:] + ring[:1]):
        out = np.array(((xa + xb) / 2, 0, (za + zb) / 2 - 9.0))
        b.poly([(xa, KERB, za), (xb, KERB, zb), (xb, top, zb), (xa, top, za)], YELLOW, HAZARD, 0.35, out)
    # Lamps that blink to the traffic.
    for x in (-0.36, 0.36):
        b.disc((x, top + 0.13, z1 - 0.30), (0, 0, 1), 0.10, (1.0, 0.55, 0.08), BULB, 0.35, 14)
        b.box((x - 0.12, top, z1 - 0.40), (x + 0.12, top + 0.26, z1 - 0.305), DARK, PAINT, 0.2, bevel=0.02)


def bollards(b, spots):
    for x, z in spots:
        b.lathe((x, KERB, z), [(0.085, 0), (0.085, 0.86), (0.05, 0.94), (0, 0.96)], YELLOW, PAINT, 0.35, 12)
        for y in (0.42, 0.68):
            b.lathe((x, KERB + y, z), [(0.088, 0), (0.088, 0.11)], BLACK, PAINT, 0.2, 12)


def columns(b):
    for z in (3.6, -3.4):
        b.box((-0.19, KERB, z - 0.19), (0.19, ROOF_LOW + 0.5, z + 0.19), WHITE, PAINT, 0.25, bevel=0.03, step=1.5)
        b.box((-0.24, KERB, z - 0.24), (0.24, KERB + 1.15, z + 0.24), BRICK, PAINT, 0.3, bevel=0.04)
        b.box((-0.255, KERB + 1.15, z - 0.255), (0.255, KERB + 1.21, z + 0.255), SAND, PAINT, 0.1, bevel=0.01)


def booth(b, glass):
    """Its window looks to the lane on the left of the island."""
    y, w, d, h = KERB, 0.72, 1.45, 2.65
    x, z = 0.08, BOOTH
    ring = [(x - w, z + d), (x - w, z - d), (x + w, z - d), (x + w, z + d)]
    for p, q in zip(ring, ring[1:] + ring[:1]):
        a, c = np.array((p[0], 0, p[1]), float), np.array((q[0], 0, q[1]), float)
        size = np.linalg.norm(c - a)
        u = (c - a) / size
        n = np.cross(u, (0, 1.0, 0))
        if n @ ((a + c) / 2 - (x, 0, z)) < 0:
            n = -n
        flip = np.dot(np.cross(u, (0, 1, 0)), n) < 0
        at = lambda s, v, o=0.0: a + u * s + (0, v, 0) + n * o
        hole = (0.12, size - 0.12, y + 1.0, y + 2.25, 0.05)
        b.sheet(at, [0, size], [y, y + 0.32], CHARCOAL, PAINT, 0.35, look=n, flip=flip)
        b.sheet(at, [0, size], [y + 0.32, y + 0.92], BRICK, PAINT, 0.25, look=n, flip=flip)
        b.sheet(at, [0, size], [y + 0.92, y + h], SAND, PAINT, 0.2, [hole], look=n, flip=flip)
        b.room = BRIDGE
        b.sheet(lambda s, v: at(s, v, -0.06), [0, size], [y, y + h], (0.80, 0.79, 0.74), PANEL, 0, [hole], look=-n, flip=not flip)
        b.room = OPEN
        b.tunnel(hole, at, lambda s, v: at(s, v, -0.06), CHARCOAL, PAINT, 0.05)
        b.frame(hole, at, 0.045, 0.018, CHARCOAL, PAINT, 0.05, n)
        glass.poly([at(*q, -0.03) for q in outline(hole)], (0.85, 0.85, 0.85), out=n)
        if size > 2:
            # Two sliding halves.
            m = size / 2
            b.beam(at(m, y + 1.0), at(m, y + 2.25), 0.05, 0.05, CHARCOAL, PAINT, 0.05, up=u, bevel=0)
    b.room = BRIDGE
    b.box((x - w + 0.06, y, z - d + 0.06), (x + w - 0.06, y + 0.02, z + d - 0.06), (0.4, 0.42, 0.44), FLOOR)
    b.box((x - w + 0.06, y + 0.84, z - 1.0), (x - w + 0.52, y + 0.89, z + 1.0), TEAK, PANEL, bevel=0.01)
    b.box((x - w + 0.18, y + 0.94, z - 0.75), (x - w + 0.22, y + 1.26, z - 0.25), BLACK, PANEL)
    b.box((x - 0.02, y + 0.45, z - 0.25), (x + 0.42, y + 0.55, z + 0.22), DARK, VINYL, bevel=0.03)
    b.box((x + 0.38, y + 0.55, z - 0.25), (x + 0.44, y + 1.10, z + 0.22), DARK, VINYL, bevel=0.02)
    b.poly([(x - w + 0.06, y + h - 0.02, z - d + 0.06), (x + w - 0.06, y + h - 0.02, z - d + 0.06), (x + w - 0.06, y + h - 0.02, z + d - 0.06), (x - w + 0.06, y + h - 0.02, z + d - 0.06)], WHITE, PANEL, 0, (0, -1, 0))
    b.box((x - 0.1, y + h - 0.07, z - 0.5), (x + 0.1, y + h - 0.03, z + 0.5), WHITE, LAMP, 0.45)
    b.room = OPEN
    b.box((x - w - 0.16, y + h, z - d - 0.16), (x + w + 0.16, y + h + 0.15, z + d + 0.16), CHARCOAL, PAINT, 0.2, bevel=0.03)
    lamps.append((x, y + h - 0.35, z, 1.4, 4.0))
    # Air conditioner on the side of the oncoming traffic, a step and a rail.
    b.box((x - 0.35, y + 0.42, z - d - 0.32), (x + 0.35, y + 0.95, z - d), WHITE, PAINT, 0.35, bevel=0.03)
    b.disc((x - 0.08, y + 0.68, z - d - 0.322), (0, 0, -1), 0.21, DARK, RUBBER, 0, 16)


def reader(b):
    """Where a card is held against, and a small screen above it."""
    x, z = -0.72, 3.0
    b.box((x - 0.14, KERB, z - 0.11), (x + 0.14, KERB + 1.35, z + 0.11), CHARCOAL, PAINT, 0.2, bevel=0.025)
    b.box((x - 0.155, KERB + 0.86, z - 0.09), (x - 0.135, KERB + 1.10, z + 0.09), (0.94, 0.70, 0.15), GELCOAT, 0.0, bevel=0.005)
    b.box((x - 0.150, KERB + 1.14, z - 0.085), (x - 0.138, KERB + 1.29, z + 0.085), (0.35, 0.75, 0.95), LAMP, 0.25)
    b.lathe((x, KERB + 1.35, z), [(0.03, 0), (0.03, 0.5)], GREY, ZINC, 0.2, 8)
    b.box((x - 0.10, KERB + 1.85, z - 0.08), (x + 0.10, KERB + 1.98, z + 0.12), WHITE, PAINT, 0.1, bevel=0.02)


def barrier_post(b):
    x, z = -0.60, BARRIER
    b.box((x - 0.17, KERB, z + 0.10), (x + 0.19, KERB + 1.02, z + 0.50), BRICK, PAINT, 0.25, bevel=0.03)
    b.box((x - 0.19, KERB + 1.02, z + 0.08), (x + 0.21, KERB + 1.07, z + 0.52), CHARCOAL, PAINT, 0.1, bevel=0.015)
    b.tube([(x, KERB + 0.82, z + 0.13), (x, KERB + 0.82, z - 0.05)], 0.05, STEEL, ZINC, 0.1, 10)


def rail(b, x, z0, z1):
    b.railing([(x, KERB, z0), (x, KERB, z1)], 1.0, 1.4, (0.5,), color=SAND, r=0.024)


def bay():
    """One pitch of the roof with its middle above a lane."""
    b = Mesh()
    x0, x1 = -PITCH / 2, PITCH / 2
    b.patch((x0, ROOF_LOW, ROOF_BACK), (x1, ROOF_LOW, ROOF_BACK), (x1, ROOF_LOW, ROOF_FRONT), (x0, ROOF_LOW, ROOF_FRONT), (0.90, 0.89, 0.85), PANEL, 0, (0, -1, 0), 1.3)
    for z in np.arange(ROOF_BACK + 0.9, ROOF_FRONT, 1.18):
        b.beam((x0, ROOF_LOW - 0.02, z), (x1, ROOF_LOW - 0.02, z), 0.04, 0.05, (0.78, 0.77, 0.72), PAINT, 0.1, bevel=0, ends=False)
    # The sheets fall gently to both long sides.
    ridge = ROOF_HIGH + 0.10
    for z0, z1 in ((ROOF_BACK, 0.0), (0.0, ROOF_FRONT)):
        y0, y1 = (ridge - 0.45, ridge) if z0 < 0 else (ridge, ridge - 0.45)
        b.patch((x0, y0, z0), (x1, y0, z0), (x1, y1, z1), (x0, y1, z1), (0.55, 0.56, 0.55), SHEET, 0.4, (0, 1, 0), 2.6)
    for z, s in ((ROOF_FRONT, 1), (ROOF_BACK, -1)):
        o = z + s * 0.06
        b.patch((x0, ROOF_LOW - 0.12, o), (x1, ROOF_LOW - 0.12, o), (x1, ROOF_HIGH, o), (x0, ROOF_HIGH, o), CHARCOAL, PANEL, 0, (0, 0, s), 1.3)
        b.patch((x0, ROOF_HIGH, o), (x1, ROOF_HIGH, o), (x1, ROOF_HIGH, z - s * 0.2), (x0, ROOF_HIGH, z - s * 0.2), CHARCOAL, PAINT, 0.2, (0, 1, 0), 2.6)
        b.patch((x0, ROOF_HIGH, z - s * 0.2), (x1, ROOF_HIGH, z - s * 0.2), (x1, ROOF_LOW, z - s * 0.2), (x0, ROOF_LOW, z - s * 0.2), GREY, PAINT, 0.3, (0, 0, -s), 2.6)
        b.patch((x0, ROOF_LOW - 0.12, o), (x1, ROOF_LOW - 0.12, o), (x1, ROOF_LOW - 0.12, z - s * 0.12), (x0, ROOF_LOW - 0.12, z - s * 0.12), CHARCOAL, PANEL, 0, (0, -1, 0), 2.6)
        # A band of brick red with a thin line of sand below it.
        b.box((x0, ROOF_LOW + 0.05, min(o, o + s * 0.05)), (x1, ROOF_LOW + 0.27, max(o, o + s * 0.05)), BRICK, PAINT, 0.15, skip="xX")
        b.box((x0, ROOF_LOW - 0.06, min(o, o + s * 0.03)), (x1, ROOF_LOW - 0.01, max(o, o + s * 0.03)), SAND, PAINT, 0.1, skip="xX")
    for z in (4.6, 0.2, -4.2):
        b.box((-0.75, ROOF_LOW - 0.07, z - 0.16), (0.75, ROOF_LOW - 0.005, z + 0.16), WHITE, PAINT, 0, bevel=0.01, skip="Y")
        b.poly([(-0.70, ROOF_LOW - 0.075, z - 0.12), (0.70, ROOF_LOW - 0.075, z - 0.12), (0.70, ROOF_LOW - 0.075, z + 0.12), (-0.70, ROOF_LOW - 0.075, z + 0.12)], (0.98, 0.97, 0.92), LAMP, 0.7, (0, -1, 0))
    return b


def roof_end():
    """Closes the roof on the right (x = 0 is where the last bay ends)."""
    b = Mesh()
    z0, z1 = ROOF_BACK - 0.06, ROOF_FRONT + 0.06
    b.patch((0.0, ROOF_LOW - 0.12, z0), (0.0, ROOF_LOW - 0.12, z1), (0.0, ROOF_HIGH, z1), (0.0, ROOF_HIGH, z0), CHARCOAL, PANEL, 0, (1, 0, 0), 1.4)
    b.box((0.0, ROOF_LOW + 0.05, z0 - 0.05), (0.05, ROOF_LOW + 0.27, z1 + 0.05), BRICK, PAINT, 0.15, skip="x")
    b.box((0.0, ROOF_LOW - 0.06, z0 - 0.03), (0.03, ROOF_LOW - 0.01, z1 + 0.03), SAND, PAINT, 0.1, skip="x")
    b.poly([(0.0, ROOF_HIGH, ROOF_FRONT - 0.2), (0.0, ROOF_HIGH + 0.10, 0.0), (0.0, ROOF_HIGH, ROOF_BACK + 0.2)], GREY, PAINT, 0.3, (1, 0, 0))
    return b


def barrier_arm():
    """In its own frame: hinge at 0, reaching to -x."""
    m = Mesh()
    m.box((-0.16, -0.08, -0.06), (0.40, 0.08, 0.06), DARK, PAINT, 0.2, bevel=0.02)
    long, n = 3.05, 8
    for i in range(n):
        a, c = -0.13 - (long - 0.13) * i / n, -0.13 - (long - 0.13) * (i + 1) / n
        m.beam((a, 0, 0), (c, 0, 0), 0.045, 0.10, RED if i % 2 == 0 else WHITE, GELCOAT, 0.1, bevel=0.008)
    for x in (-1.0, -2.3):
        for s in (-1, 1):
            m.disc((x, 0, s * 0.026), (0, 0, s), 0.04, (0.95, 0.10, 0.06), BULB, 0.3, 10)
    return m


def lane_light():
    """Under the edge of the roof: a green arrow for the traffic, a red cross for
    whoever comes from the other side. Origin at the middle of the lower edge."""
    m = Mesh()
    front, back = ROOF_FRONT + 0.16, ROOF_BACK - 0.16
    y = ROOF_LOW - 0.55
    for z, s in ((front, 1), (back, -1)):
        m.box((-0.50, y - 0.42, min(z, z - s * 0.12)), (0.50, y + 0.42, max(z, z - s * 0.12)), BLACK, PAINT, 0.1, bevel=0.015)
        for x in (-0.3, 0.3):
            m.box((x - 0.025, y + 0.40, z - s * 0.10), (x + 0.025, y + 0.95, z - s * 0.05), DARK, PAINT, 0.1)
    m.room = HOLD
    f = front + 0.004
    green = (0.12, 1.0, 0.35)
    m.poly([(-0.07, y + 0.30, f), (0.07, y + 0.30, f), (0.07, y - 0.02, f), (-0.07, y - 0.02, f)], green, LAMP, 0.9, (0, 0, 1))
    m.poly([(-0.27, y - 0.02, f), (0.27, y - 0.02, f), (0.0, y - 0.32, f)], green, LAMP, 0.9, (0, 0, 1))
    f = back - 0.004
    for s in (-1, 1):
        d, o = np.array((s * 0.24, 0.26, 0)), np.array((0.05, s * -0.046, 0))
        c = np.array((0, y, f))
        m.poly([c - d - o, c + d - o, c + d + o, c - d + o], (1.0, 0.10, 0.06), LAMP, 0.9, (0, 0, -1))
    m.room = OPEN
    return m


if __name__ == "__main__":
    glass = Mesh()
    full, plain = island(), island()
    for b in (full, plain):
        crash_block(b)
        columns(b)
    booth(full, glass)
    reader(full)
    barrier_post(full)
    bollards(full, [(-0.72, 5.6), (0.72, 5.6), (-0.72, -7.6), (0.72, -7.6)])
    rail(full, 0.74, -7.4, -2.2)
    bollards(plain, [(-0.72, 5.6), (0.72, 5.6), (-0.72, -7.6), (0.72, -7.6)])
    rail(plain, 0.0, -2.6, 2.8)
    roof, end, arm, light = bay(), roof_end(), barrier_arm(), lane_light()
    for z in (4.6, 0.2, -4.2):
        for x in (-PITCH / 2, PITCH / 2):
            lamps.append((x, ROOF_LOW - 0.15, z, 7.0, 13.0))
    # Light and shade as in the middle of a plaza.
    around_ = Mesh()
    for k in range(-2, 2):
        around_.add(roof, (PITCH * (k + 0.5), 0, 0))
    around_.poly([(-12, 0, 16), (12, 0, 16), (12, 0, -16), (-12, 0, -16)], GREY, WALL, 0, (0, 1, 0))
    rays = 12 if DRAFT else 64
    bake([full, glass], [full, around_], lamps, rays, reach=12.0)
    bake([plain], [plain, around_], lamps, rays, reach=12.0)
    below = [(0.0, ROOF_LOW - 0.15, z, 7.0, 13.0) for z in (4.6, 0.2, -4.2)]
    below += [(x, ROOF_LOW - 2.6, z, 2.4, 9.0) for z in (4.6, 0.2, -4.2) for x in (-2.0, 2.0)]
    floor = Mesh()
    floor.poly([(-12, 0, 16), (12, 0, 16), (12, 0, -16), (-12, 0, -16)], GREY, WALL, 0, (0, 1, 0))
    bake([roof, light], [roof, floor], below, rays, reach=12.0)
    bake([end, arm], [end, floor], [], rays, reach=12.0)
    glb = Glb()
    glb.node("Island", glb.mesh("Island", [(full, "ship"), (glass, "ferry_glass")]))
    for name, m in (("PlainIsland", plain), ("Bay", roof), ("RoofEnd", end), ("Barrier", arm), ("LaneLight", light)):
        glb.node(name, glb.mesh(name, [(m, "ship")]))
    glb.save(FILE)
    for name, m in (("Island", full), ("PlainIsland", plain), ("Bay", roof), ("RoofEnd", end), ("Barrier", arm), ("LaneLight", light)):
        print(f"{name}: {m.triangles()} triangles")
    print(f"toll.glb: {FILE.stat().st_size / 1e6:.2f} MB")
