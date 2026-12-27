"""Models the houses, shops, stalls and roadside things of a village.

usage: python tools/assets/make_buildings.py   (needs the bpy module and Pillow)
Writes godot/assets/buildings/buildings.glb and prints.webp. x is right, y is the
front, z up; the ground is at 0 and foundations go deeper for uneven land. All
share one material that reads its layer from UV2.x; UV2.y tells the shader what a
surface is, in steps of 1/8 (see building.gdshader).

A building has two meshes: NAME, seen from afar, solid and part of the bounced
light, and NAME_detail, small things that are only drawn nearby.
"""

import math
import pathlib

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from PIL import Image, ImageDraw, ImageFont

OUT = pathlib.Path(__file__).resolve().parents[2] / "godot/assets/buildings"
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
# Layers of buildings_color.webp and the width one repeat covers, in metres.
CLAY, TILES, METAL, PLASTER, OLD_PLASTER, WOOD, BAMBOO, CONCRETE = range(8)
REPEAT = {CLAY: 2.4, TILES: 2.4, METAL: 2.2, PLASTER: 3.0, OLD_PLASTER: 3.0, WOOD: 2.0, BAMBOO: 1.8, CONCRETE: 3.0}
WHITE = (1, 1, 1)
# Kinds of surface. Roof layers without a kind get the roofing of the house.
WALL, GLASS, LAMP, TILE = 1, 2, 1.5, 0.5
SHEET, ACCENT, SHUTTER, PAVING, CLOTH, LEAF, BULB = (n / 8 for n in (1, 3, 5, 7, 9, 10, 14))
STONE, STEEL, DARK = (0.72, 0.70, 0.66), (0.42, 0.43, 0.44), (0.07, 0.07, 0.08)
BROWN, TEAK = (0.52, 0.36, 0.25), (0.80, 0.58, 0.40)


def sky_seen(parts, rays=96, reach=12.0, bounce=0.5):
    """Bakes how much sky light reaches each corner into the alpha of the vertex
    colour, so shade deepens under roofs and in rooms. What a ray hits gives
    `bounce` of the light of the open sky."""
    points = [p for m in parts for p in m.points]
    faces, base = [], 0
    for m in parts:
        faces += [tuple(i + base for i in f) for f in m.faces]
        base += len(m.points)
    tree = BVHTree.FromPolygons(points, faces, epsilon=0.0)
    # The same cosine-weighted directions for every corner: no noise.
    k = np.arange(rays) + 0.5
    r, turn = np.sqrt(k / rays), k * math.pi * (3 - math.sqrt(5))
    fan = np.stack([r * np.cos(turn), r * np.sin(turn), np.sqrt(1 - r * r)], 1)
    for m in parts:
        for f in m.faces:
            c = np.array([m.points[i] for i in f])
            n = np.cross(c[1] - c[0], c[2] - c[0])
            n /= np.linalg.norm(n)
            side = np.cross(n, (0.3, 0.9, 0.2))
            side /= np.linalg.norm(side)
            ways = fan @ np.stack([side, np.cross(n, side), n])
            for i, corner in zip(f, c):
                # A little inside the face, not in the seam with the next one.
                start = Vector(corner + (c.mean(0) - corner) * 0.12 + n * 0.012)
                open_ways = sum(tree.ray_cast(start, Vector(w), reach)[0] is None for w in ways)
                m.colors[i] = (*m.colors[i][:3], bounce + (1 - bounce) * open_ways / rays)


class Model:
    def __init__(self):
        self.points, self.faces, self.uvs, self.kinds, self.colors = [], [], [], [], []
        # Faces that carry a print instead of the common material.
        self.prints = []

    def polygon(self, corners, layer, tint=WHITE, kind=0, along=None):
        """Flat face, counterclockwise from outside. `along` is the direction
        of u; v runs up the face."""
        c = np.array(corners, float)
        n = np.cross(c[1] - c[0], c[2] - c[0])
        n /= np.linalg.norm(n)
        if along is None:
            along = np.cross((0, 0, 1), n)
            if np.linalg.norm(along) < 0.1:
                along = np.array([1.0, 0, 0])
        u = np.array(along, float) / np.linalg.norm(along)
        v = np.cross(n, u)
        base = len(self.points)
        self.points += [tuple(p) for p in c]
        self.faces.append(tuple(range(base, base + len(c))))
        self.uvs += [(p.dot(u) / REPEAT[layer], p.dot(v) / REPEAT[layer]) for p in c]
        # The exporter turns v upside down.
        self.kinds += [((layer + 0.5) / 8, 1 - kind / 2)] * len(c)
        self.colors += [(*tint, 1.0)] * len(c)

    def box(self, low, high, layer, tint=WHITE, kind=0):
        (x0, y0, z0), (x1, y1, z1) = low, high
        for q in (
            [(x0, y1, z0), (x0, y0, z0), (x0, y0, z1), (x0, y1, z1)],
            [(x1, y0, z0), (x1, y1, z0), (x1, y1, z1), (x1, y0, z1)],
            [(x0, y0, z0), (x1, y0, z0), (x1, y0, z1), (x0, y0, z1)],
            [(x1, y1, z0), (x0, y1, z0), (x0, y1, z1), (x1, y1, z1)],
            [(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)],
            [(x0, y1, z0), (x1, y1, z0), (x1, y0, z0), (x0, y0, z0)],
        ):
            self.polygon(q, layer, tint, kind)

    def slab(self, corners, layer, thickness=0.10, tint=WHITE, kind=0, under=(WOOD, (0.55, 0.42, 0.32)), edge=None):
        """Roof plane with a visible edge. Corners are the upper side."""
        c = np.array(corners, float)
        self.polygon(c, layer, tint, kind)
        low = c - (0, 0, thickness)
        self.polygon(low[::-1], *under)
        for i in range(len(c)):
            j = (i + 1) % len(c)
            self.polygon([low[i], low[j], c[j], c[i]], edge or under[0], (0.75, 0.72, 0.66) if edge else under[1])

    def tube(self, path, radii, sides, layer, tint=WHITE, kind=0):
        for (a, ra), (b, rb) in zip(zip(path, radii), zip(path[1:], radii[1:])):
            a, b = np.array(a, float), np.array(b, float)
            d = (b - a) / np.linalg.norm(b - a)
            side = np.cross(d, (0.1, 1, 0.2))
            side /= np.linalg.norm(side)
            other = np.cross(d, side)
            ring = [side * math.cos(2 * math.pi * i / sides) + other * math.sin(2 * math.pi * i / sides) for i in range(sides + 1)]
            for i in range(sides):
                self.polygon([a + ring[i] * ra, a + ring[i + 1] * ra, b + ring[i + 1] * rb, b + ring[i] * rb], layer, tint, kind)

    def print_on(self, name, corners, uv, pick=0):
        """Face with one of the prints of a kind; each building shows another.
        `uv` counts from the lower left of the print."""
        self.prints.append(len(self.faces))
        self.polygon(corners, PLASTER)
        n = len(corners)
        self.uvs[-n:] = uv
        self.kinds[-n:] = [((FIRST[name] * 8 + pick) / 512, 1 - len(PRINTS[name][1]) / 64)] * n

    def sign(self, name, center, along, width, height, pick=0):
        """Printed panel. `along` is the reading direction."""
        c, u = np.array(center, float), np.array(along, float) * width / 2
        up = np.array([0, 0, height / 2])
        self.print_on(name, [c - u - up, c + u - up, c + u + up, c - u + up], [(0, 0), (1, 0), (1, 1), (0, 1)], pick)

    def make(self, name, material, print_material=None):
        m = bpy.data.meshes.new(name)
        m.from_pydata(self.points, [], self.faces)
        loops = np.array([l.vertex_index for l in m.loops])
        for layer, data in (("UVMap", self.uvs), ("UV2", self.kinds)):
            m.uv_layers.new(name=layer).data.foreach_set("uv", np.array(data)[loops].ravel())
        m.color_attributes.new("Color", "FLOAT_COLOR", "POINT").data.foreach_set("color", np.array(self.colors).ravel())
        m.materials.append(material)
        if self.prints:
            m.materials.append(print_material)
            for i in self.prints:
                m.polygons[i].material_index = 1
        o = bpy.data.objects.new(name, m)
        bpy.context.scene.collection.objects.link(o)
        return o


def norm(v):
    v = np.array(v, float)
    return v / np.linalg.norm(v)


class House(Model):
    """A building with its small things in a second mesh."""

    def __init__(self):
        super().__init__()
        self.detail = Model()


class Wall:
    """Upright wall from a to b as seen from outside, left to right, with real
    openings. Coordinates on it are along, up and out."""

    def __init__(self, b, a, c, z0, z1, layer=PLASTER, tint=WHITE, kind=WALL, depth=0.14):
        self.b, self.z0, self.z1 = b, z0, z1
        self.a = np.array((*a, 0), float)
        d = np.array((*c, 0), float) - self.a
        self.length = np.linalg.norm(d)
        self.u = d / self.length
        self.n = np.cross(self.u, (0, 0, 1))
        self.look = (layer, tint, kind)
        self.depth = depth
        self.holes = []

    def at(self, along, up, out=0.0):
        return self.a + self.u * along + self.n * out + np.array((0, 0, up))

    def quad(self, a0, a1, z0, z1, out, layer, tint=WHITE, kind=0, model=None):
        if a1 - a0 > 1e-4 and z1 - z0 > 1e-4:
            q = [self.at(a0, z0, out), self.at(a1, z0, out), self.at(a1, z1, out), self.at(a0, z1, out)]
            (model or self.b).polygon(q, layer, tint, kind)

    def block(self, a0, a1, z0, z1, o0, o1, layer, tint=WHITE, kind=0, model=None):
        """Box on the wall; its back is left out."""
        m = model or self.b
        p = lambda a, z, o: self.at(a, z, o)
        for q in (
            [p(a0, z0, o1), p(a1, z0, o1), p(a1, z1, o1), p(a0, z1, o1)],
            [p(a0, z0, o0), p(a0, z0, o1), p(a0, z1, o1), p(a0, z1, o0)],
            [p(a1, z0, o1), p(a1, z0, o0), p(a1, z1, o0), p(a1, z1, o1)],
            [p(a0, z1, o1), p(a1, z1, o1), p(a1, z1, o0), p(a0, z1, o0)],
            [p(a0, z0, o0), p(a1, z0, o0), p(a1, z0, o1), p(a0, z0, o1)],
        ):
            m.polygon(q, layer, tint, kind)

    def hole(self, a, z, w, h):
        """Opening around the middle a, with its reveal."""
        a0, a1, z1, d = a - w / 2, a + w / 2, z + h, -self.depth
        self.holes.append((a0, a1, z, z1))
        p = self.at
        layer, tint, kind = self.look
        for q in (
            [p(a0, z, 0), p(a0, z, d), p(a0, z1, d), p(a0, z1, 0)],
            [p(a1, z, d), p(a1, z, 0), p(a1, z1, 0), p(a1, z1, d)],
            [p(a0, z1, d), p(a1, z1, d), p(a1, z1, 0), p(a0, z1, 0)],
            [p(a0, z, 0), p(a1, z, 0), p(a1, z, d), p(a0, z, d)],
        ):
            self.b.polygon(q, layer, tint, kind)
        return a0, a1, z, z1, d

    def window(self, a, z, w, h, panes=2, bars="up", vents=True, hood=False, frame=(0.62, 0.45, 0.32), kind=0):
        a0, a1, z0, z1, d = self.hole(a, z, w, h)
        fine = self.b.detail
        self.quad(a0, a1, z0, z1, d + 0.005, PLASTER, (0.10, 0.12, 0.13), GLASS)
        t = 0.055
        for x0, x1, y0, y1 in ((a0, a0 + t, z0, z1), (a1 - t, a1, z0, z1), (a0 + t, a1 - t, z0, z0 + t), (a0 + t, a1 - t, z1 - t, z1)):
            self.quad(x0, x1, y0, y1, d + 0.05, WOOD, frame, kind)
        for i in range(1, panes):
            x = a0 + w * i / panes
            self.block(x - t * 0.7, x + t * 0.7, z0 + t, z1 - t, d, d + 0.06, WOOD, frame, kind, fine)
        # A casement leaf has a second, thinner frame.
        for i in range(panes):
            x0, x1 = a0 + w * i / panes + t, a0 + w * (i + 1) / panes - t
            y = z0 + h * 0.68
            self.block(x0, x1, y - 0.015, y + 0.015, d, d + 0.03, WOOD, frame, kind, fine)
        self.block(a0 - 0.10, a1 + 0.10, z0 - 0.09, z0, -0.02, 0.07, CONCRETE, (0.92, 0.92, 0.90))
        self.block(a0 - 0.07, a1 + 0.07, z1, z1 + 0.05, 0, 0.025, PLASTER, (0.92, 0.92, 0.90), 0, fine)
        if bars == "up":
            n = max(int(w / 0.13), 3)
            for i in range(1, n):
                x = a0 + w * i / n
                self.block(x - 0.007, x + 0.007, z0, z1, -0.045, -0.031, PLASTER, (0.10, 0.10, 0.11), 0, fine)
            for y in (z0 + h * 0.18, z0 + h * 0.82):
                self.block(a0, a1, y - 0.012, y + 0.012, -0.05, -0.028, PLASTER, (0.10, 0.10, 0.11), 0, fine)
        if bars == "slats":
            for i in range(int(h / 0.11)):
                y = z0 + 0.06 + i * 0.11
                q = [self.at(a0 + t, y, d + 0.09), self.at(a1 - t, y, d + 0.09), self.at(a1 - t, y + 0.085, d + 0.03), self.at(a0 + t, y + 0.085, d + 0.03)]
                fine.polygon(q, PLASTER, (0.30, 0.37, 0.38), 0)
        if vents:
            for i in range(panes):
                x = a0 + w * (i + 0.5) / panes
                self.quad(x - 0.20, x + 0.20, z1 + 0.13, z1 + 0.30, 0.004, WOOD, DARK)
                for k in range(3):
                    y = z1 + 0.145 + k * 0.055
                    self.block(x - 0.20, x + 0.20, y, y + 0.022, 0, 0.03, PLASTER, (0.85, 0.84, 0.80), 0, fine)
        if hood:
            self.block(a0 - 0.18, a1 + 0.18, z1 + 0.36, z1 + 0.43, 0, 0.55, CONCRETE, (0.86, 0.85, 0.82))

    def door(self, a, z, w, h, leaves=2, tint=TEAK, frame=BROWN, kind=0):
        a0, a1, z0, z1, d = self.hole(a, z, w, h)
        fine = self.b.detail
        self.quad(a0, a1, z0, z1, d + 0.005, WOOD, tint, kind)
        t = 0.07
        for x0, x1, y0, y1 in ((a0, a0 + t, z0, z1), (a1 - t, a1, z0, z1), (a0 + t, a1 - t, z1 - t, z1)):
            self.block(x0, x1, y0, y1, d, d + 0.08, WOOD, frame)
        for i in range(leaves):
            x0, x1 = a0 + t + (w - 2 * t) * i / leaves + 0.012, a0 + t + (w - 2 * t) * (i + 1) / leaves - 0.012
            # Raised panels, so light finds edges on the leaf.
            for y0, y1 in ((z0 + 0.12, z0 + h * 0.36), (z0 + h * 0.41, z1 - 0.18)):
                self.block(x0 + 0.09, x1 - 0.09, y0, y1, d, d + 0.03, WOOD, tint, kind, fine)
            side = x1 - 0.05 if i == 0 else x0 + 0.05
            self.block(side - 0.015, side + 0.015, z0 + 0.95, z0 + 1.13, d, d + 0.06, PLASTER, (0.75, 0.70, 0.55), 0, fine)

    def close(self, foot=0.0, foot_tint=(0.50, 0.44, 0.40), foot_layer=OLD_PLASTER, foot_kind=0):
        """Fills in the wall around its openings. The lowest part may be tiled or
        in a darker paint."""
        bands = [(self.z0, self.z0 + foot, foot_layer, foot_tint, foot_kind)] if foot else []
        bands.append((self.z0 + foot, self.z1, *self.look))
        for z0, z1, layer, tint, kind in bands:
            a = 0.0
            for a0, a1, h0, h1 in sorted(self.holes):
                if h1 <= z0 or h0 >= z1:
                    continue
                self.quad(a, a0, z0, z1, 0, layer, tint, kind)
                self.quad(a0, a1, z0, min(h0, z1), 0, layer, tint, kind)
                self.quad(a0, a1, max(h1, z0), z1, 0, layer, tint, kind)
                a = a1
            self.quad(a, self.length, z0, z1, 0, layer, tint, kind)


