//! Every four-wheeled data file on the test bench.

use crate::testkit::Rig;
use crate::*;
use glam::Vec3;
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

/// What suits the class.
struct Class {
    file: &'static str,
    text: &'static str,
    /// Seconds from 0 to 100 km/h, to 80 for the heavy ones, or to 60 for a
    /// truck that hardly goes faster.
    sprint: Range<f32>,
    /// km/h.
    top: Range<f32>,
    /// Metres from the same speed.
    stop: Range<f32>,
    /// Sideways, in g.
    corner: Range<f32>,
}

macro_rules! class {
    ($file:literal, $sprint:expr, $top:expr, $stop:expr, $corner:expr) => {
        Class {
            file: $file,
            text: include_str!(concat!("../../../godot/data/vehicles/", $file, ".toml")),
            sprint: $sprint,
            top: $top,
            stop: $stop,
            corner: $corner,
        }
    };
}

fn fleet() -> Vec<Class> {
    vec![
        class!("raizan", 8.5..15.0, 150.0..200.0, 38.0..55.0, 0.6..1.0),
        class!("akari_7", 10.0..15.0, 150.0..185.0, 38.0..50.0, 0.6..1.0),
        class!("kazeno", 8.5..11.5, 185.0..220.0, 37.0..48.0, 0.65..1.0),
        class!("akatsuki_rs", 7.0..9.5, 195.0..235.0, 34.0..46.0, 0.75..1.1),
        class!(
            "yamaneko_trail",
            7.0..10.5,
            155.0..200.0,
            40.0..56.0,
            0.55..1.0
        ),
        class!(
            "tanuki_1500",
            17.0..28.0,
            115.0..145.0,
            42.0..70.0,
            0.5..0.95
        ),
        class!("hakobi", 13.0..20.0, 140.0..170.0, 42.0..60.0, 0.5..0.95),
        class!("ryusei_gt", 4.0..6.0, 245.0..310.0, 32.0..42.0, 0.85..1.2),
        class!("emperion", 5.5..8.0, 215.0..245.0, 36.0..47.0, 0.65..1.05),
        class!(
            "tenryu_liner",
            17.0..32.0,
            95.0..125.0,
            30.0..50.0,
            0.35..0.85
        ),
        class!("daitetsu_26", 15.0..30.0, 70.0..90.0, 17.0..30.0, 0.3..0.8),
        class!("goriki_16", 18.0..34.0, 80.0..105.0, 22.0..40.0, 0.35..0.85),
        class!("goriki_6", 13.0..28.0, 85.0..105.0, 30.0..50.0, 0.35..0.85),
    ]
}

impl Class {
    fn params(&self) -> VehicleParams {
        VehicleParams::from_toml(self.text).unwrap_or_else(|e| panic!("{}: {e}", self.file))
    }

    fn on(&self, grade: f32) -> Rig {
        Rig::of(self.params(), move |_, z| -z * grade)
    }

    fn heavy(&self) -> bool {
        self.params().body.mass_kg > 5000.0
    }

    /// The speed for sprints and stops, in m/s.
    fn pace(&self) -> f32 {
        if self.params().body.mass_kg > 14000.0 {
            60.0 / 3.6
        } else if self.heavy() {
            80.0 / 3.6
        } else {
            100.0 / 3.6
        }
    }
}

fn gas(throttle: f32) -> Controls {
    Controls { throttle, ..REST }
}

fn brake(brake: f32) -> Controls {
    Controls { brake, ..REST }
}

fn run(rig: &mut Rig, seconds: f32, controls: Controls) {
    for _ in 0..(seconds / DT).round() as usize {
        rig.step_by(&controls, DT);
    }
}

