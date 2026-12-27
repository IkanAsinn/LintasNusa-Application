"""Ryujin 1000RR: a litre superbike. Narrow lamps beside a deep air intake,
winglets, two large discs and an exhaust under the engine."""

from bikekit import *
from bikes.sport import sport


def design(b):
    b.head = b.along_fork(0.865, 0.032)
    b.swing, b.stand = (0, 0.430, 0.880), (-0.15, 0.27, 0.82)
    b.hip, b.lean, b.nod, b.helmet, b.lamp_turns = (0, 0.940, 0.965), 0.80, 0.28, "HelmetFull", False
    wheel(b, 0, 5, 0.012, discs=(-0.066, 0.066), disc_r=0.165, fork=0.026, look=(0.42, 0.27, 0.08))
    wheel(b, 1, 5, 0.013, discs=(0.105, ), disc_r=0.110, fork=0.030, look=(0.42, 0.27, 0.08), sprocket=0.094)
    fork(b, 0.106, 0.890, slider=0.49, r=0.028, caliper=(-1, 1), disc_r=0.165)
    swingarm(b, b.swing, 0.135, thick=0.032, look=((0.36, 0.36, 0.37), 0.34, 0.85), caliper=0.11)
    sport(
        b,
        scale=1.03,
        lamps=[(0.092, 0.800), (0.165, 0.832)],
        spar=((0.42, 0.42, 0.43), 0.33, 0.9),
        wide=1.03, tail_up=0.045, seat_h=0.845, slim=0.62, winglets=True, intake=0.062, exhaust="under",
    )
