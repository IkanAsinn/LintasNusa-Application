//! The vehicles of others: `traffic-core` decides where they drive, this puts
//! them on the ground, lets them be hit, and draws them.

use crate::car_model::head_beam;
use crate::convert::{quat_to_glam, quat_to_godot, to_glam, to_godot};
use crate::custom::{COLORS, Look, SLOTS, Slot};
use crate::smoke::{Source, load_of};
use crate::streamer::{GROUND_LAYER, OBSTACLE_LAYER, Streamer};
use crate::synth::{PASSING, Passing};
use crate::traffic_model::{Design, Shared, Shell, Signals};
use crate::vehicles;
use geo::{ChunkId, WorldPos};
use glam::{DVec2, DVec3, Mat3, Quat, Vec3};
use godot::classes::file_access::ModeFlags;
use godot::classes::physics_server_3d::{BodyAxis, BodyMode, BodyParameter, BodyState};
use godot::classes::{
    FileAccess, PhysicsDirectSpaceState3D, PhysicsRayQueryParameters3D, PhysicsServer3D,
    SpotLight3D, World3D,
};
use godot::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use traffic_core::{Actor, Blinker, Class, Config, Eye, Kind, Space, Traffic, Vehicle};

/// Physics layer of the vehicles of others.
pub const TRAFFIC_LAYER: u32 = 8;
const PLAYER_LAYER: u32 = crate::car::CAR_LAYER;

/// Closer than this they can be hit.
const SOLID_M: f64 = 70.0;
/// Closer than this their wheels follow the drawn ground.
const GROUNDED_M: f64 = 120.0;
/// Headlamps that light up the road at the same time.
const BEAMS: usize = 5;
const BEAM_M: f64 = 140.0;
/// After a collision they stand this long before they try to drive on.
const REST_S: f64 = 6.0;
/// And if it stands badly, it turns for so long at most.
const TURN_S: f64 = 9.0;
/// Seconds after which somebody who was hit and cannot get back alone, from a
/// ditch or the foot of a bridge, is put back on the lane.
const LOST_S: f64 = 25.0;
/// A bus answers a horn from this far.
const CALL_M: f64 = 70.0;
/// And greets somebody who stands this close to its road.
const WAVE_M: f64 = 30.0;
/// Horns of buses, as options of the slot `Horn` in the garage.
const TUNES: [u8; 6] = [4, 1, 5, 6, 7, 8];
const CHOICE: &str = "user://traffic.txt";

/// How busy the roads are, in the order of `counts` in `traffic.toml`.
pub const LEVELS: [&str; 4] = ["Kosong", "Sepi", "Sedang", "Ramai"];
const USUAL: usize = 2;

pub fn saved_level() -> usize {
    let text = FileAccess::get_file_as_string(CHOICE).to_string();
    let found = LEVELS.iter().position(|l| *l == text.trim());
    found.unwrap_or(USUAL)
}

pub fn save_level(level: usize) {
    if let Some(mut file) = FileAccess::open(CHOICE, ModeFlags::WRITE) {
        file.store_string(LEVELS[level]);
    }
}

/// What the others have to know about the player.
pub struct Player {
    /// Sounds the horn.
    pub calls: bool,
    pub body: Rid,
    pub car: Actor,
    pub walker: Option<Actor>,
    pub eye: Eye,
}

#[derive(Clone, Copy)]
pub struct Pose {
    pub position: DVec3,
    pub orientation: Quat,
    /// Pitch and roll of the body on its springs.
    pub tilt: [f32; 2],
    pub steer: f32,
    pub driven: f64,
}

pub struct Solid {
    body: Rid,
    hull: Rid,
}

impl Drop for Solid {
    fn drop(&mut self) {
        let mut server = PhysicsServer3D::singleton();
        server.free_rid(self.body);
        server.free_rid(self.hull);
    }
}

/// Only physics moves it, since it was hit.
struct Adrift {
    driver: Box<Vehicle>,
    /// Seconds since it was touched and came to rest.
    rest: f64,
    /// Seconds left to turn into the lane, for those that stand badly.
    turns: f64,
    /// Seconds since it was hit.
    since: f64,
}

/// When a bus plays its tune for somebody who asks.
#[derive(Clone, Copy, Debug, Default)]
struct Greeting {
    /// Seconds until it does, once it was asked.
    wait: Option<f64>,
    /// Seconds until it can be asked again.
    rests: f64,
}

impl Greeting {
    /// True once for each answer. `slow` from 0 to 1 is how long the driver
    /// takes to think of it.
    fn step(&mut self, asked: bool, slow: f64, dt: f64) -> bool {
        self.rests = (self.rests - dt).max(0.0);
        if asked && self.rests == 0.0 {
            self.wait = Some(0.5 + 0.9 * slow);
            self.rests = 12.0;
        }
        match &mut self.wait {
            Some(left) if *left > dt => *left -= dt,
            Some(_) => {
                self.wait = None;
                return true;
            }
            None => {}
        }
        false
    }
}

struct Other {
    kind: usize,
    shell: Shell,
    before: Pose,
    now: Pose,
    /// How much higher the ground is than the lane says, front and rear, and
    /// its slope to the right.
    ground: Option<[f64; 3]>,
    solid: Option<Solid>,
    adrift: Option<Adrift>,
    /// Between 0 and 1, so that not all indicators blink together.
    phase: f64,
    blinker: Blinker,
    brakes: bool,
    horn: bool,
    /// As in the slot `Horn` of [`Look`].
    horn_kind: u8,
    greeting: Greeting,
    speed: f64,
    acceleration: f64,
}

