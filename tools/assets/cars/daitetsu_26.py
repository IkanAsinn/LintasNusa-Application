"""Daitetsu 26: a big truck with a tandem of driven axles and a load under a
tarpaulin that hangs over steel hoops."""

import numpy as np

import truckart
from carkit import BLACK, CHROME, GREY, SOFT, Behind, Crease, Design, mirrored
from sdf import box, capsule, cylinder, smooth_max, union
from truckkit import *

# Bed: front, end, half width outside, floor, top of the steel sides and the load.
FRONT, END, HALF, DECK, SIDES, TOP = 0.930, 7.330, 1.225, 1.345, 1.960, 3.600
RAIL, TANDEM, HOOPS = 0.425, 1.30, 7
SHEET = 2048
PICTURE, BANNER, STRIP, FLAPS, TAPE = (0, 0, 2048, 520), (0, 540, 2048, 840), (0, 860, 2048, 1060), (0, 1080, 660, 1540), (1040, 1080, 2048, 1140)
LAMPS = (END - 0.045, 1.030, (0.52, 0.70, 0.88), (0.078, 0.056))
RUBBER_FLAP = (0.022, 0.022, 0.024)
# Replaced by the colour of the garage.
PAINT_COLOR = (0.52, 0.055, 0.045)
STEEL, CANVAS, ROPE = (0.055, 0.070, 0.085), (0.255, 0.130, 0.050), (0.50, 0.42, 0.26)


def chassis(d, o):
    frame(o, RAIL, 0.800, 1.070, -0.95, END - 0.08, (-0.70, 0.80, 1.90, 2.90, 3.90, 4.40, d.base, 6.50, 7.05))
    leaves(o, 0.50, 0.0, 0.525, 1.50, 0.82, count=8, wide=0.045)
    # One pack of springs for both axles, on a pivot between them.
    leaves(o, 0.52, d.base, 0.545, TANDEM + 0.12, 0.84, count=10, wide=0.050)
    both(o, (0.50, 0.60, d.base), (0.055, 0.20, 0.10), FRAME, 0.6, bevel=0.03)
    rear_axle(o, d.base - TANDEM / 2, 0.525, 0.70, 1.35, shaft_from=0.80, shaft_h=0.86)
    rear_axle(o, d.base + TANDEM / 2, 0.525, 0.70, 1.35)
    link = capsule((0, 0.62, d.base - 0.40), (0, 0.58, d.base + 0.35), 0.052)
    o.add(link, (-0.1, 0.5, d.base - 0.5), (0.1, 0.7, d.base + 0.45), 0.017, 200, (0.09, 0.085, 0.08), 0.6, 0.5)
    engine = union(box((0, 0.92, -0.10), (0.36, 0.30, 0.58), 0.07), box((0, 0.84, 0.68), (0.22, 0.20, 0.34), 0.07), cylinder((0, 0.84, 0.40), 2, 0.29, 0.10), r=0.03)
    o.add(engine, (-0.42, 0.58, -0.72), (0.42, 1.26, 1.06), 0.030, 1300, (0.070, 0.068, 0.066), 0.7, 0.2)
    tank(o, (0.835, 0.780, 1.92), (0.290, 0.265, 0.56), 0.10)
    crate(o, (-0.86, 0.800, 1.36), (0.25, 0.19, 0.29))
    crate(o, (-0.84, 0.760, 3.70), (0.24, 0.21, 0.42), GALVANISED, 0.5)
    # Tanks of the air brakes.
    air = [cylinder((-0.82, h, 2.12), 2, 0.115, 0.34, 0.05) for h in (0.94, 0.68)]
    o.add(union(*air), (-0.95, 0.54, 1.76), (-0.69, 1.07, 2.48), 0.016, 1300, BLACK, 0.45)
    both_straps = [(-0.82, 0.81, z) for z in (1.94, 2.30)]
    for at in both_straps:
        slab(o, at, (0.010, 0.27, 0.018), GREY, 0.5, 0.5)
    spare(o, 2.95, 0.560, 0.515, 0.135, 0.270)
    pipe = union(cylinder((-0.66, 0.68, 3.00), 2, 0.125, 0.30, 0.04), capsule((-0.30, 0.72, 0.55), (-0.66, 0.68, 2.72), 0.042), r=0.02)
    o.add(pipe, (-0.80, 0.53, 0.45), (-0.24, 0.82, 3.35), 0.018, 1100, (0.20, 0.14, 0.10), 0.75, 0.4)
    # Guards that keep others from getting under it.
    for s, a, b in ((1, 2.62, 4.14), (-1, 2.62, 4.14)):
        for h in (0.56, 0.78, 1.00):
            slab(o, (s * 1.150, h, (a + b) / 2), (0.014, 0.036, (b - a) / 2), GREY, 0.5, 0.4)
        for z in (a + 0.08, (a + b) / 2, b - 0.08):
            slab(o, (s * 1.112, 0.91, z), (0.022, 0.40, 0.022), FRAME, 0.6)


