//! A bare rigid body on simple ground, so the car can be tested without the
//! game engine. Not used by the game, which runs on Jolt.

use crate::*;
use glam::{Mat3, Quat, Vec3};

pub const DT: f32 = 1.0 / 120.0;

pub struct Rig {
    pub car: Vehicle,
    pub body: ChassisState,
    /// Ground height at x, z.
    pub ground: Box<dyn Fn(f32, f32) -> f32>,
    pub time: f32,
}

pub fn raizan() -> VehicleParams {
    VehicleParams::from_toml(include_str!("../../../godot/data/vehicles/raizan.toml")).unwrap()
}

/// What a wheel ray hits on ground of this height.
pub fn cast(ground: &dyn Fn(f32, f32) -> f32, ray: &WheelRay, grip: f32) -> Option<WheelContact> {
    let above = |t: f32| {
        let p = ray.from + ray.direction * t;
        p.y - ground(p.x, p.z)
    };
    let (mut low, mut high) = (0.0, ray.length);
    if above(high) > 0.0 {
        return None;
    }
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if above(middle) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    let point = ray.from + ray.direction * high;
    let g = |dx: f32, dz: f32| ground(point.x + dx, point.z + dz);
    let normal = Vec3::new(g(-0.1, 0.0) - g(0.1, 0.0), 0.2, g(0.0, -0.1) - g(0.0, 0.1));
    Some(WheelContact {
        point,
        normal: normal.normalize(),
        distance: high,
        grip,
    })
}

pub fn integrate(b: &mut ChassisState, out: StepOutput, mass: f32, inertia: Vec3, dt: f32) {
    b.velocity += (out.force / mass - Vec3::Y * GRAVITY) * dt;
    let r = Mat3::from_quat(b.orientation);
    let local = r.transpose() * out.torque;
    b.angular_velocity += r * (local / inertia) * dt;
    b.position += b.velocity * dt;
    let turn = Quat::from_scaled_axis(b.angular_velocity * dt);
    b.orientation = (turn * b.orientation).normalize();
    assert!(b.position.is_finite() && b.velocity.is_finite(), "blew up");
}

impl Rig {
    pub fn new(ground: impl Fn(f32, f32) -> f32 + 'static) -> Self {
        Self::of(raizan(), ground)
    }

    /// Car at rest at the origin, facing -Z, lined up with the ground.
    pub fn of(params: VehicleParams, ground: impl Fn(f32, f32) -> f32 + 'static) -> Self {
        let car = Vehicle::new(params);
        let grade = (ground(0.0, -1.0) - ground(0.0, 1.0)) / 2.0;
        let orientation = Quat::from_rotation_x(grade.atan());
        let position = Vec3::Y * ground(0.0, 0.0) + orientation * Vec3::Y * car.ride_height();
        Self {
            car,
            body: ChassisState {
                position,
                orientation,
                velocity: Vec3::ZERO,
                angular_velocity: Vec3::ZERO,
            },
            ground: Box::new(ground),
            time: 0.0,
        }
    }

    /// Straight climb; 0.2 is 20 %.
    pub fn slope(grade: f32) -> Self {
        Self::new(move |_, z| -z * grade)
    }

    pub fn with_speed(mut self, speed: f32) -> Self {
        self.body.velocity = self.body.orientation * Vec3::NEG_Z * speed;
        self
    }

    pub fn step(&mut self, controls: &Controls) {
        self.step_by(controls, DT);
    }

    pub fn step_by(&mut self, controls: &Controls, dt: f32) {
        let rays = self.car.wheel_rays(&self.body);
        let contacts = std::array::from_fn(|i| cast(&self.ground, &rays[i], 1.0));
        let out = self.car.step(dt, &self.body, &contacts, controls);
        let p = self.car.params();
        integrate(
            &mut self.body,
            out,
            p.body.mass_kg,
            p.body.inertia.diagonal(),
            dt,
        );
        self.time += dt;
    }

    pub fn run(&mut self, seconds: f32, controls: Controls) {
        for _ in 0..(seconds / DT).round() as usize {
            self.step(&controls);
        }
    }

    pub fn speed(&self) -> f32 {
        self.car.telemetry().speed
    }

    pub fn up(&self) -> f32 {
        (self.body.orientation * Vec3::Y).y
    }
}

mod tests {
    use super::*;

    const REST: Controls = Controls {
        steer: 0.0,
        throttle: 0.0,
        brake: 0.0,
        handbrake: 0.0,
        shift_up: false,
        shift_down: false,
    };

    fn gas(throttle: f32) -> Controls {
        Controls { throttle, ..REST }
    }

