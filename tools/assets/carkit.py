"""Models a car from a short design: see tools/assets/cars/*.py.

Designs use their own axes: x to the right, h up from the road, z back from the
front axle. Everything is moved to the centre of mass when it is written, with
the axles and the ride height taken from godot/data/vehicles/NAME.toml, so the
model always stands on its wheels. The parts have the same names as those of
make_car.py, and the shapes are our own: they copy no real car.
"""

import importlib
import json
import pathlib
import pickle
import subprocess
import sys
import tempfile
import tomllib
from dataclasses import dataclass, field

import bpy
import numpy as np
from PIL import Image, ImageDraw
from scipy.interpolate import CubicSpline
from scipy.ndimage import distance_transform_edt, map_coordinates, spline_filter

import make_car as old
from make_car import ALLOY, BLACK, CHROME, DARK, GREY, LEATHER, LIGHT, RUBBER, SOFT, mirrored, smoothstep
from sdf import *

ROOT = pathlib.Path(__file__).resolve().parents[2] / "godot"
G = 9.81
SHEET = 2048
RANGE = 0.04
FINE = 2


# --- Curves ------------------------------------------------------------------


def outline(points):
    """Closed smooth curve. A point is (z, h), or (z, h, r) for a corner that is
    rounded over about r; between corners a spline runs through the points."""
    n = len(points)
    corners = [i for i, p in enumerate(points) if len(p) > 2]
    dense, marks = [], []
    for a, b in zip(corners, corners[1:] + [corners[0] + n]):
        run = np.array([points[i % n][:2] for i in range(a, b + 1)], float)
        t = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(run, axis=0).T))])
        steps = np.arange(0, t[-1], 0.010)
        marks.append((sum(map(len, dense)), points[a % n][2]))
        spline = CubicSpline(t, run) if len(run) > 2 else None
        dense.append(spline(steps) if spline else run[0] + (run[1] - run[0]) * (steps / t[-1])[:, None])
    p = np.concatenate(dense)
    gap = np.hypot(*(np.roll(p, -1, 0) - p).T)
    s = np.concatenate([[0], np.cumsum(gap)[:-1]])
    whole = gap.sum()
    sigma = np.full(len(p), 0.004)
    for at, r in marks:
        d = np.abs(s - s[at])
        d = np.minimum(d, whole - d)
        sigma = np.maximum(sigma, 0.55 * r * np.exp(-((d / (1.6 * r + 1e-6)) ** 2)))
    d = np.abs(s[:, None] - s[None])
    d = np.minimum(d, whole - d)
    w = np.exp(-0.5 * (d / sigma[:, None]) ** 2) * gap[None]
    return (w @ p) / w.sum(1, keepdims=True)


class Field:
    """Distance to a closed curve, from a table with smooth interpolation."""

    CELL = 0.012

    def __init__(self, points, pad=0.55):
        p = outline(points)
        self.low = p.min(0) - pad
        size = np.ceil((p.max(0) + pad - self.low) / self.CELL).astype(int) + 1
        zs, hs = (self.low[i] + np.arange(size[i]) * self.CELL for i in (0, 1))
        a, b = p, np.roll(p, -1, 0)
        ab = b - a
        table = np.empty(size, np.float64)
        for i, z in enumerate(zs):
            q = np.stack([np.full(len(hs), z), hs], 1)[:, None]
            t = np.clip(((q - a) * ab).sum(2) / np.maximum((ab * ab).sum(1), 1e-12), 0, 1)
            d = np.hypot(*np.moveaxis(q - a - t[..., None] * ab, 2, 0)).min(1)
            up = (a[:, 1] <= hs[:, None]) != (b[:, 1] <= hs[:, None])
            with np.errstate(divide="ignore", invalid="ignore"):
                cross = a[:, 0] + (hs[:, None] - a[:, 1]) / (b[:, 1] - a[:, 1]) * ab[:, 0]
            inside = (up & (cross > z)).sum(1) % 2 == 1
            table[i] = np.where(inside, -d, d)
        self.table = spline_filter(table, 3)

    def __call__(self, z, h):
        at = np.stack([(z - self.low[0]) / self.CELL, (h - self.low[1]) / self.CELL])
        far = np.maximum(np.maximum(-at, at - (np.array(self.table.shape)[:, None] - 1)), 0)
        d = map_coordinates(self.table, at, order=3, mode="nearest", prefilter=False)
        return d + np.hypot(*far) * self.CELL


def line_at(points, z):
    """Height of a polyline at z."""
    p = np.array(points, float)
    return np.interp(z, p[:, 0], p[:, 1])


# --- Design --------------------------------------------------------------------


@dataclass
class Crease:
    """An edge pressed into the flank: sharp above, running out below."""

    line: list
    depth: float = 0.012
    below: float = 0.10
    # Steeper than this and the paint shader takes it for a part of the roof.
    above: float = 0.045


@dataclass
class Behind:
    """Measures of what follows a cab."""

    end: float
    top: float
    half: float
    deck: float
    # Lower edge of the sticker on the tailgate.
    words: float


