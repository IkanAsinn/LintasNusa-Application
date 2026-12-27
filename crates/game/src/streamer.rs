//! Loads, shows and removes chunks around the player.
//!
//! Worker threads read files and build all geometry. The main thread only
//! hands finished arrays to the engine, in small steps under a time budget.

use crate::convert::{Surface, to_godot};
use crate::far_ground::FarGround;
use crate::island::Island;
use crate::landmark::{LandmarkModels, Monument};
use crate::scenery::*;
use crate::skyline::City;
use geo::{CHUNK_SIZE, ChunkId, WorldPos};
use glam::DVec2;
use godot::classes::geometry_instance_3d::GiMode;
use godot::classes::physics_server_3d::{BodyMode, BodyState};
use godot::classes::{Material, Mesh, MeshInstance3D, MultiMeshInstance3D, PhysicsServer3D};
use godot::prelude::*;
use map_format::*;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

/// Chunks closer than this are drawn in detail.
const VISUAL_RADIUS: f64 = 1300.0;
/// Chunks closer than this get collision shapes.
const COLLISION_RADIUS: f64 = 350.0;
/// Extra distance before something is removed again, against flickering.
const KEEP_MARGIN: f64 = 250.0;
const WORKERS: usize = 2;
const MAX_IN_FLIGHT: usize = 4;
/// Collision shapes per chunk edge.
const COLLISION_TILES: usize = 4;
/// Physics layer of everything the wheels can stand on.
pub const GROUND_LAYER: u32 = 1;
/// Trees, poles and houses: they stop the car's body but not its wheels.
pub const OBSTACLE_LAYER: u32 = 4;

/// Everything about a chunk that can be computed without the engine.
struct Prepared {
    chunk: Chunk,
    terrain: Surface,
    road: Surface,
    collision: Vec<Vec<Vector3>>,
    /// Stretched boxes and house models by kind, plant pictures, wires.
    objects: Vec<(Drawn, Vec<f32>)>,
    wires: Wires,
    rails: Surface,
    strips: Surface,
    covered: Covered,
}

#[derive(Clone, Copy)]
enum Drawn {
    Model(ObjectKind),
    Pictures,
    Wires,
    Rails,
    Strips,
}

impl Prepared {
    fn new(chunk: Chunk, views: &PlantViews) -> Self {
        let terrain = terrain_mesh(&chunk.terrain);
        let mut road = MeshData::default();
        for strip in &chunk.roads {
            road.append(&road_mesh(strip));
            road.append(&bridge_sides_mesh(strip));
        }
        for patch in &chunk.junctions {
            road.append(&junction_mesh(patch));
        }
        pave_shoulders(&mut road, &chunk.terrain);
        let mut solid = road.clone();
        solid.append(&rail_walls(&chunk.rails));
        let strips = strips_mesh(&chunk.objects);
        solid.append(&strips);
        // Clockwise, like the drawn mesh.
        let flip = |tile: Vec<glam::Vec3>| -> Vec<Vector3> {
            tile.chunks_exact(3)
                .flat_map(|t| [t[0], t[2], t[1]].map(to_godot))
                .collect()
        };
        let collision = terrain
            .collision_tiles(COLLISION_TILES)
            .into_iter()
            .chain(solid.collision_tiles(COLLISION_TILES))
            .map(flip)
            .collect();
        let mut objects = Vec::new();
        for kind in ObjectKind::ALL {
            let buffer =
                if kind.is_plant() || kind.is_tower() || kind.is_strip() || is_drawn_near(kind) {
                    continue;
                } else if kind.is_model() {
                    model_buffer(&chunk.objects, kind)
                } else {
                    box_buffer(&chunk.objects, kind)
                };
            objects.push((Drawn::Model(kind), buffer));
        }
        objects.push((Drawn::Pictures, picture_buffer(&chunk.objects, views)));
        objects.retain(|(_, buffer)| !buffer.is_empty());
        let wires = Wires::new(&chunk.power_spans);
        if !wires.is_empty() {
            objects.push((Drawn::Wires, Vec::new()));
        }
        let rails = Surface::from(&rail_mesh(&chunk.rails));
        if !rails.is_empty() {
            objects.push((Drawn::Rails, Vec::new()));
        }
        let strips = Surface::from(&strips);
        if !strips.is_empty() {
            objects.push((Drawn::Strips, Vec::new()));
        }
        let covered = Covered::new(&road, &chunk.objects);
        Self {
            terrain: Surface::from(&terrain),
            road: Surface::from(&road),
            collision,
            objects,
            wires,
            rails,
            strips,
            covered,
            chunk,
        }
    }
}

