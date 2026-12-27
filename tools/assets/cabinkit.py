"""The inside of the cars: dashboard, steering wheel, seats, doors, belts and floor.

Everything is placed from the seat and the dashboard of a design (carkit.py).
Heights and depths of the dashboard are those of make_car.py, where the driver
sits at (0.37, 0.045, 0.27); `Kit.dash` and `Kit.seat` move them to the car.

The meshes "Cabin" and "SteeringWheel" are drawn by car_cabin.gdshader. It reads
the material from the first UV, as car_cargo.gdshader does: u runs from 0 to 4
within a kind, and each kind starts 4 further on. The alpha of the colour is how
much light reaches a place, see `shade`.
"""

import sys

import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from scipy.spatial import cKDTree

import cabin_print as prints
from make_car import BLACK, CHROME, DARK, GREY, RUBBER, mirrored
from sdf import *

PLAIN, PRINT, WOOD, _, _, GRAIN, LEATHER, WEAVE, FELT, CARPET, THREAD, BRUSHED, GLOSS, SCREEN, HOLES = range(15)
PIANO = (0.010, 0.010, 0.011)
CREAM = (0.42, 0.36, 0.28)
CLOTH_GREY = (0.185, 0.178, 0.168)
RED = (0.45, 0.02, 0.015)
WHITE = (0.75, 0.75, 0.74)
SILVER = (0.30, 0.305, 0.315)

# What a car may choose, and what it gets if it does not.
STANDARD = dict(
    # "modern" has a tablet, "classic" a radio and knobs, "sport" round vents and
    # a deep wheel, "work" and "coach" hard plastic and a long lever.
    style="modern",
    # Of the band across the dashboard and the doors: wood, brushed, gloss, or a colour.
    trim="brushed",
    # Upper and lower half of the dashboard and doors.
    dark=(0.056, 0.056, 0.058),
    low=(0.062, 0.061, 0.061),
    # Seats: sides, middle, their materials, and the shape of the middle.
    sides=(0.045, 0.044, 0.046),
    middle=(0.060, 0.060, 0.064),
    cover="leather",
    inlay="weave",
    quilt="across",
    thread=(0.40, 0.40, 0.41),
    carpet=(0.050, 0.050, 0.053),
    manual=False,
    wheel=0.182,
)
COVERS = {"leather": (LEATHER, 0.55), "weave": (WEAVE, 0.92), "vinyl": (LEATHER, 0.40), "felt": (FELT, 0.95)}


def rounded(points, count):
    """A smooth line through points."""
    from scipy.interpolate import CubicSpline

    points = np.array(points, float)
    along = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(points, axis=0), axis=1))])
    return CubicSpline(along, points)(np.linspace(0, along[-1], count))


def turned(p, turn):
    """About x, like the boxes of sdf.py."""
    c, s = np.cos(turn), np.sin(turn)
    return np.array([p[0], c * p[1] - s * p[2], s * p[1] + c * p[2]])


