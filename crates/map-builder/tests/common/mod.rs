//! Both sample regions, built once per test program.
#![allow(dead_code)]

pub mod city;
pub mod port;

use geo::ChunkId;
use glam::{DVec2, DVec3, Vec3};
use map_builder::build::{Built, build_region, read_chunk, read_manifest};
use map_builder::config::{RoadDefaults, read_toml};
use map_builder::sample::{EAST, WEST};
use map_format::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::OnceLock;

/// A region, or a window on a long one.
pub struct Region {
    pub manifest: RegionManifest,
    pub atlas: Atlas,
    /// As the game sees them, after a trip through the file format.
    pub chunks: BTreeMap<ChunkId, Chunk>,
    /// Those next to a window. They are not checked, but things in the window
    /// lean on them.
    pub around: BTreeMap<ChunkId, Chunk>,
    built: Option<Built>,
}

pub fn source_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data")
        .join(name)
}

pub fn build(name: &str) -> Built {
    build_region(&source_dir(name), &RoadDefaults::load(None).unwrap()).unwrap()
}

pub fn load(name: &str) -> Region {
    let built = build(name);
    let chunks = built
        .chunks
        .iter()
        .map(|c| (c.id, decode_chunk(&encode_chunk(c)).unwrap()))
        .collect();
    Region {
        manifest: built.manifest.clone(),
        atlas: built.atlas.clone(),
        chunks,
        around: BTreeMap::new(),
        built: Some(built),
    }
}

/// Where `map-builder build` puts the finished map.
pub fn map_dir(name: &str) -> PathBuf {
    source_dir("build").join(name)
}

/// The part of a finished map that `inside` picks. `ids` has all chunks of it.
pub fn window(name: &str, ids: &BTreeSet<ChunkId>, inside: impl Fn(ChunkId) -> bool) -> Region {
    let dir = map_dir(name);
    let get = |id: ChunkId| (id, read_chunk(&dir, id).unwrap());
    let chunks: BTreeMap<_, _> = ids
        .iter()
        .filter(|i| inside(**i))
        .map(|i| get(*i))
        .collect();
    let beside: BTreeSet<ChunkId> = chunks.keys().flat_map(|i| block(*i)).collect();
    let around = beside
        .into_iter()
        .filter(|i| ids.contains(i) && !chunks.contains_key(i));
    Region {
        manifest: read_manifest(&dir).unwrap(),
        atlas: read_toml(&dir.join(ATLAS_FILE)).unwrap(),
        around: around.map(get).collect(),
        chunks,
        built: None,
    }
}

/// A chunk and the eight around it.
fn block(id: ChunkId) -> impl Iterator<Item = ChunkId> {
    (-1..=1).flat_map(move |x| (-1..=1).map(move |y| id.offset(x, y)))
}

pub fn east() -> &'static Region {
    static REGION: OnceLock<Region> = OnceLock::new();
    REGION.get_or_init(|| load(EAST))
}

pub fn west() -> &'static Region {
    static REGION: OnceLock<Region> = OnceLock::new();
    REGION.get_or_init(|| load(WEST))
}

pub fn both() -> [&'static Region; 2] {
    std::thread::scope(|s| {
        let west = s.spawn(west);
        [east(), west.join().unwrap()]
    })
}

impl Region {
    pub fn new(manifest: RegionManifest, atlas: Atlas, chunks: BTreeMap<ChunkId, Chunk>) -> Self {
        Self {
            manifest,
            atlas,
            chunks,
            around: BTreeMap::new(),
            built: None,
        }
    }

    pub fn built(&self) -> &Built {
        self.built.as_ref().expect("a region built by this program")
    }

    pub fn get(&self, id: &ChunkId) -> Option<&Chunk> {
        self.chunks.get(id).or_else(|| self.around.get(id))
    }

    pub fn all(&self) -> impl Iterator<Item = (&ChunkId, &Chunk)> {
        self.chunks.iter().chain(&self.around)
    }

    /// Ground height from whichever chunk holds the point.
    pub fn ground_at(&self, p: DVec2) -> f64 {
        self.ground(p).expect("outside the region")
    }

    /// Nothing outside the region, where the game shows open sea.
    pub fn ground(&self, p: DVec2) -> Option<f64> {
        let id = ChunkId::containing(self.manifest.island, p);
        let local = p - id.origin();
        Some(self.get(&id)?.terrain.height_at(local.x, local.y))
    }

    /// Where to look for a place in the source.
    pub fn describe(&self, p: DVec2) -> String {
        let at = self.manifest.island.projection().inverse(p);
        format!("{:.6}, {:.6} ({:.1}, {:.1})", at.lat, at.lon, p.x, p.y)
    }