def outside(d, o):
    chassis(d, o)
    z = float(d.front(0.0, 1.565))
    f, low, high = letters("DAITETSU", (0, 1.565, z - 0.004), 0.092, 0.012)
    o.add(f, low, high, 0.0048, 6200, CHROME, 0.22, 0.95)
    # Mirrors: a large one for the lane, a small one for the kerb.
    x, h, z = d.mirror
    arms = union(
        capsule((1.10, 2.500, -0.80), (x - 0.01, 2.48, z - 0.06), 0.014), capsule((x - 0.01, 2.48, z - 0.06), (x - 0.01, 1.70, z - 0.06), 0.014),
        capsule((x - 0.01, 1.70, z - 0.06), (1.14, 1.64, -0.92), 0.014), r=0.01)
    o.add(mirrored(arms), (-x - 0.03, 1.60, z - 0.11), (x + 0.03, 2.55, -0.70), 0.0105, 1400, BLACK, 0.5)
    # Bars to climb in by behind the doors, and a step in front of the wheels.
    grip = capsule((1.205, 1.34, 0.555), (1.170, 2.34, 0.545), 0.013)
    o.add(mirrored(grip), (-1.24, 1.3, 0.50), (1.24, 2.37, 0.60), 0.009, 700, BLACK, 0.5)
    step = box((1.115, 0.600, -0.870), (0.075, 0.018, 0.150), 0.01)
    o.add(mirrored(step), (-1.21, 0.57, -1.04), (1.21, 0.63, -0.70), 0.011, 500, GREY, 0.6, 0.4)
    duct = union(box((-0.92, 1.95, 0.822), (0.110, 0.72, 0.045), 0.04), box((-0.92, 2.72, 0.822), (0.150, 0.095, 0.052), 0.04), r=0.02)
    o.add(duct, (-1.10, 1.20, 0.76), (-0.74, 2.84, 0.89), 0.018, 900, BLACK, 0.7)

    def visor(p):
        # Leans forward from the edge of the roof and follows the curve of the glass.
        out = d.front(np.abs(p[:, 0]), 2.48) - 0.060 + 0.45 * (p[:, 1] - 2.48) - p[:, 2]
        return np.max([np.abs(out) - 0.011, np.abs(p[:, 1] - 2.560) - 0.070, np.abs(p[:, 0]) - 1.04], 0)

    o.add(visor, (-1.08, 2.46, -1.36), (1.08, 2.66, -0.7), 0.0105, 2600, (0.03, 0.03, 0.033), 0.25)
    legs = [box((x, 2.600, float(d.front(x, 2.600)) - 0.020), (0.014, 0.018, 0.034), 0.004) for x in (0.26, 0.82)]
    o.add(mirrored(union(*legs)), (-0.86, 2.57, -1.32), (0.86, 2.64, -0.7), 0.009, 400, BLACK, 0.5)
    # Horns on the roof.
    horns = [capsule((x, 2.770, -0.30), (x, 2.780, -0.58), 0.016, 0.050) for x in (0.34, 0.47)]
    feet = [box((x, 2.735, z), (0.012, 0.035, 0.012), 0.004) for x in (0.34, 0.47) for z in (-0.33, -0.50)]
    o.add(union(*horns, *feet, r=0.005), (0.26, 2.66, -0.68), (0.55, 2.86, -0.26), 0.009, 1300, CHROME, 0.18, 0.95)
    both(o, (1.00, 0.60, 0.700), (0.150, 0.29, 0.006), RUBBER_FLAP, 0.85)


