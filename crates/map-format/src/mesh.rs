//! Turns chunk data into triangles. Used by both the game and the GLB export,
//! so what you check in Blender is what the game draws.
//!
//! Positions are chunk-local engine axes. Triangles are counter-clockwise when
//! seen from the front (glTF convention; Godot needs them flipped).

use crate::*;
use glam::{DVec2, Vec3};

/// Outer shoulder edge sits this far below the pavement edge, which buries it
/// just under the adapted terrain so there is no step to drive over.
pub const SHOULDER_DROP: f64 = 0.22;
/// Mostly in the ground. Between two roads close to each other at different
/// heights it is the wall that holds the upper one.
const SKIRT_DEPTH: f64 = 3.5;
const BRIDGE_DECK_DEPTH: f64 = 1.1;
const RAILING_HEIGHT: f64 = 1.0;
const RAILING_THICKNESS: f64 = 0.25;
const FAR_SKIRT_DEPTH: f32 = 60.0;

/// Plain colour for viewers without our shaders, and texture weights for the
/// game. Weights are listed at [`MeshData::blend`].
#[derive(Clone, Copy)]
struct Paint {
    color: [f32; 3],
    blend: [f32; 6],
}

const VERGE: Paint = Paint {
    color: [0.47, 0.42, 0.31],
    blend: [0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
};
const ROAD_VERGE: Paint = Paint {
    color: VERGE.color,
    blend: [0.0; 6],
};
const CONCRETE: Paint = Paint {
    color: [0.60, 0.59, 0.56],
    blend: [0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Plain sRGB colour.
    pub colors: Vec<[f32; 3]>,
    /// Texture weights. Terrain: farmland, forest, sand, rock; what is missing
    /// to 1 is grass. Road: asphalt, concrete, gravel, code of the painted lanes; all zero
    /// is the verge.
    pub blend: Vec<[f32; 4]>,
    /// Terrain: metres east and north in the chunk. Road: metres right of the
    /// centre line and metres along the road.
    pub uvs: Vec<[f32; 2]>,
    /// Terrain: weight of bare earth, and of paving. Road: half pavement width, and
    /// 1.0 inside a junction, where no lines are drawn.
    pub uv2s: Vec<[f32; 2]>,
    /// Road only: metres past the nearest stop line in driving direction, 1.0
    /// where the centre line is solid for drivers with and against the stations
    /// (on one-way roads: where the left and the right edge have no line),
    /// and which of them stop there (1.0 with, -1.0 against, 0.0 nobody).
    pub rules: Vec<[f32; 4]>,
    /// Road only: metres to the end of the pavement, where earth begins;
    /// negative beyond it.
    pub margins: Vec<f32>,
    pub indices: Vec<u32>,
}

impl MeshData {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    fn push(&mut self, p: Vec3, n: Vec3, paint: Paint, uv: [f32; 2], uv2: [f32; 2]) -> u32 {
        self.positions.push(p);
        self.normals.push(n);
        let [a, b, c, d, ..] = paint.blend;
        self.colors.push(paint.color);
        self.blend.push([a, b, c, d]);
        self.uvs.push(uv);
        self.uv2s.push(uv2);
        self.rules.push([0.0; 4]);
        self.margins.push(0.0);
        self.positions.len() as u32 - 1
    }

    /// Two triangles for corners given counter-clockwise.
    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.extend([a, b, c, a, c, d]);
    }

    /// Quad with its own flat normal.
    fn flat_quad(&mut self, corners: [Vec3; 4], paint: Paint) {
        let [a, b, c, d] = corners;
        let n = (c - a).cross(d - b).normalize_or(Vec3::Y);
        let i = corners.map(|p| self.push(p, n, paint, [0.0; 2], [0.0; 2]));
        self.quad(i[0], i[1], i[2], i[3]);
    }

    pub fn append(&mut self, other: &MeshData) {
        let base = self.positions.len() as u32;
        self.positions.extend(&other.positions);
        self.normals.extend(&other.normals);
        self.colors.extend(&other.colors);
        self.blend.extend(&other.blend);
        self.uvs.extend(&other.uvs);
        self.uv2s.extend(&other.uv2s);
        self.rules.extend(&other.rules);
        self.margins.extend(&other.margins);
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    pub fn triangles(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        self.indices
            .chunks_exact(3)
            .map(|t| [t[0], t[1], t[2]].map(|i| self.positions[i as usize]))
    }

    /// Splits the triangles into `n` x `n` squares of a chunk by centroid, as
    /// triangle soup. Small collision shapes are cheap to add one at a time.
    pub fn collision_tiles(&self, n: usize) -> Vec<Vec<Vec3>> {
        let mut tiles = vec![Vec::new(); n * n];
        let size = geo::CHUNK_SIZE as f32 / n as f32;
        for t in self.triangles() {
            let c = (t[0] + t[1] + t[2]) / 3.0;
            let cell = |v: f32| ((v / size).max(0.0) as usize).min(n - 1);
            tiles[cell(-c.z) * n + cell(c.x)].extend(t);
        }
        tiles.retain(|t| !t.is_empty());
        tiles
    }
}

fn land_paint(class: u8) -> Paint {
    let paint = |color, weight: usize| {
        let mut blend = [0.0; 6];
        if let Some(w) = blend.get_mut(weight) {
            *w = 1.0;
        }
        Paint { color, blend }
    };
    match class {
        land::SEA_FLOOR => paint([0.55, 0.50, 0.36], 2),
        land::SAND => paint([0.76, 0.69, 0.50], 2),
        land::GRASS => paint([0.40, 0.47, 0.25], usize::MAX),
        land::FOREST => paint([0.25, 0.36, 0.19], 1),
        land::FARMLAND => paint([0.50, 0.55, 0.30], 0),
        land::ROCK => paint([0.40, 0.37, 0.32], 3),
        land::PAVED => paint([0.52, 0.51, 0.48], 5),
        _ => VERGE,
    }
}

fn mix(a: Paint, b: Paint, t: f32) -> Paint {
    Paint {
        color: std::array::from_fn(|i| a.color[i] + (b.color[i] - a.color[i]) * t),
        blend: std::array::from_fn(|i| a.blend[i] + (b.blend[i] - a.blend[i]) * t),
    }
}

/// Ground of one chunk.
pub fn terrain_mesh(tile: &TerrainTile) -> MeshData {
    let mut m = MeshData::default();
    let vertex = |m: &mut MeshData, e: f64, n: f64, up: f32, normal: Vec3, paint: Paint| {
        m.push(
            Vec3::new(e as f32, up, -(n as f32)),
            normal,
            paint,
            [e as f32, n as f32],
            [paint.blend[4], paint.blend[5]],
        )
    };
    let unit = UNIT as f32;
    let color_at = |x: usize, y: usize| land_paint(tile.classes[y * BASE_VERTS + x]);
    let normal_at = |x: usize, y: usize| unpack_normal(tile.normals[y * BASE_VERTS + x]);

    for y in 0..BASE_VERTS {
        for x in 0..BASE_VERTS {
            vertex(
                &mut m,
                x as f64 * BASE_SPACING,
                y as f64 * BASE_SPACING,
                tile.base(x, y) as f32 * unit,
                normal_at(x, y),
                color_at(x, y),
            );
        }
    }

    let quarter = unit / FINE_PER_CELL as f32;
    for y in 0..BASE_CELLS {
        for x in 0..BASE_CELLS {
            let corner = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
            let index = corner.map(|(x, y)| (y * BASE_VERTS + x) as u32);
            // Blend across the cell, so colours stay continuous at its edges.
            let color = |fx: f32, fy: f32| {
                let c = corner.map(|(x, y)| color_at(x, y));
                mix(mix(c[0], c[1], fx), mix(c[3], c[2], fx), fy)
            };

            if let Some(patch) = tile.patch(x, y) {
                let h = tile.patch_heights_drawn(patch);
                let first = m.positions.len() as u32;
                for fy in 0..FINE_VERTS {
                    for fx in 0..FINE_VERTS {
                        let i = fy * FINE_VERTS + fx;
                        vertex(
                            &mut m,
                            x as f64 * BASE_SPACING + fx as f64 * FINE_SPACING,
                            y as f64 * BASE_SPACING + fy as f64 * FINE_SPACING,
                            h[i] as f32 * quarter,
                            unpack_normal(patch.normals[i]),
                            color(
                                fx as f32 / FINE_PER_CELL as f32,
                                fy as f32 / FINE_PER_CELL as f32,
                            ),
                        );
                    }
                }
                let stride = FINE_VERTS as u32;
                for fy in 0..FINE_PER_CELL as u32 {
                    for fx in 0..FINE_PER_CELL as u32 {
                        let sw = first + fy * stride + fx;
                        m.quad(sw, sw + 1, sw + stride + 1, sw + stride);
                    }
                }
            } else if tile.is_transition(x, y) {
                let mut ring = Vec::with_capacity(16);
                for side in 0..4 {
                    let (a, b) = (corner[side], corner[(side + 1) % 4]);
                    ring.push(index[side]);
                    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][side];
                    if !tile.refined.get(x as i32 + dx, y as i32 + dy) {
                        continue;
                    }
                    for i in 1..FINE_PER_CELL {
                        let t = i as f64 / FINE_PER_CELL as f64;
                        let along = |p: usize, q: usize| {
                            (p as f64 + (q as f64 - p as f64) * t) * BASE_SPACING
                        };
                        // Same integer arithmetic as `patch_heights_drawn`.
                        let up = tile.base(a.0, a.1) * (FINE_PER_CELL - i) as i32
                            + tile.base(b.0, b.1) * i as i32;
                        let normal = normal_at(a.0, a.1)
                            .lerp(normal_at(b.0, b.1), t as f32)
                            .normalize();
                        let c = mix(color_at(a.0, a.1), color_at(b.0, b.1), t as f32);
                        ring.push(vertex(
                            &mut m,
                            along(a.0, b.0),
                            along(a.1, b.1),
                            up as f32 * quarter,
                            normal,
                            c,
                        ));
                    }
                }
                let sum: i32 = corner.iter().map(|&(x, y)| tile.base(x, y)).sum();
                let normal = corner
                    .iter()
                    .map(|&(x, y)| normal_at(x, y))
                    .sum::<Vec3>()
                    .normalize();
                let center = vertex(
                    &mut m,
                    (x as f64 + 0.5) * BASE_SPACING,
                    (y as f64 + 0.5) * BASE_SPACING,
                    sum as f32 * quarter,
                    normal,
                    color(0.5, 0.5),
                );
                for i in 0..ring.len() {
                    m.indices
                        .extend([center, ring[i], ring[(i + 1) % ring.len()]]);
                }
            } else {
                m.quad(index[0], index[1], index[2], index[3]);
            }
        }
    }
    m
}

/// Narrower two-way roads have no painted lines.
const MIN_PAINTED_WIDTH: f32 = 5.0;

/// What the road shader needs to draw lines: lanes / 32, plus a half on one-way
/// roads. 0 means no lines at all.
fn painted_lanes(strip: &RoadStrip) -> f32 {
    let hard = matches!(strip.surface, RoadSurface::Asphalt | RoadSurface::Concrete);
    let Some(middle) = strip.stations.get(strip.stations.len() / 2) else {
        return 0.0;
    };
    let width = 2.0 * f32::from(middle.half_width) * UNIT as f32;
    let oneway = middle.has(station_flags::ONEWAY);
    if !hard || width < MIN_PAINTED_WIDTH || (strip.lanes < 2 && !oneway) {
        return 0.0;
    }
    f32::from(strip.lanes.min(15)) / 32.0 + if oneway { 0.5 } else { 0.0 }
}

fn surface_paint(surface: RoadSurface, lines: f32) -> Paint {
    match surface {
        RoadSurface::Asphalt => Paint {
            color: [0.33, 0.33, 0.33],
            blend: [1.0, 0.0, 0.0, lines, 0.0, 0.0],
        },
        RoadSurface::Concrete => Paint {
            color: [0.45, 0.45, 0.43],
            blend: [0.0, 1.0, 0.0, lines, 0.0, 0.0],
        },
        RoadSurface::Gravel => Paint {
            color: [0.42, 0.38, 0.31],
            blend: [0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
        },
        RoadSurface::Dirt => ROAD_VERGE,
    }
}

/// A shoulder tells the shader how deep it has sunk into the ground: alpha 1 at
/// the pavement, a half at the outer edge. Other parts of the verge have 0.
fn shoulder_paint(outer: bool) -> Paint {
    let alpha = if outer { 0.5 } else { 1.0 };
    Paint {
        blend: [0.0, 0.0, 0.0, alpha, 0.0, 0.0],
        ..ROAD_VERGE
    }
}

/// Cross-section points from left to right, as exact unit offsets.
struct Section {
    /// On the left the foot of the skirt, the outer edge of the shoulder, the
    /// end of the pavement and the edge of the lanes, then the centre and the
    /// same on the right.
    points: [QPoint; 9],
    lateral: [f64; 9],
    margins: [f64; 9],
}

/// Strips of a road between two neighbouring points of a [`Section`]: skirt,
/// earth of the shoulder, paved shoulder, lanes, and the same back.
const BANDS: usize = 8;
const PAVED_BANDS: std::ops::Range<usize> = 2..6;
const CENTRE: usize = 4;

fn section(s: &Station) -> Section {
    let right = s.right_vec();
    let half = s.half_width_m();
    let outer = s.shoulder.map(|v| half + f64::from(v) * UNIT);
    let paved = s.paved_width_m();
    let bridge = s.has(station_flags::BRIDGE);
    let drop = if bridge { 0.0 } else { SHOULDER_DROP };
    let skirt = drop
        + if bridge {
            BRIDGE_DECK_DEPTH
        } else {
            SKIRT_DEPTH
        };
    let at = |t: f64, up: i32| {
        // Rounding the offset, not the sum, keeps the result independent of the
        // chunk the station is stored in.
        let offset: DVec2 = right * t;
        QPoint {
            east: s.center.east + to_units(offset.x),
            north: s.center.north + to_units(offset.y),
            up: s.center.up + up,
        }
    };
    let edge = s.edge_rise.map(i32::from);
    // The pavement goes on with the same slope.
    let end = [0, 1].map(|k| match s.paved[k] {
        0 => edge[k],
        p => edge[k] + (f64::from(edge[k]) * f64::from(p) / f64::from(s.half_width)).round() as i32,
    });
    let half_section = |k: usize| {
        [
            (outer[k], end[k] - to_units(skirt), paved[k] - outer[k]),
            (outer[k], end[k] - to_units(drop), paved[k] - outer[k]),
            (paved[k], end[k], 0.0),
            (half, edge[k], paved[k] - half),
        ]
    };
    let [left, right] = [half_section(0), half_section(1)];
    let all: [(f64, i32, f64); 9] = std::array::from_fn(|i| match i {
        0..CENTRE => (-left[i].0, left[i].1, left[i].2),
        CENTRE => (0.0, 0, half),
        _ => right[8 - i],
    });
    Section {
        points: all.map(|(lateral, rise, _)| at(lateral, rise)),
        lateral: all.map(|p| p.0),
        margins: all.map(|p| p.2),
    }
}

/// Weight of gravel that tells the shader of a shoulder that it is paved.
const PAVED_SHOULDER: f32 = 0.25;

/// In a city the shoulders of `road` are paved like the ground beside them.
pub fn pave_shoulders(road: &mut MeshData, ground: &TerrainTile) {
    for (p, blend) in road.positions.iter().zip(&mut road.blend) {
        let [asphalt, concrete, _, depth] = *blend;
        if asphalt > 0.0 || concrete > 0.0 || depth < 0.4 {
            continue;
        }
        let cell = |v: f32| {
            (f64::from(v) / BASE_SPACING)
                .round()
                .clamp(0.0, BASE_CELLS as f64)
        };
        let (x, y) = (cell(p.x) as usize, cell(-p.z) as usize);
        if ground.classes[y * BASE_VERTS + x] == land::PAVED {
            blend[2] = PAVED_SHOULDER;
        }
    }
}

/// Far from any stop line, in metres.
const NO_STOP: f32 = 1000.0;

/// Values of [`MeshData::rules`] for every station. Only the two intervals that
/// touch a stop line know about it, so it does not matter where a strip is cut.
fn road_rules(strip: &RoadStrip) -> Vec<[f32; 4]> {
    let all = &strip.stations;
    let inside = |i: usize| all[i].has(station_flags::JUNCTION);
    let mut out: Vec<[f32; 4]> = all
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let solid = |open: u8| f32::from(s.has(station_flags::NO_PASSING) && !s.has(open));
            let [left, right] = if s.has(station_flags::ONEWAY) {
                [station_flags::OPEN_LEFT, station_flags::OPEN_RIGHT].map(|f| f32::from(s.has(f)))
            } else {
                [station_flags::PASSING_WITH, station_flags::PASSING_AGAINST].map(solid)
            };
            [if inside(i) { NO_STOP } else { -NO_STOP }, left, right, 0.0]
        })
        .collect();
    for i in 0..all.len() {
        if !all[i].has(station_flags::STOP_LINE) {
            continue;
        }
        // Drivers come from the side that is not in the junction. The end of a
        // side road has no junction stations at all.
        let into_junction = |k: usize| inside(i) && inside(k);
        let with = match i.checked_sub(1) {
            Some(before) => !into_junction(before),
            None => all.len() > 1 && into_junction(1),
        };
        let sense = if with { 1.0 } else { -1.0 };
        for k in i.saturating_sub(1)..(i + 2).min(all.len()) {
            out[k][0] = (all[k].along - all[i].along) * sense;
            out[k][3] = sense;
        }
    }
    out
}

