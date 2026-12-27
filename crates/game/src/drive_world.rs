//! Root of a drive: map, car, camera, and the order they run in.

use crate::atmosphere::{Atmosphere, Weather};
use crate::camera::{CameraRig, View};
use crate::car::{Car, Way, nearest_road_spot};
use crate::car_model::Wipers;
use crate::controls::{Device, Inputs, help, help_photo, key_of};
use crate::convert::{to_glam, to_godot};
use crate::convoy::Mount;
use crate::crossing::Crossing;
use crate::custom::{Look, PRESETS, Slot};
use crate::drive_test::{DriveTest, EdgeTest, Observation, Options, ResetStep, ResetTest};
use crate::effects::Effects;
use crate::ferry::Harbour;
use crate::garage::{saved_look, saved_plate};
use crate::graphics::{Quality, keep_out_of_bounce};
use crate::interlude::{Interlude, Shot, Sleep};
use crate::island::Island;
use crate::journey::{Journey, Keeper};
use crate::lang::{self, fill, is_english, tr};
use crate::motion_blur::MotionBlur;
use crate::outing::{Leaves, Outing, fuel_name, view_at};
use crate::photo;
use crate::road_signs::RoadSigns;
use crate::route::Route;
use crate::scenery::NearScenery;
use crate::signals::Signals;
use crate::smoke::Smoke;
use crate::sound::Sound;
use crate::start;
use crate::stops::clock;
use crate::storm::Storm;
use crate::streamer::{self, Streamer, read_chunk};
use crate::synth::Scene;
use crate::tolls::{Mover, Tolls};
use crate::traffic::{Others, Player, saved_level};
use crate::vehicles::{self, VEHICLES};
use geo::{ChunkId, FloatingOrigin, Mercator, ORIGIN_SHIFT_DISTANCE, WorldPos};
use glam::{DVec2, DVec3, Vec3};
use godot::classes::InputEvent;
use godot::classes::Performance;
use godot::classes::performance::Monitor;
use godot::classes::viewport::Msaa;
use godot::classes::{
    DirectionalLight3D, DisplayServer, Engine, INode3D, MeshInstance3D, Os, PackedScene,
    ProjectSettings, ResourceLoader, WorldEnvironment,
};
use godot::prelude::*;
use std::path::PathBuf;
use traffic_core::{Actor, Eye};
use vehicle_core::*;

/// Main-thread time for new chunks per frame.
const BUDGET_DRIVING_MS: f64 = 2.0;
const BUDGET_LOADING_MS: f64 = 14.0;
/// Below this height the car is in the sea and gets put back on the road, unless
/// the road itself lies as low.
const DROWNED: f64 = -1.0;
/// No piece of a lane is longer: a chunk from corner to corner, with bends.
const FIRST_LANE: f64 = 1000.0;

pub struct Drive {
    pub streamer: Streamer,
    pub origin: FloatingOrigin,
    pub projection: Mercator,
    pub car: Car,
    pub camera: CameraRig,
    pub atmosphere: Atmosphere,
    pub quality: Quality,
    pub scenery: NearScenery,
    pub others: Others,
    pub signals: Signals,
    pub tolls: Tolls,
    pub road_signs: RoadSigns,
    /// Seconds the world has been running, at the pace of the physics whatever
    /// the time of day does. Traffic lights and traffic both go by it.
    pub clock: f64,
    pub inputs: Inputs,
    pub lights: Switch,
    wipers: Wipers,
    /// The driver has been told about the wipers in this shower.
    told_of_rain: bool,
    storm: Storm,
    pub sound: Sound,
    pub effects: Effects,
    pub blur: MotionBlur,
    pub smoke: Smoke,
    pub off_road: f32,
    pub last_view: WorldPos,
    pub filter: ControlFilter,
    pub test: Option<DriveTest>,
    pub reset_test: Option<ResetTest>,
    edge_test: Option<EdgeTest>,
    pub started: bool,
    /// Brakes stay on after a start or reset until the player drives off.
    pub parked: bool,
    trouble: Trouble,
    pub outing: Outing,
    /// Only on maps with a port.
    pub harbour: Option<Harbour>,
    pub crossing: Crossing,
    /// Only on a journey that is kept.
    pub keeper: Option<Keeper>,
    /// Height of the road where the journey goes on, until the car stands there.
    resumes_at: Option<f64>,
    pub parent: Gd<Node3D>,
}

/// Notices a car that cannot go on by itself.
#[derive(Default)]
struct Trouble {
    /// Seconds it has been lying on its side or roof.
    over: f64,
    /// Seconds with the foot down and no way made.
    stuck: f64,
    told: bool,
}

enum Help {
    /// Back on the road at once.
    Lift,
    /// Tell the player about the button.
    Hint,
}

impl Trouble {
    /// `up` is 1 for a car on its wheels and -1 on its roof.
    fn watch(&mut self, up: f32, speed: f32, throttle: f32, dt: f64) -> Option<Help> {
        const LIES_S: f64 = 2.5;
        const STUCK_S: f64 = 4.0;
        // Steeper than any road or slope a car can stand on.
        let lies = up < 0.5 && speed < 1.5;
        self.over = if lies { self.over + dt } else { 0.0 };
        if self.over > LIES_S {
            *self = Self::default();
            return Some(Help::Lift);
        }
        let stuck = throttle > 0.3 && speed < 0.4;
        self.stuck = if stuck { self.stuck + dt } else { 0.0 };
        self.told &= speed < 3.0;
        if self.stuck > STUCK_S && !self.told {
            self.told = true;
            return Some(Help::Hint);
        }
        None
    }
}

