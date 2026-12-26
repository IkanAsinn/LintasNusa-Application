"""Goriki 6: a small six-wheeled truck, cab over the engine, with the high wooden
bed and the painted tailgate of the trucks on Java's north coast."""

import numpy as np

import truckart
from carkit import BLACK, CHROME, GREY, SOFT, Behind, Crease, Design, mirrored
from sdf import box, capsule, cylinder, smooth_max, union
from truckkit import *

# Bed: front, end, half width outside, floor, top of the sides and of the front.
FRONT, END, HALF, DECK, SIDES, HEAD = 0.745, 4.930, 1.020, 0.985, 2.500, 2.780
RAIL = 0.365
SHEET = 2048
# Where things are on art.webp, in pixels: left, top, right, bottom.
TAIL, BANNER, STRIP, FLAPS, TAPE = (0, 0, 1536, 1060), (0, 1080, 2048, 1340), (0, 1360, 2048, 1560), (0, 1580, 660, 2040), (1040, 1580, 2048, 1640)
LAMPS = (END - 0.045, 0.765, (0.40, 0.555, 0.71), (0.062, 0.048))
CREAM, TEAL = (0.60, 0.44, 0.19), (0.018, 0.155, 0.175)


def chassis(d, o):
    frame(o, RAIL, 0.590, 0.775, -0.80, 4.88, (-0.55, 0.62, 1.55, 2.45, 3.05, 3.70, 4.40))
    leaves(o, 0.44, 0.0, 0.39, 1.10, 0.60)
    leaves(o, 0.42, d.base, 0.39, 1.25, 0.60, count=8)
    rear_axle(o, d.base, 0.39, 0.60, shaft_from=0.55, shaft_h=0.60)
    # Engine and gearbox below the cab.
    engine = union(box((0, 0.66, -0.15), (0.27, 0.22, 0.42), 0.06), box((0, 0.60, 0.42), (0.17, 0.15, 0.25), 0.06), cylinder((0, 0.60, 0.15), 2, 0.21, 0.10), r=0.03)
    o.add(engine, (-0.32, 0.40, -0.62), (0.32, 0.92, 0.72), 0.022, 1500, (0.070, 0.068, 0.066), 0.7, 0.2)
    tank(o, (0.70, 0.585, 1.42), (0.215, 0.165, 0.40))
    crate(o, (-0.72, 0.60, 1.14), (0.20, 0.15, 0.24))
    crate(o, (-0.70, 0.585, 1.95), (0.18, 0.15, 0.40), GALVANISED, 0.5)
    spare(o, 4.24, 0.500, 0.385, 0.100, 0.205)
    # Silencer and pipe on the left.
    pipe = union(cylinder((-0.52, 0.52, 2.55), 2, 0.095, 0.26, 0.03), capsule((-0.20, 0.56, 0.40), (-0.52, 0.52, 2.30), 0.030), capsule((-0.52, 0.52, 2.80), (-0.60, 0.50, 2.88), 0.028), r=0.02)
    o.add(pipe, (-0.66, 0.38, 0.35), (-0.15, 0.65, 2.95), 0.014, 1300, (0.20, 0.14, 0.10), 0.75, 0.4)
    # Guards between the wheels, as far as the tank leaves room.
    for s, a, b in ((1, 1.95, 2.78), (-1, 2.45, 2.78)):
        for h in (0.46, 0.66):
            slab(o, (s * 0.945, h, (a + b) / 2), (0.012, 0.028, (b - a) / 2), GREY, 0.5, 0.4)
        for z in (a + 0.06, b - 0.06):
            slab(o, (s * 0.915, 0.66, z), (0.018, 0.24, 0.018), FRAME, 0.6)