def roof(x):
    """Height of the canvas over the hoops, and it rounds off at the eaves."""
    side, r = np.abs(x) / HALF, 0.17
    ridge = TOP - 0.085 * side**2
    corner = np.maximum(np.abs(x) - (HALF - r), 0) / r
    return ridge - r * (1 - np.sqrt(np.maximum(1 - corner**2, 0)))


def canvas(c):
    """The tarpaulin: tight over the hoops, loose between them, and tied down."""
    rng = np.random.default_rng(26)
    hoops = np.linspace(FRONT + 0.02, END - 0.02, HOOPS)
    pitch = hoops[1] - hoops[0]
    zs = np.linspace(FRONT, END - 0.01, 115)
    # Around: up one side, over the top, and down the other.
    hem, eave = 1.800, TOP - 0.255
    up = np.stack([np.full(13, HALF + 0.012), np.linspace(hem, eave, 13)], 1)
    turn = np.linspace(0, np.pi / 2, 6)[1:]
    bend = np.stack([HALF + 0.012 - 0.17 * (1 - np.cos(turn)), eave + 0.17 * np.sin(turn)], 1)
    top = np.linspace(bend[-1, 0], 0, 9)[1:]
    half = np.concatenate([up, bend, np.stack([top, roof(top)], 1)])
    half[len(up) + len(bend) :, 1] = np.maximum(half[len(up) + len(bend) :, 1], bend[-1, 1])
    profile = np.concatenate([half, half[-2::-1] * (-1, 1)])
    x, h = profile[None, :, 0], profile[None, :, 1]
    z = zs[:, None]
    loose = np.sin(np.pi * (z - hoops[0]) / pitch) ** 2
    flat = np.clip((h - eave) / 0.17, 0, 1)
    upright = 1 - flat
    bay = np.floor((z - hoops[0]) / pitch)
    own = np.sin(bay * 2.4 + 1.1 * np.sign(x))
    # Folds fan out from where it is tied, and the hem waves.
    low = np.clip((2.45 - h) / 0.65, 0, 1)
    ties = np.cos(2 * np.pi * (z - hoops[0]) / (pitch / 2))
    folds = 0.010 * np.sin(z * 17 + h * 5 + 2 * own) * loose + 0.012 * np.sin(z * 9.3 - h * 7 + own * 3) * loose
    inward = upright * (0.052 * loose * (0.8 + 0.2 * own) * np.sin(np.pi * np.clip((h - hem) / (eave - hem), 0.0, 0.92)) + folds - 0.010 * low * (1 - ties) * 0.5)
    sag = flat * (0.050 * loose * (0.8 + 0.2 * own) + 0.007 * np.sin(z * 13 + x * 9) * loose)
    p = np.stack([x - np.sign(x) * inward, h - sag + 0.016 * low * ties * (h < hem + 0.02), np.broadcast_to(z, (len(zs), profile.shape[0]))], -1)
    grid(c, p, CANVAS, 0.72, kind=CLOTH)
    # Front and rear hang down inside the edge of it, in long folds.
    across = np.linspace(-HALF - 0.004, HALF + 0.004, 45)
    for end, way, foot in ((FRONT + 0.012, -1, 1.90), (END - 0.030, 1, 1.985)):
        share = np.linspace(0, 1, 15)[None, :]
        tall = roof(across)[:, None] - 0.006
        fold = 0.011 * np.sin(across * 19 + 0.8)[:, None] * (1 - 0.7 * share) + 0.008 * np.sin(across[:, None] * 7 + share * 6)
        sheet = np.stack([np.broadcast_to(across[:, None], (45, 15)), foot + (tall - foot) * share, end + way * (fold + 0.006)], -1)
        grid(c, sheet, tuple(0.93 * np.array(CANVAS)), 0.72, kind=CLOTH, up=np.array([0.0, 0.0, way]))
    # Ropes over the top, and laces from the hem to the hooks.
    for at in hoops[:-1] + pitch / 2:
        i = int(np.argmin(np.abs(zs - at)))
        line = p[i] + np.stack([0.010 * np.sign(p[i][:, 0]) * (p[i][:, 1] < eave + 0.05), 0.009 * (p[i][:, 1] > eave), np.zeros(len(p[i]))], 1)
        ends = [np.array([[s * (HALF + 0.030), 1.300, at + 0.05 * s]]) for s in (1, -1)]
        rope(c, np.concatenate([ends[0], line, ends[1]]), 0.0085, ROPE)
    knots = np.arange(FRONT + 0.12, END - 0.10, pitch / 4)
    for s in (-1, 1):
        lace = [(s * (HALF + (0.034 if i % 2 else 0.046)), 1.835 if i % 2 else 1.420, z) for i, z in enumerate(knots)]
        rope(c, np.repeat(np.array(lace), 1, 0), 0.0055, ROPE, sides=5)
        for i, z in enumerate(knots):
            if i % 2 == 0:
                slab(c, (s * (HALF + 0.034), 1.425, z), (0.016, 0.008, 0.010), GALVANISED, 0.4, 0.85, bevel=0.003)
    # Lacing of the rear sheet.
    for s in (-1, 1):
        steps = np.linspace(2.05, 3.25, 11)
        rope(c, [(s * (1.150 + (0.050 if i % 2 else -0.030)), h, END + 0.006) for i, h in enumerate(steps)], 0.0055, ROPE, sides=5)


