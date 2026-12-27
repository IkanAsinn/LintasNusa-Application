"""Goriki 16: a big truck on two axles, with the high wooden bed of the Goriki 6
and a load of vegetables under a tarpaulin that bulges over the edge."""

import dataclasses

import numpy as np

import truckart
from carkit import BLACK, CHROME, GREY, Behind, Crease, mirrored
from cars import daitetsu_26 as big
from sdf import box, capsule, cylinder, smooth_max, union
from truckkit import *

# Bed: front, end, half width outside, floor, top of the sides and of the front.
FRONT, END, HALF, DECK, SIDES, HEAD = 0.930, 6.320, 1.225, 1.290, 2.900, 3.260
RAIL, BASE = 0.425, 4.330
SHEET = 2048
# Where things are on art.webp, in pixels: left, top, right, bottom.
TAIL, BANNER, STRIP, FLAPS, TAPE = (0, 0, 1536, 1060), (0, 1080, 2048, 1340), (0, 1360, 2048, 1560), (0, 1580, 660, 2040), (1040, 1580, 2048, 1640)
LAMPS = (END - 0.045, 1.000, (0.52, 0.70, 0.88), (0.078, 0.056))
RUBBER_FLAP = (0.022, 0.022, 0.024)
# Replaced by the colour of the garage.
PAINT_COLOR = (0.52, 0.055, 0.045)
SKY, SAND, CANVAS, ROPE = (0.030, 0.130, 0.290), (0.62, 0.47, 0.22), (0.035, 0.120, 0.075), (0.50, 0.42, 0.26)


def chassis(d, o):
    frame(o, RAIL, 0.800, 1.050, -0.95, END - 0.08, (-0.70, 0.80, 1.80, 2.70, 3.60, 4.90, 5.60))
    leaves(o, 0.50, 0.0, 0.500, 1.50, 0.82, count=8, wide=0.045)
    leaves(o, 0.52, BASE, 0.500, 1.55, 0.82, count=10, wide=0.050)
    rear_axle(o, BASE, 0.500, 0.70, 1.30, shaft_from=0.80, shaft_h=0.84)
    engine = union(box((0, 0.92, -0.10), (0.36, 0.30, 0.58), 0.07), box((0, 0.84, 0.68), (0.22, 0.20, 0.34), 0.07), cylinder((0, 0.84, 0.40), 2, 0.29, 0.10), r=0.03)
    o.add(engine, (-0.42, 0.58, -0.72), (0.42, 1.26, 1.06), 0.030, 1300, (0.070, 0.068, 0.066), 0.7, 0.2)
    tank(o, (0.835, 0.760, 1.95), (0.290, 0.250, 0.52), 0.10)
    crate(o, (-0.86, 0.780, 1.40), (0.25, 0.19, 0.29))
    # Tanks of the air brakes.
    air = [cylinder((-0.82, h, 2.16), 2, 0.115, 0.34, 0.05) for h in (0.92, 0.66)]
    o.add(union(*air), (-0.95, 0.52, 1.80), (-0.69, 1.05, 2.52), 0.016, 1300, BLACK, 0.45)
    for z in (1.98, 2.34):
        slab(o, (-0.82, 0.79, z), (0.010, 0.27, 0.018), GREY, 0.5, 0.5)
    spare(o, 5.45, 0.640, 0.490, 0.125, 0.255)
    pipe = union(cylinder((-0.66, 0.66, 2.95), 2, 0.125, 0.28, 0.04), capsule((-0.30, 0.72, 0.55), (-0.66, 0.66, 2.70), 0.042), r=0.02)
    o.add(pipe, (-0.80, 0.51, 0.45), (-0.24, 0.80, 3.30), 0.018, 1100, (0.20, 0.14, 0.10), 0.75, 0.4)
    # Guards that keep others from getting under it.
    for s in (-1, 1):
        for h in (0.56, 0.80):
            slab(o, (s * 1.150, h, 3.09), (0.014, 0.036, 0.55), GREY, 0.5, 0.4)
        for z in (2.62, 3.56):
            slab(o, (s * 1.112, 0.86, z), (0.022, 0.38, 0.022), FRAME, 0.6)