def walls(b, w, back, front, z0, z1, **look):
    """Front, right, back and left wall of a plain room."""
    return (
        Wall(b, (w, front), (-w, front), z0, z1, **look),
        Wall(b, (w, back), (w, front), z0, z1, **look),
        Wall(b, (-w, back), (w, back), z0, z1, **look),
        Wall(b, (-w, front), (-w, back), z0, z1, **look),
    )


def ridge(b, a, c, radius=0.13, layer=CLAY):
    b.tube([np.array(a) + (0, 0, 0.02), np.array(c) + (0, 0, 0.02)], [radius, radius], 6, layer, (0.86, 0.82, 0.80))


def tile_ends(b, a, c, layer=CLAY, step=0.22):
    """Rounded ends of the lowest row of tiles, from a to c along the eave."""
    a, c = np.array(a, float), np.array(c, float)
    n = max(int(np.linalg.norm(c - a) / step), 1)
    u = (c - a) / n
    out = norm(np.cross(u, (0, 0, 1)))
    for i in range(n):
        p = a + u * i
        arch = [p + u * t + np.array((0, 0, z)) + out * 0.05 for t, z in ((0.06, -0.035), (0.94, -0.035), (0.80, 0.045), (0.5, 0.075), (0.2, 0.045))]
        b.polygon(arch, layer, (0.82, 0.78, 0.76))
        top = [arch[4], arch[3], arch[2]]
        for q, r in zip(top, top[1:]):
            b.polygon([q, r, r - out * 0.22 + (0, 0, 0.09), q - out * 0.22 + (0, 0, 0.09)], layer, (0.86, 0.82, 0.80))


def gutter(b, a, c, down=0.4, tint=(0.80, 0.80, 0.78)):
    """Half pipe under an eave with a pipe to the ground at its end c."""
    a, c = np.array(a, float), np.array(c, float)
    u = norm(c - a)
    out = norm(np.cross(u, (0, 0, 1)))
    ring = [out * 0.07 * math.cos(t) - np.array((0, 0, 0.07 * math.sin(t))) for t in np.linspace(0, math.pi, 5)]
    for r, s in zip(ring, ring[1:]):
        q = [a + r, c + r, c + s, a + s]
        b.polygon(q, PLASTER, tint, SHEET)
        b.polygon(q[::-1], PLASTER, tint, SHEET)
    foot = c - out * down - u * 0.35
    b.tube([c - u * 0.35 - (0, 0, 0.05), foot - (0, 0, 0.35), (*foot[:2], 0.05)], [0.035] * 3, 6, PLASTER, tint)


def plant_pot(b, x, y, z, size, rng, tall=False):
    clay = [(0.62, 0.28, 0.16), (0.12, 0.12, 0.13), (0.86, 0.85, 0.82), (0.55, 0.16, 0.10)][rng.integers(4)]
    b.tube([(x, y, z), (x, y, z + 0.26 * size), (x, y, z + 0.30 * size)], [0.10 * size, 0.15 * size, 0.165 * size], 9, PLASTER, clay, SHEET)
    b.polygon([(x + 0.14 * size * math.cos(t), y + 0.14 * size * math.sin(t), z + 0.27 * size) for t in np.linspace(0, 2 * math.pi, 6, endpoint=False)], WOOD, (0.25, 0.18, 0.14))
    colors = [(0.25, 0.42, 0.13), (0.34, 0.46, 0.16), (0.40, 0.20, 0.15), (0.45, 0.50, 0.25)]
    color = np.array(colors[rng.integers(4)])
    root = np.array((x, y, z + 0.26 * size))
    for i in range(14 if tall else 18):
        turn = i * 2.4 + rng.uniform(0, 0.8)
        d = np.array((math.cos(turn), math.sin(turn), 0))
        side = np.array((-d[1], d[0], 0)) * size * rng.uniform(0.030, 0.055)
        up = size * (rng.uniform(0.35, 0.95) if tall else rng.uniform(0.18, 0.55))
        reach = size * (rng.uniform(0.10, 0.28) if tall else rng.uniform(0.16, 0.34))
        a, c = root + d * reach * 0.45 + (0, 0, up * 0.72), root + d * reach * 0.95 + (0, 0, up)
        tip = root + d * reach * 1.45 + (0, 0, up * (0.90 if tall else 0.70))
        shade = color * rng.uniform(0.70, 1.20)
        for q in ([root - side * 0.2, root + side * 0.2, a + side, a - side], [a - side, a + side, c + side * 0.8, c - side * 0.8], [c - side * 0.8, c + side * 0.8, tip]):
            b.polygon(q, PLASTER, shade, LEAF)
            b.polygon(q[::-1], PLASTER, shade * 0.8, LEAF)


def chair(b, x, y, z, turn, tint, stack=1):
    """Moulded plastic chair, or a stack of them."""
    c, s = math.cos(turn), math.sin(turn)
    p = lambda u, v, h: (x + u * c - v * s, y + u * s + v * c, z + h)

    def bar(low, high):
        (u0, v0, h0), (u1, v1, h1) = low, high
        for q in ([(u0, v1, h0), (u0, v0, h0), (u0, v0, h1), (u0, v1, h1)], [(u1, v0, h0), (u1, v1, h0), (u1, v1, h1), (u1, v0, h1)],
                  [(u0, v0, h0), (u1, v0, h0), (u1, v0, h1), (u0, v0, h1)], [(u1, v1, h0), (u0, v1, h0), (u0, v1, h1), (u1, v1, h1)],
                  [(u0, v0, h1), (u1, v0, h1), (u1, v1, h1), (u0, v1, h1)]):
            b.polygon([p(*r) for r in q], PLASTER, tint, SHEET)

    for u in (-0.20, 0.16):
        for v in (-0.20, 0.16):
            bar((u, v, 0), (u + 0.04, v + 0.04, 0.42))
    for i in range(stack):
        h = 0.42 + i * 0.075
        bar((-0.22, -0.22, h), (0.22, 0.22, h + 0.03))
        bar((-0.22, -0.24, h), (-0.17, -0.20, h + 0.42))
        bar((0.17, -0.24, h), (0.22, -0.20, h + 0.42))
        for k in range(3):
            bar((-0.17, -0.235, h + 0.14 + k * 0.10), (0.17, -0.215, h + 0.21 + k * 0.10))


def tank(b, x, y, z, tint, radius=0.55, height=1.25):
    """Plastic water tank with ribs."""
    path, radii = [], []
    for i in range(6):
        h = z + height * i / 5
        path += [(x, y, h), (x, y, h + height * 0.07)]
        radii += [radius, radius * 1.03]
    path += [(x, y, z + height * 1.18), (x, y, z + height * 1.2)]
    radii += [radius * 0.45, 0.02]
    b.tube(path, radii, 14, PLASTER, tint)


def frame_tower(b, x, y, z0, z1, half, tint=STEEL):
    for i in (-1, 1):
        for j in (-1, 1):
            b.box((x + i * half - 0.035, y + j * half - 0.035, z0), (x + i * half + 0.035, y + j * half + 0.035, z1), CONCRETE, tint)
    for z in (z1 - 0.07, (z0 + z1) / 2):
        b.box((x - half, y - half - 0.02, z), (x + half, y - half + 0.02, z + 0.06), CONCRETE, tint)
        b.box((x - half, y + half - 0.02, z), (x + half, y + half + 0.02, z + 0.06), CONCRETE, tint)
        b.box((x - half - 0.02, y - half, z), (x - half + 0.02, y + half, z + 0.06), CONCRETE, tint)
        b.box((x + half - 0.02, y - half, z), (x + half + 0.02, y + half, z + 0.06), CONCRETE, tint)
    b.box((x - half - 0.08, y - half - 0.08, z1), (x + half + 0.08, y + half + 0.08, z1 + 0.05), WOOD, (0.6, 0.5, 0.42))


def antenna(b, x, y, z, height=2.2):
    """Old television antenna on a pipe."""
    b.tube([(x, y, z), (x, y, z + height)], [0.022, 0.018], 5, PLASTER, STEEL)
    b.box((x - 0.65, y - 0.012, z + height - 0.06), (x + 0.65, y + 0.012, z + height - 0.035), PLASTER, STEEL)
    for i in range(8):
        a, half = x - 0.6 + i * 0.17, 0.34 - i * 0.025
        b.box((a - 0.006, y - half, z + height - 0.05), (a + 0.006, y + half, z + height - 0.038), PLASTER, STEEL)


def dish(b, x, y, z, radius=0.75, turn=0.5):
    """Mesh dish on a short pole, turned to the sky."""
    b.tube([(x, y, z - 0.9), (x, y, z)], [0.035, 0.035], 6, PLASTER, STEEL)
    aim = norm((math.cos(turn) * 0.6, math.sin(turn) * 0.6, 0.85))
    side = norm(np.cross(aim, (0, 0, 1)))
    other = np.cross(side, aim)
    c = np.array((x, y, z + 0.05))
    n = 14
    ring = lambda r: [c + (side * math.cos(t) + other * math.sin(t)) * r + aim * 0.42 * r * r / radius for t in np.linspace(0, 2 * math.pi, n + 1)]
    for r0, r1 in ((0.04, radius * 0.55), (radius * 0.55, radius)):
        p, q = ring(r0), ring(r1)
        for i in range(n):
            f = [p[i], q[i], q[i + 1], p[i + 1]]
            b.polygon(f, PLASTER, (0.55, 0.56, 0.57), SHEET)
            b.polygon(f[::-1], PLASTER, (0.45, 0.46, 0.47), SHEET)
    tip = c + aim * radius * 0.85
    for i in (0, 5, 9):
        b.tube([ring(radius)[i], tip], [0.010, 0.010], 4, PLASTER, STEEL)
    b.tube([tip - aim * 0.06, tip + aim * 0.10], [0.05, 0.04], 8, PLASTER, (0.8, 0.8, 0.78))