def outside(d, o):
    chassis(d, o)
    # Name below the windscreen, and the emblem above the grille.
    z = float(d.front(0.0, 1.135))
    f, low, high = letters("GORIKI", (0, 1.135, z - 0.004), 0.085, 0.011)
    o.add(f, low, high, 0.0042, 5200, CHROME, 0.22, 0.95)
    # Mirrors on tubes from the corner of the cab.
    x, h, z = d.mirror
    arms = union(
        capsule((0.86, 2.02, -0.62), (x - 0.01, 2.00, z - 0.05), 0.012), capsule((x - 0.01, 2.00, z - 0.05), (x - 0.01, 1.36, z - 0.05), 0.012),
        capsule((x - 0.01, 1.36, z - 0.05), (0.88, 1.30, -0.76), 0.012), r=0.01)
    o.add(mirrored(arms), (-x - 0.03, 1.25, z - 0.10), (x + 0.03, 2.06, -0.55), 0.0085, 1300, BLACK, 0.5)
    # Bars to pull oneself up by, steps, and deflectors at the corners.
    grips = [capsule((0.885, 1.42, -0.80), (0.875, 1.80, -0.70), 0.011), capsule((0.945, 1.02, 0.47), (0.925, 1.95, 0.46), 0.011)]
    o.add(mirrored(union(*grips)), (-0.97, 1.0, -0.84), (0.97, 1.98, 0.50), 0.0075, 1200, BLACK, 0.5)
    step = box((0.865, 0.510, -0.655), (0.070, 0.018, 0.110), 0.01)
    o.add(mirrored(step), (-0.95, 0.48, -0.78), (0.95, 0.54, -0.53), 0.009, 500, GREY, 0.6, 0.4)
    # Air intake behind the cab, on the left.
    duct = union(box((-0.72, 1.52, 0.690), (0.085, 0.56, 0.036), 0.03), box((-0.72, 2.12, 0.690), (0.115, 0.075, 0.042), 0.03), r=0.02)
    o.add(duct, (-0.86, 0.94, 0.64), (-0.58, 2.22, 0.75), 0.014, 900, BLACK, 0.7)
    # Lamps for others to see how wide it is, and a sun shield over the glass.
    def visor(p):
        # Leans forward from the edge of the roof and follows the curve of the glass.
        out = d.front(np.abs(p[:, 0]), 2.02) - 0.050 + 0.42 * (p[:, 1] - 2.02) - p[:, 2]
        return np.max([np.abs(out) - 0.009, np.abs(p[:, 1] - 2.085) - 0.055, np.abs(p[:, 0]) - 0.79], 0)

    o.add(visor, (-0.84, 2.00, -1.20), (0.84, 2.17, -0.6), 0.0085, 2600, (0.03, 0.03, 0.033), 0.25)
    legs = [box((x, 2.120, float(d.front(x, 2.120)) - 0.016), (0.012, 0.016, 0.022), 0.004) for x in (0.20, 0.62)]
    o.add(mirrored(union(*legs)), (-0.66, 2.08, -1.10), (0.66, 2.16, -0.6), 0.007, 400, BLACK, 0.5)
    # Behind the front wheels hangs plain rubber.
    both(o, (0.80, 0.42, 0.515), (0.125, 0.20, 0.005), RUBBER_FLAP, 0.85)


RUBBER_FLAP = (0.022, 0.022, 0.024)