/// Pavement, shoulders and side skirts of one strip.
pub fn road_mesh(strip: &RoadStrip) -> MeshData {
    let mut m = MeshData::default();
    let sections: Vec<Section> = strip.stations.iter().map(section).collect();
    let pavement = surface_paint(strip.surface, painted_lanes(strip));
    let rules = road_rules(strip);
    for (i, s) in strip.stations.iter().enumerate() {
        let sec = &sections[i];
        let before = &sections[i.saturating_sub(1)];
        let after = &sections[(i + 1).min(sections.len() - 1)];
        let forward = after.points[CENTRE].to_local() - before.points[CENTRE].to_local();
        let bridge = s.has(station_flags::BRIDGE);
        let edge = if bridge { CONCRETE } else { ROAD_VERGE };
        let plain = if s.has(station_flags::JUNCTION) {
            1.0
        } else {
            0.0
        };
        // Bands do not share vertices, which keeps the edges between materials
        // sharp.
        for a in 0..BANDS {
            let b = a + 1;
            let (pa, pb) = (sec.points[a].to_local(), sec.points[b].to_local());
            let normal = (pb - pa).cross(forward).normalize_or(Vec3::Y);
            let paved = PAVED_BANDS.contains(&a);
            let sinks = !bridge && matches!(a, 1 | 6);
            for (k, p) in [(a, pa), (b, pb)] {
                m.push(
                    p,
                    normal,
                    match (paved, sinks) {
                        (true, _) => pavement,
                        (_, true) => shoulder_paint(matches!(k, 1 | 7)),
                        _ => edge,
                    },
                    [sec.lateral[k] as f32, s.along],
                    [s.half_width_m() as f32, plain],
                );
                *m.rules.last_mut().expect("just pushed") = rules[i];
                *m.margins.last_mut().expect("just pushed") = match k {
                    // To the end of the pavement on the side of this band.
                    CENTRE => s.paved_width_m()[a / CENTRE],
                    _ => sec.margins[k],
                } as f32;
            }
        }
    }
    let stride = (BANDS * 2) as u32;
    for (i, band) in road_quads(strip) {
        let a = i as u32 * stride + band as u32 * 2;
        m.quad(a, a + 1, a + stride + 1, a + stride);
    }
    m
}