@dataclass
class Design:
    name: str
    # Closed curves (z, h): body up to the bonnet, belt and boot; and the
    # greenhouse, whose lower part is buried in the body.
    lower: list = field(default_factory=list)
    upper: list = field(default_factory=list)
    # Largest half width, and how the flank curves in towards sill and belt.
    half: float = 0.88
    widest: float = 0.62
    tuck_low: float = 0.045
    tuck_high: float = 0.045
    belt: float = 1.0
    # Half width of the greenhouse at the belt, its lean, and more towards the roof.
    glass_half: float = 0.80
    lean: float = 0.10
    lean_more: float = 0.30
    # How far the ends sweep back at the corners, and where that begins.
    bow_front: float = 0.13
    bow_rear: float = 0.08
    bow_power: float = 2.6
    bow_screen: float = 0.12
    bow_back: float = 0.05
    taper_front: float = 0.055
    taper_rear: float = 0.040
    crown_bonnet: float = 0.050
    crown_roof: float = 0.035
    round_side: float = 0.055
    round_ends: float = 0.10
    round_roof: float = 0.085
    creases: list = field(default_factory=list)
    arch: float = 0.40
    flare: float = 0.018
    # More width over the rear wheels, for cars that show their muscles.
    haunch: float = 0.0
    # Width of a black ring around the arches, 0 for none.
    cladding: float = 0.0
    # Changes the finished distance: shape(design, x, h, z, d) -> d.
    shape: object = None

    # Painted features, all on the right half. Side views are (z, h), front and
    # rear views (x, h), the top view (z, x). Polygons are (points, radius).
    side_glass: list = field(default_factory=list)
    side_trim: list = field(default_factory=list)
    side_lamps: list = field(default_factory=list)
    side_seams: list = field(default_factory=list)
    side_panels: list = field(default_factory=list)
    screen: tuple = None
    screen_trim: tuple = None
    back_glass: tuple = None
    back_trim: tuple = None
    front_lamps: list = field(default_factory=list)
    front_trim: list = field(default_factory=list)
    front_seams: list = field(default_factory=list)
    rear_lamps: list = field(default_factory=list)
    rear_trim: list = field(default_factory=list)
    rear_seams: list = field(default_factory=list)
    top_seams: list = field(default_factory=list)
    top_trim: list = field(default_factory=list)

    # Lamps, as (x, h) seen from the front or back.
    main: list = field(default_factory=list)
    main_radius: float = 0.036
    main_depth: float = 0.05
    day: list = field(default_factory=list)
    turn: list = field(default_factory=list)
    fog: list = field(default_factory=list)
    tail: list = field(default_factory=list)
    brake: list = field(default_factory=list)
    reverse: list = field(default_factory=list)
    turn_rear: list = field(default_factory=list)
    third_brake: tuple = None
    lamp_thick: float = 1.0

    # Outside parts.
    handles: list = field(default_factory=list)
    handle_height: float = 0.98
    chrome_belt: tuple = None
    grille: dict = None
    badge: tuple = None
    skid: list = field(default_factory=list)
    garnish: tuple = None
    # Bars across: (side, height, half width, half height, half depth, out, finish).
    bumpers: list = field(default_factory=list)
    mirror: tuple = (0.985, 1.19, 0.70)
    mirror_half: tuple = (0.108, 0.076, 0.085)
    # False for mirrors that hang on arms of their own.
    mirror_arm: bool = True
    rails: list = None
    steps: tuple = None
    fin: tuple = None
    exhaust: list = field(default_factory=list)
    # Heights of the plates, and how far they stand off the body.
    plates: tuple = (0.55, 0.80)
    plates_out: tuple = (0.0, 0.0)
    rear_plate_x: float = 0.0
    # More parts: outside(design, part) and cabin(design, part).
    more_outside: object = None
    more_cabin: object = None

    # Cabin: where the seats of make_car.py go, and the rows behind.
    seat: tuple = (0.37, 0.70, 1.55)
    rows: list = field(default_factory=lambda: [1.0])
    dash: float = 1.05
    dash_wide: float = 1.0
    dark_seats: bool = False
    wiper_length: float = 0.55
    wipers: tuple = (0.58, 0.02)

    rim: dict = field(default_factory=dict)
    twin: bool = False
    # Where the extras of the garage go.
    wing: tuple = None
    roof_load: tuple = None
    body_triangles: int = 26000

    # A cab with a separate body behind it, see truckkit.py. The curves above are
    # then only the cab. cargo(design, part) builds the rest as the mesh "Cargo".
    cargo: object = None
    behind: object = None
    # Lamps that do not sit in the body: loose_lamps(design) -> {name: arguments of
    # Part.add}.
    loose_lamps: object = None
    # Paints art.webp, the pictures on the cargo body: art(folder).
    art: object = None
    # Metres between the two axles of a tandem; the data file has one in the middle.
    tandem: float = 0.0
    # Pixels of art.webp with the picture on the tailgate, from its upper left corner.
    gate: tuple = None

    def __post_init__(self):
        d = tomllib.loads((ROOT / f"data/vehicles/{self.name}.toml").read_text())
        g, s, b = d["geometry"], d["suspension"], d["body"]
        self.base = g["front_axle_m"] + g["rear_axle_m"]
        self.front_axle, self.track = g["front_axle_m"], g["track_m"]
        self.wheel_r, self.wheel_w = g["wheel_radius_m"], g["wheel_width_m"]
        # Ground below the centre of mass once the springs carry the weight.
        load = b["mass_kg"] * G / 2
        front = load * g["rear_axle_m"] / self.base / s["front"]["spring"]
        rear = load * g["front_axle_m"] / self.base / s["rear"]["spring"]
        sink = (front * g["rear_axle_m"] + rear * g["front_axle_m"]) / self.base
        self.ground = g["hub_top_m"] - (s["travel_m"] - sink) - self.wheel_r
        # Those under the painted body.
        self.axles = (0.0,) if self.cargo else (0.0, self.base)
        self.low_field, self.high_field = Field(self.lower), Field(self.upper)
        low, high = outline(self.lower), outline(self.upper)
        self.nose, self.end = low[:, 0].min(), low[:, 0].max()
        self.floor, self.top = low[:, 1].min(), high[:, 1].max()
        self.middle = (high[:, 0].min() + high[:, 0].max()) / 2
        self.length = self.end - self.nose
        # Sheet of the mask: corner and size in metres.
        self.span = max(4.8, self.length + 0.16, (self.top + 0.02 - 0.18) / 0.374, (self.half + 0.06) / 0.208)
        self.sheet_z = (self.nose + self.end - self.span) / 2
        self.sheet_top = 0.18 + 0.375 * self.span

        # The seats and the dashboard of make_car.py are moved to this car's.
        self.seat_move = np.array([0, self.seat[1] - 0.045, self.seat[2] - 0.27])
        self.dash_move = np.array([0, self.dash - 0.475, self.seat_move[2]])
        self.steer_at = np.array([self.seat[0], 0.435, -0.395]) + self.dash_move
        self.eyes = np.array([self.seat[0], 0.79, 0.16]) + self.seat_move

    # From design axes to those of the game.
    def place(self, x, h, z):
        return (float(x), float(h + self.ground), float(z - self.front_axle))

    def body(self, p):
        x, h, z = np.abs(p[:, 0]), p[:, 1], p[:, 2]
        share = np.minimum(x / self.half, 1.15)
        ahead = smoothstep(self.nose + 1.0, self.nose + 0.1, z)
        behind = smoothstep(self.end - 0.8, self.end - 0.1, z)
        bend = share**self.bow_power
        crown = self.crown_bonnet * share**2.5
        low = self.low_field(z - self.bow_front * bend * ahead + self.bow_rear * bend * behind, h + crown * smoothstep(self.belt - 0.45, self.belt - 0.1, h))
        side = self.half - self.tuck_low * np.maximum(0, (self.widest - h) / (self.widest - self.floor)) ** 2
        side = side - self.tuck_high * np.maximum(0, (h - self.widest) / (self.belt - self.widest)) ** 2
        side -= self.taper_front * np.maximum(0, (self.nose + 0.95 - z) / 0.95) ** 2
        side -= self.taper_rear * np.maximum(0, (z - self.end + 0.85) / 0.85) ** 2
        for c in self.creases:
            ends = np.array(c.line)[[0, -1], 0]
            fade = smoothstep(ends[0], ends[0] + 0.35, z) * smoothstep(ends[1], ends[1] - 0.35, z)
            gap = line_at(c.line, z) - h
            side -= c.depth * fade * np.exp(-np.maximum(gap, 0) / c.below) * smoothstep(-c.above, c.above, gap)
        for axle in self.axles:
            reach = np.hypot(z - axle, h - self.wheel_r)
            side += 0.75 * self.flare * np.exp(-(((z - axle) / 0.40) ** 2)) * smoothstep(self.belt - 0.02, self.belt - 0.35, h)
            ring = self.arch + (self.cladding or 0.045)
            side += self.flare * smoothstep(ring + 0.030, ring - 0.015, reach)
        side += self.haunch * np.exp(-(((z - self.base) / 0.60) ** 2) - ((h - 0.72) / 0.24) ** 2)
        low = smooth_max(low, x - side, self.round_side)

        rise = np.maximum(0, h - self.belt)
        glass = self.glass_half - self.lean * rise - self.lean_more * rise**1.9
        glass -= 0.030 * np.maximum(0, (z - self.middle) / (self.end - self.middle)) ** 2
        flat = np.minimum(x / 0.7, 1.3)
        front, back = z < self.middle, z >= self.middle
        shift = np.where(front, -self.bow_screen * flat**2, self.bow_back * flat**2.6)
        shift = shift * np.where(front, smoothstep(self.middle, self.middle - 0.7, z), smoothstep(self.middle, self.middle + 0.7, z))
        high = self.high_field(z + shift, h + self.crown_roof * (x / 0.6) ** 2.4 * smoothstep(self.belt + 0.1, self.top - 0.1, h))
        high = smooth_max(high, x - glass, self.round_roof)
        out = smooth_min(low, high, 0.022)
        return self.shape(self, x, h, z, out) if self.shape else out

    def surface(self, axis, sign, a, b):
        """Where lines along an axis meet the body, at a and b in the others."""
        a, b = np.broadcast_arrays(np.asarray(a, float), np.asarray(b, float))
        others = [i for i in range(3) if i != axis]
        p = np.zeros((a.size, 3))
        p[:, others[0]], p[:, others[1]] = a.ravel(), b.ravel()
        start = (0.0, self.belt - 0.15, self.middle)[axis]
        lo = np.full(a.size, start)
        hi = np.full(a.size, start + sign * (1.6, 2.6, self.length)[axis])
        for _ in range(18):
            p[:, axis] = (lo + hi) / 2
            inside = self.body(p) < 0
            lo, hi = np.where(inside, p[:, axis], lo), np.where(inside, hi, p[:, axis])
        out = ((lo + hi) / 2).reshape(a.shape)
        return out if out.shape else float(out)

    def front(self, x, h):
        return self.surface(2, -1, x, h)

    def rear(self, x, h):
        return self.surface(2, 1, x, h)

    def flank(self, h, z):
        return self.surface(0, 1, h, z)


# --- Mask ------------------------------------------------------------------------