def laundry(b, a, c, z, rng):
    """Line between two poles with washing on it."""
    a, c = np.array((*a, 0.0)), np.array((*c, 0.0))
    for p in (a, c):
        b.tube([p - (0, 0, 0.4), p + (0, 0, z + 0.1)], [0.035, 0.028], 6, BAMBOO)
    length = np.linalg.norm(c - a)
    u = (c - a) / length
    n = np.cross(u, (0, 0, 1))
    sag = lambda t: z - 0.35 * t * (1 - t)
    at = lambda t, h=0.0, o=0.0: a + u * length * t + n * o + np.array((0, 0, sag(t) + h))
    for i in range(6):
        b.tube([at(i / 6), at((i + 1) / 6)], [0.006, 0.006], 4, PLASTER, (0.7, 0.7, 0.72))
    colors = [(0.75, 0.20, 0.16), (0.88, 0.86, 0.80), (0.16, 0.26, 0.48), (0.86, 0.68, 0.22), (0.22, 0.42, 0.32), (0.55, 0.32, 0.50), (0.30, 0.55, 0.68)]
    t = 0.07
    while t < 0.90:
        wide = rng.uniform(0.45, 0.85) / length
        deep = rng.uniform(0.55, 1.15)
        tint = colors[rng.integers(len(colors))]
        sway = rng.uniform(-0.05, 0.05)
        cols = 4
        for k in range(cols):
            t0, t1 = t + wide * k / cols, t + wide * (k + 1) / cols
            f0, f1 = (0.03 * math.sin(k * 1.9 + deep * 9), 0.03 * math.sin((k + 1) * 1.9 + deep * 9))
            q = [at(t0, -deep, f0 + sway), at(t1, -deep, f1 + sway), at(t1), at(t0)]
            b.polygon(q, PLASTER, tint, CLOTH)
            b.polygon(q[::-1], PLASTER, tint, CLOTH)
        t += wide + rng.uniform(0.05, 0.3) / length


def bird_cage(b, x, y, z):
    b.tube([(x, y, z + 0.42), (x, y, z + 0.75)], [0.004, 0.004], 4, PLASTER, STEEL)
    ring = [(0.13, 0.0), (0.13, 0.26), (0.09, 0.36), (0.02, 0.42)]
    for i in range(12):
        t = 2 * math.pi * i / 12
        path = [(x + r * math.cos(t), y + r * math.sin(t), z + h) for r, h in ring]
        b.tube(path, [0.004] * 4, 3, WOOD, (0.8, 0.6, 0.35))
    b.tube([(x, y, z - 0.03), (x, y, z + 0.02)], [0.14, 0.14], 10, WOOD, (0.5, 0.3, 0.18))


def bamboo_bench(b, x, y, z, w=1.7, d=0.7):
    """Lincak: a low bamboo platform to sit on."""
    for i in (-1, 1):
        for j in (-1, 1):
            b.tube([(x + i * (w / 2 - 0.06), y + j * (d / 2 - 0.06), z - 0.4), (x + i * (w / 2 - 0.06), y + j * (d / 2 - 0.06), z + 0.42)], [0.035, 0.035], 6, BAMBOO)
    for j in (-1, 1):
        b.tube([(x - w / 2, y + j * (d / 2 - 0.06), z + 0.36), (x + w / 2, y + j * (d / 2 - 0.06), z + 0.36)], [0.03, 0.03], 6, BAMBOO)
    n = int(d / 0.075)
    for i in range(n):
        y0 = y - d / 2 + i * d / n
        b.box((x - w / 2, y0, z + 0.40), (x + w / 2, y0 + d / n - 0.012, z + 0.425), BAMBOO, (0.95, 0.92, 0.85))


def bulb(b, x, y, z, hang=0.25):
    b.tube([(x, y, z), (x, y, z + hang)], [0.006, 0.006], 4, PLASTER, DARK)
    b.tube([(x, y, z - 0.10), (x, y, z - 0.07), (x, y, z - 0.02), (x, y, z)], [0.015, 0.034, 0.026, 0.012], 7, PLASTER, (1.0, 0.82, 0.55), BULB)


def plinth(b, w, back, front, floor=0.3, tint=STONE, tiled=True):
    """Foundation, floor and a wide step in front."""
    b.box((-w - 0.15, back - 0.15, -1.6), (w + 0.15, front, floor), CONCRETE, tint)
    if tiled:
        b.polygon([(-w, back, floor + 0.004), (w, back, floor + 0.004), (w, front - 0.03, floor + 0.004), (-w, front - 0.03, floor + 0.004)], CONCRETE, (0.78, 0.74, 0.68), TILE)
    b.box((-0.95, front, -1.2), (0.95, front + 0.34, floor - 0.15), CONCRETE, (0.66, 0.64, 0.60))


def small_things(b, w, front, floor, rng, pots=5):
    """What stands about on a porch."""
    d = b.detail
    colors = [(0.62, 0.10, 0.08), (0.10, 0.28, 0.55), (0.82, 0.80, 0.74), (0.12, 0.40, 0.24)]
    tint = colors[rng.integers(4)]
    chair(d, 2.35, front - 1.35, floor, rng.uniform(-0.3, 0.2), tint)
    chair(d, 3.25, front - 1.40, floor, rng.uniform(-0.2, 0.3), tint)
    d.box((2.62, front - 1.52, floor + 0.44), (3.0, front - 1.18, floor + 0.47), WOOD, TEAK)
    d.box((2.78, front - 1.38, floor), (2.84, front - 1.32, floor + 0.44), WOOD, BROWN)
    for i in range(pots):
        x = -w + 0.45 + (w * 2 - 0.9) * i / max(pots - 1, 1)
        if abs(x) > 1.2:
            plant_pot(d, x + rng.uniform(-0.2, 0.2), front + 0.30, 0.0, rng.uniform(1.0, 1.5), rng, rng.uniform() < 0.4)
    # Sandals by the door.
    for x in (-0.30, -0.18, 0.22, 0.33):
        d.box((x, front - 0.30, floor), (x + 0.09, front - 0.06, floor + 0.025), PLASTER, colors[rng.integers(4)])


def gable_wall(b, side, w, points, layer=PLASTER, tint=WHITE, kind=WALL):
    q = [(side * w, y, z) for y, z in points]
    b.polygon(q if side > 0 else q[::-1], layer, tint, kind)


def house_gable():
    """Village house: a gable roof that runs down over a deep porch."""
    b, rng = House(), np.random.default_rng(3)
    w, back, front, porch, height, floor = 4.4, -4.0, 2.4, 4.45, 3.3, 0.3
    plinth(b, w, back, porch, floor)
    f, r, k, l = walls(b, w, back, front, floor, height)
    f.door(w, floor, 1.5, 2.15)
    for a in (w - 2.55, w + 2.55):
        f.window(a, floor + 0.85, 1.6, 1.3)
    for wall in (r, l):
        for a in (1.6, 4.8):
            wall.window(a, floor + 0.95, 1.1, 1.15)
    k.window(2.6, floor + 1.2, 0.9, 0.8, 1, vents=False)
    k.door(6.6, floor, 0.85, 2.0, 1)
    for wall in (f, r, k, l):
        wall.close(0.75)
    # Porch: pillars with a wide foot and low walls between them.
    for x in (-w + 0.12, -1.35, 1.35, w - 0.12):
        b.box((x - 0.10, porch - 0.33, floor), (x + 0.10, porch - 0.13, 3.05), PLASTER, (0.92, 0.90, 0.85))
        b.box((x - 0.16, porch - 0.39, floor), (x + 0.16, porch - 0.07, floor + 0.55), PLASTER, WHITE, ACCENT)
        b.detail.box((x - 0.19, porch - 0.42, floor + 0.55), (x + 0.19, porch - 0.04, floor + 0.60), CONCRETE, (0.9, 0.9, 0.88))
        b.detail.box((x - 0.14, porch - 0.37, 2.83), (x + 0.14, porch - 0.09, 2.93), PLASTER, (0.92, 0.90, 0.85))
    b.box((-w, porch - 0.32, 2.93), (w, porch - 0.14, 3.10), PLASTER, (0.92, 0.90, 0.85))
    for side in (-1, 1):
        x0, x1 = sorted((side * 1.51, side * (w - 0.28)))
        b.box((x0, porch - 0.28, floor), (x1, porch - 0.18, floor + 0.12), PLASTER, WHITE, WALL)
        b.box((x0, porch - 0.31, floor + 0.62), (x1, porch - 0.15, floor + 0.70), CONCRETE, (0.88, 0.87, 0.83))
        n = 11
        for i in range(n):
            x = x0 + (i + 0.5) * (x1 - x0) / n
            b.detail.tube([(x, porch - 0.23, floor + h) for h in (0.12, 0.22, 0.36, 0.50, 0.62)], [0.035, 0.062, 0.030, 0.050, 0.035], 6, PLASTER, (0.92, 0.90, 0.85))
    over, slope = 0.75, math.tan(math.radians(31))
    y0, y1 = back - over, porch - 0.10 + over
    middle, eave, x = (y0 + y1) / 2, 2.95, w + over
    top = eave + (y1 - middle) * slope
    b.slab([(x, y1, eave), (x, middle, top), (-x, middle, top), (-x, y1, eave)], CLAY, edge=WOOD)
    b.slab([(-x, y0, eave), (-x, middle, top), (x, middle, top), (x, y0, eave)], CLAY, edge=WOOD)
    ridge(b, (-x, middle, top), (x, middle, top))
    tile_ends(b.detail, (x, y1, eave), (-x, y1, eave))
    tile_ends(b.detail, (-x, y0, eave), (x, y0, eave))
    gutter(b.detail, (-x + 0.1, y0 - 0.06, eave - 0.06), (x - 0.1, y0 - 0.06, eave - 0.06), 0.75)
    roof = lambda y: top - abs(y - middle) * slope - 0.10
    for side in (-1, 1):
        gable_wall(b, side, w, [(back, height), (front, height), (front, 3.09), (porch - 0.23, 3.09), (porch - 0.23, roof(porch - 0.23)), (middle, roof(middle)), (back, roof(back))])
        # Boards along the edge of the roof, in the second colour of the house.
        for ya in (y0, y1):
            q = [(side * (x + 0.02), ya, eave - 0.16), (side * (x + 0.02), ya, eave + 0.03), (side * (x + 0.02), middle, top + 0.03), (side * (x + 0.02), middle, top - 0.18)]
            q = q if (ya == y0) == (side < 0) else q[::-1]
            b.polygon(q[::-1] if side > 0 and ya == y0 or side < 0 and ya == y1 else q, WOOD, WHITE, ACCENT)
            b.polygon(q if side > 0 and ya == y0 or side < 0 and ya == y1 else q[::-1], WOOD, WHITE, ACCENT)
        # Air holes under the ridge.
        for i in (-1, 0, 1):
            y, z = middle + i * 0.34, top - 1.15
            low, high = sorted((side * w, side * (w + 0.03)))
            b.box((low, y - 0.12, z), (high, y + 0.12, z + 0.32), WOOD, (0.12, 0.10, 0.09))
    small_things(b, w, porch, floor, rng)
    bamboo_bench(b.detail, -2.9, 3.0, floor, 1.8, 0.65)
    antenna(b.detail, 2.6, middle - 0.3, top - 0.4)
    laundry(b.detail, (w + 1.3, back + 0.3), (w + 1.5, front + 0.4), 1.85, rng)
    bird_cage(b.detail, -1.9, porch - 0.9, 2.05)
    bulb(b.detail, 0, porch - 0.95, 2.60, 0.8)
    # Broom and a bucket at the side.
    b.detail.tube([(-w - 0.10, 1.6, 1.35), (-w - 0.32, 1.65, 0.35)], [0.014, 0.014], 5, BAMBOO)
    b.detail.tube([(-w - 0.32, 1.65, 0.38), (-w - 0.42, 1.67, 0.02)], [0.03, 0.12], 7, BAMBOO, (0.75, 0.6, 0.4))
    b.detail.tube([(-w - 0.55, 0.9, 0.0), (-w - 0.55, 0.9, 0.30)], [0.12, 0.16], 9, PLASTER, (0.10, 0.30, 0.62))
    return b


