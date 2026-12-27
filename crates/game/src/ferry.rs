//! Ports and the ferry in them: models, bodies, ramps, barriers, and the shore
//! on the other side.

use crate::convert::to_godot;
use crate::convoy::{Convoy, Mount, QUEUES, STOP, YARD};
use crate::island::Island;
use crate::landmark::Monument;
use crate::streamer::{GROUND_LAYER, Look, OBSTACLE_LAYER};
use crate::voyage::{Frame, Voyage};
use geo::{Mercator, WorldPos};
use glam::{DVec2, Quat, Vec3};
use godot::classes::physics_server_3d::{BodyMode, BodyState};
use godot::classes::{
    Light3D, MeshInstance3D, OmniLight3D, PackedScene, PhysicsServer3D, PlaneMesh, ResourceLoader,
    ShaderMaterial, Shape3D, light_3d::Param,
};
use godot::prelude::*;
use map_format::Port;
use map_format::sea::Quay;
use std::path::PathBuf;
use std::rc::Rc;

const FERRY: &str = "res://assets/ferry/ferry.glb";
const TERMINAL: &str = "res://assets/ferry/terminal.glb";
pub const FERRY_NAME: &str = "KMP Selat Mayang";
/// While under way, people and vehicles aboard touch a copy of the ship that
/// lies still, far below the map. There is nothing else down there.
const STILL: f64 = -600.0;
/// Landmarks of the other island this far from its port are seen on the way.
const IN_SIGHT: f64 = 40_000.0;
/// Raised ramps stand almost upright.
/// The light of its own lamps is painted on the ship, so the lamps leave out
/// whatever is drawn on this layer.
const PAINTED: u32 = 1 << 9;
const RAISED: f32 = 95.0;
const RAMP_SECONDS: f32 = 7.0;
const BARRIER_SECONDS: f32 = 1.4;
/// Drawn only this near.
const SEEN: f64 = 9000.0;
/// Length of the white water behind it.
const WAKE: f32 = 420.0;

fn scene(path: &str) -> Result<Gd<Node3D>, String> {
    ResourceLoader::singleton()
        .load(path)
        .and_then(|r| r.try_cast::<PackedScene>().ok())
        .and_then(|s| s.instantiate())
        .and_then(|n| n.try_cast::<Node3D>().ok())
        .ok_or_else(|| format!("{path}: cannot be loaded; import the project first"))
}

/// Moves everything drawn below a node to the layer without lamps.
fn paint(root: &Gd<Node3D>) {
    let found = root
        .find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done();
    for node in found.iter_shared() {
        node.cast::<MeshInstance3D>().set_layer_mask(PAINTED);
    }
}

fn child(root: &Gd<Node3D>, name: &str) -> Option<Gd<Node3D>> {
    root.find_child_ex(name)
        .owned(false)
        .done()?
        .try_cast()
        .ok()
}

/// A mesh that stops people and wheels.
pub struct Solid {
    body: Rid,
    _shape: Gd<Shape3D>,
}

impl Solid {
    /// Takes the shape from the node `Collision` below `node`, which is not
    /// for the eye.
    fn new(node: &Gd<Node3D>, space: Rid) -> Option<Self> {
        // The importer adds numbers to names that come more than once.
        let mut mesh = node
            .find_child_ex("Collision*")
            .recursive(false)
            .owned(false)
            .done()?
            .try_cast::<MeshInstance3D>()
            .ok()?;
        let shape: Gd<Shape3D> = mesh.get_mesh()?.create_trimesh_shape()?.upcast();
        mesh.queue_free();
        Some(Self::with(shape, space))
    }

    pub fn with(shape: Gd<Shape3D>, space: Rid) -> Self {
        let mut server = PhysicsServer3D::singleton();
        let body = server.body_create();
        server.body_set_mode(body, BodyMode::STATIC);
        server.body_set_collision_layer(body, GROUND_LAYER | OBSTACLE_LAYER);
        server.body_set_collision_mask(body, 0);
        server.body_add_shape(body, shape.get_rid());
        server.body_set_space(body, space);
        Self {
            body,
            _shape: shape,
        }
    }

    pub fn place(&self, at: Transform3D) {
        PhysicsServer3D::singleton().body_set_state(
            self.body,
            BodyState::TRANSFORM,
            &at.to_variant(),
        );
    }
}

