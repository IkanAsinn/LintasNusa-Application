//! The person at the wheel of a car. The model and `NAME.toml`, with how they
//! sit in every car, are written by `tools/assets/make_people.py`.

use crate::car_model::load;
use crate::convert::{quat_to_godot, to_glam, to_godot};
use crate::grip::{Arm, Hands};
use glam::{Quat, Vec3};
use godot::classes::base_material_3d::{
    AlphaAntiAliasing, CullMode, Feature, Flags, TextureChannel, TextureParam, Transparency,
};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, Material, MeshInstance3D, PackedScene, Skeleton3D, StandardMaterial3D,
};
use godot::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;

const FOLDER: &str = "res://assets/people";

/// Who drives the player's car.
pub const PLAYER: &str = "driver";

/// How a person sits in one vehicle.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Seat {
    /// The model starts at the hips; where they are in the vehicle.
    hips: Vec3,
    /// How far the seat moves to bring the person to the wheel, metres.
    slide: Vec3,
    /// Low and high corners of the boxes that hold the seat, pair after pair.
    seat: Vec<Vec3>,
    /// How far the left and the right hand follow the wheel, degrees.
    follow: [[f32; 2]; 2],
    /// Turns of the bones from the model, around the axes of the vehicle.
    turns: HashMap<String, Quat>,
}

/// Every vehicle a person can drive.
type Seats = HashMap<String, Seat>;

fn seats(text: &str) -> Result<Seats, String> {
    toml::from_str(text).map_err(|e| e.to_string())
}

/// How far a hand rises from the rim to take hold elsewhere, metres: towards
/// the driver and away from the middle of the wheel.
const LIFT: [f32; 2] = [0.045, 0.02];
/// How far the fingers open for it, radians at the first joint.
const OPEN: f32 = 0.75;
/// Share of the turn of the hand that lifts the elbow.
const SWING: f32 = 0.22;
/// Share of that turn in the two halves of the lower arm.
const TWIST: [f32; 2] = [0.35, 0.80];

/// One arm of the skeleton. All bones have the axes of the vehicle at rest.
struct Limb {
    rest: Arm,
    /// Clavicle side to wrist: both halves of the upper and the lower arm.
    chain: [i32; 5],
    places: [Vec3; 5],
    turns: [Quat; 5],
    fingers: Vec<Joint>,
    /// The rim runs this way through the hand.
    along: Vec3,
}

/// First or second joint of a finger.
struct Joint {
    bone: i32,
    /// Which way it opens, and how much of the way.
    opens: f32,
    /// Turns of the bone above it and of its own.
    above: Quat,
    turn: Quat,
}

pub struct Driver {
    root: Gd<Node3D>,
    bones: Gd<Skeleton3D>,
    /// The part of the steering wheel that turns.
    rim: Gd<Node3D>,
    /// Middle of the wheel from the hips, and the line it turns around.
    middle: Vec3,
    axis: Vec3,
    limbs: [Limb; 2],
    hands: Hands,
    first_person: Option<bool>,
}

