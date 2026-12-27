//! Lanes of the loaded chunks and how the paths through a junction cross.

use geo::{ChunkId, WorldPos};
use glam::{DVec2, DVec3};
use map_format::{LaneControl, LaneKind, LanePiece, LaneRef, SignalPlan};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// Paths through a junction closer together than this cannot be used at once.
const TOUCHING: f64 = 2.4;
/// A long vehicle needs this much more on the inside of a turn.
const SWEEP: f64 = 2.2;

#[derive(Clone, Debug)]
pub struct Lane {
    pub at: LaneRef,
    pub kind: LaneKind,
    pub road: u32,
    /// Metres per second.
    pub limit: f64,
    pub width: f64,
    pub junction: u32,
    pub control: LaneControl,
    pub points: Vec<DVec3>,
    pub passing: Vec<bool>,
    pub next: Vec<LaneRef>,
    pub length: f64,
    /// From the middle of the lane to the left edge of the pavement.
    pub left_room: f64,
    /// From the middle of this lane to that of the oncoming one.
    pub oncoming: Option<f64>,
    /// Pavement of the whole road, with all lanes.
    pub road_width: f64,
}

/// Where two paths through a junction touch, as metres along each of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    pub mine: [f64; 2],
    pub other: [f64; 2],
}

/// By the two ways through a junction, in both orders.
type Crossings = BTreeMap<[(u32, bool); 2], Option<Crossing>>;

#[derive(Default)]
pub struct Graph {
    chunks: BTreeMap<(i32, i32), Vec<LaneRef>>,
    /// Ordered, so that the same input always gives the same traffic.
    lanes: BTreeMap<LaneRef, Lane>,
    before: BTreeMap<LaneRef, Vec<LaneRef>>,
    pub signals: BTreeMap<u32, SignalPlan>,
    crossings: RefCell<Crossings>,
}

fn dvec3(p: WorldPos) -> DVec3 {
    DVec3::new(p.east, p.north, p.up)
}

impl Graph {
    pub fn add_chunk(&mut self, id: ChunkId, pieces: &[LanePiece], signals: &[SignalPlan]) {
        let key = (id.x, id.y);
        self.remove_chunk(id);
        let mut here = Vec::with_capacity(pieces.len());
        for p in pieces {
            let at = LaneRef {
                chunk: key,
                lane: p.lane,
                piece: p.piece,
            };
            let points: Vec<DVec3> = p
                .points
                .iter()
                .map(|q| dvec3(q.to_world(id.origin())))
                .collect();
            let length = points
                .windows(2)
                .map(|w| w[0].truncate().distance(w[1].truncate()))
                .sum();
            for &n in &p.next {
                self.before.entry(n).or_default().push(at);
            }
            here.push(at);
            self.lanes.insert(
                at,
                Lane {
                    at,
                    kind: p.kind,
                    road: p.road,
                    limit: f64::from(p.speed_limit_kmh.max(5)) / 3.6,
                    width: f64::from(p.width_cm) / 100.0,
                    junction: p.junction,
                    control: p.control,
                    points,
                    passing: p.passing.clone(),
                    next: p.next.clone(),
                    length,
                    left_room: f64::from(p.width_cm) / 200.0,
                    oncoming: None,
                    road_width: f64::from(p.width_cm) / 100.0,
                },
            );
        }
        for &at in &here {
            let lane = &self.lanes[&at];
            let found = here
                .iter()
                .map(|o| &self.lanes[o])
                .filter(|o| o.road == lane.road && o.kind == lane.kind)
                .filter_map(|o| beside(lane, o))
                .min_by(f64::total_cmp);
            // On a one-way road the lanes that lead the same way.
            let along = here
                .iter()
                .map(|o| &self.lanes[o])
                .filter(|o| o.road == lane.road && o.kind == lane.kind && parallel(lane, o))
                .map(|o| o.width)
                .sum::<f64>();
            let Some(lane) = self.lanes.get_mut(&at) else {
                continue;
            };
            lane.road_width = along.max(lane.width);
            if let Some(away) = found {
                lane.oncoming = Some(away);
                // On a road for one car at a time both lanes lie close together.
                if away < 0.75 * lane.width {
                    lane.left_room = (lane.width - away) / 2.0;
                }
                lane.road_width = away + 2.0 * lane.left_room;
            }
        }
        self.chunks.insert(key, here);
        for s in signals {
            self.signals.insert(s.junction, s.clone());
        }
        // A path cut by the chunk edge may have been compared while incomplete.
        self.crossings.borrow_mut().clear();
    }

