use crate::params::Tires;

/// Contact patch of one tyre as a set of bristles that bend before they slide.
///
/// Because the force comes from how far the bristles are bent and not from
/// speed, a parked car stays put on a slope instead of creeping down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tire {
    /// Bend in metres, lengthwise and sideways.
    bend: [f32; 2],
}

/// Bend beyond this multiple of the sliding limit is dropped.
const MAX_OVERBEND: f32 = 2.5;

#[derive(Clone, Copy, Debug)]
pub struct Slip {
    /// Tread speed minus road speed; positive pushes the car forward.
    pub along: f32,
    /// Sideways speed of the road under the tyre; positive pushes to the right.
    pub across: f32,
    /// Rolling speed, which carries bent bristles out of the patch.
    pub rolling: f32,
}

impl Tire {
    pub fn reset(&mut self) {
        self.bend = [0.0; 2];
    }

    /// Force lengthwise and sideways for a load in newtons.
    pub fn step(
        &mut self,
        params: &Tires,
        nominal_load: f32,
        load: f32,
        surface_grip: f32,
        slip: Slip,
        dt: f32,
    ) -> [f32; 2] {
        if load <= 1.0 {
            self.reset();
            return [0.0; 2];
        }
        let decay = 1.0 + slip.rolling.abs() * dt / params.relaxation_m;
        self.bend[0] = (self.bend[0] + slip.along * dt) / decay;
        self.bend[1] = (self.bend[1] + slip.across * dt) / decay;

        let sensitivity = (1.0 - params.load_sensitivity * (load / nominal_load - 1.0)).max(0.5);
        let limit = params.grip * surface_grip * sensitivity * load;
        let stiffness = [
            params.longitudinal_stiffness * load / params.relaxation_m,
            params.cornering_stiffness * load / params.relaxation_m,
        ];
        let elastic = [self.bend[0] * stiffness[0], self.bend[1] * stiffness[1]];
        let wanted = elastic[0].hypot(elastic[1]);
        let over = wanted / limit;
        if over > MAX_OVERBEND {
            self.bend = self.bend.map(|b| b * MAX_OVERBEND / over);
        }
        // Linear at first, then rounding off to the limit.
        let x = over.min(MAX_OVERBEND);
        let share = 1.0 / (1.0 + x * x * x).cbrt();
        let scale = share * if over > MAX_OVERBEND { x / over } else { 1.0 };
        let mut force = elastic.map(|f| f * scale);

        // Bristles alone would let a stopped car rock on its tyres for a while.
        let slow = (1.0 - (slip.rolling.abs() - 1.0) / 3.0).clamp(0.0, 1.0);
        if slow > 0.0 && x < 1.0 {
            let mass = nominal_load / crate::GRAVITY;
            for (f, (v, k)) in force
                .iter_mut()
                .zip([(slip.along, stiffness[0]), (slip.across, stiffness[1])])
            {
                *f += slow * 0.6 * (k * mass).sqrt() * v;
            }
            let total = force[0].hypot(force[1]);
            if total > limit {
                force = force.map(|f| f * limit / total);
            }
        }
        force
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Tires {
        Tires {
            grip: 1.0,
            load_sensitivity: 0.1,
            cornering_stiffness: 15.0,
            longitudinal_stiffness: 18.0,
            relaxation_m: 0.4,
            wheel_inertia: 1.6,
            rolling_resistance: 0.013,
        }
    }

    fn steady(load: f32, slip: Slip) -> [f32; 2] {
        let mut t = Tire::default();
        let mut f = [0.0; 2];
        for _ in 0..4000 {
            f = t.step(&params(), 4800.0, load, 1.0, slip, 1.0 / 960.0);
        }
        f
    }

    #[test]
    fn small_slip_angle_gives_the_cornering_stiffness() {
        let f = steady(
            4800.0,
            Slip {
                along: 0.0,
                across: 0.2,
                rolling: 20.0,
            },
        );
        let expected = 15.0 * 4800.0 * 0.01;
        assert!((f[1] - expected).abs() < expected * 0.02, "{}", f[1]);
    }

    #[test]
    fn combined_force_never_exceeds_grip() {
        for (along, across) in [(30.0, 0.0), (0.0, 30.0), (15.0, 15.0), (-9.0, 4.0)] {
            for rolling in [0.0, 5.0, 30.0] {
                let f = steady(
                    4800.0,
                    Slip {
                        along,
                        across,
                        rolling,
                    },
                );
                let total = f[0].hypot(f[1]);
                assert!(total <= 4800.0 * 1.001, "{total}");
                assert!(total > 4800.0 * 0.9, "{total}");
            }
        }
    }

    #[test]
    fn grip_per_newton_falls_with_load() {
        let slide = Slip {
            along: 0.0,
            across: 30.0,
            rolling: 20.0,
        };
        let light = steady(2400.0, slide)[1] / 2400.0;
        let heavy = steady(9600.0, slide)[1] / 9600.0;
        assert!(light > heavy * 1.1);
    }
}