impl Drop for Solid {
    fn drop(&mut self) {
        PhysicsServer3D::singleton().free_rid(self.body);
    }
}

fn lamps(root: &mut Gd<Node3D>, range: f32, energy: f32) -> Vec<Gd<Light3D>> {
    let mut out = Vec::new();
    for i in 0..12 {
        let Some(mut place) = child(root, &format!("Light_{i}")) else {
            continue;
        };
        let mut lamp = OmniLight3D::new_alloc().upcast::<Light3D>();
        lamp.set_param(Param::RANGE, range);
        lamp.set_param(Param::ENERGY, energy);
        lamp.set_param(Param::SPECULAR, 0.3);
        lamp.set_color(Color::from_rgb(0.95, 0.97, 1.0));
        lamp.set("light_cull_mask", &i64::from(!PAINTED).to_variant());
        lamp.set_enable_distance_fade(true);
        lamp.set_distance_fade_begin(140.0);
        lamp.set_distance_fade_length(40.0);
        place.add_child(&lamp);
        out.push(lamp);
    }
    out
}

struct Ramp {
    node: Gd<Node3D>,
    solid: Option<Solid>,
    /// Which way it turns to stand up.
    sign: f32,
    /// 0 lies on the link span, 1 closes the door.
    up: f32,
}

impl Ramp {
    fn local(&self) -> Transform3D {
        let turn = Basis::from_axis_angle(
            Vector3::RIGHT,
            (self.sign * RAISED * smooth(self.up)).to_radians(),
        );
        Transform3D::new(turn, self.node.get_position())
    }
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

pub struct Ship {
    root: Gd<Node3D>,
    solid: Option<Solid>,
    /// At the quay, and at sea.
    ramps: [Option<Ramp>; 2],
    lamps: Vec<Gd<Light3D>>,
    wake: Gd<MeshInstance3D>,
    before: Frame,
    now: Frame,
    /// Rolls a little, the more the farther out.
    swell: f32,
    /// People aboard touch the copy that lies still.
    afloat: bool,
}

impl Ship {
    fn new(parent: &mut Gd<Node3D>, space: Rid) -> Result<Self, String> {
        let mut root = scene(FERRY)?;
        root.set_name("Ferry");
        parent.add_child(&root);
        let solid = Solid::new(&root, space);
        if solid.is_none() {
            return Err(format!("{FERRY} has no Collision"));
        }
        let ramps = [("RampA", -1.0), ("RampB", 1.0)].map(|(name, sign)| {
            let node = child(&root, name)?;
            Some(Ramp {
                solid: Solid::new(&node, space),
                node,
                sign,
                up: 1.0,
            })
        });
        if ramps.iter().flatten().filter(|r| r.solid.is_some()).count() < 2 {
            return Err(format!("{FERRY} has no solid ramps"));
        }
        let mut plane = PlaneMesh::new_gd();
        plane.set_size(Vector2::new(90.0, WAKE));
        plane.set_subdivide_width(8);
        plane.set_subdivide_depth(24);
        let mut wake = MeshInstance3D::new_alloc();
        wake.set_mesh(&plane);
        let shader = ResourceLoader::singleton()
            .load("res://materials/wake.tres")
            .and_then(|m| m.try_cast::<ShaderMaterial>().ok())
            .ok_or("no material for the wake")?;
        wake.set_material_override(&shader);
        wake.set(
            "cast_shadow",
            &godot::classes::geometry_instance_3d::ShadowCastingSetting::OFF.to_variant(),
        );
        // Not on the ship: the water does not roll with it.
        parent.add_child(&wake);
        let lamps = lamps(&mut root, 16.0, 5.0);
        paint(&root);
        Ok(Self {
            root,
            solid,
            ramps,
            lamps,
            wake,
            before: Frame::default(),
            now: Frame::default(),
            swell: 0.0,
            afloat: false,
        })
    }

    fn moor(&mut self, port: Frame) {
        self.now = port.berth();
        self.before = self.now;
        self.swell = 0.0;
        self.afloat = false;
        if let [Some(quay), Some(sea)] = &mut self.ramps {
            (quay.up, sea.up) = (0.0, 1.0);
        }
    }

    /// Follows its course by one step.
    pub fn sail(&mut self, to: Frame, swell: f32) {
        self.before = self.now;
        self.now = to;
        self.swell = swell;
    }

