"""Shared parts of the motorcycles in tools/assets/bikes, and their rider.

The axes are those of carkit.py: x to the right, h up from the road, z back from
the front axle. What turns or swings in the game is a part of its own, written
around its joint. The shapes are our own: they copy no real motorcycle.
"""

import json
import pathlib
import tomllib

import bpy
import numpy as np
from scipy.interpolate import PchipInterpolator

import make_car as old
from carkit import ROOT, Field, to_toml
from make_car import ALLOY, BLACK, CHROME, DARK, GREY, RUBBER, mirrored, smoothstep
from sdf import *

G = 9.81
# A finish of 0 takes the paint of the garage.
PAINT = ((1, 1, 1), 0.0, 0.0)
GOLD = ((0.62, 0.40, 0.12), 0.24, 0.9)
IRON = ((0.16, 0.16, 0.165), 0.42, 0.75)
CAST = ((0.30, 0.30, 0.31), 0.48, 0.7)
STEEL = ((0.55, 0.55, 0.56), 0.22, 1.0)
DISC = ((0.42, 0.42, 0.43), 0.34, 0.95)
SATIN = ((0.035, 0.035, 0.038), 0.45, 0.1)
SEAT = ((0.022, 0.022, 0.024), 0.72, 0.0)
PLASTIC = ((0.030, 0.030, 0.032), 0.62, 0.0)


class Bike:
    """Measures from the data file, and the parts made so far."""

    def __init__(self, name):
        self.name = name
        data = tomllib.loads((ROOT / "data/vehicles" / f"{name}.toml").read_text())
        g, s = data["geometry"], data["suspension"]
        self.size = data["size"]
        self.front_axle, self.rear_axle = g["front_axle_m"], g["rear_axle_m"]
        self.base = self.front_axle + self.rear_axle
        self.r, self.w = g["wheel_radius_m"], g["wheel_width_m"]
        self.rake = np.radians(g["rake_deg"])
        weight = data["body"]["mass_kg"] * G / self.base
        height = [
            r - top + travel - load / s[end]["spring"]
            for r, top, travel, load, end in zip(
                self.r, g["hub_top_m"], s["travel_m"], (weight * self.rear_axle, weight * self.front_axle), ("front", "rear")
            )
        ]
        self.ground = -(height[0] * self.rear_axle + height[1] * self.front_axle) / self.base
        self.hubs = [np.array([0, self.r[0], 0.0]), np.array([0, self.r[1], self.base])]
        self.parts = {}

    def part(self, name, joint=None):
        if name not in self.parts:
            self.parts[name] = Part(name, np.array([0, -self.ground, self.front_axle]) if joint is None else np.array(joint, float))
        return self.parts[name]

    def along_fork(self, h, back=0.0):
        """Point on the fork at this height; `back` moves towards the axis."""
        t = (h - self.r[0]) / np.cos(self.rake)
        c, s = np.cos(self.rake), np.sin(self.rake)
        return np.array([0, h - back * s, t * s + back * c])

    def place(self, p):
        return [round(float(v), 4) for v in np.array(p, float) + [0, self.ground, -self.front_axle]]


class Part(old.Part):
    def __init__(self, name, joint):
        super().__init__(name)
        self.joint = joint

    def put(self, f, low, high, cell, triangles, look, inwards=False):
        """Mirrored or not, as the box says."""
        return self.add(f, low, high, cell, triangles, look[0], look[1], look[2], inwards=inwards)

    def both(self, f, low, high, cell, triangles, look):
        """The same on both sides; the box is that of the right side."""
        m = lambda p: f(np.concatenate([np.abs(p[:, :1]), p[:, 1:]], 1))
        for sign in (1, -1):
            a, b = sorted((sign * low[0], sign * high[0]))
            self.add(m, (a, *low[1:]), (b, *high[1:]), cell, triangles, look[0], look[1], look[2])

    def finish_part(self):
        self.points = [p - self.joint for p in self.points]
        self.make()


def bounds(points, grow):
    p = np.array(points, float)
    return p.min(0) - grow, p.max(0) + grow


def curve(zs, values):
    f = PchipInterpolator(zs, values)
    return lambda z: f(np.clip(z, zs[0], zs[-1]))


