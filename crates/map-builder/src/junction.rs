//! Pavement where a side road meets the edge of a through road.

use crate::lanes::Lane;
use crate::network::{Network, WayAttrs};
use crate::road::{Merge, Opening, Road, near};
use glam::DVec2;
use map_format::{LaneKind, PatchPart, SHOULDER_DROP};
use std::collections::BTreeMap;

const ROWS: usize = 10;
const COLUMNS: usize = 8;
/// The patch reaches under the main road by this much, so no gap can open.
const OVERLAP: f64 = 0.4;
const SKIRT: f64 = 3.5;
/// Corners are at least this round, even where there is little room.
const LEAST_CORNER: f64 = 0.8;
/// Stations past the joint of a merge over which lanes still shift.
const MERGE_TAIL: usize = 3;
/// Ground is given every 2 m and runs straight in between.
const FLOOR_MARGIN: f64 = 2.5;

/// Share of the side road's height at `u` from the main road to the side road.
fn ease(u: f64) -> f64 {
    u * u * (3.0 - 2.0 * u)
}

/// Outer edge of a shoulder, and the direction to the pavement from there.
#[derive(Clone, Copy, Debug)]
pub struct EdgePoint {
    pub at: DVec2,
    pub up: f64,
    pub toward: DVec2,
}

/// Mouth of one side road, in world coordinates.
#[derive(Clone, Debug)]
pub struct Mouth {
    pub node: i64,
    pub main: usize,
    pub arm: usize,
    pub vertices: Vec<(DVec2, f64, PatchPart)>,
    pub indices: Vec<u16>,
    outline: Vec<DVec2>,
    /// The outline crosses itself: some of the pavement faces down.
    folded: bool,
    /// End of the mouth on the side road, the way out of the junction there,
    /// and the distance back to the edge of the main road.
    stop: DVec2,
    out: DVec2,
    depth: f64,
    /// Both roads lie in one plane here.
    merge: bool,
    /// Outer edge of a merge on a bridge, whose railing has a gap there.
    pub open_edge: Vec<[EdgePoint; 2]>,
    main_intervals: std::ops::Range<usize>,
    arm_intervals: std::ops::Range<usize>,
}

/// Builds every mouth and shortens the side roads to where their mouth begins.
pub fn build_mouths(net: &Network, roads: &mut [Road], corner_radius: f64) -> Vec<Mouth> {
    let mut mouths = Vec::new();
    for (&node, junction) in &net.junctions {
        let Some((main, _)) = junction.through else {
            continue;
        };
        for &(arm, end) in &junction.arms {
            mouths.push(match roads[arm].merges[end] {
                Some(merge) => build_merge(net, roads, node, merge, arm, end),
                None => build_mouth(roads, node, main, arm, end, corner_radius),
            });
        }
    }
    mouths
}

/// Lays the ways through junctions on the pavement, which often dips or rises
/// between the ends of the lanes they connect.
pub fn settle_connectors(lanes: &mut [Lane], roads: &[Road], mouths: &[Mouth]) {
    const CELL: f64 = 32.0;
    /// More than this apart is another level.
    const LEVEL: f64 = 1.5;
    let cell = |p: DVec2| (p / CELL).floor().as_i64vec2();
    let mut near: BTreeMap<[i64; 2], Vec<&Mouth>> = BTreeMap::new();
    for mouth in mouths {
        let [low, high] = mouth.extent();
        let main = &roads[mouth.main].stations[mouth.main_intervals.clone()];
        let reach = main.iter().map(|s| s.half_width).fold(0.0, f64::max) * 2.0;
        let (low, high) = (cell(low - reach), cell(high + reach));
        for x in low.x..=high.x {
            for y in low.y..=high.y {
                near.entry([x, y]).or_default().push(mouth);
            }
        }
    }
    for lane in lanes.iter_mut().filter(|l| l.kind == LaneKind::Connector) {
        let last = lane.points.len() - 1;
        for p in &mut lane.points[1..last] {
            let around = near.get(&cell(p.plane()).to_array());
            let pavement = around
                .into_iter()
                .flatten()
                .filter_map(|m| m.pavement(roads, p.plane()))
                .filter(|(_, up)| (up - p.up).abs() < LEVEL)
                .min_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
            if let Some((_, up)) = pavement {
                p.up = up;
            }
        }
    }
}

