//! Plants, houses, power lines and grass.
//!
//! Every chunk draws its plants as flat pictures. Close to the camera those
//! pictures fade out and full models take their place, together with grass and
//! with solid shapes the car can hit.

use crate::convert::to_godot;
use crate::graphics::Quality;
use crate::streamer::{OBSTACLE_LAYER, Streamer};
use geo::{CHUNK_SIZE, WorldPos};
use glam::{DVec2, Vec2, Vec3};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::light_3d::Param;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::physics_server_3d::{BodyMode, BodyState};
use godot::classes::{
    ArrayMesh, Material, Mesh, MeshInstance3D, MultiMesh, MultiMeshInstance3D, Node, OmniLight3D,
    PackedScene, PhysicsServer3D, RenderingServer, ResourceLoader, Shape3D,
};
use godot::prelude::*;
use map_format::*;
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;

/// Floats per instance: a 3 x 4 matrix and four free values.
const STRIDE: usize = 16;
/// Near models are collected again after the camera moved this far.
const REFRESH: f64 = 6.0;
const GRASS_CELL: f64 = 16.0;
/// Shapes for things to bump into around the car and the walker.
const OBSTACLES: usize = 60;
const OBSTACLE_RADIUS: f64 = 30.0;
/// How far the largest model reaches from its middle.
const LARGEST: f64 = 31.0;
/// Lamps of buildings are lit within this distance.
const LAMP_REACH: f64 = 140.0;

pub fn load_material(path: &str) -> Option<Gd<Material>> {
    ResourceLoader::singleton()
        .load(path)
        .and_then(|r| r.try_cast::<Material>().ok())
}

/// Name of the mesh in plants.glb or buildings.glb.
fn mesh_name(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::BridgePier => "BridgePier",
        ObjectKind::GuidePost => "GuidePost",
        ObjectKind::PowerPole => "PowerPole",
        ObjectKind::HouseGable => "HouseGable",
        ObjectKind::HouseHip => "HouseHip",
        ObjectKind::Warung => "Warung",
        ObjectKind::FuelStation => "FuelStation",
        ObjectKind::PrayerRoom => "PrayerRoom",
        ObjectKind::Restroom => "Restroom",
        ObjectKind::Coconut => "coconut",
        ObjectKind::CoconutYoung => "coconut_young",
        ObjectKind::Banana => "banana",
        ObjectKind::TreeRound => "tree_round",
        ObjectKind::TreeWide => "tree_wide",
        ObjectKind::TreeTall => "tree_tall",
        ObjectKind::Bush => "bush",
    }
}

/// Same order as the rows of views_color.webp.
const PLANTS: [ObjectKind; 7] = [
    ObjectKind::Coconut,
    ObjectKind::CoconutYoung,
    ObjectKind::Banana,
    ObjectKind::TreeRound,
    ObjectKind::TreeWide,
    ObjectKind::TreeTall,
    ObjectKind::Bush,
];

/// Size of the picture of each plant and its lower edge, as make_plants.py
/// frames them. Needed on worker threads, so it is measured once at the start.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlantViews([[f32; 2]; PLANTS.len()]);

pub struct Models {
    pub meshes: HashMap<ObjectKind, Gd<Mesh>>,
    pub views: PlantViews,
    pub picture: Gd<ArrayMesh>,
    pub picture_material: Option<Gd<Material>>,
    pub wire: Option<Gd<Material>>,
}