def panel(points, half, r=0.03):
    """A side view (z, h) given a width: `half` is a number or a function of z and h."""
    side = Field(points, pad=0.25)

    def f(p):
        w = half(p[:, 2], p[:, 1]) if callable(half) else half
        return smooth_max(side(p[:, 2], p[:, 1]), (np.abs(p[:, 0]) - w) * 0.9, r)

    return f


def tube(points, r, blend=0.0):
    """Round bar through points."""
    p = [np.array(q, float) for q in points]
    rs = r if isinstance(r, (list, tuple)) else [r] * len(p)
    return union(*[capsule(a, b, ra, rb) for a, b, ra, rb in zip(p, p[1:], rs, rs[1:])], r=blend)


def smooth_path(points, steps=6):
    p = np.array(points, float)
    t = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(p, axis=0), axis=1))])
    f = PchipInterpolator(t, p)
    return [f(x) for x in np.linspace(0, t[-1], steps * (len(p) - 1) + 1)]


# --- Running gear ----------------------------------------------------------------


def wheel(b, i, spokes=5, wide=0.016, discs=(), disc_r=0.15, fork=0.0, look=ALLOY, sprocket=0.0):
    name = ("WheelFront", "WheelRear")[i]
    r, half = b.r[i], b.w[i] / 2
    rim_r = 0.216
    part = b.part(name, (0, 0, 0))
    size = ((-half - 0.012, -r - 0.012, -r - 0.012), (half + 0.012, r + 0.012, r + 0.012))
    # Round cross section, a little flatter for wide tyres.
    tall = min(half, (r - rim_r) * 1.02)

    def rubber(p):
        rho, x = np.hypot(p[:, 1], p[:, 2]), p[:, 0]
        a = np.arctan2(p[:, 2], p[:, 1])
        d = (np.sqrt((x / half) ** 2 + ((rho - r + tall) / tall) ** 2 + 1e-9) - 1) * min(half, tall)
        d = np.maximum(d, rim_r - 0.004 - rho)
        step = 2 * np.pi / 22
        slant = (a + np.sign(x) * step / 4 + np.abs(x) / half * 0.16) % step - step / 2
        groove = np.abs(slant) * rho - 0.0032
        groove = np.maximum(groove, np.maximum(np.abs(x) - 0.80 * half, 0.12 * half - np.abs(x)))
        crown = r - (1 - np.sqrt(np.clip(1 - (x / half) ** 2, 0, 1))) * tall
        return np.maximum(d, -np.maximum(groove, crown - 0.006 - rho))

    part.put(rubber, *size, 0.0055, 7500, (RUBBER, 0.86, 0.0))
    side = min(half * 0.78, 0.075)

    def rim(p):
        rho, x = np.hypot(p[:, 1], p[:, 2]), p[:, 0]
        well = rim_r - 0.006 - 0.012 * np.clip(1 - (x / side) ** 2, 0, 1)
        shell = np.maximum(np.abs(rho - well) - 0.0055, np.abs(x) - side)
        lip = np.hypot(rho - rim_r + 0.003, np.abs(x) - side) - 0.006
        step = 2 * np.pi / spokes
        a = (np.arctan2(p[:, 2], p[:, 1]) + np.pi) % step - step / 2
        share = rho / rim_r
        bar = np.abs(np.abs(a) * rho - fork * smoothstep(0.35, 0.95, share)) - wide * (1.15 - 0.45 * share)
        bar = smooth_max(bar, np.abs(x) - (0.034 - 0.018 * share), 0.008)
        bar = smooth_max(bar, rho - rim_r + 0.004, 0.004)
        hub = cylinder((0, 0, 0), 0, 0.038, max(0.045, side * 0.7), 0.008)(p)
        return np.minimum(np.minimum(shell, lip), smooth_min(bar, hub, 0.016))

    part.put(rim, *size, 0.005, 7500, (look, 0.26, 0.85))
    axle = cylinder((0, 0, 0), 0, 0.012, 0.10 if i else 0.085)
    part.put(axle, (-0.11, -0.02, -0.02), (0.11, 0.02, 0.02), 0.005, 200, STEEL)
    for x in discs:
        def disc(p, x=x):
            rho = np.hypot(p[:, 1], p[:, 2])
            a = np.arctan2(p[:, 2], p[:, 1])
            ring = np.maximum(np.abs(rho - disc_r * 0.86) - disc_r * 0.14, np.abs(p[:, 0] - x) - 0.0028)
            step = 2 * np.pi / 20
            row = lambda at, shift: np.hypot(((a + shift * step) % step - step / 2) * rho, rho - disc_r * at) - 0.0045
            holes = np.minimum(row(0.93, 0.0), row(0.80, 0.5))
            arms = np.maximum(np.abs(((a + np.pi) % (np.pi / 3)) - np.pi / 6) * rho - 0.010, np.maximum(np.abs(p[:, 0] - x * 0.92) - 0.0035, np.maximum(rho - disc_r * 0.76, 0.03 - rho)))
            return np.minimum(np.maximum(ring, -holes), arms)

        part.put(disc, (x - 0.012, -disc_r - 0.01, -disc_r - 0.01), (x + 0.012, disc_r + 0.01, disc_r + 0.01), 0.0032, 5200, DISC)
    if sprocket:
        x = -0.085

        def teeth(p):
            rho = np.hypot(p[:, 1], p[:, 2])
            a = np.arctan2(p[:, 2], p[:, 1])
            edge = sprocket + 0.004 * np.cos(a * 42)
            open_ = np.maximum(np.abs(((a + np.pi) % (2 * np.pi / 6)) - np.pi / 6) * rho - 0.020, np.abs(rho - sprocket * 0.62) - sprocket * 0.16)
            return np.maximum(np.maximum(rho - edge, np.abs(p[:, 0] - x) - 0.003), -open_)

        part.put(teeth, (x - 0.01, -sprocket - 0.01, -sprocket - 0.01), (x + 0.01, sprocket + 0.01, sprocket + 0.01), 0.004, 1200, IRON)


