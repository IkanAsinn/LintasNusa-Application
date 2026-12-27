"""Raiko 250RR: a small sport motorcycle with four cylinders, a sharply cut
fairing in two colours, slim slanted headlamps and a high tail."""

from bikekit import *
from bikes.sport import sport

ACROSS = curve([-0.22, -0.16, -0.06, 0.06, 0.20, 0.36, 0.52, 0.70, 0.95], [0.012, 0.070, 0.140, 0.196, 0.236, 0.246, 0.232, 0.205, 0.160])


def half(z, h):
    """Half the width of the fairing: folded along a line from the nose to the
    knee, with a lower panel that stands out under a step."""
    fold = 0.800 - 0.10 * np.clip(z, -0.2, 0.7)
    soft = lambda x: (np.sqrt(x * x + 0.0001) + x) / 2
    w = ACROSS(z) - 0.62 * soft(h - fold) - 0.42 * (soft(fold - h) - soft(fold - h - 0.11))
    step = 0.600 - 0.16 * (z - 0.20)
    w = w + 0.026 * smoothstep(-0.010, 0.018, step - h) - 0.30 * soft(0.40 - h)
    return np.maximum(w, 0.004)


def dark(z, h):
    """Below 0 where the paint is: the belly is black but for one stripe."""
    line = h - (0.515 - 0.34 * (z - 0.25))
    stripe = np.abs(line + 0.070) - 0.013
    return np.minimum(-line, stripe) * 0.9


def gill(z, h):
    return [(z, h, 0.004), (z + 0.034, h - 0.006, 0.004), (z - 0.014, h - 0.150, 0.004), (z - 0.040, h - 0.142, 0.004)]


CUT = {
    "half": half,
    "edge": 0.010,
    "dark": dark,
    "side": [
        (-0.215, 0.772, 0.010), (-0.110, 0.868), (0.050, 0.958, 0.02), (0.200, 0.985, 0.02), (0.340, 0.915, 0.01), (0.480, 0.800, 0.01),
        (0.690, 0.700, 0.006), (0.590, 0.585, 0.008), (0.815, 0.470, 0.006), (0.745, 0.395, 0.008), (0.945, 0.215, 0.006), (0.860, 0.150, 0.02),
        (0.500, 0.138, 0.03), (0.385, 0.215, 0.02), (0.340, 0.400, 0.02), (0.235, 0.550, 0.01), (0.100, 0.622, 0.01), (-0.060, 0.668, 0.008), (-0.165, 0.712, 0.008),
    ],
    "vents": [gill(0.420, 0.625), gill(0.482, 0.606), gill(0.544, 0.587)],
    "slot": [(0.205, 0.835, 0.004), (0.420, 0.775, 0.004), (0.395, 0.752, 0.004), (0.225, 0.800, 0.004)],
    "tank": [(0.335, 0.780, 0.02), (0.350, 0.900, 0.02), (0.455, 0.985, 0.012), (0.590, 0.975, 0.012), (0.735, 0.890, 0.012), (0.830, 0.800, 0.02), (0.860, 0.755, 0.02), (0.780, 0.690, 0.03), (0.560, 0.660), (0.420, 0.690, 0.03)],
    "tank_half": lambda z, h: curve([0.33, 0.44, 0.58, 0.74, 0.86], [0.130, 0.182, 0.172, 0.112, 0.092])(z) - 0.62 * np.clip(h - 0.885, 0, 1) - 0.40 * np.clip(0.865 - h, 0, 0.2) * smoothstep(0.45, 0.70, z),
    "tank_edge": 0.014,
    "cap": 0.984,
    "tail": [(1.000, 0.715, 0.01), (1.120, 0.790, 0.01), (1.185, 0.868, 0.008), (1.310, 0.948, 0.008), (1.460, 0.982), (1.695, 1.000, 0.004), (1.655, 0.952, 0.005), (1.500, 0.895, 0.008), (1.300, 0.765, 0.008), (1.120, 0.685, 0.02)],
}


def design(b):
    b.head = b.along_fork(0.845, 0.034)
    b.swing, b.stand = (0, 0.405, 0.885), (-0.14, 0.27, 0.80)
    b.hip, b.lean, b.nod, b.helmet, b.lamp_turns = (0, 0.895, 0.960), 0.88, 0.22, "HelmetFull", False
    dark_rim = (0.018, 0.018, 0.020)
    wheel(b, 0, 5, 0.0085, discs=(-0.066, 0.066), disc_r=0.155, fork=0.034, look=dark_rim)
    wheel(b, 1, 5, 0.0090, discs=(0.082, ), disc_r=0.110, fork=0.038, look=dark_rim, sprocket=0.092)
    fork(b, 0.098, 0.870, slider=0.48, caliper=(-1, 1), disc_r=0.155)
    swingarm(b, b.swing, 0.112, look=SATIN, caliper=0.11)
    sport(
        b,
        scale=1.0,
        lamps=[(0.052, 0.782), (0.140, 0.826)],
        spar=((0.030, 0.030, 0.033), 0.40, 0.6),
        wide=1.0, tail_up=0.075, seat_h=0.785, slim=0.62, winglets=False, intake=0.026, exhaust="side", cut=CUT,
    )
