"""Yamaneko Trail: a boxy off-roader with loose fenders, round lamps and the
spare wheel on its tail."""

import numpy as np

from carkit import BLACK, CHROME, DARK, Design, mirrored
from sdf import box, capsule, cylinder, minus, smooth_max, torus, union


def ring(x, h, r):
    return [(x + r * np.cos(a), h + r * np.sin(a)) for a in np.linspace(0, 2 * np.pi, 24, endpoint=False)]


def band(points, low, high, thick):
    """A strip along (z, h) points, between two distances from the middle."""

    def f(p):
        q = p[:, [2, 1]]
        d = np.full(len(p), 9.0)
        for a, b in zip(np.array(points[:-1]), np.array(points[1:])):
            t = np.clip((q - a) @ (b - a) / ((b - a) @ (b - a)), 0, 1)
            d = np.minimum(d, np.hypot(*(q - a - t[:, None] * (b - a)).T))
        return smooth_max(d - thick, np.abs(p[:, 0] - (low + high) / 2) - (high - low) / 2, 0.025)

    return f


def outside(d, o):
    front = [(-0.60, 0.70), (-0.50, 0.93), (-0.36, 1.00), (0.38, 1.00), (0.56, 0.72)]
    rear = [(d.base - 0.58, 0.68), (d.base - 0.42, 0.95), (d.base + 0.40, 0.95), (d.base + 0.56, 0.72)]
    for points, a, b in ((front, -0.75, 0.70), (rear, d.base - 0.75, d.base + 0.70)):
        o.add(mirrored(band(points, 0.70, 0.938, 0.026)), (-0.98, 0.60, a), (0.98, 1.08, b), 0.012, 3600, DARK, 0.62)
    # Bumpers of steel with hooks, and a step below the doors.
    o.add(union(box((0, 0.62, -0.66), (0.80, 0.085, 0.080), 0.025), box((0, 0.735, -0.64), (0.42, 0.030, 0.045), 0.02), r=0.02), (-0.85, 0.50, -0.77), (0.85, 0.80, -0.55), 0.011, 2200, DARK, 0.55)
    o.add(box((0, 0.62, 3.70), (0.84, 0.075, 0.070), 0.025), (-0.88, 0.52, 3.6), (0.88, 0.72, 3.80), 0.011, 1200, DARK, 0.55)
    hooks = [minus(cylinder((x, 0.62, -0.75), 0, 0.045, 0.012), cylinder((x, 0.62, -0.755), 0, 0.025, 0.05)) for x in (0.45,)]
    o.add(mirrored(union(*hooks)), (-0.48, 0.56, -0.82), (0.48, 0.68, -0.69), 0.006, 700, (0.45, 0.03, 0.02), 0.4)
    rails = [capsule((0.42, 0.60, -0.62), (0.42, 0.62, 3.65), 0.045)]
    o.add(mirrored(union(*rails)), (-0.48, 0.52, -0.7), (0.48, 0.68, 3.7), 0.018, 900, BLACK, 0.8)
    step = box((0.865, 0.475, 1.50), (0.055, 0.025, 0.80), 0.02)
    o.add(mirrored(step), (-0.93, 0.43, 0.65), (0.93, 0.52, 2.35), 0.012, 900, DARK, 0.6)
    # Spare wheel with a carrier.
    z = d.end + 0.20
    tyre = lambda p: smooth_max(cylinder((0, 1.05, z), 2, 0.395, 0.135, 0.045)(p), 0.235 - np.hypot(p[:, 0], p[:, 1] - 1.05), 0.01)
    blocks = lambda p: np.maximum(tyre(p), -np.maximum(np.abs((np.arctan2(p[:, 1] - 1.05, p[:, 0]) % (2 * np.pi / 34)) - np.pi / 34) * 0.4 - 0.010, 0.383 - np.hypot(p[:, 0], p[:, 1] - 1.05)))
    o.add(blocks, (-0.42, 0.63, z - 0.16), (0.42, 1.47, z + 0.16), 0.009, 5200, (0.028, 0.028, 0.030), 0.88)
    # A cover over the wheel, with a raised ring.
    cover = union(cylinder((0, 1.05, z + 0.115), 2, 0.335, 0.030, 0.025), torus((0, 1.05, z + 0.143), 2, 0.225, 0.012), r=0.012)
    o.add(cover, (-0.36, 0.69, z + 0.05), (0.36, 1.41, z + 0.18), 0.011, 1800, DARK, 0.5)
    o.add(cylinder((0, 1.05, z - 0.12), 2, 0.12, 0.10), (-0.14, 0.9, z - 0.24), (0.14, 1.2, z), 0.012, 300, BLACK, 0.7)
    # Hinges, bonnet latches and the frame of the windscreen.
    hinges = [cylinder((0.812, h, z), 1, 0.013, 0.045, 0.004) for z in (0.68, 1.62) for h in (0.75, 1.08)]
    latches = [box((0.72, 1.125, -0.10), (0.022, 0.05, 0.02), 0.01)]
    o.add(mirrored(union(*hinges)), (-0.84, 0.68, 0.64), (0.84, 1.15, 1.66), 0.007, 1200, DARK, 0.6)
    o.add(mirrored(union(*latches)), (-0.76, 1.05, -0.14), (0.76, 1.19, -0.06), 0.007, 300, BLACK, 0.6)
    bars = [capsule((0.70, 1.20, 1.62), (0.655, 1.79, 1.70), 0.025), capsule((-0.655, 1.79, 1.70), (0.655, 1.79, 1.70), 0.025)]
    o.add(mirrored(union(*bars)), (-0.75, 1.15, 1.55), (0.75, 1.83, 1.76), 0.012, 900, BLACK, 0.6)