/// The wedge of pavement between a road and another one that leaves it at a
/// small angle, from where the outer edge appears to where both have parted.
fn build_merge(
    net: &Network,
    roads: &mut [Road],
    node: i64,
    merge: Merge,
    arm: usize,
    end: usize,
) -> Mouth {
    let m = &roads[merge.main];
    let a = &roads[arm];
    let outward = |k: usize| a.stations[a.from_end(end, k)];
    let sign = if end == 0 { 1.0 } else { -1.0 };
    let main_at = |k: usize| {
        let n = m.nearest_in(near(m, merge.joint, k), outward(k).pos);
        (n, m.at(n.interval, n.t))
    };
    let main_intervals = near(m, merge.joint, merge.parts);
    let height = |p: DVec2| m.surface(&m.nearest_in(main_intervals.clone(), p));
    // Which side of the arm is away from the main road: in its own stations
    // and as seen when looking out of the junction.
    let far = outward(merge.parts);
    let own = if far.right.dot(main_at(merge.parts).1.right) * merge.side >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let seen = own * sign;

    const ACROSS: usize = 3;
    let first = merge.opens.saturating_sub(1);
    let rows: Vec<[DVec2; 2]> = (first..=merge.parts)
        .map(|k| {
            let s = outward(k);
            let (_, main) = main_at(k);
            let inner = main.offset(merge.side * (main.half_width - OVERLAP));
            let outer = s.offset(own * s.half_width);
            if k == merge.parts {
                [s.offset(-own * s.half_width), outer]
            } else if k < merge.opens {
                [inner, inner]
            } else {
                [inner, outer]
            }
        })
        .collect();
    let mut vertices = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    let mut quad = |a: usize, b: usize, c: usize, d: usize| {
        let corners = if seen > 0.0 {
            [a, b, c, a, c, d]
        } else {
            [a, c, b, a, d, c]
        };
        indices.extend(corners.map(|i| i as u16));
    };
    for &[inner, outer] in &rows {
        for c in 0..=ACROSS {
            let p = inner.lerp(outer, c as f64 / ACROSS as f64);
            // Just below the main road where both overlap.
            let sunk = if c == 0 { 0.02 } else { 0.0 };
            vertices.push((p, height(p) - sunk, PatchPart::Pavement));
        }
    }
    let stride = ACROSS + 1;
    for row in 0..rows.len() - 1 {
        for c in 0..ACROSS {
            let i = row * stride + c;
            quad(i, i + 1, i + stride + 1, i + stride);
        }
    }
    let rim = vertices.len();
    for (row, k) in (merge.opens..=merge.parts).enumerate() {
        let s = outward(k);
        let (_, main) = main_at(k);
        let share = row as f64 / (merge.parts - merge.opens).max(1) as f64;
        let from = main.shoulder(merge.side);
        let width = from + (s.shoulder(own) - from) * share;
        let p = s.offset(own * s.half_width);
        let outer = p + s.right * own * width;
        let h = height(p);
        vertices.push((p, h, PatchPart::Shoulder));
        vertices.push((outer, h - SHOULDER_DROP, PatchPart::Shoulder));
        vertices.push((outer, h - SHOULDER_DROP, PatchPart::Skirt));
        vertices.push((outer, h - SHOULDER_DROP - SKIRT, PatchPart::Skirt));
    }
    for row in 0..merge.parts - merge.opens {
        for band in [0, 2] {
            let i = rim + row * 4 + band;
            quad(i, i + 1, i + 5, i + 4);
        }
    }
    let inner = rows.iter().map(|r| r[0]);
    let outline = inner.chain(rows.iter().rev().map(|r| r[1])).collect();

    let ends = [merge.opens, merge.parts].map(|k| main_at(k).0.interval);
    let last = m.stations.len() - 1;
    let mut stations = [
        ends[0].min(ends[1]).min(merge.joint),
        (ends[0].max(ends[1]) + 1).max(merge.joint).min(last),
    ];
    // The side of the joint where the arm is not.
    let onward = stations[1] == merge.joint;
    if onward {
        stations[1] = (merge.joint + MERGE_TAIL).min(last);
    } else {
        stations[0] = merge.joint.saturating_sub(MERGE_TAIL);
    }
    // From where both have parted along the arm, then along the main road.
    let arm_edge = (merge.opens..=merge.parts).rev().map(|k| {
        let [outer, i] = [1, 0].map(|c| rim + (k - merge.opens) * 4 + c);
        let (at, up, _) = vertices[outer];
        let bridge = a
            .attrs(a.from_end(end, k).min(a.intervals.len() - 1), &net.attrs)
            .bridge;
        let toward = (vertices[i].0 - at).normalize_or_zero();
        (EdgePoint { at, up, toward }, bridge)
    });
    let met = main_at(merge.opens).0.interval;
    let main_edge: Vec<usize> = if onward {
        (met + 1..=stations[1]).collect()
    } else {
        (stations[0]..=met).rev().collect()
    };
    let main_edge = main_edge.into_iter().map(|i| {
        let s = &m.stations[i];
        let slope = if merge.side > 0.0 {
            s.right_slope
        } else {
            s.left_slope
        };
        let up = s.up + slope * s.half_width - SHOULDER_DROP;
        let at = s.offset(merge.side * s.outer(merge.side));
        let bridge = m.attrs(i.min(m.intervals.len() - 1), &net.attrs).bridge;
        (
            EdgePoint {
                at,
                up,
                toward: -s.right * merge.side,
            },
            bridge,
        )
    });
    let edge: Vec<(EdgePoint, bool)> = arm_edge.chain(main_edge).collect();
    let on_bridge = |w: &&[(EdgePoint, bool)]| w[0].1 || w[1].1;
    let open_edge = edge
        .windows(2)
        .filter(on_bridge)
        .map(|w| [w[0].0, w[1].0])
        .collect();

    let count = a.intervals.len();
    let arm_intervals = if end == 0 {
        0..(merge.parts + 6).min(count)
    } else {
        count.saturating_sub(merge.parts + 6)..count
    };
    roads[arm].drawn[end] = roads[arm].from_end(end, merge.parts);
    roads[merge.main].openings.push(Opening {
        stations,
        side: merge.side,
    });
    Mouth {
        node,
        main: merge.main,
        arm,
        folded: face_up(&vertices, &mut indices),
        vertices,
        indices,
        outline,
        stop: far.pos,
        out: far.forward() * sign,
        depth: 1.0,
        merge: true,
        open_edge,
        main_intervals,
        arm_intervals,
    }
}