impl Other {
    fn new(kind: usize, shell: Shell, seed: u64) -> Self {
        Self {
            kind,
            shell,
            before: Pose::NONE,
            now: Pose::NONE,
            ground: None,
            solid: None,
            adrift: None,
            phase: (seed % 97) as f64 / 97.0,
            blinker: Blinker::Off,
            brakes: false,
            horn: false,
            horn_kind: 0,
            greeting: Greeting::default(),
            speed: 0.0,
            acceleration: 0.0,
        }
    }
}

pub struct Others {
    core: Traffic,
    shared: Shared,
    /// One more with every frame of the loading screen.
    designs: Vec<Design>,
    others: BTreeMap<u32, Other>,
    beams: Vec<Gd<SpotLight3D>>,
    ray: Gd<PhysicsRayQueryParameters3D>,
    parent: Gd<Node3D>,
    known: HashSet<ChunkId>,
    graph_age: f64,
    /// Vehicles that something else drives, for the traffic to mind.
    pub guests: Vec<Actor>,
    ticks: u32,
    /// Collisions so far.
    pub hits: usize,
    /// Tunes that buses played for somebody.
    pub tunes: u32,
}

fn local(p: DVec3, origin: DVec2) -> Vec3 {
    WorldPos::new(p.x, p.y, p.z).to_local(origin)
}

fn world(p: Vec3, origin: DVec2) -> DVec3 {
    let p = WorldPos::from_local(p, origin);
    DVec3::new(p.east, p.north, p.up)
}

/// Paint for one of many: mostly what a car park shows, and now and then
/// somebody who spent the savings on it.
fn everyday_look(class: Class, seed: u64) -> Look {
    let mut bits = seed;
    let mut below = |n: u64| {
        bits = bits
            .wrapping_mul(0x5851_F42D_4C95_7F2D)
            .wrapping_add(0x1405_7B7E_F767_814F);
        (bits >> 33) % n
    };
    let heavy = matches!(class, Class::Truck | Class::Bus);
    let loud = below(100) < if heavy { 45 } else { 5 };
    let mut look = if loud {
        Look::random(seed)
    } else {
        Look::stock()
    };
    // Weights in percent.
    let sober: &[(&str, u64)] = match class {
        Class::Car => &[
            ("Putih mutiara", 29),
            ("Hitam", 23),
            ("Perak", 16),
            ("Abu semen", 13),
            ("Merah marun", 6),
            ("Merah cabai", 4),
            ("Biru malam", 4),
            ("Cokelat kopi", 3),
            ("Hijau hutan", 1),
            ("Oranye", 1),
        ],
        Class::Bike => &[
            ("Hitam", 34),
            ("Merah cabai", 22),
            ("Putih mutiara", 14),
            ("Biru balap", 12),
            ("Abu semen", 8),
            ("Merah marun", 6),
            ("Hijau hutan", 4),
        ],
        Class::Truck => &[
            ("Kuning kunyit", 40),
            ("Putih mutiara", 20),
            ("Merah cabai", 14),
            ("Hijau hutan", 13),
            ("Biru balap", 13),
        ],
        Class::Bus => &[
            ("Putih mutiara", 40),
            ("Biru malam", 15),
            ("Merah marun", 15),
            ("Hijau hutan", 15),
            ("Oranye", 15),
        ],
    };
    if !loud || class == Class::Truck {
        let mut left = below(sober.iter().map(|c| c.1).sum());
        for (name, weight) in sober {
            if left < *weight {
                look.choose(Slot::Paint, name);
                break;
            }
            left -= weight;
        }
    }
    if !loud {
        look.choose(Slot::Finish, ["Metalik", "Kilap"][below(2) as usize]);
        look.choose(Slot::Rims, "Perak");
    }
    if class == Class::Truck {
        let (_, _, pictures) = SLOTS[Slot::Tailgate as usize];
        look.choose(
            Slot::Tailgate,
            pictures[below(pictures.len() as u64) as usize],
        );
    }
    if class == Class::Bus {
        look.choose(Slot::Pattern, "Garis samping");
        look.choose(Slot::Accent, COLORS[below(COLORS.len() as u64) as usize].0);
    }
    if heavy || below(100) < 6 {
        let words = [
            "DOA IBU",
            "UTAMAKAN SELAMAT",
            "PULANG MALU, TAK PULANG RINDU",
            "CICILAN KE-3",
            "PELAN-PELAN, ADA MANTAN",
        ];
        look.choose(Slot::Sticker, words[below(words.len() as u64) as usize]);
    } else {
        look.choose(Slot::Sticker, "Kosong");
    }
    look
}

/// Height of the ground below a place.
fn feel(
    space: &mut Gd<PhysicsDirectSpaceState3D>,
    ray: &mut Gd<PhysicsRayQueryParameters3D>,
    at: Vec3,
) -> Option<f64> {
    ray.set_from(to_godot(at + Vec3::Y * 1.6));
    ray.set_to(to_godot(at - Vec3::Y * 1.6));
    let hit = space.intersect_ray(&*ray);
    let point: Vector3 = hit.get("position")?.try_to().ok()?;
    Some(f64::from(point.y))
}