def fork(b, spread, top, slider=0.45, look=GOLD, upside_down=True, r=0.026, caliper=(1,), disc_r=0.15, clamps=(0.0, -0.17)):
    """Tubes and clamps turn with the bars; the lower legs also follow the wheel."""
    steer = b.part("Steer", b.head)
    lower = b.part("ForkLower", b.hubs[0])
    x = np.array([spread, 0, 0])
    a, m = b.along_fork(top), b.along_fork(slider)
    outer = r if upside_down else r * 0.78
    steer.both(capsule(a + x, m + x, outer), *bounds([a + x, m + x], 0.04), 0.006, 900, look if upside_down else STEEL)
    for k, drop in enumerate(clamps):
        c = b.along_fork(top + drop - 0.012)
        back = b.along_fork(top + drop - 0.012, 0.045)
        yoke = union(capsule(c - x, c + x, 0.024), capsule(c + x, c + x + (0, 0.001, 0), 0.034), capsule(back, back + (0, 0.001, 0), 0.036), r=0.03)
        yoke = smooth_max_of(mirrored(yoke), box((0, c[1], c[2] + 0.02), (spread + 0.05, 0.020, 0.10), 0.006, turn=-b.rake), 0.006)
        steer.put(yoke, (-spread - 0.06, c[1] - 0.07, c[2] - 0.07), (spread + 0.06, c[1] + 0.07, c[2] + 0.11), 0.008, 1300, IRON if k else CAST)
    hub = b.hubs[0]
    foot = b.along_fork(b.r[0] - 0.01)
    leg = capsule(m + x + (b.along_fork(slider + 0.06) - m), foot + x, r * 0.80 if upside_down else r * 1.12)
    lower.both(leg, *bounds([m + x, foot + x], 0.09), 0.006, 900, STEEL if upside_down else CAST)
    shoe = union(capsule(foot + x + (0, 0.07, 0.03), foot + x - (0, 0.012, 0), 0.026, 0.024), cylinder(hub + x, 0, 0.026, 0.024), r=0.015)
    lower.both(shoe, *bounds([hub + x], 0.115), 0.006, 700, CAST)
    for side in caliper:
        reach = disc_r * 0.88
        c = np.array([side * (spread - 0.012), b.r[0] + 0.45 * reach, 0.86 * reach])
        body = union(box(c, (0.026, 0.050, 0.030), 0.012, turn=-0.45), capsule(c, (side * spread, b.r[0] + 0.10, 0.045), 0.010), r=0.012)
        lower.put(body, *bounds([c], (0.05, 0.085, 0.085)), 0.0055, 900, IRON)
        hose = tube(smooth_path([c + (side * 0.02, 0.04, 0.02), (side * spread, b.r[0] + 0.22, 0.17), m + (side * spread, 0.05, 0.04)]), 0.004)
        lower.put(hose, *bounds([c, m + (side * spread, 0.05, 0.05), (side * spread, b.r[0] + 0.22, 0.17)], 0.03), 0.005, 400, SATIN)