    fn brake(brake: f32) -> Controls {
        Controls { brake, ..REST }
    }

    #[test]
    fn rests_level_at_ride_height() {
        let mut rig = Rig::slope(0.0);
        let start = rig.body.position;
        rig.run(20.0, brake(1.0));
        assert!(
            rig.body.position.distance(start) < 0.02,
            "{}",
            rig.body.position
        );
        assert!(rig.body.velocity.length() < 1e-3);
        let load: f32 = rig.car.wheels().iter().map(|w| w.load).sum();
        assert!((load - 1950.0 * GRAVITY).abs() < 50.0, "{load}");
    }

    #[test]
    fn stays_put_on_a_steep_slope_with_the_brake_or_handbrake() {
        // The last is what Sitinjau Lauik is said to reach.
        for grade in [-0.2, 0.12, 0.2, -0.26, 0.26] {
            for hold in [
                brake(1.0),
                Controls {
                    handbrake: 1.0,
                    ..REST
                },
            ] {
                let mut rig = Rig::slope(grade);
                rig.run(3.0, hold);
                let settled = rig.body.position;
                rig.run(120.0, hold);
                let drift = rig.body.position.distance(settled);
                assert!(drift < 0.005, "moved {drift} m in 2 minutes on {grade}");
            }
        }
    }

    #[test]
    fn can_stop_on_a_climb_and_pull_away_again() {
        for grade in [0.18, 0.26] {
            let mut rig = Rig::slope(grade).with_speed(12.0);
            while rig.speed() > 0.05 {
                rig.step(&brake(0.8));
                assert!(rig.time < 5.0);
            }
            rig.run(5.0, brake(0.8));
            assert!(rig.speed().abs() < 0.01);
            let stopped = rig.body.position;
            rig.run(8.0, gas(1.0));
            assert!(
                rig.speed() > 5.0,
                "only reached {} m/s on {grade}",
                rig.speed()
            );
            assert!(rig.body.position.z < stopped.z - 15.0);
        }
    }

    #[test]
    fn acceleration_and_top_speed_suit_a_diesel_suv() {
        let mut rig = Rig::slope(0.0);
        while rig.speed() < 100.0 / 3.6 {
            rig.step(&gas(1.0));
            assert!(rig.time < 25.0, "stuck at {} m/s", rig.speed());
        }
        println!("0-100 km/h: {:.1} s", rig.time);
        assert!((8.5..15.0).contains(&rig.time), "{}", rig.time);
        rig.run(130.0, gas(1.0));
        let top = rig.speed() * 3.6;
        println!("top speed: {top:.0} km/h");
        assert!((150.0..200.0).contains(&top), "{top}");
    }

    #[test]
    fn climbing_feels_heavy() {
        let reach = |grade: f32| {
            let mut rig = Rig::slope(grade).with_speed(60.0 / 3.6);
            rig.run(40.0, gas(0.6));
            (rig.speed() * 3.6, rig.car.telemetry().gear)
        };
        let (flat, _) = reach(0.0);
        let (steep, gear) = reach(0.12);
        println!("60 % throttle: {flat:.0} km/h flat, {steep:.0} km/h on 12 % in {gear:?}");
        assert!(steep < flat * 0.6);
        assert!(steep > 25.0, "too weak to climb");
        assert!(matches!(gear, Gear::Forward(1..=3)));
    }

    #[test]
    fn automatic_does_not_hunt_between_gears_on_a_climb() {
        for grade in [0.04, 0.06, 0.08, 0.10, 0.12, 0.15] {
            for throttle in [0.4, 0.7, 1.0] {
                let mut rig = Rig::slope(grade).with_speed(14.0);
                rig.run(25.0, gas(throttle));
                let mut shifts = 0;
                let mut gear = rig.car.telemetry().gear;
                for _ in 0..(30.0 / DT) as usize {
                    rig.step(&gas(throttle));
                    let now = rig.car.telemetry().gear;
                    shifts += usize::from(now != gear);
                    gear = now;
                }
                assert!(shifts <= 2, "{shifts} shifts at {grade} with {throttle}");
            }
        }
    }

    #[test]
    fn braking_distance_is_realistic_and_straight() {
        let mut rig = Rig::slope(0.0).with_speed(100.0 / 3.6);
        // Let the wheels spin up first.
        rig.run(0.5, gas(0.2));
        let (start, v) = (rig.body.position, rig.speed());
        while rig.speed() > 0.1 {
            rig.step(&brake(1.0));
            assert!(rig.time < 10.0);
        }
        let distance = rig.body.position.distance(start) * (27.8 / v).powi(2);
        println!("100-0 km/h: {distance:.1} m");
        assert!((38.0..55.0).contains(&distance), "{distance}");
        assert!(rig.body.position.x.abs() < 0.2);
    }