impl Others {
    pub fn new(parent: Gd<Node3D>, level: usize, seed: u64) -> Result<Self, String> {
        let text = FileAccess::get_file_as_string("res://data/traffic.toml").to_string();
        let config = Config::read(&text, vehicles::sheet)?;
        let mut core = Traffic::new(config, seed);
        core.level = level;
        let mut ray = PhysicsRayQueryParameters3D::new_gd();
        ray.set_collision_mask(GROUND_LAYER);
        let mut parent = parent;
        let beams = (0..BEAMS)
            .map(|_| {
                let mut beam = head_beam();
                // Shadows of so many lamps would cost too much.
                beam.set("shadow_enabled", &false.to_variant());
                beam.set("spot_range", &55.0.to_variant());
                beam.set("light_energy", &20.0.to_variant());
                parent.add_child(&beam);
                beam
            })
            .collect();
        Ok(Self {
            core,
            shared: Shared::new(),
            designs: Vec::new(),
            others: BTreeMap::new(),
            beams,
            ray,
            parent,
            known: HashSet::new(),
            graph_age: f64::INFINITY,
            guests: Vec::new(),
            ticks: 0,
            hits: 0,
            tunes: 0,
        })
    }

    /// Prepares one more model. From 0 to 1 how many are ready.
    pub fn prepare(&mut self) -> Result<f32, String> {
        let kinds = &self.core.config.kinds;
        if self.core.level > 0 && self.designs.len() < kinds.len() {
            let id = &kinds[self.designs.len()].id;
            self.designs.push(Design::new(id, &self.shared)?);
        }
        Ok(self.ready())
    }

    pub fn ready(&self) -> f32 {
        match self.core.level {
            0 => 1.0,
            _ => self.designs.len() as f32 / self.core.config.kinds.len() as f32,
        }
    }

    pub fn level(&self) -> usize {
        self.core.level
    }

    /// Everybody is gone, for when the player is on another island.
    pub fn leave(&mut self) {
        self.core.vehicles.clear();
        for o in self.others.values_mut() {
            o.adrift = None;
        }
        self.graph_age = f64::INFINITY;
        self.guests.clear();
    }

    pub fn kinds(&self) -> &[Kind] {
        &self.core.config.kinds
    }

    /// Models by kind. Empty while there is no traffic at all.
    pub fn designs(&mut self) -> &mut [Design] {
        &mut self.designs
    }

    pub fn design(&self, kind: usize) -> &Design {
        &self.designs[kind]
    }

    /// Somebody new, not yet anywhere.
    pub fn dress(&mut self, kind: usize, seed: u64) -> Shell {
        let class = self.core.config.kinds[kind].class;
        let for_hire = matches!(class, Class::Truck | Class::Bus);
        let look = everyday_look(class, seed);
        self.designs[kind].shell(&look, seed, for_hire, &mut self.parent)
    }

    /// Vehicles of the traffic with their front bumpers.
    pub fn bumpers(&self) -> impl Iterator<Item = (u32, DVec3, DVec3)> {
        self.core.vehicles.iter().map(|v| {
            let (front, rear) = v.reaches(&self.core.config);
            (v.id, front, rear)
        })
    }

    pub fn vehicle_length(&self, id: u32) -> f32 {
        let o = self.others.get(&id);
        o.map_or(0.0, |o| self.designs[o.kind].size[2])
    }

    /// Lets somebody leave the traffic: kind, shell and speed.
    pub fn release(&mut self, id: u32) -> Option<(usize, Shell, f64)> {
        let i = self.core.vehicles.iter().position(|v| v.id == id)?;
        let o = self.others.remove(&id)?;
        let v = self.core.vehicles.swap_remove(i);
        Some((o.kind, o.shell, v.speed))
    }

    /// Takes somebody who drives by himself into the traffic, if there is room
    /// on the lane under his front bumper.
    pub fn adopt(
        &mut self,
        kind: usize,
        shell: Box<Shell>,
        bumper: DVec3,
        heading: DVec2,
        player: &Player,
    ) -> Result<(), Box<Shell>> {
        let found = self.core.graph.nearest(bumper, heading, 4.0);
        let Some((at, along)) = found.map(|(lane, along)| (lane.at, along)) else {
            return Err(shell);
        };
        let space = Space {
            room: 6.0,
            beside: 2.4,
            junction: 30.0,
        };
        let Some(id) = self
            .core
            .put_between(kind, at, along, &actors(player), space)
        else {
            return Err(shell);
        };
        let v = self
            .core
            .vehicles
            .last_mut()
            .expect("it was just put there");
        v.speed = v.speed.min(3.0);
        let mut o = Other::new(kind, *shell, v.seed);
        let now = driven_pose(v, &self.designs[kind], &o, 0.0);
        (o.before, o.now) = (now, now);
        self.others.insert(id, o);
        Ok(())
    }

    pub fn set_level(&mut self, level: usize) {
        self.core.level = level;
    }

    /// Fills the roads for the start of a drive.
    pub fn fill(&mut self, streamer: &Streamer, player: &Player, [hour, warm]: [f64; 2]) {
        self.learn_roads(streamer);
        let actors = actors(player);
        self.core.fill(player.eye, hour, &actors);
        for _ in 0..(warm * 60.0) as usize {
            self.core.update(1.0 / 60.0, player.eye, hour, &actors);
        }
    }

    pub fn clear_around(&mut self, at: DVec3, radius: f64) {
        self.core.clear_around(at, radius);
        for o in self.others.values_mut() {
            if o.now.position.distance(at) < radius && o.adrift.is_some() {
                // Taken away with the next step.
                o.adrift = None;
            }
        }
    }

    /// Lanes of loaded chunks come, those of others go.
    fn learn_roads(&mut self, streamer: &Streamer) {
        self.graph_age = 0.0;
        let graph = &mut self.core.graph;
        let loaded: HashSet<_> = streamer.chunks().map(|c| c.id).collect();
        for id in self.known.difference(&loaded) {
            graph.remove_chunk(*id);
        }
        for chunk in streamer.chunks() {
            if !graph.has_chunk(chunk.id) {
                graph.add_chunk(chunk.id, &chunk.lanes, &chunk.signals);
            }
        }
        self.known = loaded;
    }

