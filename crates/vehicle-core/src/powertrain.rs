use crate::params::{Engine, Gearbox};

const RPM: f32 = 60.0 / std::f32::consts::TAU;
/// Stiffness of the coupling between engine and gearbox once it grips, Nm s.
/// Big engines need a stiffer one, or they would slip all the time.
const COUPLING: f32 = 30.0;
const COUPLING_PER_TORQUE: f32 = 1.0 / 13.0;
/// Pause between automatic shifts.
const SHIFT_PAUSE: f32 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gear {
    Reverse,
    Neutral,
    /// Counted from 1.
    Forward(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftMode {
    Automatic,
    /// The driver picks the gear. The clutch works by itself.
    Manual,
}

#[derive(Clone, Debug)]
pub struct Powertrain {
    pub gear: Gear,
    pub mode: ShiftMode,
    /// Crankshaft speed in rad/s.
    engine_speed: f32,
    shifting: f32,
    pause: f32,
    /// Without ignition or fuel the engine only drags.
    pub running: bool,
    /// Work done in the cylinders in joules, until someone takes it away.
    pub work: f64,
}

/// What the gearbox controller looks at, once per step.
#[derive(Clone, Copy, Debug)]
pub struct Situation {
    pub throttle: f32,
    pub brake: f32,
    /// Forward speed in m/s.
    pub speed: f32,
    /// Forward acceleration in m/s2, smoothed.
    pub acceleration: f32,
    pub mass: f32,
    pub wheel_radius: f32,
}

impl Powertrain {
    pub fn new(engine: &Engine) -> Self {
        Self {
            gear: Gear::Forward(1),
            mode: ShiftMode::Automatic,
            engine_speed: engine.idle_rpm / RPM,
            shifting: 0.0,
            pause: 0.0,
            running: true,
            work: 0.0,
        }
    }

    pub fn rpm(&self) -> f32 {
        self.engine_speed * RPM
    }

    pub fn ratio(&self, g: &Gearbox) -> f32 {
        ratio_of(g, self.gear)
    }

    /// Next gear up. In automatic mode this selects D.
    pub fn shift_up(&mut self, g: &Gearbox, e: &Engine, wheel_speed: f32) {
        let next = match (self.mode, self.gear) {
            (ShiftMode::Automatic, Gear::Forward(_)) => return,
            (ShiftMode::Automatic, _) => self.first_that_fits(g, e, wheel_speed),
            (_, Gear::Reverse) => Gear::Neutral,
            (_, Gear::Neutral) => self.first_that_fits(g, e, wheel_speed),
            (_, Gear::Forward(n)) => Gear::Forward((n + 1).min(g.forward.len() as u8)),
        };
        self.change(next, g, e, wheel_speed);
    }

    /// Next gear down. In automatic mode this selects R.
    pub fn shift_down(&mut self, g: &Gearbox, e: &Engine, wheel_speed: f32) {
        let next = match (self.mode, self.gear) {
            (ShiftMode::Automatic, _) => Gear::Reverse,
            (_, Gear::Forward(1)) => Gear::Neutral,
            (_, Gear::Forward(n)) => Gear::Forward(n - 1),
            _ => Gear::Reverse,
        };
        self.change(next, g, e, wheel_speed);
    }

    /// Out of neutral while rolling: the lowest gear that does not over-rev.
    fn first_that_fits(&self, g: &Gearbox, e: &Engine, wheel_speed: f32) -> Gear {
        let fits = |n: &u8| wheel_speed * ratio_of(g, Gear::Forward(*n)) * RPM <= e.max_rpm;
        let last = g.forward.len() as u8;
        Gear::Forward((1..=last).find(fits).unwrap_or(last))
    }

    fn change(&mut self, next: Gear, g: &Gearbox, e: &Engine, wheel_speed: f32) {
        // Refuse changes of direction while rolling, and gears that would
        // over-rev the engine.
        let turning_over = wheel_speed * ratio_of(g, next) * RPM;
        let wrong_way = turning_over < -0.3 * e.idle_rpm * 2.0;
        if next == self.gear || wrong_way || turning_over > e.max_rpm {
            return;
        }
        self.gear = next;
        self.shifting = g.shift_time_s;
    }

    /// Automatic gear choice and shift timing.
    pub fn update(&mut self, g: &Gearbox, e: &Engine, s: Situation, dt: f32) {
        self.shifting = (self.shifting - dt).max(0.0);
        self.pause = (self.pause - dt).max(0.0);
        let Gear::Forward(gear) = self.gear else {
            return;
        };
        if self.mode == ShiftMode::Manual || self.shifting > 0.0 || self.pause > 0.0 {
            return;
        }
        let wheel_speed = s.speed / s.wheel_radius;
        let rpm_in = |n: u8| wheel_speed * ratio_of(g, Gear::Forward(n)) * RPM;
        let between = |p: [f32; 2]| p[0] + (p[1] - p[0]) * s.throttle;
        let rpm = rpm_in(gear);

        // Going downhill off the throttle: let the engine hold the car back.
        let coasting = s.throttle < 0.05;
        let holding_back = coasting && (s.brake > 0.05 || s.acceleration > 0.15);
        let mut next = gear;
        if gear > 1 {
            let lower = rpm_in(gear - 1);
            let bogging = rpm < between(g.downshift_rpm) && lower < 0.85 * e.max_rpm;
            let brake_help =
                coasting && s.brake > 0.15 && s.speed > 6.0 && lower < 0.62 * e.max_rpm;
            if bogging || brake_help {
                next = gear - 1;
            }
        }
        if next == gear && usize::from(gear) < g.forward.len() {
            let limit = if holding_back {
                0.9 * e.max_rpm
            } else {
                between(g.upshift_rpm)
            };
            let higher = rpm_in(gear + 1);
            // On a climb the next gear may be too weak to keep the speed.
            let needed = self.drive_force(g, e, gear, s) * s.throttle - s.mass * s.acceleration;
            // Judge it with a little more throttle than now, as a driver would give.
            let available = self.drive_force(g, e, gear + 1, s) * (s.throttle + 0.15).min(1.0);
            let strong_enough = coasting || available > needed * 1.1 || rpm > 0.95 * e.max_rpm;
            if rpm > limit && higher > between(g.downshift_rpm) + 100.0 && strong_enough {
                next = gear + 1;
            }
        }
        if next != gear {
            self.gear = Gear::Forward(next);
            self.shifting = g.shift_time_s;
            self.pause = SHIFT_PAUSE;
        }
    }

    /// Full-throttle force at the road in a gear.
    fn drive_force(&self, g: &Gearbox, e: &Engine, gear: u8, s: Situation) -> f32 {
        let ratio = ratio_of(g, Gear::Forward(gear));
        let rpm = (s.speed / s.wheel_radius * ratio * RPM).max(e.idle_rpm);
        e.torque_at(rpm) * ratio * g.efficiency / s.wheel_radius
    }

    /// Advances the engine and returns the torque on the driven wheels together.
    /// `wheel_speed` is their mean speed and `wheel_inertia` their sum.
    pub fn step(
        &mut self,
        g: &Gearbox,
        e: &Engine,
        throttle: f32,
        wheel_speed: f32,
        wheel_inertia: f32,
        dt: f32,
    ) -> f32 {
        let rpm = self.rpm();
        let throttle = if rpm > e.max_rpm || !self.running {
            0.0
        } else {
            throttle
        };
        let full = e.torque_at(rpm);
        let drag = e.drag_nm + e.drag_per_krpm_nm * rpm / 1000.0;
        let idle = if self.running {
            ((e.idle_rpm - rpm) / 120.0).clamp(0.0, 1.0) * 0.6 * full
        } else {
            0.0
        };
        let push = (throttle * full).max(idle);
        let torque = push - (1.0 - throttle) * drag * (rpm / e.idle_rpm).min(1.0);
        // The torque curve is measured behind the friction of the engine.
        self.work += f64::from((push + throttle * drag) * self.engine_speed * dt);

        let ratio = self.ratio(g);
        let mut coupling = 0.0;
        if ratio != 0.0 {
            let slip = self.engine_speed - wheel_speed * ratio;
            // Implicit, so a stiff coupling stays stable in any gear.
            let compliance = 1.0 / e.inertia + ratio * ratio / wheel_inertia;
            let stiffness = COUPLING.max(g.converter_torque_nm * COUPLING_PER_TORQUE);
            coupling = stiffness * slip / (1.0 + stiffness * dt * compliance);
            let speed = self.engine_speed * RPM / g.converter_rpm;
            let mut capacity = g.converter_torque_nm * speed * speed;
            if g.clutch_rpm > 0.0 {
                // Rolling wheels keep the clutch closed too, for engine braking.
                let fastest = self.engine_speed.max(wheel_speed * ratio) * RPM;
                let closed = (fastest - g.clutch_rpm) / (g.converter_rpm - g.clutch_rpm);
                capacity = g.converter_torque_nm * closed.clamp(0.0, 1.5);
            }
            if self.shifting > 0.0 {
                capacity *= 0.25;
            }
            coupling = coupling.clamp(-capacity, capacity);
        }
        self.engine_speed += (torque - coupling) / e.inertia * dt;
        let slowest = if self.running { 0.5 } else { 0.0 };
        self.engine_speed = self.engine_speed.max(slowest * e.idle_rpm / RPM);

        // A converter multiplies torque while the car pulls away.
        let turbine = (wheel_speed * ratio / self.engine_speed.max(1.0)).clamp(0.0, 1.0);
        let boost = if coupling > 0.0 {
            1.0 + (g.converter_multiplication - 1.0) * (1.0 - turbine / 0.85).max(0.0)
        } else {
            1.0
        };
        let efficiency = if coupling > 0.0 { g.efficiency } else { 1.0 };
        coupling * boost * ratio * efficiency
    }
}

fn ratio_of(g: &Gearbox, gear: Gear) -> f32 {
    g.final_drive
        * match gear {
            Gear::Reverse => -g.reverse,
            Gear::Neutral => 0.0,
            Gear::Forward(n) => g.forward[usize::from(n) - 1],
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_of_neutral_comes_a_gear_that_fits_the_speed() {
        let text = include_str!("../../../godot/data/vehicles/goriki_16.toml");
        let params = crate::VehicleParams::from_toml(text).unwrap();
        let (g, e) = (&params.gearbox, &params.engine);
        for mode in [ShiftMode::Manual, ShiftMode::Automatic] {
            for wheel_speed in [0.0, 5.0, 12.0, 25.0] {
                let mut p = Powertrain::new(e);
                p.mode = mode;
                p.gear = Gear::Neutral;
                p.shift_up(g, e, wheel_speed);
                let Gear::Forward(n) = p.gear else {
                    panic!("still in {:?} at {wheel_speed}", p.gear)
                };
                let rpm = |n: u8| wheel_speed * ratio_of(g, Gear::Forward(n)) * RPM;
                assert!(rpm(n) <= e.max_rpm);
                assert!(n == 1 || rpm(n - 1) > e.max_rpm);
            }
        }
    }
}
