//! Every motorcycle data file on the test bench.

use crate::testkit::{cast, integrate};
use crate::*;
use glam::{Quat, Vec3};
use std::ops::Range;

/// The game runs at this rate.
const DT: f32 = 1.0 / 60.0;

const REST: Controls = Controls {
    steer: 0.0,
    throttle: 0.0,
    brake: 0.0,
    handbrake: 0.0,
    shift_up: false,
    shift_down: false,
};

struct Rig {
    bike: Bike,
    body: ChassisState,
    ground: Box<dyn Fn(f32, f32) -> f32>,
    grip: f32,
    time: f32,
}

impl Rig {
    /// Bike at rest at the origin, facing -Z, lined up with the ground.
    fn new(params: BikeParams, ground: impl Fn(f32, f32) -> f32 + 'static) -> Self {
        let bike = Bike::new(params);
        let grade = (ground(0.0, -1.0) - ground(0.0, 1.0)) / 2.0;
        let orientation = Quat::from_rotation_x(grade.atan());
        let position = Vec3::Y * ground(0.0, 0.0) + orientation * Vec3::Y * bike.ride_height();
        Self {
            bike,
            body: ChassisState {
                position,
                orientation,
                velocity: Vec3::ZERO,
                angular_velocity: Vec3::ZERO,
            },
            ground: Box::new(ground),
            grip: 1.0,
            time: 0.0,
        }
    }

    fn with_speed(mut self, kmh: f32) -> Self {
        self.body.velocity = self.forward() * kmh / 3.6;
        // Let the wheels spin up and the gearbox find its gear.
        self.run(3.0, gas(0.15));
        self.body.velocity = self.forward() * kmh / 3.6;
        self
    }

    fn step(&mut self, controls: &Controls) {
        self.step_by(controls, DT);
    }

    fn step_by(&mut self, controls: &Controls, dt: f32) {
        let rays = self.bike.wheel_rays(&self.body);
        let contacts = std::array::from_fn(|i| cast(&self.ground, &rays[i], self.grip));
        let out = self.bike.step(dt, &self.body, &contacts, controls);
        let body = &self.bike.params().body;
        let (mass, inertia) = (body.mass_kg, body.inertia.diagonal());
        integrate(&mut self.body, out, mass, inertia, dt);
        self.time += dt;
        assert!(self.up().y > 0.6, "{} fell over", self.name());
    }

    fn run(&mut self, seconds: f32, controls: Controls) {
        for _ in 0..(seconds / DT).round() as usize {
            self.step(&controls);
        }
    }

    /// One step with a rider who keeps the speed.
    fn cruise(&mut self, kmh: f32, steer: f32) {
        let push = 0.15 + (kmh / 3.6 - self.speed()) * 0.4;
        self.step(&Controls {
            steer,
            throttle: push.clamp(0.0, 1.0),
            ..REST
        });
    }

    fn name(&self) -> &str {
        &self.bike.params().name
    }

    fn speed(&self) -> f32 {
        self.bike.telemetry().speed
    }

    fn kmh(&self) -> f32 {
        self.speed() * 3.6
    }

    fn up(&self) -> Vec3 {
        self.body.orientation * Vec3::Y
    }

    fn forward(&self) -> Vec3 {
        self.body.orientation * Vec3::NEG_Z
    }

    fn lean(&self) -> f32 {
        self.bike.lean().to_degrees()
    }

    /// Nose up, in degrees from level.
    fn pitch(&self) -> f32 {
        self.forward().y.asin().to_degrees()
    }

    /// Steering input for a curve of this radius, positive to the right.
    fn steer_for(&self, radius: f32) -> f32 {
        let wheelbase = self.bike.params().geometry.wheelbase();
        (wheelbase / radius).atan() / self.bike.max_steer()
    }
}

struct Class {
    file: &'static str,
    text: &'static str,
    /// Seconds to 60 km/h.
    sprint: Range<f32>,
    /// km/h.
    top: Range<f32>,
    /// Metres from 60 km/h.
    stop: Range<f32>,
    /// Steepest lean in degrees.
    lean: Range<f32>,
}

macro_rules! class {
    ($file:literal, $sprint:expr, $top:expr, $stop:expr, $lean:expr) => {
        Class {
            file: $file,
            text: include_str!(concat!("../../../godot/data/vehicles/", $file, ".toml")),
            sprint: $sprint,
            top: $top,
            stop: $stop,
            lean: $lean,
        }
    };
}