def cargo(d, c):
    middle, long = (FRONT + END) / 2, (END - FRONT) / 2
    # Beams on the frame, channels across them, and boards on top.
    both(c, (RAIL, 0.822, middle), (0.035, 0.046, long - 0.02), (0.55, 0.52, 0.50), 0.85, kind=WOOD)
    for z in np.linspace(FRONT + 0.06, END - 0.10, 9):
        slab(c, (0, 0.905, z), (HALF - 0.05, 0.037, 0.028), PAINT_COLOR, PAINT)
    for i, x in enumerate(np.linspace(-0.88, 0.88, 9)):
        slab(c, (x, DECK - 0.022, middle), (0.108, 0.018, long - 0.03), (0.62, 0.58, 0.55), 0.85, kind=WOOD, seed=i)

    # Sides: a channel at the bottom, three wide boards with the ornament, then
    # narrow ones with air between them, and posts outside.
    edge = HALF - 0.022
    both(c, (edge - 0.010, 0.930, middle), (0.026, 0.060, long), PAINT_COLOR, PAINT, bevel=0.008)
    low, high = 1.000, 1.500
    for s in (-1, 1):
        for i in range(3):
            tall = (high - low) / 3
            h = low + tall * (i + 0.5)
            slab(c, (s * (edge - 0.034), h, middle), (0.014, tall / 2 - 0.0025, long - 0.02), CREAM, 0.55, kind=PAINTED_WOOD, seed=10 * i + s, bevel=0.005)
        # The ornament is painted on a board of its own, along the middle.
        ahead = np.array([0, 0, 2 * long - 0.06]) * -s
        start = np.array([0, 1.168, middle + s * (long - 0.03)])
        slab(c, (s * (edge - 0.0195), 1.250, middle), (0.0025, 0.082, long - 0.03), CREAM, 0.5, bevel=0.001, picture=(0, s, start, ahead, np.array([0, 0.164, 0]), part_of(STRIP)))
        for i in range(5):
            h = high + 0.055 + 0.075 + i * 0.193
            slab(c, (s * (edge - 0.034), h, middle), (0.013, 0.069, long - 0.02), TEAL if i % 2 else CREAM, 0.55, kind=PAINTED_WOOD, seed=60 + 7 * i + s, bevel=0.005)
        # Tape that shines in headlamps, as the rules ask for.
        for z in np.linspace(FRONT + 0.45, END - 0.45, 5):
            slab(c, (s * (edge + 0.0175), 0.930, z), (0.0015, 0.026, 0.27), (1, 1, 1), 0.35, bevel=0.0005, picture=(0, s, np.array([0, 0.904, z + s * 0.27]), np.array([0, 0, -s * 0.54]), np.array([0, 0.052, 0]), part_of(TAPE)))
    posts = np.linspace(FRONT + 0.035, END - 0.035, 9)
    for i, z in enumerate(posts):
        both(c, (HALF - 0.022, (0.88 + SIDES) / 2, z), (0.021, (SIDES - 0.88) / 2, 0.027), PAINT_COLOR, PAINT, bevel=0.006)
        # Bolts through every board.
        for h in (1.085, 1.418, 1.63, 1.823, 2.016, 2.209, 2.402):
            both(c, (HALF + 0.0015, h, z), (0.004, 0.010, 0.010), (0.30, 0.29, 0.27), 0.5, 0.7, bevel=0.003)
        if 0 < i < 8:
            # Hooks for the ropes.
            both(c, (HALF + 0.012, 0.862, z + 0.12), (0.020, 0.007, 0.007), GALVANISED, 0.45, 0.8, bevel=0.003)
            both(c, (HALF + 0.028, 0.875, z + 0.12), (0.006, 0.020, 0.007), GALVANISED, 0.45, 0.8, bevel=0.002)
    both(c, (edge - 0.020, SIDES + 0.004, middle), (0.036, 0.022, long), PAINT_COLOR, PAINT, bevel=0.008)

    # Front wall with its banner, higher than the sides, open to the rear window.
    for x in (-0.985, -0.33, 0.33, 0.985):
        slab(c, (x, (0.90 + HEAD) / 2, FRONT + 0.030), (0.027, (HEAD - 0.90) / 2, 0.026), PAINT_COLOR, PAINT, bevel=0.006)
    for i, h in enumerate(np.arange(1.085, 1.50, 0.170)):
        slab(c, (0, h, FRONT + 0.050), (HALF - 0.05, 0.082, 0.013), CREAM, 0.55, kind=PAINTED_WOOD, seed=100 + i, bevel=0.005)
    for h in np.arange(1.62, 2.24, 0.095):
        slab(c, (0, h, FRONT + 0.030), (HALF - 0.05, 0.009, 0.009), PAINT_COLOR, PAINT)
    for h in (2.275, HEAD - 0.018):
        slab(c, (0, h, FRONT + 0.028), (HALF - 0.004, 0.022, 0.030), PAINT_COLOR, PAINT, bevel=0.008)
    slab(c, (0, 2.520, FRONT + 0.012), (HALF - 0.012, 0.225, 0.010), TEAL, 0.5, bevel=0.003, picture=(2, -1, np.array([HALF - 0.012, 2.297, 0]), np.array([-2 * HALF + 0.024, 0, 0]), np.array([0, 0.446, 0]), part_of(BANNER)))

    # The tailgate: the picture goes over seven boards.
    z = END - 0.022
    both(c, (HALF - 0.030, (0.88 + SIDES) / 2, z - 0.006), (0.030, (SIDES - 0.88) / 2, 0.030), PAINT_COLOR, PAINT, bevel=0.007)
    slab(c, (0, 0.930, z), (HALF - 0.004, 0.055, 0.022), PAINT_COLOR, PAINT, bevel=0.008)
    slab(c, (0, 0.930, END + 0.001), (0.86, 0.026, 0.0015), (1, 1, 1), 0.35, bevel=0.0005, picture=(2, 1, np.array([-0.86, 0.904, 0]), np.array([1.72, 0, 0]), np.array([0, 0.052, 0]), part_of(TAPE)))
    wide, low, high = 0.955, 0.995, 2.310
    corner, across, up = np.array([-wide, low, 0]), np.array([2 * wide, 0, 0]), np.array([0, high - low, 0])
    tall = (high - low) / 7
    for i in range(7):
        slab(c, (0, low + tall * (i + 0.5), z + 0.004), (wide, tall / 2 - 0.0012, 0.013), CREAM, 0.55, bevel=0.0035, picture=(2, 1, corner, across, up, part_of(TAIL)))
    # Room for the sticker of the garage.
    slab(c, (0, (high + SIDES) / 2 - 0.006, z + 0.002), (wide, 0.085, 0.013), TEAL, 0.5, kind=PAINTED_WOOD, bevel=0.005, seed=5)
    slab(c, (0, SIDES + 0.004, z - 0.004), (HALF, 0.022, 0.032), PAINT_COLOR, PAINT, bevel=0.008)
    # Hinges below, bolts at the sides, and chains.
    for x in (-0.62, 0.0, 0.62):
        slab(c, (x, 0.990, END - 0.002), (0.030, 0.050, 0.005), (0.20, 0.19, 0.18), 0.5, 0.6, bevel=0.002)
        c.add(cylinder((x, 0.978, END + 0.004), 0, 0.011, 0.040, 0.003), (x - 0.05, 0.96, END - 0.02), (x + 0.05, 1.0, END + 0.02), 0.006, 160, (0.20, 0.19, 0.18), 0.5, 0.6)
    for h in (1.42, 2.10):
        both(c, (0.945, h, END + 0.002), (0.050, 0.012, 0.007), GALVANISED, 0.4, 0.85, bevel=0.003)
        both(c, (0.905, h, END + 0.010), (0.009, 0.045, 0.007), GALVANISED, 0.4, 0.85, bevel=0.003)

    # Two tonnes of rice in sacks: only the upper layers are really there.
    slab(c, (0, 1.24, middle), (0.90, 0.25, long - 0.12), SACK, 0.9, kind=CLOTH)
    rng = np.random.default_rng(6)
    rows, columns = np.linspace(FRONT + 0.36, END - 0.36, 7), (-0.69, -0.23, 0.23, 0.69)
    for layer, h in enumerate((1.50, 1.67)):
        for i, z in enumerate(rows if layer == 0 else rows[1:]):
            for j, x in enumerate(columns):
                if layer and (i, j) in ((5, 3), (5, 2), (4, 3), (0, 0)):
                    continue
                tint = np.array(SACK) * (0.86 + 0.22 * rng.random())
                pillow(c, (x + rng.normal(0, 0.012), h + rng.normal(0, 0.008), z + rng.normal(0, 0.015) - layer * 0.05), (0.238, 0.105, 0.315), tuple(tint), rng.normal(0, 0.05), seed=i * 9 + j + 50 * layer)
    # The tarpaulin, rolled up and tied to the front wall.
    along = np.linspace(-0.90, 0.90, 37)
    around = np.linspace(0, 2 * np.pi, 13)[:-1]
    tied = 1 - 0.20 * np.exp(-((((along + 0.9) % 0.45) - 0.225) / 0.035) ** 2)
    r = 0.098 * tied * (1 + 0.05 * np.sin(along * 23))
    roll = np.stack([np.stack([along, 2.10 + r * np.sin(a) * (1 + 0.10 * np.sin(3 * a + 5 * along)), FRONT + 0.165 + r * np.cos(a) * (1 + 0.08 * np.cos(4 * a + 7 * along))], 1) for a in around])
    grid(c, roll, (0.020, 0.095, 0.28), 0.62, kind=CLOTH, closed=True)
    for x in (-0.675, -0.225, 0.225, 0.675):
        ring = lambda p, x=x: np.maximum(np.abs(np.hypot(p[:, 1] - 2.10, p[:, 2] - FRONT - 0.165) - 0.088) - 0.008, np.abs(p[:, 0] - x) - 0.008)
        c.add(ring, (x - 0.02, 1.98, FRONT + 0.04), (x + 0.02, 2.22, FRONT + 0.30), 0.007, 260, (0.45, 0.36, 0.20), 0.9)

    # Bar with the lamps, bumper, and rubber behind the wheels with a word on it.
    slab(c, (0, 0.765, END - 0.097), (0.97, 0.035, 0.022), FRAME, 0.6)
    slab(c, (0, 0.765, END - 0.040), (0.225, 0.078, 0.036), FRAME, 0.6)
    lamp_boxes(c, *LAMPS)
    both(c, (0.40, 0.56, END - 0.075), (0.025, 0.17, 0.020), FRAME, 0.6)
    slab(c, (0, 0.455, END - 0.050), (0.93, 0.045, 0.030), PAINT_COLOR, PAINT, bevel=0.010)
    slab(c, (0, 0.455, END - 0.0185), (0.90, 0.026, 0.0015), (1, 1, 1), 0.35, bevel=0.0005, picture=(2, 1, np.array([-0.90, 0.429, 0]), np.array([1.80, 0, 0]), np.array([0, 0.052, 0]), part_of(TAPE)))
    behind = d.base + 0.52
    slab(c, (0, 0.80, behind), (0.95, 0.016, 0.016), FRAME, 0.6)
    for s in (-1, 1):
        slab(c, (s * 0.735, 0.475, behind), (0.235, 0.315, 0.005), RUBBER_FLAP, 0.85, turn=-0.03, picture=(2, 1, np.array([s * 0.735 - 0.235, 0.160, 0]), np.array([0.47, 0, 0]), np.array([0, 0.63, 0]), part_of(FLAPS, 0.0 if s < 0 else 0.5, 0.5 if s < 0 else 1.0)))
    shade(c)