    /// All objects with their world position.
    pub fn objects(&self) -> impl Iterator<Item = (&ObjectPlacement, geo::WorldPos)> {
        self.chunks.values().flat_map(|c| {
            let origin = c.id.origin();
            c.objects
                .iter()
                .map(move |o| (o, o.position.to_world(origin)))
        })
    }
}

type Key = (i64, i64, i64);

/// Exact key of a vertex in island-wide storage units, split in four.
fn world_key(id: ChunkId, p: Vec3) -> Key {
    let o = id.origin();
    let units = |v: f64| {
        let scaled = v * 4096.0;
        assert_eq!(scaled, scaled.round(), "vertex is off the storage grid");
        scaled as i64
    };
    (
        units(o.x + f64::from(p.x)),
        units(o.y - f64::from(p.z)),
        units(f64::from(p.y)),
    )
}

/// How many borders were checked.
pub fn check_neighbours(r: &Region) -> usize {
    let mut checked = 0;
    for (id, a) in &r.chunks {
        for (dx, dy) in [(1, 0), (0, 1)] {
            let Some(b) = r.get(&id.offset(dx, dy)) else {
                continue;
            };
            let n = BASE_CELLS;
            for i in 0..BASE_VERTS {
                let (pa, pb) = if dx == 1 {
                    ((n, i), (0, i))
                } else {
                    ((i, n), (i, 0))
                };
                let index = |p: (usize, usize)| p.1 * BASE_VERTS + p.0;
                assert_eq!(a.terrain.heights[index(pa)], b.terrain.heights[index(pb)]);
                assert_eq!(a.terrain.normals[index(pa)], b.terrain.normals[index(pb)]);
                assert_eq!(a.terrain.classes[index(pa)], b.terrain.classes[index(pb)]);
            }
            checked += 1;
        }
    }
    checked
}

pub fn check_triangles(r: &Region) {
    // Every edge of every triangle in the region needs a partner running the
    // other way, except on the outer border of the region.
    let mut open: HashSet<(Key, Key)> = HashSet::new();
    for (id, chunk) in &r.chunks {
        for t in terrain_mesh(&chunk.terrain).triangles() {
            let k = t.map(|p| world_key(*id, p));
            for i in 0..3 {
                let (a, b) = (k[i], k[(i + 1) % 3]);
                if !open.remove(&(b, a)) {
                    assert!(open.insert((a, b)), "edge used twice in one direction");
                }
            }
        }
    }
    let grid = |v: i64| (v % (512 * 4096) == 0).then_some((v / (512 * 4096)) as i32);
    let island = r.manifest.island;
    for (a, b) in open {
        // A border is where the chunk on one side is missing.
        let [low_x, low_y] = [a.0.min(b.0), a.1.min(b.1)].map(|v| v.div_euclid(512 * 4096) as i32);
        let sides = match (grid(a.0), grid(a.1)) {
            (Some(x), _) if a.0 == b.0 => [(x - 1, low_y), (x, low_y)],
            (_, Some(y)) if a.1 == b.1 => [(low_x, y - 1), (low_x, y)],
            _ => panic!("crack inside a chunk between {a:?} and {b:?}"),
        };
        let there = sides.map(|(x, y)| r.chunks.contains_key(&ChunkId::new(island, x, y)));
        assert_ne!(there, [true, true], "crack between {a:?} and {b:?}");
    }
}

/// How many sections are in two chunks.
pub fn check_joints(r: &Region) -> usize {
    // Every drawn interval is stored once, and the cross-section shared by two
    // pieces has identical vertices in both chunks.
    let mut intervals: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut sections: HashMap<(u32, u32), Vec<Key>> = HashMap::new();
    let mut shared = 0;
    for (id, chunk) in r.all() {
        for strip in &chunk.roads {
            let mesh = road_mesh(strip);
            let per_station = mesh.positions.len() / strip.stations.len();
            for i in 0..strip.stations.len() as u32 {
                let station = strip.first_station + i;
                if i + 1 < strip.stations.len() as u32 {
                    assert!(intervals.insert((strip.road, station)), "stored twice");
                }
                let from = i as usize * per_station;
                let keys: Vec<_> = mesh.positions[from..from + per_station]
                    .iter()
                    .map(|&p| world_key(*id, p))
                    .collect();
                if let Some(other) = sections.insert((strip.road, station), keys.clone()) {
                    assert_eq!(other, keys, "road {} station {station}", strip.road);
                    shared += 1;
                }
            }
        }
    }
    let island = r.manifest.island;
    let roads = r.built.iter().flat_map(|b| &b.roads);
    for (n, road) in roads.enumerate() {
        for i in road.drawn[0]..road.drawn[1] {
            let middle = (road.stations[i].pos + road.stations[i + 1].pos) / 2.0;
            let stored = intervals.contains(&(n as u32, i as u32));
            let inside = r.chunks.contains_key(&ChunkId::containing(island, middle));
            assert_eq!(stored, inside, "gap in road {n} at station {i}");
        }
    }
    shared
}

