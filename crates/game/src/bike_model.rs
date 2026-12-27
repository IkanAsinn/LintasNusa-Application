//! A motorcycle and its rider as they are drawn. Models come from
//! `tools/assets/bikekit.py`; the limbs of the rider are bent here.

use crate::car_model::{
    CAR_PART, LAMPS, Lights, coat_look, glow_color, ground_shade, head_beam, lamp_material,
    light_lamps, load, material, parts_of, rim_look, show_dials, show_shape, textured,
};
use crate::convert::{quat_to_godot, to_godot};
use crate::custom::{Look, Slot};
use crate::vehicles::{self, BikeFit};
use glam::{Mat3, Quat, Vec3};
use godot::classes::base_material_3d::{CullMode, Transparency};
use godot::classes::{
    Decal, Material, MeshInstance3D, OmniLight3D, PackedScene, ShaderMaterial, SpotLight3D,
    StandardMaterial3D,
};
use godot::prelude::*;

/// Lengths of the rider in metres, as in `bikekit.py`.
const THIGH: f32 = 0.43;
const SHIN: f32 = 0.42;
const ARM: f32 = 0.29;
const FOREARM: f32 = 0.265;
const SHOULDER: Vec3 = Vec3::new(0.175, 0.44, 0.012);
const HIP: f32 = 0.095;
const NECK: Vec3 = Vec3::new(0.0, 0.525, 0.0);
/// Eyes in the helmet.
const EYES: Vec3 = Vec3::new(0.0, 0.125, -0.10);
/// Ankle above the sole.
const ANKLE: f32 = 0.085;
/// A parked bike leans on its side stand.
const PARKED: f32 = 0.16;

/// Joint in the middle of a limb of two parts, bent towards `hint`, and the end
/// it really reaches.
fn bend(from: Vec3, to: Vec3, first: f32, second: f32, hint: Vec3) -> (Vec3, Vec3) {
    let way = to - from;
    let long = way.length().clamp(0.05, (first + second) * 0.998);
    let along = way.normalize_or(Vec3::NEG_Y);
    let share = (first * first - second * second + long * long) / (2.0 * long);
    let aside = (first * first - share * share).max(0.0).sqrt();
    let out = (hint - along * hint.dot(along)).normalize_or(Vec3::X);
    (from + along * share + out * aside, from + along * long)
}

/// A part that hangs down from `from`, turned towards `to`. Its x axis stays as
/// close to `side` as it can.
fn hang(from: Vec3, to: Vec3, side: Vec3) -> Transform3D {
    let y = (from - to).normalize_or(Vec3::Y);
    let x = (side - y * side.dot(y)).normalize_or(Vec3::X);
    let z = x.cross(y);
    Transform3D::new(
        Basis::from_cols(to_godot(x), to_godot(y), to_godot(z)),
        to_godot(from),
    )
}

/// How the rider sits: all joints for a turn of the bars and a foot on the
/// ground.
pub struct Posture {
    pub torso: Quat,
    pub shoulders: [Vec3; 2],
    pub elbows: [Vec3; 2],
    pub hands: [Vec3; 2],
    pub hips: [Vec3; 2],
    pub knees: [Vec3; 2],
    pub ankles: [Vec3; 2],
}

impl Posture {
    /// `steer` clockwise from above, `foot` 1 with the left foot on the road.
    pub fn new(fit: &BikeFit, steering: Quat, foot: f32) -> Self {
        let r = &fit.rider;
        // The shoulders follow the bars a little.
        let across = steering * Vec3::X;
        let twist = (-across.z).atan2(across.x) * 0.35;
        let torso = Quat::from_rotation_y(twist) * Quat::from_rotation_x(-r.lean);
        let side = [-1.0f32, 1.0];
        let mirror = |p: Vec3, s: f32| Vec3::new(p.x * s, p.y, p.z);
        let grips = side.map(|s| fit.head + steering * (mirror(r.grip, s) - fit.head));
        let shoulders: [Vec3; 2] = std::array::from_fn(|i| {
            let shoulder = r.hip + torso * mirror(SHOULDER, side[i]);
            let way = grips[i] - shoulder;
            // A shoulder blade slides forward for the last bit.
            let missing = way.length() - (ARM + FOREARM) * 0.985;
            shoulder + way.normalize_or(Vec3::NEG_Y) * missing.clamp(0.0, 0.05)
        });
        let hips = side.map(|s| r.hip + Vec3::X * HIP * s);
        let ground = Vec3::new(-0.27, fit.ground + ANKLE, r.hip.z - 0.13);
        let swing = Vec3::X * -0.12 * (foot * (1.0 - foot) * 4.0);
        let peg = mirror(r.peg, -1.0);
        let feet = [peg.lerp(ground, foot) + swing, r.peg];
        let arms: [_; 2] = std::array::from_fn(|i| {
            let hint = Vec3::new(side[i] * 0.9, -0.75, 0.35);
            bend(shoulders[i], grips[i], ARM, FOREARM, hint)
        });
        let legs: [_; 2] = std::array::from_fn(|i| {
            let hint = Vec3::new(side[i] * 0.22, 0.55, -1.0);
            bend(hips[i], feet[i], THIGH, SHIN, hint)
        });
        Self {
            torso,
            shoulders,
            elbows: arms.map(|a| a.0),
            hands: arms.map(|a| a.1),
            hips,
            knees: legs.map(|l| l.0),
            ankles: legs.map(|l| l.1),
        }
    }
}

