//! The way one driver takes: lane pieces joined into one line.

use crate::graph::Graph;
use crate::random::Random;
use glam::{DVec2, DVec3};
use map_format::{LaneControl, LaneKind, LaneRef, NO_JUNCTION};

/// Curvature is measured over this many metres to each side.
const BEND: f64 = 6.0;
/// Roads that end sooner than this are avoided.
const DEAD_END: f64 = 180.0;

#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub p: DVec3,
    /// Metres from the start of the path.
    pub s: f64,
    /// To the right positive, 1/m.
    pub bend: f64,
    /// Limit in m/s from here on.
    pub limit: f64,
    /// Overtaking is allowed on the step from here on.
    pub passing: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Leg {
    pub at: LaneRef,
    pub kind: LaneKind,
    pub junction: u32,
    pub control: LaneControl,
    pub road: u32,
    pub width: f64,
    pub left_room: f64,
    pub oncoming: Option<f64>,
    pub start: f64,
    pub end: f64,
    /// Change of direction in radians, to the right positive.
    pub turn: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// More can be added.
    Open,
    /// The next chunk is not loaded.
    Unknown,
    /// The road ends here.
    Dead,
}

/// Point seen from the path.
#[derive(Clone, Copy, Debug)]
pub struct Projection {
    pub s: f64,
    /// Metres to the right.
    pub right: f64,
    pub direction: DVec2,
}

#[derive(Clone, Debug)]
pub struct Path {
    pub nodes: Vec<Node>,
    pub legs: Vec<Leg>,
    pub end: End,
    /// Turns into narrower roads are avoided.
    min_width: f64,
}

/// Paved width of the road that a lane leads to.
fn road_width(graph: &Graph, mut at: LaneRef) -> f64 {
    while let Some(lane) = graph.lane(at) {
        match lane.next.first() {
            Some(&next) if lane.kind == LaneKind::Connector => at = next,
            _ => {
                return lane.road_width;
            }
        }
    }
    0.0
}

impl Path {
    /// A path through `at`, reaching back over `behind` metres where the
    /// network allows it. Returns it with the distance where `at` begins.
    pub fn new(
        graph: &Graph,
        at: LaneRef,
        behind: f64,
        min_width: f64,
        random: &mut Random,
    ) -> Option<(Self, f64)> {
        let mut chain = vec![at];
        let mut length = 0.0;
        while length < behind {
            let options = graph.before(chain[chain.len() - 1]);
            if options.is_empty() {
                break;
            }
            let from = options[random.index(options.len())];
            if chain.contains(&from) {
                break;
            }
            length += graph.lane(from)?.length;
            chain.push(from);
        }
        let mut path = Self {
            nodes: Vec::new(),
            legs: Vec::new(),
            end: End::Open,
            min_width,
        };
        for &piece in chain.iter().rev() {
            path.add(graph, piece);
        }
        let start = path.legs.last()?.start;
        Some((path, start))
    }

    fn add(&mut self, graph: &Graph, at: LaneRef) {
        let Some(lane) = graph.lane(at) else {
            return;
        };
        let start = self.length();
        // The last node is the first point of this piece.
        self.nodes.pop();
        let mut s = start;
        for (i, &p) in lane.points.iter().enumerate() {
            if i > 0 {
                s += p.truncate().distance(lane.points[i - 1].truncate());
            }
            self.nodes.push(Node {
                p,
                s,
                bend: 0.0,
                limit: lane.limit,
                passing: lane.passing.get(i).copied().unwrap_or(false),
            });
        }
        let ways = |a: DVec3, b: DVec3| (b - a).truncate().normalize_or_zero();
        let n = lane.points.len();
        let (first, last) = (
            ways(lane.points[0], lane.points[1]),
            ways(lane.points[n - 2], lane.points[n - 1]),
        );
        self.legs.push(Leg {
            at,
            kind: lane.kind,
            junction: lane.junction,
            control: lane.control,
            road: lane.road,
            width: lane.width,
            left_room: lane.left_room,
            oncoming: lane.oncoming,
            start,
            end: s,
            turn: -first.angle_to(last),
        });
        self.measure(start - 2.0 * BEND);
    }

    fn measure(&mut self, from: f64) {
        let first = self.nodes.partition_point(|n| n.s < from);
        for i in first..self.nodes.len() {
            let s = self.nodes[i].s;
            let (a, b) = (self.at(s - BEND).0, self.at(s + BEND).0);
            let p = self.nodes[i].p;
            let (u, v) = ((p - a).truncate(), (b - p).truncate());
            let bend = if u.length() < 1.0 || v.length() < 1.0 {
                0.0
            } else {
                -u.angle_to(v) / (0.5 * (u.length() + v.length()))
            };
            self.nodes[i].bend = bend;
        }
    }

    pub fn length(&self) -> f64 {
        self.nodes.last().map_or(0.0, |n| n.s)
    }