struct Live {
    data: Prepared,
    root: Gd<Node3D>,
    /// Next drawing step: terrain, road, then one per object kind.
    next_visual: usize,
    /// Body and shape per finished collision tile.
    bodies: Vec<(Rid, Rid)>,
}

impl Live {
    fn visual_steps(&self) -> usize {
        2 + self.data.objects.len()
    }

    fn is_drawn(&self) -> bool {
        self.next_visual >= self.visual_steps()
    }

    fn is_solid(&self) -> bool {
        self.bodies.len() == self.data.collision.len()
    }
}

/// Longest single engine call of each kind so far, in milliseconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct StepTimes {
    pub terrain: f64,
    pub road: f64,
    pub objects: f64,
    pub collision: f64,
    pub unload: f64,
    /// Longest whole update while driving.
    pub update: f64,
}

/// Materials and models, the same on every island.
pub struct Look {
    pub terrain: Option<Gd<Material>>,
    road: Option<Gd<Material>>,
    plain: Option<Gd<Material>>,
    strips: Option<Gd<Material>>,
    models: Models,
    pub landmarks: LandmarkModels,
}

impl Look {
    pub fn load() -> Result<Rc<Self>, String> {
        let mut models = Models::load()?;
        models.meshes.extend(box_meshes());
        Ok(Rc::new(Self {
            terrain: load_material("res://materials/terrain.tres"),
            road: load_material("res://materials/road.tres"),
            plain: load_material("res://materials/car.tres"),
            strips: load_material("res://materials/strip.tres"),
            models,
            landmarks: LandmarkModels::load()?,
        }))
    }
}

pub struct Streamer {
    pub island: Rc<Island>,
    known: HashSet<ChunkId>,
    live: HashMap<ChunkId, Live>,
    requested: HashSet<ChunkId>,
    far: FarGround,
    landmarks: Vec<Monument>,
    city: Option<City>,
    pub look: Rc<Look>,
    parent: Gd<Node3D>,
    space: Rid,
    jobs: Option<Sender<ChunkId>>,
    done: Receiver<(ChunkId, Result<Prepared, String>)>,
    workers: Vec<JoinHandle<()>>,
    pub times: StepTimes,
    pub errors: Vec<String>,
}

pub fn read_manifest(dir: &Path) -> Result<RegionManifest, String> {
    let path = dir.join(MANIFEST_FILE);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let manifest: RegionManifest =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if manifest.format_version != FORMAT_VERSION {
        return Err(FormatError::WrongVersion(manifest.format_version).to_string());
    }
    Ok(manifest)
}

pub fn read_atlas(dir: &Path) -> Result<Atlas, String> {
    let path = dir.join(ATLAS_FILE);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn read_far(dir: &Path, manifest: &RegionManifest) -> Result<FarTerrain, String> {
    let path = dir.join(&manifest.far_terrain);
    std::fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|b| FarTerrain::decode(&b).map_err(|e| e.to_string()))
        .map_err(|e| format!("{}: {e}", path.display()))
}

pub fn read_skyline(dir: &Path, manifest: &RegionManifest) -> Result<Skyline, String> {
    let Some(name) = &manifest.skyline else {
        return Ok(Skyline {
            island: manifest.island,
            synthetic: manifest.synthetic,
            towers: Vec::new(),
        });
    };
    let path = dir.join(name);
    std::fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|b| Skyline::decode(&b).map_err(|e| e.to_string()))
        .map_err(|e| format!("{}: {e}", path.display()))
}