    #[test]
    fn braking_moves_load_to_the_front() {
        let mut rig = Rig::slope(0.0).with_speed(25.0);
        rig.run(1.0, brake(0.4));
        let before = rig.speed();
        let axle = |rig: &Rig, i: usize| rig.car.wheels()[i].load + rig.car.wheels()[i + 1].load;
        let mut transfer = 0.0;
        for _ in 0..60 {
            rig.step(&brake(0.4));
            transfer += (axle(&rig, 0) - axle(&rig, 2)) / 2.0 / 60.0;
        }
        let deceleration = (before - rig.speed()) / 0.5;
        // Static split plus m a h / L.
        let weight = 1950.0 * GRAVITY;
        let offset = weight * (1.43 - 1.32) / 2.75 / 2.0;
        let expected = 1950.0 * deceleration * rig.car.ride_height() / 2.75;
        assert!(
            (transfer - offset - expected).abs() < 0.12 * expected,
            "{} vs {expected}",
            transfer - offset
        );
    }

    #[test]
    fn engine_braking_slows_a_descent() {
        let descend = |gear: Option<u8>| {
            let mut rig = Rig::slope(-0.08).with_speed(30.0 / 3.6);
            rig.car.set_mode(ShiftMode::Manual);
            let clicks = gear.map_or(1, |g| g - 1);
            for _ in 0..clicks {
                let shift = Controls {
                    shift_up: gear.is_some(),
                    shift_down: gear.is_none(),
                    ..REST
                };
                rig.step(&shift);
            }
            rig.run(20.0, REST);
            rig.speed() * 3.6
        };
        let (neutral, second, first) = (descend(None), descend(Some(2)), descend(Some(1)));
        println!(
            "8 % descent after 20 s: neutral {neutral:.0}, 2nd {second:.0}, 1st {first:.0} km/h"
        );
        assert!(second < neutral * 0.75);
        assert!(first < second * 0.8);
    }

    #[test]
    fn corners_hard_without_rolling_over_or_spinning() {
        let mut rig = Rig::slope(0.0).with_speed(20.0);
        let mut most: f32 = 0.0;
        let mut lean: f32 = 1.0;
        for i in 0..(12.0 / DT) as usize {
            let steer = (i as f32 * DT / 6.0).min(1.0) * 0.45;
            let throttle = ((20.0 - rig.speed()) * 0.5).clamp(0.0, 1.0);
            rig.step(&Controls {
                steer,
                throttle,
                ..REST
            });
            let b = &rig.body;
            most = most.max(b.angular_velocity.y.abs() * b.velocity.length());
            lean = lean.min(rig.up());
            let drift = b.velocity.normalize().dot(b.orientation * Vec3::NEG_Z);
            assert!(drift > 0.94, "sliding sideways");
        }
        println!(
            "cornering limit {:.2} g, lean {:.1} deg",
            most / GRAVITY,
            lean.acos().to_degrees()
        );
        assert!((0.6..1.0).contains(&(most / GRAVITY)), "{}", most / GRAVITY);
        assert!(lean.acos().to_degrees() < 8.0);
    }

    #[test]
    fn steers_right_for_positive_input() {
        let mut rig = Rig::slope(0.0).with_speed(8.0);
        rig.run(2.0, Controls { steer: 0.3, ..REST });
        assert!(rig.body.position.x > 1.0);
        assert!((rig.body.orientation * Vec3::NEG_Z).x > 0.1);
    }

    #[test]
    fn sudden_keyboard_swerve_at_speed_is_survivable() {
        for kmh in [60.0, 90.0, 120.0] {
            let mut rig = Rig::slope(0.0).with_speed(kmh / 3.6);
            let mut filter = ControlFilter::default();
            for i in 0..(6.0 / DT) as usize {
                let t = i as f32 * DT;
                let keys = if t < 1.0 {
                    0.0
                } else if t < 2.2 {
                    1.0
                } else if t < 3.4 {
                    -1.0
                } else {
                    0.0
                };
                let input = DriverInput {
                    steering: Steering::Keys(keys),
                    throttle: 0.3,
                    ..DriverInput::default()
                };
                let c = filter.update(&input, rig.speed(), 2.75, rig.car.max_steer(), DT);
                rig.step(&c);
                assert!(rig.up() > 0.95, "tipping at {kmh} km/h");
            }
            let b = &rig.body;
            assert!(
                b.angular_velocity.y.abs() < 0.05,
                "still turning at {kmh} km/h"
            );
            let slide = b.velocity.normalize().dot(b.orientation * Vec3::X).abs();
            assert!(slide < 0.05, "sliding at {kmh} km/h");
        }
    }