impl Models {
    pub fn load() -> Result<Self, String> {
        let mut meshes = HashMap::new();
        let mut views = PlantViews::default();
        let leaf = load_material("res://materials/leaf.tres");
        let bark = load_material("res://materials/bark_tree.tres");
        let palm = load_material("res://materials/bark_palm.tres");
        let building = load_material("res://materials/building.tres");
        let sign = load_material("res://materials/sign.tres");
        for path in [
            "res://assets/plants/plants.glb",
            "res://assets/buildings/buildings.glb",
            "res://assets/buildings/places.glb",
        ] {
            let scene = ResourceLoader::singleton()
                .load(path)
                .and_then(|r| r.try_cast::<PackedScene>().ok())
                .and_then(|s| s.instantiate())
                .ok_or_else(|| format!("{path}: cannot be loaded; import the project first"))?;
            for kind in ObjectKind::ALL {
                let Some(mut mesh) = find_mesh(&scene, mesh_name(kind)) else {
                    continue;
                };
                for i in 0..mesh.get_surface_count() {
                    let name = mesh
                        .surface_get_material(i)
                        .map(|m| m.get_name().to_string())
                        .unwrap_or_default();
                    let is_palm = matches!(
                        kind,
                        ObjectKind::Coconut | ObjectKind::CoconutYoung | ObjectKind::Banana
                    );
                    let material = match name.as_str() {
                        "leaf" => &leaf,
                        "bark" if is_palm => &palm,
                        "bark" => &bark,
                        "sign" => &sign,
                        _ => &building,
                    };
                    if let Some(m) = material {
                        mesh.surface_set_material(i, m);
                    }
                }
                if let Some(row) = PLANTS.iter().position(|&p| p == kind) {
                    views.0[row] = frame(&mesh);
                }
                meshes.insert(kind, mesh);
            }
            scene.free();
        }
        if let Some(missing) = ObjectKind::ALL
            .iter()
            .find(|k| k.is_model() && !meshes.contains_key(k))
        {
            return Err(format!("no model for {missing:?}"));
        }
        Ok(Self {
            meshes,
            views,
            picture: picture_quad(),
            picture_material: load_material("res://materials/plant_view.tres"),
            wire: load_material("res://materials/wire.tres"),
        })
    }
}

fn find_mesh(scene: &Gd<Node>, name: &str) -> Option<Gd<Mesh>> {
    scene
        .find_child_ex(name)
        .owned(false)
        .done()?
        .try_cast::<MeshInstance3D>()
        .ok()?
        .get_mesh()
}

/// Same frame as in make_plants.py: a square around the plant when it turns.
fn frame(mesh: &Gd<Mesh>) -> [f32; 2] {
    let (mut half, mut low, mut high) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..mesh.get_surface_count() {
        let arrays = mesh.surface_get_arrays(i);
        let points = arrays
            .at(ArrayType::VERTEX.ord() as usize)
            .to::<PackedVector3Array>();
        for p in points.as_slice() {
            half = half.max(p.x.hypot(p.z));
            low = low.min(p.y);
            high = high.max(p.y);
        }
    }
    [(2.0 * half).max(high - low) * 1.01, low]
}

fn mesh_from(
    positions: &[Vector3],
    normals: &[Vector3],
    uvs: &[Vector2],
    indices: &[i32],
) -> Gd<ArrayMesh> {
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    let mut set = |kind: ArrayType, data: Variant| arrays.set(kind.ord() as usize, &data);
    set(
        ArrayType::VERTEX,
        PackedVector3Array::from(positions).to_variant(),
    );
    set(
        ArrayType::NORMAL,
        PackedVector3Array::from(normals).to_variant(),
    );
    set(
        ArrayType::TEX_UV,
        PackedVector2Array::from(uvs).to_variant(),
    );
    set(
        ArrayType::INDEX,
        PackedInt32Array::from(indices).to_variant(),
    );
    let mut mesh = ArrayMesh::new_gd();
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    mesh
}

fn picture_quad() -> Gd<ArrayMesh> {
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let positions = corners.map(|(u, v)| Vector3::new(u - 0.5, 1.0 - v, 0.0));
    let uvs = corners.map(|(u, v)| Vector2::new(u, v));
    mesh_from(&positions, &[Vector3::BACK; 4], &uvs, &[0, 1, 2, 0, 2, 3])
}

/// A tuft of blades. UV.x is the side times the half width, so the shader can
/// widen blades; NORMAL points across the blade and UV.y runs from root to tip.
fn grass_tuft(blades: usize, spread: f32, lean: f32, width: f32) -> Gd<ArrayMesh> {
    let (mut positions, mut normals, mut uvs) = (Vec::new(), Vec::new(), Vec::new());
    let mut indices = Vec::new();
    for i in 0..blades {
        let random = |salt: u64| hash(i as i64, 7, salt);
        let turn = i as f32 * 2.4 + random(1);
        let root =
            Vec2::from_angle(turn * 1.7) * spread * ((i as f32 + 0.5) / blades as f32).sqrt();
        let away = Vec2::from_angle(turn);
        let side = Vector3::new(-away.y, 0.0, away.x);
        let height = 0.6 + 0.4 * random(2);
        let bow = lean * (0.5 + random(3));
        let base = positions.len() as i32;
        for (t, w) in [(0.0, 0.8), (0.45, 1.0), (0.8, 0.6), (1.0, 0.0)] {
            let out = root + away * bow * t * t;
            let y = height * (t - 0.18 * lean * t * t);
            let sides: &[f32] = if w > 0.0 { &[-1.0, 1.0] } else { &[0.0] };
            for s in sides {
                positions.push(Vector3::new(out.x, y, out.y));
                normals.push(side);
                uvs.push(Vector2::new(s * w * width, t));
            }
        }
        indices.extend([0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4, 4, 5, 6].map(|k| base + k));
    }
    mesh_from(&positions, &normals, &uvs, &indices)
}