pub fn read_chunk(store: &ChunkStore, id: ChunkId) -> Result<Chunk, String> {
    decode_chunk(&store.read(id)?).map_err(|e| format!("{}: {e}", chunk_file_name(id)))
}

impl Streamer {
    pub fn new(
        island: Rc<Island>,
        mut parent: Gd<Node3D>,
        space: Rid,
        origin: DVec2,
        look: Rc<Look>,
    ) -> Self {
        let views = look.models.views;
        let (jobs, job_queue) = channel::<ChunkId>();
        let (results, done) = channel();
        let job_queue = Arc::new(Mutex::new(job_queue));
        let workers = (0..WORKERS)
            .map(|_| {
                let (queue, results, store) =
                    (job_queue.clone(), results.clone(), island.chunks.clone());
                std::thread::spawn(move || {
                    loop {
                        let job = queue.lock().expect("queue lock").recv();
                        let Ok(id) = job else { return };
                        let prepared = read_chunk(&store, id).map(|c| Prepared::new(c, &views));
                        if results.send((id, prepared)).is_err() {
                            return;
                        }
                    }
                })
            })
            .collect();

        let manifest = &island.manifest;
        let known = manifest
            .chunks
            .iter()
            .map(|c| ChunkId::new(manifest.island, c[0], c[1]))
            .collect();
        let material = look.terrain.clone();
        let far = FarGround::new(island.clone(), parent.clone(), material, origin);
        let mut landmarks: Vec<Monument> = manifest
            .landmarks
            .iter()
            .map(|l| {
                let mut monument = Monument::new(l, &look.landmarks, &mut parent, &|p| p);
                monument.make_solid(&look.landmarks, space);
                monument
            })
            .collect();
        for landmark in &mut landmarks {
            landmark.move_to_origin(origin);
        }
        let city = City::new(&island.skyline, manifest.island, parent.clone(), origin);
        Self {
            island,
            known,
            live: HashMap::new(),
            requested: HashSet::new(),
            far,
            landmarks,
            city,
            look,
            parent,
            space,
            jobs: Some(jobs),
            done,
            workers,
            times: StepTimes::default(),
            errors: Vec::new(),
        }
    }

    /// Call once per frame. Stops starting new work once `budget_ms` is used up.
    pub fn update(&mut self, focus: WorldPos, origin: DVec2, budget_ms: f64) {
        let start = Instant::now();
        while let Ok((id, result)) = self.done.try_recv() {
            self.requested.remove(&id);
            match result {
                Ok(data) => {
                    let mut root = Node3D::new_alloc();
                    root.set_position(chunk_position(id, origin));
                    self.parent.add_child(&root);
                    let live = Live {
                        data,
                        root,
                        next_visual: 0,
                        bodies: Vec::new(),
                    };
                    self.live.insert(id, live);
                }
                Err(message) => {
                    godot_error!("{message}");
                    self.known.remove(&id);
                    self.errors.push(message);
                }
            }
        }

        let here = focus.plane();
        self.far.update(here);
        if let Some(city) = &mut self.city {
            city.update(here);
        }
        let mut near = self.nearby(here, VISUAL_RADIUS);
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for &(_, id) in &near {
            if self.requested.len() >= MAX_IN_FLIGHT {
                break;
            }
            if !self.live.contains_key(&id) && self.requested.insert(id) {
                let jobs = self.jobs.as_ref().expect("open until dropped");
                jobs.send(id).expect("workers run until dropped");
            }
        }

        // Ground to stand on comes before anything that is only seen.
        for &(distance, id) in &near {
            while distance < COLLISION_RADIUS
                && start.elapsed().as_secs_f64() * 1000.0 < budget_ms
                && self.live.get(&id).is_some_and(|l| !l.is_solid())
            {
                self.add_collision_tile(id, origin);
            }
        }
        for &(_, id) in &near {
            while start.elapsed().as_secs_f64() * 1000.0 < budget_ms
                && self.live.get(&id).is_some_and(|l| !l.is_drawn())
            {
                self.draw_next(id);
            }
        }
        self.unload_one(here);
        let spent = start.elapsed().as_secs_f64() * 1000.0;
        self.times.update = self.times.update.max(spent);
    }

