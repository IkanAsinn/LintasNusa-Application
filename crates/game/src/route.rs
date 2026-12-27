//! A drive along the lane graph with a target speed at every point. Used by the
//! automatic drive test. No engine calls.

use geo::{ChunkId, WorldPos};
use glam::DVec2;
use map_format::{Chunk, LaneKind, LanePiece, LaneRef};
use std::collections::{BTreeMap, HashSet};

/// Sideways and lengthwise acceleration the test driver allows itself, m/s2.
const SIDEWAYS: f64 = 2.2;
const BRAKING: f64 = 1.8;
/// Between the islands of a toll gate it drives as slowly as everybody else.
/// They reach this far from the middle of the roof.
const GATE: f64 = 30.0;

pub struct Route {
    pub points: Vec<WorldPos>,
    pub along: Vec<f64>,
    pub speed: Vec<f64>,
}

type Pieces<'a> = BTreeMap<LaneRef, (ChunkId, &'a LanePiece)>;

impl Route {
    /// Starts at the dead end of the road with the lowest number and only takes
    /// lanes not driven yet, so the route covers the whole loop of the sample
    /// and comes back to where it began. `other_way` picks the last choice
    /// instead of the first at each junction, which turns the loop around.
    /// `start` begins on the lane nearest to a place instead. `pace` is the top
    /// speed in m/s instead of the highest limit around.
    pub fn cover(
        chunks: &[Chunk],
        other_way: bool,
        start: Option<DVec2>,
        pace: Option<f64>,
    ) -> Option<Self> {
        let mut pieces: Pieces = BTreeMap::new();
        for chunk in chunks {
            for lane in &chunk.lanes {
                let key = LaneRef {
                    chunk: (chunk.id.x, chunk.id.y),
                    lane: lane.lane,
                    piece: lane.piece,
                };
                pieces.insert(key, (chunk.id, lane));
            }
        }
        let targets: HashSet<LaneRef> = pieces
            .values()
            .flat_map(|(_, l)| &l.next)
            .copied()
            .collect();
        let ends = pieces.iter().filter(|(k, _)| !targets.contains(k));
        let mut at = match start {
            None => *ends.min_by_key(|(k, (_, l))| (l.road, **k))?.0,
            Some(p) => {
                let distance = |(id, l): &(ChunkId, &LanePiece)| {
                    let from = |q: &map_format::QPoint| q.to_world(id.origin()).plane().distance(p);
                    l.points.iter().map(from).fold(f64::INFINITY, f64::min)
                };
                *pieces
                    .iter()
                    .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))?
                    .0
            }
        };
        let mut driven: HashSet<u32> = HashSet::new();
        let mut points: Vec<WorldPos> = Vec::new();
        let gates: Vec<DVec2> = chunks
            .iter()
            .flat_map(|c| {
                let origin = c.id.origin();
                let gates = c.tolls.iter();
                gates.map(move |g| g.position.to_world(origin).plane())
            })
            .collect();
        let mut slow: Vec<f64> = Vec::new();
        loop {
            let (id, lane) = pieces[&at];
            driven.insert(at.lane);
            let skip = usize::from(!points.is_empty());
            points.extend(lane.points[skip..].iter().map(|p| p.to_world(id.origin())));
            let limit = f64::from(lane.speed_limit_kmh) / 3.6;
            slow.extend(points[slow.len()..].iter().map(|p| {
                let at_gate = gates.iter().any(|g| g.distance(p.plane()) < GATE);
                if at_gate { limit } else { f64::INFINITY }
            }));
            let mut choices: Vec<LaneRef> = lane
                .next
                .iter()
                .copied()
                // The chunks given may be a part of the map, and end somewhere.
                .filter(|n| pieces.contains_key(n))
                .filter(|n| n.lane == at.lane || leads_to_new(&pieces, *n, &driven))
                .collect();
            if other_way {
                choices.reverse();
            }
            // Leave dead ends for last.
            choices.sort_by_key(|&c| ends_soon(&pieces, c));
            match choices.first() {
                Some(&next) => at = next,
                None => break,
            }
        }
        let limits = pieces
            .values()
            .map(|(_, l)| f64::from(l.speed_limit_kmh) / 3.6);
        let limit = pace.unwrap_or_else(|| limits.fold(0.0, f64::max));
        Some(Self::with_speeds(points, &slow, limit))
    }

    /// `slow` has a limit of its own for every point.
    fn with_speeds(points: Vec<WorldPos>, slow: &[f64], limit: f64) -> Self {
        let n = points.len();
        let mut along = vec![0.0; n];
        for i in 1..n {
            along[i] = along[i - 1] + points[i].plane().distance(points[i - 1].plane());
        }
        let mut route = Self {
            speed: vec![limit; n],
            along,
            points,
        };
        for i in 0..n {
            let s = route.along[i];
            let [a, b, c] = [s - 7.0, s, s + 7.0].map(|s| route.at(s).plane());
            let (u, v) = (b - a, c - b);
            let bend = u.angle_to(v).abs() / ((u.length() + v.length()) / 2.0).max(1.0);
            route.speed[i] = (SIDEWAYS / bend.max(1e-6)).sqrt().min(limit).min(slow[i]);
        }
        route.speed[n - 1] = 0.0;
        for i in (0..n - 1).rev() {
            let gap = route.along[i + 1] - route.along[i];
            let reachable = (route.speed[i + 1].powi(2) + 2.0 * BRAKING * gap).sqrt();
            route.speed[i] = route.speed[i].min(reachable);
        }
        route
    }

    pub fn length(&self) -> f64 {
        self.along.last().copied().unwrap_or(0.0)
    }

    fn interval(&self, s: f64) -> (usize, f64) {
        let s = s.clamp(0.0, self.length());
        let i = self
            .along
            .partition_point(|&a| a <= s)
            .clamp(1, self.points.len() - 1)
            - 1;
        let gap = (self.along[i + 1] - self.along[i]).max(1e-9);
        (i, ((s - self.along[i]) / gap).clamp(0.0, 1.0))
    }

    pub fn at(&self, s: f64) -> WorldPos {
        let (i, t) = self.interval(s);
        let (a, b) = (self.points[i], self.points[i + 1]);
        let mix = |x: f64, y: f64| x + (y - x) * t;
        WorldPos::new(mix(a.east, b.east), mix(a.north, b.north), mix(a.up, b.up))
    }

    pub fn speed_at(&self, s: f64) -> f64 {
        let (i, t) = self.interval(s);
        self.speed[i] + (self.speed[i + 1] - self.speed[i]) * t
    }

    /// Climb per metre around a place.
    pub fn grade_at(&self, s: f64) -> f64 {
        (self.at(s + 5.0).up - self.at(s - 5.0).up) / 10.0
    }

    pub fn direction_at(&self, s: f64) -> DVec2 {
        (self.at(s + 2.0).plane() - self.at(s - 2.0).plane()).normalize_or(DVec2::Y)
    }

    /// Distance along the route of its point nearest to `p`, up to `until`.
    pub fn nearest(&self, p: DVec2, until: f64) -> f64 {
        let steps = until.min(self.length()) as u32;
        let distance = |s: &f64| self.at(*s).plane().distance_squared(p);
        (0..steps)
            .map(f64::from)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .unwrap_or(0.0)
    }

    /// Distance along the route of the point nearest to `p`, close to `from`.
    pub fn project(&self, p: DVec2, from: f64) -> (f64, f64) {
        let (first, _) = self.interval(from - 15.0);
        let (last, _) = self.interval(from + 30.0);
        let mut best = (f64::INFINITY, from);
        for i in first..=last {
            let (a, b) = (self.points[i].plane(), self.points[i + 1].plane());
            let d = b - a;
            let t = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let distance = p.distance(a + d * t);
            if distance < best.0 {
                best = (distance, self.along[i] + d.length() * t);
            }
        }
        (best.1, best.0)
    }
}

fn leads_to_new(pieces: &Pieces, next: LaneRef, driven: &HashSet<u32>) -> bool {
    let after = pieces[&next].1;
    !driven.contains(&next.lane)
        && (after.kind != LaneKind::Connector
            || after.next.iter().any(|n| !driven.contains(&n.lane)))
}

/// Does the lane after this connector run into a dead end?
fn ends_soon(pieces: &Pieces, start: LaneRef) -> bool {
    let mut at = start;
    for _ in 0..200 {
        let Some((_, lane)) = pieces.get(&at) else {
            return true;
        };
        let onward = lane.next.iter().find(|n| n.lane == at.lane).or(
            // The road behind the connector itself.
            (lane.kind == LaneKind::Connector)
                .then(|| lane.next.first())
                .flatten(),
        );
        match onward {
            Some(next) => at = *next,
            None => return lane.next.is_empty(),
        }
    }
    false
}