class View:
    """The car from one side, as four pictures of distances in metres."""

    def __init__(self, d, width, height):
        self.k = SHEET / d.span
        self.shape = (height, width)
        self.fine = (height * FINE, width * FINE)
        for name in ("glass", "trim", "cut", "seam"):
            setattr(self, name, np.full(self.fine, 1.0, np.float32))
        self.lines = Image.new("1", self.fine[::-1])

    def grid(self, u0, v0):
        """Metres at each pixel: u to the right from u0, v down from v0."""
        v, u = np.indices(self.shape)
        return u0 + (u + 0.5) / self.k, v0 - (v + 0.5) / self.k

    def enlarge(self, a):
        h, w = self.fine
        at = np.mgrid[0:h, 0:w].astype(np.float32) / FINE - (FINE - 1) / (2 * FINE)
        return map_coordinates(a, at, order=1, mode="nearest")

    def polygon(self, points, r, u, v):
        """Distance to a polygon in the (u, v) given for every pixel."""
        # A little finer than the sheet.
        k = 1.17 * self.k
        lu, hu, lv, hv = u.min() - 0.1, u.max() + 0.1, v.min() - 0.1, v.max() + 0.1
        im = Image.new("1", (int((hu - lu) * k) + 1, int((hv - lv) * k) + 1))
        ImageDraw.Draw(im).polygon([((a - lu) * k, (b - lv) * k) for a, b in points], fill=1)
        d = self.both(np.array(im)) / k
        if r:
            d = self.both(d < -r) / k - r
        return map_coordinates(d.astype(np.float32), [(v - lv) * k, (u - lu) * k], order=1, mode="nearest")

    @staticmethod
    def both(inside):
        if not inside.any():
            return np.full(inside.shape, 500.0)
        return distance_transform_edt(~inside) - distance_transform_edt(inside)

    def add(self, name, d):
        np.minimum(getattr(self, name), d, out=getattr(self, name))

    def line(self, points, u0, v0):
        k = self.k * FINE
        ImageDraw.Draw(self.lines).line([((a - u0) * k, (v0 - b) * k) for a, b in points], fill=1)

    def ring(self, points, r, u, v):
        self.seam = np.minimum(self.seam, np.abs(self.polygon(points, r, u, v)))

    def pack(self):
        def shrink(a):
            h, w = self.shape
            return a.reshape(h, FINE, w, FINE).mean((1, 3))

        # Again as distances on the sheet: seen at a slant, they were too long.
        k = self.k * FINE
        again = lambda a: self.both(a < 0) / k if (a < 0).any() else a
        glass, trim, cut = (np.clip(0.5 + shrink(again(a)) / (2 * RANGE), 0, 1) for a in (self.glass, self.trim, self.cut))
        lines = np.array(self.lines)
        if lines.any():
            self.seam = np.minimum(self.seam, distance_transform_edt(~lines) / k)
        seam = np.clip(shrink(self.seam) / RANGE, 0, 1)
        return (np.stack([glass, trim, seam, cut], -1) * 255 + 0.5).astype(np.uint8)


def paint_mask(d, folder):
    sheet = np.full((SHEET, SHEET, 4), 255, np.uint8)
    tall, narrow, third = 768, 427, 512

    side = View(d, SHEET, tall)
    z, h = side.grid(d.sheet_z, d.sheet_top)
    z, h = side.enlarge(z), side.enlarge(h)
    for name, shapes in (("glass", d.side_glass), ("glass", d.side_lamps), ("trim", d.side_trim)):
        for points, r in shapes:
            side.add(name, side.polygon(points, r, z, h))
    for axle in d.axles:
        reach = np.hypot(z - axle, h - d.wheel_r)
        side.add("cut", reach - d.arch)
        if d.cladding:
            side.add("trim", reach - d.arch - d.cladding)
    for points in d.side_seams:
        side.line(points, d.sheet_z, d.sheet_top)
    for points, r in d.side_panels:
        side.ring(points, r, z, h)
    sheet[:tall] = side.pack()

    for sign, column, lamps, trims, seams, glass, frame in (
        (-1, 0, d.front_lamps, d.front_trim, d.front_seams, d.screen, d.screen_trim),
        (1, narrow, d.rear_lamps, d.rear_trim, d.rear_seams, d.back_glass, d.back_trim),
    ):
        view = View(d, narrow, tall)
        x, h = view.grid(0, d.sheet_top)
        x, h = view.enlarge(x), view.enlarge(h)
        shapes = [("glass", s) for s in lamps] + [("trim", s) for s in trims]
        shapes += [("glass", glass)] * bool(glass) + [("trim", frame)] * bool(frame)
        for name, (points, r) in shapes:
            view.add(name, view.polygon(both_sides(points), r, x, h))
        for points in seams:
            view.line(points, 0, d.sheet_top)
        sheet[tall : 2 * tall, column : column + narrow] = view.pack()

    # From above: u runs back along the car, v from the right side to the middle.
    top = View(d, SHEET, third)
    z, x = top.grid(d.sheet_z, 0.208333 * d.span)
    h = d.surface(1, 1, x, z)
    z, x, h = top.enlarge(z), top.enlarge(x), top.enlarge(h.astype(np.float32))
    for glass, frame, where in ((d.screen, d.screen_trim, z < d.middle), (d.back_glass, d.back_trim, z >= d.middle)):
        for name, shape in (("glass", glass), ("trim", frame)):
            if shape:
                found = top.polygon(both_sides(shape[0]), shape[1], x, h)
                top.add(name, np.where(where & (h > d.belt - 0.12), found, 1.0))
    for points, r in d.top_trim:
        top.add("trim", top.polygon(points, r, z, x))
    for points in d.top_seams:
        top.line(points, d.sheet_z, 0.208333 * d.span)
    sheet[2 * tall :] = top.pack()
    Image.fromarray(sheet, "RGBA").save(folder / "mask.webp", lossless=True, exact=True)
    settings = folder / "mask.webp.import"
    if not settings.exists():
        # Distances must stay as they are; Godot fills in the rest.
        settings.write_text('[remap]\n\nimporter="texture"\ntype="CompressedTexture2D"\n\n[params]\n\ncompress/mode=0\nmipmaps/generate=false\nprocess/fix_alpha_border=false\ndetect_3d/compress_to=0\n')


def both_sides(points):
    """A shape that touches the middle goes on in the other half."""
    if min(x for x, _ in points) > 0.004:
        return points
    return list(points) + [(-x, h) for x, h in reversed(points)]


# --- Parts -----------------------------------------------------------------------


# Finished parts of this process, on their way to the one that writes the file.
DONE = []


class Part(old.Part):
    """Built in design axes, written around the centre of mass."""

    def __init__(self, d, name, own=False):
        super().__init__(name)
        self.d, self.own = d, own

    def make(self, pivot=(0, 0, 0)):
        if not self.own:
            move = np.array([0, self.d.ground, -self.d.front_axle])
            self.points = [p + move for p in self.points]
        DONE.append([self.name] + [np.concatenate(a) for a in (self.points, self.faces, self.normals, self.colors, self.finish, self.uvs)])


def limits(d, grow=0.03):
    return (-d.half - 0.12 - grow, d.floor - grow, d.nose - grow), (d.half + 0.12 + grow, d.top + grow, d.end + grow)


def make_wheels(d):
    make_wheel(d, "Wheel")
    if d.twin:
        make_wheel(d, "WheelRear")