def cargo(d, c):
    middle, long = (FRONT + END) / 2, (END - FRONT) / 2
    # Subframe, cross members and the edge of the floor.
    both(c, (RAIL, 1.115, middle), (0.040, 0.045, long - 0.03), FRAME, 0.6)
    for z in np.linspace(FRONT + 0.08, END - 0.10, 13):
        slab(c, (0, 1.215, z), (HALF - 0.05, 0.055, 0.030), FRAME, 0.65)
    slab(c, (0, DECK - 0.040, middle), (HALF - 0.03, 0.035, long - 0.02), STEEL, 0.6)
    both(c, (HALF - 0.022, 1.290, middle), (0.030, 0.060, long), PAINT_COLOR, PAINT, bevel=0.010)
    for z in np.linspace(FRONT + 0.55, END - 0.55, 6):
        for s in (-1, 1):
            slab(c, (s * (HALF + 0.0095), 1.290, z), (0.0015, 0.026, 0.27), (1, 1, 1), 0.35, bevel=0.0005, picture=(0, s, np.array([0, 1.264, z + s * 0.27]), np.array([0, 0, -s * 0.54]), np.array([0, 0.052, 0]), part_of(TAPE)))
    # Drop sides of pressed steel, in four leaves with posts between them.
    posts = np.linspace(FRONT + 0.035, END - 0.035, 5)
    for a, b in zip(posts, posts[1:]):
        m, wide = (a + b) / 2, (b - a) / 2 - 0.034
        both(c, (HALF - 0.026, 1.600, m), (0.012, 0.248, wide), PAINT_COLOR, PAINT, bevel=0.004)
        for h in (1.405, 1.560, 1.715):
            both(c, (HALF - 0.010, h, m), (0.012, 0.030, wide - 0.03), PAINT_COLOR, PAINT, bevel=0.010)
        for z in (m - wide * 0.7, m, m + wide * 0.7):
            both(c, (HALF + 0.004, 1.355, z), (0.010, 0.030, 0.035), STEEL, 0.5, 0.5, bevel=0.004)
    for z in posts:
        both(c, (HALF - 0.036, 1.545, z), (0.026, 0.305, 0.030), PAINT_COLOR, PAINT, bevel=0.007)
    # Behind the cab: a wall of steel, and the banner over the roof.
    slab(c, (0, 1.66, FRONT + 0.035), (HALF - 0.05, 0.31, 0.014), PAINT_COLOR, PAINT)
    for x in np.linspace(-1.0, 1.0, 7):
        slab(c, (x, 1.66, FRONT + 0.016), (0.022, 0.31, 0.014), PAINT_COLOR, PAINT, bevel=0.006)
    for x in (-0.80, 0.80):
        slab(c, (x, 2.45, FRONT - 0.020), (0.018, 0.68, 0.014), STEEL, 0.5)
    slab(c, (0, 3.030, FRONT - 0.050), (1.080, 0.160, 0.012), STEEL, 0.5, bevel=0.003, picture=(2, -1, np.array([1.080, 2.870, 0]), np.array([-2.16, 0, 0]), np.array([0, 0.320, 0]), part_of(BANNER)))
    for h in (2.862, 3.198):
        slab(c, (0, h, FRONT - 0.046), (1.090, 0.012, 0.020), PAINT_COLOR, PAINT, bevel=0.005)
    canvas(c)

    # Tailgate with its picture, hinges below and latches at the sides.
    z = END - 0.012
    both(c, (HALF - 0.030, (1.24 + SIDES) / 2, z - 0.016), (0.030, (SIDES - 1.24) / 2, 0.030), PAINT_COLOR, PAINT, bevel=0.007)
    slab(c, (0, 1.290, z - 0.010), (HALF - 0.004, 0.060, 0.024), PAINT_COLOR, PAINT, bevel=0.008)
    slab(c, (0, 1.290, END + 0.003), (1.08, 0.026, 0.0015), (1, 1, 1), 0.35, bevel=0.0005, picture=(2, 1, np.array([-1.08, 1.264, 0]), np.array([2.16, 0, 0]), np.array([0, 0.052, 0]), part_of(TAPE)))
    slab(c, (0, 1.655, z), (1.160, 0.297, 0.013), PAINT_COLOR, PAINT, bevel=0.005)
    slab(c, (0, 1.655, z + 0.0145), (1.125, 0.272, 0.002), STEEL, 0.5, bevel=0.001, picture=(2, 1, np.array([-1.125, 1.383, 0]), np.array([2.25, 0, 0]), np.array([0, 0.544, 0]), part_of(PICTURE)))
    for x in (-0.80, 0.0, 0.80):
        slab(c, (x, 1.352, END + 0.004), (0.036, 0.040, 0.006), STEEL, 0.5, 0.6, bevel=0.003)
        c.add(cylinder((x, 1.348, END + 0.012), 0, 0.013, 0.050, 0.003), (x - 0.06, 1.325, END - 0.01), (x + 0.06, 1.37, END + 0.03), 0.007, 160, STEEL, 0.5, 0.6)
    for h in (1.50, 1.88):
        both(c, (1.170, h, END + 0.010), (0.050, 0.014, 0.008), GALVANISED, 0.4, 0.85, bevel=0.003)

    # Lamps, bumper, and rubber behind the wheels with a word on it.
    slab(c, (0, 1.030, END - 0.100), (1.15, 0.045, 0.024), FRAME, 0.6)
    slab(c, (0, 1.030, END - 0.040), (0.240, 0.085, 0.036), FRAME, 0.6)
    lamp_boxes(c, *LAMPS)
    both(c, (0.46, 0.82, END - 0.080), (0.030, 0.26, 0.024), FRAME, 0.6)
    slab(c, (0, 0.590, END - 0.050), (1.13, 0.055, 0.034), PAINT_COLOR, PAINT, bevel=0.010)
    slab(c, (0, 0.590, END - 0.0145), (1.08, 0.026, 0.0015), (1, 1, 1), 0.35, bevel=0.0005, picture=(2, 1, np.array([-1.08, 0.564, 0]), np.array([2.16, 0, 0]), np.array([0, 0.052, 0]), part_of(TAPE)))
    behind = d.base + TANDEM / 2 + 0.63
    slab(c, (0, 1.05, behind), (1.17, 0.018, 0.018), FRAME, 0.6)
    for s in (-1, 1):
        slab(c, (s * 0.850, 0.620, behind), (0.290, 0.420, 0.006), RUBBER_FLAP, 0.85, turn=-0.03, picture=(2, 1, np.array([s * 0.850 - 0.29, 0.200, 0]), np.array([0.58, 0, 0]), np.array([0, 0.84, 0]), part_of(FLAPS, 0.0 if s < 0 else 0.5, 0.5 if s < 0 else 1.0)))
        # Guards over the four wheels.
        half = np.linspace(0.0, 1.0, 21)
        length = TANDEM / 2 + 0.60
        zs = d.base + length * (2 * half - 1)
        hs = 1.135 - 0.21 * np.clip(np.abs(2 * half - 1) - 0.62, 0, 1) / 0.38
        guard = np.stack([np.stack([np.full(21, x), hs, zs], 1) for x in (s * 0.60, s * 1.165)])
        for side in (1.0, -1.0):
            grid(c, guard + (0, 0.004 * side, 0), RUBBER_FLAP, 0.8, up=np.array([0.0, side, 0.0]))
    shade(c)