fn hash(x: i64, y: i64, salt: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ salt.wrapping_mul(0x1656_67B1_9E37_79F9);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((h ^ (h >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

/// How far a building reaches from its middle, or 0 for everything else.
fn footprint(kind: ObjectKind) -> f64 {
    match kind {
        ObjectKind::HouseGable | ObjectKind::HouseHip => 7.0,
        ObjectKind::Warung => 3.5,
        ObjectKind::PrayerRoom => 7.0,
        ObjectKind::Restroom => 5.0,
        ObjectKind::FuelStation => LARGEST,
        _ => 0.0,
    }
}

fn object_random(o: &ObjectPlacement) -> f32 {
    hash(o.position.east.into(), o.position.north.into(), 11)
}

fn yaw_angle(yaw: u16) -> f32 {
    f32::from(yaw) / 65536.0 * TAU
}

/// Row-major 3 x 4 matrix; yaw is clockwise from above.
pub fn instance_matrix(turn: f32, size: Vec3, p: Vec3) -> [f32; 12] {
    let (sin, cos) = turn.sin_cos();
    [
        cos * size.x,
        0.0,
        -sin * size.z,
        p.x,
        0.0,
        size.y,
        0.0,
        p.y,
        sin * size.x,
        0.0,
        cos * size.z,
        p.z,
    ]
}

fn plant_row(kind: ObjectKind) -> usize {
    PLANTS.iter().position(|&p| p == kind).unwrap_or(0)
}

/// Instances of all far pictures of a chunk, for [`Models::picture`].
pub fn picture_buffer(objects: &[ObjectPlacement], views: &PlantViews) -> Vec<f32> {
    let mut out = Vec::new();
    for o in objects.iter().filter(|o| o.kind.is_plant()) {
        let scale = f32::from(o.size_cm[1]) / 100.0;
        let p = o.position.to_local();
        out.extend(instance_matrix(yaw_angle(o.yaw), Vec3::splat(scale), p));
        let row = plant_row(o.kind);
        let [size, low] = views.0[row];
        out.extend([row as f32, object_random(o), size, low]);
    }
    out
}

/// Instances of houses or poles of one kind.
pub fn model_buffer(objects: &[ObjectPlacement], kind: ObjectKind) -> Vec<f32> {
    let mut out = Vec::new();
    for o in objects.iter().filter(|o| o.kind == kind) {
        let scale = f32::from(o.size_cm[1]) / 100.0;
        let p = o.position.to_local();
        out.extend(instance_matrix(yaw_angle(o.yaw), Vec3::splat(scale), p));
        out.extend([0.0, object_random(o), 0.0, 0.0]);
    }
    out
}

pub fn multimesh(mesh: &Gd<Mesh>, buffer: &[f32]) -> Gd<MultiMesh> {
    let mut multi = MultiMesh::new_gd();
    multi.set_transform_format(TransformFormat::TRANSFORM_3D);
    multi.set_use_custom_data(true);
    multi.set_mesh(mesh);
    multi.set_instance_count((buffer.len() / STRIDE) as i32);
    if !buffer.is_empty() {
        multi.set_buffer(&PackedFloat32Array::from(buffer));
    }
    multi
}

/// Ribbon mesh of all wires that start in a chunk; wire.gdshader widens it.
#[derive(Default)]
pub struct Wires {
    positions: Vec<Vector3>,
    normals: Vec<Vector3>,
    uvs: Vec<Vector2>,
    indices: Vec<i32>,
}

impl Wires {
    pub fn new(spans: &[PowerSpan]) -> Self {
        // Where wires hang on the pole: right of it, height, and thickness.
        const HOOKS: [(f32, f32, f32); 6] = [
            (-0.95, 11.10, 1.0),
            (0.0, 11.65, 1.0),
            (0.95, 11.10, 1.0),
            (0.24, 8.20, 2.6),
            (0.20, 7.29, 1.7),
            (0.20, 7.12, 1.2),
        ];
        const STEPS: usize = 12;
        let mut out = Self::default();
        for span in spans {
            let feet = [span.from.to_local(), span.to.to_local()];
            let rights = span.yaw.map(|y| {
                let (sin, cos) = yaw_angle(y).sin_cos();
                Vec3::new(cos, 0.0, sin)
            });
            let length = feet[0].distance(feet[1]);
            for (right, up, thick) in HOOKS {
                let end = |i: usize| feet[i] + rights[i] * right + Vec3::Y * up;
                let (a, b) = (end(0), end(1));
                let sag = length * length * 0.000_42 * if up < 9.0 { 1.2 } else { 1.0 };
                let at = |t: f32| a.lerp(b, t) - Vec3::Y * sag * 4.0 * t * (1.0 - t);
                let base = out.positions.len() as i32;
                for k in 0..=STEPS {
                    let t = k as f32 / STEPS as f32;
                    let along = (at(t + 0.01) - at(t - 0.01)).normalize();
                    for side in [-1.0, 1.0] {
                        out.positions.push(to_godot(at(t)));
                        out.normals.push(to_godot(along));
                        out.uvs.push(Vector2::new(side * thick, t));
                    }
                }
                for k in 0..STEPS as i32 {
                    let q = base + 2 * k;
                    out.indices.extend([q, q + 1, q + 2, q + 1, q + 3, q + 2]);
                }
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn to_mesh(&self) -> Gd<ArrayMesh> {
        mesh_from(&self.positions, &self.normals, &self.uvs, &self.indices)
    }
}

/// Which half-metre squares of a chunk are covered by road or houses.
pub struct Covered(Vec<u64>);

impl Covered {
    const CELLS: usize = 1024;
    const SIZE: f32 = CHUNK_SIZE as f32 / Self::CELLS as f32;

    pub fn new(road: &MeshData, objects: &[ObjectPlacement]) -> Self {
        let mut out = Self(vec![0; Self::CELLS * Self::CELLS / 64]);
        let flat = |i: u32| {
            let p = road.positions[i as usize];
            Vec2::new(p.x, -p.z)
        };
        for t in road.indices.chunks_exact(3) {
            out.fill_triangle([flat(t[0]), flat(t[1]), flat(t[2])]);
        }
        for o in objects {
            let radius = match o.kind {
                ObjectKind::HouseGable | ObjectKind::HouseHip => 5.6,
                ObjectKind::Warung => 2.8,
                ObjectKind::PrayerRoom => 5.4,
                ObjectKind::Restroom => 4.4,
                _ => continue,
            };
            let p = o.position.to_local();
            let center = Vec2::new(p.x, -p.z);
            let square = Vec2::splat(radius);
            out.fill(center - square, center + square, |q| {
                q.distance(center) < radius
            });
        }
        out
    }

    fn fill(&mut self, low: Vec2, high: Vec2, inside: impl Fn(Vec2) -> bool) {
        let cell = |v: f32| (v / Self::SIZE).clamp(0.0, Self::CELLS as f32) as usize;
        for y in cell(low.y)..(cell(high.y) + 1).min(Self::CELLS) {
            for x in cell(low.x)..(cell(high.x) + 1).min(Self::CELLS) {
                if inside((Vec2::new(x as f32, y as f32) + 0.5) * Self::SIZE) {
                    let bit = y * Self::CELLS + x;
                    self.0[bit / 64] |= 1 << (bit % 64);
                }
            }
        }
    }

    fn fill_triangle(&mut self, t: [Vec2; 3]) {
        let low = t[0].min(t[1]).min(t[2]);
        let high = t[0].max(t[1]).max(t[2]);
        let area = (t[1] - t[0]).perp_dot(t[2] - t[0]);
        if area.abs() < 1e-6 {
            return;
        }
        // A little margin, so blades do not lean over the asphalt.
        const MARGIN: f32 = 0.35;
        let margin = -MARGIN * area.signum();
        self.fill(low - MARGIN, high + MARGIN, |p| {
            (0..3).all(|i| {
                let edge = t[(i + 1) % 3] - t[i];
                (edge.perp_dot(p - t[i]) - margin * edge.length()) * area.signum() >= 0.0
            })
        });
    }

    pub fn at(&self, east: f32, north: f32) -> bool {
        let cell = |v: f32| ((v / Self::SIZE).max(0.0) as usize).min(Self::CELLS - 1);
        let bit = cell(north) * Self::CELLS + cell(east);
        self.0[bit / 64] >> (bit % 64) & 1 == 1
    }
}

struct GrassPatch {
    node: Gd<MultiMeshInstance3D>,
    corner: DVec2,
    count: usize,
}

struct Obstacle {
    body: Rid,
    in_use: bool,
}

/// What stands around the camera and is rebuilt while driving.
pub struct NearScenery {
    parent: Gd<Node3D>,
    plants: Vec<(ObjectKind, Gd<MultiMeshInstance3D>)>,
    /// Camera place of the last collection.
    center: Option<DVec2>,
    chunks: usize,
    grass: HashMap<(i64, i64), GrassPatch>,
    tuft: Gd<Mesh>,
    grass_material: Option<Gd<Material>>,
    obstacles: Vec<Obstacle>,
    cylinder: Rid,
    /// The exact shape of each building, so people can walk into them.
    buildings: HashMap<ObjectKind, Gd<Shape3D>>,
    lamps: Vec<Gd<OmniLight3D>>,
    lit: f32,
}

impl NearScenery {
    pub fn new(parent: Gd<Node3D>, models: &Models, space: Rid) -> Self {
        let plants = PLANTS
            .iter()
            .map(|&kind| {
                let mut node = MultiMeshInstance3D::new_alloc();
                node.set_multimesh(&multimesh(&models.meshes[&kind], &[]));
                parent.clone().add_child(&node);
                (kind, node)
            })
            .collect();
        let mut server = PhysicsServer3D::singleton();
        let cylinder = server.cylinder_shape_create();
        server.shape_set_data(
            cylinder,
            &vdict! { "radius" => 0.24, "height" => 6.0 }.to_variant(),
        );
        let buildings = ObjectKind::ALL
            .into_iter()
            .filter(|&kind| footprint(kind) > 0.0)
            .filter_map(|kind| {
                let shape = models.meshes.get(&kind)?.create_trimesh_shape()?;
                Some((kind, shape.upcast()))
            })
            .collect();
        let obstacles = (0..OBSTACLES)
            .map(|_| {
                let body = server.body_create();
                server.body_set_mode(body, BodyMode::STATIC);
                server.body_set_collision_layer(body, OBSTACLE_LAYER);
                server.body_set_collision_mask(body, 0);
                server.body_set_space(body, space);
                Obstacle {
                    body,
                    in_use: false,
                }
            })
            .collect();
        Self {
            parent,
            plants,
            center: None,
            chunks: 0,
            grass: HashMap::new(),
            tuft: grass_tuft(20, 0.42, 0.24, 0.0060).upcast(),
            grass_material: load_material("res://materials/grass.tres"),
            obstacles,
            cylinder,
            buildings,
            lamps: Vec::new(),
            lit: 0.0,
        }
    }

    /// Call once per frame. Things are solid around `active`: the car and the
    /// walker.
    pub fn update(
        &mut self,
        streamer: &Streamer,
        eye: WorldPos,
        active: [WorldPos; 2],
        origin: DVec2,
        quality: Quality,
    ) {
        let mut server = RenderingServer::singleton();
        let local = to_godot(eye.to_local(origin));
        server.global_shader_parameter_set("eye", &local.to_variant());
        let distances = [
            ("tree_distance", quality.tree_distance()),
            ("grass_distance", quality.grass_distance()),
        ];
        for (name, value) in distances {
            server.global_shader_parameter_set(name, &value.to_variant());
        }

        let here = eye.plane();
        let moved = self.center.is_none_or(|c| c.distance(here) > REFRESH);
        if moved || self.chunks != streamer.loaded() {
            self.center = Some(here);
            self.chunks = streamer.loaded();
            self.collect_plants(streamer, here, origin, quality);
            self.place_obstacles(streamer, active, origin);
            self.light_lamps(streamer, here, origin);
        }
        self.grow_grass(streamer, eye, origin, quality);
    }

    fn collect_plants(
        &mut self,
        streamer: &Streamer,
        here: DVec2,
        origin: DVec2,
        quality: Quality,
    ) {
        let reach = f64::from(quality.tree_distance()) + REFRESH + 1.0;
        let mut buffers: HashMap<ObjectKind, Vec<f32>> = HashMap::new();
        for (chunk, o) in streamer.objects_near(here, reach) {
            if o.kind.is_plant() {
                let world = o.position.to_world(chunk.origin());
                let scale = f32::from(o.size_cm[1]) / 100.0;
                let p = world.to_local(here);
                let buffer = buffers.entry(o.kind).or_default();
                buffer.extend(instance_matrix(yaw_angle(o.yaw), Vec3::splat(scale), p));
                buffer.extend([0.0, object_random(o), 0.0, 0.0]);
            }
        }
        for (kind, node) in &mut self.plants {
            let buffer = buffers.remove(kind).unwrap_or_default();
            if let Some(mut multi) = node.get_multimesh() {
                multi.set_instance_count((buffer.len() / STRIDE) as i32);
                if !buffer.is_empty() {
                    multi.set_buffer(&PackedFloat32Array::from(buffer.as_slice()));
                }
            }
            node.set_visible(!buffer.is_empty());
            node.set_position(flat_position(here, origin));
        }
    }

    fn place_obstacles(&mut self, streamer: &Streamer, active: [WorldPos; 2], origin: DVec2) {
        let [car, walker] = active.map(WorldPos::plane);
        let reach = OBSTACLE_RADIUS + LARGEST;
        let mut near: Vec<(f64, WorldPos, &ObjectPlacement)> = streamer
            .objects_near((car + walker) / 2.0, reach + car.distance(walker) / 2.0)
            .filter(|(_, o)| {
                !matches!(
                    o.kind,
                    ObjectKind::Bush | ObjectKind::GuidePost | ObjectKind::BridgePier
                )
            })
            .map(|(chunk, o)| {
                let at = o.position.to_world(chunk.origin());
                let p = at.plane();
                let distance = p.distance(car).min(p.distance(walker)) - footprint(o.kind);
                (distance, at, o)
            })
            .filter(|n| n.0 < OBSTACLE_RADIUS)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut server = PhysicsServer3D::singleton();
        for (i, slot) in self.obstacles.iter_mut().enumerate() {
            if slot.in_use {
                server.body_clear_shapes(slot.body);
                slot.in_use = false;
            }
            let Some((_, world, o)) = near.get(i) else {
                continue;
            };
            let (shape, lift) = match self.buildings.get(&o.kind) {
                Some(shape) => (shape.get_rid(), 0.0),
                None => (self.cylinder, 2.6),
            };
            let turn = yaw_angle(o.yaw);
            let p = world.to_local(origin) + Vec3::Y * lift;
            let basis = Basis::from_axis_angle(Vector3::UP, -turn);
            server.body_add_shape(slot.body, shape);
            server.body_set_state(
                slot.body,
                BodyState::TRANSFORM,
                &Transform3D::new(basis, to_godot(p)).to_variant(),
            );
            slot.in_use = true;
        }
    }

    /// Real light from the lamps modelled in buildings nearby.
    fn light_lamps(&mut self, streamer: &Streamer, here: DVec2, origin: DVec2) {
        for mut lamp in self.lamps.drain(..) {
            lamp.queue_free();
        }
        for (chunk, o) in streamer.objects_near(here, LAMP_REACH) {
            let spots: &[([f32; 3], f32, f32)] = match o.kind {
                ObjectKind::FuelStation => &[
                    ([-5.0, 4.6, 2.8], 17.0, 5.0),
                    ([5.0, 4.6, 2.8], 17.0, 5.0),
                    ([0.0, 3.0, -9.6], 9.0, 1.6),
                ],
                ObjectKind::PrayerRoom => &[
                    ([0.0, 2.8, -0.6], 7.5, 1.5),
                    ([0.0, 2.7, 3.0], 6.0, 0.8),
                    ([4.0, 2.2, -0.4], 5.0, 0.7),
                ],
                ObjectKind::Restroom => &[
                    ([-2.0, 2.65, 1.3], 6.0, 0.8),
                    ([2.0, 2.65, 1.3], 6.0, 0.8),
                    ([-1.0, 2.6, -1.2], 4.5, 0.6),
                    ([1.0, 2.6, -1.2], 4.5, 0.6),
                ],
                ObjectKind::Warung => &[([0.0, 2.1, 1.0], 6.0, 0.7)],
                _ => continue,
            };
            for &(at, range, energy) in spots {
                let mut lamp = OmniLight3D::new_alloc();
                // Written with y towards the front; the engine has it at -Z.
                let local = Vec3::new(at[0], at[1], -at[2]);
                let p = o.position.to_world(chunk.origin()).to_local(origin)
                    + glam::Quat::from_rotation_y(-yaw_angle(o.yaw)) * local;
                lamp.set_position(to_godot(p));
                lamp.set_param(Param::RANGE, range);
                lamp.set_param(Param::ENERGY, energy);
                lamp.set_param(Param::SPECULAR, 0.3);
                lamp.set_color(if o.kind == ObjectKind::Warung {
                    Color::from_rgb(1.0, 0.78, 0.50)
                } else {
                    Color::from_rgb(0.95, 0.97, 1.0)
                });
                lamp.set_enable_distance_fade(true);
                lamp.set_distance_fade_begin(LAMP_REACH as f32 - 50.0);
                lamp.set_distance_fade_length(40.0);
                self.parent.add_child(&lamp);
                self.lamps.push(lamp);
            }
        }
        self.show_lamps(self.lit);
    }

    /// Switches all lamps, from 0 to 1.
    pub fn show_lamps(&mut self, lit: f32) {
        self.lit = lit;
        for lamp in &mut self.lamps {
            // Fades by colour would tint; hiding saves the work by day.
            lamp.set_visible(lit > 0.25);
        }
    }

    fn grow_grass(&mut self, streamer: &Streamer, eye: WorldPos, origin: DVec2, quality: Quality) {
        let here = eye.plane();
        let reach = f64::from(quality.grass_distance());
        let middle = |k: (i64, i64)| (DVec2::new(k.0 as f64, k.1 as f64) + 0.5) * GRASS_CELL;
        let half = GRASS_CELL * std::f64::consts::FRAC_1_SQRT_2;
        // From high up the grass is not worth drawing.
        let ground = streamer.ground_height(here).unwrap_or(eye.up);
        let wanted: HashSet<(i64, i64)> = if eye.up - ground > 40.0 {
            HashSet::new()
        } else {
            let cell = |v: f64| (v / GRASS_CELL).floor() as i64;
            (cell(here.x - reach)..=cell(here.x + reach))
                .flat_map(|x| (cell(here.y - reach)..=cell(here.y + reach)).map(move |y| (x, y)))
                .filter(|&k| middle(k).distance(here) < reach + half)
                .collect()
        };
        self.grass.retain(|k, patch| {
            let keep = wanted.contains(k);
            if !keep {
                patch.node.queue_free();
            }
            keep
        });
        let mut missing: Vec<_> = wanted
            .into_iter()
            .filter(|k| !self.grass.contains_key(k))
            .collect();
        missing.sort_by(|a, b| {
            let distance = |k: &(i64, i64)| middle(*k).distance_squared(here);
            distance(a).total_cmp(&distance(b)).then(a.cmp(b))
        });
        // Fill the first view at once, then keep up in small steps.
        let batch = if self.grass.is_empty() { 200 } else { 3 };
        for key in missing.into_iter().take(batch) {
            let corner = DVec2::new(key.0 as f64, key.1 as f64) * GRASS_CELL;
            let Some(buffer) = streamer.grass_buffer(corner, GRASS_CELL, quality.grass_density())
            else {
                continue;
            };
            let mut node = MultiMeshInstance3D::new_alloc();
            node.set_multimesh(&multimesh(&self.tuft, &buffer));
            node.set_material_override(self.grass_material.as_ref());
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            node.set_position(flat_position(corner, origin));
            self.parent.add_child(&node);
            let patch = GrassPatch {
                node,
                corner,
                count: buffer.len() / STRIDE,
            };
            self.grass.insert(key, patch);
        }
        // Tufts are in random order, so drawing the first few thins them evenly.
        for (key, patch) in &mut self.grass {
            let distance = (middle(*key).distance(here) - half).max(0.0) as f32;
            let share = (1.15 - distance / quality.grass_distance())
                .clamp(0.12, 1.0)
                .powi(2);
            if let Some(mut multi) = patch.node.get_multimesh() {
                multi.set_visible_instance_count((patch.count as f32 * share) as i32);
            }
        }
    }

    pub fn move_to_origin(&mut self, origin: DVec2) {
        if let Some(center) = self.center.take() {
            for (_, node) in &mut self.plants {
                node.set_position(flat_position(center, origin));
            }
        }
        for patch in self.grass.values_mut() {
            patch.node.set_position(flat_position(patch.corner, origin));
        }
    }

    /// Looks again for things to bump into. For when the player moved at once.
    pub fn refresh(&mut self) {
        self.chunks = 0;
    }

    /// After a change of quality.
    pub fn rebuild(&mut self) {
        self.center = None;
        for (_, mut patch) in self.grass.drain() {
            patch.node.queue_free();
        }
    }
}

impl Drop for NearScenery {
    fn drop(&mut self) {
        let mut server = PhysicsServer3D::singleton();
        for slot in &self.obstacles {
            server.free_rid(slot.body);
        }
        server.free_rid(self.cylinder);
    }
}

fn flat_position(p: DVec2, origin: DVec2) -> Vector3 {
    to_godot(WorldPos::new(p.x, p.y, 0.0).to_local(origin))
}

/// Tufts for one square of ground, relative to its corner.
pub fn grass_buffer(
    chunk: &Chunk,
    covered: &Covered,
    corner: DVec2,
    size: f64,
    density: f32,
) -> Vec<f32> {
    let start = corner - chunk.id.origin();
    let key = (corner.x as i64, corner.y as i64);
    let count = (size * size) as f32 * density;
    let mut out = Vec::with_capacity(count as usize * STRIDE);
    for i in 0..count as i64 {
        let random = |salt: u64| hash(key.0 * 4096 + i, key.1, salt);
        let offset = DVec2::new(random(1).into(), random(2).into()) * size;
        let p = start + offset;
        if covered.at(p.x as f32, p.y as f32) {
            continue;
        }
        let vertex = (p / BASE_SPACING).round();
        let class = chunk.terrain.classes[vertex.y as usize * BASE_VERTS + vertex.x as usize];
        let up = chunk.terrain.height_at(p.x, p.y);
        // Share of tufts that grow here, their height, spread and kind.
        let (share, height, spread, kind) = match class {
            land::GRASS => (0.97, 0.30, 1.0, 0.0),
            land::VERGE => (0.80, 0.22, 0.9, 0.0),
            land::FARMLAND => (1.0, 0.55, 0.75, 1.0),
            land::FOREST => (0.55, 0.48, 1.4, 2.0),
            land::SAND => (0.10, 0.35, 0.8, 0.0),
            _ => (0.0, 0.0, 0.0, 0.0),
        };
        if up < 1.7 || random(3) >= share {
            continue;
        }
        let height = height * (0.55 + 0.9 * random(4) * random(5).max(0.35));
        let at = Vec3::new(offset.x as f32, up as f32 - 0.03, -offset.y as f32);
        let scale = Vec3::new(spread, height, spread);
        out.extend(instance_matrix(random(6) * TAU, scale, at));
        let place = p / CHUNK_SIZE;
        out.extend([place.x as f32, place.y as f32, random(7), kind]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covered_squares_follow_triangles() {
        let mut road = MeshData::default();
        for (x, y) in [(10.0, 10.0), (30.0, 10.0), (10.0, 30.0)] {
            road.positions.push(Vec3::new(x, 0.0, -y));
        }
        road.indices = vec![0, 1, 2];
        let covered = Covered::new(&road, &[]);
        assert!(covered.at(12.0, 12.0));
        assert!(!covered.at(28.0, 28.0));
        assert!(!covered.at(5.0, 12.0));
        assert!(covered.at(9.9, 15.0), "margin beside the edge");
    }

    #[test]
    fn yaw_turns_clockwise() {
        // A quarter turn clockwise brings the front (-Z, north) to the east.
        let m = instance_matrix(TAU / 4.0, Vec3::ONE, Vec3::ZERO);
        let front = [-m[2], -m[6], -m[10]];
        assert!((front[0] - 1.0).abs() < 1e-6, "{front:?}");
    }

    #[test]
    fn wires_end_at_both_poles() {
        let to = QPoint {
            east: 45 * 1024,
            north: 0,
            up: 0,
        };
        let wires = Wires::new(&[PowerSpan {
            from: QPoint::default(),
            to,
            yaw: [16_384; 2],
        }]);
        let low = wires.positions.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let high = wires.positions.iter().map(|p| p.x).fold(0.0, f32::max);
        assert!(low.abs() < 1e-3);
        assert!((high - to.to_local().x).abs() < 1e-3);
        assert!(wires.positions.iter().all(|p| p.y > 6.0));
    }
}