def make_wheel(d, name):
    """Style of the rim: spokes, fork (split spokes), dish, steel, and tread."""
    s = {"spokes": 5, "fork": 0.036, "wide": 0.018, "dish": 0.055, "inch": 0.70, "steel": False, "truck": 0, "off_road": False} | d.rim
    r, half = d.wheel_r, d.wheel_w / 2
    rim_r = r * s["inch"]
    tyre = Part(d, name, own=True)
    size = ((-half - 0.02, -r - 0.012, -r - 0.012), (half + 0.02, r + 0.012, r + 0.012))

    def rubber(p):
        a = np.arctan2(p[:, 2], p[:, 1])
        rho, x = np.hypot(p[:, 1], p[:, 2]), p[:, 0]
        c = cylinder((0, 0, 0), 0, r, half, min(0.035, half * 0.4))(p)
        c = c - 0.005 * np.exp(-(((rho - (rim_r + r) / 2) / 0.03) ** 2))
        c = smooth_max(c, rim_r + 0.004 - rho, 0.008)
        deep = 0.013 if s["off_road"] else 0.008
        step = 2 * np.pi / (34 if s["off_road"] else 60)
        groove = np.minimum(np.abs(np.abs(x) - 0.24 * half), np.abs(np.abs(x) - 0.58 * half)) - (0.007 if s["off_road"] else 0.0042)
        cross = np.abs((a + np.sign(x) * step / 4) % step - step / 2) * rho - (0.010 if s["off_road"] else 0.004)
        cross = np.maximum(cross, 0.64 * half - np.abs(x))
        zig = np.abs((a + x * 1.6) % step - step / 2) * rho - (0.006 if s["off_road"] else 0.0025)
        zig = np.maximum(zig, np.abs(x) - 0.56 * half)
        return np.maximum(c, -np.maximum(np.minimum(np.minimum(groove, cross), zig), r - deep - rho))

    fine = 0.0058 * max(1.0, r / 0.40)
    tyre.add(rubber, *size, fine, 8000, RUBBER, 0.88)
    if name == "WheelRear":
        # The second tyre of a twin wheel stands further in.
        inner = np.array([-2 * half - 0.05, 0, 0])
        tyre.add(lambda p: rubber(p - inner), size[0] + inner, size[1] + inner, fine, 6000, RUBBER, 0.88)
    out = half - 0.013

    if s["truck"]:
        truck_rim(tyre, name == "WheelRear", s["truck"], rim_r, half, size)
    elif s["steel"]:
        # Pressed steel with holes, a hub cap and a painted finish.
        def plate(p):
            rho, x = np.hypot(p[:, 1], p[:, 2]), p[:, 0]
            a = np.arctan2(p[:, 2], p[:, 1]) % (2 * np.pi / 10) - np.pi / 10
            shell = np.maximum(np.abs(rho - rim_r + 0.006) - 0.006, np.abs(x) - out)
            lip = np.hypot(rho - rim_r, x - out) - 0.009
            face = out - 0.035 - 0.030 * smoothstep(0.55, 0.92, rho / rim_r) + 0.016 * np.exp(-(((rho / rim_r - 0.55) / 0.12) ** 2))
            disc = np.maximum(np.abs(x - face) - 0.006, rho - rim_r + 0.002)
            hole = np.hypot(rho - 0.76 * rim_r, a * rho) - 0.082 * rim_r / 0.19 * 0.24
            return np.minimum(np.minimum(shell, lip), smooth_max(disc, -hole, 0.004))

        tyre.add(plate, *size, 0.0055, 7000, (0.50, 0.50, 0.51), 0.42, 0.55)
        cap = lambda p: np.linalg.norm((p - (out - 0.028, 0, 0)) / (0.040, 0.42 * rim_r, 0.42 * rim_r), axis=1) * 0.04 - 0.04
        tyre.add(cap, (out - 0.03, -0.12, -0.12), (out + 0.02, 0.12, 0.12), 0.004, 900, CHROME, 0.16, 1.0)
    else:
        def rim(p):
            rho, x = np.hypot(p[:, 1], p[:, 2]), p[:, 0]
            shell = np.maximum(np.abs(rho - rim_r + 0.005) - 0.007, np.abs(x) - out)
            lip = np.hypot(rho - rim_r, x - out + 0.002) - 0.010
            step = 2 * np.pi / s["spokes"]
            a = (np.arctan2(p[:, 2], p[:, 1]) + np.pi) % step - step / 2
            part = rho / rim_r
            face = out - 0.022 - s["dish"] * np.clip(1 - part, 0, 1) ** 1.5
            fork = np.abs(np.abs(a) * rho - s["fork"] * smoothstep(0.2, 0.95, part)) - s["wide"] * (0.75 + 0.45 * part)
            spokes = smooth_max(fork, np.abs(x - face) - 0.016, 0.012)
            spokes = smooth_max(spokes, rho - rim_r, 0.004)
            hub = cylinder((out - 0.060, 0, 0), 0, 0.066, 0.030, 0.010)(p)
            return np.minimum(np.minimum(shell, lip), smooth_min(spokes, hub, 0.018))

        tyre.add(rim, *size, 0.0055, 8500, ALLOY, 0.26, 0.85)
        tyre.add(cylinder((out - 0.026, 0, 0), 0, 0.032, 0.006), (out - 0.06, -0.05, -0.05), (out, 0.05, 0.05), 0.004, 260, BLACK, 0.3)
        bolts = [cylinder((out - 0.032, 0.050 * np.cos(a), 0.050 * np.sin(a)), 0, 0.009, 0.010, 0.002) for a in np.radians(np.arange(36, 396, 72))]
        tyre.add(union(*bolts), (out - 0.06, -0.08, -0.08), (out, 0.08, 0.08), 0.003, 700, CHROME, 0.3, 1.0)
    if not s["truck"]:
        disc = minus(cylinder((0, 0, 0), 0, 0.64 * rim_r, 0.012), cylinder((0, 0, 0), 0, 0.075, 0.05))
        tyre.add(disc, (-0.03, -0.2, -0.2), (0.03, 0.2, 0.2), 0.008, 700, (0.42, 0.41, 0.40), 0.35, 0.9)
    tyre.make()


def truck_rim(tyre, rear, studs, rim_r, half, size):
    """Pressed steel wheel of a truck. The same wheel bulges outwards in front and
    is turned around for the twin tyres at the back, where the hub fills it."""
    out = half - 0.010
    turned = -1 if rear else 1
    ring = 0.56 * rim_r
    flat = -0.55 * half if rear else out - 0.012

    def disc(p):
        rho, x = np.hypot(p[:, 1], p[:, 2]), p[:, 0]
        # Flat where the nuts are, then a cone to the rim.
        face = flat - turned * 0.36 * rim_r * smoothstep(ring + 0.02, rim_r, rho)
        plate = np.maximum(np.abs(x - face) - 0.007, rho - rim_r + 0.002) * 0.8
        a = np.arctan2(p[:, 2], p[:, 1]) % (2 * np.pi / 6) - np.pi / 6
        hole = np.hypot((rho - 0.80 * rim_r) * 1.15, a * rho) - 0.115 * rim_r
        return smooth_max(plate, -hole, 0.005)

    def shell(p):
        rho, x = np.hypot(p[:, 1], p[:, 2]), p[:, 0]
        return np.maximum(np.abs(rho - rim_r + 0.006) - 0.006, np.abs(x) - out)

    # The lock ring that holds the tyre takes the colour chosen for the rims.
    edge = lambda p: np.hypot(np.hypot(p[:, 1], p[:, 2]) - rim_r - 0.002, (p[:, 0] - out) * 0.8) - 0.012
    small = max(1.0, rim_r / 0.21)
    tyre.add(union(disc, shell), *size, 0.0060 * small, 6500, (0.46, 0.46, 0.45), 0.50, 0.35)
    tyre.add(edge, *size, 0.0060 * small, 2600, ALLOY, 0.27, 0.85)
    bolts = [(ring * 0.86 * np.cos(a), ring * 0.86 * np.sin(a)) for a in np.arange(studs) * 2 * np.pi / studs]
    nuts = union(*[cylinder((flat + 0.016, c, s), 0, 0.017, 0.014, 0.004) for c, s in bolts], *[cylinder((flat + 0.030, c, s), 0, 0.009, 0.016, 0.003) for c, s in bolts])
    tyre.add(nuts, (flat, -ring, -ring), (flat + 0.06, ring, ring), 0.0055, 170 * studs, (0.33, 0.31, 0.29), 0.45, 0.8)
    # The rear hub carries the half shaft: a drum with a flange and its own bolts.
    if rear:
        end = out + 0.012
        hub = union(cylinder(((flat + end) / 2, 0, 0), 0, 0.50 * ring, (end - flat) / 2, 0.012), cylinder((end - 0.035, 0, 0), 0, 0.64 * ring, 0.012, 0.004), r=0.008)
        small_bolts = [cylinder((end - 0.018, 0.55 * ring * np.cos(a), 0.55 * ring * np.sin(a)), 0, 0.007, 0.008, 0.002) for a in np.arange(8) * np.pi / 4]
    else:
        end = out + 0.035
        hub = union(cylinder((end - 0.045, 0, 0), 0, 0.42 * ring, 0.045, 0.014), cylinder((flat + 0.004, 0, 0), 0, 0.56 * ring, 0.012, 0.004), r=0.008)
        small_bolts = [cylinder((end, 0.28 * ring * np.cos(a), 0.28 * ring * np.sin(a)), 0, 0.005, 0.004, 0.001) for a in np.arange(6) * np.pi / 3]
    reach = 0.7 * ring
    tyre.add(union(hub, *small_bolts), (flat - 0.03, -reach, -reach), (end + 0.02, reach, reach), 0.0055, 1500, (0.13, 0.13, 0.135), 0.55, 0.5)
    drum = cylinder((-0.30 * half, 0, 0), 0, 0.74 * rim_r, 0.60 * half, 0.01)
    tyre.add(drum, (-half, -rim_r, -rim_r), (half, rim_r, rim_r), 0.016, 500, (0.10, 0.09, 0.085), 0.8, 0.3)