    /// Adds pieces until the path reaches `until`.
    pub fn extend(&mut self, graph: &Graph, until: f64, random: &mut Random) {
        while self.length() < until {
            let Some(last) = self.legs.last() else {
                return;
            };
            let Some(lane) = graph.lane(last.at) else {
                self.end = End::Unknown;
                return;
            };
            let mut known: Vec<LaneRef> = lane
                .next
                .iter()
                .copied()
                .filter(|&n| graph.lane(n).is_some())
                .collect();
            if known.is_empty() {
                self.end = if lane.next.is_empty() {
                    End::Dead
                } else {
                    End::Unknown
                };
                return;
            }
            self.end = End::Open;
            if known.len() > 1 {
                // Nobody drives into a dead end who does not have to.
                let on = |n: &LaneRef| graph.goes_on(*n, DEAD_END);
                if known.iter().any(on) {
                    known.retain(on);
                }
                let fits = |n: &LaneRef| road_width(graph, *n) >= self.min_width;
                if known.iter().any(fits) {
                    known.retain(fits);
                }
            }
            self.add(graph, known[random.index(known.len())]);
        }
    }

    /// Forgets what lies further back than `before`.
    pub fn trim(&mut self, before: f64) {
        let legs = self.legs.partition_point(|l| l.end < before);
        if legs == 0 {
            return;
        }
        self.legs.drain(..legs);
        let start = self.legs.first().map_or(0.0, |l| l.start);
        let nodes = self.nodes.partition_point(|n| n.s < start - 1e-6);
        self.nodes.drain(..nodes);
    }

    fn step(&self, s: f64) -> usize {
        let n = self.nodes.partition_point(|n| n.s <= s);
        n.clamp(1, self.nodes.len() - 1) - 1
    }

    /// Position and direction at a distance; straight on beyond both ends.
    pub fn at(&self, s: f64) -> (DVec3, DVec2) {
        let i = self.step(s);
        let (a, b) = (self.nodes[i], self.nodes[i + 1]);
        let length = (b.s - a.s).max(1e-6);
        let direction = (b.p - a.p).truncate() / length;
        (a.p + (b.p - a.p) * ((s - a.s) / length), direction)
    }

    pub fn node(&self, s: f64) -> &Node {
        &self.nodes[self.step(s)]
    }

    pub fn ahead(&self, from: f64, to: f64) -> &[Node] {
        let a = self.step(from);
        let b = self.nodes.partition_point(|n| n.s < to).max(a);
        &self.nodes[a..b]
    }

    /// Rise per metre over the length of a vehicle.
    pub fn grade(&self, s: f64) -> f64 {
        (self.at(s + 4.0).0.z - self.at(s - 4.0).0.z) / 8.0
    }

    pub fn leg(&self, s: f64) -> &Leg {
        let i = self.legs.partition_point(|l| l.end <= s);
        &self.legs[i.min(self.legs.len() - 1)]
    }

    /// Nearest place on the path between two distances, for points not further
    /// than `reach` to the side.
    pub fn project(&self, q: DVec3, from: f64, to: f64, reach: f64) -> Option<Projection> {
        let mut best: Option<(f64, Projection)> = None;
        let mut i = self.step(from);
        while i + 1 < self.nodes.len() && self.nodes[i].s <= to {
            let (a, b) = (self.nodes[i], self.nodes[i + 1]);
            let length = (b.s - a.s).max(1e-6);
            let u = (b.p - a.p).truncate() / length;
            let d = (q - a.p).truncate();
            let t = d.dot(u).clamp(0.0, length);
            let away = d.distance(u * t);
            let up = a.p.z + (b.p.z - a.p.z) * t / length;
            let limit = best.map_or(reach, |b| b.0);
            if away < limit && (up - q.z).abs() < 4.0 {
                let projection = Projection {
                    s: a.s + t,
                    right: -u.perp_dot(d),
                    direction: u,
                };
                best = Some((away, projection));
                i += 1;
            } else {
                // A point this far away cannot come close before the path has
                // covered the difference.
                let skip = a.s + (away - limit).max(0.0);
                i = self.nodes.partition_point(|n| n.s <= skip).max(i + 2) - 1;
            }
        }
        best.map(|b| b.1)
    }

    /// The next junction whose paths are not yet behind `rear`, with the index
    /// of its first leg. The rule on the way in is that of the leg before.
    pub fn junction(&self, rear: f64) -> Option<(usize, LaneControl)> {
        self.junctions(rear).next()
    }

    /// That one and all those after it.
    pub fn junctions(&self, rear: f64) -> impl Iterator<Item = (usize, LaneControl)> + '_ {
        let lane = |i: usize| self.legs[i].at.lane;
        let through = |l: &Leg| l.kind == LaneKind::Connector && l.junction != NO_JUNCTION;
        // A way through a junction may be cut by the edges of chunks.
        let last = move |i: usize| i + 1 == self.legs.len() || lane(i + 1) != lane(i);
        (0..self.legs.len())
            .filter(move |&i| through(&self.legs[i]) && last(i) && self.legs[i].end > rear)
            .map(move |i| {
                let first = (0..i).rev().take_while(|&k| lane(k) == lane(i)).last();
                let first = first.unwrap_or(i);
                let control = match first {
                    0 => LaneControl::Free,
                    _ => self.legs[first - 1].control,
                };
                (first, control)
            })
    }

    /// Where two lanes become one outside of junctions within `reach` ahead of
    /// `s`: the lane after it, and where that begins.
    pub fn merge(&self, graph: &Graph, s: f64, reach: f64) -> Option<(LaneRef, f64)> {
        self.legs.windows(2).find_map(|w| {
            let narrows = w[0].kind == LaneKind::Connector
                && w[0].junction == NO_JUNCTION
                && w[1].start > s
                && w[1].start < s + reach
                && graph.before(w[1].at).len() > 1;
            narrows.then_some((w[1].at, w[1].start))
        })
    }
}
