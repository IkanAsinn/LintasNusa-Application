"""Raiko 250RR: a small sport motorcycle with four cylinders, full fairing and
two slanted headlamps."""

from bikekit import *
from bikes.sport import sport


def design(b):
    b.head = b.along_fork(0.845, 0.034)
    b.swing, b.stand = (0, 0.405, 0.885), (-0.14, 0.27, 0.80)
    b.hip, b.lean, b.nod, b.helmet, b.lamp_turns = (0, 0.880, 0.945), 0.68, 0.20, "HelmetFull", False
    wheel(b, 0, 5, 0.013, discs=(-0.066, ), disc_r=0.155, fork=0.022, look=(0.045, 0.045, 0.05))
    wheel(b, 1, 5, 0.014, discs=(0.082, ), disc_r=0.110, fork=0.026, look=(0.045, 0.045, 0.05), sprocket=0.092)
    fork(b, 0.098, 0.870, slider=0.48, caliper=(-1, ), disc_r=0.155)
    swingarm(b, b.swing, 0.112, caliper=0.11)
    sport(
        b,
        scale=1.0,
        lamps=[(0.060, 0.785), (0.150, 0.822)],
        spar=((0.115, 0.115, 0.12), 0.45, 0.6),
        wide=1.0, tail_up=0.0, seat_h=0.785, slim=1.0, winglets=False, intake=0.030, exhaust="side",
    )