    fn nearby(&self, p: DVec2, radius: f64) -> Vec<(f64, ChunkId)> {
        let center = ChunkId::containing(self.island.manifest.island, p);
        let reach = (radius / CHUNK_SIZE).ceil() as i32;
        let mut out = Vec::new();
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let id = center.offset(dx, dy);
                let distance = id.distance_to(p);
                if distance <= radius && self.known.contains(&id) {
                    out.push((distance, id));
                }
            }
        }
        out
    }

    fn add_collision_tile(&mut self, id: ChunkId, origin: DVec2) {
        let start = Instant::now();
        let live = self.live.get_mut(&id).expect("checked by caller");
        let faces = PackedVector3Array::from(live.data.collision[live.bodies.len()].as_slice());
        let mut server = PhysicsServer3D::singleton();
        let shape = server.concave_polygon_shape_create();
        let data = vdict! { "faces" => &faces, "backface_collision" => false };
        server.shape_set_data(shape, &data.to_variant());
        let body = server.body_create();
        server.body_set_mode(body, BodyMode::STATIC);
        server.body_set_collision_layer(body, GROUND_LAYER);
        server.body_set_collision_mask(body, 0);
        server.body_add_shape(body, shape);
        let at = Transform3D::new(Basis::IDENTITY, chunk_position(id, origin));
        server.body_set_state(body, BodyState::TRANSFORM, &at.to_variant());
        server.body_set_space(body, self.space);
        live.bodies.push((body, shape));
        track(&mut self.times.collision, start);
    }

    fn draw_next(&mut self, id: ChunkId) {
        let start = Instant::now();
        let live = self.live.get_mut(&id).expect("checked by caller");
        let step = live.next_visual;
        live.next_visual += 1;
        let slot = match step {
            0 | 1 => {
                let (surface, material) = if step == 0 {
                    (&live.data.terrain, &self.look.terrain)
                } else {
                    (&live.data.road, &self.look.road)
                };
                if !surface.is_empty() {
                    let mut node = MeshInstance3D::new_alloc();
                    node.set_mesh(&surface.to_mesh());
                    node.set_material_override(material.as_ref());
                    live.root.add_child(&node);
                }
                if step == 0 {
                    &mut self.times.terrain
                } else {
                    &mut self.times.road
                }
            }
            _ => {
                let (what, buffer) = &live.data.objects[step - 2];
                let models = &self.look.models;
                match what {
                    Drawn::Wires => {
                        let mut node = MeshInstance3D::new_alloc();
                        node.set_mesh(&live.data.wires.to_mesh());
                        node.set_material_override(models.wire.as_ref());
                        node.set_gi_mode(GiMode::DISABLED);
                        live.root.add_child(&node);
                    }
                    Drawn::Rails => {
                        let mut node = MeshInstance3D::new_alloc();
                        node.set_mesh(&live.data.rails.to_mesh());
                        node.set_material_override(models.rail.as_ref());
                        live.root.add_child(&node);
                    }
                    Drawn::Strips => {
                        let mut node = MeshInstance3D::new_alloc();
                        node.set_mesh(&live.data.strips.to_mesh());
                        node.set_material_override(self.look.strips.as_ref());
                        live.root.add_child(&node);
                    }
                    Drawn::Pictures => {
                        let mut node = MultiMeshInstance3D::new_alloc();
                        let quad = models.picture.clone().upcast();
                        node.set_multimesh(&multimesh(&quad, buffer));
                        node.set_material_override(models.picture_material.as_ref());
                        // Pictures turn, so the engine cannot guess their size.
                        let bounds = node.get_aabb().grow(14.0);
                        node.set_custom_aabb(bounds);
                        node.set_gi_mode(GiMode::DISABLED);
                        live.root.add_child(&node);
                    }
                    Drawn::Model(kind) => {
                        let mut node = MultiMeshInstance3D::new_alloc();
                        node.set_multimesh(&multimesh(&models.meshes[kind], buffer));
                        if !kind.is_model() {
                            node.set_material_override(self.look.plain.as_ref());
                        }
                        live.root.add_child(&node);
                    }
                }
                &mut self.times.objects
            }
        };
        track(slot, start);
        if live.is_drawn() {
            self.far.hide(id);
        }
    }

    /// Removes at most one far chunk, or the collision of one, per frame.
    fn unload_one(&mut self, here: DVec2) {
        let start = Instant::now();
        let gone = self
            .live
            .keys()
            .copied()
            .find(|id| id.distance_to(here) > VISUAL_RADIUS + KEEP_MARGIN);
        if let Some(id) = gone {
            self.far.reveal(id);
            let mut live = self.live.remove(&id).expect("just found");
            free_bodies(&mut live.bodies);
            live.root.queue_free();
        } else {
            let too_far = |id: &ChunkId| id.distance_to(here) > COLLISION_RADIUS + KEEP_MARGIN;
            let Some((_, live)) = self
                .live
                .iter_mut()
                .find(|(id, l)| !l.bodies.is_empty() && too_far(id))
            else {
                return;
            };
            free_bodies(&mut live.bodies);
        }
        track(&mut self.times.unload, start);
    }

    /// Moves everything after the floating origin changed. Bodies move through
    /// the physics server, so ray casts in the same step already see it.
    pub fn move_to_origin(&mut self, origin: DVec2) {
        let mut server = PhysicsServer3D::singleton();
        for (&id, live) in &mut self.live {
            let position = chunk_position(id, origin);
            live.root.set_position(position);
            let at = Transform3D::new(Basis::IDENTITY, position).to_variant();
            for &(body, _) in &live.bodies {
                server.body_set_state(body, BodyState::TRANSFORM, &at);
            }
        }
        self.far.move_to_origin(origin);
        if let Some(city) = &mut self.city {
            city.move_to_origin(origin);
        }
        for landmark in &mut self.landmarks {
            landmark.move_to_origin(origin);
        }
    }

    /// Takes everything out of the world, before another map comes.
    pub fn close(&mut self) {
        for (_, mut live) in self.live.drain() {
            free_bodies(&mut live.bodies);
            live.root.queue_free();
        }
        self.far.close();
        if let Some(city) = self.city.take() {
            city.close();
        }
        for landmark in self.landmarks.drain(..) {
            landmark.close();
        }
    }

    /// Share of the chunks around a point that are ready, from 0 to 1.
    pub fn progress(&self, focus: WorldPos) -> f32 {
        let near = self.nearby(focus.plane(), VISUAL_RADIUS);
        if near.is_empty() {
            return 1.0;
        }
        let ready = near.iter().filter(|(distance, id)| {
            self.live
                .get(id)
                .is_some_and(|l| l.is_drawn() && (*distance >= COLLISION_RADIUS || l.is_solid()))
        });
        ready.count() as f32 / near.len() as f32
    }

    /// Is there something to stand on at this place (or no map at all)?
    pub fn is_solid_at(&self, p: WorldPos) -> bool {
        let id = ChunkId::of(self.island.manifest.island, p);
        !self.known.contains(&id) || self.live.get(&id).is_some_and(Live::is_solid)
    }

    pub fn loaded(&self) -> usize {
        self.live.values().filter(|l| l.is_drawn()).count()
    }

    /// Data of all loaded chunks.
    pub fn chunks(&self) -> impl Iterator<Item = &Chunk> {
        self.live.values().map(|l| &l.data.chunk)
    }

    /// Ground height below roads and bridges, if that chunk is loaded.
    pub fn ground_height(&self, p: DVec2) -> Option<f64> {
        let id = ChunkId::containing(self.island.manifest.island, p);
        let local = p - id.origin();
        let live = self.live.get(&id)?;
        Some(live.data.chunk.terrain.height_at(local.x, local.y))
    }

    /// Is there a road right here and at this height?
    pub fn is_near_road(&self, p: WorldPos) -> bool {
        let stations = self.live.values().flat_map(|l| {
            let origin = l.data.chunk.id.origin();
            let roads = l.data.chunk.roads.iter();
            roads
                .flat_map(|r| &r.stations)
                .map(move |s| (s.center.to_world(origin), s.half_width_m()))
        });
        stations.into_iter().any(|(at, half)| {
            (at.up - p.up).abs() < 2.5 && at.plane().distance(p.plane()) < half + 4.0
        })
    }

    /// Is this place on the pavement of a junction?
    pub fn is_on_junction(&self, p: WorldPos) -> bool {
        /// Junctions are not larger, and pavement further up or down is another road.
        const REACH: f64 = 90.0;
        const LEVEL: f64 = 2.0;
        let id = ChunkId::containing(self.island.manifest.island, p.plane());
        // A junction is in the chunk of its middle, which may be the next one.
        let near = (-1..=1).flat_map(|x| (-1..=1).map(move |y| id.offset(x, y)));
        let near = near.filter(|id| id.distance_to(p.plane()) < REACH);
        near.filter_map(|id| self.live.get(&id)).any(|l| {
            let origin = l.data.chunk.id.origin();
            let patches = l.data.chunk.junctions.iter();
            patches
                .filter(|j| {
                    let first = j.vertices.first().map(|v| v.0.to_world(origin));
                    first.is_some_and(|v| {
                        v.plane().distance(p.plane()) < REACH && (v.up - p.up).abs() < 12.0
                    })
                })
                .any(|j| {
                    j.indices.chunks_exact(3).any(|t| {
                        let v = [0, 1, 2].map(|i| &j.vertices[usize::from(t[i])]);
                        if v.iter().any(|v| v.1 != PatchPart::Pavement) {
                            return false;
                        }
                        let c = v.map(|v| v.0.to_world(origin));
                        let d = c.map(|c| c.plane() - p.plane());
                        let side = [0, 1, 2].map(|i| d[i].perp_dot(d[(i + 1) % 3]));
                        let inside =
                            side.iter().all(|s| *s >= 0.0) || side.iter().all(|s| *s <= 0.0);
                        inside && (c[0].up - p.up).abs() < LEVEL
                    })
                })
        })
    }

    /// Objects of loaded chunks within a distance.
    pub fn objects_near(
        &self,
        p: DVec2,
        radius: f64,
    ) -> impl Iterator<Item = (ChunkId, &ObjectPlacement)> {
        self.live
            .iter()
            .filter(move |(id, _)| id.distance_to(p) <= radius)
            .flat_map(move |(id, live)| {
                let local = p - id.origin();
                let objects = live.data.chunk.objects.iter();
                objects
                    .filter(move |o| {
                        let at =
                            DVec2::new(f64::from(o.position.east), f64::from(o.position.north));
                        (at * UNIT).distance_squared(local) < radius * radius
                    })
                    .map(move |o| (*id, o))
            })
    }

    /// Traffic lights of loaded chunks, in no particular order.
    pub fn signals(&self) -> impl Iterator<Item = (ChunkId, &SignalPlan)> {
        self.live
            .iter()
            .flat_map(|(&id, live)| live.data.chunk.signals.iter().map(move |s| (id, s)))
    }

    /// Toll plazas and traffic signs of loaded chunks, in no particular order.
    pub fn tolls(&self) -> impl Iterator<Item = (ChunkId, &TollGate)> {
        let live = self.live.iter();
        live.flat_map(|(&id, live)| live.data.chunk.tolls.iter().map(move |t| (id, t)))
    }

    pub fn signs(&self) -> impl Iterator<Item = (ChunkId, &RoadSign)> {
        let live = self.live.iter();
        live.flat_map(|(&id, live)| live.data.chunk.signs.iter().map(move |s| (id, s)))
    }

    /// Grass for a square of ground, or nothing while its chunk is missing.
    pub fn grass_buffer(&self, corner: DVec2, size: f64, density: f32) -> Option<Vec<f32>> {
        let middle = corner + size / 2.0;
        let id = ChunkId::containing(self.island.manifest.island, middle);
        let data = &self.live.get(&id)?.data;
        Some(grass_buffer(
            &data.chunk,
            &data.covered,
            corner,
            size,
            density,
        ))
    }

    pub fn models(&self) -> &Models {
        &self.look.models
    }

    /// Nearest road cross-section among loaded chunks.
    /// The closest cross-section of a road, and how many lanes it has.
    pub fn nearest_station(&self, p: DVec2) -> Option<(WorldPos, Station, u8)> {
        self.nearest_station_where(p, |_, _| true)
    }

    /// Is there a map here at all, loaded or not?
    pub fn has_map(&self, p: DVec2) -> bool {
        let id = ChunkId::containing(self.island.manifest.island, p);
        self.known.contains(&id)
    }

    /// The same among the cross-sections that `fits` accepts.
    pub fn nearest_station_where(
        &self,
        p: DVec2,
        fits: impl Fn(&WorldPos, &Station) -> bool,
    ) -> Option<(WorldPos, Station, u8)> {
        self.best_station(|at, s| fits(at, s).then(|| at.plane().distance_squared(p)))
    }

    /// The loaded cross-section with the lowest `rank`, of those that have one.
    pub fn best_station(
        &self,
        rank: impl Fn(&WorldPos, &Station) -> Option<f64>,
    ) -> Option<(WorldPos, Station, u8)> {
        self.live
            .values()
            .flat_map(|l| {
                let origin = l.data.chunk.id.origin();
                l.data
                    .chunk
                    .roads
                    .iter()
                    .flat_map(|r| r.stations.iter().map(|s| (s, r.lanes)))
                    .map(move |(s, lanes)| (s.center.to_world(origin), *s, lanes))
            })
            .filter_map(|found| Some((rank(&found.0, &found.1)?, found)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, found)| found)
    }
}