def smooth_max_of(a, b, r):
    return lambda p: smooth_max(a(p), b(p), r)


def swingarm(b, pivot, spread, thick=0.026, look=CAST, caliper=0.0, chain=0.030):
    part = b.part("Swing", pivot)
    p, hub = np.array(pivot, float), b.hubs[1]
    arm = tube([p + (spread * 0.8, 0, 0), p + (spread, 0.0, 0.16), hub + (spread, 0, 0)], [thick * 1.25, thick * 1.2, thick * 0.9], 0.02)
    flat = lambda q: np.maximum(arm(q), np.abs(np.abs(q[:, 0]) - spread * 0.95) - thick * 0.62)
    part.both(flat, *bounds([p + (spread, 0, 0), hub + (spread, 0, 0)], 0.055), 0.007, 1500, look)
    cross = union(capsule(p - (spread, 0, 0), p + (spread, 0, 0), thick * 1.1), capsule(p + (-spread, 0, 0.13), p + (spread, 0, 0.13), thick * 0.9), r=0.02)
    part.put(cross, *bounds([p + (spread, 0, 0), p + (-spread, 0, 0.13)], 0.045), 0.008, 700, look)
    end = box(hub + (spread, 0, 0), (0.012, 0.024, 0.045), 0.008)
    part.both(end, *bounds([hub + (spread, 0, 0)], 0.07), 0.006, 500, STEEL)
    if caliper:
        c = hub + (spread - 0.030, 0.070, -0.075)
        part.put(box(c, (0.020, 0.028, 0.040), 0.010, turn=0.5), *bounds([c], 0.06), 0.006, 500, IRON)
    if chain:
        x, small = -0.085, 0.034
        start = p + (0, 0.02, -0.075)

        def links(q):
            along = lambda s, a, c: capsule((x, a[1] + s * small, a[2]), (x, c[1] + s * caliper_r, c[2]), 0.0075)(q)
            caliper_r = 0.093
            d = np.minimum(along(1, start, hub), along(-1, start, hub))
            return np.maximum(d, np.abs(q[:, 0] - x) - 0.0065) + 0.0012 * np.cos(q[:, 2] * 2 * np.pi / 0.0159)

        part.put(links, (x - 0.02, min(start[1], hub[1]) - 0.12, start[2] - 0.03), (x + 0.02, start[1] + 0.10, hub[2] + 0.02), 0.0045, 2200, IRON)
        guard = box((x, (start[1] + hub[1]) / 2 + 0.085, (start[2] + hub[2]) / 2 + 0.04), (0.017, 0.010, 0.17), 0.006, turn=-0.12)
        part.put(guard, *bounds([(x, (start[1] + hub[1]) / 2 + 0.085, (start[2] + hub[2]) / 2 + 0.04)], (0.03, 0.05, 0.20)), 0.007, 500, PLASTIC)


