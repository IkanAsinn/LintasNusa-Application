//! Finished roads: stations with position, height, width and crossfall.

use crate::alignment::{SpanRule, smooth_plan};
use crate::dem::HeightField;
use crate::network::{Network, WayAttrs};
use crate::port::{self, RoadEnd};
use crate::profile::{ProfileInput, solve};
use glam::DVec2;
use std::collections::BTreeMap;

/// Distance between cross-sections.
pub const STATION_SPACING: f64 = 3.0;
/// Normal fall from the centre line to both edges.
const CROWN: f64 = 0.02;
const MAX_SUPERELEVATION: f64 = 0.06;
/// Side roads are kept nearly level where they meet the main road.
const LANDING_LENGTH: f64 = 18.0;
const LANDING_GRADE: f64 = 0.04;
/// Pavement slope is continued at most this far past its edge.
const EXTENSION: f64 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct RoadStation {
    pub pos: DVec2,
    pub up: f64,
    pub right: DVec2,
    pub half_width: f64,
    pub shoulder: f64,
    /// Height change per metre away from the centre, on each side.
    pub left_slope: f64,
    pub right_slope: f64,
    pub along: f64,
}

impl RoadStation {
    pub fn forward(&self) -> DVec2 {
        DVec2::new(-self.right.y, self.right.x)
    }

    /// Point on the pavement plane, `t` metres right of the centre line.
    pub fn offset(&self, t: f64) -> DVec2 {
        self.pos + self.right * t
    }
}

#[derive(Clone, Debug)]
pub struct Road {
    pub stations: Vec<RoadStation>,
    /// Attribute index and "against way direction" per interval.
    pub intervals: Vec<(usize, bool)>,
    /// Junction nodes at the ends.
    pub ends: [Option<i64>; 2],
    /// Station of every junction node this road passes through.
    pub passes: BTreeMap<i64, usize>,
    /// First and last station that is drawn as a normal ribbon. The rest of a
    /// side road is covered by the junction patch.
    pub drawn: [usize; 2],
    /// Station ranges inside junctions.
    pub mouths: Vec<[usize; 2]>,
    /// See [`crate::profile::Profile::grade_excess`].
    pub grade_excess: f64,
    /// Natural ground per station, kept for the report.
    pub ground: Vec<f64>,
    /// May drivers going with and against the stations overtake here? Filled
    /// by [`crate::passing::mark_passing`].
    pub passing: Vec<[bool; 2]>,
    /// Stations where lanes end at traffic lights.
    pub stops: Vec<usize>,
}

/// Closest place on a road's centre line.
#[derive(Clone, Copy, Debug)]
pub struct Nearest {
    pub interval: usize,
    pub t: f64,
    /// Signed distance to the right of the centre line.
    pub lateral: f64,
    pub distance: f64,
}

impl Road {
    pub fn length(&self) -> f64 {
        self.stations.last().map_or(0.0, |s| s.along)
    }

    pub fn nearest_on(&self, interval: usize, p: DVec2) -> Nearest {
        let (a, b) = (&self.stations[interval], &self.stations[interval + 1]);
        let d = b.pos - a.pos;
        let t = ((p - a.pos).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        let off = p - a.pos.lerp(b.pos, t);
        let distance = off.length();
        let side = if off.dot(DVec2::new(d.y, -d.x)) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        Nearest {
            interval,
            t,
            lateral: side * distance,
            distance,
        }
    }

    /// Closest place among a range of intervals.
    pub fn nearest_in(&self, intervals: std::ops::Range<usize>, p: DVec2) -> Nearest {
        intervals
            .map(|i| self.nearest_on(i, p))
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
            .expect("road without intervals")
    }

    /// Station values interpolated inside an interval.
    pub fn at(&self, interval: usize, t: f64) -> RoadStation {
        let (a, b) = (&self.stations[interval], &self.stations[interval + 1]);
        let mix = |x: f64, y: f64| x + (y - x) * t;
        RoadStation {
            pos: a.pos.lerp(b.pos, t),
            up: mix(a.up, b.up),
            right: a.right.lerp(b.right, t).normalize_or(a.right),
            half_width: mix(a.half_width, b.half_width),
            shoulder: mix(a.shoulder, b.shoulder),
            left_slope: mix(a.left_slope, b.left_slope),
            right_slope: mix(a.right_slope, b.right_slope),
            along: mix(a.along, b.along),
        }
    }

    /// Interval and position in it for a distance along the road.
    pub fn locate(&self, along: f64) -> (usize, f64) {
        let along = along.clamp(0.0, self.length());
        let i = self
            .stations
            .partition_point(|s| s.along <= along)
            .clamp(1, self.stations.len() - 1)
            - 1;
        let (a, b) = (self.stations[i].along, self.stations[i + 1].along);
        (i, (along - a) / (b - a))
    }

    /// Height of the pavement plane, continued a little past the edges.
    pub fn surface(&self, n: &Nearest) -> f64 {
        let s = self.at(n.interval, n.t);
        let t = n.lateral.abs().min(s.half_width + EXTENSION);
        s.up + t * if n.lateral < 0.0 {
            s.left_slope
        } else {
            s.right_slope
        }
    }

    /// First and last station of the junction around a station on a through road.
    pub fn mouth_around(&self, at: usize) -> [usize; 2] {
        let around = self.mouths.iter().filter(|m| m[0] <= at && at <= m[1]);
        around.fold([at; 2], |[low, high], m| [low.min(m[0]), high.max(m[1])])
    }

    pub fn is_drawn(&self, interval: usize) -> bool {
        interval >= self.drawn[0] && interval < self.drawn[1]
    }

    pub fn attrs<'a>(&self, interval: usize, attrs: &'a [WayAttrs]) -> &'a WayAttrs {
        &attrs[self.intervals[interval].0]
    }
}