impl Driver {
    /// Puts the person in the seat and the seat where they reach the wheel.
    pub fn sit(name: &str, id: &str, car: &mut Gd<Node3D>) -> Result<Self, String> {
        let file = format!("{FOLDER}/{name}.toml");
        let text = godot::classes::FileAccess::get_file_as_string(&file).to_string();
        let mut seats = seats(&text).map_err(|e| format!("{file}: {e}"))?;
        let seat = seats
            .remove(id)
            .ok_or_else(|| format!("{name} cannot drive {id}"))?;
        let scene = load::<PackedScene>(&format!("{FOLDER}/{name}.glb"));
        let mut root = scene
            .and_then(|s| s.instantiate())
            .and_then(|n| n.try_cast::<Node3D>().ok())
            .ok_or_else(|| format!("{name} has no model"))?;
        root.set_name("Driver");
        root.set_position(to_godot(seat.hips));
        car.add_child(&root);
        for node in meshes(&root) {
            dress(node);
        }
        slide_seat(car, &seat);
        let mut bones = root
            .find_children_ex("*")
            .type_("Skeleton3D")
            .owned(false)
            .done()
            .get(0)
            .and_then(|n| n.try_cast::<Skeleton3D>().ok())
            .ok_or_else(|| format!("{name} has no bones"))?;
        pose(&mut bones, &seat.turns);
        let rim = car
            .find_child_ex("SteeringWheel")
            .owned(false)
            .done()
            .and_then(|n| n.try_cast::<Node3D>().ok())
            .ok_or("the car has no steering wheel")?;
        let wheel = rim.get_parent_node_3d().ok_or("the wheel is loose")?;
        let middle = to_glam(wheel.get_position()) - seat.hips;
        let axis = to_glam(wheel.get_basis().col_c()).normalize();
        let limbs = [
            limb(&bones, &seat, "L", middle, axis).ok_or("an arm lacks bones")?,
            limb(&bones, &seat, "R", middle, axis).ok_or("an arm lacks bones")?,
        ];
        let mut driver = Self {
            root,
            bones,
            rim,
            middle,
            axis,
            limbs,
            hands: Hands::new(seat.follow.map(|r| r.map(f32::to_radians))),
            first_person: None,
        };
        driver.first_person(false);
        Ok(driver)
    }

    /// Shows only the hands and a little of the arms, as the driver sees them.
    /// The shadow of the whole person stays.
    pub fn first_person(&mut self, on: bool) {
        if self.first_person.replace(on) == Some(on) {
            return;
        }
        for mut node in meshes(&self.root) {
            if node.get_name() == "Hands" {
                node.set_visible(on);
            } else {
                node.set_cast_shadows_setting(if on {
                    ShadowCastingSetting::SHADOWS_ONLY
                } else {
                    ShadowCastingSetting::ON
                });
            }
        }
    }
}

impl Driver {
    /// The person gets out, or comes back.
    pub fn leave(&mut self, away: bool) {
        self.root.set_visible(!away);
    }

    /// Moves the arms with the steering wheel, wherever that has been turned.
    pub fn animate(&mut self, dt: f32) {
        self.hands.follow(self.rim.get_rotation().z, dt);
        for (limb, hand) in self.limbs.iter().zip(self.hands.hands) {
            let turn = Quat::from_axis_angle(self.axis, hand.angle);
            let from_middle = turn * (limb.rest.wrist - self.middle);
            let out = from_middle.reject_from_normalized(self.axis).normalize();
            let lift = (self.axis * LIFT[0] + out * LIFT[1]) * hand.lift;
            let goal = self.middle + from_middle + lift;
            let bent = limb.rest.reach(goal, turn, hand.angle * SWING);
            let shared = |share: f32| Quat::IDENTITY.slerp(bent.twist, share) * bent.lower;
            let own = &limb.turns;
            let turns = [
                bent.upper * own[0],
                bent.upper * own[1],
                shared(TWIST[0]) * own[2],
                shared(TWIST[1]) * own[3],
                turn * own[4],
            ];
            let p = &limb.places;
            let places = [
                p[0],
                p[0] + bent.upper * (p[1] - p[0]),
                bent.elbow,
                bent.elbow + bent.lower * (p[3] - p[2]),
                bent.wrist,
            ];
            // Every bone is given from the one above it.
            let above = self.bones.get_bone_parent(limb.chain[0]);
            let mut parent = (
                Quat::IDENTITY,
                to_glam(self.bones.get_bone_global_rest(above).origin),
            );
            for (i, bone) in limb.chain.into_iter().enumerate() {
                let back = parent.0.inverse();
                self.bones
                    .set_bone_pose_rotation(bone, quat_to_godot((back * turns[i]).normalize()));
                self.bones
                    .set_bone_pose_position(bone, to_godot(back * (places[i] - parent.1)));
                parent = (turns[i], places[i]);
            }
            for joint in &limb.fingers {
                let open = Quat::from_axis_angle(limb.along, joint.opens * OPEN * hand.lift);
                let own = joint.above.inverse() * open * joint.turn;
                self.bones
                    .set_bone_pose_rotation(joint.bone, quat_to_godot(own.normalize()));
            }
        }
    }
}