def outside(d, o):
    chassis(d, o)
    z = float(d.front(0.0, 1.560))
    f, low, high = letters("GORIKI", (0, 1.560, z - 0.004), 0.100, 0.012)
    o.add(f, low, high, 0.0048, 5600, CHROME, 0.22, 0.95)
    x, h, z = d.mirror
    arms = union(
        capsule((1.10, 2.500, -0.80), (x - 0.01, 2.48, z - 0.06), 0.014), capsule((x - 0.01, 2.48, z - 0.06), (x - 0.01, 1.70, z - 0.06), 0.014),
        capsule((x - 0.01, 1.70, z - 0.06), (1.14, 1.64, -0.92), 0.014), r=0.01)
    o.add(mirrored(arms), (-x - 0.03, 1.60, z - 0.11), (x + 0.03, 2.55, -0.70), 0.0105, 1400, BLACK, 0.5)
    grip = capsule((1.205, 1.34, 0.555), (1.170, 2.34, 0.545), 0.013)
    o.add(mirrored(grip), (-1.24, 1.3, 0.50), (1.24, 2.37, 0.60), 0.009, 700, BLACK, 0.5)
    step = box((1.115, 0.600, -0.870), (0.075, 0.018, 0.150), 0.01)
    o.add(mirrored(step), (-1.21, 0.57, -1.04), (1.21, 0.63, -0.70), 0.011, 500, GREY, 0.6, 0.4)
    duct = union(box((-0.92, 1.85, 0.822), (0.110, 0.62, 0.045), 0.04), box((-0.92, 2.52, 0.822), (0.150, 0.095, 0.052), 0.04), r=0.02)
    o.add(duct, (-1.10, 1.20, 0.76), (-0.74, 2.64, 0.89), 0.018, 900, BLACK, 0.7)
    # Five amber lamps along the edge of the roof, on a rail with a deflector.
    for i, x in enumerate((-0.80, -0.40, 0.0, 0.40, 0.80)):
        z = float(d.front(abs(x), 2.500)) + 0.210
        foot = box((x, 2.700, z), (0.055, 0.022, 0.034), 0.010)
        o.add(foot, (x - 0.07, 2.66, z - 0.05), (x + 0.07, 2.74, z + 0.05), 0.008, 260, BLACK, 0.5)
        lens = box((x, 2.735, z), (0.045, 0.020, 0.026), 0.012)
        o.add(lens, (x - 0.06, 2.70, z - 0.04), (x + 0.06, 2.77, z + 0.04), 0.006, 260, (0.85, 0.30, 0.02), 0.2)
    both(o, (1.00, 0.60, 0.700), (0.150, 0.29, 0.006), RUBBER_FLAP, 0.85)


def tarpaulin(c):
    """Pulled tight over a heap that is higher than the sides, and tied down."""
    zs, xs = np.linspace(FRONT + 0.09, END - 0.06, 97), np.linspace(-1, 1, 49)
    z, x = zs[:, None], xs[None, :]
    share = (z - zs[0]) / (zs[-1] - zs[0])
    dome = (1 - np.abs(x) ** 3.0) * (1 - np.abs(2 * share - 1) ** 5.0)
    lumps = 0.035 * np.sin(z * 5.3 + 2.0 * np.sin(x * 4)) * np.sin(x * 7 + z * 1.7) + 0.022 * np.sin(z * 11 + x * 5)
    ropes = np.linspace(FRONT + 0.62, END - 0.62, 6)
    pulled = sum(np.exp(-(((z - r) / 0.075) ** 2)) for r in ropes)
    h = SIDES - 0.055 + dome * (0.50 + lumps - 0.050 * pulled) + 0.008 * np.sin(z * 37) * (1 - dome)
    p = np.stack([np.broadcast_to(x * (HALF - 0.065), h.shape), h, np.broadcast_to(z, h.shape)], -1)
    grid(c, p, CANVAS, 0.66, kind=CLOTH, up=np.array([0.0, 1.0, 0.0]))
    for r in ropes:
        i = int(np.argmin(np.abs(zs - r)))
        line = p[i] + (0, 0.010, 0)
        ends = [np.array([[s * (HALF + 0.028), 1.205, r + 0.04 * s], [s * (HALF + 0.020), SIDES + 0.030, r]]) for s in (-1, 1)]
        rope(c, np.concatenate([ends[0], line, ends[1][::-1]]), 0.0090, ROPE)