/// Interval and band of every quad of a strip. Most roads have no paved
/// shoulder, so its bands are left out where they have no width.
fn road_quads(strip: &RoadStrip) -> impl Iterator<Item = (usize, usize)> + '_ {
    let wide = |i: usize, band: usize| match band {
        2 => strip.stations[i].paved[0] > 0,
        5 => strip.stations[i].paved[1] > 0,
        _ => true,
    };
    (0..strip.stations.len().saturating_sub(1))
        .flat_map(|i| (0..BANDS).map(move |band| (i, band)))
        .filter(move |&(i, band)| wide(i, band) || wide(i + 1, band))
}

/// Only the pavement of a strip, hard shoulders included, with the interval
/// that each triangle belongs to.
pub fn road_pavement(strip: &RoadStrip) -> Vec<(usize, [Vec3; 3])> {
    let mesh = road_mesh(strip);
    let quads = road_quads(strip).flat_map(|q| [q; 2]);
    quads
        .zip(mesh.triangles())
        .filter(|((_, band), _)| PAVED_BANDS.contains(band))
        .map(|((i, _), t)| (i, t))
        .collect()
}

/// Underside and railings of the bridge parts of a strip. Where another road
/// joins, guard rails around it take the place of the railing.
pub fn bridge_sides_mesh(strip: &RoadStrip) -> MeshData {
    let mut m = MeshData::default();
    for pair in strip.stations.windows(2) {
        if !pair.iter().all(|s| s.has(station_flags::BRIDGE)) {
            continue;
        }
        let [a, b] = [section(&pair[0]), section(&pair[1])];
        let p = |s: &Section, i: usize| s.points[i].to_local();
        m.flat_quad([p(&a, 8), p(&a, 0), p(&b, 0), p(&b, 8)], CONCRETE);
        for (outer, sign, open) in [
            (1, 1.0, station_flags::OPEN_LEFT),
            (7, -1.0, station_flags::OPEN_RIGHT),
        ] {
            // Another road joins here.
            let centre = |s: &Station| s.has(station_flags::NO_PASSING);
            let sides = |s: &Station| s.has(station_flags::ONEWAY) || !centre(s);
            if pair.iter().all(|s| sides(s) && s.has(open)) {
                continue;
            }
            let inward = |s: &Station| {
                let r = s.right_vec() * sign * RAILING_THICKNESS;
                Vec3::new(r.x as f32, 0.0, -r.y as f32)
            };
            let up = Vec3::Y * RAILING_HEIGHT as f32;
            let (oa, ob) = (p(&a, outer), p(&b, outer));
            let (ia, ib) = (oa + inward(&pair[0]), ob + inward(&pair[1]));
            let mut faces = [
                [oa, oa + up, ob + up, ob],
                [ib, ib + up, ia + up, ia],
                [oa + up, ia + up, ib + up, ob + up],
            ];
            if sign < 0.0 {
                faces.iter_mut().for_each(|f| f.reverse());
            }
            for f in faces {
                m.flat_quad(f, CONCRETE);
            }
        }
    }
    m
}