def house_hip():
    """Limasan: a steep hipped roof over a wide, flatter skirt on wooden posts."""
    b, rng = House(), np.random.default_rng(5)
    w, back, front, porch, height, floor = 4.8, -4.2, 1.6, 4.25, 3.4, 0.35
    plinth(b, w, back, porch, floor, (0.60, 0.56, 0.52))
    f, r, k, l = walls(b, w, back, front, floor, height)
    # Double teak doors with a pair of tall shuttered windows, as in old houses.
    f.door(w, floor, 1.7, 2.3, 2, (0.72, 0.50, 0.33), (0.45, 0.30, 0.20))
    for a in (w - 2.9, w + 2.9):
        f.window(a, floor + 0.55, 1.35, 1.75, 2, "slats", frame=(0.72, 0.50, 0.33))
    for wall in (r, l):
        for a in (1.5, 4.2):
            wall.window(a, floor + 0.95, 1.1, 1.2, 2)
    k.door(3.0, floor, 0.85, 2.0, 1)
    k.window(6.6, floor + 1.2, 0.9, 0.8, 1, vents=False)
    for wall in (f, r, k, l):
        wall.close(0.9, (0.62, 0.55, 0.47), CONCRETE)
    # Posts on stone feet, beams and a carved board between them.
    teak = (0.50, 0.33, 0.21)
    for x in (-w + 0.25, -1.6, 1.6, w - 0.25):
        b.box((x - 0.09, porch - 0.42, floor + 0.28), (x + 0.09, porch - 0.24, 3.02), WOOD, teak)
        b.box((x - 0.15, porch - 0.48, floor), (x + 0.15, porch - 0.18, floor + 0.28), CONCRETE, (0.50, 0.49, 0.47))
        for side in (-1, 1):
            q = [(x + side * 0.09, porch - 0.33, 2.45), (x + side * 0.09, porch - 0.33, 2.58), (x + side * 0.42, porch - 0.33, 2.90), (x + side * 0.30, porch - 0.33, 2.90)]
            b.detail.polygon(q, WOOD, teak)
            b.detail.polygon(q[::-1], WOOD, teak)
    b.box((-w, porch - 0.41, 2.88), (w, porch - 0.25, 3.04), WOOD, teak)
    for side in (-1, 1):
        low, high = sorted((side * (w - 0.33), side * (w - 0.17)))
        b.box((low, front, 2.88), (high, porch - 0.33, 3.04), WOOD, teak)
    y0, y1 = back - 0.8, porch + 0.65
    middle = (y0 + y1) / 2
    x_out, x_mid, x_top = w + 0.85, w - 0.75, 2.1
    y_mid = (y1 - y0) / 2 - 1.75
    z_out, z_mid, z_top = 2.80, 3.62, 5.95
    outer = [(-x_out, y0, z_out), (x_out, y0, z_out), (x_out, y1, z_out), (-x_out, y1, z_out)]
    inner = [(-x_mid, middle - y_mid, z_mid), (x_mid, middle - y_mid, z_mid), (x_mid, middle + y_mid, z_mid), (-x_mid, middle + y_mid, z_mid)]
    for i in range(4):
        j = (i + 1) % 4
        b.slab([outer[i], outer[j], inner[j], inner[i]], TILES, edge=WOOD)
        ridge(b, outer[i], inner[i], 0.10, TILES)
        tile_ends(b.detail, outer[i], outer[j], TILES)
    left, right = (-x_top, middle, z_top), (x_top, middle, z_top)
    b.slab([inner[0], inner[1], right, left], TILES)
    b.slab([inner[1], inner[2], right], TILES)
    b.slab([inner[2], inner[3], left, right], TILES)
    b.slab([inner[3], inner[0], left], TILES)
    ridge(b, left, right, 0.15, TILES)
    for corner, end in zip(inner, (left, right, right, left)):
        ridge(b, corner, end, 0.11, TILES)
    # Turned-up ends of the ridge.
    for side, end in ((-1, left), (1, right)):
        e = np.array(end)
        b.detail.tube([e + (0, 0, 0.05), e + (side * 0.22, 0, 0.20), e + (side * 0.30, 0, 0.48)], [0.14, 0.10, 0.02], 6, TILES, (0.80, 0.72, 0.68))
    small_things(b, w, porch, floor, rng, 7)
    bamboo_bench(b.detail, -3.1, 2.5, floor, 2.0, 0.9)
    bird_cage(b.detail, 3.6, porch - 0.8, 2.0)
    bulb(b.detail, 0, 3.0, 2.60, 0.9)
    laundry(b.detail, (-w - 1.5, back + 0.4), (-w - 1.3, front + 1.2), 1.85, rng)
    dish(b.detail, w + 1.3, back + 1.2, 1.1)
    # Water jar and firewood by the back wall.
    b.detail.tube([(w + 0.55, 0.9, h) for h in (0, 0.15, 0.40, 0.62, 0.70)], [0.16, 0.27, 0.33, 0.22, 0.25], 10, CLAY, (0.7, 0.45, 0.35), SHEET)
    for row in range(4):
        for i in range(7 - row):
            y = back + 0.5 + i * 0.13 + row * 0.065
            b.detail.tube([(w + 0.15, y, 0.07 + row * 0.115), (w + 0.75, y, 0.07 + row * 0.115)], [0.06, 0.055], 5, WOOD, (0.7, 0.55, 0.42))
    return b


def house_modern():
    """Newer house: plain volumes, a tall window, a stone strip and a carport."""
    b, rng = House(), np.random.default_rng(8)
    w, back, front, height, floor = 4.7, -4.3, 1.9, 3.5, 0.25
    split = 1.3
    # The room on the left stands forward; the porch and carport are beside it.
    b.box((-w - 0.1, back - 0.1, -1.6), (w + 0.1, front + 1.9, floor), CONCRETE, (0.66, 0.65, 0.63))
    b.polygon([(-w, front, floor + 0.004), (w, front, floor + 0.004), (w, front + 1.87, floor + 0.004), (-w, front + 1.87, floor + 0.004)], CONCRETE, (0.62, 0.61, 0.60), TILE)
    out = front + 1.2
    white = dict(tint=WHITE, kind=WALL)
    room = Wall(b, (-split + 0.9, out), (-w, out), floor, height + 0.35, **white)
    room.window(room.length / 2, floor + 0.7, 2.0, 1.65, 3, "none", False, True, (0.16, 0.16, 0.17))
    cheek = Wall(b, (-split + 0.9, front), (-split + 0.9, out), floor, height + 0.35, **white)
    face = Wall(b, (w, front), (-split + 0.9, front), floor, height, **white)
    face.door(3.95, floor, 1.0, 2.2, 1, (0.50, 0.33, 0.22), (0.16, 0.16, 0.17))
    face.window(1.7, floor + 0.55, 1.5, 1.7, 2, "none", False, False, (0.16, 0.16, 0.17))
    right = Wall(b, (w, back), (w, front), floor, height, **white)
    rear = Wall(b, (-w, back), (w, back), floor, height, **white)
    left = Wall(b, (-w, out), (-w, back), floor, height, **white)
    for a in (1.4, 4.2):
        right.window(a, floor + 1.0, 1.1, 1.2, 2, "up", False, True, (0.16, 0.16, 0.17))
        left.window(a + 1.0, floor + 1.0, 1.1, 1.2, 2, "up", False, True, (0.16, 0.16, 0.17))
    rear.door(2.2, floor, 0.85, 2.0, 1)
    rear.window(6.0, floor + 1.1, 1.0, 0.9, 2, vents=False)
    for wall in (cheek, face, right, rear, left):
        wall.close(0.12, (0.30, 0.29, 0.28), CONCRETE)
    room.close(0.45, (0.42, 0.40, 0.38), CONCRETE)
    # Strip of split stone and a frame in the second colour.
    room.block(0.0, 0.42, floor, height + 0.35, 0, 0.07, CONCRETE, (0.40, 0.38, 0.36))
    for i in range(16):
        z = floor + 0.10 + i * 0.22
        room.block(0.02 + 0.05 * (i % 2), 0.40, z, z + 0.17, 0.07, 0.09 + 0.02 * ((i * 7) % 3), CONCRETE, (0.36 + 0.05 * ((i * 5) % 3), 0.35, 0.33), 0, b.detail)
    for a0, a1, z0, z1 in ((0.42, 0.62, 2.9, height + 0.35), (0.62, room.length, height - 0.02, height + 0.35)):
        room.block(a0, a1, z0, z1, 0, 0.10, PLASTER, WHITE, ACCENT)
    # Two shed roofs behind parapets, tiled, with a wide fascia.
    y0, y1 = back - 0.6, front + 0.55
    middle = -1.1
    slope = math.tan(math.radians(24))
    eave = height - 0.02
    top = eave + (y1 - middle) * slope
    x = w + 0.55
    b.slab([(x, y1, eave), (x, middle, top), (-x, middle, top), (-x, y1, eave)], TILES, edge=PLASTER)
    b.slab([(-x, y0, top - (middle - y0) * slope), (-x, middle, top), (x, middle, top), (x, y0, top - (middle - y0) * slope)], TILES, edge=PLASTER)
    ridge(b, (-x, middle, top), (x, middle, top), 0.12, TILES)
    tile_ends(b.detail, (x, y1, eave), (-x, y1, eave), TILES)
    b.box((-x, y1, eave - 0.22), (x, y1 + 0.04, eave + 0.02), PLASTER, WHITE, ACCENT)
    low = top - (middle - y0) * slope
    for side in (-1, 1):
        gable_wall(b, side, w, [(back, height - 0.02), (front, height - 0.02), (middle, top - 0.10), (back, low + (back - y0) * slope - 0.10)])
    # Small forward gable over the room.
    cx, half = (-split + 0.9 - w) / 2, (w - split + 0.9) / 2 + 0.35
    peak = height + 0.35 + half * slope * 1.05
    for side in (-1, 1):
        a, c = (cx + side * half, out + 0.45, height + 0.33), (cx, out + 0.45, peak)
        d, e = (cx, -0.6, peak), (cx + side * half, -0.6, height + 0.33)
        b.slab([a, e, d, c] if side > 0 else [a, c, d, e], TILES, edge=PLASTER)
    b.polygon([(cx + half - 0.35, out, height + 0.35), (cx - half + 0.35, out, height + 0.35), (cx, out, peak - 0.12)], PLASTER, WHITE, WALL)
    ridge(b, (cx, out + 0.45, peak), (cx, -0.6, peak), 0.12, TILES)
    # Carport: steel posts under a light sheet roof.
    px0, px1, py1 = 0.35, w + 0.15, front + 4.6
    for px in (px0, px1 - 0.08):
        b.box((px, py1 - 0.35, -0.8), (px + 0.08, py1 - 0.27, 2.62), PLASTER, (0.13, 0.13, 0.14))
    b.slab([(px1 + 0.2, py1, 2.62), (px1 + 0.2, front + 0.02, 2.95), (px0 - 0.2, front + 0.02, 2.95), (px0 - 0.2, py1, 2.62)], METAL, 0.05, (0.75, 0.78, 0.80), SHEET, under=(METAL, (0.60, 0.63, 0.65)))
    for i in range(6):
        y = front + 0.3 + i * (py1 - front - 0.6) / 5
        z = 2.95 - 0.33 * (y - front) / (py1 - front) - 0.13
        b.detail.box((px0 - 0.1, y - 0.025, z), (px1 + 0.1, y + 0.025, z + 0.06), PLASTER, (0.13, 0.13, 0.14))
    b.box((px0 - 0.2, front + 1.9, -1.0), (px1 + 0.2, py1 + 0.1, 0.07), CONCRETE, (0.74, 0.73, 0.70))
    rng2 = np.random.default_rng(81)
    for x, y in ((-4.3, out + 0.45), (-3.5, out + 0.5), (-2.4, out + 0.45), (-1.4, out + 0.5), (0.25, front + 0.35)):
        plant_pot(b.detail, x, y, floor if y < front + 1.8 else 0.0, rng.uniform(1.1, 1.6), rng2, rng.uniform() < 0.6)
    frame_tower(b.detail, 3.4, back - 1.0, -0.6, 3.2, 0.5)
    tank(b.detail, 3.4, back - 1.0, 3.25, (0.80, 0.30, 0.06))
    dish(b.detail, -3.2, back - 0.9, 1.2, 0.7, 2.0)
    # Air conditioner outside unit and its pipe.
    left.block(1.05, 1.85, 2.45, 3.0, 0.08, 0.36, PLASTER, (0.86, 0.86, 0.84), SHEET, b.detail)
    left.quad(1.12, 1.60, 2.50, 2.95, 0.365, PLASTER, (0.16, 0.16, 0.17), 0, b.detail)
    b.detail.tube([(-w - 0.05, out - 1.9, 2.5), (-w - 0.05, out - 1.9, 0.1)], [0.025, 0.025], 6, PLASTER, (0.86, 0.86, 0.84))
    chair(b.detail, 0.75, front + 0.75, floor, 0.1, (0.14, 0.14, 0.15))
    bulb(b.detail, 1.2, front + 1.0, 2.70, 0.15)
    return b