/// No lane jumps. One that does leads through the air beside the road.
pub fn check_lane_steps(r: &Region) {
    let (mut longest, mut at) = (0.0, DVec2::ZERO);
    for (id, chunk) in &r.chunks {
        for lane in &chunk.lanes {
            for w in lane.points.windows(2) {
                let [a, b] = [w[0], w[1]].map(|p| p.to_world(id.origin()).plane());
                if a.distance(b) > longest {
                    (longest, at) = (a.distance(b), a);
                }
            }
        }
    }
    println!(
        "longest step of a lane: {longest:.1} m at {}",
        r.describe(at)
    );
    assert!(longest < 12.0);
}

type Pavement = HashMap<(i64, i64), Vec<[DVec3; 3]>>;

const PAVEMENT_CELL: f64 = 3.0;

fn pavement_cell(p: DVec2) -> (i64, i64) {
    let c = (p / PAVEMENT_CELL).floor();
    (c.x as i64, c.y as i64)
}

/// All triangles of roads and junctions by place, shoulders included.
fn pavement(r: &Region) -> Pavement {
    let cell = pavement_cell;
    let mut cells = Pavement::new();
    for (id, chunk) in r.all() {
        let mut add = |t: [Vec3; 3]| {
            let t = t.map(|p| {
                let p = geo::WorldPos::from_local(p, id.origin());
                DVec3::new(p.east, p.north, p.up)
            });
            let low = cell(t[0].min(t[1]).min(t[2]).truncate());
            let high = cell(t[0].max(t[1]).max(t[2]).truncate());
            for x in low.0..=high.0 {
                for y in low.1..=high.1 {
                    cells.entry((x, y)).or_default().push(t);
                }
            }
        };
        chunk
            .roads
            .iter()
            .for_each(|s| road_mesh(s).triangles().for_each(&mut add));
        chunk
            .junctions
            .iter()
            .for_each(|p| junction_mesh(p).triangles().for_each(&mut add));
    }
    cells
}

/// Height of a triangle above or below a place, if it covers it.
fn height_on(t: &[DVec3; 3], p: DVec2, margin: f64) -> Option<f64> {
    let q = t.map(|c| c.truncate() - p);
    let whole = (q[1] - q[0]).perp_dot(q[2] - q[0]);
    if whole.abs() < 1e-9 {
        return None;
    }
    let w = [(1, 2), (2, 0), (0, 1)].map(|(i, j)| q[i].perp_dot(q[j]) / whole);
    let up = w[0] * t[0].z + w[1] * t[1].z + w[2] * t[2].z;
    w.iter().all(|&w| w > -margin).then_some(up)
}