/// Feet of a rail piece and the unit vectors toward the road.
fn rail_ends(r: &RailSpan) -> [(Vec3, Vec3); 2] {
    let end = |p: QPoint, yaw: u16| {
        let (sin, cos) = (f32::from(yaw) / 65536.0 * std::f32::consts::TAU).sin_cos();
        (p.to_local(), Vec3::new(sin, 0.0, -cos))
    };
    [end(r.from, r.yaw[0]), end(r.to, r.yaw[1])]
}

/// Steel beams with their posts. Only front faces: draw both sides.
pub fn rail_mesh(rails: &[RailSpan]) -> MeshData {
    /// Toward the road and up, from the lower edge of the beam to the upper.
    const BEAM: [[f32; 2]; 8] = [
        [0.02, 0.44],
        [0.08, 0.48],
        [0.08, 0.54],
        [0.01, 0.58],
        [0.01, 0.62],
        [0.08, 0.66],
        [0.08, 0.72],
        [0.02, 0.76],
    ];
    let mut m = MeshData::default();
    for r in rails {
        let ends = rail_ends(r);
        // From left to right for somebody on the road.
        let along = ends[1].0 - ends[0].0;
        let flipped = along.cross(Vec3::Y).dot(ends[0].1) > 0.0;
        let [a, b] = if flipped { ends } else { [ends[1], ends[0]] };
        let at = |e: (Vec3, Vec3), p: [f32; 2]| e.0 + e.1 * p[0] + Vec3::Y * p[1];
        for p in BEAM.windows(2) {
            m.flat_quad(
                [at(a, p[0]), at(b, p[0]), at(b, p[1]), at(a, p[1])],
                CONCRETE,
            );
        }
        let posts = if r.last { &ends[..] } else { &ends[..1] };
        for &(foot, toward) in posts {
            let side = toward.cross(Vec3::Y) * 0.05;
            let corners = [
                toward * 0.01 + side,
                toward * 0.01 - side,
                toward * -0.12 - side,
                toward * -0.12 + side,
            ]
            .map(|c| foot + c);
            let (low, high) = (Vec3::Y * -0.7, Vec3::Y * 0.74);
            for i in 0..4 {
                let [c, d] = [corners[i], corners[(i + 1) % 4]];
                m.flat_quad([d + low, c + low, c + high, d + high], CONCRETE);
            }
            m.flat_quad([3, 2, 1, 0].map(|i: usize| corners[i] + high), CONCRETE);
        }
    }
    m
}