def shophouse():
    """Ruko: two shops of two storeys behind one front, with rolling shutters."""
    b, rng = House(), np.random.default_rng(13)
    w, back, front, floor, slab, top = 4.6, -5.0, 3.0, 0.22, 3.55, 7.0
    b.box((-w - 0.05, back - 0.05, -1.6), (w + 0.05, front + 1.7, floor), CONCRETE, (0.70, 0.68, 0.65))
    b.polygon([(-w, front, floor + 0.004), (w, front, floor + 0.004), (w, front + 1.68, floor + 0.004), (-w, front + 1.68, floor + 0.004)], CONCRETE, (0.70, 0.62, 0.52), TILE)
    low = Wall(b, (w, front), (-w, front), floor, slab, depth=0.35)
    high = Wall(b, (w, front), (-w, front), slab, top + 0.75, depth=0.12)
    for i, a in enumerate((w - 2.25, w + 2.25)):
        a0, a1, z0, z1, d = low.hole(a, floor, 3.7, 2.75)
        low.quad(a0, a1, z0, z1, d + 0.01, METAL, (0.80, 0.82, 0.84), SHUTTER)
        low.block(a0, a1, z0, z0 + 0.08, d, d + 0.06, METAL, STEEL, SHEET, b.detail)
        low.block(a0, a1, z1 - 0.28, z1, d, d + 0.25, METAL, (0.55, 0.57, 0.6), SHEET)
        for x in (a0 + 0.02, a1 - 0.07):
            low.block(x, x + 0.05, z0, z1, d, d + 0.07, METAL, STEEL, SHEET, b.detail)
        # Name of the shop across its front.
        low.block(a - 2.0, a + 2.0, 3.05, 3.52, 0.0, 0.12, PLASTER, (0.25, 0.25, 0.26))
        b.sign("shop", low.at(a, 3.285, 0.125), low.u, 3.9, 0.43, pick=i)
        high.window(a - 0.95, slab + 0.95, 1.3, 1.45, 2, "none", False, False, (0.90, 0.90, 0.88))
        high.window(a + 0.95, slab + 0.95, 1.3, 1.45, 2, "none", False, False, (0.90, 0.90, 0.88))
        high.block(a - 1.85, a + 1.85, slab + 2.55, slab + 2.65, 0, 0.60, CONCRETE, (0.86, 0.85, 0.82))
        high.block(a - 1.85, a + 1.85, slab + 0.60, slab + 0.75, 0, 0.18, CONCRETE, (0.86, 0.85, 0.82))
        # Air conditioner with a stain below it.
        high.block(a - 0.38, a + 0.38, slab + 0.12, slab + 0.58, 0.05, 0.36, PLASTER, (0.80, 0.80, 0.77), SHEET, b.detail)
        high.quad(a - 0.32, a + 0.12, slab + 0.16, slab + 0.54, 0.365, PLASTER, (0.15, 0.15, 0.16), 0, b.detail)
        # Cloth awning over the pavement, one of them striped.
        b0, b1 = low.at(a - 1.95, 2.98, 0.02), low.at(a + 1.95, 2.98, 0.02)
        c0, c1 = low.at(a - 1.95, 2.50, 1.55), low.at(a + 1.95, 2.50, 1.55)
        colors = [(0.12, 0.26, 0.45), (0.16, 0.36, 0.24)][i], (0.86, 0.84, 0.78)
        n = 12 if i else 1
        for s in range(n):
            t0, t1 = s / n, (s + 1) / n
            q = [c0 + (c1 - c0) * t0, c0 + (c1 - c0) * t1, b0 + (b1 - b0) * t1, b0 + (b1 - b0) * t0]
            b.polygon(q, PLASTER, colors[s % 2 if i else 0], CLOTH)
            b.polygon(q[::-1], PLASTER, colors[s % 2 if i else 0], CLOTH)
            fall = [p - (0, 0, 0.22) for p in q[:2]]
            b.polygon([fall[0], fall[1], q[1], q[0]], PLASTER, colors[s % 2 if i else 0], CLOTH)
            b.polygon([q[0], q[1], fall[1], fall[0]], PLASTER, colors[s % 2 if i else 0], CLOTH)
        for x in (c0, c1):
            b.detail.tube([x, low.at(a - 1.95 if x is c0 else a + 1.95, 2.35, 0.02)], [0.016, 0.016], 5, PLASTER, STEEL)
    low.close(0.0)
    high.close()
    # Pilasters and the edge of the upper floor.
    for a in (0.0, w - 0.17, 2 * w - 0.34):
        low.block(a, a + 0.34, floor, slab, 0, 0.14, PLASTER, WHITE, ACCENT)
        high.block(a, a + 0.34, slab, top + 0.95, 0, 0.14, PLASTER, WHITE, ACCENT)
    high.block(0, 2 * w, slab - 0.02, slab + 0.12, 0.0, 0.16, PLASTER, WHITE, ACCENT)
    high.block(0, 2 * w, top + 0.62, top + 0.78, 0.0, 0.18, CONCRETE, (0.88, 0.87, 0.84))
    for a, c in (((w, back), (w, front)), ((-w, front), (-w, back)), ((-w, back), (w, back))):
        wall = Wall(b, a, c, floor, top + 0.75, PLASTER, (0.80, 0.78, 0.74), 0)
        if a == (-w, back):
            for x in (2.3, 6.9):
                wall.window(x, floor + 1.2, 1.0, 0.9, 2, vents=False)
                wall.window(x, slab + 1.0, 1.2, 1.2, 2, vents=False)
                wall.door(x + 1.35, floor, 0.8, 2.0, 1, (0.45, 0.55, 0.60))
        else:
            # Small windows of the stairs and bathrooms, and the edge of the floor.
            for x, z in ((2.0, slab + 1.4), (5.6, slab + 1.4), (3.6, floor + 1.7)):
                wall.window(x, z, 0.6, 0.6, 1, "none", False, True, (0.90, 0.90, 0.88))
            wall.block(0, wall.length, slab - 0.02, slab + 0.12, 0, 0.04, PLASTER, (0.72, 0.70, 0.66))
        wall.close()
    # Flat roof inside a parapet.
    b.box((-w + 0.12, back + 0.12, top - 0.1), (w - 0.12, front - 0.12, top + 0.05), CONCRETE, (0.46, 0.45, 0.43))
    for q in (((-w, back, top), (-w + 0.12, front, top + 0.75)), ((w - 0.12, back, top), (w, front, top + 0.75)), ((-w, back, top), (w, back + 0.12, top + 0.75)), ((-w, front - 0.12, top), (w, front, top + 0.75))):
        b.box(*q, OLD_PLASTER, (0.80, 0.78, 0.74))
    d = b.detail
    frame_tower(d, 2.6, back + 1.4, top, top + 1.5, 0.5)
    tank(d, 2.6, back + 1.4, top + 1.55, (0.78, 0.28, 0.05))
    tank(d, -2.4, back + 1.3, top + 0.05, (0.08, 0.22, 0.50))
    antenna(d, -0.6, back + 2.0, top, 3.0)
    dish(d, 0.9, front - 1.2, top + 0.95, 0.7, 1.2)
    d.tube([(w + 0.05, back + 1.5, top), (w + 0.05, back + 1.5, 0.05)], [0.05, 0.05], 6, PLASTER, (0.8, 0.8, 0.78))
    d.tube([(-w - 0.05, back + 1.2, top), (-w - 0.05, back + 1.2, 0.05)], [0.05, 0.05], 6, PLASTER, (0.8, 0.8, 0.78))
    # Goods and stacked chairs in front, pots by the pillars.
    chair(d, 3.95, front + 0.55, floor, 2.9, (0.62, 0.10, 0.08), 6)
    chair(d, 3.35, front + 0.60, floor, 3.2, (0.10, 0.28, 0.55), 4)
    for x in (0.0, -4.2):
        plant_pot(d, x, front + 0.45, floor, 1.4, rng, True)
    for i in range(3):
        d.box((-1.1 + i * 0.05, front + 0.25, floor + i * 0.28), (-0.55 + i * 0.05, front + 0.65, floor + 0.26 + i * 0.28), WOOD, (0.80, 0.62, 0.42))
    gas = (0.20, 0.52, 0.22)
    for x in (-3.4, -3.08, -3.24):
        y = front + (0.35 if x != -3.24 else 0.62)
        d.tube([(x, y, floor + h) for h in (0.0, 0.05, 0.22, 0.30, 0.38)], [0.10, 0.135, 0.135, 0.06, 0.07], 10, PLASTER, gas)
    b.lamps = [(0, front + 0.8, 3.0)]
    bulb(d, 2.25, front + 0.8, 2.62, 0.2)
    bulb(d, -2.25, front + 0.8, 2.62, 0.2)
    return b


def house_stilts():
    """Wooden house on short stilts, as still found in Lampung."""
    b, rng = House(), np.random.default_rng(21)
    w, back, front, porch, floor, height = 4.0, -3.6, 1.8, 3.7, 1.0, 3.75
    plank = dict(layer=WOOD, tint=(0.88, 0.76, 0.66), kind=0, depth=0.08)
    for x in (-w + 0.15, -w / 3, w / 3, w - 0.15):
        for y in (back + 0.15, -0.9, front, porch - 0.15):
            b.box((x - 0.10, y - 0.10, 0.12), (x + 0.10, y + 0.10, floor - 0.12), WOOD, (0.55, 0.42, 0.34))
            b.box((x - 0.20, y - 0.20, -1.5), (x + 0.20, y + 0.20, 0.14), CONCRETE, (0.62, 0.60, 0.57))
    b.box((-w - 0.05, back - 0.05, floor - 0.16), (w + 0.05, porch, floor), WOOD, (0.72, 0.56, 0.44))
    f, r, k, l = walls(b, w, back, front, floor, height, **plank)
    f.door(w, floor, 1.3, 2.05, 2, (0.62, 0.42, 0.28), (0.90, 0.88, 0.82))
    for a in (w - 2.35, w + 2.35):
        f.window(a, floor + 0.75, 1.2, 1.2, 2, "slats", False, frame=(0.90, 0.88, 0.82))
    for wall in (r, l):
        for a in (1.5, 4.0):
            wall.window(a, floor + 0.85, 1.0, 1.05, 2, "slats", False, frame=(0.90, 0.88, 0.82))
    k.window(2.2, floor + 1.0, 0.9, 0.8, 2, "none", False)
    for wall in (f, r, k, l):
        wall.close()
        # Corner boards and cover strips.
        for a in (0.0, wall.length - 0.12):
            wall.block(a, a + 0.12, floor, height, 0, 0.03, WOOD, WHITE, ACCENT)
        n = int(wall.length / 0.5)
        for i in range(1, n):
            a = wall.length * i / n
            if not any(h[0] - 0.1 < a < h[1] + 0.1 for h in wall.holes):
                wall.block(a - 0.02, a + 0.02, floor, height, 0, 0.02, WOOD, (0.70, 0.58, 0.48), 0, b.detail)
    # Railing with slats and a stair on the right side.
    for x in (-w + 0.12, -0.8, 1.0, w - 0.12):
        b.box((x - 0.07, porch - 0.19, floor), (x + 0.07, porch - 0.05, 3.55), WOOD, (0.66, 0.50, 0.38))
    rails = [((-w + 0.1, porch - 0.12), (-0.8, porch - 0.12)), ((1.0, porch - 0.12), (w - 0.1, porch - 0.12)), ((-w + 0.1, front), (-w + 0.1, porch - 0.12)), ((w - 0.1, front), (w - 0.1, porch - 0.12))]
    for a, c in rails:
        a, c = np.array((*a, 0)), np.array((*c, 0))
        length = np.linalg.norm(c - a)
        for z in (0.12, 0.80):
            low, high = np.minimum(a, c) - (0.03, 0.03, 0), np.maximum(a, c) + (0.03, 0.03, 0)
            b.box((*low[:2], floor + z), (*high[:2], floor + z + 0.06), WOOD, WHITE, ACCENT)
        n = int(length / 0.16)
        for i in range(1, n):
            p = a + (c - a) * i / n
            b.detail.box((p[0] - 0.02, p[1] - 0.02, floor + 0.18), (p[0] + 0.02, p[1] + 0.02, floor + 0.80), WOOD, WHITE, ACCENT)
    for i in range(6):
        z = floor - 0.05 - i * 0.19
        b.box((-0.72, porch + i * 0.25, z - 0.05), (0.92, porch + 0.28 + i * 0.25, z), WOOD, (0.70, 0.54, 0.42))
    for x in (-0.78, 0.92):
        q = [(x, porch, floor - 0.35), (x, porch + 1.55, -0.35), (x, porch + 1.55, -0.05), (x, porch, floor)]
        for dx, f0 in ((0, 1), (0.06, -1)):
            b.polygon([(px + dx, py, pz) for px, py, pz in q][::-f0], WOOD, (0.58, 0.44, 0.34))
    over, slope = 0.65, math.tan(math.radians(33))
    y0, y1, eave, x = back - over, porch + 0.55, 3.45, w + over
    middle = (y0 + y1) / 2
    top = eave + (y1 - middle) * slope
    b.slab([(x, y1, eave), (x, middle, top), (-x, middle, top), (-x, y1, eave)], METAL, 0.05, edge=WOOD)
    b.slab([(-x, y0, eave), (-x, middle, top), (x, middle, top), (x, y0, eave)], METAL, 0.05, edge=WOOD)
    ridge(b, (-x, middle, top), (x, middle, top), 0.12, METAL)
    roof = lambda y: top - abs(y - middle) * slope - 0.06
    for side in (-1, 1):
        gable_wall(b, side, w, [(back, height - 0.02), (front, height - 0.02), (front, 3.5), (porch - 0.12, 3.5), (porch - 0.12, roof(porch - 0.12)), (middle, roof(middle)), (back, roof(back))], WOOD, (0.80, 0.68, 0.58), 0)
        # Crossed boards at the end of the ridge, a sign of a Lampung house.
        for s in (-1, 1):
            p, q = np.array((side * (x + 0.03), middle - s * 0.75, top - 0.60)), np.array((side * (x + 0.03), middle + s * 0.42, top + 0.42))
            d = norm(q - p)
            n = np.cross(d, (1, 0, 0)) * 0.075
            f0 = [p - n, q - n * 0.5, q + n * 0.5, p + n]
            b.polygon(f0, WOOD, WHITE, ACCENT)
            b.polygon(f0[::-1], WOOD, WHITE, ACCENT)
    small_things(b, w, porch, floor, rng, 0)
    d = b.detail
    for x in (-3.6, -2.7, 2.2, 3.3):
        plant_pot(d, x, porch + 0.35, 0.0, rng.uniform(1.0, 1.5), rng, rng.uniform() < 0.5)
    # Firewood, a cock's basket and washing below and beside the house.
    for row in range(4):
        for i in range(11 - row):
            px = -w + 0.9 + i * 0.14 + row * 0.07
            d.tube([(px, -2.2, 0.08 + row * 0.12), (px, -1.4, 0.08 + row * 0.12)], [0.065, 0.06], 5, WOOD, (0.7, 0.55, 0.42))
    d.tube([(w + 1.2, 1.2, h) for h in (0.0, 0.25, 0.50, 0.60)], [0.42, 0.40, 0.24, 0.10], 12, BAMBOO)
    laundry(d, (w + 1.4, back + 0.2), (w + 1.6, 0.4), 1.85, rng)
    antenna(d, -1.5, middle - 0.4, top - 0.4)
    bulb(d, 0, 2.8, 2.9, 0.7)
    return b