# Replaced by the colour of the garage.
PAINT_COLOR = (0.52, 0.055, 0.045)
SACK = (0.60, 0.57, 0.48)


def cabin(d, k):
    """Raised floor over the wheels, hump of the engine, and the middle seat."""
    c = k.part
    under = box((0, 0.88, -0.10), (0.90, 0.045, 0.72), 0.02)
    c.add(lambda p: np.maximum(under(p), d.body(p) + 0.035), (-0.95, 0.82, -0.60), (0.95, 0.95, 0.64), 0.03, 500, BLACK, 0.95)
    # A small fan on the dashboard, against the heat.
    fan = union(cylinder((-0.52, 1.52, -0.74), 2, 0.070, 0.012, 0.005), capsule((-0.52, 1.36, -0.76), (-0.52, 1.47, -0.75), 0.010), cylinder((-0.52, 1.52, -0.765), 2, 0.024, 0.030, 0.01), r=0.008)
    c.add(fan, (-0.61, 1.33, -0.82), (-0.43, 1.61, -0.70), 0.006, 900, SOFT, 0.5)


def loose_lamps(d):
    """Behind on the bed, and amber lenses around the corners of the cab."""

    def corner(p):
        x, h, z = np.abs(p[:, 0]), p[:, 1], p[:, 2]
        patch = np.max([0.845 - x, z + 0.935, np.abs(h - 0.872) - 0.102], 0)
        return smooth_max(np.abs(d.body(p) - 0.002) - 0.008, patch, 0.006)

    return {**rear_lamps(*LAMPS), "LampTurn": (corner, (-1.0, 0.75, -1.15), (1.0, 1.00, -0.90), 0.0075, 1600)}


