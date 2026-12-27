//! One vehicle on a floor under an open sky, to check models without the map.
//! `res://scenes/showroom.tscn -- --vehicle=ID --out=/abs/prefix`
//! `--inside` looks around the cabin instead of the outside.
//! `--driver` puts a sample person at the wheel and looks at them instead.
//! `--shot=N` takes only that picture of them. `--turn=T` steers from -1 to 1,
//! and `--sweep=N` takes N pictures, 24 per second, of a drive through bends,
//! or with `--shift` of every gear up, down again, and reverse.

use crate::camera::View;
use crate::car::Model;
use crate::car_model::Lights;
use crate::custom::{Look, Slot};
use crate::drive_world::argument;
use crate::driver::Driver;
use crate::vehicles::{self, VEHICLES};
use glam::Vec3;
use godot::classes::{Camera3D, INode3D, MeshInstance3D};
use godot::prelude::*;
use vehicle_core::Gear;

/// Frames before the first picture, and between two.
const SETTLE: u32 = 6;

/// Degrees clockwise from behind, height of the eye, and distance as a share
/// of the length of the car.
const VIEWS: [View; 6] = [
    View::Around(215.0, 1.0, 1.35),
    View::Around(270.0, 0.5, 1.45),
    View::Around(180.0, 0.6, 1.25),
    View::Around(35.0, 1.1, 1.35),
    View::Around(0.0, 0.6, 1.25),
    View::Cabin,
];

/// Where to look with `--inside`: from the eyes of the driver in metres, and
/// the direction.
const INSIDE: [([f32; 3], [f32; 3]); 5] = [
    ([0.0, 0.0, 0.0], [-0.30, -0.30, -1.0]),
    ([0.0, 0.0, 0.0], [-0.42, -0.85, -0.62]),
    ([0.0, 0.0, 0.0], [0.75, -0.75, -0.55]),
    ([0.0, 0.0, 0.0], [-1.0, -0.45, -0.10]),
    ([-0.35, 0.02, -0.35], [0.12, -0.45, 1.0]),
];

/// Where to look with `--driver`: eye and target from the eyes of the driver
/// in metres, and degrees from top to bottom. The first is what they see,
/// and the fourth is from their own eyes.
const PERSON: [([f32; 3], [f32; 3], f32); 11] = [
    ([0.0, 0.0, 0.0], [0.0, -0.42, -0.62], 75.0),
    ([1.55, 0.10, -0.50], [0.0, -0.17, -0.10], 38.0),
    ([-0.85, 0.30, -2.90], [0.0, -0.13, 0.0], 17.0),
    ([-0.16, 0.05, -0.62], [0.0, 0.03, 0.05], 32.0),
    ([-0.80, 0.05, -0.30], [0.0, -0.28, -0.12], 62.0),
    ([-0.02, -0.16, -0.20], [-0.17, -0.44, -0.50], 34.0),
    ([0.02, -0.12, -0.20], [0.18, -0.31, -0.54], 34.0),
    ([-0.05, 0.02, 0.05], [-0.26, -0.42, -0.42], 62.0),
    ([-0.95, 0.12, -0.75], [-0.12, -0.36, -0.22], 58.0),
    // These two are from the knob of the gear lever.
    ([0.22, 0.30, 0.30], [0.0, 0.0, 0.02], 34.0),
    ([-0.42, 0.10, -0.14], [0.0, 0.0, 0.03], 34.0),
];

/// Pictures per second of `--sweep`.
const SWEEP: f32 = 24.0;

/// How far the wheel is turned after some seconds of `--sweep`: gentle bends,
/// then a corner to the right and one to the left.
fn sweep(time: f32) -> f32 {
    const TURNS: [(f32, f32); 9] = [
        (0.0, 0.0),
        (0.8, 0.09),
        (1.8, -0.09),
        (2.5, 0.0),
        (4.3, 0.75),
        (5.8, 0.0),
        (7.6, -0.75),
        (9.1, 0.0),
        (10.0, 0.0),
    ];
    let after = TURNS.iter().position(|(t, _)| *t > time);
    let Some(i) = after.filter(|i| *i > 0) else {
        return 0.0;
    };
    let ((t0, a), (t1, b)) = (TURNS[i - 1], TURNS[i]);
    let x = (time - t0) / (t1 - t0);
    a + (b - a) * x * x * (3.0 - 2.0 * x)
}