#[test]
fn geometry_matches_the_outer_size() {
    for c in fleet() {
        let p = c.params();
        let name = c.file;
        let size = p.size.unwrap_or_else(|| panic!("{name} has no size"));
        let g = &p.geometry;
        let [w, h, l] = p.body.box_size_m;
        assert!(w <= size.width_m + 0.03 && h < size.height_m && l <= size.length_m);
        assert!(g.track_m + g.wheel_width_m <= size.width_m + 0.06, "{name}");
        // The wheels must stay between the bumpers.
        let middle = p.body.box_center_m[2];
        let (nose, tail) = (middle - size.length_m / 2.0, middle + size.length_m / 2.0);
        assert!(nose < -g.front_axle_m - g.wheel_radius_m, "{name}: {nose}");
        assert!(tail > g.rear_axle_m + g.wheel_radius_m, "{name}: {tail}");
        let ride = Vehicle::new(p.clone()).ride_height();
        let roof = ride + p.body.box_center_m[1] + h / 2.0;
        assert!(roof < size.height_m, "{name}: box up to {roof}");
        let clearance = ride + p.body.box_center_m[1] - h / 2.0;
        assert!(clearance > 0.2, "{name}: box down to {clearance}");
        assert!(!p.real_life.is_empty());
    }
}

#[test]
fn rests_and_holds_on_slopes() {
    for c in fleet() {
        for grade in [0.0, -0.2, 0.2] {
            for hold in [
                brake(1.0),
                Controls {
                    handbrake: 1.0,
                    ..REST
                },
            ] {
                let mut rig = c.on(grade);
                run(&mut rig, 5.0, hold);
                let settled = rig.body.position;
                run(&mut rig, 30.0, hold);
                let drift = rig.body.position.distance(settled);
                assert!(drift < 0.005, "{} moved {drift} m on {grade}", c.file);
                assert!(rig.body.velocity.length() < 2e-3, "{} shakes", c.file);
            }
        }
    }
}

#[test]
fn pulls_away_on_a_climb() {
    for c in fleet() {
        for grade in [0.12, 0.2] {
            let mut rig = c.on(grade);
            run(&mut rig, 2.0, brake(1.0));
            let start = rig.body.position;
            run(&mut rig, 10.0, gas(1.0));
            let speed = rig.speed();
            assert!(speed > 3.0, "{}: {speed} m/s on {grade}", c.file);
            assert!(rig.body.position.z < start.z - 12.0, "{}", c.file);
        }
    }
}