def cargo(d, c):
    middle, long = (FRONT + END) / 2, (END - FRONT) / 2
    # Beams on the frame, channels across them, and boards on top.
    both(c, (RAIL, 1.105, middle), (0.045, 0.055, long - 0.02), (0.55, 0.52, 0.50), 0.85, kind=WOOD)
    for z in np.linspace(FRONT + 0.06, END - 0.10, 12):
        slab(c, (0, 1.200, z), (HALF - 0.05, 0.042, 0.030), PAINT_COLOR, PAINT)
    for i, x in enumerate(np.linspace(-1.08, 1.08, 10)):
        slab(c, (x, DECK - 0.022, middle), (0.118, 0.020, long - 0.03), (0.62, 0.58, 0.55), 0.85, kind=WOOD, seed=i)

    # Sides: a channel at the bottom, the ornament, and wide boards up to the top
    # with narrow gaps higher up. Posts stand outside.
    edge = HALF - 0.026
    both(c, (edge - 0.010, 1.235, middle), (0.030, 0.068, long), PAINT_COLOR, PAINT, bevel=0.008)
    low, high = 1.315, 1.900
    for s in (-1, 1):
        for i in range(3):
            tall = (high - low) / 3
            h = low + tall * (i + 0.5)
            slab(c, (s * (edge - 0.036), h, middle), (0.015, tall / 2 - 0.0025, long - 0.02), SKY, 0.55, kind=PAINTED_WOOD, seed=10 * i + s, bevel=0.005)
        ahead = np.array([0, 0, 2 * long - 0.06]) * -s
        start = np.array([0, 1.510, middle + s * (long - 0.03)])
        slab(c, (s * (edge - 0.0205), 1.608, middle), (0.0025, 0.098, long - 0.03), SAND, 0.5, bevel=0.001, picture=(0, s, start, ahead, np.array([0, 0.196, 0]), part_of(STRIP)))
        for i in range(5):
            h = high + 0.050 + 0.073 + i * 0.188
            slab(c, (s * (edge - 0.036), h, middle), (0.014, 0.075, long - 0.02), SAND if i % 2 else SKY, 0.55, kind=PAINTED_WOOD, seed=60 + 7 * i + s, bevel=0.005)
        # Tape that shines in headlamps, as the rules ask for.
        for z in np.linspace(FRONT + 0.50, END - 0.50, 6):
            slab(c, (s * (edge + 0.0215), 1.235, z), (0.0015, 0.026, 0.27), (1, 1, 1), 0.35, bevel=0.0005, picture=(0, s, np.array([0, 1.209, z + s * 0.27]), np.array([0, 0, -s * 0.54]), np.array([0, 0.052, 0]), part_of(TAPE)))
    posts = np.linspace(FRONT + 0.038, END - 0.038, 10)
    for i, z in enumerate(posts):
        both(c, (HALF - 0.024, (1.18 + SIDES) / 2, z), (0.024, (SIDES - 1.18) / 2, 0.031), PAINT_COLOR, PAINT, bevel=0.006)
        for h in (1.410, 1.800, 2.023, 2.211, 2.399, 2.587, 2.775):
            both(c, (HALF + 0.0015, h, z), (0.004, 0.011, 0.011), (0.30, 0.29, 0.27), 0.5, 0.7, bevel=0.003)
        if 0 < i < 9:
            both(c, (HALF + 0.012, 1.150, z + 0.14), (0.022, 0.008, 0.008), GALVANISED, 0.45, 0.8, bevel=0.003)
            both(c, (HALF + 0.030, 1.165, z + 0.14), (0.007, 0.022, 0.008), GALVANISED, 0.45, 0.8, bevel=0.002)
    both(c, (edge - 0.022, SIDES + 0.004, middle), (0.040, 0.024, long), PAINT_COLOR, PAINT, bevel=0.008)

    # Front wall with its banner above the cab, open to the rear window.
    for x in (-1.185, -0.40, 0.40, 1.185):
        slab(c, (x, (1.20 + HEAD) / 2, FRONT + 0.034), (0.030, (HEAD - 1.20) / 2, 0.030), PAINT_COLOR, PAINT, bevel=0.006)
    for i, h in enumerate(np.arange(1.400, 1.95, 0.180)):
        slab(c, (0, h, FRONT + 0.056), (HALF - 0.05, 0.087, 0.014), SKY, 0.55, kind=PAINTED_WOOD, seed=100 + i, bevel=0.005)
    for h in np.arange(2.06, 2.76, 0.100):
        slab(c, (0, h, FRONT + 0.034), (HALF - 0.05, 0.010, 0.010), PAINT_COLOR, PAINT)
    for h in (2.800, HEAD - 0.020):
        slab(c, (0, h, FRONT + 0.032), (HALF - 0.004, 0.024, 0.034), PAINT_COLOR, PAINT, bevel=0.008)
    slab(c, (0, 3.020, FRONT + 0.012), (HALF - 0.012, 0.196, 0.010), SKY, 0.5, bevel=0.003, picture=(2, -1, np.array([HALF - 0.012, 2.824, 0]), np.array([-2 * HALF + 0.024, 0, 0]), np.array([0, 0.392, 0]), part_of(BANNER)))
    tarpaulin(c)

    # The tailgate: the picture goes over eight boards.
    z = END - 0.024
    both(c, (HALF - 0.034, (1.18 + SIDES) / 2, z - 0.006), (0.034, (SIDES - 1.18) / 2, 0.032), PAINT_COLOR, PAINT, bevel=0.007)
    slab(c, (0, 1.235, z), (HALF - 0.004, 0.062, 0.024), PAINT_COLOR, PAINT, bevel=0.008)
    slab(c, (0, 1.235, END + 0.001), (1.03, 0.026, 0.0015), (1, 1, 1), 0.35, bevel=0.0005, picture=(2, 1, np.array([-1.03, 1.209, 0]), np.array([2.06, 0, 0]), np.array([0, 0.052, 0]), part_of(TAPE)))
    wide, low, high = 1.010, 1.310, 2.695
    corner, across, up = np.array([-wide, low, 0]), np.array([2 * wide, 0, 0]), np.array([0, high - low, 0])
    tall = (high - low) / 8
    for i in range(8):
        slab(c, (0, low + tall * (i + 0.5), z + 0.004), (wide, tall / 2 - 0.0012, 0.014), SAND, 0.55, bevel=0.0035, picture=(2, 1, corner, across, up, part_of(TAIL)))
    both(c, (1.080, (low + high) / 2, z + 0.004), (0.068, (high - low) / 2 - 0.001, 0.014), SKY, 0.55, kind=PAINTED_WOOD, bevel=0.005)
    # Room for the sticker of the garage.
    slab(c, (0, (high + SIDES) / 2 - 0.006, z + 0.002), (1.148, 0.088, 0.013), SKY, 0.5, kind=PAINTED_WOOD, bevel=0.005, seed=5)
    slab(c, (0, SIDES + 0.004, z - 0.004), (HALF, 0.024, 0.034), PAINT_COLOR, PAINT, bevel=0.008)
    for x in (-0.75, 0.0, 0.75):
        slab(c, (x, 1.300, END - 0.002), (0.034, 0.055, 0.006), (0.20, 0.19, 0.18), 0.5, 0.6, bevel=0.002)
        c.add(cylinder((x, 1.288, END + 0.005), 0, 0.012, 0.045, 0.003), (x - 0.06, 1.27, END - 0.02), (x + 0.06, 1.31, END + 0.025), 0.006, 160, (0.20, 0.19, 0.18), 0.5, 0.6)
    for h in (1.75, 2.45):
        both(c, (1.140, h, END + 0.002), (0.055, 0.013, 0.008), GALVANISED, 0.4, 0.85, bevel=0.003)
        both(c, (1.095, h, END + 0.011), (0.010, 0.050, 0.008), GALVANISED, 0.4, 0.85, bevel=0.003)

    # Bar with the lamps, bumper, and rubber behind the wheels with a word on it.
    slab(c, (0, 1.000, END - 0.100), (1.15, 0.045, 0.024), FRAME, 0.6)
    slab(c, (0, 1.000, END - 0.040), (0.240, 0.085, 0.036), FRAME, 0.6)
    lamp_boxes(c, *LAMPS)
    both(c, (0.46, 0.80, END - 0.080), (0.030, 0.25, 0.024), FRAME, 0.6)
    slab(c, (0, 0.580, END - 0.050), (1.13, 0.055, 0.034), PAINT_COLOR, PAINT, bevel=0.010)
    slab(c, (0, 0.580, END - 0.0145), (1.08, 0.026, 0.0015), (1, 1, 1), 0.35, bevel=0.0005, picture=(2, 1, np.array([-1.08, 0.554, 0]), np.array([2.16, 0, 0]), np.array([0, 0.052, 0]), part_of(TAPE)))
    behind = BASE + 0.64
    slab(c, (0, 1.03, behind), (1.17, 0.018, 0.018), FRAME, 0.6)
    for s in (-1, 1):
        slab(c, (s * 0.850, 0.610, behind), (0.290, 0.410, 0.006), RUBBER_FLAP, 0.85, turn=-0.03, picture=(2, 1, np.array([s * 0.850 - 0.29, 0.200, 0]), np.array([0.58, 0, 0]), np.array([0, 0.82, 0]), part_of(FLAPS, 0.0 if s < 0 else 0.5, 0.5 if s < 0 else 1.0)))
    shade(c)