    /// The same place in the coordinates of another island.
    pub fn jump(&mut self, to: Frame) {
        self.before = to;
        self.now = to;
    }

    pub fn frame(&self) -> Frame {
        self.now
    }

    /// Between the last two steps, as it is drawn.
    pub fn mount(&self, t: f32, clock: f64, origin: DVec2) -> Mount {
        let mut mount = Mount::of(self.before.mix(self.now, f64::from(t)), origin);
        let wave = |seconds: f64, degrees: f32| {
            let phase = (clock / seconds).fract() * std::f64::consts::TAU;
            (phase.sin() as f32) * degrees.to_radians() * self.swell
        };
        mount.turn *= Quat::from_rotation_z(wave(11.3, 0.55) + wave(7.1, 0.2))
            * Quat::from_rotation_x(wave(8.9, 0.22));
        mount
    }

    /// Where people and wheels touch it.
    pub fn solid_mount(&self, origin: DVec2) -> Mount {
        if self.afloat {
            still_mount()
        } else {
            Mount::of(self.now, origin)
        }
    }

    fn place_solids(&self, origin: DVec2) {
        let at = self.solid_mount(origin).transform();
        if let Some(solid) = &self.solid {
            solid.place(at);
        }
        for ramp in self.ramps.iter().flatten() {
            ramp.node.clone().set_transform(ramp.local());
            if let Some(solid) = &ramp.solid {
                solid.place(at * ramp.local());
            }
        }
    }

    /// Shuts both doors at once, for pictures.
    pub fn close(&mut self) {
        for ramp in self.ramps.iter_mut().flatten() {
            ramp.up = 1.0;
        }
        self.place_solids(DVec2::ZERO);
    }

    pub fn is_open(&self) -> bool {
        self.ramps[0].as_ref().is_none_or(|r| r.up < 0.02)
    }

    fn turn_ramps(&mut self, quay_up: bool, dt: f32) -> bool {
        let mut moved = false;
        let goals = [f32::from(u8::from(quay_up)), 1.0];
        for (ramp, goal) in self.ramps.iter_mut().zip(goals) {
            let Some(ramp) = ramp else { continue };
            let step = (goal - ramp.up).clamp(-dt / RAMP_SECONDS, dt / RAMP_SECONDS);
            if step != 0.0 {
                ramp.up = (ramp.up + step).clamp(0.0, 1.0);
                moved = true;
            }
        }
        moved
    }