    /// Follows a move of the floating origin.
    pub fn shift(&mut self, by: Vec3) {
        let mut server = PhysicsServer3D::singleton();
        for o in self.others.values() {
            let Some(solid) = &o.solid else { continue };
            let at = server.body_get_state(solid.body, BodyState::TRANSFORM);
            let mut at: Transform3D = at.to();
            at.origin += to_godot(by);
            server.body_set_state(solid.body, BodyState::TRANSFORM, &at.to_variant());
        }
    }

    /// One step of the physics. `clock` runs the traffic lights.
    pub fn step(
        &mut self,
        streamer: &Streamer,
        space: &Gd<World3D>,
        origin: DVec2,
        player: &Player,
        [clock, hour]: [f64; 2],
        dt: f64,
    ) {
        self.core.clock = clock - dt;
        if self.ready() < 1.0 {
            // Switched on during the drive.
            if let Err(e) = self.prepare() {
                godot_error!("{e}");
                self.core.level = 0;
            }
            return;
        }
        self.ticks = self.ticks.wrapping_add(1);
        self.graph_age += dt;
        if self.graph_age > 0.5 {
            self.learn_roads(streamer);
        }
        self.notice_hits(player.body);
        self.drift(origin, player, dt);
        let mut actors = self.actors(player, None, dt);
        actors.append(&mut self.guests);
        self.core.update(dt, player.eye, hour, &actors);

        let mut physics = space.get_direct_space_state().expect("world has a space");
        let mut present = BTreeSet::new();
        for v in &self.core.vehicles {
            present.insert(v.id);
            let design = &mut self.designs[v.kind];
            let kind = &self.core.config.kinds[v.kind];
            let away = v.front_axle.distance(player.eye.position);
            let is_new = !self.others.contains_key(&v.id);
            let o = self.others.entry(v.id).or_insert_with(|| {
                let look = everyday_look(kind.class, v.seed);
                let for_hire = matches!(kind.class, Class::Truck | Class::Bus);
                let shell = design.shell(&look, v.seed, for_hire, &mut self.parent);
                Other::new(v.kind, shell, v.seed)
            });
            let often = away < 45.0 || (self.ticks + v.id).is_multiple_of(3);
            if away > GROUNDED_M {
                o.ground = None;
            } else if often || o.ground.is_none() {
                let felt = stand(v, design, origin, &mut physics, &mut self.ray);
                let share = if away < 45.0 { 0.25 } else { 0.6 };
                o.ground = match (o.ground, felt) {
                    (Some(old), Some(new)) => {
                        Some(std::array::from_fn(|i| old[i] + (new[i] - old[i]) * share))
                    }
                    (old, new) => new.or(old),
                };
            }
            let now = driven_pose(v, design, o, dt as f32);
            o.before = if is_new { now } else { o.now };
            o.now = now;
            o.blinker = v.blinker;
            o.brakes = v.brakes;
            o.horn = v.horn;
            o.horn_kind = 0;
            if design.params.air_horns() {
                // Children beside the road get it without asking.
                let asked = player.calls && away < CALL_M
                    || player.walker.is_some() && away < WAVE_M && v.speed > 3.0;
                let greets = o.greeting.step(asked, o.phase, dt);
                // In a queue the plain horn says enough.
                if greets || v.horn && v.speed > 5.0 {
                    o.horn = true;
                    o.horn_kind = TUNES[v.seed as usize % TUNES.len()];
                    self.tunes += u32::from(greets);
                }
            }
            o.speed = v.speed;
            o.acceleration = v.acceleration;
            if away > SOLID_M {
                o.solid = None;
                continue;
            }
            let velocity = (o.now.position - o.before.position) / dt;
            let solid = o
                .solid
                .get_or_insert_with(|| Solid::new(design, kind.mass_kg, space));
            solid.carry(&o.now, velocity, origin);
        }
        let gone: Vec<u32> = self
            .others
            .iter()
            .filter(|(id, o)| o.adrift.is_none() && !present.contains(id))
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            let o = self.others.remove(&id).expect("it was listed");
            self.designs[o.kind].put_away(o.shell);
        }
    }

    /// Whoever is not steered by `core`, but for `except`.
    fn actors(&self, player: &Player, except: Option<u32>, dt: f64) -> Vec<Actor> {
        let mut actors = actors(player);
        let others = self.others.iter();
        for (_, o) in others.filter(|(id, o)| o.adrift.is_some() && Some(**id) != except) {
            let design = &self.designs[o.kind];
            let kind = &self.core.config.kinds[o.kind];
            let end = |z: f32| {
                let at = o.now.orientation * Vec3::new(0.0, design.ground, z);
                o.now.position + DVec3::new(at.x.into(), (-at.z).into(), at.y.into())
            };
            let nose = design.axles[0] - kind.front_overhang_m as f32;
            let velocity = (o.now.position - o.before.position).truncate() / dt;
            actors.push(Actor {
                front: end(nose),
                rear: end(nose + kind.length_m as f32),
                velocity,
                width: kind.width_m,
            });
        }
        actors
    }

    /// Whoever was touched by the player, or by somebody who was, is on its own.
    fn notice_hits(&mut self, player: Rid) {
        let mut server = PhysicsServer3D::singleton();
        let bodies = |o: &Other| o.solid.as_ref().map(|s| s.body);
        let mut hard: Vec<Rid> = vec![player];
        let loose = self.others.values().filter(|o| o.adrift.is_some());
        hard.extend(loose.filter_map(bodies));
        let mut hit = Vec::new();
        for (id, o) in &mut self.others {
            let Some(body) = bodies(o) else { continue };
            let Some(state) = server.body_get_direct_state(body) else {
                continue;
            };
            let touched = (0..state.get_contact_count())
                .any(|i| hard.contains(&state.get_contact_collider(i)));
            match &mut o.adrift {
                Some(a) if touched => a.rest = 0.0,
                None if touched => hit.push(*id),
                _ => {}
            }
        }
        for id in hit {
            let Some(driver) = self.core.take(id) else {
                continue;
            };
            self.hits += 1;
            let o = self.others.get_mut(&id).expect("it was listed");
            o.adrift = Some(Adrift {
                driver,
                rest: 0.0,
                turns: 0.0,
                since: 0.0,
            });
            let is_bike = self.designs[o.kind].is_bike;
            o.solid.as_ref().expect("it was hit").let_go(is_bike);
        }
    }

    /// Those that were hit: they slide, stand, and drive on if they can.
    fn drift(&mut self, origin: DVec2, player: &Player, dt: f64) {
        let mut over = Vec::new();
        let mut lost = Vec::new();
        for (id, o) in self.others.iter_mut().filter(|o| o.1.adrift.is_some()) {
            let (Some(a), Some(solid)) = (&mut o.adrift, &o.solid) else {
                continue;
            };
            let (at, orientation) = solid.place();
            solid.stay_upright(orientation, dt as f32);
            o.before = o.now;
            o.now.position = world(at, origin);
            o.now.orientation = orientation;
            o.now.tilt = o.now.tilt.map(|t| t * 0.9);
            a.since += dt;
            let moved = (o.now.position - o.before.position).length();
            let forward = orientation * Vec3::NEG_Z;
            let step = o.now.position - o.before.position;
            // Wheels turn as far as it still rolls ahead.
            o.now.driven += step.x * f64::from(forward.x) - step.y * f64::from(forward.z);
            o.speed = moved / dt;
            o.acceleration = 0.0;
            o.horn = a.rest > 1.5 && a.rest < 2.1;
            a.rest = if o.speed < 0.25 { a.rest + dt } else { 0.0 };
            let away = o.now.position - player.eye.position;
            let behind = away.truncate().dot(player.eye.direction) < 0.0;
            if away.length() > SOLID_M * 4.0 || away.length() > 60.0 && behind {
                over.push((*id, false));
            } else if a.since > LOST_S {
                lost.push(*id);
            } else if a.turns > 0.0 {
                a.turns -= dt;
                if let Some((way, right)) = Traffic::way_of(&a.driver, o.now.position) {
                    // Aims a little towards the lane.
                    let aim = way + way.perp() * (right * 0.12).clamp(-0.6, 0.6);
                    solid.turn_towards(orientation, aim);
                }
                over.push((*id, true));
            } else if a.rest > REST_S && (orientation * Vec3::Y).y > 0.94 {
                over.push((*id, true));
            }
        }
        for id in lost {
            let actors = self.actors(player, Some(id), dt);
            let o = self.others.get_mut(&id).expect("it was listed");
            let Some(a) = o.adrift.take() else { continue };
            match self.core.put_home(a.driver, &actors) {
                Ok(()) => (o.solid, o.ground) = (None, None),
                Err(driver) => {
                    // Somebody stands there.
                    let since = LOST_S - 2.0;
                    o.adrift = Some(Adrift { driver, since, ..a });
                }
            }
        }
        for (id, drives_on) in over {
            let o = self.others.get_mut(&id).expect("it was listed");
            let Some(a) = o.adrift.take() else { continue };
            if !drives_on {
                continue;
            }
            let design = &self.designs[o.kind];
            let end = |z: f32| {
                let at = o.now.orientation * Vec3::new(0.0, design.ground, z);
                o.now.position + DVec3::new(at.x.into(), (-at.z).into(), at.y.into())
            };
            let axles = design.axles.map(end);
            match self.core.put_back(a.driver, axles[0], axles[1]) {
                Ok(()) => o.solid = None,
                Err(driver) => {
                    // Without success it waits and tries again.
                    let turns = match a.turns {
                        0.0 => TURN_S,
                        left => left.max(0.0),
                    };
                    o.adrift = Some(Adrift {
                        driver,
                        rest: 0.0,
                        turns,
                        since: a.since,
                    });
                }
            }
        }
    }

    /// Once per drawn frame. `t` runs from 0 to 1 between two steps.
    pub fn draw(&mut self, t: f32, origin: DVec2, eye: Vec3, lamps: bool, night: f32) {
        self.shared.set_night(night);
        let day = if night < 0.4 { 1.8 } else { 1.0 };
        let clock = self.core.clock;
        let mut shining: Vec<(f32, Vec3, Quat, Vec3)> = Vec::new();
        for o in self.others.values_mut() {
            let design = &self.designs[o.kind];
            let (a, b) = (&o.before, &o.now);
            let at = local(a.position.lerp(b.position, f64::from(t)), origin);
            let turn = a.orientation.slerp(b.orientation, t);
            o.shell.root.set_transform(Transform3D::new(
                Basis::from_quaternion(quat_to_godot(turn)),
                to_godot(at),
            ));
            let mix = |x: f32, y: f32| x + (y - x) * t;
            let tilt = Quat::from_rotation_x(mix(a.tilt[0], b.tilt[0]))
                * Quat::from_rotation_z(mix(a.tilt[1], b.tilt[1]));
            let pivot = Vec3::Y * (design.ground + 0.45);
            let body = Transform3D::new(
                Basis::from_quaternion(quat_to_godot(tilt)),
                to_godot(pivot - tilt * pivot),
            );
            let driven = a.driven + (b.driven - a.driven) * f64::from(t);
            design.pose(&mut o.shell, body, mix(a.steer, b.steer), driven);

            // Motorcycles have to drive with their lamps on by day too.
            let head = lamps || design.is_bike;
            let blinks = (clock * 1.45 + o.phase).fract() < 0.5;
            let on = |yes: bool| f32::from(u8::from(yes));
            let hazard = o.adrift.is_some();
            let left = hazard || o.blinker == Blinker::Left;
            let right = hazard || o.blinker == Blinker::Right;
            o.shell.show(Signals {
                front: [on(head), on(left && blinks), on(right && blinks), day],
                back: [on(head), on(o.brakes || hazard), 0.0],
            });
            let away = at.distance(eye);
            if lamps && night > 0.1 && f64::from(away) < BEAM_M {
                shining.push((away, at, turn, design.beam));
            }
        }
        shining.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (i, beam) in self.beams.iter_mut().enumerate() {
            let on = shining.get(i);
            beam.set_visible(on.is_some());
            if let Some((_, at, turn, place)) = on {
                let place = Vec3::new(0.0, place.y, place.z - 0.1);
                let down = *turn * Quat::from_rotation_x(-0.05);
                beam.set_transform(Transform3D::new(
                    Basis::from_quaternion(quat_to_godot(down)),
                    to_godot(*at + *turn * place),
                ));
            }
        }
    }

    /// The loudest ones around, for the ears at `eye` that look along `right`
    /// turned by a quarter.
    pub fn heard(&self, origin: DVec2, eye: Vec3, right: Vec3) -> [Passing; PASSING] {
        let mut near: Vec<(f32, u32, &Other)> = self
            .others
            .iter()
            .map(|(id, o)| (local(o.now.position, origin).distance(eye), *id, o))
            .filter(|(away, ..)| *away < 160.0)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out = [Passing::default(); PASSING];
        for (slot, (away, id, o)) in out.iter_mut().zip(near) {
            let design = &self.designs[o.kind];
            let engine = design.params.engine();
            let way = local(o.now.position, origin) - eye;
            let toward = local(o.before.position, origin).distance(eye) - away;
            let speed = o.speed as f32;
            let (gear, rpm) = turning(speed, design.is_bike, engine.idle_rpm, engine.max_rpm);
            // Whoever stands keeps a foot on the brake.
            let slowing = (-o.acceleration as f32 - 0.5) / 3.0;
            let holding = if speed < 0.2 { 0.4 } else { 0.0 };
            *slot = Passing {
                id: id + 1,
                motor: design.params.motor(),
                rpm,
                gear,
                brake: slowing.clamp(holding, 1.0),
                load: (0.25 + o.acceleration as f32 * 0.35).clamp(0.05, 1.0),
                speed,
                gain: (4.0 / away.max(2.5)).powf(1.25),
                pan: way.normalize_or_zero().dot(right),
                approach: toward * 60.0,
                horn: o.horn,
                horn_kind: o.horn_kind,
                heavy: matches!(
                    self.core.config.kinds[o.kind].class,
                    Class::Truck | Class::Bus
                ),
            };
        }
        out
    }

    /// Diesel engines within `reach` of the camera, as drawn at `t`.
    pub fn diesels(&self, t: f32, origin: DVec2, eye: Vec3, reach: f32) -> Vec<Source> {
        let mut found = Vec::new();
        for (id, o) in &self.others {
            let design = &self.designs[o.kind];
            let (a, b) = (&o.before, &o.now);
            let position = local(a.position.lerp(b.position, f64::from(t)), origin);
            let away = position.distance(eye);
            let kind = &self.core.config.kinds[o.kind];
            let Some(vehicle) = vehicles::known(&kind.id) else {
                continue;
            };
            if away > reach || !design.params.motor().diesel {
                continue;
            }
            let turn = a.orientation.slerp(b.orientation, t);
            let forward = turn * Vec3::NEG_Z;
            let engine = design.params.engine();
            let speed = o.speed as f32;
            let (gear, _) = turning(speed, false, engine.idle_rpm, engine.max_rpm);
            let load = match &o.adrift {
                Some(_) => 0.0,
                None => load_of(
                    speed,
                    o.acceleration as f32,
                    forward.y,
                    (kind.power_kw * 1000.0 / kind.mass_kg) as f32,
                    self.core.config.manners(kind.class).acceleration as f32,
                ),
            };
            let body = design.params.body();
            found.push(Source {
                id: id + 1,
                vehicle,
                // Nobody else has pipes from the garage.
                pipes: 0,
                position,
                turn,
                velocity: forward * speed,
                plan: [design.size[0], design.size[2], body.box_center_m[2]],
                load,
                gear,
                away,
            });
        }
        found
    }

    /// For tests.
    pub fn report(&self, at: DVec3) -> Report {
        let near = |o: &&Other| o.now.position.distance(at) < 60.0;
        Report {
            count: self.others.len(),
            hits: self.hits,
            tunes: self.tunes,
            adrift: self.others.values().filter(|o| o.adrift.is_some()).count(),
            near: self.others.values().filter(near).count(),
            off_lane: self
                .others
                .values()
                .filter(near)
                .filter_map(|o| o.ground)
                .map(|g| g[0].abs().max(g[1].abs()))
                .fold(0.0, f64::max),
            fastest: self.others.values().map(|o| o.speed).fold(0.0, f64::max),
        }
    }

    /// Somebody who drives, for tests: the rear axle, and the velocity.
    pub fn target(&self, at: DVec3) -> Option<(DVec3, DVec2)> {
        let v = self
            .core
            .vehicles
            .iter()
            .filter(|v| v.speed > 5.0 && !self.designs[v.kind].is_bike)
            .min_by(|a, b| {
                let away = |v: &Vehicle| v.rear_axle.distance(at);
                away(a).total_cmp(&away(b))
            })?;
        Some((v.rear_axle, v.forward() * v.speed))
    }
}

