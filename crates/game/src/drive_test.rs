//! Drives a route by itself inside the real engine and writes down what
//! happened. Started with `-- --drive-test`; see README.

use crate::route::Route;
use geo::WorldPos;
use godot::classes::Performance;
use godot::classes::performance::Monitor;
use godot::obj::Singleton;
use serde_json::{Value, json};
use std::time::Instant;
use vehicle_core::{DriverInput, Steering, Telemetry, WheelState};

/// Seconds the car is held on the steepest climb of its section.
const HOLD_SECONDS: f64 = 12.0;
const SETTLE_SECONDS: f64 = 4.0;
/// Seconds a motorcycle needs to lean into a curve.
const LEAN_TIME: f64 = 0.55;
const WINDOW: usize = 24;

pub struct Options {
    /// Part of the route to drive, from 0 to 1.
    pub from: f64,
    pub to: f64,
    pub report: Option<String>,
    pub trace: Option<String>,
}

enum Phase {
    Driving,
    /// Stopping and holding on a climb: time held, place after settling.
    Holding {
        time: f64,
        settled: Option<WorldPos>,
    },
}

/// What the test sees of the car after each physics step.
pub struct Observation<'a> {
    pub position: WorldPos,
    /// Height of the position over flat ground at rest.
    pub ride_height: f32,
    pub velocity: glam::Vec3,
    pub up: f32,
    pub telemetry: Telemetry,
    pub wheels: &'a [WheelState],
    pub solid: bool,
    pub shifted: bool,
}

#[derive(Clone, Copy, Default)]
struct Sample {
    velocity: glam::Vec3,
    compression: [f32; 4],
}

pub struct DriveTest {
    route: Route,
    pub options: Options,
    s: f64,
    phase: Phase,
    hold_at: Option<f64>,
    time: f64,
    steps: u64,
    max_error: f64,
    max_error_at: f64,
    lowest_clearance: f64,
    fell_through: u32,
    missing_ground: u32,
    airborne_steps: u64,
    lowest_up: f32,
    /// Two wheels in line, which lean in turns.
    bike: bool,
    /// Its heading in the last step and how fast that turns.
    ahead: Option<glam::DVec2>,
    turning: f64,
    max_speed: f32,
    gear_changes: u32,
    last_gear: Option<vehicle_core::Gear>,
    bottomed: u64,
    shifts: u32,
    last: Option<Sample>,
    /// Largest change of wheel travel and velocity per step, recently.
    recent: Vec<(f32, f32)>,
    /// Change in the step of a shift against the largest one just before it.
    shift_jumps: Vec<[f32; 4]>,
    hold: Option<Value>,
    pub frames: Vec<f32>,
    last_frame: Option<Instant>,
    trace: Vec<String>,
    stuck: f64,
}

impl DriveTest {
    pub fn new(route: Route, options: Options) -> Self {
        // Not with the rear wheels off the end of the road.
        let s = (route.length() * options.from).max(4.0);
        let end = route.length() * options.to;
        // Steepest uphill place of this section, with room to pull away again.
        let hold_at = (0..)
            .map(|i| s + 60.0 + f64::from(i) * 10.0)
            .take_while(|&x| x < end - 60.0)
            .max_by(|&a, &b| route.grade_at(a).total_cmp(&route.grade_at(b)))
            .filter(|&x| route.grade_at(x) > 0.05);
        Self {
            route,
            options,
            s,
            phase: Phase::Driving,
            hold_at,
            time: 0.0,
            steps: 0,
            max_error: 0.0,
            max_error_at: 0.0,
            lowest_clearance: f64::INFINITY,
            fell_through: 0,
            missing_ground: 0,
            airborne_steps: 0,
            lowest_up: 1.0,
            bike: false,
            ahead: None,
            turning: 0.0,
            max_speed: 0.0,
            gear_changes: 0,
            last_gear: None,
            bottomed: 0,
            shifts: 0,
            last: None,
            recent: Vec::new(),
            shift_jumps: Vec::new(),
            hold: None,
            frames: Vec::new(),
            last_frame: None,
            trace: Vec::new(),
            stuck: 0.0,
        }
    }

    /// Where the car starts, and the direction as (east, north).
    pub fn start(&self) -> (WorldPos, glam::DVec2) {
        (self.route.at(self.s), self.route.direction_at(self.s))
    }

