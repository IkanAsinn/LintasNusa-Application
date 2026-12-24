"""Parts for large steel things: plates with openings, tubes, railings, stairs,
letters, baked light and a small GLB writer. Used by make_ferry.py and
make_port.py.

Axes are those of the engine: x right, y up, -z forward. Every corner carries
what ship.gdshader needs:
  UV    x = (kind + 32 * room) / 255, y = a free value from 0 to 1 (rust, strength)
  UV2   x = light of the lamps around, y = unused
  COLOR square root of the albedo; alpha = share of the sky that is seen
"""

import json
import math
import multiprocessing
import pathlib
import struct

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from PIL import Image, ImageDraw, ImageFont

OUT = pathlib.Path(__file__).resolve().parents[2] / "godot/assets/ferry"
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"

# Kinds of surface, see ship.gdshader.
(HULL, PAINT, DECK, ZINC, RUBBER, LAMP, VINYL, WOOD, GELCOAT, ANTIFOUL, FLOOR, HAZARD,
 MARKING, CLOTH, SHEET, WALL, TILE, PANEL, BULB, ROPE) = range(20)
OPEN, HOLD, SALOON, BRIDGE = range(4)

TEAL, AMBER, CREAM = (0.09, 0.35, 0.39), (0.93, 0.60, 0.12), (0.89, 0.88, 0.83)
WHITE, GREY, DARK, BLACK = (0.92, 0.93, 0.92), (0.58, 0.60, 0.60), (0.24, 0.25, 0.26), (0.13, 0.13, 0.14)
STEEL, RED, ORANGE, YELLOW = (0.66, 0.67, 0.68), (0.72, 0.11, 0.08), (0.95, 0.36, 0.06), (0.93, 0.74, 0.10)
GREEN, BLUE, TEAK = (0.05, 0.42, 0.24), (0.10, 0.25, 0.48), (0.62, 0.44, 0.28)


def norm(v):
    v = np.asarray(v, float)
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)


def around(d):
    """Two directions square to d."""
    side = norm(np.cross(d, (0.0, 1.0, 0.0) if abs(d[1]) < 0.9 else (1.0, 0.0, 0.0)))
    return side, np.cross(side, d)


