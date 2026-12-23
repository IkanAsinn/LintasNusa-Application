//! The car as it is drawn: a fictional SUV from `tools/assets/make_car.py`.

use glam::Vec3;
use godot::classes::{
    Material, MeshInstance3D, PackedScene, ResourceLoader, Shader, ShaderMaterial, SpotLight3D,
    Texture2D,
};
use godot::prelude::*;
use std::f32::consts::PI;
use vehicle_core::WHEELS;

/// Driver's eyes relative to the centre of mass. The driver sits on the right.
pub const DRIVER_EYES: Vec3 = Vec3::new(0.37, 0.79, 0.16);

/// One pass of the wipers, there and back.
const WIPE_SECONDS: f32 = 1.5;
/// How far they turn. The glass shader knows the same number.
const WIPE_ANGLE: f32 = 1.62;
const WIPERS: [f32; 2] = [0.58, 0.02];

/// What the driver and the weather switch on. Brightness from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lights {
    pub head: bool,
    pub brake: bool,
    pub reverse: bool,
}

pub struct CarModel {
    pub root: Gd<Node3D>,
    wheels: [Gd<Node3D>; WHEELS],
    steering_rim: Gd<Node3D>,
    dials: Gd<MeshInstance3D>,
    glass: Gd<MeshInstance3D>,
    wipers: [Gd<Node3D>; 2],
    wipe: f32,
    lamps: Vec<(&'static str, Gd<MeshInstance3D>)>,
    beams: Vec<Gd<SpotLight3D>>,
}

fn load<T: Inherits<godot::classes::Resource>>(path: &str) -> Option<Gd<T>> {
    ResourceLoader::singleton().load(path)?.try_cast().ok()
}

fn material(shader: &str) -> Gd<ShaderMaterial> {
    let mut m = ShaderMaterial::new_gd();
    if let Some(shader) = load::<Shader>(&format!("res://shaders/{shader}.gdshader")) {
        m.set_shader(&shader);
    }
    m
}

fn textured(shader: &str, parameter: &str, texture: &str) -> Gd<ShaderMaterial> {
    let mut m = material(shader);
    let texture = load::<Texture2D>(&format!("res://assets/car/{texture}.webp"));
    m.set_shader_parameter(parameter, &texture.to_variant());
    m
}

impl CarModel {
    pub fn new() -> Self {
        let mut root = Node3D::new_alloc();
        root.set_name("Car");
        let scene = load::<PackedScene>("res://assets/car/raizan.glb")
            .and_then(|s| s.instantiate())
            .expect("the car model is part of the project");
        let part = |name: &str| -> Gd<MeshInstance3D> { scene.get_node_as(name) };
        let mut place = |name: &str, material: &Gd<ShaderMaterial>| {
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(&part(name).get_mesh().expect("car parts have a mesh"));
            node.set_material_override(&material.clone().upcast::<Material>());
            node.set_name(name);
            root.add_child(&node);
            node
        };

        let paint = textured("car_body", "mask", "mask");
        place("Body", &paint);
        let mut plain_paint = textured("car_body", "mask", "mask");
        plain_paint.set_shader_parameter("masked", &false.to_variant());
        place("Mirrors", &plain_paint);
        let mut lining = textured("car_body", "mask", "mask");
        lining.set_shader_parameter("lining", &true.to_variant());
        place("Lining", &lining);
        let parts = material("car_part");
        for name in ["Outside", "Housings", "Cabin"] {
            place(name, &parts);
        }
        place("Plates", &textured("car_plate", "print", "plate"));
        let dials = place("Dials", &textured("car_dials", "face", "dials"));

        const LAMPS: [(&str, [f32; 3], [f32; 3]); 7] = [
            ("LampMain", [1.0, 0.95, 0.86], [0.75, 0.77, 0.80]),
            ("LampDay", [0.93, 0.97, 1.0], [0.70, 0.71, 0.73]),
            ("LampTurn", [1.0, 0.45, 0.05], [0.60, 0.40, 0.22]),
            ("LampTail", [1.0, 0.03, 0.01], [0.42, 0.02, 0.02]),
            ("LampBrake", [1.0, 0.03, 0.01], [0.42, 0.02, 0.02]),
            ("LampReverse", [1.0, 0.98, 0.93], [0.72, 0.70, 0.70]),
            ("LampTurnRear", [1.0, 0.45, 0.05], [0.60, 0.30, 0.15]),
        ];
        let lamps = LAMPS
            .iter()
            .map(|&(name, color, unlit)| {
                let mut m = material("car_lamp");
                let rgb = |c: [f32; 3]| Color::from_rgb(c[0], c[1], c[2]).to_variant();
                m.set_shader_parameter("color", &rgb(color));
                m.set_shader_parameter("unlit", &rgb(unlit));
                (name, place(name, &m))
            })
            .collect();

        // The glass is the body once more, drawn where the mask has windows.
        let mut glass = MeshInstance3D::new_alloc();
        glass.set_name("Glass");
        glass.set_mesh(&part("Body").get_mesh().expect("the body has a mesh"));
        let glass_material = textured("car_glass", "mask", "mask");
        glass.set_material_override(&glass_material.upcast::<Material>());
        root.add_child(&glass);

        let under = |parent: &mut Gd<Node3D>, name: &str| {
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(&part(name).get_mesh().expect("car parts have a mesh"));
            node.set_material_override(&parts.clone().upcast::<Material>());
            parent.add_child(&node);
            node
        };
        let mut steering_wheel = Node3D::new_alloc();
        steering_wheel.set_position(Vector3::new(0.37, 0.435, -0.395));
        steering_wheel.set_rotation(Vector3::new(-0.42, 0.0, 0.0));
        let steering_rim = under(&mut steering_wheel, "SteeringWheel").upcast();
        root.add_child(&steering_wheel);

        let wheels = std::array::from_fn(|i| {
            let mut hub = Node3D::new_alloc();
            let mut wheel = under(&mut hub, "Wheel");
            if i % 2 == 0 {
                // The bright side of the rim is modelled for the right.
                wheel.set_rotation(Vector3::new(0.0, PI, 0.0));
            }
            root.add_child(&hub);
            hub
        });
        let wipers = std::array::from_fn(|_| {
            let mut pivot = Node3D::new_alloc();
            under(&mut pivot, "Wiper");
            root.add_child(&pivot);
            pivot
        });
        let beams = [-0.67f32, 0.67]
            .map(|x| {
                let mut beam = SpotLight3D::new_alloc();
                beam.set_position(Vector3::new(x, 0.17, -2.32));
                beam.set_rotation(Vector3::new(-0.035, 0.0, 0.0));
                beam.set_color(Color::from_rgb(1.0, 0.93, 0.82));
                beam.set("spot_range", &95.0.to_variant());
                beam.set("spot_angle", &36.0.to_variant());
                beam.set("spot_attenuation", &0.9.to_variant());
                beam.set("spot_angle_attenuation", &1.6.to_variant());
                beam.set("light_energy", &26.0.to_variant());
                beam.set("shadow_enabled", &true.to_variant());
                beam.set("shadow_bias", &0.05.to_variant());
                if let Some(cut) = load::<Texture2D>("res://assets/car/beam.webp") {
                    beam.set_projector(&cut);
                }
                beam.set_visible(false);
                root.add_child(&beam);
                beam
            })
            .to_vec();
        scene.free();
        let mut model = Self {
            root,
            wheels,
            steering_rim,
            dials,
            glass,
            wipers,
            wipe: 0.0,
            lamps,
            beams,
        };
        model.pose_wipers(0.0);
        model
    }

