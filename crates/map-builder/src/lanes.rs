//! Lane graph for left-hand traffic.

use crate::network::{Network, WayAttrs};
use crate::road::Road;
use geo::{ChunkId, Island, WorldPos};
use glam::DVec2;
use map_format::{LaneControl, LaneKind, LanePiece, LaneRef, NO_JUNCTION, QPoint};
use std::collections::{BTreeMap, BTreeSet};

const JUNCTION_SPEED_KMH: u8 = 25;
/// Stations on each side of a change in lane count over which lanes shift.
const TAPER: usize = 6;
/// From the middle of a car to the edge of a road that is one lane wide.
const EDGE_CLEARANCE: f64 = 1.25;

/// One lane before it is cut into chunks.
#[derive(Clone, Debug)]
pub struct Lane {
    pub kind: LaneKind,
    pub road: usize,
    pub speed_kmh: u8,
    pub width: f64,
    pub points: Vec<WorldPos>,
    pub next: Vec<usize>,
    /// Number of the junction a connector lies in or that this lane leads up to.
    pub junction: Option<u32>,
    /// How a drive lane reaches that junction: 0 and 1 on a road that goes
    /// through, with and against its stations; 2 and 3 at the start and end of
    /// a road that stops there.
    pub arm: u8,
    /// First and last station of a drive lane, in driving direction.
    pub stations: [usize; 2],
    pub control: LaneControl,
    /// See [`LanePiece::passing`].
    pub passing: Vec<bool>,
}

