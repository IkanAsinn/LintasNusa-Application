//! Toll plazas of the loaded chunks: islands with booths under one roof, and
//! barriers that open for whoever comes. Nobody pays.

use crate::convert::to_godot;
use crate::road_signs::{Plate, letter_font};
use crate::scenery::{find_mesh, flat_position, load_material, yaw_angle};
use crate::streamer::{OBSTACLE_LAYER, Streamer};
use geo::{ChunkId, WorldPos};
use glam::{DVec2, Mat3, Quat, Vec3};
use godot::classes::light_3d::Param;
use godot::classes::physics_server_3d::{BodyMode, BodyState};
use godot::classes::{
    Material, Mesh, MeshInstance3D, OmniLight3D, PackedScene, PhysicsServer3D, ResourceLoader,
};
use godot::prelude::*;
use map_format::{TollGate, TollIsland};

const MODEL: &str = "res://assets/toll/toll.glb";
/// Width of the piece of roof in toll.glb; see make_toll.py.
const BAY: f32 = 5.1;
/// Middle of the front of the roof, where the name is, and its front.
const TITLE_UP: f32 = 6.34;
const TITLE_FRONT: f32 = 6.75 + 0.075;
const TITLE_HEIGHT: f32 = 0.62;
/// Lamps below the roof.
const LAMPS_UP: f32 = 4.7;
const LIT: f64 = 220.0;
const DRAWN: f32 = 1200.0;
/// Hinge of the barrier: right, up, back.
const HINGE: Vec3 = Vec3::new(-0.60, 1.02, -4.65);
const RAISED: f32 = 1.43;
/// Seconds to open.
const SWING: f32 = 0.9;
/// A barrier opens when the front of a vehicle is this close, or this many
/// seconds away, and shuts when its rear is this far behind.
const NEAR: f64 = 11.0;
const EARLY: f64 = 2.2;
const BEHIND: f64 = 2.5;

/// Boxes in the way of vehicles: middle and half size.
const SOLIDS: [(Vec3, Vec3); 3] = [
    (Vec3::new(0.0, 0.5, 1.3), Vec3::new(0.9, 0.7, 9.1)),
    (Vec3::new(0.08, 1.5, 0.4), Vec3::new(0.72, 1.5, 1.45)),
    (Vec3::new(0.0, 3.0, 0.1), Vec3::new(0.19, 2.8, 3.7)),
];

/// Somebody on the road.
#[derive(Clone, Copy, Debug)]
pub struct Mover {
    pub front: DVec2,
    pub rear: DVec2,
    /// Metres per second.
    pub speed: f64,
}

struct Models {
    island: Gd<Mesh>,
    plain: Gd<Mesh>,
    bay: Gd<Mesh>,
    end: Gd<Mesh>,
    barrier: Gd<Mesh>,
    light: Gd<Mesh>,
    letters: Gd<Material>,
}

struct Lane {
    /// Middle of the lane at the barrier, and the way through.
    at: DVec2,
    ahead: DVec2,
    half_width: f64,
    arm: Gd<MeshInstance3D>,
    turn: Quat,
    open: f32,
}

struct Plaza {
    chunk: ChunkId,
    middle: DVec2,
    root: Gd<Node3D>,
    lamps: Vec<Gd<OmniLight3D>>,
    lanes: Vec<Lane>,
    body: Rid,
}

pub struct Tolls {
    parent: Gd<Node3D>,
    models: Models,
    solids: Vec<Rid>,
    space: Rid,
    chunks: Vec<ChunkId>,
    plazas: Vec<Plaza>,
}

impl Lane {
    /// Is this one so close that the barrier has to be open?
    fn wants_open(&self, m: &Mover) -> bool {
        let local = |p: DVec2| {
            let d = p - self.at;
            (d.dot(self.ahead), d.perp_dot(self.ahead))
        };
        let ((front, side), (rear, _)) = (local(m.front), local(m.rear));
        // Whoever comes the wrong way gets through as well.
        let (first, last) = (front.max(rear), front.min(rear));
        side.abs() < self.half_width && first > -NEAR.max(m.speed * EARLY) && last < BEHIND
    }
}

/// Where an island stands and how it is turned, in the frame of its chunk.
fn stand(island: &TollIsland) -> Quat {
    let slope = (f32::from(island.grade) / 1000.0).atan();
    Quat::from_rotation_y(-yaw_angle(island.yaw)) * Quat::from_rotation_x(slope)
}

fn placed(turn: Quat, at: Vec3) -> Transform3D {
    let m = Mat3::from_quat(turn);
    let basis = Basis::from_cols(to_godot(m.x_axis), to_godot(m.y_axis), to_godot(m.z_axis));
    Transform3D::new(basis, to_godot(at))
}