/// Whoever follows a lane meets no step in the pavement. In the corners of a
/// junction the wheels may cut over a shoulder.
pub fn check_lane_bumps(r: &Region) {
    const STEP: f64 = 0.25;
    /// In the middle of a lane and under the wheels.
    const HIGHEST: [f64; 2] = [0.30, 0.45];
    let cells = pavement(r);
    let in_chunk = |id: &ChunkId, chunk: &Chunk| {
        let mut bumps = Vec::new();
        for lane in &chunk.lanes {
            let points = lane.points.iter().map(|p| p.to_world(id.origin()));
            let line: Vec<DVec3> = points.map(|p| DVec3::new(p.east, p.north, p.up)).collect();
            for side in [0.0, -0.8, 0.8] {
                let highest = HIGHEST[usize::from(side != 0.0)];
                let mut before: Option<f64> = None;
                for w in line.windows(2) {
                    let along = w[1] - w[0];
                    let right = -along.truncate().normalize_or_zero().perp();
                    let steps = (along.length() / STEP).ceil().max(1.0) as usize;
                    for i in 0..steps {
                        let p = w[0] + along * (i as f64 / steps as f64);
                        let at = p.truncate() + right * side;
                        let under = cells.get(&pavement_cell(at)).into_iter().flatten();
                        let heights = under.filter_map(|t| height_on(t, at, 1e-6));
                        let top = heights
                            .filter(|up| (up - p.z).abs() < 0.8)
                            .max_by(f64::total_cmp);
                        if let (Some(a), Some(b)) = (before, top)
                            && (a - b).abs() > highest
                        {
                            bumps.push(((a - b).abs(), at));
                        }
                        before = top;
                    }
                }
            }
        }
        bumps
    };
    let chunks: Vec<_> = r.chunks.iter().collect();
    let bumps: Vec<(f64, DVec2)> = std::thread::scope(|s| {
        let parts = chunks.chunks(chunks.len().div_ceil(4).max(1));
        let parts: Vec<_> = parts
            .map(|p| {
                s.spawn(move || {
                    p.iter()
                        .flat_map(|(id, c)| in_chunk(id, c))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    });
    println!("{} steps in the pavement under lanes", bumps.len());
    let bumps = places(r, bumps);
    assert!(bumps.is_empty(), "{} places: {bumps:#?}", bumps.len());
}

/// Under every lane, as wide as a car, is something to drive on at the height
/// of the lane: a road, or in the corners of a junction the ground.
pub fn check_lane_ground(r: &Region) {
    const SEAM: f64 = 0.15;
    let cell = pavement_cell;
    let cells = pavement(r);
    let over = |p: DVec3, t: &[DVec3; 3]| {
        height_on(t, p.truncate(), 0.02).is_some_and(|up| (up - p.z).abs() < 0.15)
    };
    let (mut points, mut beside, mut bare) = (0, 0, Vec::new());
    for (id, chunk) in &r.chunks {
        for lane in &chunk.lanes {
            let line: Vec<DVec3> = lane
                .points
                .iter()
                .map(|p| p.to_world(id.origin()))
                .map(|p| DVec3::new(p.east, p.north, p.up))
                .collect();
            for w in line.windows(2) {
                let right = -(w[1] - w[0]).truncate().normalize_or_zero().perp();
                for side in [-0.8, 0.0, 0.8] {
                    let p = w[0] + (right * side).extend(0.0);
                    points += 1;
                    let under = cells.get(&cell(p.truncate()));
                    let paved = |p| under.is_some_and(|c| c.iter().any(|t| over(p, t)));
                    // A wheel rolls over a seam between two decks.
                    let beside_it = [-SEAM, SEAM].map(|x| p + (right * x).extend(0.0));
                    if paved(p) || beside_it.into_iter().any(paved) {
                        continue;
                    }
                    beside += 1;
                    let ground = r.ground(p.truncate()).unwrap_or(p.z);
                    // Into the corner of a junction one may cut over the slope.
                    if p.z - ground > 1.5 {
                        bare.push((p.z - ground, p.truncate()));
                    }
                }
            }
        }
    }
    println!(
        "{points} points of lanes, {beside} beside the road, {} above a gap",
        bare.len()
    );
    let bare = places(r, bare);
    assert!(bare.is_empty(), "{bare:#?}");
}

/// The ground does not come up through the pavement. Far above it, it is the
/// hill over a tunnel.
pub fn check_lane_buried(r: &Region) {
    let mut buried = Vec::new();
    for (id, chunk) in &r.chunks {
        for p in chunk.lanes.iter().flat_map(|l| &l.points) {
            let p = p.to_world(id.origin());
            let p = DVec3::new(p.east, p.north, p.up);
            let above = r.ground(p.truncate()).unwrap_or(p.z) - p.z;
            if (0.25..4.0).contains(&above) {
                buried.push((above, p.truncate()));
            }
        }
    }
    let buried = places(r, buried);
    assert!(buried.is_empty(), "{buried:#?}");
}

/// No railing, guard rail, or side of another road stands across a lane or
/// where a car in its middle would touch it.
pub fn check_lane_walls(r: &Region) {
    /// Half a car, without its mirrors.
    const HALF_CAR: f64 = 0.9;
    const CELL: f64 = 8.0;
    let cell = |p: DVec3| ((p.x / CELL).floor() as i64, (p.y / CELL).floor() as i64);
    type Wall = (&'static str, [DVec3; 3]);
    let mut cells: HashMap<(i64, i64), Vec<Wall>> = HashMap::new();
    let mut walls = 0;
    for (id, chunk) in r.all() {
        let sides = chunk
            .roads
            .iter()
            .map(|r| ("railing", bridge_sides_mesh(r)));
        let rails = sides.chain([("guard rail", rail_walls(&chunk.rails))]);
        let roads = chunk.roads.iter().map(|r| ("step", road_mesh(r)));
        let patches = chunk.junctions.iter();
        let roads = roads.chain(patches.map(|j| ("junction step", junction_mesh(j))));
        let meshes = rails.map(|m| (m, false)).chain(roads.map(|m| (m, true)));
        for ((kind, mesh), only_upright) in meshes {
            for t in mesh.triangles() {
                let n = (t[1] - t[0]).cross(t[2] - t[0]);
                if only_upright && n.y.abs() > 0.2 * n.length() {
                    continue;
                }
                let t = t.map(|p| {
                    let p = geo::WorldPos::from_local(p, id.origin());
                    DVec3::new(p.east, p.north, p.up)
                });
                let low = cell(t[0].min(t[1]).min(t[2]));
                let high = cell(t[0].max(t[1]).max(t[2]));
                for x in low.0..=high.0 {
                    for y in low.1..=high.1 {
                        cells.entry((x, y)).or_default().push((kind, t));
                    }
                }
                walls += 1;
            }
        }
    }
    let crosses = |a: DVec3, b: DVec3, t: &[DVec3; 3]| {
        let n = (t[1] - t[0]).cross(t[2] - t[0]);
        let (u, v) = ((a - t[0]).dot(n), (b - t[0]).dot(n));
        if u * v >= 0.0 {
            return false;
        }
        let p = a.lerp(b, u / (u - v));
        [(0, 1), (1, 2), (2, 0)]
            .iter()
            .all(|&(i, j)| (t[j] - t[i]).cross(p - t[i]).dot(n) >= 0.0)
    };
    let mut hit = Vec::new();
    for (id, chunk) in &r.chunks {
        for lane in &chunk.lanes {
            let points = lane.points.iter().map(|p| p.to_world(id.origin()));
            // At the height of a bumper.
            let line: Vec<DVec3> = points
                .map(|p| DVec3::new(p.east, p.north, p.up + 0.5))
                .collect();
            for w in line.windows(2) {
                let ahead = (w[1] - w[0]).truncate().normalize_or_zero();
                let right = DVec3::new(ahead.y, -ahead.x, 0.0) * HALF_CAR;
                let touches = |a: DVec3, b: DVec3| {
                    let near = [a, b].map(cell);
                    let mut near = near.iter().filter_map(|c| cells.get(c)).flatten();
                    near.find(|(_, t)| crosses(a, b, t)).map(|(kind, _)| *kind)
                };
                let [left, right] = [-right, right];
                let middle = touches(w[0], w[1]).map(|kind| (1.0, kind));
                let side = || {
                    touches(w[0] + left, w[1] + left)
                        .or_else(|| touches(w[0] + right, w[1] + right))
                        .or_else(|| touches(w[0] + left, w[0] + right))
                        .map(|kind| (HALF_CAR, kind))
                };
                if let Some((size, kind)) = middle.or_else(side) {
                    let p = w[0];
                    println!(
                        "{kind} across a lane at {:.1},{:.1}, {:.1} m up",
                        p.x, p.y, p.z
                    );
                    hit.push((size, p.truncate()));
                }
            }
        }
    }
    println!("{walls} pieces of wall, {} across a lane", hit.len());
    let hit = places(r, hit);
    assert!(hit.is_empty(), "{hit:#?}");
}

/// `highest_step` is how far the edge of a pavement may be above the ground.
/// How many points were checked.
pub fn check_clearance(r: &Region, highest_step: f64) -> usize {
    let mut points = 0;
    let mut smallest = f64::INFINITY;
    let mut largest: f64 = 0.0;
    let mut floating: Vec<(f64, DVec2)> = Vec::new();
    let mut buried: Vec<(f64, DVec2)> = Vec::new();
    for (id, chunk) in &r.chunks {
        let mut check = |t: [Vec3; 3], bridge: bool| {
            // A grid of points on the triangle, corners included.
            for i in 0..=6 {
                for j in 0..=6 - i {
                    let (u, v) = (i as f32 / 6.0, j as f32 / 6.0);
                    let p = t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v;
                    let world = id.origin() + DVec2::new(f64::from(p.x), -f64::from(p.z));
                    let Some(ground) = r.ground(world) else {
                        continue;
                    };
                    let gap = f64::from(p.y) - ground;
                    points += 1;
                    smallest = smallest.min(gap);
                    if !bridge {
                        largest = largest.max(gap);
                        if gap >= highest_step {
                            floating.push((gap, world));
                        }
                    }
                    if gap <= 0.0 {
                        buried.push((-gap, world));
                    }
                }
            }
        };
        for strip in &chunk.roads {
            for (i, t) in road_pavement(strip) {
                let bridge = strip.stations[i..=i + 1]
                    .iter()
                    .any(|s| s.has(station_flags::BRIDGE));
                check(t, bridge);
            }
        }
        let stations = chunk.roads.iter().flat_map(|s| &s.stations);
        let decks: Vec<Vec3> = stations
            .filter(|s| s.has(station_flags::BRIDGE))
            .map(|s| s.center.to_world(id.origin()).to_local(id.origin()))
            .collect();
        for patch in &chunk.junctions {
            let mesh = junction_mesh(patch);
            for (n, t) in mesh.triangles().enumerate() {
                let first = patch.indices[n * 3] as usize;
                if patch.vertices[first].1 == PatchPart::Pavement {
                    // Rounding may turn a sliver.
                    let up = (t[1] - t[0]).cross(t[2] - t[0]).y;
                    assert!(up > -0.01, "pavement faces down");
                    // Where a ramp joins on a bridge the wedge is part of the deck.
                    let middle = (t[0] + t[1] + t[2]) / 3.0;
                    let deck = decks.iter().any(|d| d.distance(middle) < 20.0);
                    check(t, deck);
                }
            }
        }
    }
    println!("{points} points, clearance {smallest:.3} to {largest:.3} m");
    let buried = places(r, buried);
    assert!(buried.is_empty(), "ground above the road: {buried:#?}");
    let floating = places(r, floating);
    assert!(floating.is_empty(), "road floats: {floating:#?}");
    points
}

/// The worst of each group of points, with where to find it.
fn places(r: &Region, mut points: Vec<(f64, DVec2)>) -> Vec<String> {
    points.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut places: Vec<(f64, DVec2)> = Vec::new();
    for b in &points {
        if places.iter().all(|p| p.1.distance(b.1) > 100.0) {
            places.push(*b);
        }
    }
    let line = |(size, p): &(f64, DVec2)| format!("{size:.3} m at {}", r.describe(*p));
    places.iter().map(line).collect()
}

/// Half the width, then the reach to the back and front, in metres.
/// Half the width of a model, and how far it reaches back and forward, up to
/// the height of a truck. Measured on the models themselves.
fn outline(o: &ObjectPlacement) -> Option<[f64; 3]> {
    use ObjectKind::*;
    Some(match o.kind {
        HouseGable | HouseHip => [5.1, 4.5, 4.9],
        HouseModern => [5.1, 4.4, 6.6],
        HouseStilts => [4.2, 3.8, 5.4],
        HouseLampung => [4.9, 4.4, 5.1],
        HouseSunda => [4.3, 3.8, 3.9],
        HouseMinang => [6.8, 3.6, 5.9],
        Shophouse => [4.8, 5.2, 4.8],
        Workshop => [3.8, 3.0, 3.9],
        Warung => [2.5, 1.8, 2.7],
        Kiosk => [1.5, 0.9, 2.4],
        GuardPost => [1.4, 1.2, 1.2],
        Hall => [8.1, 6.1, 6.9],
        FenceWall | FenceWood => [6.2, 0.2, 0.3],
        Bench => [1.7, 0.4, 0.4],
        Banner => [0.9, 0.3, 0.3],
        // Their size is that of the whole building.
        TowerGlass | TowerOffice | TowerFlats | TowerHotel => [0.5; 3],
        // Those on a bridge stand on its railing.
        LampPost => [0.05; 3],
        // The pole; the arm hangs over the road on purpose.
        StreetLamp => [0.2, 0.2, 0.2],
        Paving => {
            let [wide, _, long] = o.size_cm.map(|v| f64::from(v) / 200.0);
            [wide, long, long]
        }
        _ => return None,
    })
}

/// How many things were checked.
pub fn check_village(r: &Region) -> usize {
    /// A road further up or down is another one, above or below.
    const LEVEL: f64 = 4.0;
    /// Start, way along, pavement on the left and on the right, and height.
    type Piece = (DVec2, DVec2, [f64; 2], f64);
    let mut roads: BTreeMap<ChunkId, Vec<Piece>> = BTreeMap::new();
    for (id, chunk) in r.all() {
        for strip in &chunk.roads {
            for pair in strip.stations.windows(2) {
                let [a, b] = [0, 1].map(|i| pair[i].center.to_world(id.origin()).plane());
                let [s, e] = [0, 1].map(|i| pair[i].paved_width_m());
                let widths = [0, 1].map(|side| s[side].max(e[side]));
                let up = pair[0].center.to_world(id.origin()).up;
                roads.entry(*id).or_default().push((a, b - a, widths, up));
            }
        }
    }
    let width = |start: DVec2, along: DVec2, widths: [f64; 2], p: DVec2| {
        widths[usize::from((p - start).perp_dot(along) > 0.0)]
    };
    let (mut things, mut closest, mut on_road) = (0, f64::INFINITY, Vec::new());
    for (id, chunk) in &r.chunks {
        for o in &chunk.objects {
            let Some([half, back, front]) = outline(o) else {
                continue;
            };
            let [wide, _, deep] = match o.kind {
                ObjectKind::Paving => [1.0; 3],
                _ => o.size_cm.map(|v| f64::from(v) / 100.0),
            };
            let (half, back, front) = (half * wide, back * deep, front * deep);
            things += 1;
            let foot = o.position.to_world(id.origin());
            let at = foot.plane();
            let turn = f64::from(o.yaw) / 65536.0 * std::f64::consts::TAU;
            let ahead = DVec2::new(turn.sin(), turn.cos());
            let right = DVec2::new(ahead.y, -ahead.x);
            let around = (-1..=1).flat_map(|x| (-1..=1).map(move |y| id.offset(x, y)));
            let tower = o.kind.is_tower();
            // A tower is in the way of roads above it as well.
            let top = if tower { f64::INFINITY } else { LEVEL };
            let reach = 60.0 + if tower { half.hypot(back) } else { 0.0 };
            let near: Vec<_> = around
                .filter_map(|id| roads.get(&id))
                .flatten()
                .filter(|r| r.0.distance(at) < reach)
                .filter(|r| (-LEVEL..top).contains(&(r.3 - foot.up)))
                .collect();
            let mut gap = f64::INFINITY;
            for i in 0..=8 {
                for j in 0..=8 {
                    let (x, y) = (f64::from(i) / 4.0 - 1.0, f64::from(j) / 8.0);
                    let p = at + right * half * x + ahead * (y * (back + front) - back);
                    for (start, along, widths, _) in &near {
                        let t = (p - start).dot(*along) / along.length_squared().max(1e-9);
                        let nearest = start + along * t.clamp(0.0, 1.0);
                        let wide = width(*start, *along, *widths, p);
                        gap = gap.min(nearest.distance(p) - wide);
                    }
                }
            }
            closest = closest.min(gap);
            // Room for people on foot.
            let least = if tower { 2.8 } else { 0.0 };
            if gap < least {
                on_road.push((least - gap, at));
            }
        }
    }
    let (mut rails, mut nearest_rail) = (0.0, f64::INFINITY);
    for (id, chunk) in &r.chunks {
        for rail in &chunk.rails {
            let [a, b] = [rail.from, rail.to].map(|p| p.to_world(id.origin()).plane());
            let up = rail.from.to_world(id.origin()).up;
            rails += a.distance(b);
            let around = (-1..=1).flat_map(|x| (-1..=1).map(move |y| id.offset(x, y)));
            let near = around.filter_map(|id| roads.get(&id)).flatten();
            for (start, along, widths, _) in near.filter(|r| (r.3 - up).abs() < LEVEL) {
                for p in [a, (a + b) / 2.0] {
                    let t = (p - start).dot(*along) / along.length_squared().max(1e-9);
                    let wide = width(*start, *along, *widths, p);
                    let gap = (start + along * t.clamp(0.0, 1.0)).distance(p) - wide;
                    nearest_rail = nearest_rail.min(gap);
                    // The railing of a bridge stands on the outer edge of its
                    // shoulder, and none is narrower than 0.15 m.
                    if gap < 0.14 {
                        on_road.push((0.14 - gap, p));
                    }
                }
            }
        }
    }
    println!("{rails:.0} m of rail, closest {nearest_rail:.2} m from the pavement");
    println!("{things} things, closest {closest:.2} m from the pavement");
    let on_road = places(r, on_road);
    assert!(on_road.is_empty(), "on a road: {on_road:#?}");
    things
}

/// Between the islands of toll gates there is a lane for every booth and room
/// for a car, and signs stand beside the road, on the left of those who read them.
pub fn check_roadside(r: &Region) {
    let direction = |yaw: u16| {
        let turn = f64::from(yaw) / 65536.0 * std::f64::consts::TAU;
        DVec2::new(turn.sin(), turn.cos())
    };
    let around = block;
    let mut lanes: BTreeMap<ChunkId, Vec<[DVec2; 2]>> = BTreeMap::new();
    for (id, chunk) in r.all() {
        for lane in &chunk.lanes {
            let points = lane.points.iter();
            let points: Vec<DVec2> = points.map(|p| p.to_world(id.origin()).plane()).collect();
            let steps = points.windows(2).map(|w| [w[0], w[1]]);
            lanes.entry(*id).or_default().extend(steps);
        }
    }
    let near = |id: ChunkId, p: DVec2, reach: f64| {
        let steps = around(id).filter_map(|id| lanes.get(&id)).flatten();
        steps.filter(move |s| s[0].distance(p) < reach)
    };

    let (mut booths, mut narrowest) = (0, f64::INFINITY);
    let mut wrong = Vec::new();
    for (id, chunk) in &r.chunks {
        for gate in &chunk.tolls {
            let islands: Vec<(DVec2, DVec2)> = gate
                .islands
                .iter()
                .map(|i| (i.position.to_world(id.origin()).plane(), direction(i.yaw)))
                .collect();
            for ((at, ahead), island) in islands.iter().zip(&gate.islands) {
                // Lanes beside the kerb, which is 2 m wide and 21.5 m long.
                let mut gap = f64::INFINITY;
                for [a, b] in near(*id, *at, 40.0) {
                    let middle = (*a + *b) / 2.0 - *at;
                    if middle.dot(*ahead).abs() < 11.0 {
                        gap = gap.min(middle.perp_dot(*ahead).abs() - 1.0);
                    }
                }
                narrowest = narrowest.min(gap);
                if gap < 1.0 {
                    wrong.push(format!("{gap:.2} m at {}", r.describe(*at)));
                }
                if island.booth {
                    booths += 1;
                    let left = DVec2::new(-ahead.y, ahead.x) * f64::from(gate.pitch_cm) / 200.0;
                    let own = near(*id, *at, 40.0).any(|[a, b]| {
                        let d = *b - *a;
                        let t = (*at + left - *a).dot(d) / d.length_squared().max(1e-9);
                        (0.0..=1.0).contains(&t)
                            && (*a + d * t).distance(*at + left) < 0.35
                            && d.normalize_or_zero().dot(*ahead) > 0.95
                    });
                    if !own {
                        wrong.push(format!("no lane 0 m at {}", r.describe(*at)));
                    }
                }
            }
        }
    }
    println!("{booths} booths, lanes pass the islands with {narrowest:.2} m on each side");
    assert!(wrong.is_empty(), "islands in a lane: {wrong:#?}");

    // Both ends of a piece of road, half its width there, and its height.
    type Piece = ([DVec2; 2], [f64; 2], f64);
    let mut roads: BTreeMap<ChunkId, Vec<Piece>> = BTreeMap::new();
    for (id, chunk) in r.all() {
        for pair in chunk.roads.iter().flat_map(|s| s.stations.windows(2)) {
            let ends = [0, 1].map(|i| pair[i].center.to_world(id.origin()).plane());
            let wide = [0, 1].map(|i| f64::from(pair[i].half_width) / 1024.0);
            let up = pair[0].center.to_world(id.origin()).up;
            roads.entry(*id).or_default().push((ends, wide, up));
        }
    }
    let mut wrong = Vec::new();
    let (mut signs, mut closest) = (0, f64::INFINITY);
    for (id, chunk) in &r.chunks {
        for sign in &chunk.signs {
            signs += 1;
            let foot = sign.position.to_world(id.origin());
            let at = foot.plane();
            let ahead = direction(sign.yaw);
            let beside = around(*id).filter_map(|id| roads.get(&id)).flatten();
            for ([a, b], wide, _) in beside.filter(|r| (r.2 - foot.up).abs() < 4.0) {
                let d = *b - *a;
                let t = ((at - *a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
                let wide = wide[0] + (wide[1] - wide[0]) * t;
                let gap = (*a + d * t).distance(at) - wide;
                if gap < 0.3 {
                    wrong.push(format!(
                        "{:?} {gap:.2} m from a lane at {}",
                        sign.kind,
                        r.describe(at)
                    ));
                }
                closest = closest.min(gap);
            }
            // In the wedge of an exit the road is on the right as well.
            let own = near(*id, at, 30.0).any(|[a, b]| {
                let d = (*b - *a).normalize_or_zero();
                let side = (at - *a).perp_dot(d);
                d.dot(ahead) > 0.95 && (-25.0..0.0).contains(&side)
            });
            assert!(own, "{:?} at {}", sign.kind, r.describe(at));
        }
    }
    println!("{signs} signs, the closest {closest:.2} m from a lane");
    assert!(wrong.is_empty(), "signs in a lane: {wrong:#?}");
}