def loose_lamps(d):
    """Behind on the bed, and amber lenses around the corners of the bumper."""
    amber = big.loose_lamps(d)["LampTurn"]
    return {**rear_lamps(*LAMPS), "LampTurn": amber}


def art(folder):
    truckart.save(folder, SHEET, [
        (TAIL, truckart.tailgate), (BANNER, lambda w, h: truckart.banner(w, h, "SAYUR HARUS SEGAR")), (STRIP, truckart.ornament), (TAPE, truckart.tape),
        *truckart.flaps(FLAPS, "AWAS", "REM"),
    ])


def design():
    """The cab is that of the Daitetsu with another face: lamps in the grille
    panel instead of the bumper, and a wide mouth."""
    return dataclasses.replace(
        big.design(),
        name="goriki_16",
        creases=[Crease([(-1.05, 1.300), (0.0, 1.310), (0.74, 1.310)], 0.014, 0.10)],
        front_lamps=[([(0.760, 0.985), (0.730, 1.215), (1.6, 1.245), (1.6, 0.960), (0.80, 0.960)], 0.022)],
        front_trim=[
            ([(0, 0.955), (0, 1.440), (0.930, 1.420), (0.720, 1.250), (0.690, 0.955)], 0.020),
            ([(0, 0.560), (0, 0.815), (0.760, 0.815), (0.700, 0.560)], 0.02),
            ([(0, 0.30), (0, 0.530), (1.6, 0.530), (1.6, 0.30)], 0.0),
        ],
        front_seams=[[(0, 0.895), (1.25, 0.895)], [(0, 1.485), (1.05, 1.485), (1.15, 1.450)]],
        main=[(0.860, 1.090), (1.010, 1.098)], main_radius=0.062, main_depth=0.065,
        fog=[(0.880, 0.690)],
        grille={"low": 0.985, "high": 1.405, "half": 0.670, "bars": 0.140, "thick": 0.030, "style": "bars", "frame": 0.014, "round": 0.03, "spread": 0.16},
        badge=(0, 1.330, 0.120),
        rim={"truck": 10, "inch": 0.515},
        plates=(0.690, 1.000),
        wing=(END - 0.15, SIDES + 0.03),
        cargo=cargo, behind=Behind(END, HEAD, HALF, DECK, 2.715), art=art, gate=TAIL, tandem=0.0,
        loose_lamps=loose_lamps, more_outside=outside,
    )