fn stable() -> Vec<Class> {
    vec![
        class!("suzume_125", 5.5..11.0, 90.0..115.0, 13.0..24.0, 35.0..39.0),
        class!(
            "raiko_250rr",
            2.5..4.5,
            165.0..200.0,
            12.0..20.0,
            42.0..46.0
        ),
        class!(
            "ryujin_1000rr",
            1.8..3.4,
            270.0..320.0,
            12.0..20.0,
            42.0..46.0
        ),
    ]
}

impl Class {
    fn params(&self) -> BikeParams {
        BikeParams::from_toml(self.text).unwrap_or_else(|e| panic!("{}: {e}", self.file))
    }

    fn on(&self, grade: f32) -> Rig {
        Rig::new(self.params(), move |_, z| -z * grade)
    }
}

fn gas(throttle: f32) -> Controls {
    Controls { throttle, ..REST }
}

fn brake(brake: f32) -> Controls {
    Controls { brake, ..REST }
}

#[test]
fn geometry_matches_the_outer_size() {
    for c in stable() {
        let p = c.params();
        let size = p.size.expect("bikes have a size");
        let g = &p.geometry;
        let wheels = g.wheelbase() + g.wheel_radius_m[0] + g.wheel_radius_m[1];
        assert!(wheels < size.length_m + 0.03, "{}: {wheels}", c.file);
        // Neither end of the collision box may scrape at the steepest lean.
        let ride = Bike::new(p.clone()).ride_height();
        let [width, height, _] = p.body.box_size_m;
        let clearance = ride + p.body.box_center_m[1] - height / 2.0;
        let (sin, cos) = p.rider.max_lean_deg.to_radians().sin_cos();
        let corner = clearance * cos - width / 2.0 * sin;
        assert!(corner > 0.08, "{}: {corner}", c.file);
        assert!(p.rider.mass_kg < p.body.mass_kg / 2.0);
    }
}

#[test]
fn stands_still_with_a_foot_down() {
    for c in stable() {
        let mut rig = c.on(0.0);
        let start = rig.body.position;
        rig.run(30.0, REST);
        let moved = rig.body.position.distance(start);
        assert!(moved < 0.03, "{} moved {moved}", c.file);
        assert!(rig.body.velocity.length() < 2e-3);
        assert!(rig.lean().abs() < 0.1);
        assert_eq!(rig.bike.foot_down(), 1.0);
        let (rpm, idle) = (rig.bike.telemetry().rpm, c.params().engine.idle_rpm);
        assert!((rpm / idle - 1.0).abs() < 0.12, "{}: {rpm} rpm", c.file);
        let load: f32 = rig.bike.wheels().iter().map(|w| w.load).sum();
        assert!((load / (c.params().body.mass_kg * GRAVITY) - 1.0).abs() < 0.01);
    }
}

#[test]
fn holds_on_slopes_in_every_direction() {
    for c in stable() {
        for hold in [
            brake(1.0),
            Controls {
                handbrake: 1.0,
                ..REST
            },
        ] {
            for (along, across) in [(0.2, 0.0), (-0.2, 0.0), (0.0, 0.08), (0.1, -0.06)] {
                let ground = move |x: f32, z: f32| -z * along + x * across;
                let mut rig = Rig::new(c.params(), ground);
                rig.run(4.0, hold);
                let settled = rig.body.position;
                rig.run(30.0, hold);
                let drift = rig.body.position.distance(settled);
                assert!(drift < 0.01, "{}: {drift} on {along}", c.file);
            }
        }
    }
}

