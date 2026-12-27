//! Towers of a city. All of them come from one list for the whole map, so the
//! skyline is there before any chunk is, and nothing changes its shape when a
//! chunk loads. Close to the camera balconies, ledges and piers are added.
//!
//! What a tower looks like is made up here and in `tower.gdshader`. Only its
//! place, ground area and height are real.

use crate::convert::Surface;
use crate::scenery::{flat_position, instance_matrix, load_material, multimesh, yaw_angle};
use geo::{ChunkId, Island};
use glam::{DVec2, Vec3};
use godot::classes::geometry_instance_3d::{GiMode, ShadowCastingSetting};
use godot::classes::{Material, Mesh, MultiMeshInstance3D};
use godot::prelude::*;
use map_format::{MeshData, ObjectKind, ObjectPlacement, Skyline};
use std::collections::HashMap;

/// Towers of a square this large are one draw call.
const CELL: f64 = 2048.0;
const REACH: f64 = 16_000.0;
const LOOK_AGAIN: f64 = 500.0;
/// Balconies and ledges are drawn up to here, and collected again after so
/// many metres.
const RELIEF_REACH: f64 = 420.0;
const RELIEF_REFRESH: f64 = 40.0;
/// The lowest part goes on below the ground, which is not quite level.
const FOUNDATION: f32 = 5.0;
/// Low buildings are drawn up to here. Behind the houses nobody sees them.
const BLOCK_REACH: f32 = 5_000.0;
/// So low is a building that counts for that.
const LOW: u16 = 2_300;
/// From here on a building has red lights on its roof.
const BEACON_HEIGHT: f32 = 45.0;

/// What a box of a tower is for. The shader knows these numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    Podium,
    Shaft,
    Crown,
}

/// A box, centred on the middle of its tower. Metres from there and from the
/// ground.
#[derive(Clone, Copy, Debug)]
struct Body {
    role: Role,
    low: f32,
    high: f32,
    wide: f32,
    deep: f32,
}

/// Something in front of a wall: a slab around the tower or a pier.
#[derive(Clone, Copy, Debug)]
struct Relief {
    middle: Vec3,
    size: Vec3,
}

#[derive(Debug, Default)]
struct Design {
    /// From floor to floor, so that a whole number of them fits.
    storey: f32,
    bodies: Vec<Body>,
    /// How far balconies and ledges stand out from the shafts.
    depth: f32,
}

fn random(o: &ObjectPlacement) -> f32 {
    let place = [o.position.east, o.position.north].map(|v| v as u32);
    let h = place[0].wrapping_mul(0x9E37_79B1) ^ place[1].wrapping_mul(0x85EB_CA77);
    let h = (h ^ (h >> 15)).wrapping_mul(0xC2B2_AE3D);
    ((h ^ (h >> 13)) >> 8) as f32 / (1u32 << 24) as f32
}

fn design(o: &ObjectPlacement) -> Design {
    let [wide, high, deep] = o.size_cm.map(|v| f32::from(v) / 100.0);
    let thin = wide.min(deep);
    let chance = random(o);
    let is_tall = high > 45.0;
    let crown = if is_tall {
        (high * 0.06).clamp(3.5, 9.0)
    } else {
        0.0
    };
    let roof = high - crown;
    let storey = o.kind.storey_m().unwrap_or(4.0) as f32;
    let storeys = (roof / storey).round().max(1.0);
    let storey = roof / storeys;
    let depth = match o.kind {
        ObjectKind::TowerFlats => 1.3,
        ObjectKind::TowerHotel => 0.7,
        ObjectKind::TowerOffice => 0.55,
        _ => 0.0,
    };
    let mut bodies = Vec::new();
    let mut add = |role, low: f32, high: f32, inset: f32| {
        bodies.push(Body {
            role,
            low,
            high,
            wide: wide - 2.0 * inset,
            deep: deep - 2.0 * inset,
        });
    };
    let mut inset = 0.0;
    let mut low = -FOUNDATION;
    if is_tall && thin > 18.0 {
        low = 3.0 * storey;
        add(Role::Podium, -FOUNDATION, low, 0.0);
        inset = (thin * 0.08).clamp(1.5, 5.0);
    }
    // Some very high ones get thinner on the way up.
    if o.kind == ObjectKind::TowerGlass && high > 110.0 && thin > 26.0 && chance > 0.45 {
        let step = (storeys * 0.7).round() * storey;
        add(Role::Shaft, low, step, inset);
        low = step;
        inset += thin * 0.09;
    }
    add(Role::Shaft, low, roof, inset + depth);
    if crown > 0.0 {
        add(Role::Crown, roof, high, inset + depth + thin * 0.10);
    }
    Design {
        storey,
        bodies,
        depth,
    }
}