/// Turns the bones as this vehicle needs them.
fn pose(bones: &mut Gd<Skeleton3D>, turns: &HashMap<String, Quat>) {
    let turn = |bones: &Gd<Skeleton3D>, bone: i32| {
        let name = bones.get_bone_name(bone).to_string();
        turns.get(&name).copied().unwrap_or(Quat::IDENTITY)
    };
    for bone in 0..bones.get_bone_count() {
        let above = bones.get_bone_parent(bone);
        let up = if above < 0 {
            Quat::IDENTITY
        } else {
            turn(bones, above)
        };
        let own = (up.inverse() * turn(bones, bone)).normalize();
        bones.set_bone_pose_rotation(bone, quat_to_godot(own));
    }
}

/// An arm of a posed person.
fn limb(bones: &Gd<Skeleton3D>, seat: &Seat, side: &str, middle: Vec3, axis: Vec3) -> Option<Limb> {
    let find = |name: &str| {
        let bone = bones.find_bone(&format!("{name}_{side}"));
        (bone >= 0).then_some(bone)
    };
    let place = |bone: i32| to_glam(bones.get_bone_global_pose(bone).origin);
    let turn = |name: &str| {
        let turn = seat.turns.get(&format!("{name}_{side}"));
        turn.map_or(Quat::IDENTITY, |q| q.normalize())
    };
    let mut chain = [0; 5];
    let names = [
        "upperarm01",
        "upperarm02",
        "lowerarm01",
        "lowerarm02",
        "wrist",
    ];
    for (bone, name) in chain.iter_mut().zip(names) {
        *bone = find(name)?;
    }
    let places = chain.map(place);
    // The rim at the hand, from the knuckle of the middle finger.
    let knuckle = place(find("finger3-1")?);
    let out = (knuckle - middle).reject_from_normalized(axis);
    let rim = middle + out;
    let along = axis.cross(out).normalize();
    let mut fingers = Vec::new();
    for finger in 2..=5 {
        for (joint, share) in [(1, 1.0), (2, 0.8)] {
            let bone = find(&format!("finger{finger}-{joint}"))?;
            let next = place(find(&format!("finger{finger}-{}", joint + 1))?) - place(bone);
            // Opening swings the finger outwards, away from the middle.
            let outwards = along.cross(next).dot(rim - middle).signum();
            let above = match joint {
                1 => turn("wrist"),
                _ => turn(&format!("finger{finger}-{}", joint - 1)),
            };
            fingers.push(Joint {
                bone,
                opens: outwards * share,
                above,
                turn: turn(&format!("finger{finger}-{joint}")),
            });
        }
    }
    Some(Limb {
        rest: Arm {
            shoulder: places[0],
            elbow: places[2],
            wrist: places[4],
        },
        chain,
        places,
        turns: names.map(turn),
        fingers,
        along,
    })
}

fn meshes(root: &Gd<Node3D>) -> Vec<Gd<MeshInstance3D>> {
    root.find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done()
        .iter_shared()
        .map(|n| n.cast())
        .collect()
}

fn dress(mut node: Gd<MeshInstance3D>) {
    let Some(mesh) = node.get_mesh() else { return };
    for i in 0..mesh.get_surface_count() {
        let name = mesh
            .surface_get_material(i)
            .map(|m| m.get_name().to_string())
            .unwrap_or_default();
        node.set_surface_override_material(i, &material(&name));
    }
}