    pub fn remove_chunk(&mut self, id: ChunkId) {
        let Some(gone) = self.chunks.remove(&(id.x, id.y)) else {
            return;
        };
        for at in gone {
            let Some(lane) = self.lanes.remove(&at) else {
                continue;
            };
            for n in lane.next {
                if let Some(list) = self.before.get_mut(&n) {
                    list.retain(|&b| b != at);
                    if list.is_empty() {
                        self.before.remove(&n);
                    }
                }
            }
        }
        // Signal plans stay: they are tiny, and lanes that lead up to a
        // junction may lie in a chunk that is still loaded.
        self.crossings.borrow_mut().clear();
    }

    pub fn has_chunk(&self, id: ChunkId) -> bool {
        self.chunks.contains_key(&(id.x, id.y))
    }

    pub fn chunk_keys(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.chunks.keys().copied()
    }

    pub fn lane(&self, at: LaneRef) -> Option<&Lane> {
        self.lanes.get(&at)
    }

    pub fn lanes(&self) -> impl Iterator<Item = &Lane> {
        self.lanes.values()
    }

    pub fn before(&self, at: LaneRef) -> &[LaneRef] {
        self.before.get(&at).map_or(&[], Vec::as_slice)
    }

    /// Does the road go on for at least this far from here? What is not loaded
    /// may well go on.
    pub fn goes_on(&self, at: LaneRef, far: f64) -> bool {
        self.reaches(at, far, 0)
    }

    fn reaches(&self, at: LaneRef, far: f64, depth: usize) -> bool {
        let Some(lane) = self.lanes.get(&at) else {
            return true;
        };
        let left = far - lane.length;
        left <= 0.0 || depth > 12 || lane.next.iter().any(|&n| self.reaches(n, left, depth + 1))
    }

    /// Whole path of a lane through a junction, over the edges of chunks.
    fn whole(&self, lane: u32) -> Vec<DVec3> {
        let mut pieces: Vec<&Lane> = self
            .lanes
            .values()
            .filter(|l| l.at.lane == lane && l.kind == LaneKind::Connector)
            .collect();
        pieces.sort_by_key(|l| l.at.piece);
        let mut points: Vec<DVec3> = Vec::new();
        for p in pieces {
            let from = usize::from(!points.is_empty());
            points.extend(&p.points[from..]);
        }
        points
    }

    /// Whether two paths through one junction get in each other's way. Paths
    /// that begin in the same lane do not: there one simply follows the other.
    /// Each path comes with whether the vehicle on it is a long one.
    pub fn crossing(&self, mine: (u32, bool), other: (u32, bool)) -> Option<Crossing> {
        if mine.0 == other.0 {
            return None;
        }
        if let Some(&known) = self.crossings.borrow().get(&[mine, other]) {
            return known;
        }
        let (a, b) = (self.whole(mine.0), self.whole(other.0));
        let sweep = |points: &[DVec3], long: bool| {
            if long && turns(points) { SWEEP } else { 0.0 }
        };
        let found = touch(&a, &b, TOUCHING + sweep(&a, mine.1) + sweep(&b, other.1));
        self.crossings.borrow_mut().insert([mine, other], found);
        found
    }