/// Balconies, ledges and piers of the shafts.
fn relief(o: &ObjectPlacement, design: &Design) -> Vec<Relief> {
    let mut out = Vec::new();
    let depth = design.depth;
    if depth == 0.0 {
        return out;
    }
    let shaft = design.bodies.iter().rev().find(|b| b.role == Role::Shaft);
    let Some(shaft) = shaft else {
        return out;
    };
    let (wide, deep) = (shaft.wide + 2.0 * depth, shaft.deep + 2.0 * depth);
    let base = shaft.low.max(0.0);
    let first = (base / design.storey).round() as i32;
    let last = (shaft.high / design.storey).round() as i32;
    // Height of a slab, and how much of that is below its floor.
    let (slab, below, every) = match o.kind {
        ObjectKind::TowerFlats => (1.15, 0.2, 1),
        ObjectKind::TowerHotel => (0.5, 0.25, 5),
        _ => (0.75, 0.35, 1),
    };
    for floor in first.max(1)..=last {
        if (floor - first) % every != 0 && floor != last {
            continue;
        }
        let low = floor as f32 * design.storey - below;
        out.push(Relief {
            middle: Vec3::new(0.0, low, 0.0),
            size: Vec3::new(wide, slab, deep),
        });
    }
    let pitch = match o.kind {
        ObjectKind::TowerFlats => 7.2,
        ObjectKind::TowerHotel => 3.8,
        _ => 9.0,
    };
    let thick: f32 = if o.kind == ObjectKind::TowerFlats {
        0.25
    } else {
        0.6
    };
    let high = shaft.high - base;
    // A little inside the slabs, or both would flicker.
    let (wide, deep) = (wide - 0.06, deep - 0.06);
    let post = thick.max(depth + 0.3);
    for (x, z) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        out.push(Relief {
            middle: Vec3::new(x * (wide - post) / 2.0, base, z * (deep - post) / 2.0),
            size: Vec3::new(post, high, post),
        });
    }
    // One pier through the whole tower shows on both sides. There is none at
    // the ends, where it would hide the wall around the corner.
    for (length, across, along_x) in [(wide, deep, true), (deep, wide, false)] {
        let count = (length / pitch).round().max(1.0) as i32;
        for i in 1..count {
            let t = (i as f32 / count as f32 - 0.5) * length;
            let (middle, size) = if along_x {
                (Vec3::new(t, base, 0.0), Vec3::new(thick, high, across))
            } else {
                (Vec3::new(0.0, base, t), Vec3::new(across, high, thick))
            };
            out.push(Relief { middle, size });
        }
    }
    out
}

fn kind_number(kind: ObjectKind) -> f32 {
    match kind {
        ObjectKind::BlockShops => 4.0,
        ObjectKind::BlockWorks => 5.0,
        _ => f32::from(kind as u16 - ObjectKind::TowerGlass as u16),
    }
}

/// One box as an instance: the matrix, then kind and role, dice, the height of
/// its foot above the ground, and the height of a storey.
fn instance(
    o: &ObjectPlacement,
    at: Vec3,
    (middle, size): (Vec3, Vec3),
    role: u8,
    storey: f32,
) -> [f32; 16] {
    let turn = yaw_angle(o.yaw);
    let p = at + glam::Quat::from_rotation_y(-turn) * middle;
    let mut out = [0.0; 16];
    out[..12].copy_from_slice(&instance_matrix(turn, size, p));
    out[12..].copy_from_slice(&[
        kind_number(o.kind) + 8.0 * f32::from(role),
        random(o),
        middle.y,
        storey,
    ]);
    out
}

