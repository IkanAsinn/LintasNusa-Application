//! The person at the wheel of a car. The model and `seats.toml`, with how
//! they sit in every car, are written by `tools/assets/make_people.py`.

use crate::car_model::load;
use crate::convert::{quat_to_godot, to_glam, to_godot};
use crate::grip::{Arm, Hands, Shift, slot};
use glam::{Quat, Vec2, Vec3};
use godot::classes::base_material_3d::{
    AlphaAntiAliasing, CullMode, Feature, Flags, TextureChannel, TextureParam, Transparency,
};
use godot::classes::file_access::ModeFlags;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::mesh::{ArrayType, BlendShapeMode, PrimitiveType};
use godot::classes::{
    ArrayMesh, FileAccess, Material, Mesh, MeshInstance3D, PackedScene, Skeleton3D,
    StandardMaterial3D, SurfaceTool,
};
use godot::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::f32::consts::PI;
use vehicle_core::Gear;

const FOLDER: &str = "res://assets/people";

/// Who can drive the player's car: folder and name in the garage.
pub const PEOPLE: [(&str, &str); 5] = [
    ("driver", "Abang berkaus biru"),
    ("young_man", "Pemuda berkaus merah"),
    ("woman", "Mbak berkuncir"),
    ("old_man", "Kakek berbatik"),
    ("trucker", "Sopir truk"),
];

/// The driver chosen last time.
const CHOICE: &str = "user://driver.txt";

/// Place in `PEOPLE` of the driver chosen last time.
pub fn saved_choice() -> usize {
    if !FileAccess::file_exists(CHOICE) {
        return 0;
    }
    let name = FileAccess::get_file_as_string(CHOICE).to_string();
    PEOPLE
        .iter()
        .position(|p| p.0 == name.trim())
        .unwrap_or_default()
}

pub fn save_choice(who: usize) {
    if let Some(mut file) = FileAccess::open(CHOICE, ModeFlags::WRITE) {
        file.store_string(PEOPLE[who].0);
    }
}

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
    lever: Lever,
}

/// The gear lever of a vehicle and a left hand on it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lever {
    /// With a clutch; otherwise it slides in a straight gate.
    manual: bool,
    /// Where it turns and the middle of its knob.
    pivot: Vec3,
    knob: Vec3,
    /// Corners of the box that holds it.
    low: Vec3,
    high: Vec3,
    /// Turn of the body that brings the hand there.
    sway: Quat,
    /// The left elbow and wrist, and the left ankle with the clutch down, from
    /// the hips.
    elbow: Vec3,
    wrist: Vec3,
    clutch: Vec3,
    /// Turns of the bones of the hand, like those of the seat.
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

/// How far a manual lever goes to the side and ahead, of its length.
const THROW: Vec2 = Vec2::new(0.11, 0.15);
/// How far an automatic lever goes from drive to reverse, metres.
const GATE: f32 = 0.036;
/// The hand rises this far on its way to the lever: up and to the driver.
const OVER: [f32; 2] = [0.035, 0.05];
/// How far the toes go down with the clutch, radians.
const TOES: f32 = 0.35;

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

/// A joint of a finger.
struct Joint {
    bone: i32,
    /// Which way it opens, and how much of the way.
    opens: f32,
    /// Turns of the bone above it and of its own, on the wheel.
    above: Quat,
    turn: Quat,
    /// Turn from the bone above on the gear lever.
    on_lever: Quat,
}

/// The left leg: both halves of the upper leg, the lower leg and the foot.
struct Leg {
    rest: Arm,
    chain: [i32; 4],
    places: [Vec3; 4],
    turns: [Quat; 4],
}

/// What moves when the driver changes gear.
struct Stick {
    seat: Lever,
    /// The lever itself, taken out of the cabin.
    node: Option<Gd<MeshInstance3D>>,
    leg: Leg,
    /// The bone the body leans from, and where it is.
    waist: i32,
    hinge: Vec3,
    /// The neck, which keeps the eyes on the road, and its turn.
    neck: i32,
    neck_turn: Quat,
    hand: Quat,
    /// How far the elbow swings out for it, radians.
    swing: f32,
    slot: Vec2,
    gears: usize,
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
    stick: Stick,
    shift: Shift,
    first_person: Option<bool>,
    /// The cabin and how it was before the seat moved for this person.
    cabin: Option<(Gd<MeshInstance3D>, Gd<Mesh>)>,
}