/// Numbers for tests.
pub struct Report {
    pub count: usize,
    pub hits: usize,
    /// Tunes that buses played for somebody.
    pub tunes: u32,
    pub adrift: usize,
    pub near: usize,
    /// Largest height between lane and ground below an axle nearby.
    pub off_lane: f64,
    pub fastest: f64,
}

/// Gear and engine speed of somebody who changes gears like most people do.
fn turning(speed: f32, bike: bool, idle: f32, most: f32) -> (u8, f32) {
    let (gears, top) = if bike { (4.0, 26.0) } else { (5.0, 30.0) };
    let share = (speed / top).clamp(0.0, 1.0);
    let gear = (share.powf(0.8) * gears).ceil().max(1.0);
    let ends = (gear / gears).powf(1.25) * top;
    let begins = ((gear - 1.0) / gears).powf(1.25) * top;
    let within = ((speed - begins) / (ends - begins)).clamp(0.0, 1.0);
    let low = if gear > 1.0 { 0.32 } else { idle / most };
    let rpm = (most * (low + (0.58 - low) * within)).max(idle);
    (gear as u8, rpm)
}

fn actors(player: &Player) -> Vec<Actor> {
    std::iter::once(player.car).chain(player.walker).collect()
}

impl Pose {
    pub const NONE: Self = Self {
        position: DVec3::ZERO,
        orientation: Quat::IDENTITY,
        tilt: [0.0; 2],
        steer: 0.0,
        driven: 0.0,
    };
}