    pub fn pose_wheel(&mut self, i: usize, hub: Vec3, steer: f32, angle: f32) {
        // Steering is clockwise from above, rolling forward is about -X.
        let basis = Basis::from_axis_angle(Vector3::UP, -steer)
            * Basis::from_axis_angle(Vector3::RIGHT, -angle);
        self.wheels[i].set_transform(Transform3D::new(basis, crate::convert::to_godot(hub)));
    }

    /// `turn` from -1 (left) to 1 (right).
    pub fn pose_steering_wheel(&mut self, turn: f32) {
        self.steering_rim
            .set_rotation(Vector3::new(0.0, 0.0, -turn * 7.5));
    }

    pub fn set_dials(&mut self, speed_kmh: f32, rpm: f32, lit: bool) {
        for (name, value) in [
            ("speed", speed_kmh),
            ("rpm", rpm),
            ("lit", f32::from(u8::from(lit))),
        ] {
            self.dials
                .set_instance_shader_parameter(name, &value.to_variant());
        }
    }

    pub fn set_lights(&mut self, lights: Lights, daylight: bool) {
        let on = |on: bool, glow: f32| if on { glow } else { 0.0 };
        // By day a lamp has to outshine the sun to be seen.
        let day = if daylight { 1.8 } else { 1.0 };
        for (name, node) in &mut self.lamps {
            let glow = match *name {
                "LampMain" => on(lights.head, 16.0),
                "LampDay" => 3.0 * day,
                "LampTail" => on(lights.head, 2.2),
                "LampBrake" => on(lights.brake, 7.0 * day),
                "LampReverse" => on(lights.reverse, 4.0 * day),
                _ => 0.0,
            };
            node.set_instance_shader_parameter("glow", &glow.to_variant());
        }
        for beam in &mut self.beams {
            beam.set_visible(lights.head);
        }
    }