def make_outside(d):
    o = Part(d, "Outside")
    body = d.body
    low, high = limits(d)
    inner = d.track / 2 + d.wheel_w / 2 + 0.05
    for axle in d.axles:
        well = cylinder((inner - 0.20, d.wheel_r, axle), 0, d.arch + 0.030, 0.235, 0.03)
        # Not through the skin: the ring stays under it.
        shell = lambda p, f=well: np.maximum(f(p), body(p) + 0.006)
        o.add(mirrored(shell), (-d.half - 0.05, d.wheel_r - 0.05, axle - d.arch - 0.06), (d.half + 0.05, d.wheel_r + d.arch + 0.06, axle + d.arch + 0.06), 0.022, 5000, BLACK, 0.95, inwards=True, above=d.wheel_r)
    sill = d.floor + 0.10
    under = lambda p: smooth_max(body(p) + 0.03, p[:, 1] - sill, 0.02)
    wells = mirrored(union(*[cylinder((inner - 0.12, d.wheel_r, a), 0, d.arch + 0.02, 0.34) for a in d.axles]))
    o.add(minus(under, wells), low, (high[0], sill + 0.08, high[2]), 0.035, 1800, BLACK, 0.95)
    w = d.track / 2 - 0.2
    axles = [capsule((-w, d.wheel_r - 0.03, a), (w, d.wheel_r - 0.03, a), 0.042) for a in d.axles]
    if not d.cargo:
        axles.append(capsule((0.40, d.floor + 0.07, 1.2), (0.40, d.floor + 0.09, d.base + 0.30), 0.028))
    o.add(union(*axles), (-w - 0.05, d.floor - 0.1, -0.1), (w + 0.05, d.wheel_r + 0.1, d.end), 0.018, 1400, DARK, 0.8)
    for x, h, r in d.exhaust:
        z = d.rear(x, h)
        tube = minus(cylinder((x, h, z - 0.05), 2, r, 0.09, 0.004), cylinder((x, h, z + 0.02), 2, r - 0.006, 0.10))
        o.add(tube, (x - r - 0.02, h - r - 0.02, z - 0.16), (x + r + 0.02, h + r + 0.02, z + 0.07), 0.005, 700, CHROME, 0.2, 1.0)

    if d.steps:
        a, b = d.steps
        x = d.half - 0.015
        step = box((x, d.floor + 0.035, (a + b) / 2), (0.055, 0.022, (b - a) / 2), 0.018)
        o.add(mirrored(step), (-x - 0.08, d.floor - 0.01, a - 0.05), (x + 0.08, d.floor + 0.08, b + 0.05), 0.012, 900, DARK, 0.6)
    if d.rails:
        x, a, b = d.rails
        zs = np.linspace(a, b, 9)
        hs = d.surface(1, 1, np.full(9, x), zs)
        lift = 0.030 + 0.012 * np.sin(np.linspace(0, np.pi, 9))
        path = [(x, h + up, z) for h, up, z in zip(hs, lift, zs)]
        feet = [box((x, hs[i] + 0.010, zs[i]), (0.016, 0.028, 0.05), 0.012) for i in (0, 4, 8)]
        rail = union(*[capsule(p, q, 0.013) for p, q in zip(path, path[1:])], *feet, r=0.012)
        o.add(mirrored(rail), (-x - 0.05, min(hs) - 0.03, a - 0.08), (x + 0.05, max(hs) + 0.08, b + 0.08), 0.009, 2400, (0.45, 0.45, 0.46), 0.35, 0.8)
    if d.fin:
        z = d.fin[0]
        h = d.surface(1, 1, 0.0, z)
        fin = lambda p: (np.linalg.norm((p - (0, h, z)) / (0.022, 0.046, 0.085), axis=1) - 1) * 0.03
        o.add(fin, (-0.05, h - 0.02, z - 0.12), (0.05, h + 0.08, z + 0.12), 0.007, 260, DARK, 0.3)
    if d.handles:
        shapes = []
        for z in d.handles:
            y = d.handle_height if np.isscalar(d.handle_height) else line_at(d.handle_height, z)
            x = d.flank(y, z)
            shapes.append(union(box((x + 0.018, y, z), (0.010, 0.014, 0.090), 0.009), box((x, y, z - 0.07), (0.022, 0.012, 0.016), 0.006), box((x, y, z + 0.07), (0.022, 0.012, 0.016), 0.006), r=0.006))
        o.add(mirrored(union(*shapes)), (-d.half - 0.08, y - 0.06, min(d.handles) - 0.12), (d.half + 0.08, y + 0.06, max(d.handles) + 0.12), 0.006, 750 * len(d.handles), CHROME, 0.22, 0.95)
    if d.chrome_belt:
        points, thick = d.chrome_belt
        hs = [h for _, h in points]

        def belt(p):
            along = np.maximum(points[0][0] - p[:, 2], p[:, 2] - points[-1][0])
            return np.maximum(np.maximum(np.abs(body(p) - 0.002) - 0.006, np.abs(p[:, 1] - line_at(points, p[:, 2])) - thick), along)

        o.add(mirrored(belt), (-d.half - 0.03, min(hs) - 0.03, points[0][0] - 0.03), (d.half + 0.03, max(hs) + 0.03, points[-1][0] + 0.03), 0.0055, 4000, CHROME, 0.2, 0.95)
    if d.grille:
        make_grille(d, o)
    if d.bumpers:
        for sign, h, wide, tall, deep, out, color in d.bumpers:
            z = d.surface(2, sign, 0.0, h) + sign * out
            bow = (d.bow_front if sign < 0 else d.bow_rear) * (wide / d.half) ** 2
            bar = lambda p, z=z, h=h, sign=sign, bow=bow: smooth_max(np.abs(p[:, 2] - z + sign * bow * (np.abs(p[:, 0]) / wide) ** 3) - deep, smooth_max(np.abs(p[:, 0]) - wide, np.abs(p[:, 1] - h) - tall, 0.03), 0.02)
            o.add(bar, (-wide - 0.03, h - tall - 0.03, z - deep - 0.03 - max(0, sign) * abs(bow) - 0.02), (wide + 0.03, h + tall + 0.03, z + deep + 0.03 + max(0, -sign) * abs(bow) + 0.02), 0.010, 2200, *color)
    if d.badge:
        x, h, size = d.badge
        z = d.front(x, h) - 0.010
        k = size / 0.06
        strokes = [capsule((k * (-0.040 + 0.030 * i), h - 0.031 * k, z), (k * (-0.010 + 0.030 * i), h + (0.031 - 0.012 * i) * k, z), 0.007 * k) for i in range(3)]
        o.add(union(*strokes, r=0.004), (-0.09 * k, h - 0.05 * k, z - 0.02), (0.09 * k, h + 0.05 * k, z + 0.02), 0.0035, 900, CHROME, 0.15, 1.0)
    for sign, h, wide, tall in d.skid:
        z = d.surface(2, sign, 0.0, h) + sign * -0.012
        bow = d.bow_front if sign < 0 else d.bow_rear
        plate = lambda p, z=z, h=h, sign=sign: smooth_max(np.abs(p[:, 2] - z + sign * bow * (np.abs(p[:, 0]) / d.half) ** d.bow_power) - 0.024, smooth_max(np.abs(p[:, 0]) - wide, np.abs(p[:, 1] - h) - tall, 0.02), 0.012)
        o.add(plate, (-wide - 0.04, h - tall - 0.03, z - 0.10), (wide + 0.04, h + tall + 0.03, z + 0.10), 0.009, 900, (0.42, 0.42, 0.43), 0.42, 0.7)
    if d.garnish:
        h, wide, tall = d.garnish
        z = d.rear(0.0, h)
        bar = lambda p: smooth_max(np.abs(p[:, 2] - (z + 0.008 - d.bow_rear * (np.abs(p[:, 0]) / d.half) ** d.bow_power)) - 0.010, smooth_max(np.abs(p[:, 0]) - wide, np.abs(p[:, 1] - h) - tall, 0.008), 0.006)
        o.add(bar, (-wide - 0.05, h - tall - 0.02, z - 0.10), (wide + 0.05, h + tall + 0.02, z + 0.04), 0.007, 900, CHROME, 0.2, 0.95)
    x, h, z = d.mirror
    wide, tall, deep = d.mirror_half
    house = box((x, h, z), d.mirror_half, 0.048)
    if d.mirror_arm:
        foot = d.flank(h - 0.06, z - 0.03) - 0.02
        arm = capsule((foot, h - 0.055, z - 0.04), (x - 0.05, h - 0.045, z - 0.03), 0.022)
        o.add(mirrored(arm), (-x, h - 0.1, z - 0.1), (x, h, z + 0.03), 0.010, 500, DARK, 0.5)
    glass = box((x, h, z + deep - 0.039), (wide - 0.016, tall - 0.016, 0.004), 0.003)
    o.add(mirrored(glass), (-x - wide - 0.012, h - tall - 0.004, z + deep - 0.055), (x + wide + 0.012, h + tall + 0.004, z + deep - 0.025), 0.005, 400, (0.34, 0.36, 0.37), 0.02, 1.0)
    if d.more_outside:
        d.more_outside(d, o)
    o.make()
    m = Part(d, "Mirrors")
    m.add(mirrored(minus(house, box((x, h, z + deep + 0.001), (wide - 0.015, tall - 0.015, 0.040), 0.012), r=0.006)), (-x - wide - 0.022, h - tall - 0.024, z - deep - 0.035), (x + wide + 0.022, h + tall + 0.024, z + deep + 0.025), 0.008, 2600)
    m.make()


