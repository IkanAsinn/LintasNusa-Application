//! Pavement where a side road meets the edge of a through road.

use crate::network::Network;
use crate::road::Road;
use glam::DVec2;
use map_format::{PatchPart, SHOULDER_DROP};

const ROWS: usize = 10;
const COLUMNS: usize = 8;
/// The patch reaches under the main road by this much, so no gap can open.
const OVERLAP: f64 = 0.4;
const SKIRT: f64 = 0.8;
/// Ground is given every 2 m and runs straight in between.
const FLOOR_MARGIN: f64 = 2.5;

/// Share of the side road's height at `u` from the main road to the side road.
fn ease(u: f64) -> f64 {
    u * u * (3.0 - 2.0 * u)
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
    /// End of the mouth on the side road, the way out of the junction there,
    /// and the distance back to the edge of the main road.
    stop: DVec2,
    out: DVec2,
    depth: f64,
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
            mouths.push(build_mouth(roads, node, main, arm, end, corner_radius));
        }
    }
    mouths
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
    let cut = (1..last)
        .find(|&k| from_joint(k) >= reach)
        .unwrap_or(last - 1)
        .max(1);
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
            let width = ms.shoulder + (c.shoulder - ms.shoulder) * u;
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
    roads[main].mouths.push(mouth_stations);
    Mouth {
        node,
        main,
        arm,
        vertices,
        indices,
        outline,
        stop: c.pos,
        out,
        depth,
        main_intervals,
        arm_intervals,
    }
}

impl Mouth {
    /// Distance to the paved outline, 0 inside.
    pub fn distance(&self, p: DVec2) -> f64 {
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

    /// A height that the patch never goes below within [`FLOOR_MARGIN`].
    pub fn floor(&self, roads: &[Road], p: DVec2) -> f64 {
        let (m, a) = (&roads[self.main], &roads[self.arm]);
        let main = m.surface(&m.nearest_in(self.main_intervals.clone(), p));
        let arm = a.surface(&a.nearest_in(self.arm_intervals.clone(), p));
        // Along the patch the distance from the main road grows with the
        // square of `u`, see the curves above.
        let from_main = self.depth + (p - self.stop).dot(self.out);
        let at = |distance: f64| {
            let share = ease((distance / self.depth).clamp(0.0, 1.0).sqrt());
            main + (arm - main) * share
        };
        at(from_main - FLOOR_MARGIN).min(at(from_main + FLOOR_MARGIN))
    }

    pub fn center(&self) -> DVec2 {
        self.outline.iter().sum::<DVec2>() / self.outline.len() as f64
    }
}