impl Driver {
    /// Puts the person in the seat and the seat where they reach the wheel.
    /// `gears` is how many there are forward.
    pub fn sit(name: &str, id: &str, gears: usize, car: &mut Gd<Node3D>) -> Result<Self, String> {
        let file = format!("{FOLDER}/{name}/seats.toml");
        let text = FileAccess::get_file_as_string(&file).to_string();
        let mut seats = seats(&text).map_err(|e| format!("{file}: {e}"))?;
        let seat = seats
            .remove(id)
            .ok_or_else(|| format!("{name} cannot drive {id}"))?;
        let scene = load::<PackedScene>(&format!("{FOLDER}/{name}/model.glb"));
        let mut root = scene
            .and_then(|s| s.instantiate())
            .and_then(|n| n.try_cast::<Node3D>().ok())
            .ok_or_else(|| format!("{name} has no model"))?;
        root.set_name("Driver");
        root.set_position(to_godot(seat.hips));
        car.add_child(&root);
        for node in meshes(&root) {
            dress(node, name);
        }
        let cabin = car.try_get_node_as::<MeshInstance3D>("Cabin");
        let cabin = cabin.and_then(|c| c.get_mesh().map(|mesh| (c, mesh)));
        let lever = cabin
            .as_ref()
            .and_then(|(cabin, mesh)| rebuild_cabin(cabin.clone(), mesh, &seat));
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
        let hands = Hands::new(seat.follow.map(|r| r.map(f32::to_radians)));
        let mut stick = stick(&bones, seat, lever, gears).ok_or("the body lacks bones")?;
        let arm = limbs[0]
            .rest
            .swayed(stick.hinge, stick.seat.sway.normalize());
        stick.swing = arm.swing(stick.seat.elbow, stick.seat.wrist);
        let mut driver = Self {
            root,
            bones,
            rim,
            middle,
            axis,
            limbs,
            hands,
            stick,
            shift: Shift::default(),
            first_person: None,
            cabin,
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
    /// Makes room for another person.
    pub fn get_out(self) {
        if let Some((mut cabin, mesh)) = self.cabin {
            cabin.set_mesh(&mesh);
        }
        let lever = self.stick.node.map(|n| n.upcast::<Node>());
        for mut node in [Some(self.root.upcast::<Node>()), lever]
            .into_iter()
            .flatten()
        {
            if let Some(mut above) = node.get_parent() {
                above.remove_child(&node);
            }
            node.queue_free();
        }
    }

    /// The person gets out, or comes back.
    pub fn leave(&mut self, away: bool) {
        self.root.set_visible(!away);
    }

    /// Between the eyes.
    pub fn face(&self) -> Vec3 {
        let head = self.bones.find_bone("head");
        let head = to_glam(self.bones.get_bone_global_pose(head).origin);
        to_glam(self.root.get_position()) + head + Vec3::new(0.0, 0.085, -0.085)
    }

    /// The knob of the gear lever as it was built.
    pub fn knob(&self) -> Vec3 {
        self.stick.seat.knob
    }

    /// The gear the lever should be in.
    pub fn gear(&mut self, gear: Gear) {
        self.stick.slot = slot(gear, self.stick.gears, self.stick.seat.manual);
    }

    /// Moves the arms with the steering wheel, wherever that has been turned,
    /// and the left one to the gear lever if that has to move.
    pub fn animate(&mut self, dt: f32) {
        self.shift.follow(self.stick.slot, self.hands.hold(), dt);
        let away = self.shift.away();
        if self.shift.there() {
            // It takes hold again where it rests.
            self.hands.hands[0] = Default::default();
        }
        self.hands.follow(self.rim.get_rotation().z, away, dt);
        let knob = self.stick.pose(&mut self.bones, &self.shift);
        let share = self.shift.share();
        let sway = Quat::IDENTITY.slerp(self.stick.seat.sway.normalize(), share);
        let hinge = self.stick.hinge;
        let swayed = |p: Vec3| hinge + sway * (p - hinge);
        for (i, (limb, hand)) in self.limbs.iter().zip(self.hands.hands).enumerate() {
            let share = if i == 0 { share } else { 0.0 };
            let turn = Quat::from_axis_angle(self.axis, hand.angle);
            let from_middle = turn * (limb.rest.wrist - self.middle);
            let out = from_middle.reject_from_normalized(self.axis).normalize();
            let lift = (self.axis * LIFT[0] + out * LIFT[1]) * hand.lift;
            let goal = self.middle + from_middle + lift;
            let on_lever = self.stick.seat.wrist + knob;
            let over = (Vec3::Y * OVER[0] + self.axis * OVER[1]) * (share * PI).sin();
            let goal = goal.lerp(on_lever, share) + over;
            let palm = (turn * limb.turns[4]).slerp(self.stick.hand, share);
            // The body takes the arm along before it bends.
            let own = limb.turns.map(|q| sway * q);
            let rest = limb.rest.swayed(hinge, sway);
            let swing = hand.angle * SWING * (1.0 - share) + self.stick.swing * share;
            let bent = rest.reach(goal, palm * own[4].inverse(), swing);
            let shared = |share: f32| Quat::IDENTITY.slerp(bent.twist, share) * bent.lower;
            let turns = [
                bent.upper * own[0],
                bent.upper * own[1],
                shared(TWIST[0]) * own[2],
                shared(TWIST[1]) * own[3],
                palm,
            ];
            let p = limb.places.map(swayed);
            let places = [
                p[0],
                p[0] + bent.upper * (p[1] - p[0]),
                bent.elbow,
                bent.elbow + bent.lower * (p[3] - p[2]),
                bent.wrist,
            ];
            let above = rest_of(&self.bones, self.bones.get_bone_parent(limb.chain[0]));
            place_chain(
                &mut self.bones,
                (sway, swayed(above)),
                &limb.chain,
                &turns,
                &places,
            );
            let opening = hand.lift.max((share * PI).sin());
            for joint in &limb.fingers {
                let open = Quat::from_axis_angle(limb.along, joint.opens * OPEN * opening);
                let own = joint.above.inverse() * open * joint.turn;
                let own = own.normalize().slerp(joint.on_lever, share);
                self.bones
                    .set_bone_pose_rotation(joint.bone, quat_to_godot(own.normalize()));
            }
        }
    }
}

impl Stick {
    /// Moves the lever, the body and the clutch foot. Returns how far the knob
    /// is from where it was built.
    fn pose(&mut self, bones: &mut Gd<Skeleton3D>, shift: &Shift) -> Vec3 {
        let high = self.seat.knob.y - self.seat.pivot.y;
        let ahead = Vec3::NEG_Z * shift.at.y;
        let knob = if self.seat.manual {
            (Vec3::X * shift.at.x * THROW.x + ahead * THROW.y) * high
        } else {
            ahead * GATE
        };
        if let Some(node) = &mut self.node {
            node.set_blend_shape_value(0, knob.x);
            node.set_blend_shape_value(1, knob.z);
        }
        let sway = Quat::IDENTITY.slerp(self.seat.sway.normalize(), shift.share());
        bones.set_bone_pose_rotation(self.waist, quat_to_godot(sway));
        let neck = sway.inverse() * self.neck_turn;
        bones.set_bone_pose_rotation(self.neck, quat_to_godot(neck));
        if self.seat.manual {
            let (leg, down) = (&self.leg, shift.clutch());
            let goal = leg.rest.wrist.lerp(self.seat.clutch, down);
            let bent = leg.rest.reach(goal, Quat::IDENTITY, 0.0);
            let (p, own) = (&leg.places, &leg.turns);
            let toes = Quat::IDENTITY.slerp(Quat::from_rotation_x(-TOES), down);
            let turns = [
                bent.upper * own[0],
                bent.upper * own[1],
                bent.lower * own[2],
                toes * own[3],
            ];
            let places = [
                p[0],
                p[0] + bent.upper * (p[1] - p[0]),
                bent.elbow,
                bent.wrist,
            ];
            let above = rest_of(bones, bones.get_bone_parent(leg.chain[0]));
            place_chain(bones, (Quat::IDENTITY, above), &leg.chain, &turns, &places);
        }
        knob
    }
}

fn rest_of(bones: &Gd<Skeleton3D>, bone: i32) -> Vec3 {
    to_glam(bones.get_bone_global_rest(bone).origin)
}

/// Every bone is given from the one above it; `parent` is above the first.
fn place_chain(
    bones: &mut Gd<Skeleton3D>,
    mut parent: (Quat, Vec3),
    chain: &[i32],
    turns: &[Quat],
    places: &[Vec3],
) {
    for ((bone, turn), place) in chain.iter().zip(turns).zip(places) {
        let back = parent.0.inverse();
        bones.set_bone_pose_rotation(*bone, quat_to_godot((back * *turn).normalize()));
        bones.set_bone_pose_position(*bone, to_godot(back * (*place - parent.1)));
        parent = (*turn, *place);
    }
}

fn stick(
    bones: &Gd<Skeleton3D>,
    seat: Seat,
    node: Option<Gd<MeshInstance3D>>,
    gears: usize,
) -> Option<Stick> {
    let find = |name: &str| {
        let bone = bones.find_bone(name);
        (bone >= 0).then_some(bone)
    };
    let turn = |name: &str| {
        let turn = seat.turns.get(name);
        turn.map_or(Quat::IDENTITY, |q| q.normalize())
    };
    let names = ["upperleg01_L", "upperleg02_L", "lowerleg01_L", "foot_L"];
    let mut chain = [0; 4];
    for (bone, name) in chain.iter_mut().zip(names) {
        *bone = find(name)?;
    }
    let places = chain.map(|b| to_glam(bones.get_bone_global_pose(b).origin));
    let waist = find("spine05")?;
    let hand = seat.lever.turns.get("wrist_L")?.normalize();
    Some(Stick {
        node,
        leg: Leg {
            rest: Arm {
                shoulder: places[0],
                elbow: places[2],
                wrist: places[3],
            },
            chain,
            places,
            turns: names.map(turn),
        },
        waist,
        hinge: rest_of(bones, waist),
        neck: find("neck02")?,
        neck_turn: turn("neck02"),
        hand,
        swing: 0.0,
        slot: Vec2::ZERO,
        gears,
        seat: seat.lever,
    })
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
    for finger in 1..=5 {
        for (joint, share) in [(1, 1.0), (2, 0.8), (3, 0.0)] {
            let name = |joint: i32| match joint {
                0 => "wrist".to_string(),
                _ => format!("finger{finger}-{joint}"),
            };
            let bone = find(&name(joint))?;
            let next = match joint {
                3 => Vec3::ZERO,
                _ => place(find(&name(joint + 1))?) - place(bone),
            };
            // Opening swings the finger outwards, away from the middle.
            let outwards = match finger {
                1 => 0.0,
                _ => along.cross(next).dot(rim - middle).signum(),
            };
            let above = turn(&name(joint - 1));
            let held = |joint: i32| {
                let turn = seat.lever.turns.get(&format!("{}_{side}", name(joint)));
                turn.map_or(Quat::IDENTITY, |q| q.normalize())
            };
            fingers.push(Joint {
                bone,
                opens: outwards * share,
                above,
                turn: turn(&name(joint)),
                on_lever: (held(joint - 1).inverse() * held(joint)).normalize(),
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

fn dress(mut node: Gd<MeshInstance3D>, who: &str) {
    let Some(mesh) = node.get_mesh() else { return };
    for i in 0..mesh.get_surface_count() {
        let name = mesh
            .surface_get_material(i)
            .map(|m| m.get_name().to_string())
            .unwrap_or_default();
        node.set_surface_override_material(i, &material(who, &name));
    }
}

fn material(who: &str, name: &str) -> Gd<Material> {
    let mut m = StandardMaterial3D::new_gd();
    let mut picture = |slot: TextureParam, file: &str| {
        let texture = load::<godot::classes::Texture2D>(&format!("{FOLDER}/{who}/{file}.webp"));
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

/// Makes a copy of the cabin with the driver's seat nearer to the wheel: the
/// model has it too far away for this person. The gear lever becomes a part of
/// its own, which is returned.
fn rebuild_cabin(
    mut cabin: Gd<MeshInstance3D>,
    mesh: &Gd<Mesh>,
    seat: &Seat,
) -> Option<Gd<MeshInstance3D>> {
    let held = |at: Vec3| {
        let inside = |b: &[Vec3]| at.cmpge(b[0]).all() && at.cmple(b[1]).all();
        seat.seat.chunks_exact(2).any(inside)
    };
    let slide = to_godot(seat.slide);
    let mut moved = ArrayMesh::new_gd();
    let mut stick = ArrayMesh::new_gd();
    stick.set_blend_shape_mode(BlendShapeMode::RELATIVE);
    for name in ["Aside", "Ahead"] {
        stick.add_blend_shape(name);
    }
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
        let order = ArrayType::INDEX.ord() as usize;
        let corners: PackedInt32Array = arrays.at(order).try_to().unwrap_or_default();
        let (lever, rest) = part_lever(points.as_slice(), corners.as_slice(), &seat.lever);
        if !lever.is_empty() {
            let mut own = arrays.duplicate_shallow();
            own.set(order, &lever.to_variant());
            // Without the corners of the rest of the cabin.
            let mut tool = SurfaceTool::new_gd();
            tool.create_from_arrays(&own);
            tool.deindex();
            tool.index();
            let own = tool.commit_to_arrays();
            let points: PackedVector3Array = own.at(slot).to();
            stick
                .add_surface_from_arrays_ex(PrimitiveType::TRIANGLES, &own)
                .blend_shapes(&bends(&own, points.as_slice(), &seat.lever))
                .done();
            arrays.set(order, &rest.to_variant());
        }
        moved.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    }
    cabin.set_mesh(&moved);
    if stick.get_surface_count() == 0 {
        return None;
    }
    let mut node = MeshInstance3D::new_alloc();
    node.set_name("GearLever");
    node.set_mesh(&stick);
    node.set_material_override(cabin.get_material_override().as_ref());
    node.set_layer_mask(cabin.get_layer_mask());
    node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
    cabin.add_child(&node);
    Some(node)
}

/// The triangles of the gear lever, and the others.
fn part_lever(
    points: &[Vector3],
    corners: &[i32],
    lever: &Lever,
) -> (PackedInt32Array, PackedInt32Array) {
    let (mut own, mut rest) = (Vec::new(), Vec::new());
    for triangle in corners.chunks_exact(3) {
        let middle = triangle
            .iter()
            .map(|c| to_glam(points[*c as usize]))
            .sum::<Vec3>()
            / 3.0;
        let inside = middle.cmpge(lever.low).all() && middle.cmple(lever.high).all();
        if inside { &mut own } else { &mut rest }.extend_from_slice(triangle);
    }
    (own.as_slice().into(), rest.as_slice().into())
}

/// Two shapes: the knob a metre to the side and a metre back. The foot of a
/// manual lever stays, and its boot bends; an automatic one slides.
fn bends(arrays: &VarArray, points: &[Vector3], lever: &Lever) -> Array<AnyArray> {
    let high = lever.knob.y - lever.pivot.y;
    let share = |p: &Vector3| {
        let up = ((p.y - lever.pivot.y) / high).max(0.0);
        // The boot is as high as the lower half.
        let free = (up / 0.5).min(1.0);
        if lever.manual {
            up * free * free * (3.0 - 2.0 * free)
        } else {
            1.0
        }
    };
    [Vector3::RIGHT, Vector3::BACK]
        .iter()
        .map(|way| {
            let moves: Vec<Vector3> = points.iter().map(|p| *way * share(p)).collect();
            let mut shape = VarArray::new();
            shape.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
            shape.set(0, &PackedVector3Array::from(moves).to_variant());
            // The light on it stays as it was.
            let normal = ArrayType::NORMAL.ord() as usize;
            if !arrays.at(normal).is_nil() {
                let still = PackedVector3Array::from(vec![Vector3::ZERO; points.len()]);
                shape.set(normal, &still.to_variant());
            }
            let tangent = ArrayType::TANGENT.ord() as usize;
            if !arrays.at(tangent).is_nil() {
                let still = PackedFloat32Array::from(vec![0.0; points.len() * 4]);
                shape.set(tangent, &still.to_variant());
            }
            shape.upcast_any_array()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicles::VEHICLES;

    #[test]
    fn everyone_can_drive_every_car() {
        let godot = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../godot");
        for (person, _) in PEOPLE {
            let file = godot.join("assets/people").join(person).join("seats.toml");
            check(&godot, &std::fs::read_to_string(file).expect("seats"));
        }
    }

    fn check(godot: &std::path::Path, text: &str) {
        let seats = seats(text).expect("seats");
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
            let lever = &seat.lever;
            assert!((lever.sway.length() - 1.0).abs() < 1e-3, "{id}");
            assert!(lever.turns.contains_key("wrist_L"), "{id}");
            assert!(lever.knob.cmpge(lever.low).all() && lever.knob.cmple(lever.high).all());
            for [low, high] in seat.follow {
                assert!(low <= -25.0 && high >= 25.0, "{id}: a hand can hold on");
            }
        }
    }
}