def workshop():
    """Bengkel: an open shed where tyres are mended."""
    b, rng = House(), np.random.default_rng(34)
    w, back, front, floor = 3.6, -2.8, 2.4, 0.15
    b.box((-w - 0.1, back - 0.1, -1.5), (w + 0.1, front + 1.4, floor), CONCRETE, (0.46, 0.45, 0.43))
    rear = Wall(b, (-w, back), (w, back), floor, 2.9, OLD_PLASTER, (0.80, 0.78, 0.74), 0)
    left = Wall(b, (-w, front), (-w, back), floor, 3.05, METAL, (0.52, 0.57, 0.60), SHEET)
    right = Wall(b, (w, back), (w, front), floor, 3.05, METAL, (0.52, 0.57, 0.60), SHEET)
    for wall in (rear, left, right):
        # Both sides are seen: the front is open.
        wall.close()
        wall.quad(0, wall.length, floor, wall.z1, 0, *wall.look)
        q = [wall.at(wall.length, floor, -0.05), wall.at(0, floor, -0.05), wall.at(0, wall.z1, -0.05), wall.at(wall.length, wall.z1, -0.05)]
        b.polygon(q, OLD_PLASTER, (0.55, 0.53, 0.50), 0)
    for x in (-w + 0.05, 0, w - 0.05):
        b.box((x - 0.05, front - 0.05, floor), (x + 0.05, front + 0.05, 3.25), CONCRETE, STEEL)
        b.box((x - 0.04, back, 3.02), (x + 0.04, front, 3.10), CONCRETE, STEEL)
    b.slab([(w + 0.35, front + 1.3, 3.0), (w + 0.35, front - 0.1, 3.38), (-w - 0.35, front - 0.1, 3.38), (-w - 0.35, front + 1.3, 3.0)], METAL, 0.04, (0.70, 0.74, 0.78), SHEET, under=(METAL, (0.5, 0.5, 0.5)))
    b.slab([(w + 0.35, front, 3.40), (w + 0.35, back - 0.4, 2.98), (-w - 0.35, back - 0.4, 2.98), (-w - 0.35, front, 3.40)], METAL, 0.04, WHITE, 0, under=(METAL, (0.5, 0.5, 0.5)))
    b.box((-1.9, front + 0.02, 2.62), (1.9, front + 0.07, 3.30), PLASTER, DARK)
    b.sign("workshop", (0, front + 0.075, 2.96), (-1, 0, 0), 3.7, 0.62)
    d = b.detail
    # Workbench with tools on a board behind it.
    b.box((-2.9, back + 0.1, floor + 0.80), (0.3, back + 0.75, floor + 0.86), WOOD, (0.62, 0.48, 0.36))
    for x in (-2.85, 0.18):
        b.box((x, back + 0.15, floor), (x + 0.08, back + 0.7, floor + 0.80), WOOD, (0.55, 0.42, 0.32))
    d.box((-2.7, back + 0.06, 1.35), (0.1, back + 0.09, 2.35), WOOD, (0.75, 0.62, 0.48))
    for i in range(14):
        x = -2.55 + i * 0.19
        tall = rng.uniform(0.14, 0.42)
        d.box((x, back + 0.09, 2.2 - tall), (x + rng.uniform(0.02, 0.05), back + 0.11, 2.2), PLASTER, [(0.35, 0.35, 0.36), (0.6, 0.12, 0.08), (0.15, 0.16, 0.18)][i % 3], SHEET)
    colors = [(0.62, 0.10, 0.06), (0.80, 0.62, 0.10), (0.10, 0.25, 0.50), (0.12, 0.40, 0.20), (0.75, 0.75, 0.72)]
    for i in range(12):
        x = -2.75 + i * 0.24
        d.box((x, back + 0.2, floor + 0.86), (x + 0.10, back + 0.30, floor + 0.86 + rng.uniform(0.16, 0.28)), PLASTER, colors[rng.integers(5)], SHEET)

    def tyre(x, y, z, r=0.30, wide=0.17, up=(0, 0, 1)):
        up = np.array(up, float)
        c = np.array((x, y, z), float)
        side = norm(np.cross(up, (0.3, 1, 0.2)))
        other = np.cross(up, side)
        n = 12
        ring = lambda rad, h: [c + (side * math.cos(t) + other * math.sin(t)) * rad + up * h for t in np.linspace(0, 2 * math.pi, n + 1)]
        rows = [ring(r * 0.62, 0.02), ring(r * 0.90, 0), ring(r, wide * 0.25), ring(r, wide * 0.75), ring(r * 0.90, wide), ring(r * 0.62, wide - 0.02), ring(r * 0.60, 0.02)]
        for p, q in zip(rows, rows[1:]):
            for i in range(n):
                d.polygon([p[i], p[i + 1], q[i + 1], q[i]], PLASTER, (0.17, 0.17, 0.175), SHEET)

    for x, y, count in ((2.75, front + 0.55, 5), (2.05, front + 0.85, 3), (2.9, -1.9, 7), (2.2, -2.2, 5)):
        for i in range(count):
            tyre(x + rng.uniform(-0.03, 0.03), y + rng.uniform(-0.03, 0.03), floor + i * 0.175)
    tyre(-w - 0.25, front + 0.9, 0.34, up=(1, 0.0, 0.25))
    for i in range(4):
        tyre(-3.0 + i * 0.75, front + 0.24, 2.18, 0.27, 0.10, (0, 1, 0))
    # Compressor: a red cylinder on wheels, an oil drum and a bucket of water.
    d.tube([(1.0, back + 0.55, floor + 0.42), (1.05, back + 0.55, floor + 0.42), (1.85, back + 0.55, floor + 0.42), (1.9, back + 0.55, floor + 0.42)], [0.10, 0.22, 0.22, 0.10], 12, PLASTER, (0.60, 0.07, 0.04))
    d.box((1.2, back + 0.42, floor + 0.62), (1.7, back + 0.68, floor + 0.88), PLASTER, (0.16, 0.16, 0.17), SHEET)
    for x in (1.1, 1.75):
        d.box((x, back + 0.35, floor), (x + 0.06, back + 0.75, floor + 0.24), PLASTER, DARK)
    d.tube([(-3.15, front - 0.35, floor + h) for h in (0, 0.02, 0.30, 0.31, 0.60, 0.61, 0.88, 0.89)], [0.05, 0.285, 0.285, 0.295, 0.295, 0.285, 0.285, 0.05], 14, PLASTER, (0.10, 0.24, 0.42))
    d.tube([(0.5, front + 0.4, floor), (0.5, front + 0.4, floor + 0.32)], [0.18, 0.24], 10, PLASTER, (0.08, 0.08, 0.09))
    d.tube([(0.5, front + 0.4, floor + 0.25), (0.5, front + 0.4, floor + 0.27)], [0.21, 0.01], 10, PLASTER, (0.05, 0.07, 0.07), GLASS)
    chair(d, -1.6, front + 0.45, floor, 2.8, (0.62, 0.10, 0.08))
    d.box((-0.9, front + 0.35, floor + 0.38), (-0.1, front + 0.65, floor + 0.43), WOOD, TEAK)
    for x in (-0.85, -0.2):
        d.box((x, front + 0.38, floor), (x + 0.06, front + 0.62, floor + 0.38), WOOD, BROWN)
    bulb(d, 0, 0.4, 2.70, 0.35)
    return b


def hall():
    """Warehouse, school hall or market: large, plain and roofed with sheets.
    Rows of it stand on the largest mapped buildings."""
    b = House()
    w, back, front, floor, eaves, top = 8.0, -6.0, 6.0, 0.15, 4.3, 6.1
    b.box((-w - 0.1, back - 0.1, -1.6), (w + 0.1, front + 0.9, floor), CONCRETE, (0.62, 0.61, 0.58))
    front_wall, right, rear, left = walls(b, w, back, front, floor, eaves, layer=OLD_PLASTER, tint=(0.88, 0.87, 0.82))
    for a in (3.4, 12.6):
        a0, a1, z0, z1, d = front_wall.hole(a, floor, 3.4, 3.3)
        front_wall.quad(a0, a1, z0, z1, d + 0.01, METAL, (0.55, 0.62, 0.66), SHUTTER)
        front_wall.block(a0 - 0.25, a1 + 0.25, z1 + 0.08, z1 + 0.16, 0, 0.9, CONCRETE, (0.84, 0.83, 0.80))
    front_wall.door(8.0, floor, 1.7, 2.25)
    for wall, places in ((rear, (2.0, 5.0, 8.0, 11.0, 14.0)), (left, (2.4, 6.0, 9.6)), (right, (2.4, 6.0, 9.6))):
        for a in places:
            wall.window(a, 2.5, 1.7, 0.95, panes=3, bars="", vents=False, frame=(0.80, 0.80, 0.78))
    for wall in (front_wall, right, rear, left):
        wall.close(foot=0.7)
        # Columns between the bays.
        bays = 4 if wall.length > 14 else 3
        for i in range(bays + 1):
            x = min(max(wall.length * i / bays, 0.16), wall.length - 0.16)
            if not any(a0 - 0.2 < x < a1 + 0.2 for a0, a1, *_ in wall.holes):
                wall.block(x - 0.16, x + 0.16, floor, eaves, 0, 0.07, CONCRETE, (0.78, 0.77, 0.74))
    middle = (back + front) / 2
    for side in (-1, 1):
        ends = [(side * w, back, eaves), (side * w, front, eaves), (side * w, middle, top)]
        b.polygon(ends if side > 0 else ends[::-1], METAL, (0.66, 0.70, 0.72), SHEET)
    over, rise = 0.45, (top - eaves) / (front - middle)
    for side in (-1, 1):
        low = middle + side * (front - middle + over)
        z = eaves - over * rise + 0.06
        q = [(w + 0.3, low, z), (w + 0.3, middle, top + 0.06), (-w - 0.3, middle, top + 0.06), (-w - 0.3, low, z)]
        b.slab(q if side > 0 else q[::-1], METAL, 0.05, (0.74, 0.77, 0.79), SHEET, under=(METAL, (0.45, 0.45, 0.45)))
    b.box((-w - 0.3, middle - 0.18, top + 0.03), (w + 0.3, middle + 0.18, top + 0.12), METAL, (0.60, 0.63, 0.65))
    # Turning vents on the ridge.
    for x in (-4.0, 4.0):
        b.tube([(x, middle, top + h) for h in (0.05, 0.25, 0.30, 0.45, 0.62, 0.68)], [0.16, 0.16, 0.28, 0.34, 0.26, 0.04], 10, METAL, (0.80, 0.82, 0.83), SHEET)
    return b


def goods(b, x0, x1, y, z, rng, deep=0.24):
    """A shelf with packets and bottles."""
    colors = [(0.72, 0.10, 0.07), (0.88, 0.62, 0.08), (0.08, 0.30, 0.60), (0.10, 0.45, 0.20), (0.85, 0.85, 0.82), (0.78, 0.30, 0.05), (0.45, 0.16, 0.40)]
    x = x0
    while x < x1 - 0.2:
        tint = colors[rng.integers(7)]
        if rng.uniform() < 0.25:
            tall = rng.uniform(0.22, 0.32)
            b.tube([(x + 0.045, y + 0.1, z), (x + 0.045, y + 0.1, z + tall * 0.7), (x + 0.045, y + 0.1, z + tall * 0.85), (x + 0.045, y + 0.1, z + tall)], [0.04, 0.04, 0.016, 0.016], 6, PLASTER, tint, SHEET)
            x += 0.11
            continue
        wide, tall = rng.uniform(0.09, 0.22), rng.uniform(0.12, 0.30)
        b.box((x, y, z), (x + wide, y + deep, z + tall), PLASTER, tint, SHEET)
        band = tall * rng.uniform(0.3, 0.6)
        b.box((x + 0.01, y + deep, z + band), (x + wide - 0.01, y + deep + 0.004, z + band + tall * 0.22), PLASTER, (0.88, 0.86, 0.78), SHEET)
        x += wide + rng.uniform(0.005, 0.04)


def sachets(b, x0, x1, y, z, n, rng):
    """Strips of sachets hanging in the opening."""
    colors = [(0.72, 0.10, 0.07), (0.88, 0.62, 0.08), (0.08, 0.30, 0.60), (0.10, 0.45, 0.20), (0.85, 0.85, 0.82), (0.78, 0.30, 0.05)]
    for i in range(n):
        x = x0 + (x1 - x0) * i / (n - 1)
        tint = np.array(colors[rng.integers(6)])
        for k in range(rng.integers(4, 9)):
            low = z - 0.095 * (k + 1)
            b.box((x - 0.04, y, low), (x + 0.04, y + 0.012, low + 0.085), PLASTER, tint * (0.85 if k % 2 else 1.1), SHEET)


def tarp(b, corners, tint, sag=0.18, n=6):
    """Sheet hung by its corners: back left, back right, front right, front left."""
    p = [np.array(c, float) for c in corners]

    def at(u, v):
        flat = (p[0] * (1 - u) + p[1] * u) * (1 - v) + (p[3] * (1 - u) + p[2] * u) * v
        return flat - np.array((0, 0, sag * 4 * u * (1 - u) * (0.4 + 0.6 * v) + 0.03 * math.sin(u * 19)))

    for i in range(n):
        for j in range(3):
            u0, u1, v0, v1 = i / n, (i + 1) / n, j / 3, (j + 1) / 3
            q = [at(u0, v0), at(u0, v1), at(u1, v1), at(u1, v0)]
            b.polygon(q[:3], PLASTER, tint, CLOTH)
            b.polygon([q[0], q[2], q[3]], PLASTER, tint, CLOTH)
            b.polygon([q[2], q[1], q[0]], PLASTER, tint, CLOTH)
            b.polygon([q[3], q[2], q[0]], PLASTER, tint, CLOTH)