fn body_instances(o: &ObjectPlacement, at: Vec3) -> impl Iterator<Item = [f32; 16]> {
    let Design { storey, bodies, .. } = design(o);
    bodies.into_iter().map(move |b| {
        let middle = Vec3::Y * b.low;
        let size = Vec3::new(b.wide, b.high - b.low, b.deep);
        instance(o, at, (middle, size), b.role as u8, storey)
    })
}

/// A box of 1 x 1 x 1 on the ground, whose upright edges the shader can cut
/// off. UV says which way a corner moves for that, UV2.x runs along each wall
/// from -0.5 to 0.5.
pub fn body_mesh() -> Gd<Mesh> {
    let mut m = MeshData::default();
    let mut quad = |ends: [(Vec3, [f32; 2]); 2], normal: Vec3| {
        let first = m.positions.len() as u32;
        for (i, up) in [(0, 0.0), (1, 0.0), (1, 1.0), (0, 1.0)] {
            let (p, cut) = ends[i];
            m.positions.push(p + Vec3::Y * up);
            m.normals.push(normal);
            m.colors.push([1.0; 3]);
            m.uvs.push(cut);
            m.uv2s.push([i as f32 - 0.5, 0.0]);
        }
        m.indices
            .extend([0, 1, 2, 0, 2, 3].map(|k| first + k as u32));
    };
    // Counter-clockwise from above, so walls face outwards.
    let corners = [(0.5, 0.5), (0.5, -0.5), (-0.5, -0.5), (-0.5, 0.5)];
    let mut ring: Vec<(Vec3, [f32; 2])> = Vec::new();
    for i in 0..4 {
        let [a, b, c] = [i, (i + 1) % 4, (i + 2) % 4].map(|k: usize| corners[k]);
        let [a, b, c] = [a, b, c].map(|(x, z)| Vec3::new(x, 0.0, z));
        let along = (b - a).normalize();
        let next = (c - b).normalize();
        let wall = |v: Vec3| v.cross(Vec3::Y);
        let start = (a, [along.x, along.z]);
        let end = (b, [-along.x, -along.z]);
        quad([start, end], wall(along));
        let cut = (b, [next.x, next.z]);
        quad([end, cut], wall((along + next).normalize()));
        ring.extend([start, end]);
    }
    let first = m.positions.len() as u32;
    for (p, cut) in ring {
        m.positions.push(p + Vec3::Y);
        m.normals.push(Vec3::Y);
        m.colors.push([1.0; 3]);
        m.uvs.push(cut);
        m.uv2s.push([0.0; 2]);
    }
    for i in 1..7 {
        m.indices.extend([first, first + i, first + i + 1]);
    }
    Surface::from(&m).to_mesh().upcast()
}

/// Four squares at the corners of a roof. All corners of a square lie in one
/// point, and the shader spreads them on the screen.
fn beacon_mesh() -> Gd<Mesh> {
    let mut m = MeshData::default();
    for (x, z) in [(0.5, 0.5), (0.5, -0.5), (-0.5, -0.5), (-0.5, 0.5)] {
        let first = m.positions.len() as u32;
        for uv in [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]] {
            m.positions.push(Vec3::new(x, 0.0, z));
            m.normals.push(Vec3::Y);
            m.colors.push([1.0; 3]);
            m.uvs.push(uv);
            m.uv2s.push([0.0; 2]);
        }
        m.indices.extend([0, 1, 2, 0, 2, 3].map(|k| first + k));
    }
    Surface::from(&m).to_mesh().upcast()
}

struct Tower {
    at: DVec2,
    up: f32,
    object: ObjectPlacement,
}

pub struct City {
    parent: Gd<Node3D>,
    origin: DVec2,
    towers: HashMap<(i32, i32), Vec<Tower>>,
    shown: HashMap<(i32, i32), [Gd<MultiMeshInstance3D>; 3]>,
    looked_from: Option<DVec2>,
    relief: Gd<MultiMeshInstance3D>,
    relief_from: Option<DVec2>,
    meshes: [Gd<Mesh>; 2],
    materials: [Option<Gd<Material>>; 2],
}

fn cell_of(p: DVec2) -> (i32, i32) {
    let c = (p / CELL).floor();
    (c.x as i32, c.y as i32)
}

fn cell_corner(cell: (i32, i32)) -> DVec2 {
    DVec2::new(f64::from(cell.0), f64::from(cell.1)) * CELL
}