    /// Both ends look the same, so what was the bow is the stern from now on.
    fn turn_round(&mut self) {
        self.now = self.now.reversed();
        self.before = self.now;
        if let [Some(a), Some(b)] = &mut self.ramps {
            std::mem::swap(&mut a.up, &mut b.up);
        }
    }
}

/// The copy of the ship that lies still.
pub fn still_mount() -> Mount {
    Mount {
        at: WorldPos::new(0.0, 0.0, STILL),
        turn: Quat::IDENTITY,
        origin: DVec2::ZERO,
    }
}

struct Terminal {
    root: Gd<Node3D>,
    solid: Option<Solid>,
    barriers: Vec<(Gd<Node3D>, f32)>,
    lamps: Vec<Gd<Light3D>>,
    lights: [Option<Gd<Node3D>>; 3],
}

/// The island on the other side of the water.
pub struct Shore {
    pub island: Rc<Island>,
    pub port: usize,
    /// The other port in the coordinates of this island.
    pub quay: Quay,
    there: Mercator,
    here: Mercator,
    hills: Vec<(Gd<MeshInstance3D>, DVec2)>,
    landmarks: Vec<Monument>,
}

impl Shore {
    /// From this island's plane to the other's.
    pub fn over(&self) -> impl Fn(DVec2) -> DVec2 + use<> {
        let (here, there) = (self.here, self.there);
        move |p| there.forward(here.inverse(p))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Gate {
    Shut,
    /// Opens in so many seconds.
    Called(f32),
    /// The others go aboard first.
    Loading,
    Open,
}

pub enum Stage {
    Moored,
    Sailing(Box<Voyage>),
}

pub struct Harbour {
    parent: Gd<Node3D>,
    /// The one we are on comes last. The others are those seen from here before,
    /// so that nothing has to be read when the ship reaches one of them.
    islands: Vec<Rc<Island>>,
    here: Mercator,
    ports: Vec<(Port, Frame)>,
    /// The one the models stand at.
    port: usize,
    terminal: Terminal,
    pub ship: Ship,
    pub shore: Option<Shore>,
    pub stage: Stage,
    pub gate: Gate,
    pub convoy: Convoy,
    look: Rc<Look>,
    /// Somebody has queued up here since the last crossing.
    pub filled: bool,
}

fn frame_of(port: &Port) -> Frame {
    Frame {
        at: WorldPos::new(port.east, port.north, 0.0),
        yaw: port.heading_deg.to_radians(),
    }
}

impl Harbour {
    /// Nothing on a map without ports.
    pub fn new(
        island: &Rc<Island>,
        parent: Gd<Node3D>,
        space: Rid,
        origin: DVec2,
        look: Rc<Look>,
    ) -> Result<Option<Self>, String> {
        if island.manifest.ports.is_empty() {
            return Ok(None);
        }
        let mut parent = parent;
        let ship = Ship::new(&mut parent, space)?;
        let mut root = scene(TERMINAL)?;
        root.set_name("Terminal");
        parent.add_child(&root);
        let solid = Solid::new(&root, space);
        if solid.is_none() {
            return Err(format!("{TERMINAL} has no Collision"));
        }
        let barriers = ["Barrier1", "Barrier2"]
            .iter()
            .filter_map(|n| Some((child(&root, n)?, 0.0)))
            .collect();
        let lights = ["LampRed", "LampAmber", "LampGreen"].map(|n| child(&root, n));
        paint(&root);
        let terminal = Terminal {
            lamps: lamps(&mut root, 34.0, 4.0),
            solid,
            barriers,
            lights,
            root,
        };
        let mut harbour = Self {
            parent,
            islands: Vec::new(),
            here: island.manifest.island.projection(),
            ports: Vec::new(),
            port: 0,
            terminal,
            ship,
            shore: None,
            stage: Stage::Moored,
            gate: Gate::Shut,
            convoy: Convoy::default(),
            look,
            filled: false,
        };
        harbour.settle(island, Some(0), origin);
        harbour.use_port(0, origin);
        Ok(Some(harbour))
    }

    /// Learns the ports of an island. The ship stays where it is.
    pub fn settle(&mut self, island: &Rc<Island>, port: Option<usize>, origin: DVec2) {
        let manifest = &island.manifest;
        self.islands.retain(|i| i.folder != island.folder);
        self.islands.push(island.clone());
        self.here = manifest.island.projection();
        self.ports = manifest
            .ports
            .iter()
            .map(|p| (p.clone(), frame_of(p)))
            .collect();
        self.forget_shore();
        let last = self.ports.len().saturating_sub(1);
        self.port = port.unwrap_or(self.port).min(last);
        self.find_shore(origin);
        self.move_to_origin(origin);
    }

    fn forget_shore(&mut self) {
        if let Some(shore) = self.shore.take() {
            for (mut hill, _) in shore.hills {
                hill.queue_free();
            }
            for landmark in shore.landmarks {
                landmark.close();
            }
        }
    }

    /// The models stand at this port from now on, and the ship lies there.
    pub fn use_port(&mut self, port: usize, origin: DVec2) {
        let other = self.port != port;
        self.port = port;
        if other {
            self.forget_shore();
            self.find_shore(origin);
        }
        self.filled = false;
        self.gate = Gate::Shut;
        self.stage = Stage::Moored;
        self.ship.moor(self.frame());
        self.move_to_origin(origin);
    }

    /// After the crossing: the same ship, looking out to sea again.
    pub fn arrive(&mut self, origin: DVec2) {
        self.stage = Stage::Moored;
        self.gate = Gate::Open;
        self.filled = true;
        self.ship.turn_round();
        self.ship.now = self.frame().berth();
        self.ship.before = self.ship.now;
        self.ship.swell = 0.0;
        self.ship.afloat = false;
        self.move_to_origin(origin);
    }

    pub fn cast_off(&mut self, voyage: Voyage) {
        self.stage = Stage::Sailing(Box::new(voyage));
        self.ship.afloat = true;
        self.ship.place_solids(DVec2::ZERO);
    }

    pub fn voyage(&self) -> Option<&Voyage> {
        match &self.stage {
            Stage::Sailing(v) => Some(v),
            Stage::Moored => None,
        }
    }

    pub fn voyage_mut(&mut self) -> Option<&mut Voyage> {
        match &mut self.stage {
            Stage::Sailing(v) => Some(v),
            Stage::Moored => None,
        }
    }

    pub fn frame(&self) -> Frame {
        self.ports[self.port].1
    }

    pub fn quay(&self) -> Quay {
        Quay::from(&self.ports[self.port].0)
    }

    pub fn frame_index(&self) -> usize {
        self.port
    }

    pub fn name(&self) -> &str {
        &self.ports[self.port].0.name
    }

    pub fn ports(&self) -> impl Iterator<Item = (&str, Frame)> {
        self.ports.iter().map(|p| (p.0.name.as_str(), p.1))
    }

    /// Index and distance of the port nearest to a place.
    pub fn nearest(&self, p: DVec2) -> (usize, f64) {
        let away = |f: &Frame| f.at.plane().distance(p);
        let ports = self.ports.iter().enumerate();
        ports
            .map(|(i, p)| (i, away(&p.1)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, f64::INFINITY))
    }

    /// Right, up and back from the middle of the quay.
    pub fn local(&self, p: WorldPos) -> Vec3 {
        self.frame().to_local(p)
    }

    /// On the yard, the link span or the deck.
    pub fn is_paved(&self, p: WorldPos) -> bool {
        if self.voyage().is_some() {
            return true;
        }
        let l = self.local(p);
        let f = -l.z;
        let yard = (-52.0..28.0).contains(&l.x) && (-150.5..=0.5).contains(&f);
        let span = l.x.abs() < 4.1 && (0.0..22.0).contains(&f);
        yard || span || self.is_aboard(p)
    }

    /// Between the ends of the ship at its berth, on any deck.
    pub fn is_aboard(&self, p: WorldPos) -> bool {
        let l = self.ship.now.to_local(p);
        l.x.abs() < 9.6 && l.z.abs() < 54.0 && l.y > 2.5
    }

    fn find_shore(&mut self, origin: DVec2) {
        let Some((port, _)) = self.ports.get(self.port) else {
            return;
        };
        let here = self.islands.last().and_then(|i| i.folder.parent());
        let folder = here.map_or(PathBuf::from(&port.to), |p| p.join(&port.to));
        let to_port = port.to_port;
        let known = self.islands.iter().find(|i| i.folder == folder).cloned();
        let port_at = |ports: &[Port]| {
            let port = ports.get(to_port);
            port.map_or(DVec2::ZERO, |p| DVec2::new(p.east, p.north))
        };
        let shore = known.map_or_else(|| Island::read(&folder, |m| port_at(&m.ports)), Ok);
        let shore = shore.and_then(|island| {
            let Some(port) = island.manifest.ports.get(to_port) else {
                return Err(format!("{}: no port {to_port}", folder.display()));
            };
            let (there, here) = (island.manifest.island.projection(), self.here);
            let to_here = |p: DVec2| here.forward(there.inverse(p));
            let quay = Quay::from(port).mapped(to_here);
            let quay_at = port_at(&island.manifest.ports);
            let mut hills = Vec::new();
            for id in island.blocks_near(port_at(&island.manifest.ports)) {
                let Some(mesh) = island.mesh(id) else {
                    continue;
                };
                let corner = to_here(id.origin());
                let next = id.offset(1, 0).origin();
                let scale = to_here(next).distance(corner) / next.distance(id.origin());
                let mut block = MeshInstance3D::new_alloc();
                block.set_mesh(&mesh);
                block.set_material_override(self.look.terrain.as_ref());
                block.set_scale(Vector3::new(scale as f32, 1.0, scale as f32));
                self.parent.add_child(&block);
                hills.push((block, corner));
            }
            let landmarks = island.manifest.landmarks.iter();
            let landmarks = landmarks
                .filter(|l| DVec2::new(l.east, l.north).distance(quay_at) < IN_SIGHT)
                .map(|l| Monument::new(l, &self.look.landmarks, &mut self.parent, &to_here))
                .collect::<Result<_, _>>()?;
            if !self.islands.iter().any(|i| i.folder == folder) {
                self.islands.insert(0, island.clone());
            }
            Ok(Shore {
                island,
                port: to_port,
                quay,
                there,
                here,
                hills,
                landmarks,
            })
        });
        match shore {
            Ok(shore) => self.shore = Some(shore),
            // The port is there, but no ship sails.
            Err(e) => godot_warn!("no crossing from {}: {e}", self.name()),
        }
        self.place_hills(origin);
    }

    fn place_hills(&mut self, origin: DVec2) {
        for (hill, corner) in self.shore.iter_mut().flat_map(|s| &mut s.hills) {
            let at = WorldPos::new(corner.x, corner.y, 0.0).to_local(origin);
            hill.set_position(to_godot(at));
        }
        for landmark in self.shore.iter_mut().flat_map(|s| &mut s.landmarks) {
            landmark.move_to_origin(origin);
        }
    }

    pub fn move_to_origin(&mut self, origin: DVec2) {
        let at = Mount::of(self.frame(), origin).transform();
        self.terminal.root.set_transform(at);
        if let Some(solid) = &self.terminal.solid {
            solid.place(at);
        }
        self.ship.place_solids(origin);
        self.place_hills(origin);
    }

    /// Moves ramps and barriers. `near` are the vehicles around, as port
    /// coordinates.
    pub fn work(&mut self, near: &[Vec3], origin: DVec2, dt: f32) {
        let away = self.voyage().is_some();
        if self.ship.turn_ramps(away, dt) {
            self.ship.place_solids(origin);
        }
        for (i, (arm, open)) in self.terminal.barriers.iter_mut().enumerate() {
            let lane = [-5.0, -11.0][i];
            let comes = near
                .iter()
                .any(|p| (p.x - lane).abs() < 2.6 && (108.0..131.0).contains(&p.z));
            let goal = f32::from(u8::from(comes));
            let step = (goal - *open).clamp(-dt / BARRIER_SECONDS, dt / BARRIER_SECONDS);
            if step != 0.0 {
                *open += step;
                let turn = -85.0 * smooth(*open);
                arm.set_rotation_degrees(Vector3::new(0.0, 0.0, turn));
            }
        }
        let shown = match self.gate {
            Gate::Shut => 0,
            Gate::Called(_) => 1,
            Gate::Loading | Gate::Open => 2,
        };
        for (i, lamp) in self.terminal.lights.iter_mut().enumerate() {
            if let Some(lamp) = lamp
                && lamp.is_visible() != (i == shown)
            {
                lamp.set_visible(i == shown);
            }
        }
    }

    /// Is this vehicle in the queue?
    pub fn queues(&self, p: Vec3) -> bool {
        let edge = QUEUES[QUEUES.len() - 1] - 1.9;
        (edge..QUEUES[0] + 1.9).contains(&p.x)
            && (STOP - 3.0..101.0).contains(&p.z)
            && (p.y - YARD).abs() < 2.5
    }

    pub fn draw(&mut self, mount: &Mount, eye: WorldPos, lit: f32) {
        self.ship.root.set_transform(mount.transform());
        let away = |p: WorldPos| p.plane().distance(eye.plane());
        self.ship.root.set_visible(away(mount.at) < SEEN);
        let port = self.frame().at;
        self.terminal.root.set_visible(away(port) < SEEN);
        let speed = self.voyage().map_or(0.0, Voyage::speed) as f32;
        let f = mount.turn * Vec3::NEG_Z;
        let flat = Mount {
            at: WorldPos::new(mount.at.east, mount.at.north, 0.08),
            turn: Quat::from_rotation_y((-f.x).atan2(-f.z)),
            origin: mount.origin,
        };
        let mut lies = flat.transform();
        lies.origin = to_godot(
            flat.to_world(Vec3::Z * (WAKE / 2.0 + 48.0))
                .to_local(flat.origin),
        );
        self.ship.wake.set_transform(lies);
        self.ship.wake.set_visible(speed > 0.05);
        self.ship
            .wake
            .set_instance_shader_parameter("strength", &(speed / 4.6).to_variant());
        for lamp in self.ship.lamps.iter_mut().chain(&mut self.terminal.lamps) {
            lamp.set_visible(lit > 0.25);
        }
    }
}

impl Drop for Harbour {
    fn drop(&mut self) {
        // With the whole game closing the nodes may be gone already.
        for root in [&self.ship.root, &self.terminal.root] {
            if root.is_instance_valid() {
                root.clone().queue_free();
            }
        }
        let hills = self.shore.iter().flat_map(|s| &s.hills);
        for node in hills.map(|(hill, _)| hill).chain([&self.ship.wake]) {
            if node.is_instance_valid() {
                node.clone().queue_free();
            }
        }
    }
}