/// Lanes of one direction on one stretch, from the centre of the road outward.
struct Group {
    lanes: Vec<usize>,
    /// Joint at the start and end in driving direction, and the arm it uses.
    from: Option<(Joint, u8)>,
    to: Option<(Joint, u8)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Joint {
    Junction(i64),
    /// Lane count changes on this road at this station.
    Change(usize, usize),
}

struct Break {
    low: usize,
    high: usize,
    joint: Joint,
}

impl Break {
    fn junction(road: &Road, node: i64, at: usize) -> Self {
        let [low, high] = road.mouth_around(at);
        Self {
            low,
            high,
            joint: Joint::Junction(node),
        }
    }
}

/// Traffic direction (1 with the stations, -1 against, 0 both) of an interval.
fn direction(road: &Road, interval: usize, attrs: &[WayAttrs]) -> i8 {
    let (a, reversed) = road.intervals[interval];
    if reversed {
        -attrs[a].oneway
    } else {
        attrs[a].oneway
    }
}

/// Lateral position of lane `k`, counted from the road centre outward.
fn lateral(k: usize, count: u8, oneway: i8, dir: i8, half_width: f64) -> f64 {
    let width = 2.0 * half_width / f64::from(count);
    let middle = (k as f64 + 0.5) * width;
    let left_of_direction = match (oneway, count) {
        // Too narrow for two lanes: keep as far left as the edge allows.
        (0, 1) => (half_width - EDGE_CLEARANCE).clamp(0.0, half_width / 2.0),
        (0, _) => middle,
        _ => middle - half_width,
    };
    // Left of the driving direction is negative for `dir` 1.
    -left_of_direction * f64::from(dir)
}

pub fn build_lanes(net: &Network, roads: &[Road]) -> Vec<Lane> {
    let numbers: BTreeMap<i64, u32> = net.junctions.keys().copied().zip(0..).collect();
    let number = |joint: Joint| match joint {
        Joint::Junction(node) => Some(numbers[&node]),
        Joint::Change(..) => None,
    };
    let mut lanes: Vec<Lane> = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    for (r, road) in roads.iter().enumerate() {
        let shape = |i: usize| {
            (
                road.attrs(i, &net.attrs).lanes,
                direction(road, i, &net.attrs),
            )
        };
        let mut breaks: Vec<Break> = road
            .passes
            .iter()
            .map(|(&node, &at)| Break::junction(road, node, at))
            .collect();
        for i in road.drawn[0] + 1..road.drawn[1] {
            let free = |b: &Break| i + TAPER < b.low || i > b.high + TAPER;
            if shape(i - 1) != shape(i) && breaks.iter().all(free) {
                breaks.push(Break {
                    low: i.saturating_sub(TAPER).max(road.drawn[0]),
                    high: (i + TAPER).min(road.drawn[1]),
                    joint: Joint::Change(r, i),
                });
            }
        }
        breaks.sort_by_key(|b| b.low);

        let mut start = road.drawn[0];
        let mut before = road.ends[0].map(|n| (Joint::Junction(n), 2));
        let end = road.ends[1].map(|n| (Joint::Junction(n), 3));
        let stops = breaks
            .iter()
            .map(|b| (b.low, b.high, Some((b.joint, 0)), Some((b.joint, 1))))
            .chain([(road.drawn[1], road.drawn[1], end, None)]);
        for (low, high, after, following) in stops {
            if low > start {
                let (count, oneway) = shape((start + low) / 2);
                for dir in [1i8, -1] {
                    if oneway != 0 && oneway != dir {
                        continue;
                    }
                    let per_direction = match (oneway, count) {
                        (0, c) => usize::from(c / 2).max(1),
                        (_, c) => usize::from(c),
                    };
                    let mut group = Group {
                        lanes: Vec::new(),
                        from: if dir > 0 { before } else { after },
                        to: if dir > 0 { after } else { before },
                    };
                    for k in 0..per_direction {
                        let mut points: Vec<WorldPos> = (start..=low)
                            .map(|i| lane_point(road, i, k, count, oneway, dir))
                            .collect();
                        let side = usize::from(dir < 0);
                        let mut passing: Vec<bool> = road.passing[start..=low]
                            .windows(2)
                            .map(|w| per_direction == 1 && w[0][side] && w[1][side])
                            .collect();
                        let mut stations = [start, low];
                        if dir < 0 {
                            points.reverse();
                            passing.reverse();
                            stations.reverse();
                        }
                        let to = group.to.filter(|(j, _)| number(*j).is_some());
                        let middle = road.stations[(start + low) / 2];
                        group.lanes.push(lanes.len());
                        lanes.push(Lane {
                            kind: LaneKind::Drive,
                            road: r,
                            speed_kmh: road.attrs((start + low) / 2, &net.attrs).speed_kmh,
                            width: 2.0 * middle.half_width / f64::from(count),
                            points,
                            next: Vec::new(),
                            junction: to.and_then(|(j, _)| number(j)),
                            arm: to.map_or(0, |(_, arm)| arm),
                            stations,
                            control: LaneControl::Free,
                            passing,
                        });
                    }
                    groups.push(group);
                }
            }
            start = high;
            before = following;
        }
    }

    let joints: BTreeSet<Joint> = groups
        .iter()
        .flat_map(|g| [g.from, g.to])
        .flatten()
        .map(|(j, _)| j)
        .collect();
    for joint in joints {
        let at = |side: Option<(Joint, u8)>| side.filter(|s| s.0 == joint).map(|s| s.1);
        for a in &groups {
            let Some(arm_in) = at(a.to) else { continue };
            for b in &groups {
                let Some(arm_out) = at(b.from) else { continue };
                let same_road = lanes[a.lanes[0]].road == lanes[b.lanes[0]].road;
                if same_road && arm_in == arm_out {
                    continue; // U-turn
                }
                for (x, y) in lane_pairs(a, b, &lanes) {
                    let mut connector = connect(&lanes[x], &lanes[y], joint);
                    connector.junction = number(joint);
                    let id = lanes.len();
                    lanes.push(connector);
                    lanes[id].next.push(y);
                    lanes[x].next.push(id);
                }
            }
        }
    }
    lanes
}

fn lane_point(road: &Road, i: usize, k: usize, count: u8, oneway: i8, dir: i8) -> WorldPos {
    let s = &road.stations[i];
    let t = lateral(k, count, oneway, dir, s.half_width);
    let p = s.offset(t);
    let slope = if t < 0.0 { s.left_slope } else { s.right_slope };
    WorldPos::new(p.x, p.y, s.up + slope * t.abs())
}

fn heading(points: &[WorldPos], at_end: bool) -> DVec2 {
    let n = points.len();
    let (a, b) = if at_end { (n - 2, n - 1) } else { (0, 1) };
    (points[b].plane() - points[a].plane()).normalize_or(DVec2::Y)
}

/// Which lane may continue into which: turns use the lanes on their own side.
fn lane_pairs(a: &Group, b: &Group, lanes: &[Lane]) -> Vec<(usize, usize)> {
    let from = heading(&lanes[a.lanes[0]].points, true);
    let to = heading(&lanes[b.lanes[0]].points, false);
    let (na, nb) = (a.lanes.len(), b.lanes.len());
    if from.dot(to) > 0.8 {
        return (0..na.max(nb))
            .map(|k| (a.lanes[k.min(na - 1)], b.lanes[k.min(nb - 1)]))
            .collect();
    }
    if from.perp_dot(to) > 0.0 {
        vec![(a.lanes[na - 1], b.lanes[nb - 1])]
    } else {
        vec![(a.lanes[0], b.lanes[0])]
    }
}

fn connect(a: &Lane, b: &Lane, joint: Joint) -> Lane {
    let start = *a.points.last().expect("lane has points");
    let stop = b.points[0];
    let (p0, p3) = (start.plane(), stop.plane());
    let handle = p0.distance(p3) * 0.4;
    let p1 = p0 + heading(&a.points, true) * handle;
    let p2 = p3 - heading(&b.points, false) * handle;
    let count = (p0.distance(p3) / 2.0).ceil().max(4.0) as usize;
    let points = (0..=count)
        .map(|i| {
            if i == 0 {
                return start;
            }
            if i == count {
                return stop;
            }
            let t = i as f64 / count as f64;
            let s = 1.0 - t;
            let p = p0 * (s * s * s)
                + p1 * (3.0 * s * s * t)
                + p2 * (3.0 * s * t * t)
                + p3 * (t * t * t);
            WorldPos::new(p.x, p.y, start.up + (stop.up - start.up) * t)
        })
        .collect();
    let straight = heading(&a.points, true).dot(heading(&b.points, false)) > 0.8;
    let limit = a.speed_kmh.min(b.speed_kmh);
    Lane {
        kind: LaneKind::Connector,
        road: b.road,
        speed_kmh: match joint {
            Joint::Junction(_) if !straight => limit.min(JUNCTION_SPEED_KMH),
            _ => limit,
        },
        width: a.width.min(b.width),
        next: Vec::new(),
        junction: None,
        arm: 0,
        stations: [0; 2],
        control: LaneControl::Free,
        passing: vec![false; count],
        points,
    }
}

/// Cuts lanes at chunk borders. A step belongs to the chunk holding its middle;
/// neighbouring pieces share their end point. Pieces outside `chunks` are
/// dropped together with every reference to them.
pub fn cut_into_chunks(
    lanes: &[Lane],
    island: Island,
    chunks: &BTreeSet<ChunkId>,
) -> BTreeMap<ChunkId, Vec<LanePiece>> {
    let mut parts: Vec<Vec<(ChunkId, std::ops::RangeInclusive<usize>)>> = Vec::new();
    for lane in lanes {
        let mut pieces: Vec<(ChunkId, std::ops::RangeInclusive<usize>)> = Vec::new();
        for i in 0..lane.points.len() - 1 {
            let middle = (lane.points[i].plane() + lane.points[i + 1].plane()) / 2.0;
            let id = ChunkId::containing(island, middle);
            match pieces.last_mut() {
                Some((last, range)) if *last == id => *range = *range.start()..=i + 1,
                _ => pieces.push((id, i..=i + 1)),
            }
        }
        parts.push(pieces);
    }
    let reference = |lane: usize, piece: usize| {
        let id = parts[lane][piece].0;
        chunks.contains(&id).then_some(LaneRef {
            chunk: (id.x, id.y),
            lane: lane as u32,
            piece: piece as u16,
        })
    };
    let mut out: BTreeMap<ChunkId, Vec<LanePiece>> = BTreeMap::new();
    for (l, lane) in lanes.iter().enumerate() {
        for (p, (id, range)) in parts[l].iter().enumerate() {
            if !chunks.contains(id) {
                continue;
            }
            let last = p + 1 == parts[l].len();
            let next = if !last {
                reference(l, p + 1).into_iter().collect()
            } else {
                lane.next.iter().filter_map(|&n| reference(n, 0)).collect()
            };
            out.entry(*id).or_default().push(LanePiece {
                lane: l as u32,
                piece: p as u16,
                kind: lane.kind,
                road: lane.road as u32,
                speed_limit_kmh: lane.speed_kmh,
                width_cm: (lane.width * 100.0).round() as u16,
                junction: lane
                    .junction
                    .filter(|_| last || lane.kind == LaneKind::Connector)
                    .unwrap_or(NO_JUNCTION),
                control: if last {
                    lane.control
                } else {
                    LaneControl::Free
                },
                passing: lane.passing[*range.start()..*range.end()].to_vec(),
                points: lane.points[range.clone()]
                    .iter()
                    .map(|&p| QPoint::from_world(p, id.origin()))
                    .collect(),
                next,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traffic_keeps_left() {
        // Two-way, two lanes of 3.5 m: with the stations on the left half.
        assert_eq!(lateral(0, 2, 0, 1, 3.5), -1.75);
        assert_eq!(lateral(0, 2, 0, -1, 3.5), 1.75);
        // Four lanes: lane 1 is the outer one.
        assert_eq!(lateral(1, 4, 0, 1, 7.0), -5.25);
        // One-way: lane 0 is the fast lane on the right.
        assert_eq!(lateral(0, 2, 1, 1, 3.5), 1.75);
        assert_eq!(lateral(1, 2, 1, 1, 3.5), -1.75);
        // Roads for one car at a time: left as far as the edge allows, and in
        // the middle where there is no room at all.
        assert_eq!(lateral(0, 1, 0, 1, 2.25), -1.0);
        assert_eq!(lateral(0, 1, 0, -1, 1.5), 0.25);
        assert_eq!(lateral(0, 1, 0, -1, 1.25), 0.0);
    }
}