struct Rider {
    all: Gd<Node3D>,
    torso: Gd<MeshInstance3D>,
    helmet: Gd<MeshInstance3D>,
    /// Upper arm, forearm, thigh, shin and boot; left, then right.
    limbs: [[Gd<MeshInstance3D>; 5]; 2],
}

pub struct BikeModel {
    pub root: Gd<Node3D>,
    /// Everything that leans on the side stand.
    tilt: Gd<Node3D>,
    pub fit: BikeFit,
    steer: Gd<Node3D>,
    fork: Gd<Node3D>,
    swing: Gd<Node3D>,
    pub wheels: [Gd<Node3D>; 2],
    stand: Gd<MeshInstance3D>,
    rider: Rider,
    dials: Gd<MeshInstance3D>,
    lamps: Vec<(&'static str, Gd<MeshInstance3D>)>,
    beam: Gd<SpotLight3D>,
    pub coats: Vec<Gd<ShaderMaterial>>,
    pub rims: Gd<ShaderMaterial>,
    plate: Gd<ShaderMaterial>,
    glow: Vec<Gd<OmniLight3D>>,
    ground_shade: Gd<Decal>,
    look: Look,
    clock: f32,
    steering: Quat,
    foot: f32,
    parked: f32,
    away: bool,
}

/// Turn of the bars around the tilted head, clockwise from above.
pub fn steering(steer: f32, rake: f32) -> Quat {
    Quat::from_axis_angle(Vec3::new(0.0, rake.cos(), rake.sin()), -steer)
}

impl BikeModel {
    pub fn new(id: &str, fit: &BikeFit, max_rpm: f32) -> Self {
        let mut root = Node3D::new_alloc();
        root.set_name("Bike");
        let mut tilt = Node3D::new_alloc();
        root.add_child(&tilt);
        let open = |path: String| {
            load::<PackedScene>(&path)
                .and_then(|s| s.instantiate())
                .expect("every motorcycle has a model")
        };
        let scene = open(format!("{}/model.glb", vehicles::folder(id)));
        let person = open(format!("{}/model.glb", vehicles::folder("rider")));
        let take = |from: &Gd<Node>, name: &str, material: Gd<Material>| {
            let mut node = MeshInstance3D::new_alloc();
            let mesh = from.get_node_as::<MeshInstance3D>(name).get_mesh();
            node.set_mesh(&mesh.expect("parts have a mesh"));
            node.set_material_override(&material);
            node.set_name(name);
            node
        };
        let coat = material("car_part");
        let rims = material("car_part");
        let paint = || coat.clone().upcast::<Material>();

        let mut steer = Node3D::new_alloc();
        steer.set_position(to_godot(fit.head));
        steer.add_child(&take(&scene, "Steer", paint()));
        let mut fork = Node3D::new_alloc();
        fork.set_position(to_godot(fit.hubs[0] - fit.head));
        fork.add_child(&take(&scene, "ForkLower", paint()));
        steer.add_child(&fork);
        let mut swing = Node3D::new_alloc();
        swing.set_position(to_godot(fit.swing));
        swing.add_child(&take(&scene, "Swing", paint()));
        tilt.add_child(&steer);
        tilt.add_child(&swing);
        tilt.add_child(&take(&scene, "Frame", paint()));
        let mut stand = take(&scene, "Stand", paint());
        stand.set_position(to_godot(fit.stand));
        tilt.add_child(&stand);

        let wheels = ["WheelFront", "WheelRear"].map(|name| {
            let mut hub = Node3D::new_alloc();
            hub.add_child(&take(&scene, name, rims.clone().upcast()));
            hub
        });
        fork.add_child(&wheels[0]);
        let mut hub = wheels[1].clone();
        hub.set_position(to_godot(fit.hubs[1] - fit.swing));
        swing.add_child(&hub);

        let mut clear = StandardMaterial3D::new_gd();
        clear.set_transparency(Transparency::ALPHA);
        clear.set_cull_mode(CullMode::DISABLED);
        clear.set_albedo(Color::from_rgba(0.10, 0.11, 0.12, 0.30));
        clear.set("roughness", &0.03.to_variant());
        clear.set("metallic_specular", &0.6.to_variant());
        // What belongs to the bars on one bike belongs to the frame on another.
        let mut on = |name: &str, material: Gd<Material>, turns: bool| {
            let node = take(&scene, name, material);
            if turns {
                steer.add_child(&node);
            } else {
                tilt.add_child(&node);
            }
            node
        };
        on("Glass", clear.upcast(), fit.lamp_turns);
        let plate = textured("car_plate", "print", "plate");
        on("Plates", plate.clone().upcast(), false);
        let (face, speed, rpm) = if max_rpm < 12_000.0 {
            ("dials_moped", 140.0f32, 10_000.0f32)
        } else {
            ("dials_sport", 320.0, 18_000.0)
        };
        let mut faces = textured("car_dials", "face", face);
        faces.set_shader_parameter("top_speed", &speed.to_variant());
        faces.set_shader_parameter("top_rpm", &rpm.to_variant());
        let dials = on("Dials", faces.upcast(), true);
        let lamps = LAMPS
            .iter()
            .filter(|(name, ..)| scene.has_node(*name))
            .map(|&(name, color, unlit)| {
                let turns = fit.lamp_turns && matches!(name, "LampMain" | "LampDay");
                (name, on(name, lamp_material(color, unlit).upcast(), turns))
            })
            .collect();

        let mut beam = head_beam();
        beam.set("light_energy", &30.0.to_variant());
        if fit.lamp_turns {
            beam.set_position(to_godot(fit.beam - fit.head));
            steer.add_child(&beam);
        } else {
            beam.set_position(to_godot(fit.beam));
            tilt.add_child(&beam);
        }

        // The rider. The helmet takes the paint of the bike, without patterns.
        let dress = material("car_part");
        let mut all = Node3D::new_alloc();
        let mut wear = |name: &str| {
            let node = take(&person, name, dress.clone().upcast());
            all.add_child(&node);
            node
        };
        let torso = wear("Torso");
        let helmet = wear(&fit.rider.helmet);
        let limbs = [0, 1].map(|_| ["UpperArm", "Forearm", "Thigh", "Shin", "Boot"].map(&mut wear));
        tilt.add_child(&all);
        scene.free();
        person.free();

        let glow = [-0.35f32, 0.35]
            .map(|back| {
                let mut light = OmniLight3D::new_alloc();
                light.set_position(Vector3::new(0.0, fit.ground + 0.22, back));
                light.set("omni_range", &1.8.to_variant());
                light.set("light_specular", &0.2.to_variant());
                light.set_visible(false);
                tilt.add_child(&light);
                light
            })
            .to_vec();
        for mut part in parts_of(&root) {
            part.set_layer_mask(CAR_PART);
        }
        let shade = [fit.size[0] * 0.55, fit.size[2] * 0.86];
        let ground_shade = ground_shade(shade, fit.ground, 0.0, 0.34);
        root.add_child(&ground_shade);
        let mut model = Self {
            root,
            tilt,
            fit: fit.clone(),
            steer,
            fork,
            swing,
            wheels,
            stand,
            rider: Rider {
                all,
                torso,
                helmet,
                limbs,
            },
            dials,
            lamps,
            beam,
            coats: vec![coat, dress],
            rims,
            glow,
            ground_shade,
            plate,
            look: Look::stock(),
            clock: 0.0,
            steering: Quat::IDENTITY,
            foot: 1.0,
            parked: 0.0,
            away: false,
        };
        model.pose_rider(1.0, 0.0);
        model
    }