/// The gear after some seconds of `--shift`.
fn shifting(time: f32, gears: usize) -> Gear {
    let step = (time / 1.25) as usize;
    match step {
        0 => Gear::Neutral,
        n if n <= gears => Gear::Forward(n as u8),
        n if n < 2 * gears => Gear::Forward((2 * gears - n) as u8),
        n if n == 2 * gears => Gear::Reverse,
        _ => Gear::Neutral,
    }
}

#[derive(GodotClass)]
#[class(init, base = Node3D)]
struct Showroom {
    gears: usize,
    base: Base<Node3D>,
    driver: Option<Driver>,
    model: Option<(Model, vehicles::Shape)>,
    middle: f32,
    camera: Option<Gd<Camera3D>>,
    frame: u32,
}

#[godot_api]
impl INode3D for Showroom {
    fn ready(&mut self) {
        let wanted = argument("vehicle").unwrap_or_default();
        let id = vehicles::known(&wanted).unwrap_or(VEHICLES[0]);
        let loaded = vehicles::params(id).and_then(|p| Ok((Model::load(id, &p)?, p)));
        let ((mut model, fit), params) = match loaded {
            Ok(found) => found,
            Err(e) => {
                godot_error!("{e}");
                self.base().get_tree().quit();
                return;
            }
        };
        let look = argument("look").and_then(|text| Look::asked(&text));
        let mut look = look.unwrap_or_else(Look::stock);
        // --tailgate=NAME, as in the garage.
        if let Some(name) = argument("tailgate") {
            look.choose(Slot::Tailgate, &name.replace('_', " "));
        }
        self.gears = params.gears();
        model.set_look(&look);
        // --plate=B_1234_XYZ
        if let Some(number) = argument("plate") {
            model.set_plate(&crate::plate::clean(&number.replace('_', " ")));
        }
        let on = argument("lights").is_some();
        let lights = Lights {
            head: on,
            brake: on,
            reverse: false,
        };
        model.set_lights(lights, true);
        model.animate(0.0, on, 0.0);
        let wheels = params.wheels();
        self.middle = (wheels[0][1] + wheels[wheels.len() - 1][1]) / 2.0;
        for (i, [x, z, radius]) in wheels.iter().copied().enumerate() {
            let steer = if z < 0.0 { number("steer") } else { 0.0 };
            model.pose_wheel(&params, i, Vec3::new(x, fit.ground + radius, z), steer, 0.3);
        }
        if let Model::Bike(bike) = &mut model {
            bike.pose_rider(number("foot"), 0.0);
        }
        if let Some(name) = argument("driver") {
            let name = if name.is_empty() { "driver" } else { &name };
            match Driver::sit(name, id, params.gears(), model.root()) {
                Ok(driver) => {
                    self.driver = Some(driver);
                    // The usual sun leaves the face in the dark.
                    let mut sun: Gd<Node3D> = self.base().get_node_as("Sun");
                    sun.set_rotation_degrees(Vector3::new(-32.0, 140.0, 0.0));
                }
                Err(e) => godot_error!("{e}"),
            }
        }
        self.base_mut().add_child(&*model.root());
        let mut floor: Gd<MeshInstance3D> = self.base().get_node_as("Floor");
        floor.set_position(Vector3::new(0.0, fit.ground, 0.0));
        let mut camera = Camera3D::new_alloc();
        camera.set_near(0.06);
        self.base_mut().add_child(&camera);
        camera.make_current();
        self.camera = Some(camera);
        self.model = Some((model, fit));
    }