impl City {
    /// Nothing for a map without towers.
    pub fn new(
        skyline: &Skyline,
        island: Island,
        mut parent: Gd<Node3D>,
        origin: DVec2,
    ) -> Option<Self> {
        if skyline.towers.is_empty() {
            return None;
        }
        let mut towers: HashMap<(i32, i32), Vec<Tower>> = HashMap::new();
        for &([x, y], object) in &skyline.towers {
            let place = object
                .position
                .to_world(ChunkId::new(island, x, y).origin());
            let at = place.plane();
            towers.entry(cell_of(at)).or_default().push(Tower {
                at,
                up: place.up as f32,
                object,
            });
        }
        let body = body_mesh();
        let mut relief = MultiMeshInstance3D::new_alloc();
        relief.set_multimesh(&multimesh(&body, &[]));
        relief.set_material_override(load_material("res://materials/tower_relief.tres").as_ref());
        relief.set_gi_mode(GiMode::DISABLED);
        parent.add_child(&relief);
        Some(Self {
            parent,
            origin,
            towers,
            shown: HashMap::new(),
            looked_from: None,
            relief,
            relief_from: None,
            meshes: [body, beacon_mesh()],
            materials: ["tower", "tower_beacon"]
                .map(|name| load_material(&format!("res://materials/{name}.tres"))),
        })
    }

    /// Call once per frame.
    pub fn update(&mut self, here: DVec2) {
        if self
            .looked_from
            .is_none_or(|p| p.distance(here) > LOOK_AGAIN)
        {
            self.looked_from = Some(here);
            self.look_around(here);
        }
        if self
            .relief_from
            .is_none_or(|p| p.distance(here) > RELIEF_REFRESH)
        {
            self.relief_from = Some(here);
            self.add_relief(here);
        }
    }

    fn look_around(&mut self, here: DVec2) {
        let distance = |cell: (i32, i32)| {
            let low = cell_corner(cell);
            here.clamp(low, low + CELL).distance(here)
        };
        self.shown.retain(|&cell, nodes| {
            let keep = distance(cell) < REACH + LOOK_AGAIN;
            if !keep {
                nodes.iter_mut().for_each(|n| n.queue_free());
            }
            keep
        });
        for (&cell, towers) in &self.towers {
            if distance(cell) > REACH || self.shown.contains_key(&cell) {
                continue;
            }
            let corner = cell_corner(cell);
            let (mut bodies, mut beacons, mut low) = (Vec::new(), Vec::new(), Vec::new());
            for t in towers {
                let at = local(t, corner);
                let is_low = t.object.size_cm[1] < LOW;
                let list = if is_low { &mut low } else { &mut bodies };
                list.extend(body_instances(&t.object, at).flatten());
                let high = f32::from(t.object.size_cm[1]) / 100.0;
                let design = design(&t.object);
                if let Some(top) = design.bodies.last().filter(|_| high >= BEACON_HEIGHT) {
                    let size = Vec3::new(top.wide, 1.0, top.deep);
                    let roof = Vec3::Y * (top.high + 0.6);
                    beacons.extend(instance(&t.object, at, (roof, size), 0, 0.0));
                }
            }
            let nodes = [&bodies, &beacons, &low].map(|buffer| {
                let i = usize::from(std::ptr::eq(buffer, &beacons));
                let mut node = MultiMeshInstance3D::new_alloc();
                node.set_multimesh(&multimesh(&self.meshes[i], buffer));
                node.set_material_override(self.materials[i].as_ref());
                node.set_gi_mode(GiMode::DISABLED);
                if i == 1 {
                    node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
                    let bounds = node.get_aabb().grow(60.0);
                    node.set_custom_aabb(bounds);
                }
                if std::ptr::eq(buffer, &low) {
                    node.set_visibility_range_end(BLOCK_REACH);
                }
                node.set_position(flat_position(corner, self.origin));
                self.parent.add_child(&node);
                node
            });
            self.shown.insert(cell, nodes);
        }
    }