/// How the ground differs from the lane below both axles, and its side slope.
fn stand(
    v: &Vehicle,
    design: &Design,
    origin: DVec2,
    space: &mut Gd<PhysicsDirectSpaceState3D>,
    ray: &mut Gd<PhysicsRayQueryParameters3D>,
) -> Option<[f64; 3]> {
    let forward = v.forward();
    let right = DVec2::new(forward.y, -forward.x);
    let half = f64::from(design.track) / 2.0;
    let mut feel_at = |axle: DVec3, side: f64| {
        let at = axle + (right * side).extend(0.0);
        feel(space, ray, local(at, origin))
    };
    if design.is_bike {
        let front = feel_at(v.front_axle, 0.0)? - v.front_axle.z;
        let rear = feel_at(v.rear_axle, 0.0)? - v.rear_axle.z;
        return Some([front, rear, 0.0]);
    }
    let [a, b] = [feel_at(v.front_axle, -half)?, feel_at(v.front_axle, half)?];
    let [c, d] = [feel_at(v.rear_axle, -half)?, feel_at(v.rear_axle, half)?];
    Some([
        (a + b) / 2.0 - v.front_axle.z,
        (c + d) / 2.0 - v.rear_axle.z,
        (b - a + d - c) / (4.0 * half),
    ])
}