    /// Litres per hour and per 100 km while keeping a speed.
    fn consumption(speed: f32) -> (f32, f32) {
        let mut rig = Rig::slope(0.0).with_speed(speed);
        let mut push = 0.2;
        let mut before = 0.0;
        for i in 0..120 * 40 {
            if i == 120 * 10 {
                before = rig.car.telemetry().fuel_l;
            }
            push = (push + (speed - rig.speed()) * 0.004).clamp(0.0, 1.0);
            let hold = push + (speed - rig.speed()) * 0.3;
            rig.step(&gas(if speed > 0.0 {
                hold.clamp(0.0, 1.0)
            } else {
                0.0
            }));
        }
        let per_hour = (before - rig.car.telemetry().fuel_l) * 120.0;
        (per_hour, per_hour / (speed * 3.6) * 100.0)
    }

    #[test]
    fn uses_as_much_fuel_as_a_diesel_suv() {
        let (idle, _) = consumption(0.0);
        let (_, town) = consumption(60.0 / 3.6);
        let (_, highway) = consumption(100.0 / 3.6);
        println!("{idle:.2} l/h, {town:.1} and {highway:.1} l/100 km");
        assert!((0.4..1.2).contains(&idle), "{idle} l/h");
        assert!((5.0..9.5).contains(&town), "{town} l/100 km");
        assert!((7.0..12.0).contains(&highway), "{highway} l/100 km");
    }

    #[test]
    fn stops_without_fuel_and_starts_again_with_some() {
        let mut rig = Rig::slope(0.0).with_speed(15.0);
        rig.car.fuel_l = 0.0;
        rig.run(130.0, gas(1.0));
        assert!(rig.speed().abs() < 0.3, "{}", rig.speed());
        assert!(rig.car.telemetry().rpm < 50.0);
        assert_eq!(rig.car.refuel(500.0), 80.0);
        rig.run(10.0, gas(1.0));
        assert!(rig.speed() > 10.0, "{}", rig.speed());
    }

    #[test]
    fn reverse_needs_a_standstill() {
        let back = Controls {
            shift_down: true,
            ..REST
        };
        let mut rig = Rig::slope(0.0).with_speed(15.0);
        rig.run(0.5, REST);
        rig.step(&back);
        assert_ne!(rig.car.telemetry().gear, Gear::Reverse);
        while rig.speed() > 0.05 {
            rig.step(&brake(1.0));
        }
        rig.step(&back);
        assert_eq!(rig.car.telemetry().gear, Gear::Reverse);
        rig.run(4.0, gas(0.4));
        assert!(rig.speed() < -1.5, "{}", rig.speed());
    }

    #[test]
    fn result_barely_depends_on_the_step_and_is_repeatable() {
        let drive = |hz: f32| {
            let mut rig = Rig::new(|x, z| 0.05 * (z * 0.4).sin() + 0.03 * (x * 0.7).cos());
            for _ in 0..(10.0 * hz) as usize {
                rig.step_by(
                    &Controls {
                        steer: 0.05,
                        throttle: 0.6,
                        ..REST
                    },
                    1.0 / hz,
                );
            }
            rig.body.position
        };
        assert_eq!(drive(120.0), drive(120.0));
        let (a, b) = (drive(120.0), drive(240.0));
        assert!(a.distance(b) < 0.03 * a.length(), "{a} vs {b}");
        assert!(drive(60.0).is_finite());
    }

    #[test]
    fn moving_the_origin_changes_nothing_but_the_position() {
        let ground = |x: f32, z: f32| 0.04 * (z * 0.5).sin() + 0.02 * (x * 0.9).cos();
        let shift = Vec3::new(-512.0, 0.0, 1024.0);
        let controls = Controls {
            steer: 0.04,
            throttle: 0.5,
            ..REST
        };
        let mut still = Rig::new(ground);
        let mut moved = Rig::new(ground);
        still.run(6.0, controls);
        moved.run(6.0, controls);
        moved.body.position += shift;
        moved.ground = Box::new(move |x, z| ground(x - shift.x, z - shift.z));
        for step in 0..240 {
            still.step(&controls);
            moved.step(&controls);
            let gap = (moved.body.position - shift).distance(still.body.position);
            assert!(gap < 5e-3, "{gap} m apart after {step} steps");
            for (a, b) in still.car.wheels().iter().zip(moved.car.wheels()) {
                assert!((a.compression - b.compression).abs() < 1e-3);
            }
        }
    }
}