def cabin(d, k):
    """Raised floor over the wheels, a bunk behind the seats, and its curtain."""
    c = k.part
    under = box((0, 1.265, -0.05), (1.15, 0.050, 0.86), 0.02)
    c.add(lambda p: np.maximum(under(p), d.body(p) + 0.035), (-1.2, 1.2, -0.70), (1.2, 1.34, 0.76), 0.035, 500, BLACK, 0.95)
    bunk = union(box((0, 1.56, 0.605), (1.02, 0.045, 0.110), 0.04), box((0, 1.43, 0.610), (1.02, 0.09, 0.10), 0.02))
    c.add(lambda p: np.maximum(bunk(p), d.body(p) + 0.045), (-1.10, 1.32, 0.46), (1.10, 1.64, 0.74), 0.024, 1200, (0.10, 0.115, 0.15), 0.9)
    fan = union(cylinder((-0.62, 1.935, -0.90), 2, 0.075, 0.012, 0.005), capsule((-0.62, 1.76, -0.92), (-0.62, 1.88, -0.91), 0.010), cylinder((-0.62, 1.935, -0.925), 2, 0.024, 0.030, 0.01), r=0.008)
    c.add(fan, (-0.72, 1.73, -0.98), (-0.52, 2.03, -0.86), 0.0065, 900, SOFT, 0.5)


