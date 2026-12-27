//! Lane graph for left-hand traffic.

use crate::angle_between;
use crate::network::{Network, WayAttrs};
use crate::road::{Merge, Nearest, Road};
use geo::{ChunkId, Island, WorldPos};
use glam::DVec2;
use map_format::{LaneControl, LaneKind, LanePiece, LaneRef, NO_JUNCTION, QPoint};
use std::collections::{BTreeMap, BTreeSet};

const JUNCTION_SPEED_KMH: u8 = 25;
/// Stations on each side of a change in lane count over which lanes shift.
const TAPER: usize = 6;
/// From the middle of a car to the edge of a road that is one lane wide.
const EDGE_CLEARANCE: f64 = 1.25;

/// Two junctions with fewer intervals than this between them work as one.
const LEAST_STRETCH: usize = 3;
/// Nobody turns back into a lane closer than this, in metres.
const TIGHTEST_TURN: f64 = 7.0;
/// Nobody turns into a road that leads nearly back with a smaller radius.
const TIGHTEST_BACK: f64 = 3.8;
/// Rank of a way through a junction that is sharper than that, or a detour.
const SHARP: u8 = 2;
/// The lanes of a ring end this many stations before and after its seam.
const SEAM: usize = 2;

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

/// Junctions whose mouths overlap or nearly touch, as each node and the one
/// that stands for its group.
pub fn cluster_junctions(net: &Network, roads: &[Road]) -> BTreeMap<i64, i64> {
    let mut leader: BTreeMap<i64, i64> = net.junctions.keys().map(|&n| (n, n)).collect();
    fn find(leader: &BTreeMap<i64, i64>, mut n: i64) -> i64 {
        while leader[&n] != n {
            n = leader[&n];
        }
        n
    }
    for road in roads {
        let ends = [0, 1].map(|e| road.ends[e].map(|n| ([road.drawn[e]; 2], n)));
        let passes = road.passes.iter();
        let mut mouths: Vec<([usize; 2], i64)> = passes
            .map(|(&node, &at)| (road.mouth_around(at), node))
            .chain(ends.into_iter().flatten())
            .collect();
        mouths.sort_unstable();
        let Some(&(mut before, mut node)) = mouths.first() else {
            continue;
        };
        for &(mouth, other) in &mouths[1..] {
            if mouth[0] < before[1] + LEAST_STRETCH {
                let (a, b) = (find(&leader, node), find(&leader, other));
                leader.insert(a.max(b), a.min(b));
            }
            if mouth[1] >= before[1] {
                (before, node) = (mouth, other);
            }
        }
    }
    leader.keys().map(|&n| (n, find(&leader, n))).collect()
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
pub(crate) fn direction(road: &Road, interval: usize, attrs: &[WayAttrs]) -> i8 {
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

/// `clusters` as from [`cluster_junctions`].
pub fn build_lanes(net: &Network, roads: &[Road], clusters: &BTreeMap<i64, i64>) -> Vec<Lane> {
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
                road.attrs(i, &net.attrs).toll,
            )
        };
        let mut breaks: Vec<Break> = road
            .passes
            .iter()
            .map(|(node, &at)| Break::junction(road, clusters[node], at))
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
        let mut start = road.drawn[0];
        let mut stop = road.drawn[1];
        // Between such a change and a junction at the end of the road no lane may
        // fit. Then the next one reaches the junction, where traffic goes its way.
        let mut end_ways = [0i8; 2];
        breaks.retain(|b| {
            let Joint::Change(_, i) = b.joint else {
                return true;
            };
            let near = [
                !road.closed && b.low <= start,
                !road.closed && b.high >= stop,
            ];
            for end in (0..2).filter(|&end| near[end]) {
                if end_ways[end] == 0 {
                    end_ways[end] = direction(road, i - 1 + end, &net.attrs);
                }
            }
            !(0..2).any(|end| near[end] && road.ends[end].is_some())
        });
        breaks.sort_by_key(|b| b.low);

        let mut before = road.ends[0].map(|n| (Joint::Junction(clusters[&n]), 2));
        let mut end = road.ends[1].map(|n| (Joint::Junction(clusters[&n]), 3));
        if road.closed {
            (start, stop) = (start + SEAM, stop - SEAM);
            let seam = Joint::Change(r, usize::MAX);
            (before, end) = (Some((seam, 1)), Some((seam, 0)));
            // Next to a junction there is no lane that could reach the seam.
            if let Some(b) = breaks.iter().find(|b| b.high >= stop) {
                before = Some((b.joint, 1));
            }
            if let Some(b) = breaks.iter().find(|b| b.low <= start) {
                end = Some((b.joint, 0));
            }
        }
        let stops = breaks
            .iter()
            .map(|b| (b.low, b.high, Some((b.joint, 0)), Some((b.joint, 1))))
            .chain([(stop, stop, end, None)]);
        for (low, high, after, following) in stops {
            let joint = |side: Option<(Joint, u8)>| side.map(|s| s.0);
            let inside = joint(before).is_some()
                && joint(before) == joint(after)
                && low < start + LEAST_STRETCH;
            if low > start && !inside {
                let (count, oneway, _) = shape((start + low) / 2);
                for dir in [1i8, -1] {
                    if oneway != 0 && oneway != dir {
                        continue;
                    }
                    let per_direction = match (oneway, count) {
                        (0, c) => usize::from(c / 2).max(1),
                        (_, c) => usize::from(c),
                    };
                    let open = |side: Option<(Joint, u8)>| {
                        side.filter(|&(_, arm)| {
                            arm < 2 || [0, dir].contains(&end_ways[usize::from(arm) - 2])
                        })
                    };
                    let (from, to) = (open(before), open(after));
                    let mut group = Group {
                        lanes: Vec::new(),
                        from: if dir > 0 { from } else { to },
                        to: if dir > 0 { to } else { from },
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
            start = high.max(start);
            before = following;
        }
    }

    // Who meets at each joint, in the order of the groups.
    let mut joints: BTreeMap<Joint, Vec<&Group>> = BTreeMap::new();
    for g in &groups {
        let ends: BTreeSet<Joint> = [g.from, g.to].into_iter().flatten().map(|e| e.0).collect();
        for joint in ends {
            joints.entry(joint).or_default().push(g);
        }
    }
    let inner = InnerRoads::new(net, roads, clusters);
    let single = |l: &Lane, station: usize| {
        let road = &roads[l.road];
        let i = station.min(road.intervals.len() - 1);
        direction(road, i, &net.attrs) != 0
    };
    // Lanes that a connector leads to stay where they are.
    let mut reached: BTreeSet<usize> = BTreeSet::new();
    for (joint, groups) in joints {
        let at = |side: Option<(Joint, u8)>| side.filter(|s| s.0 == joint).map(|s| s.1);
        let mut connectors: Vec<(usize, Lane)> = Vec::new();
        let mut choices: Vec<(&Group, Vec<(u8, &Group)>)> = Vec::new();
        for a in &groups {
            let Some(arm_in) = at(a.to) else { continue };
            let from = &lanes[a.lanes[0]];
            // From best to worst: 0 is a normal way on, 1 turns back along the
            // other carriageway, 2 is too sharp or leaves the junction in between,
            // 3 is against a one-way street.
            let rank = |b: &Group| {
                let arm_out = at(b.from)?;
                let to = &lanes[b.lanes[0]];
                if from.road == to.road && arm_in == arm_out {
                    return None;
                }
                if matches!(joint, Joint::Junction(_)) {
                    match inner.way(from, to) {
                        None => return Some(3),
                        // Those lanes lead there.
                        Some((_, true)) => return Some(SHARP),
                        Some(_) => {}
                    }
                }
                let turn = heading(&from.points, true).dot(heading(&to.points, false));
                let back =
                    turn < -0.8 && single(from, from.stations[1]) && single(to, to.stations[0]);
                let across = to.points[0].plane() - from.points[from.points.len() - 1].plane();
                // The radius of a turn that starts and ends there.
                let aside = heading(&from.points, true).perp_dot(across).abs();
                let room = aside / (1.0 - turn);
                let across = across.length();
                match back {
                    true => (across > TIGHTEST_TURN).then_some(1),
                    // Between roads at a sharp angle nobody gets around in one go.
                    false if turn < -0.6 && room < TIGHTEST_BACK => Some(SHARP),
                    false => Some(0),
                }
            };
            choices.push((
                a,
                groups.iter().filter_map(|&b| Some((rank(b)?, b))).collect(),
            ));
        }
        // What nobody gets into but around a sharp turn keeps that.
        let best = |ranked: &[(u8, &Group)]| ranked.iter().map(|r| r.0).min();
        let entered: BTreeSet<usize> = choices
            .iter()
            .flat_map(|(_, ranked)| {
                let best = best(ranked);
                let ways = ranked.iter().filter(move |r| Some(r.0) == best);
                ways.map(|r| r.1.lanes[0])
            })
            .collect();
        for (a, ranked) in choices {
            let from = &lanes[a.lanes[0]];
            let best = best(&ranked);
            let exits = ranked.into_iter().filter(|r| {
                Some(r.0) == best || (r.0 == SHARP && !entered.contains(&r.1.lanes[0]))
            });
            let mut ways = Vec::new();
            let mut moves = Vec::new();
            for (_, b) in exits {
                let to = &lanes[b.lanes[0]];
                // Does the main road itself lead into `b` or on from `a`?
                let beside = merge_between(roads, from, to).filter(|&(_, joins, _)| {
                    let main = if joins { to } else { from };
                    let same_way = |g: &Group, at_end: bool| {
                        let l = &lanes[g.lanes[0]];
                        let way = |l: &Lane| l.stations[1] > l.stations[0];
                        l.road == main.road
                            && way(l) == way(main)
                            && at(if at_end { g.to } else { g.from }).is_some()
                    };
                    groups.iter().any(|g| same_way(g, joins))
                });
                let pairs = match beside {
                    Some((merge, joins, _)) => {
                        let main = if joins { to } else { from };
                        let forward = main.stations[1] > main.stations[0];
                        let on_right = (merge.side > 0.0) == forward;
                        ramp_pairs(a, b, joins, on_right)
                    }
                    None => lane_pairs(a, b, &lanes),
                };
                if beside.is_none() {
                    // Of a lane that splits or takes in another, only the other
                    // ends can move.
                    let sooner = a.lanes.len() > b.lanes.len();
                    for (k, &(x, y)) in pairs.iter().enumerate() {
                        let (lane, at_end) = if sooner { (x, true) } else { (y, false) };
                        if let Some(by) = too_sudden(&lanes[x], &lanes[y]) {
                            moves.push((lane, at_end, by, k));
                        }
                    }
                }
                ways.extend(pairs);
            }
            moves.sort_by_key(|m| (m.0, m.3));
            moves.dedup_by_key(|m| m.0);
            for (lane, at_end, (by, length), _) in moves {
                let by = if at_end { by } else { -by };
                if at_end || !reached.contains(&lane) {
                    let road = &roads[lanes[lane].road];
                    let two_way = !single(&lanes[lane], lanes[lane].stations[0]);
                    move_over(&mut lanes[lane], road, two_way, at_end, (by, length));
                }
            }
            for (x, y) in ways {
                reached.insert(y);
                let mut connector = connect(roads, &inner, &lanes[x], &lanes[y], joint);
                connector.junction = number(joint);
                connector.next.push(y);
                connectors.push((x, connector));
            }
        }
        drop_kinked(&mut connectors);
        for (x, connector) in connectors {
            let id = lanes.len();
            lanes[x].next.push(id);
            lanes.push(connector);
        }
    }
    lanes
}

/// In a tight group of junctions some ways only exist on paper: they turn on the
/// spot. Leaves those out where both of their ends have another way.
fn drop_kinked(connectors: &mut Vec<(usize, Lane)>) {
    /// Cosine of the sharpest turn from one point to the next, 60 degrees.
    const SHARPEST: f64 = 0.5;
    let kinked = |lane: &Lane| {
        let steps = lane.points.windows(2);
        let steps = steps.map(|w| w[1].plane() - w[0].plane());
        let steps: Vec<DVec2> = steps
            .filter(|s| s.length() > 0.05)
            .map(DVec2::normalize)
            .collect();
        steps.windows(2).any(|w| w[0].dot(w[1]) < SHARPEST)
    };
    let kinks: Vec<bool> = connectors.iter().map(|(_, c)| kinked(c)).collect();
    let good = connectors.iter().zip(&kinks).filter(|(_, k)| !**k);
    let (from, to): (BTreeSet<usize>, BTreeSet<usize>) =
        good.map(|((x, c), _)| (*x, c.next[0])).unzip();
    let mut kinks = kinks.into_iter();
    connectors.retain(|(x, c)| {
        !kinks.next().unwrap_or(false) || !from.contains(x) || !to.contains(&c.next[0])
    });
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

/// Which lane may continue into which: turns use the lanes on their own side. A
/// road that goes on through a junction in a bend takes all its lanes along.
fn lane_pairs(a: &Group, b: &Group, lanes: &[Lane]) -> Vec<(usize, usize)> {
    let from = heading(&lanes[a.lanes[0]].points, true);
    let to = heading(&lanes[b.lanes[0]].points, false);
    let (na, nb) = (a.lanes.len(), b.lanes.len());
    let [x, y] = [&lanes[a.lanes[0]], &lanes[b.lanes[0]]];
    let forward = |l: &Lane| l.stations[1] > l.stations[0];
    let goes_on = x.road == y.road
        && forward(x) == forward(y)
        && (y.stations[0] >= x.stations[1]) == forward(x);
    if from.dot(to) > 0.8 || goes_on {
        return (0..na.max(nb))
            .map(|k| (a.lanes[k.min(na - 1)], b.lanes[k.min(nb - 1)]))
            .collect();
    }
    let left = from.perp_dot(to) > 0.0;
    let x = a.lanes[if left { na - 1 } else { 0 }];
    let mut near = b.lanes.clone();
    if left {
        near.reverse();
    }
    let mut y = near[0];
    // Who turns back takes the first lane that leaves room enough for that.
    if from.dot(to) < BACKWARD {
        let end = lanes[x].points[lanes[x].points.len() - 1].plane();
        let room = |&y: &usize| {
            let across = lanes[y].points[0].plane() - end;
            from.perp_dot(across).abs() / (1.0 - from.dot(to))
        };
        y = near
            .iter()
            .copied()
            .find(|y| room(y) >= TURNING_RADIUS)
            .unwrap_or(near[near.len() - 1]);
    }
    vec![(x, y)]
}

/// Where a road gets another lane, the others move aside. How far to the right
/// that still is outside the way between both lanes, and on how many metres it
/// takes place, if there it would be too sudden for their speed.
fn too_sudden(a: &Lane, b: &Lane) -> Option<(f64, f64)> {
    /// Metres along the road for a metre to the side: seconds at the speed of
    /// the lane, and at least.
    const SECONDS: f64 = 1.1;
    const LEAST: f64 = 8.0;
    const STRAIGHT: f64 = 0.97;
    /// Further to the side than a lane it is another way.
    const MOST: f64 = 4.5;
    let (from, to) = (heading(&a.points, true), heading(&b.points, false));
    if from.dot(to) < STRAIGHT {
        return None;
    }
    let way = b.points[0].plane() - a.points[a.points.len() - 1].plane();
    // Along a bend this is the direction of its chord.
    let ahead = (from + to).normalize();
    let aside = way.dot(DVec2::new(ahead.y, -ahead.x));
    let speed = f64::from(a.speed_kmh.min(b.speed_kmh)) / 3.6;
    let needed = aside.abs() * (SECONDS * speed).max(LEAST);
    let there = way.dot(ahead).max(0.0);
    ((0.3..MOST).contains(&aside.abs()) && needed > there + 1.0)
        .then(|| (aside * (1.0 - there / needed), needed - there))
}

/// Moves one end of a lane to its right, less and less over `length` metres,
/// but not off the road or, on a road for both directions, across its middle.
fn move_over(lane: &mut Lane, road: &Road, two_way: bool, at_end: bool, move_by: (f64, f64)) {
    let (by, length) = move_by;
    let last = lane.points.len() - 1;
    let whole: f64 = lane
        .points
        .windows(2)
        .map(|w| w[0].plane().distance(w[1].plane()))
        .sum();
    let length = length.min(whole);
    let [from, to] = lane.stations;
    let before: Vec<DVec2> = lane.points.iter().map(|p| p.plane()).collect();
    let mut along = 0.0;
    for n in 0..=last {
        let i = if at_end { last - n } else { n };
        if n > 0 {
            let next = if at_end { i + 1 } else { i - 1 };
            along += before[i].distance(before[next]);
        }
        if along >= length {
            break;
        }
        let t = 1.0 - along / length;
        let ahead = (before[(i + 1).min(last)] - before[i.saturating_sub(1)]).normalize();
        let p = before[i] + DVec2::new(ahead.y, -ahead.x) * by * t * t * (3.0 - 2.0 * t);
        // A road may come close to itself again.
        let station = if to > from { from + i } else { from - i };
        let window = station.saturating_sub(4)..(station + 4).min(road.intervals.len());
        let mut n = road.nearest_in(window, p);
        let s = road.at(n.interval, n.t);
        let most = (s.half_width - EDGE_CLEARANCE).max(0.0);
        n.lateral = n.lateral.clamp(-most, most);
        if two_way {
            let side = road.nearest_on(n.interval, before[i]).lateral;
            let least = side.abs().min(lane.width / 2.0);
            n.lateral = side.signum() * (n.lateral * side.signum()).max(least);
        }
        n.distance = n.lateral.abs();
        let p = s.offset(n.lateral);
        lane.points[i] = WorldPos::new(p.x, p.y, road.surface(&n));
    }
}

/// Stations between the place where two pavements part and the end of a lane.
const END_SLACK: usize = 20;

/// If one lane belongs to a road that joins the road of the other one at a
/// small angle: how, whether it leads into that road, and where the outer edges
/// of both pavements meet.
fn merge_between(roads: &[Road], from: &Lane, to: &Lane) -> Option<(Merge, bool, DVec2)> {
    let merge = |l: &Lane, at: usize| {
        let road = &roads[l.road];
        let left = road.intervals.len() - at;
        let end = usize::from(left < at);
        let merge = road.merges[end]?;
        // The road may also touch the other one far from its end.
        let edge = road.stations[road.from_end(end, merge.opens)].pos;
        (left.min(at) <= merge.parts + END_SLACK).then_some((merge, edge))
    };
    let into = merge(from, from.stations[1]);
    let off = merge(to, to.stations[0]);
    let same_way = heading(&from.points, true).dot(heading(&to.points, false)) > 0.8;
    match (into, off) {
        _ if !same_way => None,
        (Some((m, edge)), _) if m.main == to.road => Some((m, true, edge)),
        (_, Some((m, edge))) if m.main == from.road => Some((m, false, edge)),
        _ => None,
    }
}

/// A ramp uses the lanes on its own side of the main road.
fn ramp_pairs(a: &Group, b: &Group, joins: bool, on_right: bool) -> Vec<(usize, usize)> {
    let pick = |g: &Group, k: usize| {
        let k = k.min(g.lanes.len() - 1);
        g.lanes[if on_right { k } else { g.lanes.len() - 1 - k }]
    };
    let count = if joins { a.lanes.len() } else { b.lanes.len() };
    (0..count).map(|k| (pick(a, k), pick(b, k))).collect()
}

/// Metres along the road for a metre to the side, at least.
const GENTLE: f64 = 5.0;

/// Way along the main road from one lane into the next, moving over gently.
/// Between a ramp and the place `edge`, where its pavement has become one with
/// that of the road, and nowhere else is there room for that. The flag says
/// whether the ramp leads into the road.
fn along_road(
    road: &Road,
    window: std::ops::Range<usize>,
    a: &Lane,
    b: &Lane,
    ramp: Option<(bool, DVec2)>,
    arm: Option<(&Road, usize, Merge)>,
) -> Option<Vec<WorldPos>> {
    let start = *a.points.last()?;
    let stop = b.points[0];
    // Beside this part of the road, or it leads somewhere else first.
    let beside = |p: WorldPos| {
        let n = road.nearest_in(window.clone(), p.plane());
        let s = road.at(n.interval, n.t);
        let same = s.offset(n.lateral).distance(p.plane()) < 1.0;
        same.then_some((s.along, n.lateral))
    };
    let (from, to) = (beside(start)?, beside(stop)?);
    let sense = (to.0 - from.0).signum();
    let forward = |along: f64| {
        let (i, t) = road.locate(along);
        road.at(i, t).forward() * sense
    };
    if (to.0 - from.0).abs() < 4.0
        || forward(from.0).dot(heading(&a.points, true)) < 0.8
        || forward(to.0).dot(heading(&b.points, false)) < 0.8
    {
        return None;
    }
    let count = ((to.0 - from.0).abs() / 2.0).ceil().max(4.0) as usize;
    // Parts of the way on which it moves over.
    let whole = (to.0 - from.0).abs();
    let shortest = (GENTLE * (to.1 - from.1).abs()).min(whole);
    let moves = match ramp {
        None => 0.0..1.0,
        Some((joins, edge)) => {
            let n = road.nearest_in(window.clone(), edge);
            let met = (road.at(n.interval, n.t).along - from.0) * sense;
            if joins {
                0.0..met.clamp(shortest, whole) / whole
            } else {
                met.clamp(0.0, whole - shortest) / whole..1.0
            }
        }
    };
    let inner = (1..count).map(|k| {
        let t = k as f64 / count as f64;
        let (interval, t_in) = road.locate(from.0 + (to.0 - from.0) * t);
        let t = ((t - moves.start) / (moves.end - moves.start).max(1e-9)).clamp(0.0, 1.0);
        let mut lateral = from.1 + (to.1 - from.1) * t * t * (3.0 - 2.0 * t);
        // Outside the main road only the ramp is paved.
        if let Some((arm, end, merge)) = arm {
            let s = road.at(interval, t_in);
            let own = (0..arm.intervals.len()).skip(match end {
                0 => 0,
                _ => arm.intervals.len().saturating_sub(merge.parts + END_SLACK),
            });
            let near = own
                .take(merge.parts + END_SLACK)
                .map(|i| arm.nearest_on(i, s.offset(lateral)))
                .min_by(|a, b| a.distance.total_cmp(&b.distance));
            if let Some(n) = near {
                let o = arm.at(n.interval, n.t);
                let outward = (o.right * merge.side).dot(s.right).signum();
                let edge = o.offset(outward * (o.half_width - EDGE_CLEARANCE));
                let edge = (edge - s.pos).dot(s.right) * merge.side;
                let most = edge.max(s.half_width - EDGE_CLEARANCE);
                lateral = (lateral * merge.side).min(most) * merge.side;
            }
        }
        let p = road.at(interval, t_in).offset(lateral);
        let up = road.surface(&Nearest {
            interval,
            t: t_in,
            lateral,
            distance: lateral.abs(),
        });
        WorldPos::new(p.x, p.y, up)
    });
    Some([start].into_iter().chain(inner).chain([stop]).collect())
}

fn connect(roads: &[Road], inner: &InnerRoads, a: &Lane, b: &Lane, joint: Joint) -> Lane {
    let merge = merge_between(roads, a, b);
    let ramp = merge.map(|(_, joins, edge)| (joins, edge));
    let (main, mut stations) = match merge {
        _ if a.road == b.road => (a.road, vec![a.stations[1], b.stations[0]]),
        Some((m, true, _)) => (
            b.road,
            vec![
                b.stations[0],
                m.joint,
                m.joint + m.parts,
                m.joint.saturating_sub(m.parts),
            ],
        ),
        Some((m, false, _)) => (
            a.road,
            vec![
                a.stations[1],
                m.joint,
                m.joint + m.parts,
                m.joint.saturating_sub(m.parts),
            ],
        ),
        None => (a.road, Vec::new()),
    };
    stations.sort_unstable();
    let points = match (stations.first(), stations.last()) {
        (Some(&low), Some(&high)) if joint != Joint::Change(main, usize::MAX) => {
            let road = &roads[main];
            let window = low.saturating_sub(3)..(high + 3).min(road.intervals.len());
            let arm = merge.map(|(m, joins, _)| {
                let lane = if joins { a } else { b };
                let arm = &roads[lane.road];
                let same = arm.merges[1].is_some_and(|x| x.joint == m.joint && x.main == m.main);
                (arm, usize::from(same), m)
            });
            along_road(road, window, a, b, ramp, arm)
        }
        _ => None,
    }
    .unwrap_or_else(|| match joint {
        Joint::Junction(_) => through(&inner.way(a, b).unwrap_or_default().0, a, b),
        Joint::Change(..) => through(&[], a, b),
    });
    let points = round_off(points);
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
        passing: vec![false; points.len() - 1],
        points,
    }
}

/// Connectors keep this far from the junction nodes they pass, in metres, to
/// have room for the turn.
const TURN_ROOM: f64 = 12.0;
/// No guide is closer than this to the ends of a connector, in metres.
const MOVE_OVER: f64 = 10.0;
/// Metres between the places on a road that a connector passes.
const GUIDE_STEP: f64 = 8.0;

/// The stretches of road inside junctions that work as one. They are too short
/// for lanes of their own, but the way from one side to the other follows them.
struct InnerRoads<'a> {
    roads: &'a [Road],
    attrs: &'a [WayAttrs],
    /// Junction nodes on each road with their stations, in order.
    stops: Vec<Vec<(usize, i64)>>,
    /// From each node: the next node, the road, and the stations of both.
    legs: BTreeMap<i64, Vec<(i64, Leg)>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Leg {
    road: usize,
    from: usize,
    to: usize,
    /// It is long enough for lanes of its own.
    has_lanes: bool,
}

impl<'a> InnerRoads<'a> {
    fn new(net: &'a Network, roads: &'a [Road], clusters: &BTreeMap<i64, i64>) -> Self {
        let mut inner = Self {
            roads,
            attrs: &net.attrs,
            stops: Vec::new(),
            legs: BTreeMap::new(),
        };
        for (r, road) in roads.iter().enumerate() {
            let last = road.stations.len() - 1;
            let ends = [(0, road.ends[0]), (last, road.ends[1])];
            let mut stops: Vec<(usize, i64)> = road
                .passes
                .iter()
                .map(|(&node, &at)| (at, node))
                .chain(ends.into_iter().filter_map(|(at, n)| Some((at, n?))))
                .collect();
            stops.sort_unstable();
            // A ring goes on where its ends meet.
            let seam = -1 - (r as i64) - (1 << 60);
            let mut all = stops.clone();
            if let (true, Some(first), Some(end)) = (road.closed, stops.first(), stops.last())
                && clusters[&first.1] == clusters[&end.1]
            {
                all.insert(0, (0, seam));
                all.push((last, seam));
            }
            for w in all.windows(2) {
                let [(a, from), (b, to)] = [w[0], w[1]];
                let cluster = |n: i64| clusters.get(&n);
                let apart = from != seam && to != seam && cluster(from) != cluster(to);
                if a == b || apart {
                    continue;
                }
                // Where the mouths at both ends leave off.
                let high = match a {
                    _ if from == seam => SEAM,
                    0 => road.drawn[0],
                    _ => road.mouth_around(a)[1],
                };
                let low = match b {
                    _ if to == seam => last - SEAM,
                    _ if b == last => road.drawn[1],
                    _ => road.mouth_around(b)[0],
                };
                let has_lanes = low >= high + LEAST_STRETCH;
                let ways: Vec<i8> = (a..b).map(|i| direction(road, i, &net.attrs)).collect();
                let mut add = |from, to, leg| {
                    inner.legs.entry(from).or_default().push((to, leg));
                };
                if ways.iter().all(|&w| w >= 0) {
                    let leg = Leg {
                        road: r,
                        from: a,
                        to: b,
                        has_lanes,
                    };
                    add(from, to, leg);
                }
                if ways.iter().all(|&w| w <= 0) {
                    let leg = Leg {
                        road: r,
                        from: b,
                        to: a,
                        has_lanes,
                    };
                    add(to, from, leg);
                }
            }
            inner.stops.push(stops);
        }
        inner
    }

    fn length(&self, leg: &Leg) -> f64 {
        let s = &self.roads[leg.road].stations;
        (s[leg.to].along - s[leg.from].along).abs()
    }

    /// Places to pass on the way from the end of `a` to the start of `b`, and
    /// the direction there. Nothing if one-way roads make that impossible. The
    /// flag says whether it follows a road that has lanes of its own.
    fn way(&self, a: &Lane, b: &Lane) -> Option<(Vec<(WorldPos, DVec2)>, bool)> {
        let with = |l: &Lane| l.stations[1] > l.stations[0];
        let ahead = |l: &Lane, station: usize, on: bool| {
            let stops = &self.stops[l.road];
            let closed = self.roads[l.road].closed;
            if with(l) == on {
                let next = stops.iter().find(|s| s.0 >= station);
                next.or(stops.first().filter(|_| closed))
            } else {
                let next = stops.iter().rfind(|s| s.0 <= station);
                next.or(stops.last().filter(|_| closed))
            }
        };
        let &(first, start) = ahead(a, a.stations[1], true)?;
        let &(last, goal) = ahead(b, b.stations[0], false)?;
        let legs = self.shortest(start, goal)?;
        let turn = heading(&a.points, true).perp_dot(heading(&b.points, false));
        // On a ring the way may lead past the place where its ends meet.
        let along = |l: &Lane, from: usize, to: usize| {
            let end = self.roads[l.road].stations.len() - 1;
            let leg = |from, to| Leg {
                road: l.road,
                from,
                to,
                has_lanes: false,
            };
            match (from == to || with(l) == (to > from), with(l)) {
                (true, _) => vec![leg(from, to)],
                (_, true) => vec![leg(from, end), leg(0, to)],
                (_, false) => vec![leg(from, 0), leg(end, to)],
            }
        };
        let lead = along(a, a.stations[1], first);
        let leave = along(b, last, b.stations[0]);
        let lead = lead
            .iter()
            .enumerate()
            .map(|(i, l)| (l, [false, i + 1 == lead.len()]));
        let leave = leave.iter().enumerate().map(|(i, l)| (l, [i == 0, false]));
        let inside = legs.iter().map(|l| (l, [true, true]));
        let all = lead.chain(inside).chain(leave);
        let guides = all.flat_map(|(leg, nodes)| self.guides(leg, nodes, turn < -0.5));
        // The lane of a guide may be another one, so there has to be room to
        // move over.
        let ends = [a.points[a.points.len() - 1], b.points[0]].map(|p| p.plane());
        let apart =
            |g: &(WorldPos, DVec2)| ends.iter().all(|e| e.distance(g.0.plane()) > MOVE_OVER);
        let around = legs.iter().any(|l| l.has_lanes);
        Some((guides.filter(apart).collect(), around))
    }

    /// Fewest metres from one node to another.
    fn shortest(&self, start: i64, goal: i64) -> Option<Vec<Leg>> {
        let mut open: Vec<(f64, i64, Vec<Leg>)> = vec![(0.0, start, Vec::new())];
        let mut done = BTreeSet::new();
        while let Some(i) = (0..open.len()).min_by(|&a, &b| {
            let key = |i: usize| (open[i].0, open[i].1);
            let (a, b) = (key(a), key(b));
            a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
        }) {
            let (length, node, path) = open.swap_remove(i);
            if node == goal {
                return Some(path);
            }
            if !done.insert(node) {
                continue;
            }
            for (next, leg) in self.legs.get(&node).into_iter().flatten() {
                let path = path.iter().copied().chain([*leg]).collect();
                open.push((length + self.length(leg), *next, path));
            }
        }
        None
    }

    /// Places in a lane along a leg, away from the nodes at its ends.
    fn guides(&self, leg: &Leg, nodes: [bool; 2], inner: bool) -> Vec<(WorldPos, DVec2)> {
        let road = &self.roads[leg.road];
        let whole = self.length(leg);
        let room = nodes.map(|n| if n { TURN_ROOM } else { GUIDE_STEP / 2.0 });
        let place = |i: usize| {
            let dir: i8 = if leg.to > leg.from { 1 } else { -1 };
            let interval = i.min(road.intervals.len() - 1);
            let count = road.attrs(interval, self.attrs).lanes;
            let oneway = direction(road, interval, self.attrs);
            let lanes = match oneway {
                0 => usize::from(count / 2).max(1),
                _ => usize::from(count),
            };
            let k = if inner { 0 } else { lanes - 1 };
            let way = road.stations[i].forward() * f64::from(dir);
            (lane_point(road, i, k, count, oneway, dir), way)
        };
        let walked = |i: usize| (road.stations[i].along - road.stations[leg.from].along).abs();
        let mut stations: Vec<usize> = (leg.from.min(leg.to)..=leg.from.max(leg.to)).collect();
        if leg.to < leg.from {
            stations.reverse();
        }
        let mut guides = Vec::new();
        let mut before = f64::NEG_INFINITY;
        for &i in &stations {
            let along = walked(i);
            let clear = along >= room[0] && whole - along >= room[1];
            if clear && along - before >= GUIDE_STEP {
                guides.push(place(i));
                before = along;
            }
        }
        // Between two nodes that are close together: halfway.
        if guides.is_empty() && nodes == [true, true] && whole >= GUIDE_STEP {
            let off = |i: usize| (walked(i) - whole / 2.0).abs();
            let middle = stations
                .into_iter()
                .min_by(|&a, &b| off(a).total_cmp(&off(b)));
            guides.extend(middle.map(place));
        }
        guides
    }
}

/// Smooth line from the end of one lane past some places to the start of
/// another.
fn through(guides: &[(WorldPos, DVec2)], a: &Lane, b: &Lane) -> Vec<WorldPos> {
    let start = *a.points.last().expect("lane has points");
    let mut points = vec![start];
    let mut from = (start, heading(&a.points, true));
    let end = (b.points[0], heading(&b.points, false));
    if guides.is_empty() && from.1.dot(end.1) < BACKWARD {
        return swing(from, end);
    }
    for &to in guides.iter().chain([&end]) {
        curve(from, to, &mut points);
        from = to;
    }
    points
}

/// Cosine of the angle from which on a turn leads back.
const BACKWARD: f64 = -0.6;
/// What a car can turn on, in metres.
const TURNING_RADIUS: f64 = 4.5;

/// The way around a corner so sharp that a driver first swings out into the road
/// and then comes back to the lane. No wider than a car needs.
fn swing(from: (WorldPos, DVec2), to: (WorldPos, DVec2)) -> Vec<WorldPos> {
    /// At most how far it swings out, in metres.
    const FURTHEST: f64 = 11.0;
    let tightest = |line: &[WorldPos]| {
        let bends = line.windows(3).map(|w| {
            let (u, v) = (w[1].plane() - w[0].plane(), w[2].plane() - w[1].plane());
            (u.length() + v.length()) / 2.0 / angle_between(u, v).abs().max(1e-9)
        });
        bends.fold(f64::INFINITY, f64::min)
    };
    let least = from.0.plane().distance(to.0.plane()) * HANDLE;
    let mut best: Option<(f64, Vec<WorldPos>)> = None;
    let mut handle = least;
    while handle <= FURTHEST.max(least) {
        let mut line = vec![from.0];
        curve_with(from, to, handle, &mut line);
        let radius = tightest(&line).min(TURNING_RADIUS);
        if best.as_ref().is_none_or(|b| radius > b.0) {
            best = Some((radius, line));
        }
        handle += 0.5;
    }
    best.expect("the first is always tried").1
}

/// Metres between the points of a line while it is made rounder.
const FINE: f64 = 1.0;
/// Cars can turn like this. Lines never move further than the second number
/// for it, or they would leave the pavement.
const ROUND: f64 = 6.5;
const ROUND_SHIFT: f64 = 1.8;

/// Makes the sharp corners of a line as round as there is room for. Its ends
/// keep their place and direction.
fn round_off(points: Vec<WorldPos>) -> Vec<WorldPos> {
    let radius = |a: DVec2, b: DVec2, c: DVec2| {
        let (u, v) = (b - a, c - b);
        (u.length() + v.length()) / 2.0 / angle_between(u, v).abs().max(1e-9)
    };
    let sharp = points
        .windows(3)
        .any(|w| radius(w[0].plane(), w[1].plane(), w[2].plane()) < ROUND);
    let mut along = vec![0.0];
    for w in points.windows(2) {
        along.push(along[along.len() - 1] + w[0].plane().distance(w[1].plane()));
    }
    let whole = along[along.len() - 1];
    let count = (whole / FINE).round() as usize;
    if !sharp || count < 5 {
        return points;
    }
    let at = |far: f64| {
        let i = along
            .partition_point(|&a| a <= far)
            .clamp(1, along.len() - 1);
        let t = (far - along[i - 1]) / (along[i] - along[i - 1]).max(1e-9);
        let (a, b) = (points[i - 1], points[i]);
        let mix = |x: f64, y: f64| x + (y - x) * t.clamp(0.0, 1.0);
        let up = mix(a.up, b.up);
        WorldPos::new(mix(a.east, b.east), mix(a.north, b.north), up)
    };
    let before: Vec<WorldPos> = (0..=count)
        .map(|k| at(whole * k as f64 / count as f64))
        .collect();
    let mut line: Vec<DVec2> = before.iter().map(|p| p.plane()).collect();
    // The points next to the ends say in which direction it leaves them.
    line[1] = line[0] + heading(&points, false) * (whole / count as f64);
    line[count - 1] = line[count] - heading(&points, true) * (whole / count as f64);
    let hold = |i: usize, place: DVec2| {
        let old = before[i].plane();
        old + (place - old).clamp_length_max(ROUND_SHIFT)
    };
    for round in 0..400 {
        // The first bend is that of the third point, not of the second.
        for [a, b, c] in [[0, 1, 2], [count, count - 1, count - 2]] {
            let r = radius(line[a], line[b], line[c]);
            if r < ROUND {
                let onward = line[b] * 2.0 - line[a];
                line[c] = hold(c, line[c].lerp(onward, 0.5 * (1.0 - r / ROUND)));
            }
        }
        for k in 2..count - 1 {
            let i = if round % 2 == 0 { k } else { count - k };
            let r = radius(line[i - 1], line[i], line[i + 1]);
            if r < ROUND {
                let middle = (line[i - 1] + line[i + 1]) / 2.0;
                let place = line[i].lerp(middle, 0.5 * (1.0 - r / ROUND));
                line[i] = hold(i, place);
            }
        }
    }
    let kept = (0..=count).filter(|&k| k % 2 == 0 || k == count);
    kept.map(|k| WorldPos::new(line[k].x, line[k].y, before[k].up))
        .collect()
}

/// How far a line keeps its direction at both ends, as a part of its length.
const HANDLE: f64 = 0.4;

/// Adds a smooth line between two places with a direction, without the first.
fn curve(from: (WorldPos, DVec2), to: (WorldPos, DVec2), points: &mut Vec<WorldPos>) {
    let handle = from.0.plane().distance(to.0.plane()) * HANDLE;
    curve_with(from, to, handle, points);
}

fn curve_with(
    (start, from): (WorldPos, DVec2),
    (stop, to): (WorldPos, DVec2),
    handle: f64,
    points: &mut Vec<WorldPos>,
) {
    let (p0, p3) = (start.plane(), stop.plane());
    let (p1, p2) = (p0 + from * handle, p3 - to * handle);
    let count = (p0.distance(p3) / 2.0).max(handle).ceil().max(4.0) as usize;
    points.extend((1..count).map(|i| {
        let t = i as f64 / count as f64;
        let s = 1.0 - t;
        let p =
            p0 * (s * s * s) + p1 * (3.0 * s * s * t) + p2 * (3.0 * s * t * t) + p3 * (t * t * t);
        WorldPos::new(p.x, p.y, start.up + (stop.up - start.up) * t)
    }));
    points.push(stop);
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

    /// Lanes of ways given as their nodes, whether they are one-way, and lanes.
    fn lanes_of(nodes: &[(i64, [f64; 2])], ways: &[(&[i64], &str, &str)]) -> Vec<Lane> {
        use crate::osm::{OsmData, Way};
        let projection = geo::Island::Java.projection();
        let mut osm = OsmData::default();
        for &(id, at) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::from(at)));
        }
        for (id, &(nodes, oneway, count)) in (1..).zip(ways) {
            let tags = [("highway", "primary"), ("oneway", oneway), ("lanes", count)];
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: tags.map(|(k, v)| (k.to_string(), v.to_string())).into(),
            });
        }
        let net = crate::network::build_network(
            &osm,
            &projection,
            &crate::config::RoadDefaults::load(None).unwrap(),
            &crate::config::Overrides::default(),
            &crate::network::Selection::default(),
        )
        .unwrap();
        let far = DVec2::splat(600.0);
        let field = crate::dem::HeightField::from_fn(-far, far, 0, |_| Some(5.0));
        let (roads, _) = crate::road::build_roads(&net, &field, &[]);
        build_lanes(&net, &roads, &cluster_junctions(&net, &roads))
    }

    /// A road splits into two carriageways, but one of them stays two-way at first,
    /// for too few metres to get a lane of its own. As east of Idi, on the road to Banda Aceh.
    #[test]
    fn a_road_that_splits_close_to_a_junction_leads_into_both_halves() {
        let nodes = [
            (1, [300.0, 0.0]),
            (2, [0.0, 0.0]),
            (3, [-12.0, 3.0]),
            (4, [-60.0, 14.0]),
            (5, [-400.0, 14.0]),
            (6, [-60.0, -10.0]),
            (7, [-400.0, -10.0]),
        ];
        // Westward traffic keeps to the south, on the left.
        for mirrored in [false, true] {
            let ways: [(&[i64], &str, &str); 4] = if mirrored {
                // The same from the other side, drawn against the traffic.
                [
                    (&[1, 2], "no", "2"),
                    (&[3, 2], "no", "2"),
                    (&[5, 4, 3], "yes", "2"),
                    (&[2, 6, 7], "yes", "2"),
                ]
            } else {
                [
                    (&[1, 2], "no", "2"),
                    (&[2, 3], "no", "2"),
                    (&[3, 4, 5], "yes", "2"),
                    (&[7, 6, 2], "yes", "2"),
                ]
            };
            let lanes = lanes_of(&nodes, &ways);
            let entered: BTreeSet<usize> = lanes.iter().flat_map(|l| l.next.clone()).collect();
            for (i, lane) in lanes.iter().enumerate() {
                let far_away = |p: &WorldPos| p.plane().length() > 250.0;
                let [first, last] = [&lane.points[0], &lane.points[lane.points.len() - 1]];
                assert!(far_away(last) || !lane.next.is_empty(), "ends at {last:?}");
                assert!(
                    far_away(first) || entered.contains(&i),
                    "starts at {first:?}"
                );
            }
        }
    }

    /// Three lanes become four: 1.75 m to the side, but not all at once.
    #[test]
    fn lanes_move_aside_gently_where_another_one_begins() {
        let nodes = [(1, [-300.0, 0.0]), (2, [0.0, 0.0]), (3, [300.0, 0.0])];
        let lanes = lanes_of(&nodes, &[(&[1, 2], "yes", "3"), (&[2, 3], "yes", "4")]);
        let connectors = lanes.iter().filter(|l| l.kind == LaneKind::Connector);
        assert_eq!(connectors.count(), 4);
        for a in lanes.iter().filter(|l| !l.next.is_empty()) {
            for &b in &a.next {
                let step = a.points[a.points.len() - 1]
                    .plane()
                    .distance(lanes[b].points[0].plane());
                assert!(step < 0.01, "a gap of {step:.2} m");
            }
        }
        for lane in &lanes {
            for w in lane.points.windows(2) {
                let way = w[1].plane() - w[0].plane();
                let slant = (way.y / way.x).abs();
                assert!(slant < 0.12, "{slant:.2} to the side near {:.0}", w[0].east);
            }
        }
    }

    /// A side road that meets a wide one-way road from ahead: who leaves it has
    /// to turn back, and takes a lane that is far enough away.
    #[test]
    fn who_turns_back_takes_a_lane_with_room_for_it() {
        let lane = |points: [(f64, f64); 2]| Lane {
            kind: LaneKind::Drive,
            road: 0,
            speed_kmh: 40,
            width: 3.0,
            points: points.map(|(x, y)| WorldPos::new(x, y, 0.0)).to_vec(),
            next: Vec::new(),
            junction: None,
            arm: 0,
            stations: [0, 1],
            control: LaneControl::Free,
            passing: vec![false],
        };
        // Westward, the outer lane last.
        let lanes = [
            lane([(-40.0, -14.0), (0.0, 0.0)]),
            lane([(0.0, 12.0), (-50.0, 12.0)]),
            lane([(0.0, 8.0), (-50.0, 8.0)]),
            lane([(0.0, 4.0), (-50.0, 4.0)]),
        ];
        let group = |lanes: &[usize]| Group {
            lanes: lanes.to_vec(),
            from: None,
            to: None,
        };
        let pairs = lane_pairs(&group(&[0]), &group(&[1, 2, 3]), &lanes);
        assert_eq!(pairs, [(0, 1)]);
        // A normal turn to the left stays in the outer lane.
        let side = lane([(-20.0, -40.0), (0.0, 0.0)]);
        let lanes = [side, lanes[1].clone(), lanes[2].clone(), lanes[3].clone()];
        let pairs = lane_pairs(&group(&[0]), &group(&[1, 2, 3]), &lanes);
        assert_eq!(pairs, [(0, 3)]);

        // Where the road itself goes on around a bend, no lane ends.
        let mut bend = [
            lane([(-40.0, 0.0), (0.0, 0.0)]),
            lane([(-40.0, 4.0), (0.0, 4.0)]),
            lane([(8.0, -5.0), (8.0, -50.0)]),
            lane([(12.0, -5.0), (12.0, -50.0)]),
        ];
        bend[2].stations = [1, 2];
        bend[3].stations = [1, 2];
        let pairs = lane_pairs(&group(&[0, 1]), &group(&[2, 3]), &bend);
        assert_eq!(pairs, [(0, 2), (1, 3)]);
        // Another road takes one lane of it.
        bend[2].road = 1;
        bend[3].road = 1;
        let pairs = lane_pairs(&group(&[0, 1]), &group(&[2, 3]), &bend);
        assert_eq!(pairs.len(), 1);

        let from = (WorldPos::new(0.0, 0.0, 0.0), DVec2::new(0.94, 0.34));
        let to = (WorldPos::new(0.0, 9.0, 0.0), DVec2::new(-1.0, 0.0));
        let radius = |line: &[WorldPos]| {
            let bends = line.windows(3).map(|w| {
                let (u, v) = (w[1].plane() - w[0].plane(), w[2].plane() - w[1].plane());
                (u.length() + v.length()) / 2.0 / angle_between(u, v).abs().max(1e-9)
            });
            bends.fold(f64::INFINITY, f64::min)
        };
        let mut plain = vec![from.0];
        curve(from, to, &mut plain);
        let wide = swing(from, to);
        assert!(radius(&wide) > 3.3, "{:.1} m", radius(&wide));
        assert!(radius(&wide) > radius(&plain) + 0.5);
    }

    #[test]
    fn ways_that_turn_on_the_spot_go_if_there_are_others() {
        let way = |to: usize, points: &[(f64, f64)]| Lane {
            kind: LaneKind::Connector,
            road: 0,
            speed_kmh: 25,
            width: 3.0,
            points: points
                .iter()
                .map(|&(x, y)| WorldPos::new(x, y, 0.0))
                .collect(),
            next: vec![to],
            junction: None,
            arm: 0,
            stations: [0; 2],
            control: LaneControl::Free,
            passing: vec![false; points.len() - 1],
        };
        let round = [(0.0, 0.0), (3.0, 0.0), (6.0, 1.0)];
        let kinked = [(0.0, 0.0), (3.0, 0.0), (1.0, 0.5)];
        let mut ways = vec![
            (1, way(7, &round)),
            (1, way(8, &kinked)),
            (2, way(8, &round)),
            // The only way to 9.
            (2, way(9, &kinked)),
        ];
        drop_kinked(&mut ways);
        let left: Vec<(usize, usize)> = ways.iter().map(|(x, c)| (*x, c.next[0])).collect();
        assert_eq!(left, [(1, 7), (2, 8), (2, 9)]);
    }
}
