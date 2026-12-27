"""Suzume 125: the moped half of the country rides. Step-through frame, leg
shields, one lying cylinder and a long seat."""

from bikekit import *


def design(b):
    b.head = b.along_fork(0.800, 0.030)
    b.swing, b.stand = (0, 0.330, 0.800), (-0.10, 0.24, 0.70)
    b.hip, b.lean, b.nod, b.helmet, b.lamp_turns = (0, 0.862, 0.800), 0.09, 0.02, "HelmetOpen", True
    dark = (0.055, 0.055, 0.06)
    wheel(b, 0, 5, 0.010, discs=(0.052, ), disc_r=0.110, fork=0.014, look=dark)
    wheel(b, 1, 5, 0.010, fork=0.014, look=dark, sprocket=0.088)
    part = b.part("WheelRear", (0, 0, 0))
    part.put(cylinder((0.012, 0, 0), 0, 0.072, 0.040, 0.010), (-0.04, -0.09, -0.09), (0.07, 0.09, 0.09), 0.007, 700, CAST)
    fork(b, 0.074, 0.780, slider=0.44, look=STEEL, upside_down=False, r=0.022, caliper=(1, ), disc_r=0.110, clamps=(-0.18, ))
    swingarm(b, b.swing, 0.100, thick=0.017, look=SATIN)
    frame = b.part("Frame")

    # --- Leg shields: a slim nose, and wings that bend back around the knees.
    def shield_half(z, h):
        return curve([0.02, 0.10, 0.20, 0.32, 0.46], [0.052, 0.098, 0.160, 0.200, 0.205])(z) - 0.20 * np.clip(0.56 - h, 0, 1) - 0.10 * np.clip(h - 0.80, 0, 1)

    shield = panel([(0.115, 0.880, 0.03), (0.055, 0.780), (0.085, 0.640), (0.190, 0.480), (0.310, 0.345, 0.03), (0.420, 0.300, 0.03), (0.455, 0.420), (0.415, 0.600), (0.345, 0.760), (0.270, 0.885, 0.03)], shield_half, 0.04)
    hollow = panel([(0.150, 0.960, 0.03), (0.090, 0.700, 0.05), (0.260, 0.480, 0.05), (0.360, 0.250, 0.03), (0.560, 0.250, 0.03), (0.560, 0.960, 0.03)], lambda z, h: np.maximum(shield_half(z, h) - 0.012, 0.004), 0.02)
    wheel_room = lambda p: np.maximum(np.hypot(p[:, 1] - b.r[0] - 0.03, p[:, 2]) - b.r[0] - 0.055, np.abs(p[:, 0]) - 0.085)
    slot = panel([(0.250, 0.640, 0.015), (0.395, 0.560, 0.015), (0.400, 0.520, 0.015), (0.270, 0.585, 0.015)], 0.5, 0.006)
    frame.put(minus(shield, hollow, wheel_room, slot, r=0.006), (-0.24, 0.26, 0.0), (0.24, 0.93, 0.50), 0.007, 9000, PAINT)
    # The inner cover, grey, with the keyhole, and the tunnel over the frame.
    cover = panel([(0.225, 0.870, 0.02), (0.300, 0.870, 0.02), (0.390, 0.640), (0.560, 0.480), (0.720, 0.520, 0.03), (0.720, 0.420, 0.03), (0.480, 0.370, 0.04), (0.330, 0.480), (0.200, 0.700, 0.03)], lambda z, h: curve([0.2, 0.35, 0.5, 0.75], [0.105, 0.105, 0.075, 0.085])(z), 0.03)
    frame.put(cover, (-0.14, 0.33, 0.16), (0.14, 0.92, 0.76), 0.008, 3000, PLASTIC)

    # --- Body under the seat, up to the tail.
    body_half = lambda z, h: curve([0.56, 0.72, 0.95, 1.20, 1.45, 1.58], [0.080, 0.125, 0.145, 0.128, 0.085, 0.045])(z) - 0.10 * np.clip(0.62 - h, 0, 1)
    body = panel([(0.560, 0.680, 0.03), (0.640, 0.720, 0.03), (0.950, 0.715), (1.250, 0.745), (1.480, 0.800), (1.585, 0.840, 0.015), (1.590, 0.790, 0.02), (1.450, 0.690), (1.200, 0.590), (0.900, 0.500), (0.700, 0.460, 0.04), (0.600, 0.540)], body_half, 0.035)
    line = panel([(0.700, 0.580, 0.01), (1.050, 0.640), (1.400, 0.735, 0.01), (1.400, 0.725, 0.01), (1.050, 0.628), (0.705, 0.565, 0.01)], 0.5, 0.004)
    frame.put(minus(body, lambda p: np.maximum(line(p), 0.03 - np.abs(p[:, 0])), r=0.004), (-0.18, 0.42, 0.52), (0.18, 0.88, 1.63), 0.0085, 6500, PAINT)
    under = panel([(0.60, 0.560, 0.03), (0.75, 0.600, 0.03), (1.25, 0.670, 0.03), (1.30, 0.600, 0.03), (0.95, 0.430, 0.04), (0.72, 0.380, 0.04)], 0.082, 0.03)
    frame.put(under, (-0.11, 0.34, 0.56), (0.11, 0.71, 1.34), 0.010, 1500, PLASTIC)
    seat = panel([(0.555, 0.745, 0.03), (0.700, 0.768), (0.900, 0.772), (1.050, 0.800), (1.250, 0.832), (1.360, 0.832, 0.03), (1.380, 0.770, 0.03), (1.000, 0.705, 0.03), (0.620, 0.690, 0.03)], lambda z, h: curve([0.55, 0.70, 0.95, 1.20, 1.38], [0.075, 0.112, 0.138, 0.128, 0.095])(z), 0.030)
    frame.put(seat, (-0.17, 0.66, 0.51), (0.17, 0.88, 1.42), 0.009, 3200, SEAT)
    rack = [tube(smooth_path([(0.085, 0.770, 1.300), (0.110, 0.838, 1.420), (0.085, 0.862, 1.560), (0.0, 0.862, 1.600)], 5), 0.010)]
    frame.both(union(*rack), (-0.02, 0.73, 1.26), (0.14, 0.89, 1.64), 0.007, 900, SATIN)
    # Tail lamp, plate and mudguard.
    lens = lambda p: np.maximum(body(p) - 0.001, np.maximum(1.525 - p[:, 2], np.abs(p[:, 1] - 0.808) - 0.030))
    lamp(b, "LampTail", lens, (-0.10, 0.76, 1.50), (0.10, 0.86, 1.62), 0.0055, 900)
    lamp(b, "LampBrake", box((0, 0.806, 1.592), (0.030, 0.012, 0.008), 0.005), (-0.05, 0.78, 1.57), (0.05, 0.83, 1.62), 0.004, 300)
    mud = panel([(1.300, 0.640, 0.02), (1.520, 0.735, 0.02), (1.620, 0.610, 0.02), (1.650, 0.480, 0.01), (1.636, 0.480, 0.01), (1.590, 0.600, 0.02), (1.500, 0.690, 0.02), (1.300, 0.610, 0.02)], 0.062, 0.006)
    frame.put(mud, (-0.09, 0.45, 1.26), (0.09, 0.77, 1.68), 0.007, 1200, PLASTIC)
    plate(b, 0.610, 1.665, 0.25)
    turn_signals(b, 0.140, 0.745, 1.540, True, stalk=0.08)
    # Front turn signals sit in the shield.
    skin = lambda p: np.maximum(np.maximum(shield(p) - 0.0015, -shield(p) - 0.012), np.maximum(np.abs(p[:, 1] - 0.715 - 0.35 * (np.abs(p[:, 0]) - 0.12)) - 0.020, np.abs(np.abs(p[:, 0]) - 0.120) - 0.042))
    lamp(b, "LampTurn", lambda p: np.maximum(skin(p), p[:, 2] - 0.27), (-0.19, 0.67, 0.05), (0.19, 0.77, 0.28), 0.005, 1000)

    # --- Engine: one cylinder lying forward.
    case = union(box((0, 0.300, 0.640), (0.090, 0.085, 0.130), 0.05), cylinder((0.100, 0.300, 0.655), 0, 0.085, 0.030, 0.015), cylinder((-0.100, 0.300, 0.600), 0, 0.070, 0.028, 0.015), r=0.02)
    frame.put(case, (-0.15, 0.20, 0.49), (0.15, 0.41, 0.79), 0.008, 2800, CAST)
    cylinder_ = box((0, 0.322, 0.440), (0.060, 0.058, 0.080), 0.02)
    frame.put(lambda p: cylinder_(p) + 0.006 * np.sign(np.cos(p[:, 2] * 2 * np.pi / 0.016)) * 0.6, (-0.08, 0.25, 0.35), (0.08, 0.40, 0.53), 0.0045, 3200, IRON)
    frame.put(box((0, 0.325, 0.352), (0.052, 0.050, 0.030), 0.015), (-0.07, 0.26, 0.31), (0.07, 0.39, 0.40), 0.007, 500, CAST)
    frame.put(box((0, 0.395, 0.470), (0.030, 0.030, 0.045), 0.012), (-0.05, 0.35, 0.41), (0.05, 0.44, 0.53), 0.007, 400, IRON)
    down = tube(smooth_path([(0.015, 0.275, 0.350), (0.060, 0.195, 0.390), (0.115, 0.175, 0.560), (0.135, 0.215, 0.850)], 5), 0.0125)
    frame.put(down, (-0.02, 0.14, 0.32), (0.17, 0.30, 0.88), 0.006, 1100, STEEL)
    a, c = np.array([0.140, 0.222, 0.860]), np.array([0.158, 0.330, 1.360])
    frame.put(capsule(a, c, 0.036, 0.043), *bounds([a, c], 0.06), 0.008, 1300, SATIN)
    way = (c - a) / np.linalg.norm(c - a)
    guard = lambda p: np.maximum(np.maximum(capsule(a, c, 0.043, 0.050)(p), 0.148 - p[:, 0]), np.abs((p - (a + c) / 2) @ way) - 0.17)
    frame.put(guard, *bounds([a, c], 0.07), 0.006, 900, STEEL)
    frame.put(capsule(c, c + way * 0.065, 0.011), *bounds([c, c + way * 0.065], 0.03), 0.005, 250, SATIN)
    # Twin shocks beside the wheel.
    top, foot = np.array([0.118, 0.620, 1.130]), np.array([0.118, b.r[1] + 0.035, b.base - 0.035])
    way = (foot - top) / np.linalg.norm(foot - top)
    long = np.linalg.norm(foot - top)
    def coil(p):
        q = p - top
        t = q @ way
        side = q - t[:, None] * way
        rho = np.linalg.norm(side, axis=1)
        turn = np.arctan2(side[:, 0], side[:, 1]) / (2 * np.pi)
        wire = np.hypot(rho - 0.022, ((t + turn * 0.020) % 0.020) - 0.010) - 0.0042
        return np.minimum(np.maximum(wire, np.maximum(0.05 - t, t - long + 0.07)), np.maximum(rho - 0.012, np.maximum(-t, t - long)))
    frame.both(coil, *bounds([top, foot], 0.04), 0.0045, 2600, ((0.50, 0.50, 0.51), 0.3, 0.9))

    # --- Handlebar cowl with the lamp; it turns with the bars.
    steer = b.part("Steer", b.head)
    z = b.along_fork(0.90)[2]
    cowl_half = lambda z_, h: curve([z - 0.12, z - 0.06, z + 0.03, z + 0.10], [0.075, 0.125, 0.150, 0.105])(z_) - 0.9 * np.clip(h - 0.985, 0, 1)
    cowl = panel([(z - 0.125, 0.900, 0.02), (z - 0.115, 0.985), (z - 0.045, 1.035, 0.02), (z + 0.055, 1.035, 0.02), (z + 0.100, 0.985, 0.02), (z + 0.060, 0.905, 0.03), (z - 0.02, 0.862, 0.03)], cowl_half, 0.035)
    front = lambda p: np.maximum(np.hypot(p[:, 0] / 1.35, p[:, 1] - 0.938) - 0.052, p[:, 2] - z + 0.045)
    steer.put(minus(cowl, front, r=0.004), (-0.19, 0.83, z - 0.16), (0.19, 1.07, z + 0.14), 0.0065, 5000, PAINT)
    steer.put(lambda p: np.maximum(np.maximum(cowl(p) + 0.030, -cowl(p) - 0.040), front(p) - 0.006), (-0.10, 0.86, z - 0.14), (0.10, 1.01, z), 0.007, 700, ((0.40, 0.40, 0.41), 0.18, 0.9))
    b.part("Glass", b.head).put(lambda p: np.maximum(np.maximum(cowl(p) + 0.0005, -cowl(p) - 0.0075), front(p) - 0.001), (-0.10, 0.86, z - 0.14), (0.10, 1.01, z), 0.006, 900, ((1, 1, 1), 0.05, 0.0))
    lamp(b, "LampMain", lambda p: np.linalg.norm((p - (0, 0.940, z - 0.086)) / (1.35, 1, 0.5), axis=1) * 0.6 - 0.024 * 0.6, (-0.06, 0.90, z - 0.12), (0.06, 0.98, z - 0.05), 0.005, 700, steer=True)
    lamp(b, "LampDay", box((0, 0.900, z - 0.098), (0.036, 0.003, 0.004), 0.002), (-0.05, 0.885, z - 0.12), (0.05, 0.915, z - 0.08), 0.004, 200, steer=True)
    b.beam = (0, 0.94, z - 0.14)
    dials(b, 1.040, z + 0.030, half=0.080, tall=0.0274, lean=1.0)
    bars(b, (0.285, 0.985, z + 0.095), [(0.0, 0.955, z + 0.02), (0.130, 0.975, z + 0.045)], sweep=0.30)
    mirrors(b, (0.190, 0.995, z + 0.060), (0.300, 1.110, z + 0.055))
    # Mudguard, painted, on the lower legs.
    r = b.r[0] + 0.022
    def arch(p):
        rho, a_ = np.hypot(p[:, 1] - b.r[0], p[:, 2]), np.arctan2(p[:, 1] - b.r[0], -p[:, 2])
        x = np.abs(p[:, 0])
        d = np.abs(rho - r + 5.0 * x * x) - 0.0045
        return smooth_max(smooth_max(d, x - 0.052, 0.004), np.maximum(0.50 + 4 * x * x - a_, a_ - 3.05 + 1.0 * x) * r, 0.012)
    b.part("ForkLower", b.hubs[0]).put(arch, (-0.07, 0.25, -0.32), (0.07, 0.60, 0.33), 0.0055, 4000, PAINT)
    pegs(b, 0.165, 0.265, 0.610)
    side_stand(b, -b.stand[0], b.stand[1], b.stand[2])