def bars(b, grip, bar_from, sweep=0.10, r=0.011, levers=True):
    """Handlebar or clip-ons: `grip` is the middle of the right grip."""
    part = b.part("Steer", b.head)
    g = np.array(grip, float)
    out = np.array([1, 0.0 - 0.06, sweep]) / np.linalg.norm([1, 0.06, sweep])
    a, c = g - out * 0.062, g + out * 0.062
    part.both(tube([*bar_from, a, c], r, 0.01), *bounds([*bar_from, a, c], 0.03), 0.006, 900, SATIN)
    grip_shape = lambda p: capsule(a, c, 0.0165)(p) + 0.0008 * np.cos(p[:, 0] * 900)
    part.both(grip_shape, *bounds([a, c], 0.025), 0.004, 1000, ((0.018, 0.018, 0.019), 0.9, 0.0))
    part.both(capsule(c + out * 0.004, c + out * 0.020, 0.019), *bounds([c], 0.045), 0.005, 250, CAST)
    pod = box(a - out * 0.022, (0.018, 0.020, 0.022), 0.010)
    part.both(pod, *bounds([a - out * 0.022], 0.045), 0.005, 400, PLASTIC)
    if levers:
        start = a - out * 0.030 + (0, 0, -0.022)
        lever = tube(smooth_path([start, start + (0.05, -0.002, -0.032), start + (0.17, -0.012, -0.026)], 4), 0.0055, 0.004)
        part.both(lever, *bounds([start, start + (0.17, -0.012, -0.034)], 0.02), 0.004, 500, STEEL)
        tank = cylinder(start + (0.0, 0.035, 0.004), 1, 0.019, 0.016)
        part.put(tank, *bounds([start + (0, 0.035, 0.004)], 0.03), 0.005, 300, SATIN)
    b.grip = g


def pegs(b, x, h, z):
    part = b.part("Frame")
    c = np.array([x, h, z])
    part.both(union(capsule(c - (0.05, 0, 0), c + (0.035, 0, 0), 0.011), box(c - (0.055, 0.0, 0), (0.008, 0.050, 0.030), 0.01, turn=0.5), r=0.008), *bounds([c], 0.10), 0.006, 700, CAST)
    pedal = tube([c + (-0.02, -0.02, 0.0), c + (-0.02, -0.035, -0.10), c + (0.012, -0.028, -0.135)], 0.007, 0.006)
    part.both(pedal, *bounds([c + (0.012, -0.05, -0.14), c], 0.03), 0.005, 500, STEEL)
    b.peg = np.array([x + 0.0, h + 0.075, z + 0.055])


def side_stand(b, x, h, z):
    a = np.array([-x, h, z])
    end = np.array([-x - 0.10, 0.012, z - 0.10])
    part = b.part("Stand", a)
    part.put(union(capsule(a, end, 0.009), box(end, (0.024, 0.005, 0.030), 0.004), r=0.008), *bounds([a, end], 0.05), 0.006, 500, SATIN)


def lamp(b, name, f, low, high, cell=0.005, triangles=700, steer=False, look=((1, 1, 1), 0.3, 0.0)):
    b.part(name, b.head if steer else None).put(f, low, high, cell, triangles, look)


def turn_signals(b, x, h, z, back, stalk=0.06):
    """Two on stalks: `back` tells the rear ones."""
    c = np.array([x, h, z])
    part = b.part("Frame")
    part.both(tube([c - (stalk, 0, 0), c], 0.007), *bounds([c - (stalk, 0, 0), c], 0.02), 0.005, 250, PLASTIC)
    shell = lambda p: np.linalg.norm((p - c) / (1.0, 0.62, 1.15), axis=1) * 0.7 - 0.026 * 0.7
    side = 1 if back else -1
    part.both(lambda p: np.maximum(shell(p), side * (p[:, 2] - z) - 0.006), *bounds([c], 0.045), 0.005, 350, PLASTIC)
    lens = mirrored(lambda p: np.maximum(shell(p) + 0.001, 0.007 - side * (p[:, 2] - z)))
    lamp(b, "LampTurnRear" if back else "LampTurn", lens, (-x - 0.045, h - 0.03, z - 0.04), (x + 0.045, h + 0.03, z + 0.04), 0.005, 700)


def plate(b, h, z, lean=0.35):
    """Motorcycle plate, 28 by 11 cm."""
    w, tall = 0.140, 0.050
    c, s = np.cos(lean), np.sin(lean)
    p = np.array([(x, h + y * c, z - y * s) for x, y in ((-w, -tall), (w, -tall), (w, tall), (-w, tall))])
    b.part("Plates").raw(p, [(0, 1, 2), (0, 2, 3)], np.tile((0, s, c), (4, 1)), uv=[(0, 0), (1, 0), (1, 1), (0, 1)])
    b.part("Frame").put(box((0, h, z - 0.010), (w + 0.006, tall + 0.006, 0.006), 0.004, turn=-lean), (-w - 0.03, h - 0.09, z - 0.06), (w + 0.03, h + 0.09, z + 0.04), 0.0065, 300, PLASTIC)