/// Prints the table for docs/VEHICLES.md with `--nocapture`.
#[test]
fn measured_figures_suit_the_class() {
    println!("| file | 0-60 s | 0-100 s | top km/h | 60-0 m | lean deg |");
    let mut wrong = Vec::new();
    for c in stable() {
        let sprint = sprint(&c, 60.0).expect("reaches 60 km/h");
        let hundred = self::sprint(&c, 100.0).map_or("-".into(), |s| format!("{s:.1}"));
        let (top, stop, lean) = (top_speed(&c), stop(&c), steepest(&c));
        println!(
            "| {} | {sprint:.1} | {hundred} | {top:.0} | {stop:.1} | {lean:.0} |",
            c.file
        );
        for (what, value, range) in [
            ("sprint", sprint, &c.sprint),
            ("top", top, &c.top),
            ("stop", stop, &c.stop),
            ("lean", lean, &c.lean),
        ] {
            if !range.contains(&value) {
                wrong.push(format!("{} {what} {value} not in {range:?}", c.file));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn sprint(c: &Class, kmh: f32) -> Option<f32> {
    let mut rig = c.on(0.0);
    rig.run(1.0, REST);
    let start = rig.time;
    while rig.kmh() < kmh {
        rig.step(&gas(1.0));
        assert!(rig.pitch() < 12.0, "{} loops", c.file);
        if rig.time > 60.0 {
            return None;
        }
    }
    Some(rig.time - start)
}

fn top_speed(c: &Class) -> f32 {
    let mut rig = c.on(0.0).with_speed(60.0);
    rig.run(150.0, gas(1.0));
    rig.kmh()
}

fn stop(c: &Class) -> f32 {
    let mut rig = c.on(0.0).with_speed(60.0);
    let (start, v) = (rig.body.position, rig.body.velocity.length() * 3.6);
    while rig.speed() > 0.1 {
        rig.step(&brake(1.0));
        assert!(rig.pitch() > -12.0, "{} goes over the bars", c.file);
        assert!(rig.time < 20.0, "{} does not stop", c.file);
    }
    assert!(rig.body.position.x.abs() < 0.2, "{} pulls aside", c.file);
    let distance = rig.body.position.distance(start) * (60.0 / v).powi(2);
    rig.run(2.0, brake(1.0));
    assert!(rig.pitch().abs() < 1.0 && rig.lean().abs() < 1.0);
    distance
}

fn steepest(c: &Class) -> f32 {
    let mut rig = c.on(0.0).with_speed(60.0);
    let mut most = 0.0f32;
    for i in 0..600 {
        rig.cruise(60.0, i as f32 / 600.0);
        most = most.max(rig.lean());
    }
    most
}

#[test]
fn steady_turn_has_the_wanted_radius_and_the_balanced_lean() {
    for c in stable() {
        for (kmh, radius) in [
            (12.0, 8.0),
            (12.0, -8.0),
            (25.0, 18.0),
            (40.0, 40.0),
            (40.0, -28.0),
            (60.0, 80.0),
            (80.0, -120.0),
        ] {
            let mut rig = c.on(0.0).with_speed(kmh);
            let steer = rig.steer_for(radius);
            for _ in 0..(6.0 / DT) as usize {
                rig.cruise(kmh, steer);
            }
            let n = (4.0 / DT) as usize;
            let (mut turn, mut speed, mut lean, mut help) = (0.0, 0.0, 0.0, 0.0f32);
            for _ in 0..n {
                rig.cruise(kmh, steer);
                turn -= rig.body.angular_velocity.y / n as f32;
                speed += rig.body.velocity.length() / n as f32;
                lean += rig.bike.lean() / n as f32;
                help = help.max(rig.bike.help[0].abs().max(rig.bike.help[1].abs()));
            }
            let real = speed / turn;
            let what = format!("{} at {kmh} on {radius} m", c.file);
            assert!((real / radius - 1.0).abs() < 0.05, "{what}: {real} m");
            let expected = speed * speed / (GRAVITY * radius);
            assert!(
                (lean.tan() - expected).abs() < 0.03 + 0.05 * expected.abs(),
                "{what}: lean {} but {expected}",
                lean.tan()
            );
            // The tyres carry it; the rider hardly has to.
            let weight = c.params().body.mass_kg * GRAVITY * rig.bike.ride_height();
            assert!(help < 0.08 * weight, "{what}: {help} of {weight} Nm");
        }
    }
}

#[test]
fn steers_right_and_leans_right_for_positive_input() {
    for c in stable() {
        let mut rig = c.on(0.0).with_speed(30.0);
        for _ in 0..180 {
            rig.cruise(30.0, 0.15);
        }
        assert!(rig.lean() > 5.0, "{}: {}", c.file, rig.lean());
        assert!(rig.body.position.x > 1.0);
        assert!(rig.body.angular_velocity.y < -0.1);
        assert_eq!(rig.bike.foot_down(), 0.0);
    }
}

#[test]
fn slalom_on_the_keyboard_is_smooth() {
    for c in stable() {
        for kmh in [30.0, 60.0] {
            let mut rig = c.on(0.0).with_speed(kmh);
            let mut filter = ControlFilter::default();
            let wheelbase = c.params().geometry.wheelbase();
            let (mut left, mut right, mut jerk) = (0.0f32, 0.0f32, 0.0f32);
            let mut before = 0.0;
            for i in 0..(12.0 / DT) as usize {
                let side = if ((i as f32 * DT / 1.5) as usize).is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
                let input = DriverInput {
                    steering: Steering::Keys(side),
                    throttle: if rig.kmh() < kmh { 0.6 } else { 0.0 },
                    ..DriverInput::default()
                };
                let steps = filter.update(&input, rig.speed(), wheelbase, rig.bike.max_steer(), DT);
                rig.step(&steps);
                left = left.min(rig.lean());
                right = right.max(rig.lean());
                let rate = rig.body.angular_velocity.dot(rig.forward()).to_degrees();
                jerk = jerk.max((rate - before).abs() / DT);
                before = rate;
            }
            assert!(left < -12.0 && right > 12.0, "{}: {left} {right}", c.file);
            assert!(jerk < 900.0, "{} at {kmh}: {jerk} deg/s2", c.file);
        }
    }
}

#[test]
fn changes_lane_at_80() {
    for c in stable() {
        let mut rig = c.on(0.0).with_speed(80.0);
        let bend = rig.steer_for(110.0);
        for i in 0..(9.0 / DT) as usize {
            let steer = match i as f32 * DT {
                t if t < 1.2 => bend,
                t if t < 2.4 => -bend,
                _ => 0.0,
            };
            rig.cruise(80.0, steer);
        }
        let aside = rig.body.position.x;
        assert!((2.0..8.0).contains(&aside), "{}: {aside} m", c.file);
        assert!(rig.lean().abs() < 0.5, "{} still leans", c.file);
        assert!(rig.body.angular_velocity.length() < 0.02, "{}", c.file);
        assert!(rig.forward().x.abs() < 0.06, "{}", c.file);
    }
}

#[test]
fn sudden_full_steering_never_throws_it() {
    for c in stable() {
        for grip in [1.0, 0.6] {
            for kmh in [10.0, 40.0, 90.0] {
                let mut rig = c.on(0.0).with_speed(kmh);
                rig.grip = grip;
                for i in 0..(10.0 / DT) as usize {
                    let steer = match i as f32 * DT {
                        t if t < 2.0 => 1.0,
                        t if t < 4.0 => -1.0,
                        _ => 0.0,
                    };
                    rig.cruise(kmh, steer);
                    let v = rig.body.velocity;
                    let straight = v.normalize().dot(rig.forward());
                    assert!(straight > 0.9, "{} slides at {kmh} on {grip}", c.file);
                }
                assert!(rig.lean().abs() < 0.5, "{}: {}", c.file, rig.lean());
                assert!(rig.body.angular_velocity.length() < 0.03, "{}", c.file);
            }
        }
    }
}

#[test]
fn starts_on_a_climb() {
    for c in stable() {
        for grade in [0.1, 0.2] {
            let mut rig = c.on(grade);
            rig.run(2.0, brake(1.0));
            let start = rig.body.position;
            let mut back = 0.0f32;
            for _ in 0..(8.0 / DT) as usize {
                rig.step(&gas(1.0));
                back = back.max(rig.body.position.z - start.z);
            }
            assert!(back < 0.4, "{} rolls back {back} m", c.file);
            assert!(rig.speed() > 4.0, "{}: {} m/s", c.file, rig.speed());
        }
    }
}

#[test]
fn engine_holds_back_on_a_descent() {
    for c in stable() {
        let mut rig = c.on(-0.1).with_speed(30.0);
        rig.run(20.0, REST);
        let coasting = rig.kmh();
        assert!(coasting < 70.0, "{}: {coasting} km/h", c.file);
        rig.run(20.0, brake(0.25));
        assert!(rig.kmh() < 5.0, "{}: {} km/h", c.file, rig.kmh());
    }
}

#[test]
fn wet_road_runs_wide_but_stays_up() {
    for c in stable() {
        let corner = |grip: f32| {
            let mut rig = c.on(0.0).with_speed(60.0);
            rig.grip = grip;
            let steer = rig.steer_for(35.0);
            for _ in 0..(6.0 / DT) as usize {
                rig.cruise(60.0, steer);
            }
            let radius = rig.body.velocity.length() / rig.body.angular_velocity.y.abs();
            (radius, rig.lean())
        };
        let ((dry, steep), (wet, shallow)) = (corner(1.0), corner(0.5));
        assert!(wet > dry * 1.25, "{}: {dry} m and {wet} m", c.file);
        assert!(shallow < steep - 6.0, "{}: {steep} and {shallow}", c.file);

        let mut rig = c.on(0.0).with_speed(60.0);
        rig.grip = 0.5;
        let start = rig.body.position;
        while rig.speed() > 0.1 {
            rig.step(&brake(1.0));
            assert!(rig.time < 20.0);
        }
        let distance = rig.body.position.distance(start);
        assert!((20.0..45.0).contains(&distance), "{}: {distance}", c.file);
    }
}

#[test]
fn hard_braking_in_a_turn_stays_on_the_wheels() {
    for c in stable() {
        for grip in [1.0, 0.6] {
            let mut rig = c.on(0.0).with_speed(60.0);
            rig.grip = grip;
            let steer = rig.steer_for(45.0);
            for _ in 0..120 {
                rig.cruise(60.0, steer);
            }
            while rig.speed() > 0.2 {
                rig.step(&Controls {
                    steer,
                    brake: 1.0,
                    handbrake: 1.0,
                    ..REST
                });
                assert!(rig.time < 20.0);
                let v = rig.body.velocity;
                let straight = v.normalize().dot(rig.forward());
                assert!(rig.speed() < 2.0 || straight > 0.85, "{} spins", c.file);
            }
            rig.run(1.5, brake(1.0));
            assert!(rig.lean().abs() < 2.0, "{}: {}", c.file, rig.lean());
        }
    }
}

#[test]
fn rides_over_bumps_and_a_crest() {
    for c in stable() {
        let rough = |x: f32, z: f32| 0.03 * (z * 1.1).sin() + 0.02 * (x * 0.8 + z * 0.3).cos();
        let mut rig = Rig::new(c.params(), rough).with_speed(50.0);
        for _ in 0..(15.0 / DT) as usize {
            rig.cruise(50.0, 0.02);
            assert!(rig.pitch().abs() < 12.0, "{}: {}", c.file, rig.pitch());
        }
        // A ramp that ends: both wheels leave the ground.
        let ramp = |_: f32, z: f32| {
            let s = -z - 110.0;
            if (0.0..8.0).contains(&s) {
                0.12 * s
            } else {
                0.0
            }
        };
        let mut rig = Rig::new(c.params(), ramp).with_speed(60.0);
        let mut flying = 0;
        for _ in 0..(8.0 / DT) as usize {
            rig.cruise(60.0, 0.0);
            flying += usize::from(rig.bike.wheels().iter().all(|w| !w.grounded));
            assert!(rig.pitch().abs() < 25.0, "{}: {}", c.file, rig.pitch());
        }
        assert!(flying > 10, "{} did not jump: {flying}", c.file);
        assert!(rig.lean().abs() < 0.5 && rig.pitch().abs() < 2.0);
        assert!((rig.kmh() - 60.0).abs() < 8.0, "{}: {}", c.file, rig.kmh());
    }
}

#[test]
fn walks_backwards() {
    for c in stable() {
        let mut rig = c.on(0.0);
        rig.run(1.0, REST);
        rig.step(&Controls {
            shift_down: true,
            ..REST
        });
        assert_eq!(rig.bike.telemetry().gear, Gear::Reverse);
        rig.run(4.0, gas(1.0));
        let speed = rig.speed();
        assert!((-1.0..-0.5).contains(&speed), "{}: {speed}", c.file);
        assert!(rig.bike.foot_down() > 0.8);
        // Not while riding.
        let mut rig = c.on(0.0).with_speed(30.0);
        rig.step(&Controls {
            shift_down: true,
            ..REST
        });
        assert_ne!(rig.bike.telemetry().gear, Gear::Reverse);
    }
}

#[test]
fn does_not_hunt_between_gears() {
    for c in stable() {
        for grade in [0.0, 0.05, 0.1] {
            for throttle in [0.3, 0.6, 1.0] {
                let mut rig = c.on(grade).with_speed(30.0);
                rig.run(40.0, gas(throttle));
                let (mut shifts, mut gear) = (0, rig.bike.telemetry().gear);
                for _ in 0..(20.0 / DT) as usize {
                    rig.step(&gas(throttle));
                    let now = rig.bike.telemetry().gear;
                    shifts += usize::from(now != gear);
                    gear = now;
                }
                let name = c.file;
                assert!(shifts <= 2, "{name}: {shifts} at {grade} with {throttle}");
            }
        }
    }
}

#[test]
fn uses_a_likely_amount_of_fuel() {
    for (c, range) in stable().iter().zip([1.2..2.8, 2.5..5.5, 3.5..7.5]) {
        let mut rig = c.on(0.0).with_speed(60.0);
        let (start, before) = (rig.body.position, rig.bike.telemetry().fuel_l);
        for _ in 0..(60.0 / DT) as usize {
            rig.cruise(60.0, 0.0);
        }
        let km = rig.body.position.distance(start) / 1000.0;
        let used = (before - rig.bike.telemetry().fuel_l) / km * 100.0;
        println!("{}: {used:.1} l/100 km at 60 km/h", c.file);
        assert!(range.contains(&used), "{}: {used}", c.file);
        rig.bike.fuel_l = 0.0;
        rig.run(200.0, gas(1.0));
        assert!(rig.speed().abs() < 0.3, "{} runs on nothing", c.file);
        assert!(rig.bike.refuel(500.0) > 1.0);
        rig.run(10.0, gas(1.0));
        assert!(rig.speed() > 8.0);
    }
}

#[test]
fn game_step_agrees_with_a_finer_one() {
    for c in stable() {
        let drive = |hz: f32| {
            let ground = |x: f32, z: f32| 0.02 * (z * 0.5).sin() + 0.02 * (x * 0.5).cos();
            let mut rig = Rig::new(c.params(), ground);
            for i in 0..(12.0 * hz) as usize {
                let controls = Controls {
                    steer: 0.05 * (i as f32 / hz * 0.7).sin(),
                    throttle: 0.4,
                    ..REST
                };
                rig.step_by(&controls, 1.0 / hz);
            }
            rig.body.position
        };
        let (game, fine) = (drive(60.0), drive(120.0));
        assert_eq!(game, drive(60.0));
        let gap = game.distance(fine);
        assert!(gap < 0.04 * fine.length(), "{}: {game} vs {fine}", c.file);
    }
}

#[test]
fn silly_input_does_no_harm() {
    let bad = [f32::NAN, f32::INFINITY, -1e9, 1e9, 0.0, 1.0, -1.0];
    for c in stable() {
        let mut rig = c.on(0.0).with_speed(50.0);
        for i in 0..2000usize {
            rig.step(&Controls {
                steer: bad[i % 7],
                throttle: bad[i / 7 % 7],
                brake: bad[i / 49 % 7],
                handbrake: bad[i / 3 % 7],
                shift_up: i % 5 == 0,
                shift_down: i % 3 == 0,
            });
            let force = rig.bike.wheels().map(|w| w.load + w.force[0] + w.steer);
            assert!(force.iter().all(|f| f.is_finite()), "{}", c.file);
            assert!(rig.bike.telemetry().rpm.is_finite());
        }
    }
}

#[test]
fn rights_itself_after_a_knock() {
    for c in stable() {
        for kmh in [0.0, 50.0] {
            let mut rig = c.on(0.0);
            if kmh > 0.0 {
                rig = rig.with_speed(kmh);
            }
            rig.body.angular_velocity += rig.forward() * 2.0;
            rig.body.velocity.x += 1.0;
            rig.run(4.0, gas(if kmh > 0.0 { 0.2 } else { 0.0 }));
            assert!(rig.lean().abs() < 0.5, "{}: {}", c.file, rig.lean());
        }
    }
}

#[test]
fn stays_calm_at_top_speed_and_on_a_sloping_lane() {
    for c in stable() {
        let mut rig = c.on(0.0).with_speed(60.0);
        rig.run(80.0, gas(1.0));
        let top = rig.kmh();
        for i in 0..(8.0 / DT) as usize {
            let steer = match i as f32 * DT {
                t if t < 1.0 => 0.5,
                t if t < 2.0 => -0.5,
                _ => 0.0,
            };
            rig.cruise(top * 0.95, steer);
        }
        assert!(rig.lean().abs() < 0.5, "{}: {}", c.file, rig.lean());
        assert!(rig.body.angular_velocity.length() < 0.02, "{}", c.file);

        let mut rig = Rig::new(c.params(), |x, _| x * 0.05).with_speed(50.0);
        let start = rig.body.position;
        for _ in 0..(12.0 / DT) as usize {
            rig.cruise(50.0, 0.0);
        }
        let aside = (rig.body.position.x - start.x).abs();
        assert!(aside < 2.0, "{} drifts {aside} m", c.file);
    }
}