fn build_mouth(
    roads: &mut [Road],
    node: i64,
    main: usize,
    arm: usize,
    end: usize,
    corner_radius: f64,
) -> Mouth {
    let m = &roads[main];
    let a = &roads[arm];
    let joint = m.passes[&node];
    let ms = m.stations[joint];
    let last = a.stations.len() - 1;
    // Stations of the side road counted outward from the junction.
    let outward = |k: usize| a.stations[if end == 0 { k } else { last - k }];
    let sign = if end == 0 { 1.0 } else { -1.0 };
    let out_dir = |k: usize| outward(k).forward() * sign;

    let side = if out_dir(1).dot(ms.right) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let sine = out_dir(1).dot(ms.right).abs().max(0.35);
    let reach = ms.half_width / sine + corner_radius + 1.0;
    let from_joint = |k: usize| (outward(k).along - outward(0).along).abs();
    let limit = match (a.merges[1 - end], a.ends[1 - end]) {
        (Some(other), _) => last.saturating_sub(other.parts + 1),
        // A short link between two junctions is shared by both.
        (None, Some(_)) => (last - 1) / 2,
        (None, None) => last - 1,
    }
    .max(1);
    let cut = (1..limit)
        .find(|&k| from_joint(k) >= reach)
        .unwrap_or(limit);
    let corner_radius =
        corner_radius.min((from_joint(cut) - ms.half_width / sine).max(LEAST_CORNER));
    let c = outward(cut);
    let out = out_dir(cut);
    let c_right = c.right * sign;

    let main_point = |along: f64, lateral: f64| {
        let (i, t) = m.locate(along);
        let s = m.at(i, t);
        s.offset(side * (s.half_width + lateral))
    };
    // Per side (left, right when looking out of the junction): curve from the
    // main road's edge to the side road's edge.
    let toward = |s: f64| {
        if ms.forward().dot(c_right * s) >= 0.0 {
            1.0
        } else {
            -1.0
        }
    };
    let spread = c.half_width / sine + corner_radius;
    let ends = [-1.0, 1.0].map(|s| ms.along + toward(s) * spread);
    let curves = [0, 1].map(|i| {
        let s = [-1.0, 1.0][i];
        let start = main_point(ends[i], 0.0);
        let stop = c.pos + c_right * (s * c.half_width);
        let back_along_main = ms.forward() * -toward(s);
        // Corner where the two edges would meet without rounding.
        let denominator = back_along_main.perp_dot(out);
        let corner = if denominator.abs() > 0.1 {
            start + back_along_main * ((stop - start).perp_dot(out) / denominator)
        } else {
            (start + stop) / 2.0
        };
        move |u: f64| start.lerp(corner, u).lerp(corner.lerp(stop, u), u)
    });

    let window = |center: usize, count: usize, reach: usize| {
        center.saturating_sub(reach)..(center + reach).min(count - 1)
    };
    let steps = ((spread + 12.0) / crate::road::STATION_SPACING).ceil() as usize;
    let main_intervals = window(joint, m.stations.len(), steps);
    let arm_intervals = if end == 0 {
        0..(cut + 6).min(last)
    } else {
        last.saturating_sub(cut + 6)..last
    };
    let main_height = |p: DVec2| m.surface(&m.nearest_in(main_intervals.clone(), p));
    let arm_height = |p: DVec2| a.surface(&a.nearest_in(arm_intervals.clone(), p));
    let height = |p: DVec2, u: f64| {
        let share = ease(u);
        main_height(p) * (1.0 - share) + arm_height(p) * share
    };

    let mut vertices = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    let mut quad = |a: usize, b: usize, c: usize, d: usize| {
        indices.extend([a, b, c, a, c, d].map(|i| i as u16));
    };
    for row in 0..=ROWS + 1 {
        for column in 0..=COLUMNS {
            let v = column as f64 / COLUMNS as f64;
            let along = ends[0] + (ends[1] - ends[0]) * v;
            if row == 0 {
                let p = main_point(along, -OVERLAP);
                vertices.push((p, main_height(p) - 0.02, PatchPart::Pavement));
                continue;
            }
            let u = (row - 1) as f64 / ROWS as f64;
            // Follow the real edge of the main road near it, even in a curve.
            let edge = main_point(along, 0.0) - curves[0](0.0).lerp(curves[1](0.0), v);
            let p = curves[0](u).lerp(curves[1](u), v) + edge * (1.0 - u) * (1.0 - u);
            vertices.push((p, height(p, u), PatchPart::Pavement));
        }
    }
    let stride = COLUMNS + 1;
    for row in 0..=ROWS {
        for column in 0..COLUMNS {
            let i = row * stride + column;
            quad(i, i + 1, i + stride + 1, i + stride);
        }
    }

    let mut outline = Vec::new();
    for (i, s) in [-1.0, 1.0].into_iter().enumerate() {
        let first = vertices.len();
        for row in 0..=ROWS {
            let u = row as f64 / ROWS as f64;
            let p = curves[i](u);
            let ahead = curves[i]((u + 0.02).min(1.0)) - curves[i]((u - 0.02).max(0.0));
            let normal = DVec2::new(ahead.y, -ahead.x).normalize_or(c_right) * s;
            let from = ms.shoulder(side);
            let width = from + (c.shoulder(s * sign) - from) * u;
            let outer = p + normal * width;
            let h = height(p, u);
            vertices.push((p, h, PatchPart::Shoulder));
            vertices.push((outer, h - SHOULDER_DROP, PatchPart::Shoulder));
            vertices.push((outer, h - SHOULDER_DROP, PatchPart::Skirt));
            vertices.push((outer, h - SHOULDER_DROP - SKIRT, PatchPart::Skirt));
        }
        for row in 0..ROWS {
            for band in [0, 2] {
                let (a, b) = (first + row * 4 + band, first + row * 4 + band + 1);
                if s > 0.0 {
                    quad(a, b, b + 4, a + 4);
                } else {
                    quad(b, a, a + 4, b + 4);
                }
            }
        }
        let curve = (0..=ROWS).map(|r| curves[i](r as f64 / ROWS as f64));
        if i == 0 {
            outline.extend(curve);
        } else {
            outline.extend(curve.rev());
        }
    }

    let depth = (c.pos - main_point(ms.along, 0.0)).dot(out).max(1.0);
    let (low, high) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
    let mouth_stations = [
        m.locate(low).0,
        (m.locate(high).0 + 1).min(m.stations.len() - 1),
    ];
    roads[arm].drawn[end] = if end == 0 { cut } else { last - cut };
    roads[main].mouths.push(Opening {
        stations: mouth_stations,
        side,
    });
    Mouth {
        node,
        main,
        arm,
        folded: face_up(&vertices, &mut indices),
        vertices,
        indices,
        outline,
        stop: c.pos,
        out,
        depth,
        merge: false,
        open_edge: Vec::new(),
        main_intervals,
        arm_intervals,
    }
}