def dials(b, h, z, half=0.075, tall=0.0257, lean=1.05):
    c, s = np.cos(lean), np.sin(lean)
    q = b.part("Dials", b.head)
    p = np.array([(x, h + y * c, z - y * s) for x, y in ((-half, -tall), (half, -tall), (half, tall), (-half, tall))])
    q.raw(p + np.array([0, s, c]) * 0.012, [(0, 1, 2), (0, 2, 3)], np.tile((0, s, c), (4, 1)), uv=[(0, 0), (1, 0), (1, 1), (0, 1)])
    case = box((0, h, z), (half + 0.012, tall + 0.014, 0.010), 0.008, turn=-lean)
    b.part("Steer", b.head).put(case, (-half - 0.03, h - 0.06, z - 0.07), (half + 0.03, h + 0.06, z + 0.07), 0.006, 700, PLASTIC)


def mirrors(b, foot, glass, steer=True, size=(0.058, 0.036)):
    part = b.part("Steer", b.head) if steer else b.part("Frame")
    foot, glass = np.array(foot, float), np.array(glass, float)
    part.both(tube(smooth_path([foot, (foot + glass) / 2 + (0, 0.02, -0.015), glass + (-0.01, -0.01, -0.012)], 4), 0.0055), *bounds([foot, glass], 0.05), 0.005, 500, SATIN)
    egg = lambda p: np.linalg.norm((p - glass) / (size[0], size[1], 0.022), axis=1) * 0.022 - 0.022
    part.both(lambda p: smooth_max(egg(p), p[:, 2] - glass[2] - 0.004, 0.004), *bounds([glass], (size[0] + 0.02, size[1] + 0.02, 0.035)), 0.0055, 700, PLASTIC)
    face = lambda p: np.maximum(np.hypot((p[:, 0] - glass[0]) / size[0], (p[:, 1] - glass[1]) / size[1]) * size[1] - size[1] * 0.90, np.abs(p[:, 2] - glass[2] - 0.004) - 0.002)
    part.both(face, *bounds([glass], (size[0] + 0.01, size[1] + 0.01, 0.015)), 0.004, 300, ((0.34, 0.36, 0.37), 0.02, 1.0))


# --- Rider ------------------------------------------------------------------------


THIGH, SHIN, ARM, FOREARM, SPINE, SHOULDER, HIP = 0.43, 0.42, 0.29, 0.265, 0.47, 0.175, 0.095
JEANS = ((0.020, 0.023, 0.030), 0.88, 0.0)
JACKET = ((0.030, 0.031, 0.034), 0.70, 0.0)
CLOTH = 0.0018


def folds(p, scale, amount=CLOTH):
    """Creases of cloth."""
    x, y, z = (p * scale).T
    return amount * (np.sin(y * 1.0 + 1.4 * np.sin(x * 0.7 + z * 0.5)) * 0.7 + np.sin(y * 1.9 + x * 0.9 - z * 0.8) * 0.3)