def make_grille(d, o):
    """keys: low, high, half, spread (wider at the top), bars, frame, style."""
    g = {"spread": 0.0, "bars": 0.055, "thick": 0.010, "frame": 0.009, "style": "bars", "round": 0.03, "color": (0.10, 0.10, 0.105)} | d.grille
    low, high, half = g["low"], g["high"], g["half"]
    hs = np.linspace(low - 0.03, high + 0.03, 12)
    zs = d.front(np.zeros(12), hs)
    depth = lambda p: p[:, 2] - np.interp(p[:, 1], hs, zs) - d.bow_front * (np.abs(p[:, 0]) / d.half) ** d.bow_power
    middle = (low + high) / 2

    def edge(p, grow=0.0):
        wide = half + g["spread"] * (p[:, 1] - middle) / (high - low) * 2 + grow
        return smooth_max(np.abs(p[:, 0]) - wide, np.abs(p[:, 1] - middle) - (high - low) / 2 - grow, g["round"])

    def fill(p):
        x, y = p[:, 0], p[:, 1]
        k = g["bars"]
        if g["style"] == "mesh":
            u, v = (x + y) / k, (x - y) / k
            bars = np.minimum(np.abs(u % 1 - 0.5), np.abs(v % 1 - 0.5)) * k * 0.7 - g["thick"] * 0.4
        elif g["style"] == "posts":
            bars = np.abs((np.abs(x) + k / 2) % k - k / 2) - g["thick"]
        else:
            bars = np.abs((y - middle + k / 2) % k - k / 2) - g["thick"]
        return np.maximum(bars, np.maximum(edge(p), np.abs(depth(p) - 0.004) - 0.012))

    wide = half + abs(g["spread"]) + 0.05
    region = ((-wide, low - 0.04, zs.min() - 0.04), (wide, high + 0.04, zs.max() + 0.06 + d.bow_front * (wide / d.half) ** d.bow_power))
    o.add(fill, *region, 0.0068, 5200, g["color"], 0.32, 0.6)
    if g["frame"]:
        o.add(lambda p: np.hypot(edge(p, 0.006), depth(p) + 0.002) - g["frame"], *region, 0.0065, 3600, CHROME, 0.2, 0.95)


def make_lamps(d):
    housing = Part(d, "Housings")
    body = d.body

    def shell(polygons, sign, color, depth):
        for points, _ in polygons:
            xs, hs = zip(*points)
            inner, low, high = max(min(xs) - 0.02, 0), min(hs) - 0.025, max(hs) + 0.025
            wide = min(max(xs), d.half)
            z = d.surface(2, sign, min(inner + 0.02, d.half - 0.1), (low + high) / 2)
            reach = z - sign * 0.42

            def bowl(p):
                along = sign * (reach - p[:, 2])
                return np.maximum(body(p) + depth, np.maximum(np.maximum(inner - np.abs(p[:, 0]), along), np.abs(p[:, 1] - (low + high) / 2) - (high - low) / 2))

            a, b = sorted((reach, z + sign * 0.03))
            housing.add(bowl, (-d.half - 0.05, low - 0.03, a - 0.03), (d.half + 0.05, high + 0.03, b + 0.03), 0.014, 2000, *color)

    shell(d.front_lamps, -1, ((0.05, 0.05, 0.055), 0.28, 0.4), 0.050)
    shell(d.rear_lamps, 1, ((0.10, 0.012, 0.012), 0.25, 0.3), 0.042)

    r = d.main_radius
    front = lambda name, x, h, back: d.front(x, h) + back
    main, rings = [], []
    for x, h in d.main:
        z = front("main", x, h, d.main_depth)
        main.append(lambda p, c=(x, h, z): np.linalg.norm((p - c) / (1, 1, 0.55), axis=1) * 0.7 - r * 0.7)
        rings.append(minus(cylinder((x, h, z + 0.014), 2, r + 0.013, 0.028), cylinder((x, h, z + 0.004), 2, r + 0.002, 0.06), r=0.004))
    zs = [z for x, h in d.main for z in [front("", x, h, 0)]]
    hs = [h for _, h in d.main]
    if rings:
        housing.add(lambda p: np.maximum(mirrored(union(*rings))(p), body(p) + 0.006), (-d.half, min(hs) - 0.10, min(zs) - 0.05), (d.half, max(hs) + 0.10, max(zs) + 0.12), 0.0065, 1400 * len(rings), CHROME, 0.12, 1.0)
    for x, h in d.fog:
        z = front("fog", x, h, 0.012)
        ring = minus(cylinder((x, h, z), 2, 0.045, 0.022), cylinder((x, h, z - 0.012), 2, 0.035, 0.05))
        housing.add(mirrored(ring), (-x - 0.07, h - 0.07, z - 0.05), (x + 0.07, h + 0.07, z + 0.04), 0.007, 900, CHROME, 0.25, 0.9)
        main.append(cylinder((x, h, z), 2, 0.034, 0.010))
    housing.make()

    def tubes(lines, sign, r, back):
        out = []
        for points in lines:
            path = []
            for (x0, h0), (x1, h1) in zip(points, points[1:]):
                for t in np.linspace(0, 1, 5)[: None if (x1, h1) == points[-1] else -1]:
                    x, h = x0 + (x1 - x0) * t, h0 + (h1 - h0) * t
                    path.append((x, h, d.surface(2, sign, x, h) - sign * back))
            out += [capsule(a, b, r) for a, b in zip(path, path[1:])]
        return out

    loose = d.loose_lamps(d) if d.loose_lamps else {}

    def lamp(name, shapes, cell, count, extra=None):
        extra = loose.get(name, extra)
        part = Part(d, name)
        if shapes:
            bare = mirrored(union(*shapes))
            # Never through the cover.
            f = lambda p: np.maximum(bare(p), body(p) + 0.006)
            # Search only around the lamp: a coarse look at the whole end first.
            sign = 1 if name in ("LampTail", "LampBrake", "LampReverse", "LampTurnRear") else -1
            z = d.nose if sign < 0 else d.end
            a, b = sorted((z + sign * 0.06, z - sign * 0.60))
            axes = [np.arange(-d.half - 0.05, d.half + 0.05, 0.02), np.arange(d.floor, d.top + 0.05, 0.02), np.arange(a, b, 0.02)]
            q = np.stack(np.meshgrid(*axes, indexing="ij"), -1).reshape(-1, 3)
            near = q[f(q) < 0.03]
            part.add(f, near.min(0) - 0.03, near.max(0) + 0.03, cell, count)
        if extra:
            part.add(*extra)
        if not part.points:
            # The game expects every lamp; a speck inside the car for those without.
            part.add(box((0, d.floor + 0.2, d.middle), (0.004,) * 3, 0.001), (-0.01, d.floor + 0.19, d.middle - 0.01), (0.01, d.floor + 0.21, d.middle + 0.01), 0.003, 12)
        part.make()

    t = d.lamp_thick
    lamp("LampMain", main, 0.0075, 1800)
    lamp("LampDay", tubes(d.day, -1, 0.0068 * t, 0.028), 0.0062, 1800)
    lamp("LampTurn", tubes(d.turn, -1, 0.012 * t, 0.040), 0.007, 500)
    lamp("LampTail", tubes(d.tail, 1, 0.0088 * t, 0.030), 0.007, 2400)
    third = None
    if d.third_brake:
        h, z = d.third_brake
        third = (box((0, h, z), (0.13, 0.006, 0.008), 0.004), (-0.16, h - 0.03, z - 0.04), (0.16, h + 0.03, z + 0.04), 0.005, 200)
    lamp("LampBrake", tubes(d.brake, 1, 0.017 * t, 0.034), 0.0075, 900, third)
    lamp("LampReverse", tubes(d.reverse, 1, 0.015 * t, 0.034), 0.007, 400)
    lamp("LampTurnRear", tubes(d.turn_rear, 1, 0.016 * t, 0.034), 0.007, 500)

    plates = Part(d, "Plates")
    for sign, h in ((-1, d.plates[0]), (1, d.plates[1])):
        w, tall = 0.215, 0.0675
        x = d.rear_plate_x if sign > 0 else 0.0
        if d.behind and sign > 0:
            z = np.array([d.behind.end])
        else:
            z = d.surface(2, sign, np.full(3, x), np.array([h - tall, h, h + tall]))
        z = (z.min() - 0.014 - d.plates_out[0]) if sign < 0 else (z.max() + 0.008 + d.plates_out[1])
        p = np.array([(x - w, h - tall, z), (x + w, h - tall, z), (x + w, h + tall, z), (x - w, h + tall, z)], float)
        faces = [(0, 1, 2), (0, 2, 3)] if sign > 0 else [(0, 2, 1), (0, 3, 2)]
        uv = [(0, 0), (1, 0), (1, 1), (0, 1)] if sign > 0 else [(1, 0), (0, 0), (0, 1), (1, 1)]
        plates.raw(p, faces, np.tile((0.0, 0.0, float(sign)), (4, 1)), uv=uv)
    plates.make()


