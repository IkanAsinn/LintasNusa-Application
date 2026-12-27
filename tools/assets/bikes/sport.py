"""The body the two sport motorcycles have in common."""

from bikekit import *

LACQUER = ((0.012, 0.012, 0.014), 0.22, 0.1)


def sport(b, scale, lamps, spar, wide, tail_up, seat_h, slim, winglets, intake, exhaust, cut=None):
    """`cut` replaces the soft lines by others: see raiko_250rr.py."""
    k = scale
    cut = cut or {}
    frame = b.part("Frame")
    lift = seat_h - 0.785
    # --- Fairing: a nose that closes over the lamps, and flanks down to the belly.
    across = curve([-0.16, -0.08, 0.02, 0.14, 0.28, 0.45, 0.62, 0.90], [0.050, 0.118, 0.178, 0.222, 0.238, 0.226, 0.205, 0.185])

    def half(z, h):
        if "half" in cut:
            return cut["half"](z, h)
        w = across(z / k) * wide
        # Widest at the lamps, slimmer above and towards the belly.
        w = w - 0.55 * np.clip(h - 0.86, 0, 1) ** 1.25
        return np.maximum(w - 0.20 * np.clip(0.62 - h, 0, 1) ** 1.3 - 0.05 * np.exp(-(((h - 0.60) / 0.05) ** 2)) * smoothstep(0.1, 0.3, z), 0.02)

    side = [
        (-0.150, 0.765, 0.02), (-0.120, 0.835), (-0.035, 0.905), (0.080, 0.965, 0.03), (0.225, 0.985, 0.03), (0.330, 0.930), (0.430, 0.875, 0.03), (0.500, 0.800),
        (0.640, 0.715, 0.04), (0.610, 0.590, 0.05), (0.700, 0.500), (0.880, 0.400, 0.03), (0.905, 0.240, 0.03), (0.800, 0.165, 0.05),
        (0.520, 0.150, 0.05), (0.405, 0.230), (0.345, 0.420), (0.270, 0.560), (0.120, 0.655), (-0.030, 0.690, 0.04),
    ]
    side = cut.get("side", side)
    side = [(z * k, h + lift * 0.35 if h > 0.6 else h, *r) for z, h, *r in side]
    whole = panel(side, half, cut.get("edge", 0.045))
    # Hollow: the fork turns inside, the engine shows through the openings.
    inner = lambda p: np.maximum(whole(p) + 0.014, 0)
    hollow = panel([(-0.09 * k, 0.60, 0.03), (0.02, 0.86, 0.05), (0.20, 1.05, 0.03), (0.60, 1.05, 0.03), (0.60, 0.60, 0.05), (0.95, 0.40, 0.03), (0.95, 0.10, 0.03), (0.40, 0.10, 0.03), (0.20, 0.40, 0.05)], lambda z, h: np.maximum(half(z, h) - 0.016, 0.004), 0.03)
    vent = union(*[panel(v, 0.5, 0.004) for v in cut["vents"]]) if "vents" in cut else panel([(0.395, 0.650, 0.03), (0.560, 0.640, 0.02), (0.500, 0.500, 0.03), (0.430, 0.420, 0.02)], 0.5, 0.01)
    slot = panel(cut["slot"], 0.5, 0.004) if "slot" in cut else panel([(0.215, 0.800, 0.012), (0.380, 0.760, 0.012), (0.365, 0.735, 0.012), (0.225, 0.765, 0.012)], 0.5, 0.01)
    (x0, h0), (x1, h1) = lamps
    slant = (h1 - h0) / (x1 - x0)
    tall = 0.026 * slim + 0.004

    def lamp_area(p, grow=0.0):
        x, h = np.abs(p[:, 0]), p[:, 1] - lift * 0.35
        middle = h0 + slant * (x - x0)
        d = np.abs(h - middle) - tall * (1.0 - 0.35 * np.clip((x - x0) / (x1 - x0), 0, 1))
        return np.maximum(np.maximum(d, np.maximum(x0 - 0.030 - x, x - x1 - 0.045)), p[:, 2] - 0.16) - grow

    def mouth(p):
        q = np.stack([p[:, 0] / 1.5, p[:, 1] - 0.752 - lift * 0.35], 1)
        return np.maximum(np.hypot(*q.T) - intake, p[:, 2] - 0.05)

    shell = minus(whole, hollow, vent, slot, lambda p: lamp_area(p, 0.0), mouth, r=0.005)
    low, high = (-0.27, 0.12, -0.25), (0.27, 1.06, 0.97)
    if "dark" in cut:
        # Two colours, cut along a line in the side view.
        dark = lambda p: cut["dark"](p[:, 2], p[:, 1])
        frame.put(lambda p: np.maximum(shell(p), dark(p)), low, high, 0.0050, 34000, PAINT)
        frame.put(lambda p: np.maximum(shell(p), -dark(p)), low, high, 0.0064, 11000, LACQUER)
    else:
        frame.put(shell, low, high, 0.0072, 19000, PAINT)
    # Dark bed of the lamps, seen through a clear cover.
    bed = lambda p: np.maximum(np.maximum(whole(p) + 0.030, -whole(p) - 0.040), lamp_area(p, 0.012))
    frame.put(bed, (-0.27, 0.70, -0.24), (0.27, 0.95, 0.20), 0.007, 1500, ((0.030, 0.030, 0.034), 0.25, 0.3))
    cover = lambda p: np.maximum(np.maximum(whole(p) + 0.0005, -whole(p) - 0.0075), lamp_area(p, 0.001))
    glass = b.part("Glass")
    glass.put(cover, (-0.27, 0.70, -0.24), (0.27, 0.95, 0.20), 0.006, 1600, ((1, 1, 1), 0.05, 0.0))
    frame.put(lambda p: np.maximum(np.maximum(whole(p) + 0.050, -whole(p) - 0.062), mouth(p) - 0.01), (-0.13, 0.66, -0.24), (0.13, 0.86, 0.05), 0.008, 700, SATIN)
    depth = lambda x, h, back: along_z(whole, x, h + lift * 0.35, -0.30, 0.25) + back
    eyes = []
    for x, h in ((x0 + 0.010, h0 + slant * 0.010), ((x0 + x1) / 2 + 0.018, (h0 + h1) / 2 + slant * 0.018)):
        c = np.array([x, h + lift * 0.35, depth(x, h, 0.024)])
        eyes.append(lambda p, c=c: np.linalg.norm((p - c) / (1, 0.92 * max(slim, 0.75), 0.6), axis=1) * 0.7 - 0.7 * 0.021 * max(slim, 0.8))
    lamp(b, "LampMain", mirrored(union(*eyes)), (-0.24, 0.70, -0.23), (0.24, 0.95, 0.17), 0.0055, 1400)
    line = [(x, h0 + slant * (x - x0) + (1 if winglets else -1) * tall * 0.86, 0) for x in np.linspace(x0 - 0.020, x1 + 0.030, 7)]
    line = [(x, h + lift * 0.35, depth(x, h, 0.010)) for x, h, _ in line]
    lamp(b, "LampDay", mirrored(tube(line, 0.0040)), (-0.26, 0.70, -0.24), (0.26, 0.96, 0.20), 0.0046, 1600)
    b.beam = (0, h0 + lift * 0.35, -0.16)

    # --- Windscreen, a thin bubble on the nose.
    bubble = panel([(0.00, 0.900, 0.02), (0.075, 0.995), (0.185, 1.075), (0.285, 1.105, 0.02), (0.330, 1.060, 0.02), (0.300, 0.940, 0.03), (0.150, 0.880, 0.03)], lambda z, h: np.maximum(0.205 - 1.05 * np.clip(h - 0.93, 0, 1) - 0.32 * np.clip(0.10 - z, 0, 1), 0.02), 0.07)
    up = np.array([0, lift * 0.35, 0])
    pane = lambda p: np.maximum(np.maximum(bubble(p - up), -bubble(p - up) - 0.009), np.maximum(-whole(p) - 0.002, p[:, 2] - 0.285 - 0.35 * (p[:, 1] - 1.0)))
    glass.put(pane, (-0.24, 0.86, -0.04), (0.24, 1.16, 0.36), 0.0065, 3000, ((1, 1, 1), 0.05, 0.0))
    if winglets:
        for h, out in ((0.700, 0.085), (0.600, 0.070)):
            wing = box((0.225, h, 0.215), (out, 0.0045, 0.045), 0.004, turn=0.10)
            tip = box((0.225 + out, h - 0.022, 0.215), (0.004, 0.026, 0.045), 0.004, turn=0.10)
            frame.both(union(wing, tip, r=0.008), (0.12, h - 0.07, 0.14), (0.33, h + 0.04, 0.29), 0.006, 900, SATIN)

    # --- Tank, seat and tail.
    tank_half = lambda z, h: curve([0.33, 0.46, 0.60, 0.76, 0.86], [0.125, 0.168, 0.165, 0.118, 0.100])(z) * wide - 0.18 * np.clip(h - 0.88 - lift, 0, 1) - 0.30 * np.clip(0.80 + lift - h, 0, 1) * smoothstep(0.55, 0.75, z)
    tank_half = cut.get("tank_half", tank_half)
    tank_line = cut.get("tank") or [(0.335, 0.780, 0.03), (0.345, 0.880, 0.04), (0.430, 0.950), (0.560, 0.965), (0.700, 0.915), (0.800, 0.815, 0.04), (0.850, 0.760, 0.03), (0.780, 0.690, 0.04), (0.560, 0.660), (0.420, 0.690, 0.04)]
    tank = panel([(z, h + lift, *r) for z, h, *r in tank_line], tank_half, cut.get("tank_edge", 0.055))
    frame.put(tank, (-0.22, 0.62 + lift, 0.28), (0.22, 1.02 + lift, 0.90), 0.009, 5500, PAINT)
    cap = cut.get("cap", 0.962) + lift
    frame.put(cylinder((0, cap, 0.530), 1, 0.034, 0.010, 0.004), (-0.045, cap - 0.032, 0.48), (0.045, cap + 0.028, 0.58), 0.005, 500, IRON)
    seat = panel([(z, h + lift, *r) for z, h, *r in [(0.790, 0.775, 0.03), (0.850, 0.788), (0.980, 0.780), (1.090, 0.795), (1.160, 0.850, 0.03), (1.170, 0.760, 0.03), (0.980, 0.715, 0.03), (0.830, 0.715, 0.03)]], lambda z, h: curve([0.79, 0.90, 1.05, 1.18], [0.085, 0.118, 0.135, 0.115])(z), 0.035)
    frame.put(seat, (-0.17, 0.68 + lift, 0.75), (0.17, 0.89 + lift, 1.21), 0.009, 2200, SEAT)
    up = lambda z: lift + tail_up * smoothstep(1.1, 1.6, z)
    tail_half = lambda z, h: curve([0.98, 1.15, 1.35, 1.52, 1.66], [0.100, 0.122, 0.100, 0.064, 0.036])(z) - 0.35 * np.clip(h - 0.93 - up(z), 0, 1)
    tail_line = [(1.000, 0.715, 0.03), (1.120, 0.790), (1.175, 0.865, 0.03), (1.300, 0.945), (1.450, 0.985), (1.640, 0.995, 0.015), (1.650, 0.955, 0.02), (1.500, 0.880), (1.300, 0.775), (1.120, 0.685, 0.03)]
    tail_line = cut.get("tail", tail_line)
    tail = panel([(z, h + float(up(z)), *r) for z, h, *r in tail_line], tail_half, cut.get("edge", 0.035))
    duct = panel([(z, h + float(up(z)), *r) for z, h, *r in [(1.420, 0.905, 0.01), (1.580, 0.950, 0.01), (1.590, 0.930, 0.01), (1.440, 0.875, 0.01)]], lambda z, h: 0.5, 0.006)
    frame.put(minus(tail, duct, r=0.004), (-0.17, 0.64 + lift, 0.96), (0.17, 1.06 + lift + tail_up, 1.74), 0.0075, 7500, PAINT)
    pad = panel([(z, h + float(up(z)), *r) for z, h, *r in [(1.200, 0.895, 0.02), (1.300, 0.965), (1.420, 0.998, 0.02), (1.440, 0.970, 0.02), (1.250, 0.880, 0.02)]], lambda z, h: curve([1.2, 1.3, 1.45], [0.060, 0.088, 0.068])(z), 0.02)
    frame.put(pad, (-0.12, 0.85 + lift, 1.17), (0.12, 1.03 + lift + tail_up, 1.47), 0.0075, 1100, SEAT)
    end = float(up(1.64))
    rear = lambda p: np.maximum(np.maximum(tail(p) + 0.001, -tail(p) - 0.010), np.abs(p[:, 1] - 0.972 - end + 0.10 * np.abs(p[:, 0])) - 0.010)
    lamp(b, "LampTail", lambda p: np.maximum(rear(p) - 0.0025, 1.565 - p[:, 2]), (-0.09, 0.92 + end, 1.54), (0.09, 1.01 + end, 1.67), 0.0045, 900)
    lamp(b, "LampBrake", box((0, 0.955 + end, 1.647), (0.026, 0.006, 0.008), 0.004), (-0.04, 0.93 + end, 1.62), (0.04, 0.975 + end, 1.67), 0.004, 300)
    # Tail tidy with plate and turn signals.
    arm = tube([(0, 0.865 + end, 1.50), (0, 0.800 + end, 1.625), (0, 0.690 + end, 1.700)], [0.022, 0.016, 0.012], 0.02)
    frame.put(arm, (-0.05, 0.65 + end, 1.45), (0.05, 0.90 + end, 1.74), 0.008, 600, PLASTIC)
    plate(b, 0.700 + end, 1.725)
    turn_signals(b, 0.120, 0.800 + end, 1.630, True, stalk=0.105)
    turn_signals(b, 0.268, 0.780 + lift * 0.35, 0.120, False, stalk=0.055)

    # --- Frame, engine, radiator.
    beam = tube([(0.070, 0.830, 0.285), (0.150, 0.735, 0.440), (0.158, 0.610, 0.680), (0.125, 0.430, 0.880)], [0.050, 0.048, 0.050, 0.055], 0.03)
    flat = lambda p: np.maximum(beam(p), np.abs(np.abs(p[:, 0]) - curve([0.28, 0.45, 0.88], [0.085, 0.150, 0.128])(p[:, 2])) - 0.022)
    frame.both(flat, (0.02, 0.34, 0.22), (0.22, 0.90, 0.96), 0.0085, 2200, spar)
    rails = tube([(0.080, 0.640, 0.800), (0.080, 0.735 + lift, 1.100), (0.045, 0.850 + lift, 1.420)], 0.013)
    frame.both(rails, (0.02, 0.60, 0.77), (0.11, 0.89 + lift, 1.46), 0.008, 500, SATIN)
    block = union(box((0, 0.545, 0.455), (0.165, 0.130, 0.085), 0.025, turn=0.35), box((0, 0.350, 0.620), (0.165, 0.115, 0.185), 0.05), r=0.02)
    ribs = lambda p: block(p) + 0.0035 * np.cos(p[:, 1] * 2 * np.pi / 0.022) * (p[:, 1] > 0.47)
    frame.put(ribs, (-0.19, 0.21, 0.33), (0.19, 0.70, 0.84), 0.0095, 5000, IRON)
    caps = union(cylinder((0.170, 0.350, 0.690), 0, 0.088, 0.020, 0.012), cylinder((0.170, 0.365, 0.525), 0, 0.060, 0.018, 0.010), r=0.01)
    frame.put(caps, (0.13, 0.24, 0.44), (0.21, 0.46, 0.80), 0.007, 1300, SATIN if cut else CAST)
    frame.put(cylinder((-0.170, 0.360, 0.540), 0, 0.078, 0.020, 0.012), (-0.21, 0.26, 0.44), (-0.13, 0.46, 0.64), 0.007, 700, SATIN if cut else CAST)
    frame.put(box((-0.150, 0.415, 0.815), (0.022, 0.055, 0.060), 0.02), (-0.19, 0.34, 0.73), (-0.11, 0.49, 0.90), 0.008, 500, SATIN)
    cooler = box((0, 0.530, 0.330), (0.165, 0.130, 0.016), 0.008, turn=0.30)
    fins = lambda p: cooler(p) + 0.0015 * np.cos(p[:, 1] * 2 * np.pi / 0.014)
    frame.put(fins, (-0.19, 0.37, 0.25), (0.19, 0.69, 0.41), 0.0065, 2200, SATIN)
    mud = lambda p: np.maximum(np.abs(np.hypot(p[:, 1] - b.r[1], p[:, 2] - b.base) - b.r[1] - 0.032) - 0.006, np.maximum(np.abs(p[:, 0]) - b.w[1] * 0.46, np.maximum(p[:, 2] - b.base + 0.02, 0.50 - p[:, 1])))
    b.part("Swing", b.swing).put(mud, (-0.13, 0.46, b.base - 0.38), (0.13, 0.72, b.base + 0.02), 0.007, 900, PLASTIC)
    spring = lambda p: np.hypot(np.hypot(p[:, 0], (p[:, 2] - 0.93)) - 0.030, ((p[:, 1] * 1.0 + np.arctan2(p[:, 0], p[:, 2] - 0.93) / (2 * np.pi) * 0.028) % 0.028) - 0.014) - 0.0055
    frame.put(lambda p: np.maximum(spring(p), np.abs(p[:, 1] - 0.55) - 0.085), (-0.05, 0.45, 0.88), (0.05, 0.65, 0.98), 0.0045, 1600, ((0.45, 0.03, 0.02), 0.4, 0.1))

    # --- Exhaust.
    pipes = [tube(smooth_path([(x, 0.500, 0.385), (x, 0.330, 0.345), (x * 0.7, 0.200, 0.430), (0.03, 0.172, 0.640)], 5), 0.017) for x in (-0.115, -0.040, 0.040, 0.115)]
    frame.put(union(*pipes, r=0.006), (-0.15, 0.14, 0.31), (0.15, 0.54, 0.68), 0.008, 3000, ((0.30, 0.26, 0.21), 0.30, 0.95))
    if exhaust == "side":
        link = tube(smooth_path([(0.03, 0.172, 0.62), (0.090, 0.190, 0.820), (0.150, 0.260, 0.990)], 4), 0.022)
        frame.put(link, (0.0, 0.13, 0.59), (0.19, 0.30, 1.03), 0.008, 700, STEEL)
        a, c = np.array([0.158, 0.275, 1.010]), np.array([0.190, 0.420, 1.350])
        can = lambda p: smooth_max(capsule(a, c, 0.052, 0.050)(p), (p - c) @ ((c - a) / np.linalg.norm(c - a)) - 0.005, 0.008)
        frame.put(can, (0.09, 0.20, 0.94), (0.26, 0.50, 1.41), 0.008, 1800, ((0.060, 0.060, 0.064), 0.34, 0.85))
        way = (c - a) / np.linalg.norm(c - a)
        tip = minus(capsule(c, c + way * 0.030, 0.030), capsule(c + way * 0.004, c + way * 0.09, 0.022), r=0.003)
        frame.put(tip, *bounds([c, c + way * 0.03], 0.045), 0.005, 700, STEEL)
        guard = lambda p: np.maximum(np.maximum(capsule(a, c, 0.060, 0.058)(p), -capsule(a, c, 0.054, 0.052)(p)), np.maximum(0.165 - p[:, 0], np.abs((p - (a + c) / 2) @ way) - 0.110))
        frame.put(guard, (0.14, 0.24, 1.0), (0.27, 0.48, 1.36), 0.006, 900, IRON if cut else STEEL)
    else:
        box_ = box((0.02, 0.215, 0.800), (0.135, 0.062, 0.130), 0.035)
        frame.put(box_, (-0.14, 0.13, 0.65), (0.18, 0.30, 0.95), 0.010, 1000, IRON)
        a, c = np.array([0.125, 0.245, 0.880]), np.array([0.176, 0.330, 1.110])
        way = (c - a) / np.linalg.norm(c - a)
        can = minus(capsule(a, c, 0.052, 0.042), capsule(c - way * 0.02, c + way * 0.15, 0.032), r=0.004)
        frame.put(lambda p: np.maximum(can(p), (p - c) @ way - 0.012), (0.05, 0.17, 0.81), (0.25, 0.40, 1.17), 0.007, 1700, ((0.40, 0.36, 0.33), 0.26, 0.95))

    # --- Front mudguard on the lower legs.
    r = b.r[0] + 0.020
    def guard(p):
        rho, a = np.hypot(p[:, 1] - b.r[0], p[:, 2]), np.arctan2(p[:, 1] - b.r[0], -p[:, 2])
        x = np.abs(p[:, 0])
        arch = np.abs(rho - r + 5.0 * x * x) - 0.0045
        ends = np.maximum(0.62 + 3 * x * x - a, a - 2.75 + 0.6 * x) * r
        return smooth_max(smooth_max(arch, x - b.w[0] / 2 - 0.022, 0.004), ends, 0.01)
    lower = b.part("ForkLower", b.hubs[0])
    lower.put(guard, (-0.10, 0.28, -0.32), (0.10, 0.65, 0.32), 0.0055, 5000, PAINT)
    ear = panel([(0.02, 0.300, 0.02), (-0.02, 0.420, 0.02), (0.05, 0.545, 0.02), (0.185, 0.530, 0.02), (0.150, 0.420, 0.02)], lambda z, h: 0.1, 0.004)
    lower.both(lambda p: np.maximum(ear(p), np.abs(np.abs(p[:, 0]) - b.w[0] / 2 - 0.016) - 0.004), (0.05, 0.26, -0.05), (0.10, 0.58, 0.22), 0.006, 900, PAINT)

    # --- Controls.
    top = b.along_fork(0.835 + lift * 0.4)
    grip = np.array([0.305, 0.862 + lift * 0.4, top[2] + 0.035])
    bars(b, grip, [(0.100, 0.850 + lift * 0.4, top[2] - 0.004), (0.150, 0.862 + lift * 0.4, top[2] + 0.004)], sweep=0.24)
    dials(b, 0.955 + lift * 0.4, 0.180)
    mirrors(b, (0.150, 0.950 + lift * 0.35, 0.090), (0.318, 1.045 + lift * 0.35, 0.120), steer=False, size=(0.056, 0.036))
    pegs(b, 0.185, 0.345 + lift * 0.4, 1.000)
    side_stand(b, -b.stand[0], b.stand[1], b.stand[2])


def along_z(f, x, h, a, c):
    """Where a line back along the bike enters a shape."""
    zs = np.linspace(a, c, 451)
    d = f(np.stack([np.full(451, x), np.full(451, h), zs], 1))
    return float(zs[np.argmax(d < 0)])