    /// Lane piece under a point for somebody who moves along `heading`, and the
    /// distance along it.
    pub fn nearest(&self, at: DVec3, heading: DVec2, reach: f64) -> Option<(&Lane, f64)> {
        let mut best: Option<(&Lane, f64, f64)> = None;
        for lane in self.lanes.values() {
            let mut along = 0.0;
            for w in lane.points.windows(2) {
                let (a, step) = (w[0], w[1] - w[0]);
                let length = step.truncate().length();
                let u = step.truncate() / length.max(1e-9);
                let t = (at - a).truncate().dot(u).clamp(0.0, length);
                let p = a + step * (t / length.max(1e-9));
                let away = p.truncate().distance(at.truncate());
                let fits = u.dot(heading) > 0.5 && (p.z - at.z).abs() < 4.0;
                if fits && away < best.map_or(reach, |b| b.2) {
                    best = Some((lane, along + t, away));
                }
                along += length;
            }
        }
        best.map(|(lane, along, _)| (lane, along))
    }
}

/// Does the other lane, or this one itself, lead the same way right beside the
/// middle of this one?
fn parallel(lane: &Lane, other: &Lane) -> bool {
    let i = (lane.points.len() - 1) / 2;
    let a = lane.points[i];
    let u = (lane.points[i + 1] - a).truncate().normalize_or_zero();
    other.points.windows(2).any(|w| {
        let (p, q) = (w[0] - a, w[1] - a);
        let (from, to) = (p.truncate().dot(u), q.truncate().dot(u));
        from <= 0.0 && to > 0.0 && u.perp_dot(p.truncate()).abs() < 16.0 && p.z.abs() < 2.0
    })
}

/// Distance to the right from the middle of `lane` to a lane the other way.
fn beside(lane: &Lane, other: &Lane) -> Option<f64> {
    let i = (lane.points.len() - 1) / 2;
    let a = lane.points[i].truncate();
    let u = (lane.points[i + 1].truncate() - a).normalize_or_zero();
    other.points.windows(2).find_map(|w| {
        let (p, q) = (w[0].truncate(), w[1].truncate());
        let along = |x: DVec2| (x - a).dot(u);
        if along(q) >= along(p) || along(q) > 0.0 || along(p) < 0.0 {
            return None;
        }
        let t = along(p) / (along(p) - along(q));
        let right = -u.perp_dot(p.lerp(q, t) - a);
        (right > -0.5 && right < 12.0).then_some(right.max(0.0))
    })
}

fn turns(points: &[DVec3]) -> bool {
    let n = points.len();
    let way = |i: usize| (points[i + 1] - points[i]).truncate().normalize_or_zero();
    n > 2 && way(0).dot(way(n - 2)) < 0.85
}

fn touch(a: &[DVec3], b: &[DVec3], close: f64) -> Option<Crossing> {
    let (first_a, first_b) = (a.first()?, b.first()?);
    if first_a.truncate().distance(first_b.truncate()) < 0.05 {
        return None;
    }
    let fine = |points: &[DVec3]| {
        let mut out = Vec::new();
        let mut along = 0.0;
        for w in points.windows(2) {
            let length = w[0].truncate().distance(w[1].truncate());
            let n = (length / 0.5).ceil().max(1.0) as usize;
            for i in 0..n {
                let t = i as f64 / n as f64;
                out.push((w[0].lerp(w[1], t).truncate(), along + length * t));
            }
            along += length;
        }
        out.push((points[points.len() - 1].truncate(), along));
        out
    };
    let (a, b) = (fine(a), fine(b));
    let mut found: Option<Crossing> = None;
    for &(p, s) in &a {
        for &(q, t) in &b {
            if p.distance_squared(q) > close * close {
                continue;
            }
            let c = found.get_or_insert(Crossing {
                mine: [s, s],
                other: [t, t],
            });
            c.mine = [c.mine[0].min(s), c.mine[1].max(s)];
            c.other = [c.other[0].min(t), c.other[1].max(t)];
        }
    }
    found
}