def make_rider():
    """Limbs hang down from their upper joint; the game bends them."""
    done = []

    def part(name):
        done.append(Part(name, np.zeros(3)))
        return done[-1]

    torso = part("Torso")
    trunk = union(
        box((0, 0.20, 0.015), (0.140, 0.16, 0.095), 0.085),
        box((0, 0.34, 0.020), (0.175, 0.125, 0.110), 0.10),
        capsule((-0.150, SPINE - 0.030, 0.012), (0.150, SPINE - 0.030, 0.012), 0.074),
        capsule((0, SPINE, 0.01), (0, SPINE + 0.06, -0.005), 0.062),
        r=0.05,
    )
    torso.put(lambda p: np.maximum(trunk(p) + folds(p, 46), 0.015 - p[:, 1]), (-0.27, 0.0, -0.17), (0.27, 0.62, 0.18), 0.011, 5200, JACKET)
    hem = box((0, 0.045, 0.012), (0.150, 0.030, 0.110), 0.03)
    torso.put(lambda p: hem(p) + folds(p, 60, 0.002), (-0.18, 0.0, -0.14), (0.18, 0.09, 0.15), 0.010, 900, JACKET)
    hips = union(box((0, 0.0, 0.020), (0.150, 0.080, 0.105), 0.075), capsule((-HIP, -0.01, 0), (HIP, -0.01, 0), 0.088), r=0.04)
    torso.put(lambda p: hips(p) + folds(p, 50, 0.002), (-0.22, -0.13, -0.15), (0.22, 0.10, 0.17), 0.012, 1800, JEANS)
    # Bands across chest and back that take the paint of the bike.
    for y, tall in ((0.335, 0.030), (0.285, 0.008)):
        band = lambda p, y=y, tall=tall: np.maximum(trunk(p) - 0.0025, np.abs(p[:, 1] - y) - tall)
        torso.put(band, (-0.24, y - tall - 0.02, -0.15), (0.24, y + tall + 0.02, 0.17), 0.009, 1500, PAINT)
    zipper = lambda p: np.maximum(np.maximum(trunk(p) - 0.003, np.abs(p[:, 0]) - 0.005), np.maximum(p[:, 2] + 0.02, np.abs(p[:, 1] - 0.27) - 0.20))
    torso.put(zipper, (-0.015, 0.05, -0.14), (0.015, 0.50, 0.0), 0.0045, 300, IRON)

    for name, open_ in (("HelmetFull", False), ("HelmetOpen", True)):
        h = part(name)
        middle = np.array([0, 0.135, -0.012])
        ball = lambda p: np.linalg.norm((p - middle) / (0.88, 1.0, 1.10), axis=1) * 0.93 - 0.137 * 0.93
        jaw = box((0, 0.052, -0.070), (0.080, 0.050, 0.092), 0.05)
        low, high = ((0.075, 0.170) if not open_ else (0.020, 0.185))
        shell = union(ball, jaw, r=0.045) if not open_ else ball
        shell = smooth_max_of(shell, lambda p: 0.012 - p[:, 1] if not open_ else 0.030 - p[:, 1] - np.clip(-p[:, 2], 0, 0.1) * 0.25, 0.015)

        def port(p, low=low, high=high):
            return smooth_max(np.abs(p[:, 1] - (low + high) / 2) - (high - low) / 2, p[:, 2] + 0.022 + 0.0 * p[:, 0], 0.02)

        h.put(minus(shell, port, r=0.006), (-0.15, -0.02, -0.20), (0.15, 0.30, 0.17), 0.0075, 4200, PAINT)
        eye = union(ball, jaw, r=0.045)
        visor = lambda p, port=port: np.maximum(eye(p) - 0.001, port(p) - 0.002)
        h.put(visor, (-0.15, low - 0.02, -0.21), (0.15, high + 0.02, 0.01), 0.0075, 1500, ((0.012, 0.012, 0.014), 0.05, 0.25))
        h.put(box((0, 0.014, -0.01), (0.075, 0.030, 0.085), 0.03), (-0.1, -0.03, -0.12), (0.1, 0.06, 0.1), 0.010, 500, ((0.02, 0.02, 0.02), 0.9, 0.0))
        for x in (-1, 1):
            h.put(cylinder((x * 0.118, 0.115, -0.018), 0, 0.022, 0.010), (x * 0.118 - 0.02, 0.08, -0.05), (x * 0.118 + 0.02, 0.15, 0.015), 0.005, 220, SATIN)
        vent = union(box((0, 0.252, -0.060), (0.028, 0.007, 0.030), 0.006, turn=0.42), box((0, 0.050, -0.165), (0.026, 0.010, 0.006), 0.004))
        h.put(vent, (-0.05, 0.03, -0.18), (0.05, 0.285, -0.01), 0.006, 400, SATIN)

    arm = part("UpperArm")
    f = union(capsule((0, 0, 0), (0, -ARM, 0), 0.062, 0.050), capsule((0, 0.0, 0), (0, -0.05, 0), 0.066), r=0.03)
    arm.put(lambda p: f(p) + folds(p, 70), (-0.09, -ARM - 0.07, -0.09), (0.09, 0.09, 0.09), 0.009, 1500, JACKET)
    fore = part("Forearm")
    g = capsule((0, 0, 0), (0, -FOREARM + 0.045, 0), 0.052, 0.038)
    fore.put(lambda p: g(p) + folds(p, 80), (-0.08, -FOREARM - 0.0, -0.08), (0.08, 0.07, 0.08), 0.008, 1300, JACKET)
    # A closed hand in a glove, the thumb towards the middle of the bike.
    fist = union(box((0, -FOREARM - 0.004, 0.002), (0.043, 0.030, 0.032), 0.020), capsule((0, -FOREARM + 0.07, 0), (0, -FOREARM + 0.03, 0), 0.036, 0.030), r=0.02)
    fingers = lambda p: fist(p) + 0.0022 * (0.5 + 0.5 * np.cos(p[:, 0] * 2 * np.pi / 0.021)) * (p[:, 1] < -FOREARM + 0.015)
    fore.put(fingers, (-0.07, -FOREARM - 0.05, -0.06), (0.07, -FOREARM + 0.12, 0.06), 0.006, 1400, ((0.018, 0.018, 0.019), 0.75, 0.0))

    thigh = part("Thigh")
    t = capsule((0, 0, 0), (0, -THIGH, 0), 0.088, 0.063)
    thigh.put(lambda p: t(p) + folds(p, 55), (-0.12, -THIGH - 0.08, -0.12), (0.12, 0.11, 0.12), 0.011, 1700, JEANS)
    shin = part("Shin")
    s = union(capsule((0, 0, 0), (0, -0.14, 0.012), 0.062, 0.060), capsule((0, -0.14, 0.012), (0, -SHIN + 0.02, 0), 0.060, 0.046), r=0.03)
    shin.put(lambda p: np.maximum(s(p) + folds(p, 65), -SHIN + 0.010 - p[:, 1]), (-0.09, -SHIN - 0.03, -0.09), (0.09, 0.08, 0.10), 0.010, 1500, JEANS)
    boot = part("Boot")
    leather = ((0.030, 0.026, 0.023), 0.55, 0.0)
    b = union(capsule((0, 0.055, 0.004), (0, -0.02, 0.004), 0.043), box((0, -0.042, -0.058), (0.043, 0.032, 0.118), 0.03), r=0.03)
    boot.put(b, (-0.07, -0.09, -0.20), (0.07, 0.12, 0.09), 0.008, 1500, leather)
    boot.put(box((0, -0.074, -0.058), (0.046, 0.010, 0.124), 0.008), (-0.07, -0.10, -0.20), (0.07, -0.05, 0.09), 0.008, 500, ((0.42, 0.40, 0.36), 0.85, 0.0))
    for p in done:
        p.finish_part()