/// Prints the table for docs/VEHICLES.md with `--nocapture`.
#[test]
fn measured_figures_suit_the_class() {
    println!("| file | sprint s | top km/h | stop m | corner g | roll deg |");
    let mut wrong = Vec::new();
    for c in fleet() {
        let (sprint, top, stop) = (sprint(&c), top_speed(&c), stop(&c));
        let (corner, roll) = corner(&c);
        println!(
            "| {} | {sprint:.1} | {top:.0} | {stop:.1} | {corner:.2} | {roll:.1} |",
            c.file
        );
        for (what, value, range) in [
            ("sprint", sprint, &c.sprint),
            ("top", top, &c.top),
            ("stop", stop, &c.stop),
            ("corner", corner, &c.corner),
        ] {
            if !range.contains(&value) {
                wrong.push(format!("{} {what} {value} not in {range:?}", c.file));
            }
        }
        if roll > 9.0 {
            wrong.push(format!("{} rolls {roll} deg", c.file));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn sprint(c: &Class) -> f32 {
    let mut rig = c.on(0.0);
    run(&mut rig, 1.0, brake(1.0));
    let start = rig.time;
    while rig.speed() < c.pace() && rig.time < 60.0 {
        rig.step_by(&gas(1.0), DT);
    }
    rig.time - start
}

fn top_speed(c: &Class) -> f32 {
    let mut rig = c.on(0.0).with_speed(c.pace());
    run(&mut rig, 150.0, gas(1.0));
    rig.speed() * 3.6
}

fn stop(c: &Class) -> f32 {
    let mut rig = c.on(0.0).with_speed(c.pace());
    run(&mut rig, 0.5, gas(0.2));
    let (start, v) = (rig.body.position, rig.speed());
    while rig.speed() > 0.1 {
        rig.step_by(&brake(1.0), DT);
        assert!(rig.time < 12.0, "{} does not stop", c.file);
    }
    assert!(rig.body.position.x.abs() < 0.3, "{} pulls aside", c.file);
    rig.body.position.distance(start) * (c.pace() / v).powi(2)
}

/// Sideways acceleration in g and roll in degrees while turning in slowly.
fn corner(c: &Class) -> (f32, f32) {
    let speed: f32 = if c.heavy() { 12.0 } else { 20.0 };
    let mut rig = c.on(0.0).with_speed(speed);
    let p = c.params();
    let tightest = (p.geometry.wheelbase() * 13.0 / (speed * speed)).atan() / rig.car.max_steer();
    let (mut most, mut lean) = (0.0f32, 1.0f32);
    for i in 0..(14.0 / DT) as usize {
        let steer = (i as f32 * DT / 8.0).min(1.0) * tightest;
        let throttle = ((speed - rig.speed()) * 0.5).clamp(0.0, 1.0);
        rig.step_by(
            &Controls {
                steer,
                throttle,
                ..REST
            },
            DT,
        );
        let b = &rig.body;
        most = most.max(b.angular_velocity.y.abs() * b.velocity.length());
        lean = lean.min(rig.up());
        let straight = b.velocity.normalize().dot(b.orientation * Vec3::NEG_Z);
        assert!(straight > 0.93, "{} slides at {} s", c.file, rig.time);
    }
    (most / GRAVITY, lean.acos().to_degrees())
}

#[test]
fn survives_a_sudden_swerve() {
    for c in fleet() {
        let fast = if c.heavy() { 90.0 } else { 110.0 };
        for kmh in [60.0, fast] {
            let mut rig = c.on(0.0).with_speed(kmh / 3.6);
            let mut filter = ControlFilter::default();
            let wheelbase = c.params().geometry.wheelbase();
            for i in 0..(7.0 / DT) as usize {
                let t = i as f32 * DT;
                let keys = match t {
                    t if t < 1.0 => 0.0,
                    t if t < 2.2 => 1.0,
                    t if t < 3.4 => -1.0,
                    _ => 0.0,
                };
                let input = DriverInput {
                    steering: Steering::Keys(keys),
                    throttle: 0.3,
                    ..DriverInput::default()
                };
                let c2 = filter.update(&input, rig.speed(), wheelbase, rig.car.max_steer(), DT);
                rig.step_by(&c2, DT);
                assert!(rig.up() > 0.97, "{} tips at {kmh} km/h", c.file);
            }
            let b = &rig.body;
            assert!(b.angular_velocity.y.abs() < 0.05, "{} still turns", c.file);
            let slide = b.velocity.normalize().dot(b.orientation * Vec3::X).abs();
            assert!(slide < 0.05, "{} slides at {kmh} km/h", c.file);
        }
    }
}

#[test]
fn stays_calm_on_bumps_and_agrees_with_a_finer_step() {
    for c in fleet() {
        let drive = |hz: f32| {
            let bumps = |x: f32, z: f32| 0.03 * (z * 0.4).sin() + 0.02 * (x * 0.7).cos();
            let mut rig = Rig::of(c.params(), bumps);
            let steady = Controls {
                steer: 0.03,
                throttle: 0.4,
                ..REST
            };
            for _ in 0..(8.0 * hz) as usize {
                rig.step_by(&steady, 1.0 / hz);
                assert!(rig.up() > 0.97, "{}", c.file);
            }
            rig.body.position
        };
        let (game, fine) = (drive(60.0), drive(240.0));
        let gap = game.distance(fine);
        assert!(gap < 0.05 * fine.length(), "{}: {game} vs {fine}", c.file);
        assert_eq!(game, drive(60.0));
    }
}

#[test]
fn does_not_hunt_between_gears() {
    for c in fleet() {
        for grade in [0.0, 0.06, 0.1] {
            for throttle in [0.4, 0.7, 1.0] {
                let mut rig = c.on(grade).with_speed(12.0);
                run(&mut rig, 40.0, gas(throttle));
                let (mut shifts, mut gear) = (0, rig.car.telemetry().gear);
                for _ in 0..(30.0 / DT) as usize {
                    rig.step_by(&gas(throttle), DT);
                    let now = rig.car.telemetry().gear;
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
fn idles_without_stalling() {
    for c in fleet() {
        let mut rig = c.on(0.0);
        run(&mut rig, 10.0, brake(1.0));
        let (rpm, idle) = (rig.car.telemetry().rpm, c.params().engine.idle_rpm);
        assert!((rpm / idle - 1.0).abs() < 0.15, "{}: {rpm} rpm", c.file);
        // Creeping, not driving off.
        run(&mut rig, 20.0, REST);
        assert!(rig.speed() < 3.5, "{}: {} m/s", c.file, rig.speed());
    }
}