impl Drop for Streamer {
    fn drop(&mut self) {
        self.jobs = None;
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        for live in self.live.values_mut() {
            free_bodies(&mut live.bodies);
        }
    }
}

fn free_bodies(bodies: &mut Vec<(Rid, Rid)>) {
    let mut server = PhysicsServer3D::singleton();
    for (body, shape) in bodies.drain(..) {
        server.free_rid(body);
        server.free_rid(shape);
    }
}

fn track(slot: &mut f64, start: Instant) {
    *slot = slot.max(start.elapsed().as_secs_f64() * 1000.0);
}

pub fn chunk_position(id: ChunkId, origin: DVec2) -> Vector3 {
    let o = id.origin();
    to_godot(WorldPos::new(o.x, o.y, 0.0).to_local(origin))
}

/// Unit boxes for things that are stretched to their size.
fn box_meshes() -> HashMap<ObjectKind, Gd<Mesh>> {
    use crate::shape::Shape;
    let mut pier = Shape::default();
    pier.block([-0.5, 0.0, -0.5], [0.5, 1.0, 0.5], [0.55, 0.54, 0.51]);
    let mut post = Shape::default();
    post.block([-0.5, 0.0, -0.5], [0.5, 0.75, 0.5], [0.85, 0.85, 0.82]);
    post.block([-0.5, 0.75, -0.5], [0.5, 0.92, 0.5], [0.65, 0.10, 0.08]);
    post.block([-0.5, 0.92, -0.5], [0.5, 1.0, 0.5], [0.85, 0.85, 0.82]);
    let towers = ObjectKind::ALL.into_iter().filter(|k| k.is_tower());
    let tower = crate::skyline::body_mesh();
    [
        (ObjectKind::BridgePier, pier),
        (ObjectKind::GuidePost, post),
    ]
    .into_iter()
    .map(|(kind, shape)| (kind, Surface::from(&shape.mesh).to_mesh().upcast()))
    .chain(towers.map(|kind| (kind, tower.clone())))
    .collect()
}

fn box_buffer(objects: &[ObjectPlacement], kind: ObjectKind) -> Vec<f32> {
    let mut out = Vec::new();
    for o in objects.iter().filter(|o| o.kind == kind) {
        let turn = f32::from(o.yaw) / 65536.0 * std::f32::consts::TAU;
        let size = glam::Vec3::from_array(o.size_cm.map(|v| f32::from(v) / 100.0));
        out.extend(instance_matrix(turn, size, o.position.to_local()));
        out.extend([0.0; 4]);
    }
    out
}