    fn process(&mut self, _dt: f64) {
        let Some((model, fit)) = &mut self.model else {
            return;
        };
        let person = self.driver.is_some();
        let only = argument("shot").filter(|_| person);
        let only = only.and_then(|n| n.parse::<usize>().ok());
        let film = argument("sweep").filter(|_| person);
        let film = film.and_then(|n| n.parse::<u32>().ok());
        let shot = match film {
            Some(length) if self.frame < length => only.unwrap_or(0),
            Some(_) => usize::MAX,
            None => (self.frame / SETTLE) as usize + only.unwrap_or(0),
        };
        let inside = argument("inside").is_some();
        let views = match only {
            _ if inside => INSIDE.len(),
            Some(n) => (n + 1).min(PERSON.len()),
            None if person => PERSON.len(),
            None => VIEWS.len(),
        };
        if shot >= views {
            self.base().get_tree().quit();
            return;
        }
        let view = if inside || person {
            &View::Cabin
        } else {
            &VIEWS[shot]
        };
        if let Some(driver) = &mut self.driver {
            let shift = argument("shift");
            let turn = match film {
                Some(_) if shift.is_some() => 0.0,
                Some(_) => sweep(self.frame as f32 / SWEEP),
                None => number("turn"),
            };
            if let Model::Car(car) = model {
                if film.is_some() || self.frame > 0 {
                    car.pose_steering_wheel(turn);
                } else {
                    // Turned in steps, so that the hands can follow.
                    for step in 1..=120 {
                        car.pose_steering_wheel(turn * step as f32 / 120.0);
                        driver.animate(1.0 / 60.0);
                    }
                }
            }
            let time = self.frame as f32 / SWEEP;
            match shift.as_deref() {
                // --shift=TIME stops the film there.
                Some(at) if film.is_none() => {
                    for step in 0..(at.parse().unwrap_or(0.0) * 60.0) as u32 {
                        if self.frame == 0 {
                            driver.gear(shifting(step as f32 / 60.0, self.gears));
                            driver.animate(1.0 / 60.0);
                        }
                    }
                }
                Some(_) => driver.gear(shifting(time, self.gears)),
                None => {}
            }
            driver.animate(if film.is_some() { 1.0 / SWEEP } else { 0.0 });
            driver.first_person(inside || matches!(shot, 0 | 5 | 6 | 7));
        }
        if let Model::Bike(bike) = model {
            bike.first_person(!matches!(view, View::Around(..)));
        }
        let middle = Vec3::new(0.0, fit.ground + fit.size[1] * 0.45, self.middle);
        let (eye, target, fov) = match *view {
            View::Around(degrees, height, share) => {
                let a = degrees.to_radians();
                let away = share * fit.size[2].max(fit.size[1] * 1.9);
                let side = Vec3::new(-a.sin(), 0.0, a.cos()) * away;
                (
                    middle + side + Vec3::Y * height * fit.size[1] * 0.5,
                    middle,
                    42.0,
                )
            }
            _ if inside => {
                let (from, to) = INSIDE[shot];
                let eye = fit.eyes + Vec3::from(from);
                (eye, eye + Vec3::from(to), 68.0)
            }
            _ if person => {
                let (from, to, fov) = PERSON[shot];
                let knob = self.driver.as_ref().map(Driver::knob).filter(|_| shot > 8);
                let face = self.driver.as_ref().map(Driver::face);
                let knob = face.filter(|_| shot == 3).or(knob);
                let start = knob.unwrap_or(fit.eyes);
                (start + Vec3::from(from), start + Vec3::from(to), fov)
            }
            _ if fit.eyes.x < 0.1 => (fit.eyes, fit.eyes + Vec3::new(0.0, -0.40, -1.0), 82.0),
            _ => (fit.eyes, fit.eyes + Vec3::new(-0.25, -0.16, -1.0), 82.0),
        };
        if let Some(camera) = &mut self.camera {
            camera.set_fov(fov);
            camera.look_at_from_position(to_v(eye), to_v(target));
        }
        if film.is_some() || self.frame % SETTLE == SETTLE - 1 {
            let out = argument("out").unwrap_or_default();
            let path = match film {
                Some(_) => format!("{out}{:04}.png", self.frame),
                None => format!("{out}{shot}.png"),
            };
            let image = self
                .base()
                .get_viewport()
                .and_then(|v| v.get_texture())
                .and_then(|t| t.get_image());
            if let Some(image) = image {
                let _ = image.save_png(&path);
            }
        }
        self.frame += 1;
    }
}

fn number(name: &str) -> f32 {
    argument(name).and_then(|v| v.parse().ok()).unwrap_or(0.0)
}

fn to_v(p: Vec3) -> Vector3 {
    crate::convert::to_godot(p)
}