def design():
    lamp = ring(0.545, 0.955, 0.100)
    return Design(
        name="yamaneko_trail",
        lower=[
            (-0.515, 0.56, 0.05), (-0.540, 0.80), (-0.530, 1.02), (-0.480, 1.130, 0.04), (-0.10, 1.180), (0.45, 1.215, 0.06),
            (1.6, 1.225), (3.45, 1.225, 0.03), (3.565, 1.20, 0.03), (3.575, 0.90), (3.555, 0.58, 0.05), (2.5, 0.49), (0.6, 0.49, 0.05),
        ],
        upper=[
            (0.52, 1.00, 0.03), (0.60, 1.200), (0.735, 1.480), (0.89, 1.775, 0.055), (1.40, 1.840), (2.20, 1.868), (3.42, 1.850, 0.05), (3.50, 1.500),
            (3.55, 1.150), (3.45, 1.00, 0.03),
        ],
        half=0.800, widest=0.80, tuck_low=0.020, tuck_high=0.015, belt=1.220,
        glass_half=0.775, lean=0.10, lean_more=0.05,
        bow_front=0.035, bow_rear=0.020, bow_power=3.0, bow_screen=0.035, bow_back=0.015, taper_front=0.090, taper_rear=0.010,
        crown_bonnet=0.022, crown_roof=0.018, round_side=0.035, round_ends=0.04, round_roof=0.050,
        arch=0.470, flare=0.0,
        side_glass=[
            ([(0.78, 1.250), (0.93, 1.590), (0.99, 1.715), (1.58, 1.740), (1.58, 1.250)], 0.035),
            ([(1.72, 1.250), (1.72, 1.745), (2.52, 1.755), (2.52, 1.250)], 0.035),
            ([(2.66, 1.255), (2.66, 1.755), (3.36, 1.745), (3.42, 1.255)], 0.035),
        ],
        side_trim=[
            ([(2.60, 1.232), (2.60, 1.95), (3.75, 1.95), (3.75, 1.232)], 0.01),
            ([(0.60, 1.232), (0.84, 1.820), (1.0, 1.95), (3.75, 1.95), (3.75, 1.780), (1.0, 1.752)], 0.01),
        ],
        side_seams=[
            [(0.66, 1.21), (0.66, 0.70), (0.74, 0.585), (2.46, 0.585)],
            [(1.60, 1.21), (1.60, 0.585)], [(1.67, 1.21), (1.67, 0.585)],
            [(2.46, 0.585), (2.50, 0.80), (2.58, 0.98), (2.58, 1.21)],
            [(-0.55, 1.075), (0.20, 1.115), (0.52, 1.140)],
        ],
        side_panels=[([(3.18, 1.02), (3.18, 1.15), (3.32, 1.15), (3.32, 1.02)], 0.03)],
        screen=([(0, 1.285), (0.685, 1.285), (0.630, 1.715), (0, 1.725)], 0.040),
        screen_trim=([(0, 1.255), (0.720, 1.255), (0.660, 1.755), (0, 1.765)], 0.03),
        back_glass=([(0, 1.300), (0.620, 1.300), (0.575, 1.700), (0, 1.710)], 0.045),
        back_trim=([(0, 1.232), (0.85, 1.232), (0.85, 1.95), (0, 1.95)], 0.02),
        front_lamps=[(lamp, 0.0)],
        front_trim=[],
        front_seams=[[(0, 1.090), (0.80, 1.075)]],
        rear_lamps=[([(0.640, 0.790), (0.640, 1.010), (0.765, 1.010), (0.765, 0.790)], 0.020)],
        rear_trim=[([(0.615, 0.765), (0.615, 1.035), (0.785, 1.035), (0.785, 0.765)], 0.02)],
        rear_seams=[[(0, 0.690), (0.585, 0.690), (0.585, 1.225)]],
        top_seams=[[(0.56, 0), (0.57, 0.62), (0.50, 0.700), (-0.40, 0.640)], [(1.72, 0), (1.72, 0.70)], [(2.62, 0), (2.62, 0.72)]],
        main=[(0.545, 0.955)], main_radius=0.052, main_depth=0.050,
        day=[[(x, h) for x, h in ring(0.545, 0.955, 0.082)] + [(0.627, 0.955)]],
        turn=[[(0.515, 0.985), (0.575, 0.985)]],
        fog=[],
        tail=[[(0.660, 0.985), (0.745, 0.985), (0.745, 0.930), (0.660, 0.930), (0.660, 0.985)]],
        brake=[[(0.680, 0.958), (0.725, 0.958)]],
        reverse=[[(0.670, 0.825), (0.735, 0.825)]],
        turn_rear=[[(0.670, 0.878), (0.735, 0.878)]],
        third_brake=(1.500, 3.690),
        handles=[1.46, 2.40], handle_height=1.090,
        grille={"low": 0.800, "high": 1.045, "half": 0.400, "bars": 0.080, "thick": 0.022, "style": "bars", "frame": 0.0, "round": 0.03, "color": (0.05, 0.05, 0.052)},
        badge=(0, 1.085, 0.040),
        mirror=(0.985, 1.330, 0.86),
        plates=(0.640, 0.640), plates_out=(0.215, 0.215), rear_plate_x=-0.56,
        exhaust=[],
        seat=(0.36, 0.86, 1.52), rows=[0.88], dash=1.205, dash_wide=0.90,
        cabin=dict(style="classic", trim=(0.028, 0.028, 0.030), sides=(0.042, 0.042, 0.044), middle=(0.095, 0.098, 0.088), cover="weave", inlay="weave", quilt="across", manual=True),
        rim={"spokes": 6, "fork": 0.0, "wide": 0.030, "dish": 0.020, "inch": 0.55, "off_road": True},
        wipers=(0.50, 0.0), wiper_length=0.42,
        wing=(3.40, 1.850), roof_load=(2.10, 3.10),
        more_outside=outside,
    )