    /// Like that of a car: only the shape, and the lamps.
    pub fn become_shape(&self) {
        self.ground_shade.clone().set_visible(false);
        show_shape(&self.root);
    }

    /// `hub` in the axes of the bike.
    pub fn pose_wheel(&mut self, i: usize, hub: Vec3, steer: f32, angle: f32, rake: f32) {
        let spin = Basis::from_axis_angle(Vector3::RIGHT, -angle);
        self.wheels[i].set_basis(spin);
        if i == 0 {
            self.steering = steering(steer, rake);
            self.steer
                .set_basis(Basis::from_quaternion(quat_to_godot(self.steering)));
            // The lower legs slide along the tilted tubes.
            let up = (hub.y - self.fit.hubs[0].y) / rake.cos();
            let slide = Vec3::new(0.0, rake.cos(), rake.sin()) * up;
            self.fork
                .set_position(to_godot(self.fit.hubs[0] - self.fit.head + slide));
        } else {
            let angle = |p: Vec3| {
                let d = p - self.fit.swing;
                d.y.atan2(d.z)
            };
            let turn = angle(self.fit.hubs[1]) - angle(hub);
            self.swing.set_rotation(Vector3::new(turn, 0.0, 0.0));
        }
    }

    /// Left foot on the ground from 0 to 1, and the lean of the bike to the right.
    pub fn pose_rider(&mut self, foot: f32, lean: f32) {
        self.foot = foot;
        let torso = self.sit();
        // The head stays closer to upright than the bike.
        let r = &self.fit.rider;
        let look = Quat::from_rotation_z(lean * 0.55) * Quat::from_rotation_y(-lean * 0.35);
        let head = look * Quat::from_rotation_x(-r.head);
        self.rider.helmet.set_transform(Transform3D::new(
            Basis::from_quaternion(quat_to_godot(head)),
            to_godot(r.hip + torso * NECK),
        ));
    }