    pub fn control(
        &mut self,
        p: WorldPos,
        forward: glam::Vec3,
        speed: f32,
        wheelbase: f32,
        max_steer: f32,
    ) -> DriverInput {
        let v = f64::from(speed);
        let (s, error) = self.route.project(p.plane(), self.s);
        self.s = s;
        if self.time > 1.0 && error > self.max_error {
            self.max_error = error;
            self.max_error_at = s;
        }

        let heading = |f: glam::Vec3| glam::DVec2::new(f64::from(f.x), -f64::from(f.z)).normalize();
        let mut ahead = heading(forward);
        let mut place = p.plane();
        // A motorcycle leans before it turns, so aim from where it will be.
        if self.bike {
            let turned = self.ahead.map_or(0.0, |a| a.angle_to(ahead)) * 60.0;
            self.ahead = Some(ahead);
            self.turning += (turned - self.turning) * 0.2;
            // When nearly standing still, the handlebar steers by itself.
            let time = LEAN_TIME * ((v - 2.0) / 4.0).clamp(0.0, 1.0);
            let half = glam::DVec2::from_angle(self.turning * time / 2.0);
            place += half.rotate(ahead) * v * time;
            ahead = half.rotate(half.rotate(ahead));
        }
        // Steer along the circle through a point ahead.
        let reach = 5.0 + 0.55 * v.abs();
        let (at, _) = self.route.project(place, s);
        let past_end = (at + reach - self.route.length()).max(0.0);
        let target = self.route.at(at + reach).plane()
            + self.route.direction_at(self.route.length() - 3.0) * past_end
            - place;
        let sideways = -ahead.perp_dot(target);
        let curvature = 2.0 * sideways / target.length_squared().max(1.0);
        let angle = (f64::from(wheelbase) * curvature).atan() * (1.0 + 0.004 * v * v / 10.0);

        // The brakes take a moment, so the speed is right before a bend begins.
        let seen = [0.0, 0.4, 0.8].map(|t| self.route.speed_at(s + t * v));
        let mut wanted = seen.into_iter().fold(f64::INFINITY, f64::min);
        if self.bike {
            wanted *= 0.8;
        }
        let mut hold = 0.0;
        if let Some(at) = self.hold_at {
            let left = at - s;
            wanted = wanted.min((2.0 * 1.8 * left.max(0.0)).sqrt());
            if left < 0.3 || matches!(self.phase, Phase::Holding { .. }) {
                hold = 1.0;
                if matches!(self.phase, Phase::Driving) {
                    self.phase = Phase::Holding {
                        time: 0.0,
                        settled: None,
                    };
                }
            }
        }
        let gap = wanted - v;
        let climb = self.route.grade_at(s).max(0.0);
        DriverInput {
            steering: Steering::Wheel((angle / f64::from(max_steer)).clamp(-1.0, 1.0) as f32),
            throttle: if hold > 0.0 {
                0.0
            } else {
                (gap * 0.35 + climb * 4.0 + 0.08).clamp(0.0, 1.0) as f32
            },
            brake: if hold > 0.0 {
                hold as f32
            } else {
                (-gap * 0.25 - 0.05).clamp(0.0, 1.0) as f32
            },
            digital_pedals: false,
            ..DriverInput::default()
        }
    }