struct Draft {
    points: Vec<DVec2>,
    intervals: Vec<(usize, bool)>,
    length: Vec<f64>,
    ground: Vec<f64>,
    passes: BTreeMap<i64, usize>,
    heights: Vec<f64>,
    grade_excess: f64,
}

/// `ports` are the road ends whose height and direction a ferry port decides.
pub fn build_roads(net: &Network, field: &HeightField, ports: &[RoadEnd]) -> Vec<Road> {
    let at_port =
        |chain: usize| [0, 1].map(|end| ports.iter().any(|p| (p.chain, p.end) == (chain, end)));
    let mut drafts: Vec<Draft> = net
        .chains
        .iter()
        .map(|chain| {
            let last = chain.nodes.len() - 1;
            let joint: Vec<bool> = chain
                .nodes
                .iter()
                .map(|n| net.junctions.contains_key(n))
                .collect();
            let key: Vec<bool> = (0..=last)
                .map(|i| i == 0 || i == last || chain.spans[i - 1] != chain.spans[i])
                .collect();
            let rules: Vec<SpanRule> = chain
                .spans
                .iter()
                .map(|&(a, _)| SpanRule {
                    smoothing: net.attrs[a].curve_smoothing,
                    max_shift: net.attrs[a].max_shift,
                })
                .collect();
            let plan = smooth_plan(&chain.points, &rules, &joint, &key, STATION_SPACING);
            Draft {
                intervals: plan.interval_span.iter().map(|&s| chain.spans[s]).collect(),
                length: plan
                    .points
                    .windows(2)
                    .map(|w| w[0].distance(w[1]))
                    .collect(),
                ground: plan.points.iter().map(|&p| field.sample(p)).collect(),
                passes: (1..last)
                    .filter(|&i| joint[i])
                    .map(|i| (chain.nodes[i], plan.node_point[i].expect("joints are keys")))
                    .collect(),
                heights: Vec::new(),
                grade_excess: 1.0,
                points: plan.points,
            }
        })
        .collect();

    // Side roads end at the height of the road they join. That road may itself
    // end on another one, so repeat until nothing moves.
    let mut joint_height: BTreeMap<i64, f64> = BTreeMap::new();
    for _ in 0..12 {
        for (c, (draft, chain)) in drafts.iter_mut().zip(&net.chains).enumerate() {
            solve_heights(
                draft,
                chain
                    .ends
                    .map(|e| e.and_then(|n| joint_height.get(&n).copied())),
                at_port(c),
                &net.attrs,
            );
        }
        let mut moved = 0.0f64;
        for (&node, junction) in &net.junctions {
            let height = match junction.through {
                Some((c, _)) => drafts[c].heights[drafts[c].passes[&node]],
                None => field.sample(
                    net.chains[junction.arms[0].0].points[if junction.arms[0].1 == 0 {
                        0
                    } else {
                        net.chains[junction.arms[0].0].points.len() - 1
                    }],
                ),
            };
            let before = joint_height.insert(node, height).unwrap_or(f64::INFINITY);
            moved = moved.max((height - before).abs());
        }
        if moved < 1e-6 {
            break;
        }
    }

    drafts
        .into_iter()
        .zip(&net.chains)
        .enumerate()
        .map(|(c, (draft, chain))| finish(draft, chain.ends, at_port(c), &net.attrs))
        .collect()
}