/// The pieces of pavement of a patch.
fn pieces<'a>(
    vertices: &'a [(DVec2, f64, PatchPart)],
    indices: &'a [u16],
) -> impl Iterator<Item = [DVec2; 3]> + 'a {
    indices
        .chunks_exact(3)
        .filter(|t| vertices[usize::from(t[0])].2 == PatchPart::Pavement)
        .map(|t| [0, 1, 2].map(|i| vertices[usize::from(t[i])].0))
}

/// Where the outline crosses itself, some pavement would face down and be
/// invisible. Turns it over; the answer is whether there was any.
fn face_up(vertices: &[(DVec2, f64, PatchPart)], indices: &mut [u16]) -> bool {
    let mut folded = false;
    for t in indices.chunks_exact_mut(3) {
        let [a, b, c] = [0, 1, 2].map(|i| vertices[usize::from(t[i])]);
        let area = (b.0 - a.0).perp_dot(c.0 - a.0);
        if a.2 == PatchPart::Pavement && area < 0.0 {
            t.swap(1, 2);
            folded = true;
        }
    }
    folded
}

/// Distance to a triangle, 0 inside.
fn outside(p: DVec2, t: [DVec2; 3]) -> f64 {
    let edges = [(0, 1), (1, 2), (2, 0)].map(|(i, j)| (t[i], t[j]));
    let side = edges.map(|(a, b)| (b - a).perp_dot(p - a));
    if side.iter().all(|&s| s > 0.0) || side.iter().all(|&s| s < 0.0) {
        return 0.0;
    }
    let to = edges.map(|(a, b)| {
        let d = b - a;
        let t = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
        p.distance(a + d * t)
    });
    to.into_iter().fold(f64::INFINITY, f64::min)
}