fn driven_pose(v: &Vehicle, design: &Design, o: &Other, dt: f32) -> Pose {
    let [up_front, up_rear, slope] = o.ground.unwrap_or_default();
    let front = v.front_axle + DVec3::Z * up_front;
    let rear = v.rear_axle + DVec3::Z * up_rear;
    let way = (front - rear).as_vec3();
    let forward = Vec3::new(way.x, way.z, -way.y).normalize_or(Vec3::NEG_Z);
    let right = forward.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = right.cross(forward);
    let mut orientation = Quat::from_mat3(&Mat3::from_cols(right, up, -forward));
    orientation *= if design.is_bike {
        Quat::from_rotation_z(-v.lean as f32)
    } else {
        Quat::from_rotation_z(slope.atan() as f32)
    };
    let axle = orientation * Vec3::new(0.0, design.ground, design.axles[0]);
    let position = front - DVec3::new(axle.x.into(), (-axle.z).into(), axle.y.into());
    // Noses dive on the brakes, and bodies lean out of bends.
    let soft = if design.is_bike { 0.006 } else { 0.010 };
    let sideways = if design.is_bike {
        0.0
    } else {
        v.lean as f32 * 0.09
    };
    let wanted = [v.acceleration as f32 * soft, sideways];
    let ease = (dt * 5.0).min(1.0);
    Pose {
        position,
        orientation,
        tilt: std::array::from_fn(|i| o.now.tilt[i] + (wanted[i] - o.now.tilt[i]) * ease),
        steer: v.steer as f32,
        driven: v.driven,
    }
}

impl Solid {
    pub fn new(design: &Design, mass: f64, world: &Gd<World3D>) -> Self {
        let mut server = PhysicsServer3D::singleton();
        let hull = server.box_shape_create();
        let [width, height, length] = design.size;
        // Mirrors and handlebars give way.
        let size = [width * 0.94, height * 0.9 - 0.06, length * 0.98];
        server.shape_set_data(hull, &(Vector3::from_array(size) / 2.0).to_variant());
        let body = server.body_create();
        server.body_set_mode(body, BodyMode::RIGID);
        let middle = if design.is_bike {
            0.0
        } else {
            design.params.body().box_center_m[2]
        };
        let low = design.ground + 0.06 + size[1] / 2.0;
        let offset = Transform3D::new(Basis::IDENTITY, Vector3::new(0.0, low, middle));
        server
            .body_add_shape_ex(body, hull)
            .transform(offset)
            .done();
        server.body_set_collision_layer(body, TRAFFIC_LAYER);
        server.body_set_collision_mask(body, PLAYER_LAYER);
        for (param, value) in [
            (BodyParameter::MASS, mass.to_variant()),
            (BodyParameter::CENTER_OF_MASS, Vector3::ZERO.to_variant()),
            (BodyParameter::FRICTION, 0.55.to_variant()),
            (BodyParameter::BOUNCE, 0.05.to_variant()),
            (BodyParameter::GRAVITY_SCALE, 0.0.to_variant()),
        ] {
            server.body_set_param(body, param, &value);
        }
        server.body_set_max_contacts_reported(body, 4);
        server.body_set_space(body, world.get_space());
        Self { body, hull }
    }