/// What a car hits of the rails: walls as high as the beam, from both sides.
pub fn rail_walls(rails: &[RailSpan]) -> MeshData {
    let mut m = MeshData::default();
    for r in rails {
        let [(a, ta), (b, tb)] = rail_ends(r);
        let [low, high] = [Vec3::Y * -0.3, Vec3::Y * 0.76];
        let [fa, fb] = [a + ta * 0.08, b + tb * 0.08];
        let [ka, kb] = [a - ta * 0.12, b - tb * 0.12];
        let front = [fa + low, fb + low, fb + high, fa + high];
        let back = [kb + low, ka + low, ka + high, kb + high];
        let top = [fa + high, fb + high, kb + high, ka + high];
        for mut face in [front, back, top] {
            // As above: counter-clockwise from outside.
            if (b - a).cross(Vec3::Y).dot(ta) < 0.0 {
                face.reverse();
            }
            m.flat_quad(face, CONCRETE);
        }
    }
    m
}

/// How far the sides of a strip go down. The ground beside it may be lower.
const STRIP_DEPTH: f32 = 1.0;
/// The kerb leans back by so much.
const KERB_LEAN: f32 = 0.04;
const HEDGE_HEIGHT: f32 = 0.62;
/// Width of the rim around a bed.
const RIM: f32 = 0.14;