def art(folder):
    truckart.save(folder, SHEET, [
        (TAIL, truckart.tailgate), (BANNER, truckart.banner), (STRIP, truckart.ornament), (TAPE, truckart.tape),
        *truckart.flaps(FLAPS, "PELAN", "SAJA"),
    ])


def design():
    return Design(
        name="goriki_6",
        lower=[
            (-1.02, 0.420, 0.05), (-1.105, 0.52), (-1.120, 0.80), (-1.108, 1.08), (-1.060, 1.315, 0.05), (-0.60, 1.335),
            (0.560, 1.335, 0.04), (0.625, 1.30, 0.04), (0.632, 1.05), (0.615, 0.80, 0.05),
            # Over the wheel, just outside the arch.
            (0.260, 0.797), (0.130, 0.857), (0.0, 0.875), (-0.150, 0.851), (-0.300, 0.768), (-0.415, 0.640), (-0.480, 0.475), (-0.580, 0.420, 0.05),
        ],
        upper=[
            (-0.98, 1.06, 0.03), (-1.035, 1.330), (-0.960, 1.720), (-0.865, 2.095, 0.09), (-0.52, 2.215), (0.0, 2.255), (0.460, 2.240, 0.08), (0.590, 2.090),
            (0.618, 1.700), (0.625, 1.250), (0.54, 1.02, 0.03),
        ],
        half=0.945, widest=1.00, tuck_low=0.020, tuck_high=0.012, belt=1.330,
        glass_half=0.925, lean=0.045, lean_more=0.075,
        bow_front=0.150, bow_rear=0.030, bow_power=4.0, bow_screen=0.145, bow_back=0.020, taper_front=0.050, taper_rear=0.006,
        crown_bonnet=0.0, crown_roof=0.030, round_side=0.050, round_ends=0.06, round_roof=0.095,
        creases=[Crease([(-0.90, 1.175), (0.0, 1.185), (0.62, 1.185)], 0.010, 0.10)],
        arch=0.480, flare=0.012, cladding=0.045,
        side_glass=[([(-0.755, 1.365), (-0.590, 1.930), (-0.545, 1.985), (0.315, 2.005), (0.345, 1.975), (0.345, 1.365)], 0.035)],
        side_trim=[
            ([(-0.845, 1.340), (-0.640, 2.000), (-0.560, 2.035), (0.350, 2.050), (0.390, 2.000), (0.390, 1.335)], 0.030),
            ([(-1.3, 0.30), (-1.3, 0.600), (-0.45, 0.600), (-0.45, 0.30)], 0.0),
        ],
        side_lamps=[([(-1.35, 0.760), (-1.35, 0.960), (-0.945, 0.985), (-0.945, 0.785)], 0.015)],
        side_seams=[
            [(-0.875, 1.34), (-0.815, 1.10), (-0.800, 0.90), (-0.725, 0.640)],
            [(0.430, 0.78), (0.430, 2.030)], [(0.430, 2.055), (-0.540, 2.055), (-0.665, 2.00), (-0.875, 1.34)],
            [(-0.725, 0.640), (-0.50, 0.640)],
            [(-1.3, 0.645), (-0.725, 0.640)],
        ],
        screen=([(0, 1.385), (0.835, 1.385), (0.750, 2.030), (0, 2.055)], 0.045),
        screen_trim=([(0, 1.300), (1.2, 1.300), (1.2, 1.360), (0.880, 1.365), (0.785, 2.070), (0, 2.095)], 0.020),
        back_glass=([(0, 1.560), (0.560, 1.560), (0.560, 1.960), (0, 1.960)], 0.050),
        back_trim=([(0, 1.530), (0.590, 1.530), (0.590, 1.990), (0, 1.990)], 0.05),
        front_lamps=[([(0.555, 0.775), (0.535, 0.945), (1.2, 0.985), (1.2, 0.755), (0.62, 0.755)], 0.018)],
        front_trim=[
            ([(0, 0.745), (0, 0.965), (0.500, 0.955), (0.520, 0.775), (0.500, 0.745)], 0.015),
            ([(0, 0.30), (0, 0.640), (1.2, 0.640), (1.2, 0.30)], 0.0),
        ],
        front_seams=[[(0, 1.030), (0.70, 1.030), (1.0, 1.010)], [(0, 0.690), (1.0, 0.690)], [(0, 1.240), (0.92, 1.240)]],
        rear_seams=[[(0, 1.10), (0.9, 1.10)]],
        main=[(0.665, 0.862), (0.790, 0.870)], main_radius=0.050, main_depth=0.060,
        day=[], turn=[], fog=[(0.700, 0.545)],
        handles=[0.255], handle_height=1.235,
        grille={"low": 0.760, "high": 0.945, "half": 0.480, "bars": 0.052, "thick": 0.011, "style": "bars", "frame": 0.008, "round": 0.02},
        badge=(0, 0.852, 0.085),
        mirror=(1.105, 1.700, -0.800), mirror_half=(0.088, 0.175, 0.062), mirror_arm=False,
        plates=(0.520, 0.765), plates_out=(0.012, 0.0),
        seat=(0.420, 1.020, 0.030), rows=[], dash=1.345, dash_wide=1.05,
        cabin=dict(style="work", trim=(0.050, 0.050, 0.053), dark=(0.070, 0.072, 0.076), low=(0.150, 0.150, 0.150), sides=(0.050, 0.055, 0.072), middle=(0.075, 0.085, 0.115), cover="vinyl", inlay="weave", quilt="along", manual=True, wheel=0.200),
        rim={"truck": 6, "inch": 0.560}, twin=True,
        wipers=(0.66, 0.02), wiper_length=0.56,
        wing=(END - 0.15, SIDES + 0.03), roof_load=(-0.15, 0.4), body_triangles=20000,
        cargo=cargo, behind=Behind(END, HEAD, HALF, DECK, 2.320), art=art, gate=TAIL,
        loose_lamps=loose_lamps,
        more_outside=outside, more_cabin=cabin,
    )