impl Tolls {
    pub fn new(parent: Gd<Node3D>, space: Rid) -> Result<Self, String> {
        let scene = ResourceLoader::singleton()
            .load(MODEL)
            .and_then(|r| r.try_cast::<PackedScene>().ok())
            .and_then(|s| s.instantiate())
            .ok_or_else(|| format!("{MODEL}: cannot be loaded; import the project first"))?;
        let ship = load_material("res://materials/ship.tres");
        let glass = load_material("res://materials/ferry_glass.tres");
        let part = |name: &str| {
            let mut mesh = find_mesh(&scene, name)?;
            for i in 0..mesh.get_surface_count() {
                let own = mesh.surface_get_material(i)?.get_name().to_string();
                let paint = if own == "ferry_glass" { &glass } else { &ship };
                mesh.surface_set_material(i, paint.as_ref()?);
            }
            Some(mesh)
        };
        let models = (|| {
            Some(Models {
                island: part("Island")?,
                plain: part("PlainIsland")?,
                bay: part("Bay")?,
                end: part("RoofEnd")?,
                barrier: part("Barrier")?,
                light: part("LaneLight")?,
                letters: load_material("res://materials/lit_letters.tres")?,
            })
        })();
        scene.free();
        let models = models.ok_or_else(|| format!("{MODEL}: a part is missing"))?;
        let mut server = PhysicsServer3D::singleton();
        let solids = SOLIDS
            .iter()
            .map(|(_, half)| {
                let solid = server.box_shape_create();
                server.shape_set_data(solid, &to_godot(*half).to_variant());
                solid
            })
            .collect();
        Ok(Self {
            parent,
            models,
            solids,
            space,
            chunks: Vec::new(),
            plazas: Vec::new(),
        })
    }

    pub fn update(
        &mut self,
        streamer: &Streamer,
        eye: WorldPos,
        origin: DVec2,
        dt: f32,
        night: f32,
        movers: &[Mover],
    ) {
        let mut chunks: Vec<ChunkId> = streamer.tolls().map(|(id, _)| id).collect();
        chunks.sort_unstable_by_key(|id| (id.x, id.y));
        chunks.dedup();
        if chunks != self.chunks {
            self.plazas.retain_mut(|p| {
                let keep = chunks.contains(&p.chunk);
                if !keep {
                    p.remove();
                }
                keep
            });
            for (chunk, gate) in streamer.tolls() {
                if !self.chunks.contains(&chunk) {
                    let plaza = self.build(chunk, gate, origin);
                    self.plazas.push(plaza);
                }
            }
            self.chunks = chunks;
        }
        for plaza in &mut self.plazas {
            let away = plaza.middle.distance(eye.plane());
            let fade = ((LIT - away) / 60.0).clamp(0.0, 1.0) as f32 * night;
            for lamp in &mut plaza.lamps {
                lamp.set_visible(fade > 0.02);
                lamp.set_param(Param::ENERGY, 1.5 * fade);
            }
            for lane in &mut plaza.lanes {
                let wanted = movers.iter().any(|m| lane.wants_open(m));
                let step = dt / SWING;
                let open = if wanted {
                    (lane.open + step).min(1.0)
                } else {
                    (lane.open - step).max(0.0)
                };
                if open != lane.open {
                    lane.open = open;
                    lane.show();
                }
            }
        }
    }

    pub fn move_to_origin(&mut self, origin: DVec2) {
        self.plazas.iter_mut().for_each(|p| p.place(origin));
    }