def warung():
    """Food stall of woven bamboo with an open front."""
    b, rng = House(), np.random.default_rng(12)
    d = b.detail
    w, back, front = 2.2, -1.5, 1.1
    b.box((-w - 0.1, back - 0.1, -1.4), (w + 0.1, front + 1.3, 0.12), CONCRETE, (0.62, 0.60, 0.56))
    b.box((-w, back, 0.12), (w, back + 0.06, 2.35), BAMBOO)
    for side in (-1, 1):
        low, high = sorted((side * w, side * (w - 0.06)))
        b.box((low, back, 0.12), (high, front, 2.35), BAMBOO)
        for y in (back + 0.02, (back + front) / 2, front - 0.1):
            low, high = sorted((side * w, side * (w + 0.035)))
            d.box((low, y, 0.12), (high, y + 0.07, 2.40), WOOD, (0.62, 0.47, 0.35))
    b.box((-w, front - 0.06, 0.12), (w, front, 0.95), WOOD, WHITE, ACCENT)
    for i in range(9):
        x = -w + 0.02 + i * (2 * w - 0.08) / 8
        d.box((x, front, 0.12), (x + 0.04, front + 0.018, 0.95), WOOD, (0.85, 0.84, 0.80))
    b.box((-w - 0.05, front - 0.25, 0.95), (w + 0.05, front + 0.35, 1.0), WOOD, (0.80, 0.62, 0.45))
    for x in (-w, w):
        b.box((x - 0.05, front + 1.15, 0.12), (x + 0.05, front + 1.25, 2.25), WOOD, (0.60, 0.45, 0.33))
        b.box((x - 0.05, front - 0.05, 0.9), (x + 0.05, front + 0.05, 2.55), WOOD, (0.60, 0.45, 0.33))
    b.slab([(-w - 0.4, back - 0.4, 2.25), (w + 0.4, back - 0.4, 2.25), (w + 0.4, front, 2.78), (-w - 0.4, front, 2.78)], METAL, 0.04, under=(METAL, (0.7, 0.7, 0.7)))
    b.slab([(-w - 0.4, front - 0.1, 2.80), (w + 0.4, front - 0.1, 2.80), (w + 0.4, front + 1.6, 2.20), (-w - 0.4, front + 1.6, 2.20)], METAL, 0.04, (0.62, 0.78, 0.92), SHEET, under=(METAL, (0.55, 0.62, 0.7)))
    for i in range(5):
        x = -w - 0.3 + i * (2 * w + 0.6) / 4
        d.tube([(x, front - 0.05, 2.70), (x, front + 1.55, 2.13)], [0.03, 0.03], 5, BAMBOO)
    for z in (0.55, 1.05, 1.55, 2.0):
        b.box((-w + 0.1, back + 0.06, z - 0.03), (w - 0.1, back + 0.42, z), WOOD, (0.6, 0.46, 0.33))
        goods(d, -w + 0.15, w - 0.15, back + 0.12, z, rng)
    sachets(d, -w + 0.15, w - 0.15, front + 0.02, 2.52, 20, rng)
    # Glass case with fried food, jars, a kettle and a flask on the counter.
    d.box((-1.75, front - 0.18, 1.0), (-0.85, front + 0.22, 1.03), WOOD, TEAK)
    for z in (1.04, 1.24):
        for i in range(9):
            x, y = -1.68 + i * 0.09, front - 0.08 + 0.10 * (i % 2)
            d.box((x, y, z), (x + 0.075, y + 0.10, z + 0.05), PLASTER, (0.62, 0.36, 0.10))
        d.box((-1.74, front - 0.17, z + 0.17), (-0.86, front + 0.21, z + 0.18), PLASTER, (0.7, 0.75, 0.75), SHEET)
    for x in (-1.75, -0.87):
        for y in (front - 0.18, front + 0.20):
            d.box((x, y, 1.0), (x + 0.02, y + 0.02, 1.43), PLASTER, STEEL)
    for i, x in enumerate((0.0, 0.20, 0.40, 0.60)):
        d.tube([(x, front + 0.12, 1.0), (x, front + 0.12, 1.19), (x, front + 0.12, 1.20), (x, front + 0.12, 1.24)], [0.075, 0.075, 0.08, 0.08], 9, PLASTER, [(0.72, 0.50, 0.20), (0.85, 0.80, 0.70), (0.55, 0.20, 0.10), (0.80, 0.66, 0.36)][i], SHEET)
        d.tube([(x, front + 0.12, 1.20), (x, front + 0.12, 1.25)], [0.083, 0.083], 9, PLASTER, (0.70, 0.08, 0.06))
    d.tube([(1.2, front - 0.02, 1.0 + h) for h in (0, 0.04, 0.16, 0.20, 0.24)], [0.10, 0.13, 0.12, 0.05, 0.02], 10, PLASTER, (0.62, 0.63, 0.64))
    d.tube([(1.55, front + 0.05, 1.0 + h) for h in (0, 0.26, 0.30, 0.36)], [0.065, 0.065, 0.05, 0.045], 9, PLASTER, (0.10, 0.36, 0.30))
    for i in range(5):
        d.tube([(1.75 + 0.05 * (i % 2), front + 0.10 - 0.09 * i, 1.0), (1.75 + 0.05 * (i % 2), front + 0.10 - 0.09 * i, 1.11)], [0.027, 0.033], 7, PLASTER, (0.75, 0.80, 0.80), SHEET)
    # Bananas from the roof.
    for i in range(9):
        t = i * 2.4
        p = np.array((-0.35, front + 0.25, 2.05 - 0.035 * i))
        o = np.array((math.cos(t), math.sin(t), 0))
        d.tube([p + o * 0.03, p + o * 0.10 - (0, 0, 0.05), p + o * 0.10 - (0, 0, 0.16)], [0.012, 0.020, 0.008], 5, PLASTER, (0.80, 0.62, 0.10))
    # Benches, a cloth sign and a lamp.
    b.box((-1.7, front + 0.75, 0.52), (1.5, front + 1.05, 0.57), WOOD, (0.75, 0.56, 0.40))
    for x in (-1.5, 1.3):
        b.box((x - 0.05, front + 0.8, 0.12), (x + 0.05, front + 1.0, 0.52), WOOD, (0.62, 0.45, 0.33))
    b.box((-w, front + 1.30, 1.72), (w, front + 1.31, 2.20), PLASTER, (0.55, 0.12, 0.09), CLOTH)
    b.sign("stall", (0, front + 1.314, 1.96), (-1, 0, 0), 2 * w, 0.48)
    plant_pot(d, w + 0.35, front + 0.2, 0, 1.3, rng)
    chair(d, -w - 0.55, front + 0.3, 0.0, 1.2, (0.10, 0.28, 0.55), 3)
    gas = (0.20, 0.52, 0.22)
    for x in (w + 0.30, w + 0.62):
        d.tube([(x, -0.6, h) for h in (0.0, 0.05, 0.22, 0.30, 0.38)], [0.10, 0.135, 0.135, 0.06, 0.07], 10, PLASTER, gas)
    bulb(d, 0, 0.95, 2.25, 0.3)
    return b