class Mesh:
    """Triangles of one material."""

    def __init__(self):
        self.p, self.n, self.c, self.u, self.t, self.inner = [], [], [], [], [], []
        self.count = 0
        self.room = OPEN

    def raw(self, p, n, t, color, kind=PAINT, value=0.0, uv=None):
        p, t = np.asarray(p, float).reshape(-1, 3), np.asarray(t, int).reshape(-1, 3)
        n = np.broadcast_to(np.asarray(n, float), p.shape)
        c = np.broadcast_to(np.asarray(color, float), p.shape)
        if uv is None:
            code = (kind + 32 * self.room) / 255
            uv = np.stack([np.full(len(p), code), np.broadcast_to(np.asarray(value, float), len(p))], 1)
        # Towards the middle of a face: rays start there, not in the seam.
        inner = np.zeros_like(p)
        inner[t.ravel()] = np.repeat(p[t].mean(1), 3, 0)
        self.p.append(p)
        self.n.append(n)
        self.c.append(c)
        self.u.append(np.asarray(uv, float))
        self.inner.append(inner)
        self.t.append(t + self.count)
        self.count += len(p)

    def merged(self):
        for name in ("p", "n", "c", "u", "t", "inner"):
            parts = getattr(self, name)
            if len(parts) != 1:
                empty = np.zeros((0, 2 if name == "u" else 3), int if name == "t" else float)
                setattr(self, name, [np.concatenate(parts) if parts else empty])
        return self

    def triangles(self):
        return sum(len(t) for t in self.t)

    def add(self, other, at=(0, 0, 0), turn=0.0):
        """A copy of another mesh, turned about the vertical."""
        other.merged()
        c, s = math.cos(turn), math.sin(turn)
        m = np.array([[c, 0, -s], [0, 1, 0], [s, 0, c]])
        at = np.array(at, float)
        self.p.append(other.p[0] @ m + at)
        self.inner.append(other.inner[0] @ m + at)
        self.n.append(other.n[0] @ m)
        self.c.append(other.c[0])
        self.u.append(other.u[0])
        self.t.append(other.t[0] + self.count)
        self.count += other.count

    def twin(self):
        """Adds the same turned by 180 degrees: a double-ended ship."""
        self.merged()
        flip = np.array([-1.0, 1.0, -1.0])
        n = self.count
        self.p = [np.concatenate([self.p[0], self.p[0] * flip])]
        self.inner = [np.concatenate([self.inner[0], self.inner[0] * flip])]
        self.n = [np.concatenate([self.n[0], self.n[0] * flip])]
        self.c = [np.tile(self.c[0], (2, 1))]
        self.u = [np.tile(self.u[0], (2, 1))]
        self.t = [np.concatenate([self.t[0], self.t[0] + n])]
        self.count *= 2

    # --- Flat things ---

    def poly(self, corners, color, kind=PAINT, value=0.0, out=None, uv=None):
        """Convex face; `out` is roughly where it looks."""
        c = np.array(corners, float)
        n = np.cross(c[1] - c[0], c[2] - c[0])
        if np.linalg.norm(n) < 1e-10:
            n = np.cross(c[2] - c[0], c[3] - c[0])
        n = norm(n)
        value = np.broadcast_to(np.asarray(value, float), len(c)).copy()
        if out is not None and n @ np.asarray(out, float) < 0:
            c, n, value = c[::-1], -n, value[::-1]
            uv = uv[::-1] if uv is not None else None
        self.raw(c, n, [(0, i, i + 1) for i in range(1, len(c) - 1)], color, kind, value, uv)

    def patch(self, a, b, c, d, color, kind=PAINT, value=0.0, out=None, step=2.0):
        """A quad cut into cells, so baked light has corners to sit on."""
        a, b, c, d = (np.array(v, float) for v in (a, b, c, d))
        nu = max(1, math.ceil(max(np.linalg.norm(b - a), np.linalg.norm(c - d)) / step))
        nv = max(1, math.ceil(max(np.linalg.norm(d - a), np.linalg.norm(c - b)) / step))
        s, t = np.meshgrid(np.linspace(0, 1, nu + 1), np.linspace(0, 1, nv + 1), indexing="ij")
        s, t = s[..., None], t[..., None]
        p = (a * (1 - s) + b * s) * (1 - t) + (d * (1 - s) + c * s) * t
        n = norm(np.cross(b - a, d - a))
        i = (np.arange(nu)[:, None] * (nv + 1) + np.arange(nv)).ravel()
        w = nv + 1
        tris = np.concatenate([np.stack([i, i + w, i + w + 1], 1), np.stack([i, i + w + 1, i + 1], 1)])
        if out is not None and n @ np.asarray(out, float) < 0:
            n, tris = -n, tris[:, ::-1]
        self.raw(p.reshape(-1, 3), n, tris, color, kind, value)

    def box(self, low, high, color, kind=PAINT, value=0.0, skip="", bevel=0.0, step=1e9):
        """`skip` names sides to leave out: x X y Y z Z for low and high."""
        a, b = np.minimum(low, high).astype(float), np.maximum(low, high).astype(float)
        if bevel and not skip:
            half = (b - a) / 2
            self.beveled((a + b) / 2, half, np.eye(3), min(bevel, 0.45 * half.min()), color, kind, value)
            return
        (x0, y0, z0), (x1, y1, z1) = a, b
        for side, q, out in (
            ("x", [(x0, y0, z0), (x0, y0, z1), (x0, y1, z1), (x0, y1, z0)], (-1, 0, 0)),
            ("X", [(x1, y0, z0), (x1, y0, z1), (x1, y1, z1), (x1, y1, z0)], (1, 0, 0)),
            ("y", [(x0, y0, z0), (x1, y0, z0), (x1, y0, z1), (x0, y0, z1)], (0, -1, 0)),
            ("Y", [(x0, y1, z0), (x1, y1, z0), (x1, y1, z1), (x0, y1, z1)], (0, 1, 0)),
            ("z", [(x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0)], (0, 0, -1)),
            ("Z", [(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)], (0, 0, 1)),
        ):
            if side not in skip:
                self.patch(*q, color, kind, value, out, step)

    def beveled(self, center, half, axes, bevel, color, kind=PAINT, value=0.0):
        """A block whose edges catch the light. `axes` are its directions in rows."""
        points, normals = [], []
        for s, axis in BLOCK_CORNERS:
            q = half - bevel
            q[axis] = half[axis]
            points.append(s * q)
            n = np.zeros(3)
            n[axis] = s[axis]
            normals.append(n)
        self.raw(np.array(points) @ axes + np.asarray(center, float), np.array(normals) @ axes, BLOCK_FACES, color, kind, value)

    def beam(self, a, b, wide, high, color, kind=PAINT, value=0.0, up=(0, 1, 0), bevel=0.006, ends=True):
        """A bar from a to b; `high` is measured along `up`."""
        a, b = np.array(a, float), np.array(b, float)
        d = norm(b - a)
        side = np.cross(d, up)
        side = norm(side) if np.linalg.norm(side) > 1e-6 else around(d)[0]
        top = np.cross(side, d)
        half = np.array([wide / 2, high / 2, np.linalg.norm(b - a) / 2])
        axes = np.stack([side, top, -d])
        if bevel:
            self.beveled((a + b) / 2, half, axes, min(bevel, 0.45 * half.min()), color, kind, value)
            return
        m = (a + b) / 2
        at = lambda x, y, z: m + (np.array((x, y, z)) * half) @ axes
        for q, out in (
            ([at(-1, -1, -1), at(-1, -1, 1), at(-1, 1, 1), at(-1, 1, -1)], -side), ([at(1, -1, -1), at(1, -1, 1), at(1, 1, 1), at(1, 1, -1)], side),
            ([at(-1, -1, -1), at(1, -1, -1), at(1, -1, 1), at(-1, -1, 1)], -top), ([at(-1, 1, -1), at(1, 1, -1), at(1, 1, 1), at(-1, 1, 1)], top),
        ) + ((([at(-1, -1, -1), at(1, -1, -1), at(1, 1, -1), at(-1, 1, -1)], d), ([at(-1, -1, 1), at(1, -1, 1), at(1, 1, 1), at(-1, 1, 1)], -d)) if ends else ()):
            self.poly(q, color, kind, value, out)

    # --- Round things ---

    def tube(self, path, r, color, kind=PAINT, value=0.0, sides=8, caps=True, closed=False):
        path = np.array(path, float)
        r = np.broadcast_to(np.asarray(r, float), len(path))
        way = norm(np.roll(path, -1, 0) - np.roll(path, 1, 0)) if closed else norm(np.gradient(path, axis=0))
        side, other = [], []
        s = around(way[0])[0]
        for d in way:
            # The ring is carried along the bends without twisting.
            s = norm(s - d * (s @ d))
            side.append(s)
            other.append(np.cross(d, s))
        side, other = np.array(side), np.array(other)
        turns = np.arange(sides) * 2 * math.pi / sides
        out = np.cos(turns)[:, None, None] * side + np.sin(turns)[:, None, None] * other
        p = path + r[None, :, None] * out
        # Cones look a little along their axis.
        lean = np.gradient(r) / np.maximum(np.linalg.norm(np.gradient(path, axis=0), axis=1), 1e-9)
        n = norm(out - (way * lean[:, None])[None])
        m = len(path)
        tris = []
        for i in range(sides):
            j = (i + 1) % sides
            for k in range(m if closed else m - 1):
                l = (k + 1) % m
                tris += [(i * m + k, j * m + k, j * m + l), (i * m + k, j * m + l, i * m + l)]
        self.raw(p.reshape(-1, 3), n.reshape(-1, 3), tris, color, kind, value)
        if caps and not closed:
            for k, d in ((0, -way[0]), (m - 1, way[-1])):
                if r[k] > 1e-4:
                    self.poly(p[:, k], color, kind, value, d)

    def disc(self, center, look, r, color, kind=PAINT, value=0.0, sides=12, inner=0.0):
        look = norm(look)
        a, b = around(look)
        turns = np.arange(sides) * 2 * math.pi / sides
        ring = np.cos(turns)[:, None] * a + np.sin(turns)[:, None] * b
        c = np.array(center, float)
        if not inner:
            self.poly(c + ring * r, color, kind, value, look)
            return
        for i in range(sides):
            j = (i + 1) % sides
            self.poly([c + ring[i] * inner, c + ring[i] * r, c + ring[j] * r, c + ring[j] * inner], color, kind, value, look)

    def ring(self, center, look, r, thick, color, kind=PAINT, value=0.0, around_=16, sides=8, colors=None):
        """A torus. `colors` paints its quarters in turn."""
        a, b = around(norm(look))
        c = np.array(center, float)
        at = lambda t: c + (a * math.cos(t) + b * math.sin(t)) * r
        if colors is None:
            self.tube([at(2 * math.pi * i / around_) for i in range(around_)], thick, color, kind, value, sides, closed=True)
            return
        n = len(colors)
        steps = max(around_ // n, 2)
        for q, tint in enumerate(colors):
            self.tube([at(2 * math.pi * (q + i / steps) / n) for i in range(steps + 1)], thick, tint, kind, value, sides, caps=False)

    def lathe(self, center, profile, color, kind=PAINT, value=0.0, sides=16):
        """Turned about the vertical: profile of (radius, height)."""
        x, y, z = center
        self.tube([(x, y + h, z) for _, h in profile], [max(r, 1e-4) for r, _ in profile], color, kind, value, sides)

    # --- Curved sheets with openings ---

    def sheet(self, at, us, vs, color, kind=PAINT, value=0.0, holes=(), flip=False, drop=None, look=None):
        """A sheet through at(u, v). A hole is (u0, u1, v0, v1, radius); its
        corners are rounded. `drop` is a test for cells to leave out, `look` the
        normal of a flat sheet."""
        us = sorted({round(float(u), 5) for u in [*us, *(h[i] for h in holes for i in (0, 1))]})
        vs = sorted({round(float(v), 5) for v in [*vs, *(h[i] for h in holes for i in (2, 3))]})
        e = 1e-3
        def normal(u, v):
            if look is not None:
                return np.array(look, float)
            n = np.cross(np.subtract(at(u + e, v), at(u - e, v)), np.subtract(at(u, v + e), at(u, v - e)))
            return norm(-n if flip else n)
        p = [at(u, v) for u in us for v in vs]
        n = [normal(u, v) for u in us for v in vs]
        w, tris = len(vs), []
        inside = lambda u, v: any(h[0] < u < h[1] and h[2] < v < h[3] for h in holes)
        for i in range(len(us) - 1):
            for j in range(len(vs) - 1):
                u, v = (us[i] + us[i + 1]) / 2, (vs[j] + vs[j + 1]) / 2
                if inside(u, v) or drop and drop(u, v):
                    continue
                k = i * w + j
                tris += [(k, k + w, k + w + 1), (k, k + w + 1, k + 1)]
        for u0, u1, v0, v1, r in holes:
            if r <= 0:
                continue
            for cu, cv, su, sv in ((u0, v0, 1, 1), (u1, v0, -1, 1), (u1, v1, -1, -1), (u0, v1, 1, -1)):
                base = len(p)
                p.append(at(cu, cv))
                n.append(normal(cu, cv))
                for t in np.linspace(0, math.pi / 2, 5):
                    u, v = cu + su * r * (1 - math.sin(t)), cv + sv * r * (1 - math.cos(t))
                    p.append(at(u, v))
                    n.append(normal(u, v))
                for k in range(4):
                    tri = (base, base + 1 + k, base + 2 + k)
                    tris.append(tri if su * sv > 0 else tri[::-1])
        tris = np.array(tris)
        if flip:
            tris = tris[:, ::-1]
        # A free value may be a function of the place.
        if callable(value):
            value = np.array([value(q) for q in p])
        self.raw(np.array(p), np.array(n), tris, color, kind, value)

    def tunnel(self, hole, one, two, color, kind=PAINT, value=0.0, inward=True):
        """The lining of a hole from the sheet one(u, v) to two(u, v)."""
        ring = outline(hole)
        a, b = np.array([one(*q) for q in ring]), np.array([two(*q) for q in ring])
        m = (a.mean(0) + b.mean(0)) / 2
        for i in range(len(ring)):
            j = (i + 1) % len(ring)
            q = [a[i], a[j], b[j], b[i]]
            if np.linalg.norm(a[i] - a[j]) < 1e-6:
                continue
            out = m - np.mean(q, 0)
            self.poly(q, color, kind, value, out if inward else -out)

    def frame(self, hole, at, wide, thick, color, kind=PAINT, value=0.0, look=None):
        """A raised rim around a hole; at(u, v, out)."""
        ring = outline(hole)
        u0, u1, v0, v1, r = hole
        big = outline((u0 - wide, u1 + wide, v0 - wide, v1 + wide, r + wide * 0.8))
        for i in range(len(ring)):
            j = (i + 1) % len(ring)
            a, b, c, d = at(*ring[i], thick), at(*ring[j], thick), at(*big[j], thick), at(*big[i], thick)
            e, f = at(*big[j], 0), at(*big[i], 0)
            self.poly([a, b, c, d], color, kind, value, look)
            self.poly([d, c, e, f], color, kind, value, np.subtract(d, a))

    def letters(self, text, at, along, up, height, color, kind=PAINT, value=0.0, lift=0.012, center=True, space=1.0):
        """Flat letters of one height (that of a capital)."""
        p, t = glyphs(text, space)
        along, up = norm(along), norm(up)
        x0, x1 = p[:, 0].min(), p[:, 0].max()
        x = p[:, 0] - (x0 + x1) / 2 if center else p[:, 0] - x0
        n = np.cross(along, up)
        q = np.array(at, float) + n * lift + (x[:, None] * along + p[:, 1:2] * up) * height
        self.raw(q, n, t, color, kind, value)


    # --- Ship's furniture ---

    def railing(self, path, height=1.1, spacing=1.5, bars=(0.32, 0.60, 0.86), color=WHITE, r=0.021, top=None, closed=False):
        """Posts and bars along a path on the floor."""
        path = [np.array(q, float) for q in path]
        up = np.array((0, 1.0, 0))
        if closed:
            path.append(path[0])
        for a, b in zip(path, path[1:]):
            size = np.linalg.norm(b - a)
            if size < 0.05:
                continue
            n = max(1, round(size / spacing))
            for i in range(n):
                self.tube([a + (b - a) * i / n, a + (b - a) * i / n + up * height], r, color, PAINT, 0.35, 5, False)
            # The bars get a corner now and then, for the light.
            cut = max(1, round(size / 4.5))
            line = [a + (b - a) * i / cut for i in range(cut + 1)]
            for h in bars:
                self.tube([q + up * h for q in line], r * 0.62, color, PAINT, 0.2, 4, False)
            self.tube([q + up * height for q in line], r * 1.25, top or color, WOOD if top else PAINT, 0.1, 6, True)
        if not closed:
            self.tube([path[-1], path[-1] + up * height], r, color, PAINT, 0.35, 5, False)

    def stairs(self, x0, x1, z0, y0, rise, run, count, color, nose=YELLOW, handrail=True, under=True):
        """Steps that climb towards +z. The last riser ends on the upper floor."""
        for i in range(count):
            y, z = y0 + rise * i, z0 + run * i
            self.poly([(x0, y, z), (x1, y, z), (x1, y + rise, z), (x0, y + rise, z)], color, PAINT, 0.3, (0, 0, -1))
            if i < count - 1:
                self.poly([(x0, y + rise, z), (x1, y + rise, z), (x1, y + rise, z + run), (x0, y + rise, z + run)], color, DECK, 0.0, (0, 1, 0))
            self.poly([(x0, y + rise + 0.003, z), (x1, y + rise + 0.003, z), (x1, y + rise + 0.003, z + 0.045), (x0, y + rise + 0.003, z + 0.045)], nose, MARKING, 0.0, (0, 1, 0))
            self.poly([(x0, y + rise + 0.003, z - 0.003), (x1, y + rise + 0.003, z - 0.003), (x1, y + rise - 0.03, z - 0.003), (x0, y + rise - 0.03, z - 0.003)], nose, MARKING, 0.0, (0, 0, -1))
        a, b = np.array((0, y0 - 0.05, z0)), np.array((0, y0 + rise * count - 0.05, z0 + run * (count - 1)))
        if under:
            low = np.array((0, -0.12, 0.10))
            self.patch((x0, *(a + low)[1:]), (x1, *(a + low)[1:]), (x1, *(b + low)[1:]), (x0, *(b + low)[1:]), color, PAINT, 0.3, (0, -1, 0.5))
            for x in (x0, x1):
                self.beam((x, *a[1:]), (x, *b[1:]), 0.03, 0.30, color, PAINT, 0.3)
        if handrail:
            for x in (x0 + 0.05, x1 - 0.05):
                p, q = np.array((x, y0 + 0.95, z0)), np.array((x, y0 + rise * count + 0.95, z0 + run * (count - 1)))
                self.tube([p + (0, 0, -0.2), p, q, q + (0, 0, 0.2)], 0.022, WHITE, PAINT, 0.2, 6)
                for t in np.linspace(0.02, 0.98, max(2, count // 5)):
                    c = p + (q - p) * t
                    self.tube([c - (0, 0.95, 0), c], 0.016, WHITE, PAINT, 0.3, 5, False)

    def loft(self, rings, color, kind=PAINT, value=0.0, cap=True, step=3):
        """Upright body through rounded rectangles: (x, y, z, half x, half z, r)."""
        points, normals = [], []
        for x, y, z, hx, hz, r in rings:
            for cx, cz, start in ((hx - r, hz - r, 0), (r - hx, hz - r, 90), (r - hx, r - hz, 180), (hx - r, r - hz, 270)):
                for t in np.radians(np.linspace(start, start + 90, step + 1)):
                    points.append((x + cx + r * math.cos(t), y, z + cz + r * math.sin(t)))
                    normals.append((math.cos(t), 0, math.sin(t)))
        w = 4 * (step + 1)
        tris = []
        for k in range(len(rings) - 1):
            for i in range(w):
                j = (i + 1) % w
                a, b, c, d = k * w + i, k * w + j, (k + 1) * w + j, (k + 1) * w + i
                tris += [(a, d, c), (a, c, b)]
        self.raw(points, normals, tris, color, kind, value)
        if cap:
            self.poly(points[-w:], color, kind, value, (0, 1, 0))


# A block with cut edges: 24 corners and 44 triangles.
def _block():
    corners, index = [], {}
    for axis in range(3):
        for s in np.array(np.meshgrid([-1, 1], [-1, 1], [-1, 1], indexing="ij")).reshape(3, -1).T:
            index[(axis, *s)] = len(corners)
            corners.append((s.astype(float), axis))
    faces = []
    for axis in range(3):
        a, b = (axis + 1) % 3, (axis + 2) % 3
        for end in (-1, 1):
            q = []
            for sa, sb in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                s = [0, 0, 0]
                s[axis], s[a], s[b] = end, sa, sb
                q.append(index[(axis, *s)])
            faces += [((q[0], q[1], q[2]), axis, end), ((q[0], q[2], q[3]), axis, end)]
    tris = [f[0] if f[2] > 0 else f[0][::-1] for f in faces]
    place = lambda i: corners[i][0] * np.where(np.arange(3) == corners[i][1], 1.0, 0.8)
    def put(q):
        a, b, c = (place(i) for i in q)
        tris.append(q if np.cross(b - a, c - a) @ (a + b + c) > 0 else q[::-1])
    for axis in range(3):
        a, b = (axis + 1) % 3, (axis + 2) % 3
        for sa in (-1, 1):
            for sb in (-1, 1):
                ends = []
                for e in (-1, 1):
                    s = [0, 0, 0]
                    s[axis], s[a], s[b] = e, sa, sb
                    ends.append((index[(a, *s)], index[(b, *s)]))
                put((ends[0][0], ends[0][1], ends[1][1]))
                put((ends[0][0], ends[1][1], ends[1][0]))
    for s in np.array(np.meshgrid([-1, 1], [-1, 1], [-1, 1], indexing="ij")).reshape(3, -1).T:
        put(tuple(index[(axis, *s)] for axis in range(3)))
    return corners, np.array(tris)


BLOCK_CORNERS, BLOCK_FACES = _block()


def outline(hole):
    u0, u1, v0, v1, r = hole
    if r <= 0:
        return [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
    points = []
    for cu, cv, start in ((u1 - r, v0 + r, -90), (u1 - r, v1 - r, 0), (u0 + r, v1 - r, 90), (u0 + r, v0 + r, 180)):
        for t in np.radians(np.linspace(start, start + 90, 5)):
            points.append((cu + r * math.cos(t), cv + r * math.sin(t)))
    return points


_glyphs = {}


def glyphs(text, space=1.0):
    """Triangles of a line of text; capitals are 1 high and stand on 0."""
    key = (text, space)
    if key not in _glyphs:
        curve = bpy.data.curves.new("text", "FONT")
        curve.body = text
        curve.font = next((f for f in bpy.data.fonts if f.filepath == FONT), None) or bpy.data.fonts.load(FONT)
        curve.resolution_u = 3
        curve.space_character = space
        o = bpy.data.objects.new("text", curve)
        m = bpy.data.meshes.new_from_object(o)
        m.calc_loop_triangles()
        p = np.array([v.co for v in m.vertices])
        t = np.array([tuple(l.vertices) for l in m.loop_triangles])
        a, b, c = p[t[:, 0]], p[t[:, 1]], p[t[:, 2]]
        back = np.cross(b - a, c - a)[:, 2] < 0
        t[back] = t[back][:, ::-1]
        # Capitals of DejaVu are 0.729 of its size; Blender scales the font box.
        if "H" not in _glyphs and text != "H":
            glyphs("H")
        tall = _glyphs["H"] if text != "H" else p[:, 1].max()
        if text == "H":
            _glyphs["H"] = tall
        _glyphs[key] = (p / tall, t)
        bpy.data.objects.remove(o)
        bpy.data.curves.remove(curve)
        bpy.data.meshes.remove(m)
    return _glyphs[key]


# --- Signs ------------------------------------------------------------------------


class Signs:
    """One picture for all printed panels. A panel is
    name: (pixels wide, pixels high, background, ink, lines, picture)."""

    def __init__(self, panels, size=2048, scale=0.8):
        self.panels = {k: (round(w * scale), round(h * scale), *rest) for k, (w, h, *rest) in panels.items()}
        self.size, self.at = size, {}
        x = y = row = 0
        for name, panel in sorted(self.panels.items(), key=lambda q: (-q[1][1], q[0])):
            w, h = panel[:2]
            if x + w + 8 > size:
                x, y, row = 0, y + row, 0
            assert y + h + 8 <= size, "too many signs"
            self.at[name] = (x + 4, y + 4, w, h)
            x, row = x + w + 8, max(row, h + 8)

    def draw(self, path):
        image = Image.new("RGB", (self.size, self.size), (128, 128, 128))
        for name, (w, h, back, ink, lines, *picture) in self.panels.items():
            x, y, _, _ = self.at[name]
            panel = Image.new("RGB", (w * 2, h * 2), back)
            draw = ImageDraw.Draw(panel)
            left = 0
            if picture and picture[0]:
                left = picture[0](draw, w * 2, h * 2, ink) or 0
            draw.rectangle((5, 5, w * 2 - 6, h * 2 - 6), outline=ink, width=max(3, h // 32))
            room, tall = w * 2 - left, h * 2 / max(len(lines), 1)
            for i, line in enumerate(lines):
                size = int(tall * 0.62)
                while ImageFont.truetype(FONT, size).getlength(line) > room * 0.88:
                    size -= 1
                draw.text((left + room / 2, h * 2 * 0.04 + tall * 0.92 * (i + 0.5)), line, fill=ink, font=ImageFont.truetype(FONT, size), anchor="mm")
            small = panel.resize((w, h), Image.LANCZOS)
            # The border goes on, so far away nothing bleeds in.
            image.paste(back, (x - 4, y - 4, x + w + 4, y + h + 4))
            image.paste(small, (x, y))
        image.save(path, quality=90, method=6)

    def put(self, mesh, name, center, along, up, width=None, height=None, glow=0.0):
        """A printed face. `along` is the reading direction."""
        x, y, w, h = self.at[name]
        width = width or height * w / h
        height = height or width * h / w
        c, u, v = np.array(center, float), norm(along) * width / 2, norm(up) * height / 2
        s = self.size
        uv = [(x / s, (y + h) / s), ((x + w) / s, (y + h) / s), ((x + w) / s, y / s), (x / s, y / s)]
        mesh.poly([c - u - v, c + u - v, c + u + v, c - u + v], (glow, 0, 0), uv=np.array(uv))


# --- Light ------------------------------------------------------------------------


def _bake(job):
    p, n, start, rays, reach, lamps = job
    k = np.arange(rays) + 0.5
    r, turn = np.sqrt(k / rays), k * math.pi * (3 - math.sqrt(5))
    fan = np.stack([r * np.cos(turn), r * np.sin(turn), np.sqrt(1 - r * r)], 1)
    side = norm(np.cross(n, np.where(np.abs(n[:, 1:2]) > 0.9, (1.0, 0.0, 0.0), (0.0, 1.0, 0.0))))
    other = np.cross(n, side)
    sky, light = np.zeros(len(p)), np.zeros(len(p))
    cast = _TREE.ray_cast
    for i in range(len(p)):
        a = Vector(start[i])
        ways = fan @ np.stack([side[i], other[i], n[i]])
        sky[i] = sum(cast(a, Vector(w), reach)[0] is None for w in ways) / rays
        if len(lamps):
            d = lamps[:, :3] - start[i]
            far = np.linalg.norm(d, axis=1)
            face = (d @ n[i]) / np.maximum(far, 1e-6)
            # Light that bounced around reaches faces turned away as well.
            power = lamps[:, 3] * np.maximum(0.80 * face + 0.20, 0.0) / (1.0 + far * far)
            for j in np.nonzero((power > 0.0006) & (far < lamps[:, 4]))[0]:
                if far[j] < 0.4 or cast(a, Vector(d[j] / far[j]), far[j] - 0.25)[0] is None:
                    light[i] += power[j]
    return sky, light


_TREE = None


BOUNCE = (0.30, 0.10, 0.30, 0.20)


def bake(meshes, blockers=None, lamps=(), rays=48, reach=14.0, workers=3, printed=None):
    """Writes `sky` and `light` to every mesh. Lamps are (x, y, z, power, reach).
    `printed` is the mesh whose UVs are those of a picture."""
    global _TREE
    for m in meshes:
        m.merged()
    solid = [m.merged() for m in (blockers or meshes) if m.count]
    points = np.concatenate([m.p[0] for m in solid])
    base = np.cumsum([0] + [m.count for m in solid])
    faces = np.concatenate([m.t[0] + b for m, b in zip(solid, base)])
    _TREE = BVHTree.FromPolygons(points.tolist(), faces.tolist(), epsilon=0.0)
    lamps = np.array(lamps, float).reshape(-1, 5)
    with multiprocessing.get_context("fork").Pool(workers) as pool:
        for m in meshes:
            if not m.count:
                m.sky = m.light = np.zeros(0)
                continue
            p, n, inner = m.p[0], m.n[0], m.inner[0]
            step = inner - p
            size = np.linalg.norm(step, axis=1, keepdims=True)
            start = p + step * np.minimum(0.2, 0.12 / np.maximum(size, 1e-6)) + n * 0.02
            jobs = [(p[i], n[i], start[i], rays, reach, lamps) for i in np.array_split(np.arange(len(p)), max(1, len(p) // 1500))]
            done = pool.map(_bake, jobs, chunksize=1)
            # What the sky does not light, floors and walls around do a little.
            room = np.round(m.u[0][:, 0] * 255).astype(int) // 32 if printed is not m else np.zeros(len(p), int)
            bounce = np.array(BOUNCE)[np.minimum(room, 3)]
            m.sky = bounce + (1 - bounce) * np.concatenate([d[0] for d in done])
            m.light = np.concatenate([d[1] for d in done])
            # Light that went round a room a few times reaches every corner.
            for r in range(1, 4):
                here = room == r
                if here.any():
                    m.light[here] += 0.30 * m.light[here].mean()


# --- GLB --------------------------------------------------------------------------


class Glb:
    """Nodes with meshes, written without any library so files stay small and the
    same from run to run."""

    def __init__(self):
        self.nodes, self.meshes, self.materials = [], [], []
        self.views, self.accessors, self.data = [], [], bytearray()

    def _put(self, array, kind, component, normalized=False, target=34962, bounds=False):
        blob = array.tobytes()
        while len(self.data) % 4:
            self.data.append(0)
        view = {"buffer": 0, "byteOffset": len(self.data), "byteLength": len(blob), "target": target}
        self.data += blob
        accessor = {"bufferView": len(self.views), "componentType": component, "count": len(array), "type": kind}
        if normalized:
            accessor["normalized"] = True
        if bounds:
            accessor["min"], accessor["max"] = array.min(0).tolist(), array.max(0).tolist()
        self.views.append(view)
        self.accessors.append(accessor)
        return len(self.accessors) - 1

    def primitive(self, m, material):
        m.merged()
        if material not in self.materials:
            self.materials.append(material)
        p, t = m.p[0].astype("<f4"), m.t[0]
        share = lambda v, top: np.round(np.clip(v, 0, 1) * top)
        color = np.concatenate([m.c[0], np.maximum(m.sky, 0.02)[:, None]], 1)
        # The square root spends the few steps of a byte on the dark end.
        light = np.stack([np.sqrt(np.clip(m.light, 0, 1)), np.zeros(m.count)], 1)
        attributes = {
            "POSITION": self._put(p, "VEC3", 5126, bounds=True),
            "NORMAL": self._put(m.n[0].astype("<f4"), "VEC3", 5126),
            "TEXCOORD_0": self._put(share(m.u[0], 65535).astype("<u2"), "VEC2", 5123, True),
            "TEXCOORD_1": self._put(share(light, 65535).astype("<u2"), "VEC2", 5123, True),
            "COLOR_0": self._put(share(color, 255).astype("u1"), "VEC4", 5121, True),
        }
        return {"attributes": attributes, "indices": self._index(t), "material": self.materials.index(material)}

    def _index(self, t):
        small = t.max() < 65535
        return self._put(t.ravel().astype("<u2" if small else "<u4"), "SCALAR", 5123 if small else 5125, target=34963)

    def mesh(self, name, parts):
        """parts: (Mesh, material) pairs; empty ones are left out."""
        primitives = [self.primitive(m, material) for m, material in parts if m.count]
        self.meshes.append({"name": name, "primitives": primitives})
        return len(self.meshes) - 1

    def solid(self, name, m):
        """Only the shape, for collision."""
        m.merged()
        # Corners in the same place are one.
        p, back = np.unique(np.round(m.p[0], 4), axis=0, return_inverse=True)
        at = self._put(p.astype("<f4"), "VEC3", 5126, bounds=True)
        self.meshes.append({"name": name, "primitives": [{"attributes": {"POSITION": at}, "indices": self._index(back.ravel()[m.t[0]])}]})
        return len(self.meshes) - 1

    def node(self, name, mesh=None, at=None, parent=None, turned=False):
        """`turned` is half a turn about the vertical."""
        node = {"name": name}
        if turned:
            node["rotation"] = [0.0, 1.0, 0.0, 0.0]
        if mesh is not None:
            node["mesh"] = mesh
        if at is not None:
            node["translation"] = [float(v) for v in at]
        self.nodes.append(node)
        i = len(self.nodes) - 1
        if parent is not None:
            self.nodes[parent].setdefault("children", []).append(i)
        return i

    def save(self, path):
        children = {c for n in self.nodes for c in n.get("children", ())}
        doc = {
            "asset": {"version": "2.0", "generator": "Lintas Nusa shipkit"},
            "scene": 0, "scenes": [{"nodes": [i for i in range(len(self.nodes)) if i not in children]}],
            "nodes": self.nodes, "meshes": self.meshes,
            "materials": [{"name": n} for n in self.materials],
            "accessors": self.accessors, "bufferViews": self.views, "buffers": [{"byteLength": len(self.data)}],
        }
        text = json.dumps(doc, separators=(",", ":")).encode()
        text += b" " * (-len(text) % 4)
        body = bytes(self.data) + b"\0" * (-len(self.data) % 4)
        with open(path, "wb") as f:
            f.write(struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(body)))
            f.write(struct.pack("<I4s", len(text), b"JSON") + text)
            f.write(struct.pack("<I4s", len(body), b"BIN\0") + body)