# --- Writing ----------------------------------------------------------------------


def write(folder):
    folder.mkdir(parents=True, exist_ok=True)
    # Not finer than an eighth of a millimetre: Git packs that much better.
    bpy.ops.export_scene.gltf(
        filepath=str(folder / "model.glb"), export_yup=True, export_normals=True,
        export_vertex_color="ACTIVE", export_materials="NONE", export_animations=False,
    )


LAMPS = ["LampMain", "LampDay", "LampTurn", "LampTail", "LampBrake", "LampTurnRear"]


def make(design, name):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    b = Bike(name)
    design(b)
    for lamp_name in LAMPS:
        assert lamp_name in b.parts, f"{name} has no {lamp_name}"
    for part in b.parts.values():
        part.points = [np.round(p * 8192) / 8192 for p in part.points]
        part.normals = [np.round(n * 512) / 512 for n in part.normals]
        part.finish_part()
    folder = ROOT / "assets/cars" / name
    write(folder)
    hip = np.array(b.hip, float)
    data = {
        "size": [b.size["width_m"], b.size["height_m"], b.size["length_m"]],
        "ground": round(b.ground, 4),
        "head": b.place(b.head),
        "swing": b.place(b.swing),
        "stand": b.place(b.stand),
        "hubs": [b.place(h) for h in b.hubs],
        "beam": b.place(b.beam),
        "lamp_turns": b.lamp_turns,
        "rider": {
            "hip": b.place(hip), "lean": b.lean, "head": b.nod, "grip": b.place(b.grip), "peg": b.place(b.peg),
            "helmet": b.helmet,
        },
    }
    (folder / "fit.toml").write_text(to_toml(data))
    print(json.dumps(data))