    /// Records one physics step. Returns true when the test is over.
    pub fn observe(&mut self, o: &Observation, dt: f64) -> bool {
        self.time += dt;
        self.steps += 1;
        self.bike = o.wheels.len() == 2;
        // Against the lane itself, which also counts on the bridge.
        let clearance = o.position.up - self.route.at(self.s).up;
        self.lowest_clearance = self.lowest_clearance.min(clearance);
        self.fell_through += u32::from(clearance < f64::from(o.ride_height) - 0.38);
        self.missing_ground += u32::from(!o.solid);
        let on_ground = o.wheels.iter().filter(|w| w.grounded).count();
        self.airborne_steps += u64::from(self.time > 0.5 && on_ground < o.wheels.len());
        if o.wheels.iter().any(|w| w.compression > 0.235) {
            self.bottomed += 1;
        }
        self.lowest_up = self.lowest_up.min(o.up);
        self.max_speed = self.max_speed.max(o.telemetry.speed);
        if self.last_gear.is_some_and(|g| g != o.telemetry.gear) {
            self.gear_changes += 1;
        }
        self.last_gear = Some(o.telemetry.gear);

        let sample = Sample {
            velocity: o.velocity,
            compression: std::array::from_fn(|i| o.wheels.get(i).map_or(0.0, |w| w.compression)),
        };
        if let Some(last) = self.last {
            let travel = (0..4)
                .map(|i| (sample.compression[i] - last.compression[i]).abs())
                .fold(0.0, f32::max);
            let velocity = sample.velocity.distance(last.velocity);
            if o.shifted {
                self.shifts += 1;
                let before = self
                    .recent
                    .iter()
                    .fold((0.0f32, 0.0f32), |m, r| (m.0.max(r.0), m.1.max(r.1)));
                self.shift_jumps
                    .push([travel, before.0, velocity, before.1]);
            }
            self.recent.push((travel, velocity));
            if self.recent.len() > WINDOW {
                self.recent.remove(0);
            }
        }
        self.last = Some(sample);

        if self.options.trace.is_some() && self.steps.is_multiple_of(60) {
            let p = o.position;
            self.trace.push(format!(
                "{:.2},{:.4},{:.4},{:.4}",
                self.time, p.east, p.north, p.up
            ));
        }

        if let Phase::Holding { time, settled } = &mut self.phase {
            *time += dt;
            if *time > SETTLE_SECONDS && settled.is_none() {
                *settled = Some(o.position);
            }
            if *time > SETTLE_SECONDS + HOLD_SECONDS {
                let start = settled.expect("set above");
                let moved = start.plane().distance(o.position.plane());
                self.hold = Some(json!({
                    "grade_percent": self.route.grade_at(self.s) * 100.0,
                    "seconds": HOLD_SECONDS,
                    "moved_mm": moved * 1000.0,
                }));
                self.hold_at = None;
                self.phase = Phase::Driving;
            }
        } else if o.telemetry.speed.abs() < 0.3 && self.time > 5.0 {
            self.stuck += dt;
        } else {
            self.stuck = 0.0;
        }
        self.s >= self.end() - 3.0 || self.stuck > 15.0
    }

    fn end(&self) -> f64 {
        self.route.length() * self.options.to
    }

    /// Wall-clock time between drawn frames. Only useful without `--fixed-fps`.
    pub fn frame(&mut self) {
        let now = Instant::now();
        if let Some(last) = self.last_frame.replace(now) {
            self.frames.push((now - last).as_secs_f32() * 1000.0);
        }
    }