/// What changes before one more picture of the same place.
enum Then {
    /// Without the car.
    Scene,
    /// Only the shape of the car.
    Shape,
    Look(&'static str),
}

struct Screenshot {
    path: String,
    frames_left: u32,
    /// Pictures that follow this one, the next one last.
    more: Vec<Then>,
}

/// Frames until nothing of the picture before is left in the next one.
const MORE_FRAMES: u32 = 4;

/// Loads a map and lets the player drive on it. The HUD and loading screen
/// only read from this node.
#[derive(GodotClass)]
#[class(init, base=Node3D)]
pub struct DriveWorld {
    pub drive: Option<Drive>,
    error: GString,
    screenshot: Option<Screenshot>,
    #[export]
    ocean: OnEditor<Gd<MeshInstance3D>>,
    #[export]
    sun: OnEditor<Gd<DirectionalLight3D>>,
    #[export]
    environment: OnEditor<Gd<WorldEnvironment>>,
    base: Base<Node3D>,
}

/// Without a screen, as in most tests.
fn is_headless() -> bool {
    DisplayServer::singleton().get_name() == "headless"
}

/// Headlamps.
#[derive(Clone, Copy, PartialEq)]
pub enum Switch {
    Auto,
    On,
    Off,
}

impl Switch {
    fn next(self) -> Self {
        match self {
            Self::Auto => Self::On,
            Self::On => Self::Off,
            Self::Off => Self::Auto,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Auto => tr("otomatis"),
            Self::On => tr("nyala"),
            Self::Off => tr("mati"),
        }
    }
}

pub fn argument(name: &str) -> Option<String> {
    let args = Os::singleton().get_cmdline_user_args();
    let prefix = format!("--{name}");
    args.as_slice().iter().map(|a| a.to_string()).find_map(|a| {
        let rest = a.strip_prefix(&prefix)?;
        if rest.is_empty() {
            Some(String::new())
        } else {
            rest.strip_prefix('=').map(str::to_owned)
        }
    })
}

fn number(name: &str, default: f64) -> f64 {
    argument(name)
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// For screenshots that stay comparable when buildings change:
/// --eye=EAST:NORTH:HEIGHT:YAW:PITCH in map metres, metres above the ground and
/// degrees. The car waits on a road behind it.
fn fixed_view(ground: impl Fn(DVec2) -> Option<f64>) -> Option<Shot> {
    let text = argument("eye")?;
    let n: Vec<f64> = text.split(':').flat_map(str::parse).collect();
    let [east, north, height, yaw, pitch] = n[..] else {
        return None;
    };
    let up = ground(DVec2::new(east, north)).unwrap_or(0.0) + height;
    Some(Shot {
        eye: WorldPos::new(east, north, up),
        yaw: (yaw as f32).to_radians(),
        pitch: (pitch as f32).to_radians(),
        fov: 62.0,
    })
}

/// Nobody watches the progress bar of a screenshot.
fn loading_budget() -> f64 {
    if argument("screenshot").is_some() && argument("loading").is_none() {
        1000.0
    } else {
        BUDGET_LOADING_MS
    }
}

fn map_folder() -> PathBuf {
    argument("map").map_or_else(start::chosen_folder, |path| start::folder_at(&path))
}

const FIRST_SCREEN: &str = "res://scenes/start.tscn";

/// A route is looked for this far around its start, in metres. A map can be a
/// whole island.
const ROUTE_REACH: f64 = 60_000.0;
/// Whoever drives needs only the lane to start on.
const START_REACH: f64 = 3_000.0;

#[godot_api]
impl INode3D for DriveWorld {
    fn ready(&mut self) {
        match argument("language") {
            Some(code) => lang::use_language(&code),
            None => lang::load(),
        }
        match self.start() {
            Ok(drive) => self.drive = Some(drive),
            Err(message) => {
                godot_error!("{message}");
                self.error = GString::from(&message);
                if argument("drive-test").is_some() || argument("screenshot").is_some() {
                    self.base().get_tree().quit_ex().exit_code(1).done();
                }
            }
        }
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        if let Some(d) = &mut self.drive {
            d.inputs.notice(&event);
        }
    }

    fn physics_process(&mut self, dt: f64) {
        let Some(world) = self.base().get_world_3d() else {
            return;
        };
        let Some(d) = self.drive.as_mut().filter(|d| d.started) else {
            return;
        };
        if d.outing.photo.is_some() {
            return;
        }
        d.clock += dt;
        d.crossing.hoot = (d.crossing.hoot - dt as f32).max(0.0);
        let mut state = d.car.state();
        let mut position = WorldPos::from_local(state.position, d.origin.origin());

        // First, so everything below works around one origin.
        let shift = d.origin.update(d.player_position());
        if let Some(by) = shift {
            // Aboard a ship under way bodies keep their place.
            if !d.is_sailing() {
                d.car.shift(by);
                if let Some(w) = &mut d.outing.walker {
                    w.shift(d.origin.origin());
                }
            }
            if let Some(h) = &mut d.harbour {
                h.move_to_origin(d.origin.origin());
            }
            d.streamer.move_to_origin(d.origin.origin());
            d.scenery.move_to_origin(d.origin.origin());
            d.others.shift(by);
            d.blur.shift(to_godot(by));
            d.smoke.shift(by);
            d.signals.move_to_origin(d.origin.origin());
            d.tolls.move_to_origin(d.origin.origin());
            d.road_signs.move_to_origin(d.origin.origin());
            state = d.car.state();
            position = WorldPos::from_local(state.position, d.origin.origin());
        }

        let (player, hour) = (d.as_player(), d.atmosphere.hour);
        d.others.step(
            &d.streamer,
            &world,
            d.origin.origin(),
            &player,
            [d.clock, hour],
            dt,
        );

        if d.is_sailing() {
            d.sail(&world, dt);
            return;
        }
        d.work_in_port(&world, dt as f32);

        if d.outing.walker.is_some() || d.outing.interlude.is_some() {
            if let (Some(w), None) = (&mut d.outing.walker, &d.outing.interlude) {
                let busy = d.outing.menu.is_some();
                let wish = if busy {
                    glam::Vec2::ZERO
                } else {
                    d.inputs.walk_direction()
                };
                let (streamer, harbour) = (&d.streamer, d.harbour.as_ref());
                let feet = w.position().up;
                w.step(
                    wish,
                    d.inputs.held("foot_run"),
                    d.origin.origin(),
                    |p| {
                        // Nobody walks into deep water or off the loaded map.
                        let ground = streamer.ground_height(p.plane());
                        harbour.is_some_and(|h| h.is_paved(p))
                            || ground.is_some_and(|h| h >= -0.7 || h >= feet)
                    },
                    dt as f32,
                );
                let at = w.position();
                if let Some(h) = streamer.ground_height(at.plane())
                    && at.up < h - 0.6
                {
                    let yaw = w.yaw;
                    let back = WorldPos::new(at.east, at.north, h + 0.1);
                    w.place(back, yaw, d.origin.origin());
                }
            }
            return;
        }

        let ground = d.streamer.ground_height(position.plane());
        let under = ground.is_some_and(|h| position.up < h - 0.5);
        let drowned = position.up < DROWNED && !d.streamer.is_near_road(position);
        if d.test.is_none() && (under || drowned || !state.position.is_finite()) {
            d.put_on_road();
            return;
        }
        if d.test.is_none() && d.leaves_the_map(position, state.velocity) {
            d.turn_around(state.velocity);
            return;
        }

        if let Some(test) = &mut d.edge_test
            && let Some((center, station, _)) = d.streamer.nearest_station(position.plane())
        {
            let road = (center, station.half_width_m());
            let ride = d.car.vehicle.ride_height();
            if let Some(passed) = test.step(&state, position, road, ride, dt) {
                d.started = false;
                let code = i32::from(!passed);
                self.base().get_tree().quit_ex().exit_code(code).done();
                return;
            }
        }
        if let Some(test) = &mut d.reset_test
            && let Some((center, station, _)) = d.streamer.nearest_station(position.plane())
        {
            let road = (center, station.half_width_m());
            match test.step(&state, position, road, d.car.vehicle.ride_height(), dt) {
                ResetStep::Wait => {}
                ResetStep::Throw(by) => {
                    let mut to = position;
                    to.east += by.x;
                    to.north += by.y;
                    d.car.place(to, Vec3::X, Vec3::NEG_Y, d.origin.origin());
                    d.put_on_road();
                    return;
                }
                ResetStep::Tip(up) => {
                    let up = state.orientation * up;
                    let mut to = position;
                    to.up += 1.5;
                    let forward = d.car.forward();
                    d.car.place(to, forward, up, d.origin.origin());
                    return;
                }
                ResetStep::Over(passed) => {
                    d.started = false;
                    let code = i32::from(!passed);
                    self.base().get_tree().quit_ex().exit_code(code).done();
                    return;
                }
            }
        }

        let wheelbase = d.car.params.wheelbase();
        let max_steer = d.car.vehicle.max_steer();
        let speed = d.car.vehicle.telemetry().speed;
        let input = match (&mut d.test, &d.edge_test) {
            (Some(test), _) => test.control(position, d.car.forward(), speed, wheelbase, max_steer),
            (None, Some(test)) => test.input(),
            (None, None) => {
                let mut input = d.inputs.read();
                d.parked &= input.throttle < 0.05 && !input.shift_up && !input.shift_down;
                if d.outing.menu.is_some() || d.outing.garage.is_some() {
                    input = Default::default();
                    d.parked = true;
                }
                if d.parked {
                    input.brake = 1.0;
                }
                input
            }
        };
        if d.test.is_none() {
            let up = (state.orientation * Vec3::Y).y;
            let throttle = if d.parked { 0.0 } else { input.throttle };
            let speed = state.velocity.length();
            match d.trouble.watch(up, speed, throttle, dt) {
                Some(Help::Lift) => {
                    d.put_on_road();
                    d.outing.say(tr("Terguling. Kembali ke jalan terdekat."));
                    return;
                }
                Some(Help::Hint) => {
                    let key = key_of(d.inputs.device(), "drive_reset", "R");
                    d.outing.say(fill(
                        "Tersangkut? Tekan {} untuk kembali ke jalan.",
                        &[&key],
                    ));
                }
                None => {}
            }
        }
        let controls = d
            .filter
            .update(&input, speed, wheelbase, max_steer, dt as f32);
        // Off the pavement the tyres run on earth and grass.
        let paved = d.harbour.as_ref().is_some_and(|h| h.is_paved(position));
        let beside = !paved
            && d.streamer
                .nearest_station(position.plane())
                .is_none_or(|(c, s, _)| {
                    let away = position.plane() - c.plane();
                    let [left, right] = s.paved_width_m();
                    let paved = if away.dot(s.right_vec()) < 0.0 {
                        left
                    } else {
                        right
                    };
                    away.length() > paved + 0.4
                })
            && !d.streamer.is_on_junction(position);
        let ease = (dt as f32 / 0.15).min(1.0);
        d.off_road += (f32::from(u8::from(beside)) - d.off_road) * ease;
        let wet = d.atmosphere.wetness;
        let grip = (1.0 - 0.18 * wet) * (1.0 - 0.28 * d.off_road);
        d.car
            .step(&world, &controls, d.origin.origin(), grip, dt as f32);

        let solid = d.streamer.is_solid_at(position);
        let leaves_map = d.leaves_the_map(position, state.velocity);
        let Some(test) = &mut d.test else { return };
        let over = test.observe(
            &Observation {
                ride_height: d.car.vehicle.ride_height(),
                position,
                velocity: state.velocity,
                up: (state.orientation * Vec3::Y).y,
                telemetry: d.car.vehicle.telemetry(),
                wheels: d.car.vehicle.wheels(),
                solid,
                shifted: shift.is_some(),
                leaves_map,
            },
            dt,
        );
        // Long routes need more than one tank, and nobody stops at a station.
        if d.car.vehicle.telemetry().fuel_l < 2.0 {
            d.car.vehicle.refuel(20.0);
        }
        if over && self.screenshot.is_none() {
            let passed = test.finish(d.streamer.times, &d.streamer.errors);
            d.started = false;
            let code = i32::from(!passed);
            self.base().get_tree().quit_ex().exit_code(code).done();
        }
    }

    fn process(&mut self, dt: f64) {
        let viewport = self.base().get_viewport();
        let Some(d) = &mut self.drive else { return };
        if let Some(leaves) = d.outing.leaves.take() {
            d.save_journey();
            let mut tree = self.base().get_tree();
            match leaves {
                Leaves::ForFirstScreen => {
                    tree.change_scene_to_file(FIRST_SCREEN);
                }
                Leaves::Game => tree.quit(),
            }
            return;
        }
        // Photo mode keeps this moment.
        let still = d.outing.photo.is_some();
        d.use_photo(viewport, dt as f32);
        let dt = if still { 0.0 } else { dt };
        let origin = d.origin.origin();
        let mut new_quality = None;
        if d.started && !still {
            d.keep_journey(dt);
            if let Some(test) = &mut d.test {
                test.frame();
            }
            // Decided before anything changes, so one press does one thing.
            let driving = d.outing.is_driving() && d.outing.menu.is_none();
            let free = d.outing.interlude.is_none()
                && d.outing.menu.is_none()
                && d.outing.garage.is_none();
            d.live(dt as f32);
            if free {
                if d.inputs.pressed("world_weather") {
                    d.atmosphere.next_weather();
                }
                if d.inputs.pressed("world_later") {
                    d.atmosphere.pass(1.0);
                }
                let on_foot = !d.outing.is_driving();
                if d.inputs.pressed("graphics_quality")
                    || on_foot && d.inputs.pressed("foot_quality")
                {
                    d.quality = d.quality.next();
                    d.scenery.rebuild();
                    new_quality = Some(d.quality);
                }
                if d.inputs.pressed("motion_blur") {
                    d.switch_blur();
                }
                if d.inputs.pressed("exhaust_smoke") {
                    d.switch_smoke();
                }
            }
            if driving && !d.film() {
                d.drive_buttons();
            }
        }
        if let Some(trip) = d.crossing.trip.take() {
            match d.set_out(trip) {
                Ok(()) if d.crossing.resumes.is_some() => {
                    d.started = false;
                    self.show_loading();
                    return;
                }
                Ok(()) => {}
                Err(e) => {
                    godot_error!("{e}");
                    d.outing.say(tr("Perjalanan tidak bisa dimulai."));
                }
            }
        }
        let t = if d.started && !still {
            Engine::singleton().get_physics_interpolation_fraction() as f32
        } else {
            1.0
        };
        let budget = if d.started {
            BUDGET_DRIVING_MS
        } else {
            loading_budget()
        };
        d.streamer.update(d.player_position(), origin, budget);
        if !d.started
            && let Err(e) = d.others.prepare()
        {
            godot_error!("{e}");
            d.others.set_level(0);
        }
        let head = match d.lights {
            Switch::Auto => d.atmosphere.needs_lights(),
            Switch::On => true,
            Switch::Off => false,
        };
        let daylight = d.atmosphere.night() < 0.4;
        let on_car = if d.is_under_deck(d.car.pose().position) {
            0.0
        } else {
            d.atmosphere.rain()
        };
        d.car.show(head, daylight, d.wipers, on_car, dt as f32);
        d.car.animate(dt as f32, head, d.atmosphere.night());
        d.car.draw(t, origin);
        let (position, orientation) = d.car.blended(t);
        d.camera.look = d.inputs.look();
        d.camera.look_back = d.inputs.held("drive_look_back");
        let speed = d.car.vehicle.telemetry().speed;
        let streamer = &d.streamer;
        d.camera.update(
            position,
            orientation,
            speed,
            origin,
            |p| streamer.ground_height(p),
            dt as f32,
        );
        let posed = argument("at")
            .and_then(|a| {
                d.view_in_port(&a)
                    .or_else(|| view_at(&d.streamer, position, &a))
            })
            .or_else(|| fixed_view(|p| d.streamer.ground_height(p)));
        if let Some(shot) = posed.or_else(|| d.free_shot(t)) {
            d.camera.show(&shot, origin);
        }
        let view = WorldPos::from_local(to_glam(d.camera.position()), origin);
        // --strike=TURN,METRES holds a flash of lightning for a picture.
        if let Some(strike) = argument("strike") {
            let mut n = strike.split(',').flat_map(str::parse);
            let turn = n.next().unwrap_or(0.0f64).to_radians();
            d.storm
                .strike_at(view, turn, n.next().unwrap_or(1200.0) as f32, 0.03);
        }
        d.storm.update(
            d.atmosphere.storms(),
            view,
            origin,
            d.atmosphere.night(),
            dt as f32,
        );
        d.atmosphere.flash = d.storm.flash;
        d.atmosphere.update(view, dt);
        let eye = d.camera.shot(origin);
        let lamps = d.atmosphere.needs_lights();
        d.others.draw(
            t,
            origin,
            eye.eye.to_local(origin),
            lamps,
            d.atmosphere.night(),
        );
        let clock = d.clock;
        if let Some(h) = &mut d.harbour {
            let mount = h.ship.mount(t, clock, origin);
            let night = d.atmosphere.night();
            h.draw(&mount, eye.eye, night.max(d.atmosphere.rain() * 0.3));
            let ground = if h.voyage().is_some() {
                mount
            } else {
                Mount::of(h.frame(), origin)
            };
            h.convoy.draw(&mut d.others, &ground, t, lamps, night);
        }
        // A roof of steel keeps the rain out.
        let roofed = d.is_under_deck(eye.eye);
        let rain = if roofed { 0.0 } else { d.atmosphere.rain() };
        let senses = d.car.senses();
        let inside = d.is_inside();
        d.car.first_person(inside);
        // Nothing shields a rider from the wind and the engine.
        let sheltered = inside && !d.car.is_bike();
        let engine_on = d.car.vehicle.ignition();
        let motion = if d.started && dt > 0.0 {
            let moved = view.to_local(d.last_view.plane());
            let up = (view.up - d.last_view.up) as f32;
            Vec3::new(moved.x, up, moved.z) / dt as f32
        } else {
            Vec3::ZERO
        };
        d.last_view = view;
        // A jump of the camera is not motion.
        let motion = if motion.length() < 90.0 {
            motion
        } else {
            Vec3::ZERO
        };
        d.effects.update(
            rain,
            d.atmosphere.wetness,
            d.off_road,
            speed.abs(),
            to_godot(motion),
            !sheltered && !still,
            dt as f32,
        );
        let seen = eye.eye.to_local(origin);
        let mut diesels = d.others.diesels(t, origin, seen, d.smoke.reach());
        diesels.extend(d.own_smoke(t));
        d.smoke.update(diesels, still, dt as f32);
        if d.started && !still {
            let (sin, cos) = eye.yaw.sin_cos();
            let right = Vec3::new(cos, 0.0, sin);
            let pace = (speed.abs() / 15.0).min(1.0);
            d.inputs.vibrate(
                ((senses.sliding - 0.85) * 2.0).clamp(0.0, 0.6) * pace,
                ((senses.shaking - 0.10) * 1.3).clamp(0.0, 0.8) + 0.22 * d.off_road * pace,
            );
            let (steps, soft) = d.outing.walker.as_ref().map_or((0, 0.0), |w| {
                let feet = d.player_position();
                let ground = d.streamer.ground_height(feet.plane());
                // Floors and pavement lie above the ground.
                let hard = ground.is_none_or(|h| feet.up > h + 0.05);
                (w.steps, f32::from(u8::from(!hard)))
            });
            let scene = Scene {
                motor: d.car.motor(),
                steps,
                soft,
                water: d.outing.has_water(),
                rpm: if engine_on {
                    d.car.vehicle.telemetry().rpm
                } else {
                    0.0
                },
                load: senses.throttle,
                brake: senses.brake,
                gear: match d.car.vehicle.telemetry().gear {
                    Gear::Reverse => 255,
                    Gear::Neutral => 0,
                    Gear::Forward(gear) => gear,
                },
                parking_brake: d.parked || senses.handbrake,
                speed: speed.abs(),
                squeal: senses.sliding,
                off_road: d.off_road,
                wet: d.atmosphere.wetness,
                rain: rain.max(d.atmosphere.rain() * 0.35),
                night: d.atmosphere.night(),
                inside: f32::from(u8::from(sheltered)),
                horn: (d.outing.is_driving() && d.inputs.held("drive_horn"))
                    || d.outing.garage.as_ref().is_some_and(|g| g.honk > 0.0),
                horn_kind: d.car.look.get(Slot::Horn) as u8,
                loud: d.car.look.loudness(),
                wiper: d.car.wiper(),
                others: d.others.heard(origin, eye.eye.to_local(origin), right),
                shore: (1.0 - view.up as f32 / 14.0).clamp(0.0, 1.0),
                ship: d.hears_ship(eye.eye),
                ship_horn: d.crossing.hoot > 0.0,
                claps: d.storm.claps,
                clap_distance: d.storm.clap_distance,
            };
            d.sound.update(&scene, dt as f32);
        }
        let active = [position, d.player_position()];
        d.scenery
            .update(&d.streamer, view, active, origin, d.quality);
        let lit = d.atmosphere.night().max(d.atmosphere.rain() * 0.3);
        d.scenery.show_lamps(lit);
        d.signals
            .update(&d.streamer, view, origin, d.clock, d.atmosphere.night());
        d.road_signs.update(&d.streamer, view.plane(), origin);
        // The car joins the world once its surroundings are loaded.
        let movers = if d.started { d.movers() } else { Vec::new() };
        let night = d.atmosphere.night();
        d.tolls
            .update(&d.streamer, view, origin, dt as f32, night, &movers);
        // The sea is one large sheet that follows the view in steps.
        let eye = d.camera.position();
        let step = |v: f32| (v / 64.0).round() * 64.0;
        self.ocean
            .set_position(Vector3::new(step(eye.x), 0.0, step(eye.z)));

        let grading = d
            .outing
            .photo
            .as_ref()
            .map_or(photo::PLAIN, |p| p.grading());
        let started = d.started;
        d.blur.update(d.outing.photo.is_some(), dt as f32);
        // Nobody sees the world until it is complete. From then on it is drawn
        // behind the loading picture, so shaders are ready before the start.
        let unready = !started && d.streamer.progress(d.car.pose().position) < 1.0;
        // --drawn=N draws only the last frames of a long way to a screenshot.
        let drawn = number("drawn", f64::INFINITY);
        let hidden =
            unready || (self.screenshot.as_ref()).is_some_and(|s| f64::from(s.frames_left) > drawn);
        if let Some(mut viewport) = self.base().get_viewport()
            && viewport.is_3d_disabled() != hidden
        {
            viewport.set_disable_3d(hidden);
        }
        if let Some(mut e) = self.environment.get_environment() {
            e.set_adjustment_brightness(grading[0]);
            e.set_adjustment_contrast(grading[1]);
            e.set_adjustment_saturation(grading[2]);
        }
        if let Some(quality) = new_quality {
            self.apply_quality(quality);
        }
        self.take_screenshot(started);
    }
}

#[godot_api]
impl DriveWorld {
    /// Share of the start area that is ready, from 0 to 1.
    #[func]
    fn loading_progress(&self) -> f32 {
        self.drive.as_ref().map_or(0.0, |d| {
            let map = d.streamer.progress(d.car.pose().position);
            map * 0.8 + d.others.ready() * 0.2
        })
    }

    /// Empty unless the map could not be loaded.
    #[func]
    fn error_message(&self) -> GString {
        self.error.clone()
    }

    /// Name of a vehicle with what it stands for, or nothing.
    #[func]
    fn vehicle_title(id: GString) -> GString {
        let params = vehicles::params(&id.to_string());
        params
            .map(|p| GString::from(&p.title()))
            .unwrap_or_default()
    }

    #[func]
    fn region_name(&self) -> GString {
        let name = self
            .drive
            .as_ref()
            .map(|d| &d.streamer.island.manifest.name);
        name.map(GString::from).unwrap_or_default()
    }

    #[func]
    fn attribution(&self) -> GString {
        let text = self.drive.as_ref().map(|d| {
            let m = &d.streamer.island.manifest;
            match &m.english {
                Some(english) if is_english() => &english.attribution,
                _ => &m.attribution,
            }
        });
        text.map(GString::from).unwrap_or_default()
    }

    #[func]
    fn facts(&self) -> PackedStringArray {
        let facts = self.drive.as_ref().map(|d| {
            let m = &d.streamer.island.manifest;
            match &m.english {
                Some(english) if is_english() => &english.facts,
                _ => &m.facts,
            }
        });
        facts.into_iter().flatten().map(GString::from).collect()
    }

    /// A text of the screen in the chosen language.
    #[func]
    fn words(&self, id: GString) -> GString {
        GString::from(&lang::tr_any(&id.to_string()))
    }

    #[func]
    fn is_english(&self) -> bool {
        lang::is_english()
    }

    /// "id" or "en", until the game closes.
    #[func]
    fn use_language(&self, code: GString) {
        lang::use_language(&code.to_string());
    }

    /// Tests and screenshots skip the pauses meant for people.
    #[func]
    fn is_unattended(&self) -> bool {
        ["drive-test", "reset-test", "edge-test", "screenshot"]
            .iter()
            .any(|name| argument(name).is_some())
    }

    /// Hands the car to the player. Call once loading is complete.
    #[func]
    fn begin(&mut self) {
        let Some(world) = self.base().get_world_3d() else {
            return;
        };
        let attended = !self.is_unattended();
        let Some(d) = self.drive.as_mut().filter(|d| !d.started) else {
            return;
        };
        if let Some(how) = d.crossing.resumes.take() {
            d.started = true;
            d.resume(how);
            return;
        }
        d.car.enter(&world);
        // From here on it counts as driving, not loading.
        d.streamer.times = Default::default();
        d.started = true;
        let resumes = d.resumes_at.take();
        // A test begins where its route does.
        if let Some(height) = resumes {
            d.place_on_road(d.car.forward(), Way::At(height));
            d.outing.say(fill(
                "Perjalanan dilanjutkan. Hari ke-{}, pukul {}.",
                &[&d.atmosphere.day, &clock(d.atmosphere.hour)],
            ));
        } else if d.test.is_none() {
            d.put_on_road();
            d.parked = true;
        }
        if attended && resumes.is_none() {
            d.ask_before_start();
        }
        // --menu shows the menu of the car and a message, for screenshots.
        if argument("menu").is_some() {
            d.open_car_menu();
            d.outing.say(tr("Tangki sudah penuh."));
        }
        // --garage shows the garage, and --garage=driver its second row, for
        // screenshots.
        if let Some(row) = argument("garage") {
            d.enter_garage();
            if let Some(g) = d.outing.garage.as_mut().filter(|_| row == "driver") {
                g.show_driver();
            }
        }
        // --big-map opens it, for screenshots.
        d.outing.big_map = argument("big-map").is_some();
        d.camera.stand_aside(number("aside", 0.0) as f32);
        // --park=KIND:RIGHT:FRONT parks beside a building, for tests.
        if let Some(place) = argument("park") {
            d.park_at(&format!("{place}:0:90:0"));
        }
        // --walk=KIND:RIGHT:FRONT:HEIGHT:TURN:PITCH begins on foot there.
        if let Some(place) = argument("walk") {
            d.begin_on_foot(&place);
        }
        d.begin_in_port(&world);
        let (player, hour) = (d.as_player(), d.atmosphere.hour);
        // --traffic-warm=SECONDS lets it run before anybody looks.
        let warm = number("traffic-warm", 0.0);
        d.others.fill(&d.streamer, &player, [hour, warm]);
        // For screenshots: --sleep=HOURS:SHARE begins in the middle of a night.
        if let Some((hours, share)) = argument("sleep").as_deref().and_then(|a| {
            let (hours, share) = a.split_once(':')?;
            Some((hours.parse::<f64>().ok()?, share.parse::<f32>().ok()?))
        }) {
            let car = d.car.pose().position;
            let night = Sleep::new(
                (d.atmosphere.day, d.atmosphere.hour),
                hours,
                car,
                car.up,
                |p| d.streamer.ground_height(p),
            )
            .at(share);
            d.outing.interlude = Some(Interlude::Sleep(night));
        }
    }

    /// For clean screenshots.
    /// Before the window closes.
    #[func]
    fn save_journey(&mut self) {
        if let Some(d) = &mut self.drive {
            d.save_journey();
        }
    }

    #[func]
    fn hides_hud(&self) -> bool {
        argument("no-hud").is_some()
    }

    #[func]
    fn has_begun(&self) -> bool {
        self.drive.as_ref().is_some_and(|d| d.started)
    }

    /// Controls for whatever the driver used last: keyboard, Xbox or PlayStation.
    #[func]
    fn help_text(&self) -> GString {
        let device = self
            .drive
            .as_ref()
            .map_or(Device::Keyboard, |d| d.inputs.device());
        let on_foot = self
            .drive
            .as_ref()
            .is_some_and(|d| d.outing.walker.is_some());
        let photo = self
            .drive
            .as_ref()
            .is_some_and(|d| d.outing.photo.is_some());
        GString::from(&if photo {
            help_photo(device)
        } else {
            help(device, on_foot)
        })
    }

    /// Roads and stops for the map, whenever `map_version` changes.
    #[func]
    fn map_lines(&self) -> VarDictionary {
        self.drive
            .as_ref()
            .map(Drive::map_lines)
            .unwrap_or_default()
    }

    /// Ground or floor below the player. For tests.
    #[func]
    fn floor_height(&self) -> f64 {
        let drive = self.drive.as_ref();
        drive
            .and_then(|d| d.streamer.ground_height(d.player_position().plane()))
            .unwrap_or(f64::NAN)
    }

    /// Puts the walker beside the nearest building of a kind. For tests.
    #[func]
    fn stand_at(&mut self, kind: GString, right: f32, front: f32) {
        if let Some(d) = &mut self.drive {
            d.stand_at(&format!("{kind}:{right}:{front}:0:180:0"));
        }
    }

    /// Turns the walker towards the back of the nearest building. For tests.
    #[func]
    fn face_back(&mut self, kind: GString) {
        if let Some(d) = &mut self.drive {
            d.face(&format!("{kind}:0:0:0:180:0"));
        }
    }

    /// How the others are doing. For tests.
    #[func]
    fn traffic(&self) -> VarDictionary {
        let Some(d) = &self.drive else {
            return VarDictionary::new();
        };
        let r = d.others.report(d.as_player().eye.position);
        vdict! {
            "count" => r.count as i64,
            "hits" => r.hits as i64,
            "tunes" => i64::from(r.tunes),
            "adrift" => r.adrift as i64,
            "near" => r.near as i64,
            "off_lane" => r.off_lane,
            "fastest" => r.fastest,
        }
    }

    /// Drives into the nearest one from behind, this much faster. For tests.
    #[func]
    fn ram(&mut self, faster: f64) -> bool {
        let Some(d) = &mut self.drive else {
            return false;
        };
        let at = d.as_player().eye.position;
        let Some((rear, velocity)) = d.others.target(at) else {
            return false;
        };
        let along = velocity.normalize();
        let from = rear.truncate() - along * 9.0;
        let forward = Vec3::new(along.x as f32, 0.0, -along.y as f32);
        let Some((spot, _, normal)) = nearest_road_spot(&d.streamer, from, forward, Way::Nearest)
        else {
            return false;
        };
        let spot = WorldPos::new(from.x, from.y, spot.up);
        d.others.clear_around(from.extend(spot.up), 6.0);
        d.car.place(spot, forward, normal, d.origin.origin());
        d.car.push(forward * (velocity.length() + faster) as f32);
        d.parked = false;
        true
    }

    /// Values for the HUD. Empty before the drive starts.
    #[func]
    fn hud(&self) -> VarDictionary {
        let Some(d) = &self.drive else {
            return VarDictionary::new();
        };
        let t = d.car.vehicle.telemetry();
        let p = d.player_position();
        let at = d.projection.inverse(p.plane());
        let gear = match (t.gear, t.mode) {
            (Gear::Reverse, _) => "R".to_owned(),
            (Gear::Neutral, _) => "N".to_owned(),
            (Gear::Forward(n), ShiftMode::Automatic) => format!("D{n}"),
            (Gear::Forward(n), ShiftMode::Manual) => format!("M{n}"),
        };
        let mut out = vdict! {
            "car" => &GString::from(&d.car_title()),
            "fuel" => fuel_name(d.car.params.fuel().name),
            "fuel_l" => t.fuel_l,
            "tank_l" => d.car.params.fuel().tank_l,
            "speed_kmh" => t.speed.abs() * 3.6,
            "rpm" => if d.car.vehicle.ignition() { t.rpm } else { 0.0 },
            "max_rpm" => d.car.params.engine().max_rpm,
            "gear" => &GString::from(&gear),
            "latitude" => at.lat,
            "longitude" => at.lon,
            "altitude" => p.up,
            "chunks" => d.streamer.loaded() as i64,
            "synthetic" => d.streamer.island.manifest.synthetic,
            "hour" => d.atmosphere.hour,
            "weather" => &GString::from(d.atmosphere.weather.name()),
            "quality" => &GString::from(d.quality.name()),
            "lights" => &GString::from(d.lights.name()),
        };
        d.describe(&mut out);
        d.describe_map(&mut out);
        out
    }
}

impl DriveWorld {
    /// The loading screen once more, for a trip that is left out.
    fn show_loading(&mut self) {
        let screen = ResourceLoader::singleton()
            .load("res://ui/loading.tscn")
            .and_then(|r| r.try_cast::<PackedScene>().ok())
            .and_then(|s| s.instantiate());
        if let (Some(screen), Some(mut parent)) = (screen, self.base().get_parent()) {
            // It asks this very node things as soon as it is there.
            parent.call_deferred("add_child", &[screen.to_variant()]);
        }
    }

    fn start(&mut self) -> Result<Drive, String> {
        let folder = map_folder();
        let rebuild = |e: String| {
            fill(
                "Map belum bisa dibuka.\n{}\n\nBangun dulu dengan:\ncargo run --release -p map-builder -- build",
                &[&e],
            )
        };
        let attended = !self.is_unattended();
        let planned = argument("map").or_else(|| argument("start")).is_some();
        let is_journey = attended && !planned && start::is_journey();
        let journey = is_journey.then(start::resumed).flatten();
        // --start=LAT,LON begins on the lane nearest to a place.
        let place = argument("start").or_else(start::chosen_place);
        let wanted = place.and_then(|a| {
            let (lat, lon) = a.split_once(',')?;
            Some(geo::LatLon::new(lat.parse().ok()?, lon.parse().ok()?))
        });
        let begins = wanted.or(journey.as_ref().map(Journey::place));
        let start_of = |m: &map_format::RegionManifest| match begins {
            Some(place) => m.island.projection().forward(place),
            None => DVec2::new(m.spawn.east, m.spawn.north),
        };
        let island = Island::read(&folder, start_of).map_err(rebuild)?;
        let manifest = &island.manifest;
        let around = start_of(manifest);
        let wanted = wanted.map(|_| around);
        // --vehicle=ID, as the files in data/vehicles are named.
        let vehicle = match argument("vehicle") {
            Some(id) => vehicles::known(&id).ok_or(format!("no vehicle {id}"))?,
            None if journey.is_some() => journey
                .as_ref()
                .and_then(|j| vehicles::known(&j.vehicle))
                .unwrap_or(VEHICLES[0]),
            None => vehicles::saved_choice()
                .filter(|_| !self.is_unattended())
                .unwrap_or(VEHICLES[0]),
        };

        let testing = argument("drive-test").is_some();
        // A short drive need not know the roads of the whole city.
        let distance = number("distance", f64::INFINITY);
        let reach = if testing {
            ROUTE_REACH.min(distance + START_REACH)
        } else {
            START_REACH
        };
        let route = match testing || wanted.is_some() {
            false => None,
            true => {
                let chunks = manifest
                    .chunks
                    .iter()
                    .map(|c| ChunkId::new(manifest.island, c[0], c[1]))
                    .filter(|id| id.distance_to(around) < reach)
                    .map(|id| read_chunk(&island.chunks, id))
                    .collect::<Result<Vec<_>, _>>()?;
                let other_way = argument("other-way").is_some();
                // --pace=KMH for films; a motorcycle takes four fifths of it.
                let pace = argument("pace").and_then(|v| v.parse::<f64>().ok());
                let route = Route::cover(&chunks, other_way, wanted, pace.map(|v| v / 3.6));
                Some(route.ok_or("map has no lanes")?)
            }
        };
        let place = route.as_ref().map(|r| {
            let s = wanted.map_or(0.0, |p| r.nearest(p, FIRST_LANE));
            (r.at(s), r.direction_at(s))
        });
        let first = number("from", 0.0);
        let climb = route
            .as_ref()
            .map_or(0.0, |r| r.grade_at(first * r.length()));
        let test = match route {
            Some(route) if testing => {
                let options = Options {
                    from: number("from", 0.0),
                    to: number("to", 1.0),
                    distance,
                    report: argument("report"),
                    trace: argument("trace"),
                };
                Some(DriveTest::new(route, options))
            }
            _ => None,
        };
        if let Some(path) = argument("screenshot") {
            self.screenshot = Some(Screenshot {
                path,
                frames_left: number("frames", 30.0) as u32,
                more: if argument("layers").is_some() {
                    vec![Then::Shape, Then::Scene]
                } else if argument("every-look").is_some() {
                    PRESETS.iter().rev().map(|p| Then::Look(p.0)).collect()
                } else {
                    Vec::new()
                },
            });
        }

        let spawn = manifest.spawn;
        let (start, heading) = match (&test, place) {
            _ if let Some(j) = &journey => {
                (WorldPos::new(around.x, around.y, j.height), j.direction())
            }
            (Some(t), _) => t.start(),
            (None, Some(place)) => place,
            (None, None) => {
                let (sin, cos) = spawn.heading_deg.to_radians().sin_cos();
                // Behind the eye, out of the picture.
                let start = fixed_view(|_| None).map(|v| {
                    let (sin, cos) = f64::from(v.yaw).sin_cos();
                    WorldPos::new(v.eye.east - 14.0 * sin, v.eye.north - 14.0 * cos, 0.0)
                });
                (
                    start.unwrap_or(WorldPos::new(spawn.east, spawn.north, 0.0)),
                    DVec2::new(sin, cos),
                )
            }
        };
        let distance = number("origin-distance", ORIGIN_SHIFT_DISTANCE);
        let origin = FloatingOrigin::new(start, distance);
        let mut parent = self.to_gd().upcast::<Node3D>();
        let world = parent.get_world_3d().ok_or("node is not in a world")?;
        let projection = manifest.island.projection();
        // --traffic=0 to 3. Tests are alone on the road unless they ask.
        let level = match argument("traffic") {
            Some(level) => level.parse().unwrap_or(0).min(3),
            None if self.is_unattended() || is_headless() => 0,
            None => saved_level(),
        };
        let others = Others::new(parent.clone(), level, number("traffic-seed", 1.0) as u64)?;
        let look = streamer::Look::load()?;
        let harbour = Harbour::new(
            &island,
            parent.clone(),
            world.get_space(),
            origin.origin(),
            look.clone(),
        )?;
        let streamer = Streamer::new(
            island,
            parent.clone(),
            world.get_space(),
            origin.origin(),
            look,
        );
        let mut car = Car::new(vehicle, None, &mut parent)?;
        // --look=PRESET, as in the garage, with _ for spaces.
        let preset = argument("look").and_then(|text| Look::asked(&text));
        let own = saved_look(vehicle).filter(|_| !self.is_unattended());
        let ready = preset.or(own.is_none().then(Look::stock));
        let ready = ready.map(|l| l.with_air_horns(car.params.air_horns()));
        car.set_look(ready.or(own).unwrap_or_default());
        // --plate=B_1234_XYZ
        let given = argument("plate").map(|p| crate::plate::clean(&p.replace('_', " ")));
        let own = saved_plate(vehicle).filter(|_| !self.is_unattended());
        if let Some(number) = given.or(own) {
            car.set_plate(number);
        }
        let forward = Vec3::new(heading.x as f32, 0.0, -heading.y as f32);
        // A long vehicle put level on a climb would start halfway in the road.
        let normal = (Vec3::Y - forward * climb as f32).normalize();
        car.place(start, forward, normal, origin.origin());
        if let Some(j) = &journey {
            car.vehicle.set_fuel(j.fuel_l);
            car.vehicle.set_mode(j.shift_mode());
        }
        let effects = Effects::new(&mut parent, &mut car);
        let smoke = Smoke::new(&mut parent)?;
        keep_out_of_bounce(&car.node().clone().upcast());
        let mut camera = CameraRig::new(&mut parent);
        camera.fit(&car.shape, car.is_bike());
        camera.snap(car.pose().orientation);
        camera.view = match argument("camera").as_deref() {
            Some("cabin") => View::Cabin,
            Some("high") => View::High,
            Some(v) if v.starts_with("around") => {
                let n: Vec<f32> = v.split(':').skip(1).flat_map(str::parse).collect();
                match n[..] {
                    [turn, height, distance] => View::Around(turn, height, distance),
                    _ => View::Chase,
                }
            }
            _ => View::Chase,
        };
        let weather = argument("weather")
            .and_then(|w| Weather::from_key(&w))
            .or(journey.as_ref().map(Journey::weather))
            .unwrap_or(Weather::Clear);
        let latitude = projection.inverse(start.plane()).lat;
        let hour = number("hour", journey.as_ref().map_or(7.5, |j| j.hour));
        let mut atmosphere =
            Atmosphere::new(self.sun.clone(), &self.environment, hour, weather, latitude)
                .ok_or("scene has no environment")?;
        atmosphere.speed = number("time-speed", atmosphere.speed);
        atmosphere.day = journey.as_ref().map_or(atmosphere.day, |j| j.day);
        let settings = ProjectSettings::singleton();
        let configured = settings
            .get_setting_ex("lintas_nusa/graphics/quality")
            .default_value(&"medium".to_variant())
            .done()
            .to_string();
        let quality = Quality::from_key(&argument("quality").unwrap_or(configured))
            .unwrap_or(Quality::Medium);
        self.apply_quality(quality);
        Ok(Drive {
            atmosphere,
            quality,
            scenery: NearScenery::new(parent.clone(), streamer.models(), world.get_space()),
            signals: Signals::new(parent.clone(), world.get_space())?,
            tolls: Tolls::new(parent.clone(), world.get_space())?,
            road_signs: RoadSigns::new(parent.clone(), world.get_space()),
            // --clock=SECONDS to look at a certain moment of the traffic lights.
            clock: number("clock", 0.0),
            streamer,
            others,
            origin,
            projection,
            car,
            camera,
            inputs: Inputs::new(),
            lights: Switch::Auto,
            // --wiper=slow or fast, for pictures.
            wipers: match argument("wiper").as_deref() {
                Some("slow") => Wipers::Slow,
                Some("fast") => Wipers::Fast,
                _ => Wipers::Off,
            },
            told_of_rain: false,
            storm: Storm::new(&mut parent),
            sound: Sound::new(&mut parent),
            effects,
            blur: MotionBlur::new(&mut self.environment),
            smoke,
            off_road: 0.0,
            last_view: WorldPos::default(),
            filter: ControlFilter::default(),
            test,
            reset_test: argument("reset-test").map(|_| ResetTest::default()),
            edge_test: argument("edge-test").map(|_| EdgeTest::default()),
            started: false,
            parked: false,
            trouble: Trouble::default(),
            outing: Outing::default(),
            harbour,
            crossing: Crossing::default(),
            keeper: is_journey.then(|| Keeper::new(journey.is_some())),
            resumes_at: journey.map(|j| j.height),
            parent,
        })
    }

    fn apply_quality(&mut self, quality: Quality) {
        let viewport = self.base().get_viewport();
        if let (Some(mut viewport), Some(mut environment)) =
            (viewport, self.environment.get_environment())
        {
            quality.apply(&mut viewport, &mut environment);
            // --bounce=on or off, whatever the quality, for comparisons.
            if let Some(bounce) = argument("bounce") {
                quality.bounce_light(bounce == "on", &mut environment);
            }
            // Software Vulkan (lavapipe) loses SSAO, SSIL and SDFGI under MSAA;
            // pictures of those need --msaa=off there.
            if argument("msaa").as_deref() == Some("off") {
                viewport.set_msaa_3d(Msaa::DISABLED);
            }
        }
    }

    fn take_screenshot(&mut self, started: bool) {
        let Some(shot) = &mut self.screenshot else {
            return;
        };
        if !started && argument("loading").is_none() {
            return;
        }
        if shot.frames_left > 0 {
            shot.frames_left -= 1;
            // --photo opens photo mode, once the camera has settled. The layers
            // of one picture need a world that stands still.
            let layers = argument("layers").is_some();
            let still = if layers { MORE_FRAMES } else { 3 };
            if shot.frames_left == still
                && (layers || argument("photo").is_some())
                && let Some(d) = &mut self.drive
                && d.outing.photo.is_none()
            {
                d.start_photo();
            }
            return;
        }
        let path = shot.path.clone();
        let next = shot.more.pop();
        let image = self
            .base()
            .get_viewport()
            .and_then(|v| v.get_texture())
            .and_then(|t| t.get_image());
        let saved = image.is_some_and(|i| i.save_png(&path) == godot::global::Error::OK);
        if let (Some(next), Some(d)) = (next, &mut self.drive) {
            let name = match next {
                Then::Scene => {
                    d.car.become_shape();
                    d.camera.see_past_the_car();
                    "scene"
                }
                Then::Shape => {
                    d.camera.see_only_the_car();
                    "shape"
                }
                Then::Look(name) => {
                    d.car
                        .set_look(Look::preset(name).unwrap_or_else(Look::stock));
                    name
                }
            };
            let first = argument("screenshot").unwrap_or_default();
            let stem = first.trim_end_matches(".png");
            let shot = self.screenshot.as_mut().expect("checked above");
            shot.path = format!("{stem}-{}.png", name.replace(' ', "_"));
            // One less, or the layers would start photo mode again.
            shot.frames_left = MORE_FRAMES - 1;
            return;
        }
        self.screenshot = None;
        let speed = (self.drive.as_ref()).map_or(0.0, |d| d.car.vehicle.telemetry().speed * 3.6);
        let performance = Performance::singleton();
        godot_print!(
            "screenshot {path}: {saved} on {}, {speed:.0} km/h, {} draw calls, {} primitives",
            DisplayServer::singleton().get_name(),
            performance.get_monitor(Monitor::RENDER_TOTAL_DRAW_CALLS_IN_FRAME),
            performance.get_monitor(Monitor::RENDER_TOTAL_PRIMITIVES_IN_FRAME),
        );
        self.base()
            .get_tree()
            .quit_ex()
            .exit_code(i32::from(!saved))
            .done();
    }
}

impl Drive {
    fn drive_buttons(&mut self) {
        if self.inputs.pressed("drive_camera") {
            self.camera.toggle();
        }
        if self.inputs.pressed("map_big") {
            self.outing.big_map = !self.outing.big_map;
        }
        if self.is_sailing() {
            return;
        }
        self.inputs.collect();
        if self.inputs.pressed("drive_reset") {
            self.put_on_road();
        }
        if self.inputs.pressed("drive_lights") {
            self.lights = self.lights.next();
        }
        if self.inputs.pressed("drive_wiper") && !self.car.is_bike() {
            self.wipers = self.wipers.next();
            self.outing.say(match self.wipers {
                _ if !self.car.vehicle.ignition() => tr("Mesin mati, wiper tidak bergerak."),
                Wipers::Off => tr("Wiper mati"),
                Wipers::Slow => tr("Wiper pelan"),
                Wipers::Fast => tr("Wiper cepat"),
            });
        }
        // Once per shower, when the driver can hardly see any more.
        let water = self.car.screen_water();
        if water < 0.05 {
            self.told_of_rain = false;
        } else if water > 0.35
            && !self.told_of_rain
            && self.is_inside()
            && self.wipers == Wipers::Off
        {
            self.told_of_rain = true;
            let key = key_of(self.inputs.device(), "drive_wiper", "X");
            self.outing
                .say(fill("Hujan. Tekan {} untuk menyalakan wiper.", &[&key]));
        }
        if self.inputs.pressed("drive_shift_mode") {
            let mode = match self.car.vehicle.telemetry().mode {
                ShiftMode::Automatic => ShiftMode::Manual,
                ShiftMode::Manual => ShiftMode::Automatic,
            };
            self.car.vehicle.set_mode(mode);
        }
    }

    /// What the drivers around can see of the player.
    pub fn as_player(&self) -> Player {
        let pose = self.car.pose();
        let forward = pose.orientation * Vec3::NEG_Z;
        let forward = DVec3::new(forward.x.into(), (-forward.z).into(), forward.y.into());
        let at = DVec3::new(pose.position.east, pose.position.north, pose.position.up);
        // The middle of the body is not where its weight is.
        let half = f64::from(self.car.shape.size[2]) / 2.0;
        let ahead = f64::from(-self.car.params.body().box_center_m[2]);
        let velocity = self.car.state().velocity;
        let walker = self.on_foot().map(|(p, _)| {
            let p = DVec3::new(p.east, p.north, p.up);
            Actor {
                front: p + DVec3::Y * 0.3,
                rear: p - DVec3::Y * 0.3,
                velocity: DVec2::ZERO,
                width: 0.7,
            }
        });
        let shot = self.camera.shot(self.origin.origin());
        let (sin, cos) = f64::from(shot.yaw).sin_cos();
        let here = self.player_position();
        Player {
            calls: self.outing.is_driving() && self.inputs.held("drive_horn"),
            body: self.car.rid(),
            car: Actor {
                front: at + forward * (ahead + half),
                rear: at + forward * (ahead - half),
                velocity: DVec2::new(velocity.x.into(), (-velocity.z).into()),
                width: self.car.shape.size[0].into(),
            },
            walker,
            eye: Eye {
                position: DVec3::new(here.east, here.north, here.up),
                direction: DVec2::new(sin, cos),
            },
        }
    }

    /// Everybody a barrier may have to open for.
    fn movers(&self) -> Vec<Mover> {
        let car = self.as_player().car;
        let own = Mover {
            front: car.front.truncate(),
            rear: car.rear.truncate(),
            speed: car.velocity.length(),
        };
        let others = self.others.bumpers().map(|(_, front, rear)| Mover {
            front: front.truncate(),
            rear: rear.truncate(),
            speed: 0.0,
        });
        std::iter::once(own).chain(others).collect()
    }

    /// Puts the car on the nearest loaded road, at rest.
    pub fn put_on_road(&mut self) {
        self.place_on_road(self.car.forward(), Way::Nearest);
    }

    /// Does the road ahead run off the map? The sea beside a port does not count.
    fn leaves_the_map(&self, position: WorldPos, velocity: Vec3) -> bool {
        /// From the middle of a car to its bumper, and some.
        const AHEAD: f64 = 4.0;
        let v = DVec2::new(f64::from(velocity.x), -f64::from(velocity.z));
        let to = position.plane() + v.clamp_length_max(1.0) * AHEAD;
        !self.streamer.has_map(to) && !self.harbour.as_ref().is_some_and(|h| h.is_paved(position))
    }

    /// The map has to end somewhere. Back the way the car came.
    fn turn_around(&mut self, velocity: Vec3) {
        let outward = velocity.try_normalize().unwrap_or(self.car.forward());
        self.place_on_road(-outward, Way::Facing);
        self.outing
            .say(tr("Peta berakhir di sini. Mobil diputar balik."));
        if let Some(test) = &mut self.edge_test {
            test.turned();
        }
    }

    fn place_on_road(&mut self, facing: Vec3, way: Way) {
        let here = self.car.pose().position.plane();
        let Some((spot, forward, normal)) = nearest_road_spot(&self.streamer, here, facing, way)
        else {
            godot_warn!("no loaded road near the car");
            return;
        };
        let at = DVec3::new(spot.east, spot.north, spot.up);
        self.others.clear_around(at, 25.0);
        self.car.place(spot, forward, normal, self.origin.origin());
        self.filter = ControlFilter::default();
        self.parked = true;
        self.camera.snap(self.car.pose().orientation);
    }
}