def loose_lamps(d):
    """Behind on the bed, and amber lenses around the corners of the bumper."""

    def corner(p):
        x, h, z = np.abs(p[:, 0]), p[:, 1], p[:, 2]
        patch = np.max([1.095 - x, z + 1.010, np.abs(h - 0.780) - 0.100], 0)
        return smooth_max(np.abs(d.body(p) - 0.002) - 0.008, patch, 0.006)

    return {**rear_lamps(*LAMPS), "LampTurn": (corner, (-1.26, 0.66, -1.32), (1.26, 0.90, -0.98), 0.0085, 1600)}


def art(folder):
    truckart.save(folder, SHEET, [
        (PICTURE, truckart.harbour), (BANNER, lambda w, h: truckart.banner(w, h, "ALON ALON ASAL SAMPAI")), (STRIP, truckart.ornament), (TAPE, truckart.tape),
        *truckart.flaps(FLAPS, "SABAR", "DULU"),
    ])


def design():
    return Design(
        name="daitetsu_26",
        lower=[
            (-1.180, 0.520, 0.06), (-1.262, 0.640), (-1.280, 1.000), (-1.268, 1.400), (-1.225, 1.700, 0.05), (-0.70, 1.725),
            (0.670, 1.725, 0.04), (0.738, 1.690, 0.04), (0.745, 1.400), (0.725, 1.080, 0.05),
            # Over the wheel, just outside the arch.
            (0.345, 1.065), (0.200, 1.135), (0.0, 1.168), (-0.200, 1.135), (-0.400, 1.025), (-0.550, 0.850), (-0.635, 0.620), (-0.760, 0.520, 0.05),
        ],
        upper=[
            (-1.140, 1.400, 0.03), (-1.200, 1.715), (-1.135, 2.120), (-1.030, 2.530, 0.10), (-0.660, 2.665), (0.0, 2.712), (0.560, 2.698, 0.09), (0.705, 2.520),
            (0.733, 2.100), (0.738, 1.620), (0.640, 1.360, 0.03),
        ],
        half=1.205, widest=1.35, tuck_low=0.020, tuck_high=0.010, belt=1.720,
        glass_half=1.180, lean=0.038, lean_more=0.060,
        bow_front=0.165, bow_rear=0.025, bow_power=4.2, bow_screen=0.155, bow_back=0.020, taper_front=0.045, taper_rear=0.004,
        crown_bonnet=0.0, crown_roof=0.026, round_side=0.055, round_ends=0.06, round_roof=0.110,
        creases=[Crease([(-1.05, 1.500), (0.0, 1.510), (0.74, 1.510)], 0.012, 0.12)],
        arch=0.635, flare=0.016, cladding=0.055,
        side_glass=[
            ([(-0.905, 1.765), (-0.735, 2.360), (-0.690, 2.420), (0.390, 2.440), (0.425, 2.405), (0.425, 1.765)], 0.035),
        ],
        side_trim=[
            ([(-1.010, 1.735), (-0.795, 2.430), (-0.700, 2.475), (0.430, 2.490), (0.475, 2.440), (0.475, 1.730)], 0.030),
            ([(-1.5, 0.30), (-1.5, 0.660), (-0.60, 0.660), (-0.60, 0.30)], 0.0),
        ],
        side_lamps=[([(-1.55, 0.670), (-1.55, 0.880), (-1.100, 0.890), (-1.080, 0.690)], 0.015)],
        side_seams=[
            [(-1.035, 1.730), (-0.985, 1.400), (-0.960, 1.000), (-0.930, 0.920)],
            [(0.515, 1.10), (0.515, 2.450)], [(0.515, 2.495), (-0.690, 2.495), (-0.830, 2.430), (-1.035, 1.730)],
            [(-1.5, 0.920), (-0.62, 0.920)],
        ],
        screen=([(0, 1.780), (1.080, 1.780), (0.985, 2.440), (0, 2.470)], 0.050),
        screen_trim=([(0, 1.660), (1.6, 1.660), (1.6, 1.745), (1.130, 1.750), (1.025, 2.490), (0, 2.515)], 0.020),
        back_glass=([(0, 2.040), (0.560, 2.040), (0.560, 2.440), (0, 2.440)], 0.050),
        back_trim=([(0, 2.010), (0.590, 2.010), (0.590, 2.470), (0, 2.470)], 0.05),
        front_lamps=[([(0.720, 0.690), (0.705, 0.865), (1.6, 0.895), (1.6, 0.665), (0.76, 0.665)], 0.018)],
        front_trim=[
            ([(0, 0.985), (0, 1.440), (0.800, 1.420), (0.740, 1.040), (0.700, 0.985)], 0.020),
            ([(0, 0.590), (0, 0.835), (0.640, 0.835), (0.640, 0.590)], 0.02),
            ([(0, 0.30), (0, 0.545), (1.6, 0.545), (1.6, 0.30)], 0.0),
        ],
        front_seams=[[(0, 0.925), (1.25, 0.925)], [(0, 1.490), (1.05, 1.490), (1.15, 1.450)]],
        rear_seams=[[(0, 1.50), (1.15, 1.50)]],
        main=[(0.830, 0.770), (0.975, 0.777)], main_radius=0.058, main_depth=0.065,
        day=[], turn=[], fog=[(0.560, 0.715)],
        handles=[0.330], handle_height=1.610,
        grille={"low": 1.010, "high": 1.415, "half": 0.690, "bars": 0.082, "thick": 0.017, "style": "bars", "frame": 0.012, "round": 0.03, "spread": 0.06},
        badge=(0, 1.215, 0.150),
        mirror=(1.385, 2.190, -0.985), mirror_half=(0.105, 0.225, 0.070), mirror_arm=False,
        plates=(0.690, 1.030), plates_out=(0.014, 0.0),
        seat=(0.560, 1.420, -0.030), rows=[], dash=1.745, dash_wide=1.22,
        cabin=dict(style="work", trim=(0.050, 0.050, 0.053), dark=(0.060, 0.062, 0.066), low=(0.165, 0.160, 0.150), sides=(0.045, 0.045, 0.048), middle=(0.060, 0.080, 0.120), cover="vinyl", inlay="weave", quilt="across", manual=True, wheel=0.215),
        rim={"truck": 10, "inch": 0.530}, twin=True,
        wipers=(0.84, 0.02), wiper_length=0.70,
        wing=(END - 0.15, TOP), roof_load=(-0.05, 0.4), body_triangles=20000,
        cargo=cargo, behind=Behind(END, TOP, HALF, DECK, 2.450), art=art, gate=PICTURE, tandem=TANDEM,
        loose_lamps=loose_lamps, more_outside=outside, more_cabin=cabin,
    )