    pub fn finish(&mut self, times: crate::streamer::StepTimes, errors: &[String]) -> bool {
        let reached = self.s >= self.end() - 3.0;
        // A small tolerance over what the road itself was doing just before.
        let shift_ok = self
            .shift_jumps
            .iter()
            .all(|j| j[0] <= j[1] * 1.5 + 0.0015 && j[2] <= j[3] * 1.5 + 0.02);
        let hold_ok = self
            .hold
            .as_ref()
            .is_none_or(|h| h["moved_mm"].as_f64().is_some_and(|m| m < 10.0));
        let worst = {
            let p = self.route.at(self.max_error_at).plane();
            let kmh = self.route.speed_at(self.max_error_at) * 3.6;
            format!("{:.1}, {:.1} at {kmh:.0} km/h", p.x, p.y)
        };
        // Some real corners are tighter than the car can steer; there it swings
        // out at walking pace.
        let crawling = self.route.speed_at(self.max_error_at) * 3.6 < 20.0;
        let widest = if crawling { 2.5 } else { 1.5 };
        let passed = reached
            && shift_ok
            && hold_ok
            && errors.is_empty()
            && self.fell_through == 0
            && self.missing_ground == 0
            && self.lowest_up > if self.bike { 0.6 } else { 0.8 }
            && self.max_error < widest;
        self.frames.sort_by(f32::total_cmp);
        let monitor = |m: Monitor| Performance::singleton().get_monitor(m);
        let over = |limit: f32| self.frames.iter().filter(|&&f| f > limit).count();
        let percentile = |p: f32| {
            self.frames
                .get((self.frames.len().saturating_sub(1) as f32 * p) as usize)
                .copied()
        };
        let report = json!({
            "passed": passed,
            "reached_end": reached,
            "route_m": self.route.length().round(),
            "from_m": (self.route.length() * self.options.from).round(),
            "reached_m": self.s.round(),
            "simulated_s": self.time.round(),
            "max_speed_kmh": self.max_speed * 3.6,
            "max_lane_error_m": self.max_error,
            "max_lane_error_at_m": self.max_error_at.round(),
            "max_lane_error_at": worst,
            "largest_lean_deg": self.lowest_up.min(1.0).acos().to_degrees(),
            "fell_through_steps": self.fell_through,
            "steps_without_ground_loaded": self.missing_ground,
            "lowest_body_clearance_m": self.lowest_clearance,
            "steps_with_wheel_in_air_percent": self.airborne_steps as f64 / self.steps.max(1) as f64 * 100.0,
            "steps_at_bump_stop": self.bottomed,
            "gear_changes": self.gear_changes,
            "origin_shifts": self.shifts,
            "shift_jump_travel_then_before_velocity_then_before": self.shift_jumps,
            "hold_on_climb": self.hold,
            "frame_ms": {"count": self.frames.len(), "p50": percentile(0.5), "p99": percentile(0.99), "max": percentile(1.0), "over_17": over(17.0), "over_33": over(33.0)},
            "last_frame": {
                "draw_calls": monitor(Monitor::RENDER_TOTAL_DRAW_CALLS_IN_FRAME),
                "primitives": monitor(Monitor::RENDER_TOTAL_PRIMITIVES_IN_FRAME),
                "video_memory_mb": (monitor(Monitor::RENDER_VIDEO_MEM_USED) / 1e6).round(),
            },
            "longest_main_thread_step_ms": {
                "terrain_mesh": times.terrain, "road_mesh": times.road, "objects": times.objects,
                "collision_tile": times.collision, "unload": times.unload, "whole_update": times.update,
            },
            "errors": errors,
        });
        let text = serde_json::to_string_pretty(&report).expect("plain values");
        println!("{text}");
        let write = |path: &Option<String>, content: String| {
            if let Some(path) = path
                && let Err(e) = std::fs::write(path, content)
            {
                eprintln!("{path}: {e}");
            }
        };
        write(&self.options.report, text);
        write(&self.options.trace, self.trace.join("\n"));
        passed
    }
}

/// Throws the car around and checks that a reset always puts it back on the
/// road, upright and at rest. Started with `-- --reset-test`.
#[derive(Default)]
pub struct ResetTest {
    time: f64,
    case: usize,
    failures: Vec<String>,
}

pub enum ResetStep {
    Wait,
    /// Move the car this far east and north, turned over, then reset it.
    Throw(glam::DVec2),
    Over(bool),
}

impl ResetTest {
    const CASES: usize = 24;
    const SECONDS: f64 = 2.5;

    /// `road` is the nearest road centre and half the road width there; `ride` is
    /// how high the centre of mass stands on level ground.
    pub fn step(
        &mut self,
        state: &vehicle_core::ChassisState,
        position: WorldPos,
        road: (WorldPos, f64),
        ride: f32,
        dt: f64,
    ) -> ResetStep {
        self.time += dt;
        if self.time < Self::SECONDS {
            return ResetStep::Wait;
        }
        self.time = 0.0;
        let up = (state.orientation * glam::Vec3::Y).y;
        let height = position.up - road.0.up;
        let aside = position.plane().distance(road.0.plane());
        let speed = state.velocity.length();
        let level = 0.2..f64::from(ride) + 0.35;
        if !(up > 0.95 && level.contains(&height) && aside < road.1 + 1.0 && speed < 1.0) {
            self.failures.push(format!(
                "case {}: up {up:.2}, height {height:.2} m, {aside:.1} m from centre, {speed:.2} m/s",
                self.case
            ));
        }
        if self.case == Self::CASES {
            let passed = self.failures.is_empty();
            println!(
                "{}",
                json!({"passed": passed, "resets": self.case, "failures": self.failures})
            );
            return ResetStep::Over(passed);
        }
        self.case += 1;
        let turn = self.case as f64 * 2.4;
        ResetStep::Throw(glam::DVec2::from_angle(turn) * (30.0 + 25.0 * self.case as f64))
    }
}