    /// The wipers finish their pass after the rain has stopped.
    pub fn wipe(&mut self, raining: bool, dt: f32) {
        if raining || self.wipe > 0.0 {
            self.wipe += dt / WIPE_SECONDS;
            if self.wipe >= 1.0 {
                self.wipe = if raining { self.wipe - 1.0 } else { 0.0 };
            }
            let angle = WIPE_ANGLE * 0.5 * (1.0 - (self.wipe * 2.0 * PI).cos());
            self.pose_wipers(angle);
        }
    }

    pub fn wiper(&self) -> f32 {
        self.wipe
    }

    fn pose_wipers(&mut self, angle: f32) {
        const LENGTH: f32 = 0.55;
        let at = |p: Vec3| crate::convert::to_godot(p);
        for (pivot, x) in self.wipers.iter_mut().zip(WIPERS) {
            // The ends of the blade follow the curve of the glass.
            let foot = windscreen(x, 0.02);
            let (sin, cos) = angle.sin_cos();
            let tip = windscreen(x - LENGTH * cos, 0.02 + LENGTH * sin);
            let along = (tip - foot).normalize();
            let inward = Vec3::new(0.0, -0.78, 0.625);
            let across = along.cross(inward).normalize();
            let inward = across.cross(along);
            let basis = Basis::from_cols(at(across), at(along), at(inward));
            pivot.set_transform(Transform3D::new(basis, at(foot - inward * 0.022)));
        }
        let back = if self.wipe > 0.5 { 1.0 } else { 0.0 };
        for (name, value) in [("wiper_angle", angle), ("wiper_back", back)] {
            self.glass
                .set_instance_shader_parameter(name, &value.to_variant());
        }
    }
}

/// Point on the windscreen: metres to the right, and metres up along the glass.
/// Same curve as in `make_car.py`.
fn windscreen(x: f32, up: f32) -> Vec3 {
    let bend = 0.115 * (x / 0.7).powi(2);
    Vec3::new(x, 0.405 + 0.625 * up, -1.015 + bend + 0.78 * up)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wipers_stay_on_the_windscreen() {
        for x in WIPERS {
            for step in 0..=10 {
                let angle = WIPE_ANGLE * step as f32 / 10.0;
                let tip = windscreen(x - 0.55 * angle.cos(), 0.02 + 0.55 * angle.sin());
                assert!(tip.x.abs() < 0.70, "{tip}");
                assert!((0.40..0.86).contains(&tip.y), "{tip}");
            }
        }
        const { assert!(WIPE_ANGLE < 1.7) };
    }
}