    fn sit(&mut self) -> Quat {
        let p = Posture::new(&self.fit, self.steering, self.foot);
        self.rider.torso.set_transform(Transform3D::new(
            Basis::from_quaternion(quat_to_godot(p.torso)),
            to_godot(self.fit.rider.hip),
        ));
        for (i, [upper, fore, thigh, shin, boot]) in self.rider.limbs.iter_mut().enumerate() {
            let across = self.steering * Vec3::X;
            upper.set_transform(hang(p.shoulders[i], p.elbows[i], Vec3::X));
            fore.set_transform(hang(p.elbows[i], p.hands[i], across));
            thigh.set_transform(hang(p.hips[i], p.knees[i], Vec3::X));
            shin.set_transform(hang(p.knees[i], p.ankles[i], Vec3::X));
            // Soles are flat on the peg; toes point down a little when stretched.
            let toes = if i == 0 {
                0.10 * (1.0 - self.foot)
            } else {
                0.10
            };
            boot.set_transform(Transform3D::new(
                Basis::from_axis_angle(Vector3::RIGHT, -toes),
                to_godot(p.ankles[i]),
            ));
        }
        p.torso
    }

    /// The rider gets off and leaves the bike on its stand, or comes back.
    pub fn leave(&mut self, away: bool) {
        self.away = away;
        self.rider.all.set_visible(!away);
    }

    /// In the view of the rider the helmet would be in the way.
    pub fn first_person(&mut self, on: bool) {
        self.rider.helmet.set_visible(!on);
    }

    pub fn set_plate(&mut self, number: &str) {
        self.plate
            .set_shader_parameter("print", &crate::plate::picture(number).to_variant());
    }

    pub fn set_look(&mut self, look: &Look) {
        self.look = *look;
        for (i, m) in self.coats.iter_mut().enumerate() {
            coat_look(m, look);
            if i == 1 {
                m.set_shader_parameter("pattern", &0i64.to_variant());
            }
        }
        rim_look(&mut self.rims, look);
    }

    pub fn animate(&mut self, dt: f32, night: f32) {
        self.clock = (self.clock + dt) % 600.0;
        let wanted = f32::from(u8::from(self.away));
        self.parked += (wanted - self.parked) * (dt * 5.0).min(1.0);
        let turn = Mat3::from_rotation_z(PARKED * self.parked);
        let foot = Vec3::Y * self.fit.ground;
        self.tilt.set_transform(Transform3D::new(
            Basis::from_axis_angle(Vector3::BACK, PARKED * self.parked),
            to_godot(foot - turn * foot),
        ));
        // Folded up along the frame while riding.
        self.stand
            .set_rotation(Vector3::new(-1.35 * (1.0 - self.parked), 0.0, 0.0));
        let glow = self.look.get(Slot::Glow);
        for light in &mut self.glow {
            light.set_visible(glow > 0 && night > 0.02);
            light.set_color(glow_color(glow, self.clock));
            light.set("light_energy", &(1.6 * night).to_variant());
        }
    }

    pub fn set_dials(&mut self, speed_kmh: f32, rpm: f32, lit: bool) {
        show_dials(&mut self.dials, speed_kmh, rpm, lit);
    }

    pub fn set_lights(&mut self, lights: Lights, daylight: bool) {
        light_lamps(&mut self.lamps, lights, daylight);
        self.beam.set_visible(lights.head);
    }
}

/// Where the rider looks from.
pub fn eyes(fit: &BikeFit) -> Vec3 {
    fit.rider.hip + Quat::from_rotation_x(-fit.rider.lean) * NECK + EYES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limbs_keep_their_length() {
        let from = Vec3::new(0.1, 0.9, 0.2);
        for to in [
            Vec3::new(0.1, 0.4, 0.1),
            Vec3::new(0.4, 0.8, -0.2),
            Vec3::new(3.0, 0.0, 0.0),
        ] {
            let (middle, end) = bend(from, to, THIGH, SHIN, Vec3::NEG_Z);
            assert!((middle.distance(from) - THIGH).abs() < 1e-4);
            assert!((middle.distance(end) - SHIN).abs() < 1e-4);
        }
    }
}