    /// Nobody pushes it about, and it only moves where it is put.
    pub fn parked(design: &Design, world: &Gd<World3D>) -> Self {
        let solid = Self::new(design, 1000.0, world);
        PhysicsServer3D::singleton().body_set_mode(solid.body, BodyMode::STATIC);
        solid
    }

    /// Follows its driver.
    pub fn carry(&self, pose: &Pose, velocity: DVec3, origin: DVec2) {
        let mut server = PhysicsServer3D::singleton();
        let at = Transform3D::new(
            Basis::from_quaternion(quat_to_godot(pose.orientation)),
            to_godot(local(pose.position, origin)),
        );
        let velocity = Vector3::new(velocity.x as f32, velocity.z as f32, -velocity.y as f32);
        for (state, value) in [
            (BodyState::TRANSFORM, at.to_variant()),
            (BodyState::LINEAR_VELOCITY, velocity.to_variant()),
            (BodyState::ANGULAR_VELOCITY, Vector3::ZERO.to_variant()),
        ] {
            server.body_set_state(self.body, state, &value);
        }
    }

    /// From here on only physics moves it.
    fn let_go(&self, is_bike: bool) {
        let mut server = PhysicsServer3D::singleton();
        server.body_set_param(self.body, BodyParameter::GRAVITY_SCALE, &1.0.to_variant());
        let mask = GROUND_LAYER | OBSTACLE_LAYER | PLAYER_LAYER | TRAFFIC_LAYER;
        server.body_set_collision_mask(self.body, mask);
        if is_bike {
            // Riders put a foot down instead of falling.
            for axis in [BodyAxis::ANGULAR_X, BodyAxis::ANGULAR_Z] {
                server.body_set_axis_lock(self.body, axis, true);
            }
        }
    }

    /// Nothing rolls over in this game. No road is as steep as the lean from
    /// which this helps.
    fn stay_upright(&self, orientation: Quat, dt: f32) {
        const FROM_RAD: f32 = 0.30;
        const PUSH: f32 = 22.0;
        let up = orientation * Vec3::Y;
        let lean = up.angle_between(Vec3::Y);
        if lean < FROM_RAD {
            return;
        }
        let mut server = PhysicsServer3D::singleton();
        let state = BodyState::ANGULAR_VELOCITY;
        let turning: Vector3 = server.body_get_state(self.body, state).to();
        // Upside down there is no shorter way, so any will do.
        let back = up.cross(Vec3::Y).try_normalize();
        let back = back.unwrap_or(orientation * Vec3::Z);
        let push = PUSH * ((lean - FROM_RAD) / 0.5).min(1.0);
        let turning = to_glam(turning) * (1.0 - 2.0 * dt) + back * push * dt;
        server.body_set_state(self.body, state, &to_godot(turning).to_variant());
    }

    /// Creeps round to a direction, for a driver who sorts out the mess.
    fn turn_towards(&self, orientation: Quat, aim: DVec2) {
        let forward = orientation * Vec3::NEG_Z;
        let heading = DVec2::new(forward.x.into(), (-forward.z).into());
        let off = heading.angle_to(aim) as f32;
        let mut server = PhysicsServer3D::singleton();
        let state = BodyState::LINEAR_VELOCITY;
        let falling: Vector3 = server.body_get_state(self.body, state).to();
        let creep = forward * 1.1;
        let velocity = Vector3::new(creep.x, falling.y, creep.z);
        server.body_set_state(self.body, state, &velocity.to_variant());
        let state = BodyState::ANGULAR_VELOCITY;
        let mut turning: Vector3 = server.body_get_state(self.body, state).to();
        turning.y = (off * 2.0).clamp(-0.45, 0.45);
        server.body_set_state(self.body, state, &turning.to_variant());
    }

    fn place(&self) -> (Vec3, Quat) {
        let server = PhysicsServer3D::singleton();
        let at: Transform3D = server.body_get_state(self.body, BodyState::TRANSFORM).to();
        (to_glam(at.origin), quat_to_glam(at.basis.get_quaternion()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bus_answers_once_and_after_a_moment() {
        let mut greeting = Greeting::default();
        let dt = 1.0 / 60.0;
        // The horn is held for eleven seconds, and again later.
        let asked = |s: f64| s < 11.0 || (20.0..20.1).contains(&s);
        let answers: Vec<f64> = (0..30 * 60)
            .map(|i| f64::from(i) * dt)
            .filter(|s| greeting.step(asked(*s), 0.5, dt))
            .collect();
        assert_eq!(answers.len(), 2, "{answers:?}");
        assert!((answers[0] - 0.95).abs() < 0.1, "{answers:?}");
        assert!((answers[1] - 20.95).abs() < 0.1, "{answers:?}");
    }

    #[test]
    fn buses_only_play_tunes() {
        assert!(TUNES.iter().all(|t| crate::synth::is_tune(*t)));
    }
}