def make_cabin(d):
    """The cabin of make_car.py, moved to this car's seats and cut to its walls."""
    c = Part(d, "Cabin")
    body = d.body
    leather = (0.045, 0.044, 0.046) if d.dark_seats else LEATHER
    # In make_car.py the driver sits at (0.37, 0.045, 0.27).
    sx, sh, sz = d.seat
    move, dash_move = d.seat_move, d.dash_move

    def add(f, low, high, cell, count, *finish, by=move, wide=1.0, gap=0.035, cut=True):
        def g(p):
            q = p - by
            q = np.stack([q[:, 0] / wide, q[:, 1], q[:, 2]], 1)
            v = f(q)
            return np.maximum(v, body(p) + gap) if cut else v

        size = np.array([wide, 1, 1])
        c.add(g, np.array(low) * size + by, np.array(high) * size + by, cell, count, *finish)

    w = d.dash_wide
    core = box((0, 0.300, -0.70), (0.80, 0.150, 0.20), 0.07)
    shelf = box((0, 0.405, -0.86), (0.82, 0.045, 0.28), 0.035)
    # Over the dials, which are not stretched with the rest.
    hx = sx / w
    hood = box((hx, 0.468, -0.625), (0.185, 0.050, 0.115), 0.045)
    face = box((hx, 0.445, -0.505), (0.150, 0.058, 0.050), 0.012)
    add(minus(union(core, shelf, hood, r=0.05), face, r=0.012), (-0.9, 0.08, -1.16), (0.9, 0.56, -0.42), 0.012, 5200, DARK, 0.85, by=dash_move, wide=w)
    add(box((-0.18, 0.335, -0.495), (0.52, 0.020, 0.020), 0.010), (-0.75, 0.29, -0.54), (0.40, 0.38, -0.45), 0.008, 700, GREY if d.dark_seats else (0.30, 0.19, 0.115), 0.35, by=dash_move, wide=w)
    add(box((-0.02, 0.465, -0.545), (0.130, 0.078, 0.010), 0.010, turn=-0.12), (-0.17, 0.37, -0.59), (0.13, 0.56, -0.50), 0.006, 600, (0.012, 0.013, 0.015), 0.12, by=dash_move)
    vents = [minus(box((x, 0.385, -0.500), (0.062, 0.027, 0.020), 0.008), *[box((x, 0.385 + dy, -0.49), (0.054, 0.0045, 0.03), 0.002) for dy in (-0.014, 0, 0.014)], r=0.002) for x in (-0.62, -0.235, 0.62)]
    add(union(*vents), (-0.70, 0.34, -0.54), (0.70, 0.43, -0.47), 0.005, 2600, BLACK, 0.5, by=dash_move, wide=w)
    add(union(*[cylinder((x, 0.255, -0.485), 2, 0.024, 0.020) for x in (-0.12, -0.02, 0.08)]), (-0.16, 0.22, -0.52), (0.12, 0.29, -0.45), 0.006, 700, GREY, 0.4, 0.4, by=dash_move)
    console = union(box((0, 0.06, -0.08), (0.105, 0.125, 0.52), 0.04), box((0, 0.205, 0.26), (0.095, 0.045, 0.17), 0.035), r=0.03)
    add(console, (-0.14, -0.12, -0.65), (0.14, 0.27, 0.50), 0.012, 1600, SOFT, 0.7)
    lever = union(capsule((0, 0.17, -0.20), (0, 0.285, -0.215), 0.011), box((0, 0.305, -0.215), (0.022, 0.030, 0.026), 0.018), r=0.01)
    add(union(lever, capsule((0.055, 0.19, -0.02), (0.055, 0.235, 0.13), 0.013)), (-0.05, 0.14, -0.28), (0.09, 0.36, 0.17), 0.006, 900, BLACK, 0.35)

    def seat(x, z, w=0.245):
        lean = 0.30
        base = box((x, 0.045, z), (w, 0.075, 0.255), 0.06, turn=0.08)
        rest = box((x, 0.40, z + 0.335), (w - 0.015, 0.33, 0.065), 0.055, turn=lean)
        wings = [box((x + s * (w - 0.03), 0.36, z + 0.275), (0.045, 0.22, 0.060), 0.040, turn=lean) for s in (-1, 1)]
        sides = [box((x + s * (w - 0.03), 0.095, z), (0.045, 0.055, 0.22), 0.040) for s in (-1, 1)]
        head = box((x, 0.815, z + 0.452), (0.125, 0.085, 0.045), 0.040, turn=0.12)
        return union(union(base, rest, *wings, *sides, r=0.03), head)

    add(union(seat(-sx, 0.27), seat(sx, 0.27)), (-sx - 0.28, -0.06, -0.05), (sx + 0.28, 0.93, 0.85), 0.018, 5200, leather, 0.62)
    posts = [capsule((x + s * 0.05, 0.68, 0.69), (x + s * 0.05, 0.79, 0.72), 0.007) for x in (-sx, sx) for s in (-1, 1)]
    add(union(*posts), (-sx - 0.18, 0.65, 0.65), (sx + 0.18, 0.82, 0.75), 0.006, 400, CHROME, 0.2, 1.0)
    for row in d.rows:
        z = 0.27 + row
        add(union(seat(-0.42, z), seat(0.42, z), seat(0.0, z + 0.01, 0.19)), (-0.72, -0.06, z - 0.31), (0.72, 0.93, z + 0.60), 0.022, 4200, leather, 0.62, gap=0.05)
    floor = max(d.floor + 0.12, sh - 0.27)
    c.add(lambda p: np.maximum(np.abs(p[:, 1] - floor) - 0.04, body(p) + 0.04), (-d.half, floor - 0.08, d.nose + 0.75), (d.half, floor + 0.08, d.end), 0.04, 800, BLACK, 0.95)
    walls = [d.flank(sh + 0.19, sz - 0.25 + row) - 0.09 for row in [0] + [r for r in d.rows if r < 1.2]]
    rests = [box((x, sh + 0.19, sz - 0.25 + row), (0.055, 0.030, 0.23), 0.025) for x, row in zip(walls, [0] + [r for r in d.rows if r < 1.2])]
    c.add(lambda p: np.maximum(mirrored(union(*rests))(p), body(p) + 0.03), (-d.half, sh + 0.13, sz - 0.52), (d.half, sh + 0.25, sz + max([0] + d.rows)), 0.012, 1100, SOFT, 0.7)

    # Hanging from the roof: mirror and visors, behind the top of the screen.
    head = d.top - 0.095
    zs = np.linspace(d.nose + 0.4, d.middle, 60)
    roof = d.surface(1, 1, np.zeros(60), zs)
    front = float(zs[np.argmax(roof > head - 0.02)])
    mirror = union(box((0, head - 0.09, front + 0.05), (0.115, 0.032, 0.012), 0.012), capsule((0, head - 0.06, front + 0.045), (0, head, front + 0.06), 0.010), r=0.006)
    c.add(mirror, (-0.14, head - 0.14, front), (0.14, head + 0.02, front + 0.10), 0.007, 600, BLACK, 0.4)
    c.add(box((0, head - 0.09, front + 0.064), (0.106, 0.025, 0.002), 0.001), (-0.12, head - 0.13, front + 0.055), (0.12, head - 0.05, front + 0.075), 0.004, 200, (0.34, 0.36, 0.37), 0.02, 1.0)
    # The front edge of the lining, along the top of the windscreen.
    top = [(x, h) for x, h in d.screen[0] if h > sum(h for _, h in d.screen[0]) / len(d.screen[0])]
    side = max(top)
    crown = lambda x: np.interp(abs(x), *zip(*sorted(top)))
    xs = np.linspace(-side[0], side[0], 13)
    hs = np.array([crown(x) for x in xs]) - 0.004
    skin = np.stack([xs, hs, d.front(xs, hs)], 1)
    edge = skin - gradient(body, skin) * 0.030
    hs = edge[:, 1]
    c.add(union(*[capsule(p, q, 0.017) for p, q in zip(edge, edge[1:])]), (-side[0] - 0.03, hs.min() - 0.03, min(z for *_, z in edge) - 0.03), (side[0] + 0.03, hs.max() + 0.03, max(z for *_, z in edge) + 0.03), 0.010, 1400, (0.24, 0.23, 0.22), 0.95)
    visors = union(*[box((x, head - 0.005, front + 0.20), (0.170, 0.008, 0.070), 0.007, turn=-0.08) for x in (-0.36, 0.36)])
    tucked = lambda p: np.maximum(visors(p), body(p) + 0.04)
    if tucked(np.array([[-0.36, head - 0.005, front + 0.20]]))[0] < 0:
        c.add(tucked, (-0.56, head - 0.05, front + 0.10), (0.56, head + 0.04, front + 0.30), 0.007, 700, LIGHT, 0.9)
    column = union(capsule((sx, 0.395, -0.52), (sx, 0.425, -0.42), 0.042), capsule((sx, 0.425, -0.445), (sx - 0.145, 0.445, -0.440), 0.008), capsule((sx, 0.425, -0.445), (sx + 0.145, 0.445, -0.440), 0.008), r=0.01)
    add(column, (sx - 0.17, 0.33, -0.58), (sx + 0.17, 0.49, -0.36), 0.008, 900, BLACK, 0.5, by=dash_move)
    if d.more_cabin:
        d.more_cabin(d, c)
    c.make()

    dials = Part(d, "Dials")
    w, h, y, z = 0.140, 0.048, 0.447, -0.535
    p = np.array([(sx - w, y - h, z + 0.012), (sx + w, y - h, z + 0.012), (sx + w, y + h, z - 0.012), (sx - w, y + h, z - 0.012)]) + dash_move
    dials.raw(p, [(0, 1, 2), (0, 2, 3)], np.tile((0, 0.24, 0.97), (4, 1)), uv=[(0, 0), (1, 0), (1, 1), (0, 1)])
    dials.make()