fn solve_heights(
    draft: &mut Draft,
    mut ends: [Option<f64>; 2],
    at_port: [bool; 2],
    attrs: &[WayAttrs],
) {
    for (height, _) in ends.iter_mut().zip(at_port).filter(|e| e.1) {
        *height = Some(port::LEVEL);
    }
    let per_interval = |f: &dyn Fn(&WayAttrs) -> f64| -> Vec<f64> {
        draft.intervals.iter().map(|&(a, _)| f(&attrs[a])).collect()
    };
    let mut max_grade = per_interval(&|a| a.max_grade);
    let count = max_grade.len();
    for (end, height) in ends.iter().enumerate() {
        if height.is_none() {
            continue;
        }
        let (length, grade) = if at_port[end] {
            (port::LEVEL_STRETCH, 0.0)
        } else {
            (LANDING_LENGTH, LANDING_GRADE)
        };
        let mut walked = 0.0;
        for k in 0..count {
            let i = if end == 0 { k } else { count - 1 - k };
            if walked >= length {
                break;
            }
            max_grade[i] = max_grade[i].min(grade);
            walked += draft.length[i];
        }
    }
    let structure: Vec<bool> = draft
        .intervals
        .iter()
        .map(|&(a, _)| attrs[a].bridge || attrs[a].tunnel)
        .collect();
    let profile = solve(&ProfileInput {
        ground: &draft.ground,
        length: &draft.length,
        structure: &structure,
        max_grade: &max_grade,
        smoothing: &per_interval(&|a| a.profile_smoothing),
        ends,
    });
    draft.heights = profile.heights;
    draft.grade_excess = profile.grade_excess;
}

fn finish(draft: Draft, ends: [Option<i64>; 2], at_port: [bool; 2], attrs: &[WayAttrs]) -> Road {
    let n = draft.points.len();
    let mut along = vec![0.0; n];
    for i in 1..n {
        along[i] = along[i - 1] + draft.length[i - 1];
    }
    let forward: Vec<DVec2> = (0..n)
        .map(|i| {
            let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
            (draft.points[b] - draft.points[a]).normalize()
        })
        .collect();
    let bend: Vec<f64> = (0..n)
        .map(|i| {
            if i == 0 || i == n - 1 {
                return 0.0;
            }
            let a = (draft.points[i] - draft.points[i - 1]).normalize();
            let b = (draft.points[i + 1] - draft.points[i]).normalize();
            // Positive when turning right.
            -a.perp_dot(b) / (0.5 * (along[i + 1] - along[i - 1]))
        })
        .collect();
    let bend = average(&bend, &along, 12.0);
    let per_station = |f: &dyn Fn(&WayAttrs) -> f64| -> Vec<f64> {
        let raw: Vec<f64> = (0..n)
            .map(|i| f(&attrs[draft.intervals[i.min(n - 2)].0]))
            .collect();
        average(&raw, &along, 12.0)
    };
    let half_width = per_station(&|a| a.half_width);
    let shoulder = per_station(&|a| a.shoulder);
    let speed = per_station(&|a| f64::from(a.speed_kmh) / 3.6);

    let stations = (0..n)
        .map(|i| {
            // A third of what would balance the turn at the speed limit.
            let mut bank = (speed[i] * speed[i] * bend[i] / (3.0 * 9.81))
                .clamp(-MAX_SUPERELEVATION, MAX_SUPERELEVATION);
            for (end, at) in [(0, along[i]), (1, along[n - 1] - along[i])] {
                if ends[end].is_some() || at_port[end] {
                    bank *= ((at - LANDING_LENGTH) / 20.0).clamp(0.0, 1.0);
                }
            }
            // The outer half turns from falling to rising; the inner half only gets steeper.
            let outer = -CROWN + (bank.abs() / CROWN).min(1.0) * (bank.abs() + CROWN);
            let inner = -CROWN.max(bank.abs());
            let (left_slope, right_slope) = if bank > 0.0 {
                (outer, inner)
            } else {
                (inner, outer)
            };
            // The yard of a port has no crown.
            let crown = [(0, along[i]), (1, along[n - 1] - along[i])]
                .into_iter()
                .filter(|&(end, _)| at_port[end])
                .map(|(_, at)| ((at - STATION_SPACING) / LANDING_LENGTH).clamp(0.0, 1.0))
                .fold(1.0, f64::min);
            RoadStation {
                pos: draft.points[i],
                up: draft.heights[i],
                right: DVec2::new(forward[i].y, -forward[i].x),
                half_width: half_width[i],
                shoulder: shoulder[i],
                left_slope: left_slope * crown,
                right_slope: right_slope * crown,
                along: along[i],
            }
        })
        .collect();
    Road {
        stations,
        intervals: draft.intervals,
        ends,
        passes: draft.passes,
        drawn: [0, n - 1],
        mouths: Vec::new(),
        grade_excess: draft.grade_excess,
        ground: draft.ground,
        passing: vec![[false; 2]; n],
        stops: Vec::new(),
    }
}

/// Plain average within `reach` metres.
fn average(values: &[f64], along: &[f64], reach: f64) -> Vec<f64> {
    let mut first = 0;
    let mut end = 0;
    (0..values.len())
        .map(|i| {
            while along[first] < along[i] - reach {
                first += 1;
            }
            while end < values.len() && along[end] <= along[i] + reach {
                end += 1;
            }
            values[first..end].iter().sum::<f64>() / (end - first) as f64
        })
        .collect()
}