    fn build(&self, chunk: ChunkId, gate: &TollGate, origin: DVec2) -> Plaza {
        let mut root = Node3D::new_alloc();
        let mut add = |mesh: &Gd<Mesh>, place: Transform3D| {
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(mesh);
            node.set_transform(place);
            node.set_visibility_range_end(DRAWN);
            root.add_child(&node);
            node
        };
        let mut server = PhysicsServer3D::singleton();
        let body = server.body_create();
        server.body_set_mode(body, BodyMode::STATIC);
        server.body_set_collision_layer(body, OBSTACLE_LAYER);
        server.body_set_collision_mask(body, 0);

        let middle = gate.position.to_local();
        let along = Quat::from_rotation_y(-yaw_angle(gate.yaw));
        let half_pitch = f32::from(gate.pitch_cm) / 200.0;
        let mut lanes = Vec::new();
        for island in &gate.islands {
            let (turn, at) = (stand(island), island.position.to_local());
            for (solid, (center, _)) in self.solids.iter().zip(SOLIDS) {
                server
                    .body_add_shape_ex(body, *solid)
                    .transform(placed(turn, at + turn * center))
                    .done();
            }
            if !island.booth {
                add(&self.models.plain, placed(turn, at));
                continue;
            }
            add(&self.models.island, placed(turn, at));
            let arm = add(&self.models.barrier, placed(turn, at + turn * HINGE));
            // Along the roof to the middle of the lane.
            let lane = at + turn * (Vec3::NEG_X * half_pitch);
            let right = (along.inverse() * (lane - middle)).x;
            let flat = Quat::from_rotation_y(-yaw_angle(island.yaw));
            let mut under = middle + along * (Vec3::X * right);
            under.y = middle.y;
            add(&self.models.light, placed(flat, under));
            let (sin, cos) = yaw_angle(island.yaw).sin_cos();
            let ahead = DVec2::new(sin.into(), cos.into());
            let place = island.position.to_world(chunk.origin()).plane();
            let left = DVec2::new(-ahead.y, ahead.x) * f64::from(half_pitch);
            lanes.push(Lane {
                at: place + left - ahead * f64::from(HINGE.z),
                ahead,
                half_width: f64::from(half_pitch),
                arm,
                turn,
                open: 0.0,
            });
        }

        let half = f32::from(gate.half_width_cm) / 100.0;
        let bays = (2.0 * half / BAY).round().max(1.0);
        let stretch = 2.0 * half / (bays * BAY);
        for k in 0..bays as i32 {
            let x = ((k as f32 + 0.5) / bays * 2.0 - 1.0) * half;
            let mut place = placed(along, middle + along * (Vec3::X * x));
            place.basis = place.basis * Basis::from_scale(Vector3::new(stretch, 1.0, 1.0));
            add(&self.models.bay, place);
        }
        let back = along * Quat::from_rotation_y(std::f32::consts::PI);
        for turn in [along, back] {
            add(
                &self.models.end,
                placed(turn, middle + turn * (Vec3::X * half)),
            );
        }
        let title = format!("GERBANG TOL {}", gate.name.to_uppercase());
        let mut plate = Plate::default();
        let color = Color::from_rgb(0.95, 0.93, 0.86);
        let font = letter_font();
        plate.write(
            &font,
            title.trim(),
            Vec3::ZERO,
            TITLE_HEIGHT,
            1.7 * half,
            color,
        );
        if let Some(mut mesh) = plate.to_mesh() {
            mesh.surface_set_material(0, &self.models.letters);
            let mesh = mesh.upcast();
            for turn in [along, back] {
                let at = Vec3::new(0.0, TITLE_UP, TITLE_FRONT);
                add(&mesh, placed(turn, middle + turn * at));
            }
        }

        let count = (bays / 2.0).ceil();
        let lamps = (0..count as i32)
            .map(|k| {
                let x = ((k as f32 + 0.5) / count * 2.0 - 1.0) * half;
                let mut lamp = OmniLight3D::new_alloc();
                lamp.set_position(to_godot(middle + along * Vec3::new(x, LAMPS_UP, 0.0)));
                lamp.set_param(Param::RANGE, 17.0);
                lamp.set_param(Param::ATTENUATION, 0.9);
                lamp.set_param(Param::SPECULAR, 0.4);
                lamp.set_color(Color::from_rgb(1.0, 0.94, 0.82));
                lamp.set_visible(false);
                root.add_child(&lamp);
                lamp
            })
            .collect();
        self.parent.clone().add_child(&root);
        server.body_set_space(body, self.space);
        let mut plaza = Plaza {
            chunk,
            middle: gate.position.to_world(chunk.origin()).plane(),
            root,
            lamps,
            lanes,
            body,
        };
        plaza.place(origin);
        plaza
    }
}

impl Lane {
    fn show(&mut self) {
        let t = self.open * self.open * (3.0 - 2.0 * self.open);
        let turn = self.turn * Quat::from_rotation_z(-RAISED * t);
        let mut place = self.arm.get_transform();
        place.basis = placed(turn, Vec3::ZERO).basis;
        self.arm.set_transform(place);
    }
}

impl Plaza {
    fn place(&mut self, origin: DVec2) {
        let position = flat_position(self.chunk.origin(), origin);
        self.root.set_position(position);
        PhysicsServer3D::singleton().body_set_state(
            self.body,
            BodyState::TRANSFORM,
            &Transform3D::new(Basis::IDENTITY, position).to_variant(),
        );
    }

    fn remove(&mut self) {
        self.root.queue_free();
        PhysicsServer3D::singleton().free_rid(self.body);
    }
}

impl Drop for Tolls {
    fn drop(&mut self) {
        let mut server = PhysicsServer3D::singleton();
        for plaza in &self.plazas {
            server.free_rid(plaza.body);
        }
        for &solid in &self.solids {
            server.free_rid(solid);
        }
    }
}