# --- What the game has to know ---------------------------------------------------


def fit(d):
    """Places on the finished car, in the axes of the game."""
    at = lambda x, h, z: [round(v, 4) for v in d.place(x, h, z)]
    # The windscreen: foot and direction of its middle line.
    low, high = min(h for _, h in d.screen[0]), max(h for _, h in d.screen[0])
    hs = np.array([low, high])
    z = d.front(np.zeros(2), hs)
    side = float(d.front(0.5, (low + high) / 2) - d.front(0.0, (low + high) / 2))
    along = np.array([hs[1] - hs[0], z[1] - z[0]]) / np.hypot(hs[1] - hs[0], z[1] - z[0])
    foot_h = low - 0.035
    # What follows the cab of a truck: where it ends, and its floor.
    whole = d.behind or Behind(d.end, d.top, d.half, d.floor, 0.0)
    lamp_low = [h for shape, _ in d.front_lamps for _, h in shape]
    lamp_x = np.mean([x for x, _ in d.main])
    lamp_h = np.mean([h for _, h in d.main])
    # Without lamps in the body, no glass at its back is one.
    tail = [h for shape, _ in d.rear_lamps for _, h in shape] or [d.floor]
    back = [h for _, h in d.back_glass[0]] if d.back_glass else [d.belt]
    word_h = min(back) + 0.05
    word = d.rear(np.zeros(2), np.array([word_h, word_h + 0.15]))
    if d.behind:
        word_h, word = whole.words - 0.06, np.full(2, whole.end)
    roof_z, roof_end = d.roof_load or (d.middle, d.end - 0.2)
    wing_z, wing_h = d.wing or (roof_end, d.surface(1, 1, 0.0, roof_end))
    key_h = (d.plates[1] + min(back)) / 2 + 0.02
    key_z, pipe = (whole.end, whole.end) if d.behind else (d.rear(0.0, key_h), d.rear(0.4, d.floor + 0.12))
    # Clear of the windscreen, and under it on a flat front.
    foot_z = z[0] + (foot_h - low) * along[1] / along[0]
    bonnet_z = min(d.nose + 0.28, foot_z - 0.10)
    if bonnet_z > d.nose + 0.03:
        bonnet = (d.surface(1, 1, 0.0, bonnet_z), bonnet_z)
    else:
        bonnet = (foot_h - 0.22, d.front(0.0, foot_h - 0.22))
    sill, sill_h = (whole.half, whole.deck - 0.10) if d.behind else (d.flank(d.floor + 0.12, d.base / 2), d.floor + 0.03)
    data = {
        "size": [round(2 * whole.half, 3), round(whole.top, 3), round(whole.end - d.nose, 3)],
        "ground": round(d.ground, 4),
        "belt": round(d.belt + d.ground, 4),
        "eyes": [round(v, 4) for v in d.place(*d.eyes)],
        "steering_wheel": [round(v, 4) for v in d.place(*d.steer_at)],
        "sheet": [round(d.sheet_z - d.front_axle, 4), round(d.sheet_top + d.ground, 4), round(d.span, 4)],
        "screen": {
            "foot": at(0, foot_h, foot_z),
            "up": [round(float(along[0]), 4), round(float(along[1]), 4)],
            "bow": round(side / 0.25, 4),
        },
        "wipers": list(d.wipers),
        "wiper_length": d.wiper_length,
        "beams": at(lamp_x, lamp_h, d.front(lamp_x, lamp_h) - 0.05),
        # Glass before and behind these is a lamp, below this height.
        "lamps": [round(d.nose + 0.45 - d.front_axle, 3), round(d.end - 0.42 - d.front_axle, 3), round(max(lamp_low) + 0.02 + d.ground, 3), round(max(tail) + 0.02 + d.ground, 3)],
        "tint_from": round(d.seat[2] + 0.36 - d.front_axle, 3),
        "sticker": {"at": at(0, word_h + 0.06, word.mean() + 0.006), "lean": round(float(np.arctan2(word[0] - word[1], 0.15)), 3)},
        "tubes": {"x": round(sill - 0.10, 3), "y": round(sill_h + d.ground, 3), "z": round(d.base / 2 - d.front_axle, 3), "length": round(d.base - 2 * d.arch - 0.12, 3)},
        "extras": {
            "wing": at(0, wing_h, wing_z),
            "roof": at(0, d.surface(1, 1, 0.0, roof_z), roof_z),
            "nose": at(0, d.floor + 0.10, d.nose),
            "tail": at(0, d.floor + 0.10, pipe),
            "bonnet": at(0, *bonnet),
            "key": at(0, key_h, key_z - 0.02),
            "wide": round(d.half / 0.90, 3),
        },
    }
    if d.tandem:
        data["tandem"] = d.tandem
    if d.gate:
        data["gate"] = [round(v / 2048, 6) for v in d.gate[2:]]
    return data


def to_toml(data):
    plain = {k: v for k, v in data.items() if not isinstance(v, dict)}
    text = "# Written by tools/assets/make_cars.py; do not edit.\n"
    text += "".join(f"{k} = {json.dumps(v)}\n" for k, v in plain.items())
    for name, table in data.items():
        if isinstance(table, dict):
            text += f"\n[{name}]\n" + "".join(f"{k} = {json.dumps(v)}\n" for k, v in table.items())
    return text


def make_shell(d):
    low, high = limits(d)
    outer = Part(d, "Body")
    outer.add(d.body, low, high, 0.018 if d.length < 6 else 0.030, d.body_triangles)
    outer.make()
    lining = Part(d, "Lining")
    lining.add(lambda p: d.body(p) + 0.032, low, high, 0.024 if d.length < 6 else 0.045, 15000, inwards=True)
    lining.make()
    make_wheels(d)


def make_cargo(d):
    if d.cargo:
        part = Part(d, "Cargo")
        d.cargo(d, part)
        part.make()


def make_inside(d):
    make_cabin(d)
    old.steering_wheel(lambda name: Part(d, name, own=True))
    old.wiper(d.wiper_length, lambda name: Part(d, name, own=True))


STEPS = {"mask": paint_mask, "shell": make_shell, "outside": make_outside, "lamps": make_lamps, "inside": make_inside, "cargo": make_cargo}


def work(name, step, out):
    """One step in a process of its own."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    d = importlib.import_module(f"cars.{name}").design()
    if step == "mask":
        paint_mask(d, ROOT / "assets/cars" / name)
        if d.art:
            d.art(ROOT / "assets/cars" / name)
    else:
        STEPS[step](d)
    pathlib.Path(out).write_bytes(pickle.dumps(DONE))


def make(name, only=None):
    folder = ROOT / "assets/cars" / name
    folder.mkdir(parents=True, exist_ok=True)
    steps = [s for s in STEPS if only is None or (s == "mask") == (only == "mask")]
    script = str(pathlib.Path(__file__).with_name("make_cars.py"))
    with tempfile.TemporaryDirectory() as temporary:
        files = [pathlib.Path(temporary) / s for s in steps]
        jobs = [subprocess.Popen([sys.executable, script, name, "step", s, str(f)]) for s, f in zip(steps, files)]
        if any([job.wait() for job in jobs]):
            sys.exit(f"{name}: a step failed")
        done = [pickle.loads(f.read_bytes()) for f in files]
    if only == "mask":
        return
    bpy.ops.wm.read_factory_settings(use_empty=True)
    for title, points, faces, normals, colors, finish, uvs in sum(done, []):
        part = old.Part(title)
        # An eighth of a millimetre and a tenth of a degree: Git packs that to half.
        points, normals = np.round(points * 8192) / 8192, np.round(normals * 512) / 512
        part.points, part.faces, part.normals, part.colors, part.finish, part.uvs = [points], [faces], [normals], [colors], [finish], [uvs]
        part.make()
    (folder / "fit.toml").write_text(to_toml(fit(importlib.import_module(f"cars.{name}").design())))
    bpy.ops.export_scene.gltf(
        filepath=str(folder / "model.glb"), export_yup=True, export_normals=True,
        export_vertex_color="ACTIVE", export_materials="NONE", export_animations=False,
    )