/// Raised pavements and hedges. UV is metres right of the middle and along the
/// piece, or up; UV2.x tells the shader what it is: 0 paving stones, 1 the side
/// of a kerb, 2 leaves, 3 the rim of a bed. UV2.y is the length of the piece.
pub fn strips_mesh(objects: &[ObjectPlacement]) -> MeshData {
    let mut m = MeshData::default();
    for o in objects.iter().filter(|o| o.kind.is_strip()) {
        let [wide, rise, long] = o.strip_m().map(|v| v as f32);
        let turn = f32::from(o.yaw) / 65536.0 * std::f32::consts::TAU;
        // The yaw turns clockwise from north, which is -Z.
        let ahead = Vec3::new(turn.sin(), 0.0, -turn.cos());
        let right = Vec3::new(-ahead.z, 0.0, ahead.x);
        let middle = o.position.to_local();
        let point = |x: f32, y: f32, z: f32| {
            middle + right * x + ahead * y + Vec3::Y * (z + rise * y / long)
        };
        let (x, y) = (wide / 2.0, long / 2.0);
        let mut face = |corners: [[f32; 3]; 4], part: f32, along: usize| {
            let paint = if part == 2.0 {
                Paint {
                    color: [0.20, 0.33, 0.14],
                    ..CONCRETE
                }
            } else {
                CONCRETE
            };
            let first = m.positions.len();
            m.flat_quad(corners.map(|[x, y, z]| point(x, y, z)), paint);
            for (i, c) in corners.iter().enumerate() {
                m.uvs[first + i] = if along == 2 {
                    [c[0], c[1]]
                } else {
                    [c[2], c[along]]
                };
                m.uv2s[first + i] = [part, long];
            }
        };
        // A box without its floor, narrower at the top.
        let mut block = |x: f32, low: f32, high: f32, lean: f32, side: f32, top: f32| {
            let t = x - lean;
            face(
                [[-t, -y, high], [t, -y, high], [t, y, high], [-t, y, high]],
                top,
                2,
            );
            face(
                [[x, -y, low], [x, y, low], [t, y, high], [t, -y, high]],
                side,
                1,
            );
            face(
                [[-x, y, low], [-x, -y, low], [-t, -y, high], [-t, y, high]],
                side,
                1,
            );
            face(
                [[-x, -y, low], [x, -y, low], [t, -y, high], [-t, -y, high]],
                side,
                0,
            );
            face(
                [[x, y, low], [-x, y, low], [-t, y, high], [t, y, high]],
                side,
                0,
            );
        };
        if o.kind == ObjectKind::Walk {
            block(x, -STRIP_DEPTH, 0.0, KERB_LEAN, 1.0, 0.0);
        } else {
            block(x, -STRIP_DEPTH, 0.0, KERB_LEAN, 3.0, 3.0);
            block(x - RIM, 0.0, HEDGE_HEIGHT, 0.06, 2.0, 2.0);
        }
    }
    m
}

/// Margin of pavement that is nowhere near the earth.
const INSIDE_PATCH: f32 = 10.0;

/// Flared mouth of a side road.
pub fn junction_mesh(patch: &JunctionPatch) -> MeshData {
    let mut m = MeshData::default();
    for (i, &(p, part)) in patch.vertices.iter().enumerate() {
        let color = match part {
            PatchPart::Pavement => surface_paint(patch.surface, 0.0),
            PatchPart::Shoulder => {
                // The outer vertex is the one the skirt starts from.
                let next = patch.vertices.get(i + 1);
                shoulder_paint(next.is_some_and(|v| v.1 == PatchPart::Skirt))
            }
            _ => ROAD_VERGE,
        };
        let p = p.to_local();
        m.push(p, Vec3::ZERO, color, [p.x, -p.z], [0.0; 2]);
    }
    // Where earth begins: the inner vertices of the shoulders, in pairs that lie
    // next to each other.
    let is = |i: usize, part| patch.vertices.get(i).is_some_and(|v| v.1 == part);
    let rim = |i: usize| is(i, PatchPart::Shoulder) && is(i + 1, PatchPart::Shoulder);
    let rims: Vec<[Vec3; 2]> = (0..patch.vertices.len().saturating_sub(4))
        .filter(|&i| rim(i) && rim(i + 4))
        .map(|i| [i, i + 4].map(|k| m.positions[k]))
        .collect();
    for (i, &(_, part)) in patch.vertices.iter().enumerate() {
        if part == PatchPart::Pavement {
            let p = m.positions[i];
            let away = rims.iter().map(|&[a, b]| {
                let t = (p - a).dot(b - a) / (b - a).length_squared().max(1e-9);
                p.distance(a + (b - a) * t.clamp(0.0, 1.0))
            });
            m.margins[i] = away.fold(INSIDE_PATCH, f32::min);
        }
    }
    m.indices = patch.indices.iter().map(|&i| u32::from(i)).collect();
    for t in m.indices.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.positions[i as usize]);
        let n = (b - a).cross(c - a);
        for &i in t {
            m.normals[i as usize] += n;
        }
    }
    for n in &mut m.normals {
        *n = n.normalize_or(Vec3::Y);
    }
    m
}