impl Mouth {
    /// Distance to the paved outline, 0 inside.
    pub fn distance(&self, p: DVec2) -> f64 {
        if self.folded {
            let pieces = pieces(&self.vertices, &self.indices);
            return pieces.map(|t| outside(p, t)).fold(f64::INFINITY, f64::min);
        }
        let mut inside = false;
        let mut nearest = f64::INFINITY;
        for i in 0..self.outline.len() {
            let (a, b) = (self.outline[i], self.outline[(i + 1) % self.outline.len()]);
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                inside = !inside;
            }
            let d = b - a;
            let t = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
            nearest = nearest.min(p.distance(a + d * t));
        }
        if inside { 0.0 } else { nearest }
    }

    /// Height of the pavement here, and which: 0 on the main road, 1 on the
    /// patch beside it.
    fn pavement(&self, roads: &[Road], p: DVec2) -> Option<(u8, f64)> {
        let main = &roads[self.main];
        let n = main.nearest_in(self.main_intervals.clone(), p);
        if n.distance <= main.at(n.interval, n.t).half_width {
            Some((0, main.surface(&n)))
        } else {
            (self.distance(p) < 0.3).then(|| (1, self.surface(p)))
        }
    }

    /// Whether it is part of a deck here: both roads are bridges.
    pub fn is_aloft(&self, roads: &[Road], attrs: &[WayAttrs], p: DVec2) -> bool {
        let sides = [
            (self.main, self.main_intervals.clone()),
            (self.arm, self.arm_intervals.clone()),
        ];
        sides.into_iter().all(|(r, intervals)| {
            let near = roads[r].nearest_in(intervals, p);
            roads[r].attrs(near.interval, attrs).bridge
        })
    }

    /// A height that the patch never goes below within [`FLOOR_MARGIN`].
    pub fn floor(&self, roads: &[Road], p: DVec2) -> f64 {
        let (m, a) = (&roads[self.main], &roads[self.arm]);
        let main = m.surface(&m.nearest_in(self.main_intervals.clone(), p));
        let arm = a.surface(&a.nearest_in(self.arm_intervals.clone(), p));
        if self.merge {
            return main.min(arm);
        }
        // Along the patch the distance from the main road grows with the
        // square of `u`, see the curves above.
        let from_main = self.depth + (p - self.stop).dot(self.out);
        let at = |distance: f64| {
            let share = ease((distance / self.depth).clamp(0.0, 1.0).sqrt());
            main + (arm - main) * share
        };
        at(from_main - FLOOR_MARGIN).min(at(from_main + FLOOR_MARGIN))
    }

    /// The plane of the nearest piece of pavement of the patch itself.
    pub fn surface(&self, p: DVec2) -> f64 {
        self.planes(p, 0.0)[0]
    }

    /// Lower than the planes of all pieces of pavement within `reach`: ground
    /// that has its corners down here stays below every one of them.
    pub fn lowest(&self, p: DVec2, reach: f64) -> f64 {
        let [nearest, lowest] = self.planes(p, reach);
        nearest.min(lowest)
    }

    /// The plane of the nearest piece, and the lowest one within `reach`.
    fn planes(&self, p: DVec2, reach: f64) -> [f64; 2] {
        // Beyond the edge a small piece says little about the slope.
        const STEEPEST: f64 = 0.12;
        let mut best = (f64::INFINITY, f64::INFINITY);
        let mut lowest = f64::INFINITY;
        for t in self.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| self.vertices[usize::from(t[i])]);
            if a.2 != PatchPart::Pavement {
                continue;
            }
            let (ab, ac) = (b.0 - a.0, c.0 - a.0);
            let area = ab.perp_dot(ac);
            // Slivers have no reliable plane.
            if area.abs() < 0.05 {
                continue;
            }
            let v = (p - a.0).perp_dot(ac) / area;
            let w = ab.perp_dot(p - a.0) / area;
            let height = a.1 + (b.1 - a.1) * v + (c.1 - a.1) * w;
            let (distance, edge) = if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
                (0.0, height)
            } else {
                [(a, b), (b, c), (c, a)]
                    .map(|(a, b)| {
                        let d = b.0 - a.0;
                        let t = (p - a.0).dot(d) / d.length_squared().max(1e-9);
                        let t = t.clamp(0.0, 1.0);
                        (p.distance(a.0 + d * t), a.1 + (b.1 - a.1) * t)
                    })
                    .into_iter()
                    .fold((f64::INFINITY, 0.0), |a, b| if b.0 < a.0 { b } else { a })
            };
            let most = STEEPEST * distance;
            let height = height.clamp(edge - most, edge + most);
            if distance <= reach {
                lowest = lowest.min(height);
            }
            if (distance, height) < best {
                best = (distance, height);
            }
        }
        [best.1, lowest]
    }

    /// South-west and north-east corner.
    pub fn extent(&self) -> [DVec2; 2] {
        let points = self.outline.iter();
        points.fold([DVec2::INFINITY, DVec2::NEG_INFINITY], |[low, high], &p| {
            [low.min(p), high.max(p)]
        })
    }

    /// The same around all of the pavement: some of a folded mouth lies beside
    /// its outline.
    pub fn paved_extent(&self) -> [DVec2; 2] {
        let [low, high] = self.extent();
        let points = self.vertices.iter().map(|v| v.0);
        points.fold([low, high], |[low, high], p| [low.min(p), high.max(p)])
    }

    pub fn center(&self) -> DVec2 {
        self.outline.iter().sum::<DVec2>() / self.outline.len() as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_pavement_is_turned_over() {
        let at = |x: f64, y: f64| (DVec2::new(x, y), 0.0, PatchPart::Pavement);
        let square = [at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)];
        let mut good = [0, 1, 2, 0, 2, 3];
        assert!(!face_up(&square, &mut good));
        assert_eq!(good, [0, 1, 2, 0, 2, 3]);
        let mut folded = [0, 1, 2, 0, 3, 2];
        assert!(face_up(&square, &mut folded));
        for t in folded.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| square[usize::from(t[i])].0);
            assert!((b - a).perp_dot(c - a) > 0.0);
        }
    }
}