class Kit:
    def __init__(self, d, part, own=False):
        self.d, self.part = d, part
        self.look = STANDARD | (getattr(d, "cabin", None) or {})
        if not own:
            self.seat, self.dash = np.array(d.seat_move, float), np.array(d.dash_move, float)
            self.x, self.w = d.seat[0], d.dash_wide
        self.nothing = np.zeros(3)

    # --- Shapes ------------------------------------------------------------------

    def add(self, f, low, high, cell, count, color, rough, metal=0.0, kind=GRAIN, by=None, wide=1.0, gap=None, drop=None):
        """A field in the axes of the seat or dashboard. `gap` cuts it that far
        inside the body. `drop` picks triangles to leave out by their middle."""
        by = self.nothing if by is None else by
        size = np.array([wide, 1, 1])

        def g(p):
            v = f((p - by) / size)
            return v if gap is None else np.maximum(v, self.d.body(p) + gap)

        try:
            p, t, n = mesh(g, np.array(low) * size + by, np.array(high) * size + by, cell, count)
        except (ValueError, RuntimeError):
            # Outside the body of this car.
            where = sys._getframe(1).f_code.co_name
            print(f"cabin: {where}: nothing left of a part at {np.round((np.array(low) + high) / 2, 2)}")
            return g
        if drop is not None:
            t = t[~drop(p[t].mean(1))]
        self.part.raw(p, t, n, color, rough, metal, uv=np.tile((4.0 * kind, 0.0), (len(p), 1)))
        return g

    def slab(self, center, half, color, rough=0.5, metal=0.0, bevel=0.002, kind=PLAIN, turn=0.0, by=None, seed=0):
        from truckkit import slab

        slab(self.part, np.array(center, float) + (0 if by is None else by), half, color, rough, metal, bevel, kind, turn, seed=seed)

    def print(self, area, center, across, up, color=WHITE, by=None, kind=PRINT, rough=0.5):
        """A picture from cabin.webp: `across` and `up` are half its size."""
        center = np.array(center, float) + (0 if by is None else by)
        across, up = np.array(across, float), np.array(up, float)
        p = np.array([center - across - up, center + across - up, center + across + up, center - across + up])
        n = np.cross(across, up)
        a, b, c, e = area
        wide, tall = prints.SHEET, prints.SHEET // 2 + 2 * prints.CELL
        # The exporter turns v upside down.
        uv = [(4 * kind + u / wide, 1 - v / tall) for u, v in ((a, e), (c, e), (c, b), (a, b))]
        self.part.raw(p, [(0, 1, 2), (0, 2, 3)], np.tile(n / np.linalg.norm(n), (4, 1)), color, rough, 0.0, uv=uv)

    def icon(self, name, center, size=0.007, turn=0.0, color=WHITE, by=None):
        self.print(prints.area_of(name), center, (size, 0, 0), turned((0, size, 0), turn), color, by)

    def tube(self, points, r, color, rough=0.5, metal=0.0, sides=6, kind=PLAIN, by=None):
        """Along points; v is the way along it in metres."""
        from truckkit import raw

        points = np.array(points, float) + (0 if by is None else by)
        way = np.gradient(points, axis=0)
        way /= np.maximum(np.linalg.norm(way, axis=1, keepdims=True), 1e-9)
        side = np.cross(way, np.where(np.abs(way[:, 1:2]) > 0.9, (1.0, 0.0, 0.0), (0.0, 1.0, 0.0)))
        side /= np.linalg.norm(side, axis=1, keepdims=True)
        other = np.cross(way, side)
        along = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(points, axis=0), axis=1))])
        a = np.arange(sides + 1) * 2 * np.pi / sides
        n = np.cos(a)[None, :, None] * side[:, None] + np.sin(a)[None, :, None] * other[:, None]
        p = points[:, None] + n * r
        m = sides + 1
        faces = [f for i in range(len(points) - 1) for j in range(sides) for f in ((i * m + j, i * m + m + j, i * m + m + j + 1), (i * m + j, i * m + m + j + 1, i * m + j + 1))]
        uv = np.stack([np.full(p.shape[:2], 4.0 * kind), np.broadcast_to(along[:, None], p.shape[:2])], -1)
        raw(self.part, p.reshape(-1, 3), faces, n.reshape(-1, 3), color, rough, metal, uv.reshape(-1, 2))

    def strap(self, points, half, color):
        """A flat band along points, seen from both sides."""
        from truckkit import grid

        points, half = np.array(points, float), np.array(half, float)
        way = np.gradient(points, axis=0)
        out = np.cross(way, half)
        out /= np.linalg.norm(out, axis=1, keepdims=True)
        for side in (-1, 1):
            rows = points + out * side * 0.0008
            grid(self.part, np.stack([rows - half, rows, rows + half], 1), color, 0.55, kind=WEAVE, up=tuple(out[len(out) // 2] * side))

    def thread(self, points, f=None, count=None, by=None, color=None):
        """A row of stitches, on the surface of `f` if given."""
        points = rounded(points, count or max(8, int(np.linalg.norm(np.diff(np.array(points, float), axis=0), axis=1).sum() / 0.02)))
        if f is not None:
            for _ in range(6):
                points = points - gradient(f, points) * (f(points)[:, None].clip(-0.01, 0.01) - 0.0004)
        self.tube(points, 0.0011, color or self.look["thread"], 0.8, sides=4, kind=THREAD, by=by)

    def lathe(self, center, profile, color, rough=0.5, metal=0.0, axis=2, sides=28, ribs=0, kind=PLAIN, turn=0.0, by=None, sign=1):
        """(radius, height) turned about an axis; `ribs` around the widest part."""
        from truckkit import raw

        profile = np.array(profile, float)
        # Each edge gets normals of its own, so that corners stay sharp.
        rows = [(a, b) for a, b in zip(profile, profile[1:]) if np.hypot(*(b - a)) > 1e-6]
        if ribs:
            sides = ribs * 4
        angle = np.arange(sides + 1) * 2 * np.pi / sides
        wave = 1 + (0.035 * np.sign(np.sin(angle * ribs + 0.4)) if ribs else 0)
        widest = profile[:, 0].max()
        points, normals, faces = [], [], []
        for a, b in rows:
            out = np.array([b[1] - a[1], a[0] - b[0]])
            out = out / np.hypot(*out)
            base = len(points)
            for r, h in (a, b):
                k = wave if ribs and r > widest * 0.93 else np.ones(sides + 1)
                for c, s, w in zip(np.cos(angle), np.sin(angle), k):
                    points.append((r * w * c, r * w * s, h * sign))
                    normals.append((out[0] * c, out[0] * s, out[1] * sign))
            m = sides + 1
            faces += [f for j in range(sides) for f in ((base + j, base + j + 1, base + m + j + 1), (base + j, base + m + j + 1, base + m + j))]
        order = {0: (2, 0, 1), 1: (0, 2, 1), 2: (0, 1, 2)}[axis]
        p, n = np.array(points)[:, order], np.array(normals)[:, order]
        center = np.array(center, float) + (0 if by is None else by)
        raw(self.part, p, faces, n, color, rough, metal, np.tile((4.0 * kind, 0.0), (len(p), 1)), center, turn)

    # --- Things made of them -----------------------------------------------------

    def trim(self):
        """Colour, roughness, metal and kind of the band across everything."""
        return {
            "wood": ((1.0, 1.0, 1.0), 0.18, 0.0, WOOD),
            "brushed": (SILVER, 0.42, 0.75, BRUSHED),
            "gloss": (PIANO, 0.06, 0.0, GLOSS),
        }.get(self.look["trim"]) or (self.look["trim"], 0.35, 0.0, GLOSS)

    def vent(self, x, h, z, half, by, rows=4, frame=None, turn=0.0):
        """Slats in a frame, with a tab to turn them."""
        w, t = half
        frame = frame or (DARK, 0.45, 0.0)
        at = lambda dx, dy, dz: np.array([x, h, z]) + turned((dx, dy, dz), turn)
        self.slab(at(0, 0, -0.024), (w, t, 0.003), (0.004, 0.004, 0.004), 1.0, by=by, turn=turn)
        for s in (-1, 1):
            self.slab(at(0, s * (t + 0.002), -0.010), (w + 0.006, 0.004, 0.017), *frame, by=by, turn=turn)
            self.slab(at(s * (w + 0.003), 0, -0.010), (0.004, t + 0.002, 0.017), *frame, by=by, turn=turn)
        for i in range(rows):
            self.slab(at(0, t * (2 * (i + 0.5) / rows - 1), -0.004), (w, 0.0011, 0.008), DARK, 0.4, bevel=0.0008, by=by, turn=turn + 0.12)
        for dx in np.linspace(-w, w, 7)[1:-1]:
            self.slab(at(dx, 0, -0.017), (0.0009, t, 0.005), DARK, 0.5, bevel=0.0006, by=by, turn=turn)
        self.slab(at(0, 0, 0.003), (0.0075, 0.0055, 0.006), GREY, 0.35, by=by, turn=turn)
        # A wheel to shut it.
        self.lathe(at(w + 0.012, 0, -0.004), [(0, -0.003), (0.011, -0.003), (0.011, 0.003), (0, 0.003)], DARK, 0.6, axis=0, ribs=9, by=by)

    def round_vent(self, x, h, z, r, by, ring=(SILVER, 0.22, 0.95)):
        self.lathe((x, h, z), [(r, -0.03), (r, 0.004), (r + 0.003, 0.008), (r + 0.009, 0.008), (r + 0.012, 0.002), (r + 0.012, -0.03)], *ring, by=by, sides=40)
        self.lathe((x, h, z - 0.026), [(r, 0.0), (0, 0.0)], (0.004, 0.004, 0.004), 1.0, by=by)
        for a in np.linspace(-0.72, 0.72, 5):
            self.slab((x, h + a * r, z - 0.006), (r * np.sqrt(1 - a * a), 0.0012, 0.009), DARK, 0.4, bevel=0.0008, by=by, turn=0.15)
        self.slab((x, h, z - 0.014), (0.0012, r, 0.006), DARK, 0.5, bevel=0.0008, by=by)
        self.lathe((x, h, z - 0.003), [(0.009, -0.008), (0.009, 0.004), (0.006, 0.006), (0, 0.006)], *ring, by=by, sides=20)

    def knob(self, x, h, z, r, by, turn=0.0, ring=True, mark=0.3):
        face = np.array([x, h, z])
        if ring:
            self.print(prints.CLIMATE, face + (0, 0, 0.0006), (r * 1.62, 0, 0), (0, r * 1.62, 0), by=by)
        self.lathe(face, [(r, 0), (r, 0.013), (r * 0.94, 0.016), (r * 0.86, 0.0165), (0, 0.0165)], (0.035, 0.035, 0.037), 0.45, ribs=18, by=by)
        self.lathe(face, [(r * 1.08, 0), (r * 1.08, 0.0025), (r * 0.98, 0.0035)], SILVER, 0.25, 0.9, by=by, sides=36)
        c, s = np.sin(mark), np.cos(mark)
        self.tube([face + (c * r * 0.42, s * r * 0.42, 0.0168), face + (c * r * 0.86, s * r * 0.86, 0.0168)], 0.0009, WHITE, 0.5, sides=4, by=by)

    def button(self, x, h, z, half, name, by, turn=0.0, color=None, ink=WHITE, size=None):
        n = turned((0, 0, 1), turn)
        self.slab((x, h, z), (half[0], half[1], 0.0045), color or (0.022, 0.022, 0.024), 0.42, bevel=0.0014, by=by, turn=turn)
        if name:
            self.icon(name, np.array([x, h, z]) + n * 0.0049, size or min(half) * 0.80, turn, ink, by)

    # --- The dashboard -----------------------------------------------------------

    def dashboard(self):
        k, w, by = self.look, self.w, self.dash
        style = k["style"]
        soft = k["cover"] == "leather" and style == "modern"
        upper = (LEATHER if soft else GRAIN, 0.62 if soft else 0.74)
        # Over the dials, which are not stretched with the rest.
        hx = self.x / w
        shelf = box((0, 0.416, -0.82), (0.84, 0.040, 0.325), 0.034)
        hood = box((hx, 0.470, -0.632), (0.178 / w, 0.053, 0.135), 0.045)
        face = box((hx, 0.446, -0.505), (0.151 / w, 0.057, 0.060), 0.010)
        if style in ("classic", "work", "coach"):
            # One long binnacle with square corners.
            shelf = box((0, 0.414, -0.82), (0.84, 0.040, 0.325), 0.016)
            hood = box((hx, 0.466, -0.632), (0.190 / w, 0.052, 0.125), 0.018)
        pad = minus(union(shelf, hood, r=0.055), face, r=0.006)
        self.add(pad, (-0.92, 0.35, -1.17), (0.92, 0.56, -0.44), 0.0095, 9500, k["dark"], upper[1], kind=upper[0], by=by, wide=w, gap=0.030)
        inner = np.array([w, 1, 1])
        if soft:
            for a, b in ((-0.80, hx - 0.225 / w), (hx + 0.225 / w, 0.80)):
                self.thread([(a, 0.440, -0.500), ((a + b) / 2, 0.440, -0.500), (b, 0.440, -0.500)], lambda p: pad(p / inner), by=by, count=int((b - a) / 0.02) + 4) if b - a > 0.05 else None
        # Behind the gaps it is dark.
        self.add(box((0, 0.295, -0.76), (0.81, 0.140, 0.222), 0.02), (-0.9, 0.13, -1.05), (0.9, 0.46, -0.50), 0.02, 900, (0.008, 0.008, 0.008), 1.0, kind=PLAIN, by=by, wide=w, gap=0.05)
        color, rough, metal, kind = self.trim()
        band = box((0, 0.351, -0.70), (0.815, 0.0225, 0.190), 0.010)
        if kind == WOOD:
            # One board, so that the grain runs along it.
            self.slab((0, 0.351, -0.520), (0.78 * w, 0.0225, 0.010), color, rough, metal, bevel=0.004, kind=WOOD, by=by, seed=5)
        else:
            self.add(band, (-0.9, 0.31, -0.95), (0.9, 0.39, -0.48), 0.008, 2200, color, rough, metal, kind=kind, by=by, wide=w, gap=0.034)
        low = box((0, 0.232, -0.705), (0.815, 0.0885, 0.200), 0.045 if style == "modern" else 0.022)
        self.add(low, (-0.92, 0.13, -0.95), (0.92, 0.34, -0.48), 0.0105, 4200, k["low"], 0.78, by=by, wide=w, gap=0.034)

        # Glove box, with a dark line around the lid.
        gx, gw = -0.43 * w, 0.215 * w
        self.slab((gx, 0.236, -0.5075), (gw + 0.0045, 0.0665, 0.004), (0.006, 0.006, 0.006), 1.0, by=by, bevel=0.002)
        self.slab((gx, 0.236, -0.5030), (gw, 0.062, 0.0065), k["low"], 0.76, kind=GRAIN, by=by, bevel=0.005)
        self.slab((gx, 0.279, -0.4955), (0.050, 0.0085, 0.0015), (0.010, 0.010, 0.010), 0.8, by=by)
        self.slab((gx, 0.2835, -0.4930), (0.046, 0.0045, 0.0035), *((SILVER, 0.3, 0.9) if style == "modern" else (DARK, 0.4, 0.0)), by=by)
        self.print(prints.AIRBAG, (gx, 0.437, -0.4925), (0.019, 0, 0), (0, 0.00475, 0), (0.30, 0.30, 0.31), by=by) if style in ("modern", "sport") else None

        # Vents at both ends.
        ends = (-0.70 * w, 0.715 * w)
        for x in ends:
            if style == "sport":
                self.round_vent(x, 0.352, -0.500, 0.036, by)
            else:
                self.vent(x, 0.352, -0.496, (0.052, 0.026), by, frame=(SILVER, 0.28, 0.9) if style == "modern" else None)
        # Below the wheel: switches, and the lever of the bonnet.
        sx = self.x + 0.235 if style != "coach" else self.x + 0.26
        if sx + 0.06 < 0.80 * w:
            self.slab((sx, 0.262, -0.503), (0.062, 0.017, 0.004), (0.016, 0.016, 0.017), 0.5, by=by)
            for i, name in enumerate(("level", "stability", "mirror")):
                self.button(sx - 0.039 + i * 0.039, 0.262, -0.4985, (0.0165, 0.0130), name, by)
        self.slab((self.x - 0.02, 0.170, -0.505), (0.09, 0.0022, 0.004), (0.010, 0.010, 0.010), 0.9, by=by)

    def stack(self):
        """Middle of the dashboard: screen or radio, air vents and heating."""
        k, by = self.look, self.dash
        style, x = k["style"], -0.02
        color, rough, metal, kind = self.trim()
        z = -0.480
        tall = 0.408 if style != "modern" else 0.380
        body = box((x, (tall + 0.145) / 2, -0.545), (0.130, (tall - 0.145) / 2, 0.065), 0.014)
        self.add(body, (x - 0.15, 0.13, -0.63), (x + 0.15, tall + 0.02, -0.46), 0.0075, 1800, k["dark"], 0.72, by=by)
        for s in (-1, 1):
            self.slab((x + s * 0.1275, (tall + 0.145) / 2, -0.4835), (0.0035, (tall - 0.145) / 2 - 0.012, 0.0060), *((SILVER, 0.26, 0.92) if style in ("modern", "sport") else (DARK, 0.4, 0.0)), by=by)

        if style == "modern":
            # A tablet that stands before the edge of the dashboard.
            turn = -0.10
            middle = np.array([x, 0.458, -0.474])
            self.slab(middle, (0.133, 0.0815, 0.0075), PIANO, 0.10, bevel=0.005, kind=GLOSS, by=by, turn=turn)
            n = turned((0, 0, 1), turn)
            self.print(prints.TABLET, middle + n * 0.0079 + turned((0, 0.0025, 0), turn), (0.1245, 0, 0), turned((0, 0.0745, 0), turn), by=by, kind=SCREEN, rough=0.08)
            for s in (-1, 1):
                self.vent(x + s * 0.061, 0.340, z + 0.001, (0.045, 0.021), by, rows=3)
            self.button(x, 0.340, z + 0.002, (0.009, 0.020), "hazard", by, color=RED, size=0.0068)
            top = 0.292
        elif style == "sport":
            self.slab((x, 0.352, z), (0.112, 0.036, 0.003), PIANO, 0.12, kind=GLOSS, by=by)
            self.print(prints.RADIO, (x, 0.352, z + 0.0035), (0.082, 0, 0), (0, 0.0305, 0), by=by, kind=SCREEN, rough=0.1)
            for s in (-1, 1):
                self.knob(x + s * 0.099, 0.352, z + 0.003, 0.0085, by, ring=False)
            top = 0.283
        else:
            # A radio with two knobs and a row of keys, and a slot for tapes.
            self.slab((x, 0.350, z), (0.098, 0.030, 0.004), (0.014, 0.014, 0.015), 0.38, by=by)
            self.print(prints.RADIO, (x, 0.3595, z + 0.0045), (0.046, 0, 0), (0, 0.0135, 0), by=by, kind=SCREEN, rough=0.15)
            for s in (-1, 1):
                self.knob(x + s * 0.080, 0.352, z + 0.004, 0.0115, by, ring=False)
            for i in range(6):
                self.slab((x - 0.045 + i * 0.018, 0.332, z + 0.0055), (0.0078, 0.0042, 0.003), GREY, 0.45, by=by)
            top = 0.285
        # Heating.
        wood = kind == WOOD and style != "modern"
        self.slab((x, top - 0.005, z + 0.0005), (0.112, 0.034, 0.0035), *(((1, 1, 1), 0.2, 0.0) if wood else (PIANO, 0.14, 0.0)), kind=WOOD if wood else GLOSS, by=by, seed=9)
        for i, name in enumerate(("feet", "fan", "face")):
            kx = x + (i - 1) * 0.074
            self.knob(kx, top - 0.004, z + 0.004, 0.0185, by, mark=(-1.2, 0.5, 1.6)[i])
        keys = ("ac", "recirculate", "front_heat", "rear_heat", "seat") if style in ("modern", "sport") else ("ac", "recirculate", "hazard", "lamp", "fog")
        for i, name in enumerate(keys):
            self.button(x - 0.086 + i * 0.043, top - 0.058, z + 0.001, (0.0195, 0.0105), name, by, color=RED if name == "hazard" else None)
        # A tray with sockets.
        h = top - 0.099
        self.slab((x, h, z - 0.001), (0.102, 0.0205, 0.003), (0.006, 0.006, 0.006), 0.95, by=by)
        self.slab((x, h - 0.0205, z + 0.012), (0.106, 0.003, 0.014), k["dark"], 0.7, kind=GRAIN, by=by)
        self.lathe((x - 0.065, h + 0.001, z + 0.002), [(0.0145, 0), (0.0145, 0.006), (0.0115, 0.006), (0.0115, 0.001), (0, 0.001)], DARK, 0.4, by=by, sides=24)
        self.slab((x + 0.055, h + 0.003, z + 0.0025), (0.017, 0.009, 0.002), DARK, 0.4, by=by)
        self.icon("usb", (x + 0.055, h + 0.003, z + 0.0050), 0.009, by=by)

    def column(self):
        """Dials get rims, the column its cover, stalks and the lock."""
        by, sx = self.dash, self.x
        for s in (-1, 1):
            a = np.linspace(0, 2 * np.pi, 41)
            lean = 0.25
            ring = np.stack([sx + s * 0.0682 + 0.0452 * np.cos(a), 0.447 + 0.0452 * np.sin(a) * np.cos(lean), -0.5335 - 0.0452 * np.sin(a) * np.sin(lean)], 1)
            self.tube(ring, 0.0016, SILVER, 0.18, 0.95, sides=6, by=by)
        cover = union(box((sx, 0.392, -0.485), (0.046, 0.034, 0.075), 0.022, turn=-0.42), box((sx, 0.358, -0.560), (0.055, 0.045, 0.06), 0.025), r=0.03)
        self.add(cover, (sx - 0.09, 0.29, -0.64), (sx + 0.09, 0.47, -0.38), 0.0065, 1500, self.look["dark"], 0.68, by=by)
        for s in (-1, 1):
            stalk = union(capsule((sx + s * 0.030, 0.412, -0.452), (sx + s * 0.150, 0.436, -0.446), 0.0062, 0.0075), box((sx + s * 0.158, 0.4375, -0.4455), (0.021, 0.0105, 0.0085), 0.0075), r=0.008)
            self.add(stalk, (sx + min(s * 0.02, s * 0.19), 0.39, -0.47), (sx + max(s * 0.02, s * 0.19), 0.46, -0.42), 0.0036, 700, (0.022, 0.022, 0.024), 0.40, kind=PLAIN, by=by)
            self.icon("lamp" if s > 0 else "mirror", (sx + s * 0.160, 0.4385, -0.4366), 0.0065, by=by)
        # The key turns in a ring on the left, where the hand of a driver on the
        # right finds it.
        self.lathe((sx + 0.052, 0.385, -0.462), [(0.015, -0.01), (0.015, 0.004), (0.012, 0.006), (0.006, 0.006), (0, 0.004)], SILVER, 0.3, 0.9, by=by, sides=24)
        self.slab((sx + 0.052, 0.385, -0.446), (0.0045, 0.013, 0.010), (0.018, 0.018, 0.018), 0.4, by=by)
        self.tube([(sx + 0.052, 0.374, -0.440), (sx + 0.055, 0.350, -0.436), (sx + 0.054, 0.318, -0.438)], 0.0016, SILVER, 0.3, 0.9, by=by)
        self.slab((sx + 0.054, 0.303, -0.438), (0.011, 0.016, 0.0025), (0.11, 0.045, 0.020), 0.6, by=by, bevel=0.002)

    # --- Between the seats -------------------------------------------------------

    def console(self):
        k, by, style = self.look, self.seat, self.look["style"]
        color, rough, metal, kind = self.trim()
        work = style in ("work", "coach")
        # Down from the dashboard to between the seats.
        gap = self.dash - self.seat
        top = np.array([-0.02, 0.165, -0.545]) + gap
        a = box((0, 0.045, -0.12), (0.108, 0.112, 0.46), 0.022)
        bridge = capsule(top + (0, -0.02, -0.01), (0, 0.05, -0.50), 0.085)
        base = union(a, bridge, r=0.05)
        if work:
            # The engine is below: a wide cover, and no box for the elbow.
            base = box((0, -0.045, -0.16), (0.200, 0.105, 0.50), 0.05)
        low = np.minimum((-0.24, -0.17, -0.70), top - 0.13)
        high = np.maximum((0.24, 0.20, 0.38), top + 0.13)
        self.add(lambda p: np.maximum(base(p), (p[:, 2] < top[2] - 0.05) * 1.0), low, high, 0.010, 3000, k["low"], 0.75, kind=LEATHER if work else GRAIN, by=by)
        deck = 0.062 if work else 0.158
        if not work:
            self.slab((0, deck + 0.0015, -0.185), (0.082, 0.004, 0.205), color, rough, metal, bevel=0.003, kind=kind, by=by, seed=3)
        # The lever.
        z = -0.235
        if k["manual"]:
            tall = 0.40 if work else 0.150
            lean = -0.10 if work else -0.012
            self.lathe((0, deck + 0.004, z), [(0.062, 0), (0.060, 0.006), (0.052, 0.008)], SILVER if not work else DARK, 0.3, 0.9 if not work else 0.0, axis=1, by=by, sides=32)
            boot = [(0.050 * (1 - t) ** 0.8 + 0.010 + 0.0035 * np.sin(t * 22), 0.006 + t * (0.085 if not work else 0.14)) for t in np.linspace(0, 1, 13)]
            self.lathe((0, deck, z), boot, (0.030, 0.030, 0.031), 0.7, axis=1, by=by, kind=LEATHER, sides=20)
            tip = np.array([0, deck + tall, z + lean])
            self.tube(rounded([(0, deck + 0.05, z), (0, deck + tall * 0.6, z + lean * 0.35), tip], 10), 0.0065, CHROME, 0.15, 1.0, sides=10, by=by)
            ball = union(ellipsoid(tip + (0, 0.018, 0), (0.0255, 0.027, 0.0255)), capsule(tip - (0, 0.012, 0), tip, 0.012, 0.018), r=0.01)
            self.add(ball, tip - 0.04, tip + 0.06, 0.0042, 700, (0.022, 0.022, 0.023), 0.30, kind=PLAIN, by=by)
            self.print(prints.PATTERN, tip + (0, 0.0456, 0), (0.0135, 0, 0), (0, 0, -0.0135), by=by)
        else:
            self.slab((0, deck + 0.0065, z + 0.005), (0.046, 0.0025, 0.085), PIANO, 0.10, bevel=0.002, kind=GLOSS, by=by)
            self.slab((0.006, deck + 0.0092, z + 0.005), (0.0065, 0.0010, 0.060), (0.004, 0.004, 0.004), 1.0, bevel=0.0008, by=by)
            self.print(prints.GATE, (0.029, deck + 0.0094, z + 0.005), (0.0115, 0, 0), (0, 0, -0.046), by=by)
            tip = np.array([0.006, deck + 0.108, z + 0.020])
            self.tube([(0.006, deck, z + 0.030), tip], 0.0075, CHROME, 0.15, 1.0, sides=12, by=by)
            grip = union(box(tip + (0, 0.018, 0.004), (0.021, 0.030, 0.024), 0.017, turn=-0.15), box(tip + (0, 0.036, -0.008), (0.020, 0.014, 0.030), 0.012, turn=-0.1), r=0.014)
            self.add(grip, tip - 0.06, tip + 0.075, 0.0045, 1000, (0.030, 0.030, 0.031), 0.55, kind=LEATHER, by=by)
            self.slab(tip + (0.0205, 0.030, -0.006), (0.002, 0.008, 0.010), SILVER, 0.25, 0.9, by=by)
        if work:
            # A tray for papers and a bottle.
            self.slab((0, deck + 0.012, 0.10), (0.125, 0.004, 0.10), (0.020, 0.020, 0.021), 0.7, by=by)
            for s in (-1, 1):
                self.slab((s * 0.125, deck + 0.026, 0.10), (0.003, 0.016, 0.10), (0.020, 0.020, 0.021), 0.7, by=by)
            self.slab((-0.03, deck + 0.019, 0.10), (0.060, 0.003, 0.085), (0.55, 0.53, 0.46), 0.9, by=by, bevel=0.001)
            return
        # Two cups, a brake, and a box to lean on.
        for i, dz in enumerate((-0.062, 0.022)):
            self.lathe((-0.030, deck + 0.004, dz), [(0.0405, 0), (0.0405, 0.0045), (0.0365, 0.0045), (0.0365, 0.0012), (0, 0.0012)], SILVER, 0.28, 0.9, axis=1, by=by, sides=36)
            self.lathe((-0.030, deck + 0.0068, dz), [(0.0362, 0), (0, 0)], (0.004, 0.004, 0.004), 1.0, axis=1, by=by, sides=28)
        if style == "modern" and not k["manual"]:
            self.button(0.050, deck + 0.0085, -0.045, (0.016, 0.016), "park", by, turn=-1.5708)
        else:
            lever = union(capsule((0.052, deck + 0.012, -0.055), (0.052, deck + 0.040, 0.040), 0.0095), capsule((0.052, deck + 0.040, 0.040), (0.052, deck + 0.030, -0.075), 0.0), r=0.0)
            lever = capsule((0.052, deck + 0.012, 0.075), (0.052, deck + 0.058, -0.075), 0.0135, 0.0125)
            self.add(lever, (0.02, deck - 0.01, -0.10), (0.085, deck + 0.09, 0.10), 0.0045, 700, (0.030, 0.030, 0.031), 0.55, kind=LEATHER, by=by)
            self.lathe((0.052, deck + 0.0600, -0.0865), [(0, -0.012), (0.0062, -0.012), (0.0062, 0.004)], CHROME, 0.15, 1.0, by=by, turn=0.30, sides=16)
        cover, shine = COVERS[k["cover"]]
        lid = box((0, 0.214, 0.262), (0.094, 0.034, 0.158), 0.024)
        self.add(box((0, 0.120, 0.262), (0.088, 0.075, 0.150), 0.015), (-0.11, 0.03, 0.09), (0.11, 0.21, 0.43), 0.010, 700, k["low"], 0.75, by=by)
        self.add(lid, (-0.12, 0.16, 0.08), (0.12, 0.27, 0.44), 0.0075, 1500, k["sides"], shine, kind=cover, by=by)
        for s in (-1, 1):
            self.thread([(s * 0.066, 0.248, 0.125), (s * 0.066, 0.250, 0.26), (s * 0.066, 0.248, 0.40)], lid, by=by)

    # --- Seats and belts ---------------------------------------------------------

    def one_seat(self, x, z, w=1.0, cell=0.0105, count=(3600, 4200), back=True):
        k, by = self.look, self.seat
        main, inlay = COVERS[k["cover"]], COVERS[k["inlay"]]
        lean, sport = 0.30, k["style"] == "sport"
        side = 0.200 * w
        wide = 0.158 * w
        pleat = {"across": 0.062, "along": 0.055, "plain": 0.0}[k["quilt"]]

        def sewn(f, up):
            """Seams with padding between them. `up` maps points to the cloth."""
            if not pleat:
                return f
            step = 2 * np.pi / pleat

            def g(p):
                a, b = up(p)
                if k["quilt"] == "across":
                    v = np.abs(np.sin(b * step / 2))
                else:
                    v = np.abs(np.sin(a * step / 2))
                return f(p) + 0.0052 * (1 - v) ** 2
            return g

        c, s = np.cos(lean), np.sin(lean)
        seat = box((x, 0.050, z - 0.005), (wide, 0.068, 0.250), 0.045, turn=0.08)
        rest = box((x, 0.385, z + 0.330), (wide, 0.300, 0.058), 0.045, turn=lean)
        middle = union(sewn(seat, lambda p: (p[:, 0] - x, p[:, 2] - z)), sewn(rest, lambda p: (p[:, 0] - x, (p[:, 1] - 0.4) * c - (p[:, 2] - z - 0.33) * -s)), r=0.012)
        self.add(middle, (x - 0.24, -0.05, z - 0.29), (x + 0.24, 0.76, z + 0.55), cell, count[0], k["middle"], inlay[1], kind=inlay[0], by=by, gap=0.05)
        high = 0.032 if sport else 0.018
        sides = []
        for q in (-1, 1):
            sides += [box((x + q * side, 0.060 + high / 2, z - 0.005), (0.050, 0.070 + high / 2, 0.252), 0.040, turn=0.08)]
            sides += [box((x + q * side, 0.370, z + 0.316 - high / 2), (0.048, 0.285, 0.066 + high / 2), 0.040, turn=lean)]
        shoulder = box((x, 0.655, z + 0.424), (0.165 * w, 0.060, 0.052), 0.045, turn=lean)
        front = box((x, 0.038, z - 0.262), (0.20 * w, 0.060, 0.034), 0.030, turn=0.08)
        around = union(*sides, shoulder, front, r=0.030)
        cut = minus(around, box((x, 0.050, z - 0.005), (wide - 0.004, 0.30, 0.232), 0.02, turn=0.08), r=0.004)
        self.add(cut, (x - 0.31, -0.06, z - 0.33), (x + 0.31, 0.80, z + 0.58), cell, count[1], k["sides"], main[1], kind=main[0], by=by, gap=0.05)
        # Headrest on two posts.
        head = box((x, 0.815, z + 0.462), (0.128, 0.082, 0.044), 0.038, turn=0.14)
        self.add(head, (x - 0.16, 0.70, z + 0.38), (x + 0.16, 0.93, z + 0.55), cell, 900, k["sides"], main[1], kind=main[0], by=by, gap=0.05)
        for q in (-1, 1):
            self.tube([(x + q * 0.048, 0.66, z + 0.440), (x + q * 0.048, 0.78, z + 0.458)], 0.006, CHROME, 0.15, 1.0, sides=8, by=by)
            at = lambda h: (x + q * (wide - 0.006), h, z + 0.330 - 0.066 - (h - 0.385) * -s / c)
            self.thread([at(0.16), at(0.36), at(0.60)], cut, by=by) if back else None
        if back:
            # Shell behind, the base with its rails and levers.
            shell = box((x, 0.380, z + 0.398), (0.200 * w, 0.255, 0.020), 0.018, turn=lean)
            self.add(shell, (x - 0.25, 0.08, z + 0.24), (x + 0.25, 0.68, z + 0.56), 0.013, 700, DARK, 0.7, by=by)
            for q in (-1, 1):
                self.slab((x + q * 0.205 * w, -0.040, z + 0.01), (0.022, 0.050, 0.215), DARK, 0.65, kind=GRAIN, by=by, bevel=0.012)
                self.slab((x + q * 0.16, -0.125, z), (0.016, 0.040, 0.23), (0.10, 0.10, 0.10), 0.45, 0.7, by=by)
            out = 1 if x > 0 else -1
            self.lathe((x + out * 0.227 * w, -0.030, z + 0.205), [(0.026, 0), (0.026, 0.010), (0.020, 0.014), (0, 0.014)], DARK, 0.5, axis=0, ribs=14, by=by, sign=out)
            self.slab((x + out * 0.235 * w, -0.035, z - 0.03), (0.006, 0.0085, 0.065), DARK, 0.45, by=by, bevel=0.004)

    def seats(self):
        by, d = self.seat, self.d
        for x in (-self.x, self.x):
            self.one_seat(x, 0.27)
        for row in d.rows:
            z = 0.27 + row
            for x, w in ((-0.42, 1.0), (0.42, 1.0), (0.0, 0.78)):
                self.one_seat(x, z, w, 0.018, (900, 1100), back=False)
        self.belts()

    def belts(self):
        """From the pillar down behind the seat, and the buckle beside it."""
        d, by = self.d, self.seat
        cloth = (0.030, 0.030, 0.032)
        for s in (-1, 1):
            z = by[2] + 0.27 + 0.43
            high = min(d.belt + 0.40, d.top - 0.24)
            low = by[1] - 0.10
            hs = np.linspace(high, low, 9)
            wall = d.surface(0, 1, hs, np.full(9, z)) - 0.050
            self.strap(np.stack([wall * s, hs, np.full(9, z)], 1), (0, 0, 0.0235), cloth)
            self.slab(((wall[0] + 0.004) * s, high + 0.012, z), (0.010, 0.026, 0.034), DARK, 0.45, bevel=0.006)
            self.slab(((wall[0] - 0.007) * s, high - 0.004, z), (0.0035, 0.0065, 0.029), CHROME, 0.18, 1.0, bevel=0.003)
            tongue = 4
            self.slab(((wall[tongue] - 0.004) * s, hs[tongue], z), (0.0030, 0.026, 0.026), CHROME, 0.18, 1.0, bevel=0.002)
            self.slab(((wall[tongue] - 0.006) * s, hs[tongue] + 0.022, z), (0.0055, 0.013, 0.030), DARK, 0.45, bevel=0.003)
            x = s * (self.x - 0.252)
            self.tube([(x, -0.10, 0.36), (x, 0.06, 0.345)], 0.008, DARK, 0.5, sides=8, by=by)
            self.slab((x, 0.088, 0.342), (0.0125, 0.034, 0.021), (0.018, 0.018, 0.018), 0.45, by=by, bevel=0.005, turn=0.1)
            self.slab((x, 0.1215, 0.3385), (0.0085, 0.0030, 0.0145), (0.62, 0.02, 0.015), 0.4, by=by, bevel=0.0015, turn=0.1)

    # --- Doors -------------------------------------------------------------------

    def doors(self):
        d, k = self.d, self.look
        seat, dash = self.seat, self.dash
        z0 = dash[2] - 0.62
        rows = [(z0, seat[2] + 0.56)]
        if d.rows and d.rows[0] < 1.2:
            rows.append((seat[2] + 0.66, min(seat[2] + d.rows[0] + 0.36, d.end - 0.75)))
        arm = seat[1] + 0.235
        # Of a truck the wheel arch is below.
        bottom = max(d.floor + 0.10, seat[1] - 0.24)
        top = d.belt - 0.014
        color, rough, metal, kind = self.trim()
        cover, shine = COVERS[k["cover"]]
        for i, (a, b) in enumerate(rows):
            if b - a < 0.35:
                continue
            middle, long = (a + b) / 2, (b - a) / 2

            def panel(h0, h1, thick, z=(a, b), soft=0.012, skin=0.036):
                """A sheet along the wall. Heights and ends are where it stops."""
                mh, hh, mz, hz = (h0 + h1) / 2, (h1 - h0) / 2, (z[0] + z[1]) / 2, (z[1] - z[0]) / 2

                def f(p):
                    v = d.body(p) + skin
                    q = np.stack([-(v + thick), np.abs(p[:, 1] - mh) - hh, np.abs(p[:, 2] - mz) - hz], 0)
                    return np.maximum(np.maximum(smooth_max(smooth_max(q[0], q[1], soft), q[2], soft), v), 0.45 * d.half - np.abs(p[:, 0]))

                return f

            def lay(f, h0, h1, cell, count, *finish, z=(a, b), **more):
                for s in (-1, 1):
                    x0, x1 = sorted((s * 0.45 * d.half, s * (d.half + 0.03)))
                    self.add(f, (x0, h0 - 0.02, z[0] - 0.02), (x1, h1 + 0.02, z[1] + 0.02), cell, count, *finish, **more)

            split = min(arm + 0.050, top - 0.13)
            lay(panel(top - 0.095, top, 0.034, soft=0.022), top - 0.095, top, 0.0105, 1700, k["dark"], 0.72)
            lay(panel(split, top - 0.100, 0.014), split, top - 0.100, 0.0115, 1100, k["middle"] if k["style"] != "work" else k["low"], shine if k["style"] != "work" else 0.78, kind=cover if k["style"] != "work" else GRAIN)
            lay(panel(top - 0.1035, top - 0.0885, 0.026, z=(a + 0.05, b - 0.05), soft=0.004), top - 0.105, top - 0.087, 0.0055, 900, color if kind != WOOD else (0.20, 0.09, 0.035), rough, metal, kind=GLOSS if kind == WOOD else kind, z=(a + 0.05, b - 0.05))
            lay(panel(bottom, split - 0.004, 0.020), bottom, split - 0.004, 0.0125, 1700, k["low"], 0.78)
            # A pocket, open at the top.
            deep = panel(bottom + 0.012, bottom + 0.150, 0.062, z=(middle - long * 0.55, middle + long * 0.72), soft=0.030)
            hollow = panel(bottom + 0.045, bottom + 0.30, 0.050, z=(middle - long * 0.55 + 0.012, middle + long * 0.72 - 0.012), soft=0.02, skin=0.030)
            lay(minus(deep, hollow, r=0.004), bottom, bottom + 0.16, 0.0085, 1700, k["low"], 0.78)

            wall = lambda h, z: float(d.flank(h, z)) - 0.036
            zc = seat[2] + 0.06 if i == 0 else middle + 0.02
            reach = min(0.25, long - 0.06)
            x = wall(arm, zc) - 0.030
            rest = union(box((x, arm, zc), (0.036, 0.024, reach), 0.020), box((x + 0.004, arm - 0.028, zc - reach * 0.3), (0.028, 0.020, reach * 0.62), 0.018), r=0.02)
            inside = lambda p: np.maximum(mirrored(rest)(p), d.body(p) + 0.036)
            for s in (-1, 1):
                x0, x1 = sorted((s * (x - 0.06), s * (x + 0.07)))
                self.add(inside, (x0, arm - 0.07, zc - reach - 0.02), (x1, arm + 0.04, zc + reach + 0.02), 0.0075, 1300, k["sides"] if k["style"] != "work" else k["low"], shine, kind=cover)
                if k["style"] != "work":
                    self.thread([(s * (x - 0.020), arm + 0.02, zc - reach * 0.35), (s * (x - 0.020), arm + 0.02, zc + reach * 0.9)], inside)
                # Switches for the windows, all four for the driver.
                driver = i == 0 and s > 0
                front = zc - reach * 0.66
                self.slab((s * (x - 0.004), arm + 0.0225, front), (0.026, 0.0035, 0.066 if driver else 0.030), PIANO, 0.10, kind=GLOSS, bevel=0.002)
                keys = [(q, dz) for q in (-0.011, 0.011) for dz in (-0.030, 0.004)] if driver else [(0, 0)]
                for q, dz in keys:
                    self.slab((s * (x - 0.004) + q, arm + 0.0290, front + dz), (0.0082, 0.0032, 0.0125), (0.030, 0.030, 0.032), 0.4, bevel=0.0014, turn=0.12)
                    self.print(prints.area_of("window"), (s * (x - 0.004) + q, arm + 0.0326, front + dz), (0.0058, 0, 0), turned((0, 0, -0.0058), 0.12))
                if driver:
                    for q, name in ((-0.011, "lock"), (0.011, "mirror")):
                        self.slab((s * (x - 0.004) + q, arm + 0.0270, front + 0.042), (0.0082, 0.0030, 0.0090), (0.030, 0.030, 0.032), 0.4, bevel=0.0014)
                        self.print(prints.area_of(name), (s * (x - 0.004) + q, arm + 0.0303, front + 0.042), (0.0056, 0, 0), (0, 0, -0.0056))
                # Handle in a bowl, further forward and higher.
                hh, hz = (split + top - 0.10) / 2 + 0.004, zc - reach * 0.92
                hx = wall(hh, hz) - 0.014
                self.slab((s * (hx - 0.0005), hh, hz), (0.0030, 0.027, 0.062), (0.008, 0.008, 0.008), 0.8, bevel=0.0025)
                self.slab((s * (hx - 0.006), hh + 0.003, hz + 0.004), (0.0050, 0.0095, 0.046), CHROME if k["style"] != "work" else DARK, 0.16 if k["style"] != "work" else 0.5, 1.0 if k["style"] != "work" else 0.0, bevel=0.004)
                # Loudspeaker behind a grille.
                qh, qz = bottom + 0.235 if split - bottom > 0.40 else bottom + 0.09, a + 0.17
                qx = wall(qh, qz) - 0.020
                if qh + 0.08 < split:
                    self.lathe((s * qx, qh, qz), [(0.078, 0), (0.078, 0.006), (0.072, 0.0075), (0.068, 0.004)], DARK, 0.5, axis=0, sides=40, sign=-s)
                    self.lathe((s * qx, qh, qz), [(0.069, 0.004), (0.035, 0.007), (0, 0.008)], (0.030, 0.030, 0.032), 0.5, axis=0, sides=40, sign=-s, kind=HOLES)

    # --- Floor and roof ----------------------------------------------------------

    def floor(self):
        d, k, sh, sz = self.d, self.look, self.d.seat[1], self.d.seat[2]
        up = max(d.floor + 0.12, sh - 0.27)
        self.up = up + 0.04
        self.add(lambda p: np.maximum(np.abs(p[:, 1] - up) - 0.04, d.body(p) + 0.04), (-d.half, up - 0.08, d.nose + 0.75), (d.half, up + 0.08, d.end), 0.04, 800, k["carpet"], 0.97, kind=CARPET)
        # Over the rear wheels.
        inner, axle = d.track / 2 + d.wheel_w / 2 + 0.05, d.axles[-1]
        if axle - d.arch < d.end and k["style"] not in ("work", "coach"):
            house = mirrored(cylinder((inner + 0.10, d.wheel_r, axle), 0, d.arch + 0.055, 0.44, 0.05))
            inside = lambda p: np.maximum(house(p), d.body(p) + 0.030)
            # Open to the wheel, or its lid would hide the wheel from outside.
            lid = lambda c: (np.hypot(c[:, 1] - d.wheel_r, c[:, 2] - axle) < d.arch + 0.030) & (np.abs(c[:, 0]) > inner - 0.20)
            for s in (-1, 1):
                x0, x1 = sorted((s * (inner - 0.42), s * (d.half + 0.02)))
                self.add(inside, (x0, up, axle - d.arch - 0.09), (x1, d.wheel_r + d.arch + 0.09, min(axle + d.arch + 0.09, d.end + 0.1)), 0.022, 900, k["carpet"], 0.97, kind=CARPET, drop=lid)
        z = self.dash[2] - 0.62
        # The bulkhead rises to the front.
        toe = capsule((-2, up + 0.10, z - 0.20), (2, up + 0.10, z - 0.20), 0.13)
        self.add(lambda p: np.maximum(toe(p), d.body(p) + 0.045), (-d.half, up, z - 0.36), (d.half, up + 0.25, z - 0.04), 0.030, 500, k["carpet"], 0.97, kind=CARPET)
        for s in (-1, 1):
            x = s * self.x
            self.slab((x, self.up + 0.006, sz - 0.50), (0.205, 0.005, 0.225), (0.024, 0.024, 0.025), 0.9, bevel=0.004, kind=CARPET if k["style"] in ("modern", "sport") else PLAIN)
            edge = [(x + a * 0.198, self.up + 0.012, sz - 0.50 + b * 0.218) for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1), (-1, -1))]
            self.tube(edge, 0.0035, k["thread"] if k["style"] == "sport" else (0.018, 0.018, 0.018), 0.85, sides=5)
        # Pedals hang from above: gas on the right, then brake and clutch.
        sport = k["style"] == "sport"
        steel = (SILVER, 0.35, 0.9) if sport else (RUBBER, 0.85, 0.0)
        pedals = [(0.115, 0.024, 0.062), (0.010, 0.040, 0.030)] + ([(-0.095, 0.036, 0.030)] if k["manual"] else [(-0.155, 0.034, 0.080)])
        for i, (dx, w, t) in enumerate(pedals):
            x, h, pz = self.x + dx, self.up + 0.130, z + 0.035 + (0.03 if i == 1 else 0)
            rest = i == 2 and not k["manual"]
            h = self.up + 0.085 if rest else h
            self.slab((x, h, pz - (0.05 if rest else 0)), (w, t, 0.006), *steel, bevel=0.004, turn=-0.55)
            for j in range(-2, 3):
                o = turned((0, j * t * 0.36, 0.0068), -0.55)
                self.slab((x + o[0], h + o[1], pz + o[2] - (0.05 if rest else 0)), (w * 0.82, 0.0032, 0.0016), RUBBER, 0.9, bevel=0.001, turn=-0.55)
            if not rest:
                self.tube([(x, h, pz - 0.006), (x, h + 0.10, pz - 0.055), (x, h + 0.24, pz - 0.070)], 0.0075, (0.05, 0.05, 0.05), 0.5, 0.6, sides=6)

    def roof(self):
        d, k = self.d, self.look
        head = d.top - 0.095
        zs = np.linspace(d.nose + 0.4, d.middle, 60)
        roof = d.surface(1, 1, np.zeros(60), zs)
        front = float(zs[np.argmax(roof > head - 0.02)])
        # The mirror: a shell, the glass, and a switch for the night.
        y, z = head - 0.090, front + 0.050
        shell = union(box((0, y, z), (0.126, 0.038, 0.015), 0.012), capsule((0, y + 0.03, z - 0.008), (0, head + 0.01, front + 0.055), 0.0085), sphere((0, y + 0.030, z - 0.010), 0.013), r=0.006)
        self.add(shell, (-0.15, y - 0.05, front - 0.01), (0.15, head + 0.03, front + 0.12), 0.0055, 1500, (0.022, 0.022, 0.023), 0.45, kind=PLAIN)
        self.slab((0, y, z + 0.0145), (0.111, 0.0255, 0.0015), (0.55, 0.57, 0.58), 0.03, 1.0, bevel=0.0014)
        self.slab((0, y - 0.0365, z + 0.006), (0.010, 0.005, 0.006), DARK, 0.5)
        # The front edge of the lining, along the top of the windscreen.
        top = [(x, h) for x, h in d.screen[0] if h > sum(h for _, h in d.screen[0]) / len(d.screen[0])]
        side = max(top)
        crown = lambda x: np.interp(abs(x), *zip(*sorted(top)))
        xs = np.linspace(-side[0], side[0], 41)
        hs = np.array([crown(x) for x in xs]) - 0.004
        skin = np.stack([xs, hs, d.front(xs, hs)], 1)
        edge = skin - gradient(d.body, skin) * 0.026
        self.tube(edge, 0.013, CLOTH_GREY, 0.95, sides=10, kind=FELT)
        # Sun visors, a lamp with its switches, and handles over the doors.
        under = lambda x, z: float(d.surface(1, 1, x, z)) - 0.034
        z = front + 0.185
        for s in (-1, 1):
            x = s * self.x
            y = min(under(x, z - 0.07), under(x, z + 0.07)) - 0.016
            slope = np.arctan2(under(x, z + 0.06) - under(x, z - 0.06), 0.12)
            visor = box((x, y, z), (0.180, 0.0085, 0.080), 0.0080, turn=-slope)
            self.add(visor, (x - 0.20, y - 0.05, z - 0.11), (x + 0.20, y + 0.05, z + 0.11), 0.0075, 700, CLOTH_GREY, 0.92, kind=FELT)
            self.slab((x, y - 0.0088, z + 0.01), (0.045, 0.0008, 0.026), (0.62, 0.55, 0.20), 0.6, bevel=0.0004, turn=-slope)
        z = front + 0.215
        y = under(0, z)
        self.add(box((0, y - 0.006, z), (0.085, 0.017, 0.060), 0.012), (-0.11, y - 0.04, z - 0.08), (0.11, y + 0.02, z + 0.08), 0.0065, 700, (0.16, 0.155, 0.147), 0.7)
        for s in (-1, 1):
            self.slab((s * 0.045, y - 0.0235, z + 0.010), (0.026, 0.0015, 0.030), (0.42, 0.41, 0.38), 0.25)
            self.slab((s * 0.045, y - 0.0240, z - 0.040), (0.012, 0.0020, 0.0075), (0.24, 0.23, 0.22), 0.5)
        # A low roof has no room for them.
        for row in [0] + [r for r in d.rows if r < 1.2][:1] if k["style"] != "sport" else []:
            z = d.seat[2] + row + 0.02
            h = d.top - 0.175
            for s in (-1, 1):
                if row == 0 and s > 0:
                    continue
                points = [(s * (float(d.surface(0, 1, h + dy, z + dz)) - 0.034 - out), h + dy, z + dz) for dz, out, dy in ((-0.105, 0.0, 0.012), (-0.098, 0.022, 0.0), (-0.075, 0.034, -0.006), (0, 0.038, -0.008), (0.075, 0.034, -0.006), (0.098, 0.022, 0.0), (0.105, 0.0, 0.012))]
                self.tube(rounded(points, 26), 0.0085, CLOTH_GREY, 0.6, sides=10)


def ellipsoid(center, half):
    c, h = np.array(center, float), np.array(half, float)

    def f(p):
        q = (p - c) / h
        r = np.linalg.norm(q, axis=1)
        return (r - 1) * h.min()

    return f


def sphere(center, r):
    return ellipsoid(center, (r, r, r))


def shade(part, extra=None, reach=0.45, rays=40):
    """How open each vertex lies, into the alpha of its colour: corners and the
    footwell are darker. The rays stop at `reach` metres."""
    points, faces, normals = np.concatenate(part.points), np.concatenate(part.faces), np.concatenate(part.normals)
    tree = BVHTree.FromPolygons(points.tolist(), faces.tolist())
    z = np.sqrt((np.arange(rays) + 0.5) / rays)
    a = np.arange(rays) * 2.39996
    ball = np.stack([np.sqrt(1 - z * z) * np.cos(a), np.sqrt(1 - z * z) * np.sin(a), z], 1)
    # Vertices that lie together share the result.
    kinds = np.floor(np.concatenate(part.uvs)[:, 0] / 4 + 0.001).astype(int)
    keys = np.concatenate([np.round(points * 250), np.round(normals * 2), kinds[:, None]], 1)
    _, first, back = np.unique(keys, axis=0, return_index=True, return_inverse=True)
    open_to = np.empty(len(first))
    for i, v in enumerate(first):
        n = normals[v] / max(np.linalg.norm(normals[v]), 1e-9)
        t = np.cross(n, (1.0, 0, 0) if abs(n[0]) < 0.7 else (0, 1.0, 0))
        t /= np.linalg.norm(t)
        b = np.cross(n, t)
        if kinds[v] in (THREAD, PRINT, SCREEN):
            open_to[i] = 0.9
            continue
        # Soft parts are made of large triangles: what lies flat on them must not
        # darken those from one end to the other.
        start = Vector(points[v] + n * (0.0025 if kinds[v] in (PLAIN, GLOSS, BRUSHED) else 0.012))
        light = 0.0
        for q in ball @ np.stack([t, b, n]):
            hit = tree.ray_cast(start, Vector(q), reach)[3]
            light += 1.0 if hit is None else (hit / reach) ** 1.5
        open_to[i] = light / rays
    # Without the grain of so few rays, which long triangles would draw out.
    soft = ~np.isin(kinds[first], (PLAIN, GLOSS, BRUSHED, THREAD, PRINT, SCREEN))
    at, facing = points[first][soft], normals[first][soft]
    if len(at):
        near = cKDTree(np.concatenate([at, facing * 0.06], 1))
        found = near.query_ball_point(np.concatenate([at, facing * 0.06], 1), 0.030)
        rough = open_to[soft]
        open_to[soft] = [rough[n].mean() for n in found]
    value = open_to[back.ravel()]
    colors = np.concatenate([np.array(c) for c in part.colors])
    colors[:, 3] = value
    part.colors = np.split(colors, np.cumsum([len(p) for p in part.points])[:-1])


def make_cabin(d, part):
    k = Kit(d, part("Cabin"))
    k.dashboard()
    k.stack()
    k.column()
    k.console()
    k.seats()
    k.doors()
    k.floor()
    k.roof()
    if d.more_cabin:
        d.more_cabin(d, k)
    shade(k.part)
    k.part.make()


def make_wheel(d, part):
    """The steering wheel around its own middle, facing the driver (+z)."""
    k = Kit(d, part("SteeringWheel", own=True), own=True)
    look, style = k.look, k.look["style"]
    r = look["wheel"]
    size = ((-r - 0.03, -r - 0.03, -0.06), (r + 0.03, r + 0.03, 0.055))
    thin = style in ("classic", "work", "coach")
    tube = 0.0125 if thin else 0.0160
    ring = torus((0, 0, 0), 2, r, tube)
    if not thin:
        # Thicker where the thumbs lie.
        grips = [capsule((s * r * np.cos(a), r * np.sin(a), 0.001), (s * r * np.cos(b), r * np.sin(b), 0.001), tube + 0.0022) for s in (-1, 1) for a, b in ((0.30, 0.46), (0.46, 0.62))]
        ring = union(ring, *grips, r=0.012)
    k.add(ring, *size, 0.0052, 6500, (0.026, 0.026, 0.027), 0.42 if thin else 0.52, kind=PLAIN if thin else LEATHER)
    if not thin:
        a = np.linspace(0, 2 * np.pi, 90)
        k.thread(np.stack([(r - tube - 0.0002) * np.cos(a), (r - tube - 0.0002) * np.sin(a), np.zeros(90)], 1), count=180)
    pad_color, pad = (0.030, 0.030, 0.032), GRAIN
    if thin:
        arms = [box((s * r * 0.55, -0.012, -0.004), (r * 0.46, 0.017, 0.010), 0.008) for s in (-1, 1)] + [box((0, -r * 0.55, -0.004), (0.019, r * 0.45, 0.010), 0.008)]
        hub = box((0, -0.006, 0.002), (0.082, 0.055, 0.026), 0.018)
        k.add(union(*arms, hub, r=0.018), *size, 0.0055, 3200, pad_color, 0.62, kind=pad)
        k.lathe((0, -0.004, 0.0265), [(0.026, 0), (0.026, 0.002), (0.023, 0.0035), (0, 0.0035)], (0.05, 0.05, 0.052), 0.35, sides=36)
    else:
        # A frame of metal with keys on it, and the soft pad over the middle.
        arms = [box((s * r * 0.58, -0.004, -0.004), (r * 0.40, 0.023, 0.0085), 0.0075) for s in (-1, 1)]
        arms += [box((s * 0.026, -r * 0.62, -0.004), (0.011, r * 0.36, 0.0080), 0.007) for s in (-1, 1)]
        arms += [box((0, -r * 0.90, -0.002), (0.040, 0.014, 0.008), 0.007)]
        metal = (SILVER, 0.40, 0.8, BRUSHED) if style == "sport" or look["trim"] == "brushed" else (PIANO, 0.12, 0.0, GLOSS)
        k.add(union(*arms, r=0.008), *size, 0.0050, 3200, *metal[:3], kind=metal[3])
        wide = 0.060 if style == "sport" else 0.074
        hub = union(box((0, 0.004, 0.006), (wide, 0.044, 0.026), 0.022), box((0, -0.034, 0.004), (wide * 0.66, 0.030, 0.022), 0.020), r=0.022)
        k.add(hub, (-0.10, -0.09, -0.04), (0.10, 0.07, 0.05), 0.0048, 2600, pad_color, 0.62, kind=pad)
        k.add(box((0, -0.004, -0.035), (0.045, 0.045, 0.030), 0.02), (-0.06, -0.06, -0.08), (0.06, 0.06, 0.01), 0.008, 500, (0.02, 0.02, 0.02), 0.7)
        for s, names in ((-1, ("volume_up", "volume_down", "next", "previous")), (1, ("phone", "voice", "cruise", "menu"))):
            x = s * (wide + 0.031)
            k.slab((x, -0.003, 0.0052), (0.025, 0.0195, 0.0035), (0.016, 0.016, 0.017), 0.35, bevel=0.003)
            for (dx, dy), name in zip(((-0.0115, 0.0085), (-0.0115, -0.0085), (0.0115, 0.0085), (0.0115, -0.0085)), names):
                k.button(x + dx, -0.003 + dy, 0.0085, (0.0102, 0.0072), name, None, size=0.0054)
        k.print(prints.AIRBAG, (0, -0.050, 0.0268), (0.0125, 0, 0), (0, 0.0031, 0), (0.22, 0.22, 0.23))
    k.lathe((0, 0.004 if not thin else -0.004, 0.0300 if thin else 0.0310), [(0.0170, 0), (0.0170, 0.0018), (0.0155, 0.0030), (0, 0.0030)], (0.020, 0.020, 0.021) if not thin else (0.05, 0.05, 0.052), 0.3, sides=36)
    k.print(prints.EMBLEM, (0, 0.004 if not thin else -0.004, 0.0333 if thin else 0.0343), (0.0145, 0, 0), (0, 0.0145, 0), (0.62, 0.63, 0.64))
    shade(k.part, reach=0.08)
    k.part.make()