/// Coarse ground for one chunk square, with skirts that hide the seam against
/// detailed neighbours. `x` and `y` count chunks from the corner of the block.
pub fn far_tile_mesh(far: &FarBlock, x: usize, y: usize) -> MeshData {
    const N: usize = FAR_CELLS_PER_CHUNK;
    let mut m = MeshData::default();
    let (c0, r0) = (x * N, y * N);
    let height = |c: i64, r: i64| (f64::from(far.heights[FarBlock::index(c, r)]) * UNIT) as f32;
    let mut vertex = |i: usize, j: usize, drop: f32| {
        let (c, r) = ((c0 + i) as i64, (r0 + j) as i64);
        let span = 2.0 * FAR_SPACING as f32;
        let normal = Vec3::new(
            height(c - 1, r) - height(c + 1, r),
            span,
            height(c, r + 1) - height(c, r - 1),
        );
        let (e, n) = (i as f32 * FAR_SPACING as f32, j as f32 * FAR_SPACING as f32);
        let paint = land_paint(far.classes[FarBlock::index(c, r)]);
        m.push(
            Vec3::new(e, height(c, r) - drop, -n),
            normal.normalize(),
            paint,
            [e, n],
            [paint.blend[4], paint.blend[5]],
        )
    };
    let mut top = [[0; N + 1]; N + 1];
    for (j, row) in top.iter_mut().enumerate() {
        for (i, v) in row.iter_mut().enumerate() {
            *v = vertex(i, j, 0.0);
        }
    }
    // Perimeter counter-clockwise from the south-west corner.
    let mut ring: Vec<(usize, usize)> = Vec::with_capacity(4 * N);
    ring.extend((0..N).map(|i| (i, 0)));
    ring.extend((0..N).map(|j| (N, j)));
    ring.extend((0..N).map(|i| (N - i, N)));
    ring.extend((0..N).map(|j| (0, N - j)));
    let low: Vec<u32> = ring
        .iter()
        .map(|&(i, j)| vertex(i, j, FAR_SKIRT_DEPTH))
        .collect();
    for j in 0..N {
        for i in 0..N {
            m.quad(top[j][i], top[j][i + 1], top[j + 1][i + 1], top[j + 1][i]);
        }
    }
    for k in 0..ring.len() {
        let next = (k + 1) % ring.len();
        let (a, b) = (ring[k], ring[next]);
        m.quad(low[k], low[next], top[b.1][b.0], top[a.1][a.0]);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashMap};

    pub fn wavy_tile(refined: &[(i32, i32)]) -> TerrainTile {
        let height = |e: f64, n: f64| to_units(20.0 + 6.0 * (e / 40.0).sin() * (n / 55.0).cos());
        let mut mask = RefinedMask::default();
        refined.iter().for_each(|&(x, y)| mask.set(x, y));
        let mut patches = Vec::new();
        for y in 0..BASE_CELLS {
            for x in 0..BASE_CELLS {
                if mask.get(x as i32, y as i32) {
                    patches.push(TerrainPatch {
                        cell: [x as u8, y as u8],
                        heights: std::array::from_fn(|i| {
                            height(
                                x as f64 * 8.0 + (i % 5) as f64 * 2.0,
                                y as f64 * 8.0 + (i / 5) as f64 * 2.0,
                            )
                        }),
                        normals: [[0, 0]; 25],
                    });
                }
            }
        }
        TerrainTile {
            heights: (0..BASE_VERTS * BASE_VERTS)
                .map(|i| height((i % BASE_VERTS) as f64 * 8.0, (i / BASE_VERTS) as f64 * 8.0))
                .collect(),
            normals: vec![[0, 0]; BASE_VERTS * BASE_VERTS],
            classes: vec![land::GRASS; BASE_VERTS * BASE_VERTS],
            refined: mask,
            patches,
        }
    }

    type Key = [u32; 3];
    fn key(p: Vec3) -> Key {
        [p.x + 0.0, p.y + 0.0, p.z + 0.0].map(f32::to_bits)
    }

    #[test]
    fn terrain_is_watertight_inside_a_chunk() {
        let cells = [
            (5, 5),
            (6, 5),
            (6, 6),
            (20, 0),
            (0, 30),
            (63, 63),
            (64, 40),
            (-1, 9),
        ];
        let mesh = terrain_mesh(&wavy_tile(&cells));
        // Every directed edge must be matched by its reverse, except on the border.
        let mut edges: HashMap<(Key, Key), i32> = HashMap::new();
        for t in mesh.triangles() {
            for i in 0..3 {
                *edges.entry((key(t[i]), key(t[(i + 1) % 3]))).or_default() += 1;
            }
        }
        let on_border = |a: Key, b: Key| {
            let v = |k: Key, i: usize| f32::from_bits(k[i]);
            [(0, 0.0), (0, 512.0), (2, 0.0), (2, -512.0)]
                .iter()
                .any(|&(axis, at)| v(a, axis) == at && v(b, axis) == at)
        };
        for (&(a, b), &count) in &edges {
            assert_eq!(count, 1);
            assert!(edges.contains_key(&(b, a)) || on_border(a, b), "open edge");
        }
    }

    #[test]
    fn terrain_faces_up_and_matches_height_lookup() {
        let tile = wavy_tile(&[(5, 5), (6, 5), (20, 0)]);
        for t in terrain_mesh(&tile).triangles() {
            assert!((t[1] - t[0]).cross(t[2] - t[0]).y > 0.0);
            let c = (t[0] + t[1] + t[2]) / 3.0;
            let h = tile.height_at(f64::from(c.x), f64::from(-c.z));
            assert!((h - f64::from(c.y)).abs() < 1e-3, "{h} vs {}", c.y);
        }
    }

    #[test]
    fn collision_tiles_keep_every_triangle() {
        let mesh = terrain_mesh(&wavy_tile(&[(5, 5)]));
        let total: usize = mesh.collision_tiles(4).iter().map(Vec::len).sum();
        assert_eq!(total, mesh.indices.len());
    }

    /// A road straight north with 3 m between its stations.
    fn strip(flags: &[u8]) -> RoadStrip {
        let station = |(i, &flags): (usize, &u8)| Station {
            center: QPoint {
                east: 100 * 1024,
                north: 1000 + 3072 * i as i32,
                up: 5 * 1024,
            },
            right: [32767, 0],
            half_width: 3 * 1024,
            shoulder: [1024; 2],
            paved: [0; 2],
            edge_rise: [-60, -60],
            flags,
            along: 3.0 * i as f32,
        };
        RoadStrip {
            road: 1,
            class: RoadClass::Primary,
            surface: RoadSurface::Asphalt,
            lanes: 2,
            estimated: 0,
            first_station: 0,
            stations: flags.iter().enumerate().map(station).collect(),
        }
    }

    #[test]
    fn stop_lines_do_not_depend_on_where_a_strip_is_cut() {
        const J: u8 = station_flags::JUNCTION;
        const S: u8 = station_flags::JUNCTION | station_flags::STOP_LINE;
        // Through a junction: drivers with the stations stop at 2, others at 6.
        let whole = strip(&[0, 0, S, J, J, J, S, 0, 0]);
        let rules = road_rules(&whole);
        assert_eq!([1, 2, 3].map(|i| rules[i][0]), [-3.0, 0.0, 3.0]);
        assert_eq!([5, 6, 7].map(|i| rules[i][0]), [3.0, 0.0, -3.0]);
        assert_eq!(
            [1, 2, 3, 4, 5, 6].map(|i| rules[i][3]),
            [1.0, 1.0, 1.0, 0.0, -1.0, -1.0]
        );
        for cut in 1..whole.stations.len() - 1 {
            let part = |range: std::ops::RangeInclusive<usize>| {
                road_rules(&RoadStrip {
                    stations: whole.stations[range].to_vec(),
                    ..whole.clone()
                })
            };
            let (a, b) = (part(0..=cut), part(cut..=whole.stations.len() - 1));
            // Paint lies between the stop line and the stations next to it.
            for i in 0..whole.stations.len() - 1 {
                let near = |r: &[f32; 4]| r[0].abs() <= 3.0;
                if near(&rules[i]) && near(&rules[i + 1]) {
                    let own = if i < cut { &a[i..] } else { &b[i - cut..] };
                    assert_eq!(own[..2], rules[i..i + 2], "cut {cut}, interval {i}");
                }
            }
        }
        // A side road that ends or begins at the lights.
        let stop = station_flags::STOP_LINE;
        assert_eq!(road_rules(&strip(&[0, 0, stop]))[2][3], 1.0);
        assert_eq!(road_rules(&strip(&[stop, 0, 0]))[0][3], -1.0);
    }

    #[test]
    fn centre_line_is_solid_for_those_who_may_not_overtake() {
        use station_flags::*;
        let flags = [
            0,
            NO_PASSING,
            NO_PASSING | PASSING_WITH,
            NO_PASSING | PASSING_AGAINST,
        ];
        let rules = road_rules(&strip(&flags));
        let solid: Vec<_> = rules.iter().map(|r| (r[1], r[2])).collect();
        assert_eq!(solid, [(0.0, 0.0), (1.0, 1.0), (0.0, 1.0), (1.0, 0.0)]);
    }

    #[test]
    fn railing_leaves_room_for_a_road_that_joins_on_a_bridge() {
        use station_flags::*;
        let walls = |flags: u8| {
            let mesh = bridge_sides_mesh(&strip(&[flags, flags]));
            let high = mesh.triangles().filter(|t| t.iter().all(|p| p.y > 5.5));
            let sides: BTreeSet<bool> = high.map(|t| t.iter().all(|p| p.x > 100.0)).collect();
            sides.len()
        };
        assert_eq!(walls(BRIDGE), 2);
        assert_eq!(walls(BRIDGE | JUNCTION | OPEN_LEFT), 1);
        assert_eq!(walls(BRIDGE | ONEWAY | OPEN_RIGHT), 1);
        // Here the flag is about overtaking.
        assert_eq!(walls(BRIDGE | NO_PASSING | PASSING_WITH), 2);
    }

    #[test]
    fn road_pavement_and_shoulders_face_up() {
        let mesh = road_mesh(&strip(&[0, 0]));
        let up = mesh
            .triangles()
            .filter(|t| (t[1] - t[0]).cross(t[2] - t[0]).y > 1e-6)
            .count();
        // Without hard shoulders six bands are left, and skirts are vertical.
        assert_eq!(up, 8);
        assert!(mesh.normals.iter().all(|n| n.y >= -1e-6));
    }

    #[test]
    fn hard_shoulders_go_on_with_the_slope_of_the_lanes() {
        let mut road = strip(&[0, 0, 0]);
        for (s, paved) in road
            .stations
            .iter_mut()
            .zip([[0, 0], [1024, 0], [2048, 512]])
        {
            (s.shoulder, s.paved) = ([3072, 1024], paved);
        }
        let mesh = road_mesh(&road);
        let up = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).y;
        assert!(mesh.triangles().all(|t| up(&t) > -1e-6));
        let area: f32 = road_pavement(&road).iter().map(|(_, t)| up(t) / 2.0).sum();
        // 6 m of lanes over 6 m, and what the shoulders add on both sides.
        let shoulders = 3.0 * (0.5 + 1.5) + 3.0 * 0.25;
        assert!((area - 36.0 - shoulders).abs() < 1e-3, "{area}");
        // 60 units down over 3 m, so 40 more over the 2 m of the last station.
        let low = road_pavement(&road)
            .iter()
            .flat_map(|(_, t)| t.map(|p| p.y))
            .fold(f32::MAX, f32::min);
        assert_eq!(low, 5.0 - 100.0 / 1024.0);
        let widest = mesh.margins.iter().copied().fold(0.0, f32::max);
        assert_eq!(widest, 5.0);
    }

    /// Rails must stop cars from the road and from behind, whichever way the
    /// road runs, so every wall has to face away from the middle of the rail.
    #[test]
    fn rail_walls_face_outward() {
        let point = |east, north| QPoint {
            east,
            north,
            up: 640,
        };
        let straight = [point(1000, 1000), point(1000, 1400)];
        for (from, to) in [(0, 1), (1, 0)] {
            for yaw in [16_384, 49_152] {
                let rail = RailSpan {
                    from: straight[from],
                    to: straight[to],
                    yaw: [yaw; 2],
                    last: true,
                };
                let walls = rail_walls(&[rail]);
                let middle = (rail.from.to_local() + rail.to.to_local()) / 2.0 + Vec3::Y * 0.2;
                for t in walls.triangles() {
                    let out = (t[1] - t[0]).cross(t[2] - t[0]);
                    assert!(out.dot(t[0] - middle) > 0.0);
                }
                // The beam is on the side of the road.
                let toward = if yaw == 16_384 { 1.0 } else { -1.0 };
                let beam = rail_mesh(&[rail]);
                let far = beam.positions.iter().map(|p| (p.x - middle.x) * toward);
                assert!((far.fold(f32::MIN, f32::max) - 0.08).abs() < 1e-3);
            }
        }
    }
}