fn material(name: &str) -> Gd<Material> {
    let mut m = StandardMaterial3D::new_gd();
    let mut picture = |slot: TextureParam, file: &str| {
        let texture = load::<godot::classes::Texture2D>(&format!("{FOLDER}/{file}.webp"));
        m.set_texture(slot, texture.as_ref());
    };
    let (roughness, specular) = match name {
        "skin" | "hands" | "wrists" => {
            picture(TextureParam::ALBEDO, "skin_color");
            picture(TextureParam::NORMAL, "skin_normal");
            picture(TextureParam::ROUGHNESS, "skin_rough");
            m.set_feature(Feature::NORMAL_MAPPING, true);
            m.set_roughness_texture_channel(TextureChannel::GREEN);
            if name == "wrists" {
                // The arm fades out behind the wrist. Never write its depth:
                // clear skin in the depth pass hung the software renderer.
                m.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
                m.set_transparency(Transparency::ALPHA);
                // After the glass of the car.
                m.set_render_priority(1);
            }
            (1.0, 0.35)
        }
        "clothes" => {
            picture(TextureParam::ALBEDO, "clothes_color");
            picture(TextureParam::NORMAL, "clothes_normal");
            m.set_feature(Feature::NORMAL_MAPPING, true);
            m.set_cull_mode(CullMode::DISABLED);
            (0.92, 0.25)
        }
        "shoes" => {
            picture(TextureParam::ALBEDO, "shoes");
            (0.55, 0.4)
        }
        "eye" => {
            picture(TextureParam::ALBEDO, "eye");
            (0.14, 0.3)
        }
        "lashes" => {
            picture(TextureParam::ALBEDO, name);
            m.set_transparency(Transparency::ALPHA);
            m.set_cull_mode(CullMode::DISABLED);
            (0.8, 0.2)
        }
        _ => {
            picture(TextureParam::ALBEDO, name);
            m.set_transparency(Transparency::ALPHA_SCISSOR);
            m.set_alpha_scissor_threshold(0.30);
            m.set_alpha_antialiasing(AlphaAntiAliasing::ALPHA_TO_COVERAGE);
            m.set_cull_mode(CullMode::DISABLED);
            (0.75, 0.25)
        }
    };
    m.set_roughness(roughness);
    m.set_specular(specular);
    m.upcast()
}

/// Moves the driver's seat in a copy of the cabin: the model has it too far
/// from the wheel for this person.
fn slide_seat(car: &Gd<Node3D>, seat: &Seat) {
    let Some(mut cabin) = car.try_get_node_as::<MeshInstance3D>("Cabin") else {
        return;
    };
    let Some(mesh) = cabin.get_mesh() else { return };
    let held = |at: Vec3| {
        let inside = |b: &[Vec3]| at.cmpge(b[0]).all() && at.cmple(b[1]).all();
        seat.seat.chunks_exact(2).any(inside)
    };
    let slide = to_godot(seat.slide);
    let mut moved = ArrayMesh::new_gd();
    for i in 0..mesh.get_surface_count() {
        let mut arrays = mesh.surface_get_arrays(i);
        let slot = ArrayType::VERTEX.ord() as usize;
        let mut points: PackedVector3Array = arrays.at(slot).to();
        for p in points.as_mut_slice() {
            if held(Vec3::new(p.x, p.y, p.z)) {
                *p += slide;
            }
        }
        arrays.set(slot, &points.to_variant());
        moved.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    }
    cabin.set_mesh(&moved);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicles::VEHICLES;

    #[test]
    fn the_player_can_drive_every_car() {
        let godot = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../godot");
        let file = godot.join(format!("assets/people/{PLAYER}.toml"));
        let seats = seats(&std::fs::read_to_string(file).expect("seats")).expect("seats");
        for id in VEHICLES {
            let fit = godot.join(format!("assets/cars/{id}/fit.toml"));
            let fit = std::fs::read_to_string(fit).expect(id);
            // A motorcycle has its own rider.
            assert_eq!(
                seats.contains_key(id),
                fit.contains("steering_wheel"),
                "{id}"
            );
        }
        for (id, seat) in &seats {
            assert_eq!(seat.seat.len() % 2, 0, "{id}");
            assert!(
                seat.turns.values().all(|q| (q.length() - 1.0).abs() < 1e-3),
                "{id}"
            );
            for [low, high] in seat.follow {
                assert!(low <= -25.0 && high >= 25.0, "{id}: a hand can hold on");
            }
        }
    }
}