    fn add_relief(&mut self, here: DVec2) {
        let (x, y) = cell_of(here);
        let around = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)));
        let towers = around.filter_map(|c| self.towers.get(&c)).flatten();
        let mut buffer = Vec::new();
        for t in towers.filter(|t| t.at.distance(here) < RELIEF_REACH) {
            let at = local(t, here);
            let design = design(&t.object);
            for r in relief(&t.object, &design) {
                let place = (r.middle, r.size);
                buffer.extend(instance(&t.object, at, place, 0, design.storey));
            }
        }
        if let Some(mut multi) = self.relief.get_multimesh() {
            multi.set_instance_count((buffer.len() / 16) as i32);
            if !buffer.is_empty() {
                multi.set_buffer(&PackedFloat32Array::from(buffer.as_slice()));
            }
        }
        self.relief.set_visible(!buffer.is_empty());
        self.relief.set_position(flat_position(here, self.origin));
    }

    pub fn move_to_origin(&mut self, origin: DVec2) {
        self.origin = origin;
        for (&cell, nodes) in &mut self.shown {
            for node in nodes {
                node.set_position(flat_position(cell_corner(cell), origin));
            }
        }
        if let Some(here) = self.relief_from {
            self.relief.set_position(flat_position(here, origin));
        }
    }

    pub fn close(mut self) {
        for (_, nodes) in self.shown.drain() {
            for mut node in nodes {
                node.queue_free();
            }
        }
        self.relief.queue_free();
    }
}

fn local(t: &Tower, from: DVec2) -> Vec3 {
    let d = t.at - from;
    Vec3::new(d.x as f32, t.up, -d.y as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use map_format::QPoint;

    fn towers() -> impl Iterator<Item = ObjectPlacement> {
        let kinds = ObjectKind::ALL.into_iter().filter(|k| k.is_tower());
        kinds.flat_map(|kind| {
            let sizes = [
                [900, 1_550, 900],
                [2_400, 4_400, 1_500],
                [3_000, 6_000, 1_700],
                [4_200, 21_000, 3_600],
                [20_000, 2_200, 14_000],
                [5_000, 38_500, 5_000],
            ];
            let sizes = sizes.into_iter().enumerate();
            sizes.map(move |(i, size_cm)| ObjectPlacement {
                kind,
                position: QPoint {
                    east: 1000 * i as i32,
                    north: 77,
                    up: 0,
                },
                yaw: 0,
                size_cm,
            })
        })
    }

    #[test]
    fn a_tower_is_as_high_as_in_the_map_and_stays_on_its_ground() {
        for o in towers() {
            let [wide, high, deep] = o.size_cm.map(|v| f32::from(v) / 100.0);
            let design = design(&o);
            let bodies = &design.bodies;
            assert_eq!(bodies[0].low, -FOUNDATION);
            assert!((bodies[bodies.len() - 1].high - high).abs() < 1e-3);
            // One stands on the other, and none is wider than the one below.
            for pair in bodies.windows(2) {
                assert_eq!(pair[0].high, pair[1].low);
            }
            for b in bodies {
                assert!(
                    b.wide > 4.0 && b.deep > 4.0 && b.high > b.low,
                    "{o:?} {b:?}"
                );
                assert!(b.wide <= wide && b.deep <= deep);
            }
            for r in relief(&o, &design) {
                let reach = r.middle.abs() + r.size / 2.0;
                assert!(reach.x <= wide / 2.0 + 1e-3 && reach.z <= deep / 2.0 + 1e-3);
                assert!(r.middle.y >= 0.0 && r.middle.y + r.size.y <= high + 1.0);
            }
            // Only slabs are as wide as the tower on both sides, or a wall
            // would have no windows.
            let mut upright = relief(&o, &design).into_iter().filter(|r| r.size.y > 1.2);
            let shaft = design.bodies.iter().rev().find(|b| b.role == Role::Shaft);
            let shaft = shaft.unwrap();
            assert!(upright.all(|r| {
                (r.size.x < 2.0 || r.middle.z.abs() + r.size.z / 2.0 < shaft.deep / 2.0)
                    && (r.size.z < 2.0 || r.middle.x.abs() + r.size.x / 2.0 < shaft.wide / 2.0)
            }));
            let usual = o.kind.storey_m().unwrap() as f32;
            assert!((design.storey / usual - 1.0).abs() < 0.12, "{o:?}");
        }
    }
}