def kiosk():
    """Small wooden stand under a tarpaulin."""
    b, rng = House(), np.random.default_rng(55)
    d = b.detail
    w = 1.15
    for x in (-w, w):
        for y in (-0.7, 0.7):
            b.box((x - 0.04, y - 0.04, -0.6), (x + 0.04, y + 0.04, 2.15 if y < 0 else 2.35), WOOD, (0.62, 0.47, 0.35))
    b.box((-w, -0.70, 0.10), (w, -0.67, 2.05), WOOD, (0.82, 0.70, 0.58))
    for x in (-w, w - 0.03):
        b.box((x, -0.7, 0.10), (x + 0.03, 0.7, 1.10), WOOD, (0.82, 0.70, 0.58))
    b.box((-w, 0.67, 0.10), (w, 0.70, 0.95), WOOD, WHITE, ACCENT)
    b.box((-w - 0.06, 0.35, 0.95), (w + 0.06, 0.95, 1.0), WOOD, (0.80, 0.62, 0.45))
    b.slab([(-w - 0.25, -0.95, 2.12), (w + 0.25, -0.95, 2.12), (w + 0.25, 0.85, 2.42), (-w - 0.25, 0.85, 2.42)], METAL, 0.03, under=(METAL, (0.6, 0.6, 0.6)))
    for x in (-w - 0.5, w + 0.5):
        b.tube([(x, 2.3, -0.5), (x, 2.3, 2.05)], [0.035, 0.03], 6, BAMBOO)
        d.tube([(x, 2.3, 2.02), (x * 1.35, 3.1, 0.0)], [0.006, 0.006], 4, PLASTER, (0.7, 0.68, 0.6))
    tarp(b, [(-w - 0.4, 0.7, 2.44), (w + 0.4, 0.7, 2.44), (w + 0.5, 2.3, 2.04), (-w - 0.5, 2.3, 2.04)], [(0.10, 0.24, 0.48), (0.72, 0.30, 0.06)][0])
    b.sign("kiosk", (0, 0.705, 0.55), (-1, 0, 0), 1.9, 0.48)
    for z in (1.35, 1.75):
        d.box((-w + 0.05, -0.66, z - 0.03), (w - 0.05, -0.36, z), WOOD, (0.6, 0.46, 0.33))
        goods(d, -w + 0.1, w - 0.1, -0.62, z, rng)
    sachets(d, -w + 0.1, w - 0.1, 0.62, 2.20, 11, rng)
    # Green coconuts beside it and glasses on the counter.
    for i in range(12):
        x, y, z = [(1.5 + 0.23 * (i % 4), 0.1 + 0.23 * (i // 4), 0.12)][0]
        d.tube([(x, y, z - 0.11), (x, y, z - 0.05), (x, y, z + 0.06), (x, y, z + 0.13)], [0.04, 0.115, 0.115, 0.03], 8, PLASTER, (0.42, 0.56, 0.22), LEAF)
    for i in range(5):
        d.tube([(-0.9 + i * 0.13, 0.75, 1.0), (-0.9 + i * 0.13, 0.75, 1.13)], [0.03, 0.036], 7, PLASTER, (0.75, 0.80, 0.80), SHEET)
    d.box((0.2, 0.5, 1.0), (0.75, 0.85, 1.30), PLASTER, (0.10, 0.34, 0.62), SHEET)
    d.box((0.18, 0.48, 1.30), (0.77, 0.87, 1.35), PLASTER, (0.86, 0.86, 0.84), SHEET)
    chair(d, -0.5, 1.75, 0, 3.0, (0.62, 0.10, 0.08))
    chair(d, 0.45, 1.65, 0, 3.4, (0.62, 0.10, 0.08))
    bulb(d, 0, 0.3, 2.05, 0.2)
    return b


def guard_post():
    """Pos ronda: where neighbours keep watch at night."""
    b = House()
    d = b.detail
    w, floor = 1.25, 0.55
    for x in (-w, w):
        for y in (-1.0, 1.0):
            b.box((x - 0.06, y - 0.06, -0.9), (x + 0.06, y + 0.06, 2.55), WOOD, (0.56, 0.42, 0.32))
            b.box((x - 0.13, y - 0.13, -1.2), (x + 0.13, y + 0.13, 0.12), CONCRETE, (0.62, 0.60, 0.57))
    b.box((-w - 0.05, -1.05, floor - 0.08), (w + 0.05, 1.05, floor), BAMBOO)
    b.box((-w, -1.02, floor), (w, -0.98, 1.65), BAMBOO)
    for x in (-w, w - 0.04):
        b.box((x, -1.0, floor), (x + 0.04, 1.0, 1.15), BAMBOO)
    for side in (-1, 1):
        d.box((side * w - 0.05, -1.0, 1.15), (side * w + 0.05, 1.0, 1.20), WOOD, WHITE, ACCENT)
    d.box((-w, -1.05, 1.65), (w, -0.95, 1.70), WOOD, WHITE, ACCENT)
    x, y, eave, top = w + 0.55, 1.6, 2.45, 3.45
    c = [(-x, -y, eave), (x, -y, eave), (x, y, eave), (-x, y, eave)]
    left, right = (-0.5, 0, top), (0.5, 0, top)
    b.slab([c[0], c[1], right, left], TILES, edge=WOOD)
    b.slab([c[1], c[2], right], TILES, edge=WOOD)
    b.slab([c[2], c[3], left, right], TILES, edge=WOOD)
    b.slab([c[3], c[0], left], TILES, edge=WOOD)
    ridge(b, left, right, 0.11, TILES)
    for corner, end in zip(c, (left, right, right, left)):
        ridge(b, corner, end, 0.09, TILES)
    for i in range(4):
        tile_ends(d, c[i], c[(i + 1) % 4], TILES)
    b.sign("guard", (0, 1.10, 2.20), (-1, 0, 0), 1.7, 0.42)
    b.box((-0.88, 1.06, 1.97), (0.88, 1.09, 2.43), WOOD, BROWN)
    # Kentongan: the hollow log that raises the alarm.
    d.tube([(-w + 0.25, 0.95, h) for h in (1.25, 1.28, 1.85, 1.88)], [0.05, 0.085, 0.085, 0.05], 9, WOOD, (0.55, 0.36, 0.24))
    d.box((-w + 0.235, 1.03, 1.36), (-w + 0.265, 1.04, 1.78), WOOD, DARK)
    d.tube([(-w + 0.25, 0.95, 1.88), (-w + 0.25, 0.95, 2.4)], [0.008, 0.008], 4, PLASTER, DARK)
    bulb(d, 0, 0, 2.30, 0.4)
    return b


def fence_wall():
    """Low masonry with iron bars and a sliding gate; 12 m along x."""
    b = House()
    d = b.detail
    half, gate0, gate1 = 6.0, 1.2, 4.6

    def pillar(x, wide=0.32, tall=1.45):
        b.box((x - wide / 2, -wide / 2, -1.3), (x + wide / 2, wide / 2, tall), PLASTER, WHITE, WALL)
        b.box((x - wide / 2 - 0.05, -wide / 2 - 0.05, tall), (x + wide / 2 + 0.05, wide / 2 + 0.05, tall + 0.07), CONCRETE, (0.80, 0.79, 0.75))

    for x0, x1, n in ((-half, gate0, 3), (gate1, half, 1)):
        b.box((x0, -0.07, -1.3), (x1, 0.07, 0.55), PLASTER, WHITE, WALL)
        b.box((x0, -0.10, 0.55), (x1, 0.10, 0.61), CONCRETE, (0.80, 0.79, 0.75))
        for i in range(n + 1):
            pillar(x0 + (x1 - x0) * i / n)
        for i in range(n):
            a, c = x0 + (x1 - x0) * i / n + 0.16, x0 + (x1 - x0) * (i + 1) / n - 0.16
            for z in (0.72, 1.25):
                b.box((a, -0.015, z), (c, 0.015, z + 0.035), PLASTER, WHITE, ACCENT)
            bars = int((c - a) / 0.14)
            for k in range(1, bars):
                x = a + (c - a) * k / bars
                d.box((x - 0.009, -0.009, 0.61), (x + 0.009, 0.009, 1.36), PLASTER, WHITE, ACCENT)
                d.polygon([(x - 0.022, 0, 1.36), (x + 0.022, 0, 1.36), (x, 0, 1.45)], PLASTER, WHITE, ACCENT)
                d.polygon([(x, 0, 1.45), (x + 0.022, 0, 1.36), (x - 0.022, 0, 1.36)], PLASTER, WHITE, ACCENT)
    # The gate stands half open behind the wall.
    y = -0.24
    x0, x1 = gate0 - 1.7, gate1 - 1.75
    for z in (0.10, 0.75, 1.32):
        b.box((x0, y - 0.02, z), (x1, y + 0.02, z + 0.05), PLASTER, WHITE, ACCENT)
    b.box((x0, y - 0.008, 0.12), (x1, y + 0.008, 0.76), METAL, WHITE, ACCENT)
    for k in range(int((x1 - x0) / 0.16) + 1):
        x = x0 + k * 0.16
        d.box((x - 0.012, y - 0.012, 0.76), (x + 0.012, y + 0.012, 1.32), PLASTER, WHITE, ACCENT)
    # Number plate and letter box on a pillar.
    d.box((gate1 - 0.10, 0.16, 1.10), (gate1 + 0.10, 0.175, 1.25), PLASTER, (0.10, 0.16, 0.30), SHEET)
    return b


def fence_wood():
    """Split bamboo on posts, 12 m along x, open in the middle."""
    b, rng = House(), np.random.default_rng(77)
    d = b.detail
    for x0, x1 in ((-6.0, 0.6), (3.2, 6.0)):
        posts = max(int((x1 - x0) / 1.6), 1)
        for i in range(posts + 1):
            x = x0 + (x1 - x0) * i / posts
            b.tube([(x, 0, -0.9), (x, 0, 1.15)], [0.05, 0.045], 6, BAMBOO, (0.85, 0.80, 0.70))
        for z in (0.32, 0.86):
            b.tube([(x0 - 0.1, 0.05, z), (x1 + 0.1, 0.05, z)], [0.03, 0.03], 5, BAMBOO)
        n = int((x1 - x0) / 0.115)
        for i in range(n):
            x = x0 + (i + 0.5) * (x1 - x0) / n
            top, lean = rng.uniform(0.92, 1.10), rng.uniform(-0.03, 0.03)
            m = b if i % 3 == 0 else d
            shade = np.array((1.0, 0.95, 0.85)) * rng.uniform(0.70, 1.1)
            for y, order in ((0.095, -1), (0.080, 1)):
                m.polygon([(x - 0.036, y, -0.4), (x + 0.036, y, -0.4), (x + 0.036 + lean, y, top), (x - 0.036 + lean, y, top)][::order], BAMBOO, shade)
    return b


def street_lamp():
    """Arm on a power pole with an LED head over the road; x is the road side."""
    b = House()
    b.tube([(0.10, 0, 6.15), (0.75, 0, 6.75), (1.7, 0, 7.0)], [0.032, 0.030, 0.026], 6, PLASTER, (0.62, 0.63, 0.64))
    b.box((-0.15, -0.16, 6.05), (0.16, 0.16, 6.20), PLASTER, STEEL)
    b.box((1.55, -0.13, 6.97), (2.25, 0.13, 7.05), PLASTER, (0.60, 0.61, 0.62), SHEET)
    b.box((1.62, -0.10, 6.955), (2.20, 0.10, 6.97), PLASTER, (0.95, 0.96, 1.0), LAMP)
    b.box((0.12, -0.10, 4.9), (0.32, 0.10, 5.25), PLASTER, (0.55, 0.56, 0.57), SHEET)
    return b


def banner():
    """Umbul-umbul: an upright cloth banner on a bent bamboo pole."""
    b = House()
    path = [(0, 0, -0.5), (0, 0, 1.5), (0.03, 0, 3.2), (0.16, 0, 4.3), (0.50, 0, 4.95), (0.95, 0, 5.0)]
    b.tube(path, [0.035, 0.032, 0.026, 0.018, 0.012, 0.007], 6, BAMBOO)
    n = 8
    for i in range(n):
        t0, t1 = i / n, (i + 1) / n
        row = lambda t: (0.05 + 0.10 * t * t, 0.10 * math.sin(t * 5.0), 1.15 + 3.15 * t)
        (x0, y0, z0), (x1, y1, z1) = row(t0), row(t1)
        wide = lambda t: 0.62 - 0.10 * t
        q = [(x0, 0, z0), (x0 + wide(t0), y0, z0), (x1 + wide(t1), y1, z1), (x1, 0, z1)]
        # The print lies on its side in the picture: its reading direction is up.
        uv = [(t0, 1), (t0, 0), (t1, 0), (t1, 1)]
        b.print_on("banner", q, uv)
        b.print_on("banner", q[::-1], uv[::-1])
    return b


def bench():
    """Bamboo bench with a rubbish bin beside it."""
    b, rng = House(), np.random.default_rng(3)
    bamboo_bench(b, 0, 0, 0, 1.8, 0.65)
    for h, r, tint in ((0.0, 0.0, (0.08, 0.30, 0.16)),):
        x = 1.45
        b.tube([(x, 0, z) for z in (0.02, 0.04, 0.55, 0.60, 0.61, 0.72)], [0.02, 0.19, 0.24, 0.26, 0.25, 0.10], 10, PLASTER, tint)
    plant_pot(b.detail, -1.35, 0.05, 0, 1.4, rng)
    return b


def paving():
    """Unit slab, stretched to its place."""
    b = House()
    b.box((-0.5, -0.5, -4.0), (0.5, 0.5, 1.0), CONCRETE, WHITE, PAVING)
    return b


def pole():
    b = Model()
    b.tube([(0, 0, -0.5), (0, 0, 11.4)], [0.17, 0.095], 10, CONCRETE, (0.95, 0.94, 0.90))
    steel = (0.45, 0.46, 0.47)
    b.box((-1.05, -0.15, 10.75), (1.05, -0.07, 10.85), CONCRETE, steel)
    b.tube([(-0.65, -0.11, 10.75), (0, -0.1, 10.15), (0.65, -0.11, 10.75)], [0.02, 0.02, 0.02], 4, CONCRETE, steel)
    for x, z in ((-0.95, 10.85), (0.95, 10.85), (0.0, 11.4)):
        y = 0 if x == 0 else -0.11
        profile = [(0, 0.02), (0.08, 0.02), (0.09, 0.07), (0.14, 0.05), (0.15, 0.08), (0.20, 0.05), (0.25, 0.03)]
        b.tube([(x, y, z + dz) for dz, _ in profile], [r for _, r in profile], 8, PLASTER, (0.36, 0.20, 0.14))
    b.box((0.08, -0.05, 8.15), (0.24, 0.05, 8.25), CONCRETE, steel)
    b.box((0.08, -0.05, 7.25), (0.20, 0.05, 7.32), CONCRETE, steel)
    return b


# Prints: proportions of the panel and what can stand on it. All names are made up.
PRINTS = {
    "stall": (9.2, [("WARUNG BU SARI", "nasi rames . kopi . teh"), ("WARUNG KOPI MBAH DARMO", ""), ("NASI UDUK & LONTONG", "buka pagi"), ("WARUNG MAKAN PONDOK BAMBU", ""), ("SEDIA KOPI PANAS & GORENGAN", ""), ("PECEL & RAWON BU MINAH", "")]),
    "shop": (9.0, [("TOKO MELATI", "sembako & kelontong"), ("FOTOKOPI & ATK KANCIL", ""), ("APOTEK KENARI", ""), ("TOKO BESI TIGA DAUN", ""), ("PANGKAS RAMBUT CERIA", ""), ("BUSANA PELANGI", ""), ("SERVIS HP & ELEKTRONIK", ""), ("PENJAHIT ASIH", "terima permak")]),
    "workshop": (6.0, [("TAMBAL BAN", ""), ("BENGKEL PAK WARSO", "ganti oli . tambal ban"), ("CUCI MOTOR & MOBIL", ""), ("BENGKEL LAS SUMBER API", "")]),
    "kiosk": (4.0, [("ES KELAPA MUDA", ""), ("PULSA & DATA", ""), ("GORENGAN HANGAT", ""), ("BUAH SEGAR", "")]),
    "guard": (4.05, [("POS RONDA", "RT 03 / RW 01"), ("POS RONDA", "RT 05 / RW 02")]),
    "banner": (5.4, [("SELAMAT DATANG", ""), ("JAGA KEBERSIHAN", ""), ("DESA ASRI", ""), ("HATI-HATI DI JALAN", ""), ("", ""), ("PASAR MALAM", "")]),
}
SCHEMES = [((150, 28, 22), (250, 240, 215)), ((14, 70, 120), (255, 255, 255)), ((238, 196, 40), (120, 20, 16)), ((12, 96, 60), (250, 236, 170)), ((240, 236, 222), (24, 60, 110)), ((96, 30, 90), (250, 235, 220)), ((214, 96, 20), (255, 250, 235)), ((236, 236, 230), (160, 26, 20))]
PRINT_CELL, PRINT_GRID = (512, 64), (2, 16)
FIRST = {}
for _name, (_, _texts) in PRINTS.items():
    FIRST[_name] = sum(len(PRINTS[n][1]) for n in FIRST)


def draw_prints():
    """One panel per cell, squeezed to the shape of the cell."""
    cell_w, cell_h = PRINT_CELL
    columns, rows = PRINT_GRID
    image = Image.new("RGB", (cell_w * columns, cell_h * rows), (128, 128, 128))
    index = 0
    for name, (shape, texts) in PRINTS.items():
        for i, (title, small) in enumerate(texts):
            back, ink = SCHEMES[(index * 3 + i) % len(SCHEMES)]
            high = 160
            panel = Image.new("RGB", (int(high * shape), high), back)
            draw = ImageDraw.Draw(panel)
            wide = panel.width
            if name == "banner":
                for k in range(3):
                    draw.rectangle((0, high * (0.04 + 0.055 * k), wide, high * (0.065 + 0.055 * k)), fill=ink)
                    draw.rectangle((0, high * (0.935 - 0.055 * k), wide, high * (0.96 - 0.055 * k)), fill=ink)
                for k in range(5):
                    x = wide * (0.1 + 0.2 * k)
                    if not title:
                        draw.polygon([(x - 50, 80), (x, 38), (x + 50, 80), (x, 122)], fill=ink)
            else:
                draw.rectangle((5, 5, wide - 6, high - 6), outline=ink, width=4)

            def put(text, y, tall):
                size = int(tall)
                while size > 8 and ImageFont.truetype(FONT, size).getlength(text) > wide * 0.92:
                    size -= 2
                draw.text((wide / 2, y), text, fill=ink, font=ImageFont.truetype(FONT, size), anchor="mm")

            if title:
                put(title, high * (0.40 if small else 0.5), high * (0.48 if small else 0.60))
            if small:
                put(small, high * 0.78, high * 0.22)
            at = (index // rows * cell_w, index % rows * cell_h)
            image.paste(panel.resize(PRINT_CELL, Image.LANCZOS), at)
            index += 1
    image.save(OUT / "prints.webp", quality=92, method=6)


MODELS = {
    "PowerPole": pole, "HouseGable": house_gable, "HouseHip": house_hip, "Warung": warung,
    "HouseModern": house_modern, "HouseStilts": house_stilts, "Shophouse": shophouse,
    "Workshop": workshop, "Kiosk": kiosk, "GuardPost": guard_post, "FenceWall": fence_wall,
    "FenceWood": fence_wood, "Hall": hall, "StreetLamp": street_lamp, "Banner": banner, "Bench": bench, "Paving": paving,
}

if __name__ == "__main__":
    bpy.ops.wm.read_factory_settings(use_empty=True)
    OUT.mkdir(parents=True, exist_ok=True)
    draw_prints()
    materials = [bpy.data.materials.new(name) for name in ("building", "print")]
    for name, model in MODELS.items():
        built = model()
        sky_seen([m for m in (built, getattr(built, "detail", None)) if m])
        for suffix, part in (("", built), ("_detail", getattr(built, "detail", None))):
            if part and part.faces:
                o = part.make(name + suffix, *materials)
                print(f"{name + suffix}: {sum(len(p.vertices) - 2 for p in o.data.polygons)} triangles")
    bpy.ops.export_scene.gltf(
        filepath=str(OUT / "buildings.glb"), export_yup=True, export_normals=True,
        export_vertex_color="ACTIVE", export_materials="EXPORT", export_animations=False,
    )
