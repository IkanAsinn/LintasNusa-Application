//! Pavement where a side road meets the edge of a through road.

use crate::lanes::Lane;
use crate::network::{Network, WayAttrs};
use crate::place::Index;
use crate::road::{Merge, Nearby, Opening, Road, RoadStation, near};
use glam::DVec2;
use map_format::{LaneKind, PatchPart, SHOULDER_DROP};
use std::collections::BTreeMap;

const ROWS: usize = 10;
const COLUMNS: usize = 8;
/// The patch reaches under the main road by this much, so no gap can open.
const OVERLAP: f64 = 0.4;
const SKIRT: f64 = 3.5;
/// Beside a road that lies this much lower or more, the side is only as deep
/// as that of a bridge. A longer one would stand in the lanes there.
const HANGS_OVER: f64 = 2.0;
const SHORT_SKIRT: f64 = 1.1;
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
    /// Only fills a gap between other pavements, see [`fill_gaps`]. The flag
    /// says whether it is part of a deck.
    filling: Option<bool>,
    /// Its heights are partly those of its neighbours, see [`agree`].
    evened: bool,
}

/// Builds every mouth and shortens the side roads to where their mouth begins.
pub fn build_mouths(net: &Network, roads: &mut [Road], corner_radius: f64) -> Vec<Mouth> {
    rest_on_main(net, roads);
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
    agree(&mut mouths);
    give_way(&mut mouths, roads);
    let nearby = Nearby::new(roads);
    mouths
        .iter_mut()
        .for_each(|m| clear_below(m, roads, &nearby));
    mouths
}

/// Shortens the sides of a mouth where another road passes below them.
fn clear_below(mouth: &mut Mouth, roads: &[Road], nearby: &Nearby) {
    /// Half a car next to the outer lane, and some room.
    const BESIDE: f64 = 1.5;
    /// Room for the tallest vehicle.
    const TALLEST: f64 = 4.5;
    for i in 1..mouth.vertices.len() {
        let [(above, top, a), (at, foot, b)] = [mouth.vertices[i - 1], mouth.vertices[i]];
        let is_foot = a == PatchPart::Skirt && b == PatchPart::Skirt && above == at;
        if !is_foot || top - foot <= SHORT_SKIRT {
            continue;
        }
        let below = nearby.around(at).any(|(r, k)| {
            let n = roads[r].nearest_on(k, at);
            let o = roads[r].at(k, n.t);
            let lower = top - roads[r].surface(&n);
            let in_the_way = lower >= HANGS_OVER && foot < roads[r].surface(&n) + TALLEST;
            n.distance < o.half_width + BESIDE && in_the_way
        });
        if below {
            mouth.vertices[i].1 = top - SHORT_SKIRT;
        }
    }
}

/// Intervals of a road that is no longer than a gap in a median.
const SHORT: usize = 12;

/// A very short road, such as a gap in a median, cannot be cut back to the edge
/// of the road it ends on. Lays what is left of it there on that pavement, also
/// where only one side of it still is on that, and leads back to its own height.
/// A gap in a median climbs evenly from one road to the other instead, and only
/// then others are laid on it.
fn rest_on_main(net: &Network, roads: &mut [Road]) {
    let short: Vec<bool> = roads
        .iter()
        .map(|r| r.stations.len() <= SHORT + 1)
        .collect();
    let rested = rest(net, roads, &|arm| short[arm]);
    for (arm, ends) in rested {
        let [Some(first), Some(last)] = ends else {
            continue;
        };
        let stations = &mut roads[arm].stations;
        let [first, last] = room_to_climb(stations, [first, last]);
        let (a, b) = (stations[first], stations[last]);
        for s in &mut stations[(first + 1).min(last)..last] {
            let t = (s.along - a.along) / (b.along - a.along);
            let mix = |a: f64, b: f64| a + (b - a) * t;
            s.up = mix(a.up, b.up);
            s.left_slope = mix(a.left_slope, b.left_slope);
            s.right_slope = mix(a.right_slope, b.right_slope);
        }
    }
    rest(net, roads, &|arm| !short[arm]);
}

/// Where both roads nearly touch there is no room between them to get from one
/// height to the other. Starts to climb on their pavement then, so that no step
/// is left that a car cannot take.
fn room_to_climb(stations: &[RoadStation], [mut first, mut last]: [usize; 2]) -> [usize; 2] {
    const STEEPEST: f64 = 0.2;
    let steep = |a: usize, b: usize| {
        let (a, b) = (&stations[a], &stations[b]);
        (b.up - a.up).abs() / (b.along - a.along).max(0.01)
    };
    let end = stations.len() - 1;
    while first < last && steep(first, last) > STEEPEST {
        let earlier = first.checked_sub(1).map(|f| steep(f, last));
        let later = (last < end).then(|| steep(first, last + 1));
        match (earlier, later) {
            (Some(e), l) if l.is_none_or(|l| e <= l) => first -= 1,
            (_, Some(_)) => last += 1,
            _ => break,
        }
    }
    [first, last]
}

/// Does that for some of the roads, and tells the last station on the pavement
/// at both of their ends.
fn rest(
    net: &Network,
    roads: &mut [Road],
    these: &dyn Fn(usize) -> bool,
) -> BTreeMap<usize, [Option<usize>; 2]> {
    /// More than this apart is another level.
    const LEVEL: f64 = 2.0;
    /// Metres along the road on which it comes back to its own height and slope.
    const BACK: f64 = 15.0;
    let mut rested: BTreeMap<usize, [Option<usize>; 2]> = BTreeMap::new();
    for (node, junction) in &net.junctions {
        let Some((main, _)) = junction.through else {
            continue;
        };
        for &(arm, end) in &junction.arms {
            if arm == main || !these(arm) || roads[arm].merges[end].is_some() {
                continue;
            }
            let joint = roads[main].passes[node];
            let last = roads[arm].stations.len() - 1;
            if last <= SHORT {
                end_at_edge(roads, main, joint, arm, end);
            }
            // How much the last station on the pavement moved up, where, and how
            // it leans now.
            let mut moved = None;
            for k in 0..=last {
                let i = roads[arm].from_end(end, k);
                let s = &roads[arm].stations[i];
                let up = |p: DVec2| {
                    let n = roads[main].nearest_in(near(&roads[main], joint, k), p);
                    let inside = n.distance < roads[main].half_width(&n);
                    (inside, roads[main].surface(&n))
                };
                let (inside, middle) = up(s.pos);
                let sides = [-1.0, 1.0].map(|side| up(s.offset(side * s.half_width)));
                let touches =
                    (sides[0].0 || sides[1].0) && (middle - s.up).abs() < LEVEL && 2 * k <= last;
                if !inside && !touches {
                    break;
                }
                let slopes = sides.map(|side| (side.1 - middle) / s.half_width);
                let s = &mut roads[arm].stations[i];
                moved = Some((k, middle - s.up, slopes));
                s.up = middle;
                [s.left_slope, s.right_slope] = slopes;
            }
            let Some((from, by, plane)) = moved else {
                continue;
            };
            rested.entry(arm).or_default()[end] = Some(roads[arm].from_end(end, from));
            let along = |k: usize| roads[arm].stations[roads[arm].from_end(end, k)].along;
            // The other half belongs to the other end.
            let room = (along(last / 2) - along(from)).abs().min(BACK);
            let shifts: Vec<(usize, f64)> = (from + 1..=last / 2)
                .map(|k| (k, (along(k) - along(from)).abs() / room))
                .take_while(|&(_, t)| t < 1.0)
                .map(|(k, t)| (roads[arm].from_end(end, k), ease(1.0 - t)))
                .collect();
            for (i, share) in shifts {
                let s = &mut roads[arm].stations[i];
                s.up += by * share;
                s.left_slope += (plane[0] - s.left_slope) * share;
                s.right_slope += (plane[1] - s.right_slope) * share;
            }
        }
    }
    rested
}

/// Moves the last station of `arm` on the pavement of the main road to the edge
/// of that, so that it climbs beside the road and not on it.
fn end_at_edge(roads: &mut [Road], main: usize, joint: usize, arm: usize, end: usize) {
    let (m, a) = (&roads[main], &roads[arm]);
    let half = (a.stations.len() - 1) / 2;
    let at = |k: usize| &a.stations[a.from_end(end, k)];
    let inside = |k: usize, p: DVec2| {
        let n = m.nearest_in(near(m, joint, k), p);
        n.distance < m.half_width(&n)
    };
    let Some(out) = (0..=half).find(|&k| !inside(k, at(k).pos)) else {
        return;
    };
    if out < 2 {
        return;
    }
    let (from, to) = (at(out - 1), at(out));
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let t = (low + high) / 2.0;
        if inside(out, from.pos.lerp(to.pos, t)) {
            low = t;
        } else {
            high = t;
        }
    }
    // Never so close to the next one that there is no interval left.
    let t = low.min(0.8);
    let pos = from.pos.lerp(to.pos, t);
    let along = from.along + (to.along - from.along) * t;
    let i = a.from_end(end, out - 1);
    let s = &mut roads[arm].stations[i];
    (s.pos, s.along) = (pos, along);
}

/// Beside narrow medians the pavement of a mouth may reach into a road that
/// passes the junction, and stick out of its asphalt. Lays it just below that.
/// Where it is the other way round and another road covers a part of the mouth,
/// rises to that road before it, so that there is no kerb across the way.
fn give_way(mouths: &mut [Mouth], roads: &[Road]) {
    /// More than this apart is another level.
    const LEVEL: f64 = 2.0;
    const HIGHEST_KERB: f64 = 1.2;
    const BELOW: f64 = 0.02;
    /// Closer than this to the edge of the road, it only touches that.
    const EDGE: f64 = 0.05;
    /// How far before the other road the pavement begins to rise, and on how
    /// many metres it comes back to the height at its own edges.
    const RISE: f64 = 6.0;
    const OWN: f64 = 3.0;
    let nearby = Nearby::new(roads);
    for mouth in mouths {
        let mut evened = false;
        let main = &roads[mouth.main];
        for v in &mut mouth.vertices {
            // Distance to the edge of a road, less than nothing on it.
            let place = |(r, k): (usize, usize)| {
                let n = roads[r].nearest_on(k, v.0);
                let beside = n.distance - roads[r].half_width(&n);
                (beside, n.distance, roads[r].surface(&n) - BELOW)
            };
            let others = nearby.around(v.0);
            // At a small angle a mouth also reaches back over its own side road,
            // past where that begins.
            let behind = (v.0 - mouth.stop).dot(mouth.out) > EDGE;
            let others = others.filter(|&(r, k)| {
                (r != mouth.arm || (behind && !mouth.merge)) && roads[r].is_drawn(k)
            });
            let near = others.map(|n| (n.0, place(n)));
            let near: Vec<(usize, (f64, f64, f64))> = near.filter(|n| n.1.0 < RISE).collect();
            let on = near.iter().filter(|n| n.1.0 < -EDGE);
            let on = on.min_by(|a, b| a.1.1.total_cmp(&b.1.1));
            if let Some(&(_, (.., up))) = on
                && (0.05..LEVEL).contains(&(v.1 - up))
            {
                v.1 = up;
                evened = true;
                continue;
            }
            if mouth.merge {
                continue;
            }
            let from_main = main.nearest_in(mouth.main_intervals.clone(), v.0);
            let from_main = from_main.distance - main.half_width(&from_main);
            let from_stop = (mouth.stop - v.0).dot(mouth.out);
            let own = (from_main.min(from_stop) / OWN).clamp(0.0, 1.0);
            let rise = near
                .iter()
                .filter(|n| n.0 != mouth.main && n.0 != mouth.arm);
            let rise = rise.map(|n| {
                let (beside, _, up) = n.1;
                let step = up - v.1;
                if (0.05..HIGHEST_KERB).contains(&step) {
                    step * ease(1.0 - (beside / RISE).clamp(0.0, 1.0))
                } else {
                    0.0
                }
            });
            let rise = own * rise.fold(0.0, f64::max);
            if rise > 0.01 {
                v.1 += rise;
                evened = true;
            }
        }
        mouth.evened |= evened;
    }
}

/// Where junctions lie close together, their mouths cover each other, each on
/// its own way from one height to another. Gives the shared part one height:
/// at the edge of one mouth that of the other, and in between a mean of both.
fn agree(mouths: &mut [Mouth]) {
    /// More than this apart is another level.
    const LEVEL: f64 = 1.2;
    let mut index = Index::default();
    for (m, mouth) in mouths.iter().enumerate() {
        index.add(m, mouth.extent());
    }
    let shared = |m: usize, p: DVec2, up: f64| -> f64 {
        let (mut sum, mut weights) = (0.0, 0.0);
        for other in index.at(p) {
            let mouth = &mouths[other];
            let depth = if other == m || mouth.distance(p) == 0.0 {
                mouth.depth_at(p)
            } else {
                0.0
            };
            if other == m {
                // A little, so that a vertex on every edge keeps its height.
                sum += up * (depth + 1e-6);
                weights += depth + 1e-6;
            } else if depth > 0.0 {
                let there = mouth.surface(p);
                if (there - up).abs() < LEVEL {
                    sum += there * depth;
                    weights += depth;
                }
            }
        }
        if weights > 0.0 { sum / weights } else { up }
    };
    let moved: Vec<Option<Vec<f64>>> = mouths
        .iter()
        .enumerate()
        .map(|(m, mouth)| {
            let [low, high] = mouth.extent();
            let meets = |o: usize| {
                let [a, b] = mouths[o].extent();
                o != m && a.cmple(high).all() && b.cmpge(low).all()
            };
            if !index.within(low, high).into_iter().any(meets) {
                return None;
            }
            let paved = |v: &&(DVec2, f64, PatchPart)| v.2 == PatchPart::Pavement;
            let by: Vec<(DVec2, f64)> = mouth
                .vertices
                .iter()
                .filter(paved)
                .map(|v| (v.0, shared(m, v.0, v.1) - v.1))
                .collect();
            if by.iter().all(|b| b.1.abs() < 1e-3) {
                return None;
            }
            // The shoulder goes along with the edge it belongs to.
            let nearest = |p: DVec2| {
                by.iter()
                    .min_by(|a, b| {
                        let far = |v: &(DVec2, f64)| v.0.distance_squared(p);
                        far(a).total_cmp(&far(b))
                    })
                    .map_or(0.0, |b| b.1)
            };
            Some(mouth.vertices.iter().map(|v| nearest(v.0)).collect())
        })
        .collect();
    for (mouth, by) in mouths.iter_mut().zip(moved) {
        if let Some(by) = by {
            for (v, by) in mouth.vertices.iter_mut().zip(by) {
                v.1 += by;
            }
            mouth.evened = true;
        }
    }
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

/// Where roads meet closely, the way of a connector may lead over a corner that
/// no road and no mouth covers. On a bridge that would be a hole. Lays pavement
/// there, as wide as a car, and evens out the way over it. The same where a wheel
/// would drop off the edge of a tight corner.
pub fn fill_gaps(
    net: &Network,
    lanes: &mut [Lane],
    roads: &[Road],
    mouths: &[Mouth],
) -> Vec<Mouth> {
    /// Half of its width, how much of that has to be paved already, and how far
    /// up or down pavement still counts.
    const HALF: f64 = 1.5;
    const WHEELS: f64 = 1.0;
    /// Square metres to divide by the radius of a bend, and at most how much
    /// wider that makes the inside of it.
    const CUT: f64 = 8.0;
    const MOST_CUT: f64 = 1.2;
    const LEVEL: f64 = 0.14;
    const SUNK: f64 = 0.015;
    /// Beside the way the pavement may be this much higher or lower, where it
    /// leans to the side.
    const LEAN: f64 = 0.4;
    /// More than this below the way, pavement is on its way to another level.
    const KERB: f64 = 0.1;
    /// A slab has this many points across, the third of them on the way.
    const ACROSS: usize = 5;
    let nearby = Nearby::new(roads);
    let mut index = Index::default();
    for (m, mouth) in mouths.iter().enumerate() {
        index.add(m, mouth.extent());
    }
    let on_road = |p: DVec2, r: usize, k: usize| {
        let n = roads[r].nearest_on(k, p);
        let road = &roads[r];
        // Each piece ends straight across, not round. A wide road would seem to
        // go on behind its end otherwise, by way of its second piece as well.
        let beyond = |station: usize, sense: f64| {
            let s = &road.stations[station];
            (p - s.pos).dot(s.forward()) * sense > 0.1
        };
        let past = beyond(k, -1.0) || beyond(k + 1, 1.0);
        (road.is_drawn(k) && !past && n.distance <= road.half_width(&n) + 0.1)
            .then(|| road.surface(&n))
    };
    // Height of the pavement there that is nearest to `up`, if any is near.
    let pavement = |p: DVec2, up: f64, level: f64| {
        let of_roads = nearby.around(p).filter_map(|(r, k)| on_road(p, r, k));
        let of_mouths = index.at(p).filter(|&m| mouths[m].distance(p) < 0.1);
        of_roads
            .chain(of_mouths.map(|m| mouths[m].surface(p)))
            .filter(|h| (h - up).abs() < level)
            .min_by(|a, b| (a - up).abs().total_cmp(&(b - up).abs()))
    };
    let paved = |p: DVec2, up: f64| pavement(p, up, LEVEL).is_some();
    let before: BTreeMap<usize, usize> = lanes
        .iter()
        .enumerate()
        .flat_map(|(a, lane)| lane.next.iter().map(move |&n| (n, a)))
        .collect();
    let mut fillings = Vec::new();
    for (c, &a) in &before {
        if lanes[*c].kind != LaneKind::Connector {
            continue;
        }
        let points = &lanes[*c].points;
        let last = points.len() - 1;
        let across = |i: usize| {
            let along = points[(i + 1).min(last)].plane() - points[i.saturating_sub(1)].plane();
            let forward = along.normalize_or(DVec2::Y);
            DVec2::new(forward.y, -forward.x)
        };
        // The rear wheels cut the inside of a bend, the more the tighter it is.
        let inside: Vec<f64> = (0..=last)
            .map(|i| {
                let [a, b, c] =
                    [i.saturating_sub(2), i, (i + 2).min(last)].map(|k| points[k].plane());
                let (u, v) = (b - a, c - b);
                let bend = u.angle_to(v) / ((u.length() + v.length()) / 2.0).max(1.0);
                if u == DVec2::ZERO || v == DVec2::ZERO {
                    0.0
                } else {
                    bend
                }
            })
            .collect();
        let extra = |i: usize, side: f64| {
            // Counter-clockwise is a bend to the left.
            (-side * inside[i] * CUT).clamp(0.0, MOST_CUT)
        };
        let arms = [lanes[a].road, lanes[*c].road];
        let aloft = |p: DVec2, up: f64| {
            nearby.around(p).any(|(r, k)| {
                let n = roads[r].nearest_on(k, p);
                arms.contains(&r)
                    && n.distance < 25.0
                    && roads[r].attrs(k, &net.attrs).bridge
                    && (roads[r].surface(&n) - up).abs() < LEVEL_BETWEEN
            })
        };
        // A slab must not lie across a third road that is a little higher or
        // lower: the way goes over the pavement of that.
        let crossed: Vec<Option<f64>> = (0..=last)
            .map(|i| {
                let (p, up) = (points[i].plane(), points[i].up);
                if i == 0 || i == last || paved(p, up) || aloft(p, up) {
                    return None;
                }
                let others = nearby.around(p).filter(|(r, _)| !arms.contains(r));
                let heights = others.filter_map(|(r, k)| on_road(p, r, k));
                let near = heights.filter(|h| (h - up).abs() < LEVEL_BETWEEN);
                near.min_by(|a, b| (a - up).abs().total_cmp(&(b - up).abs()))
            })
            .collect();
        let inner = |i: usize| i > 0 && i < last && crossed[i].is_none();
        let bare: Vec<bool> = (0..=last)
            .map(|i| {
                let (p, up) = (points[i].plane(), points[i].up);
                let covered = |t: f64| paved(p + across(i) * t, up);
                inner(i)
                    && (!covered(0.0) || (aloft(p, up) && !(covered(-WHEELS) && covered(WHEELS))))
            })
            .collect();
        // Where only a wheel is beside the pavement, the way itself is right.
        let mut narrow: Vec<bool> = (0..=last)
            .map(|i| {
                let (p, up) = (points[i].plane(), points[i].up);
                let wheel = |side: f64| {
                    let by = side * (WHEELS + extra(i, side));
                    pavement(p + across(i) * by, up, LEAN).is_some()
                };
                bare[i] || (inner(i) && !(wheel(-1.0) && wheel(1.0)))
            })
            .collect();
        // Beside a road that sinks away the slab begins, and ends, as long as
        // that is level with it. Otherwise its edge is a step for the wheels.
        let sinks: Vec<bool> = (0..=last)
            .map(|i| {
                let (p, up) = (points[i].plane(), points[i].up);
                let below = |side: f64| {
                    let by = side * (WHEELS + extra(i, side));
                    pavement(p + across(i) * by, up, LEAN).is_some_and(|h| h < up - KERB)
                };
                inner(i) && (below(-1.0) || below(1.0))
            })
            .collect();
        for i in 1..=last {
            narrow[i] |= sinks[i] && narrow[i - 1];
        }
        for i in (0..last).rev() {
            narrow[i] |= sinks[i] && narrow[i + 1];
        }
        let mut heights: Vec<f64> = (0..=last)
            .map(|i| crossed[i].unwrap_or(points[i].up))
            .collect();
        // One more on each side, where there is pavement.
        let stretches = |of: &[bool]| -> Vec<(usize, usize)> {
            let starts = (1..=last).filter(|&i| of[i] && !of[i - 1]);
            starts
                .map(|i| (i - 1, (i..=last).find(|&k| !of[k]).unwrap_or(last)))
                .collect()
        };
        for (low, high) in stretches(&bare) {
            for k in low + 1..high {
                let far = |k: usize| points[k].plane().distance(points[low].plane());
                let t = far(k) / far(high).max(1e-9);
                heights[k] = heights[low] + (heights[high] - heights[low]) * t.min(1.0);
            }
        }
        for (low, high) in stretches(&narrow) {
            // As wide as anywhere on it, so that the edge is smooth.
            let wide = [-1.0, 1.0].map(|side| {
                let most = (low..=high).map(|k| extra(k, side)).fold(0.0, f64::max);
                HALF + most
            });
            let at = |k: usize, side: f64| {
                points[k].plane() + across(k) * (side * wide[usize::from(side > 0.0)])
            };
            let mut vertices = Vec::new();
            for k in low..=high {
                // Outward from the way, with the pavement wherever there is some.
                let half = |side: f64| {
                    let mut up = heights[k];
                    [0.5, 1.0].map(|t| {
                        let p = at(k, side * t);
                        let there = pavement(p, up, LEAN);
                        // The wheels stay level, and the edge leans to what is
                        // beside it, for those who drive there.
                        let level = |h: &f64| t == 1.0 || *h > up - KERB;
                        up = there.filter(level).unwrap_or(up);
                        (p, up)
                    })
                };
                let ([a, b], [c, d]) = (half(-1.0), half(1.0));
                let row = [b, a, (points[k].plane(), heights[k]), c, d];
                vertices.extend(row.map(|(p, up)| (p, up - SUNK, PatchPart::Pavement)));
            }
            let mut indices: Vec<u16> = Vec::new();
            let row = ACROSS as u16;
            for k in 0..(high - low) as u16 {
                for l in (k * row..).take(ACROSS - 1) {
                    indices.extend([l, l + 1, l + 1 + row, l, l + 1 + row, l + row]);
                }
            }
            let left = (low..=high).map(|k| at(k, -1.0));
            let outline = left.chain((low..=high).rev().map(|k| at(k, 1.0))).collect();
            let middle = points[(low + high) / 2];
            let folded = face_up(&vertices, &mut indices);
            fillings.push(Mouth {
                node: 0,
                main: arms[0],
                arm: arms[1],
                vertices,
                indices,
                outline,
                folded,
                stop: middle.plane(),
                out: DVec2::Y,
                depth: 1.0,
                merge: true,
                open_edge: Vec::new(),
                main_intervals: 0..1,
                arm_intervals: 0..1,
                filling: Some(aloft(middle.plane(), middle.up)),
                evened: false,
            });
        }
        for (p, up) in lanes[*c].points.iter_mut().zip(heights) {
            p.up = up;
        }
    }
    fillings
}

/// Roads further above or below than this are on another level.
const LEVEL_BETWEEN: f64 = 2.5;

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
    /// Metres before the end on which the wedge comes to the cross-section that
    /// the arm goes on with. Beside a bend that is not the plane of the bend.
    const BACK: f64 = 15.0;
    let share_of = |c: usize| c as f64 / ACROSS as f64;
    let last_row = [-own, own].map(|side| far.offset(side * far.half_width));
    let missing: Vec<f64> = (0..=ACROSS)
        .map(|c| {
            let side = own * (2.0 * share_of(c) - 1.0);
            let slope = if side < 0.0 {
                far.left_slope
            } else {
                far.right_slope
            };
            let up = far.up + slope * side.abs() * far.half_width;
            up - height(last_row[0].lerp(last_row[1], share_of(c)))
        })
        .collect();
    let height_at = |k: usize, c: usize, p: DVec2| {
        // The inner edge lies on the main road as long as there is one.
        let own_edge = c > 0 || k == merge.parts;
        let left = (outward(k).along - far.along).abs() / BACK;
        height(p) + missing[c] * ease(1.0 - left.min(1.0)) * f64::from(u8::from(own_edge))
    };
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
    for (row, &[inner, outer]) in rows.iter().enumerate() {
        for c in 0..=ACROSS {
            let p = inner.lerp(outer, share_of(c));
            // Just below the main road where both overlap.
            let sunk = if c == 0 { 0.02 } else { 0.0 };
            vertices.push((p, height_at(first + row, c, p) - sunk, PatchPart::Pavement));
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
        let h = height_at(k, ACROSS, p);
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
        filling: None,
        evened: false,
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
        filling: None,
        evened: false,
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

    /// How far a place inside is from the edge, not counting the edge where the
    /// side road goes on.
    fn depth_at(&self, p: DVec2) -> f64 {
        let n = self.outline.len();
        let sides = (0..n).map(|i| (self.outline[i], self.outline[(i + 1) % n]));
        // More does not matter, and a sliver may have no other edge.
        const MOST: f64 = 10.0;
        let end = |q: DVec2| (q - self.stop).dot(self.out).abs() < 0.05;
        sides
            .filter(|(a, b)| !(end(*a) && end(*b)))
            .map(|(a, b)| {
                let d = b - a;
                let t = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
                p.distance(a + d * t)
            })
            .fold(MOST, f64::min)
    }

    /// Height of the pavement here, and which: 0 on the main road, 1 on the
    /// patch beside it.
    fn pavement(&self, roads: &[Road], p: DVec2) -> Option<(u8, f64)> {
        let main = &roads[self.main];
        let n = main.nearest_in(self.main_intervals.clone(), p);
        // Where the main road ends on yet another one, its asphalt stops early.
        let drawn = main.is_drawn(n.interval);
        if drawn && n.distance <= main.at(n.interval, n.t).half_width {
            Some((0, main.surface(&n)))
        } else {
            (self.distance(p) < 0.3).then(|| (1, self.surface(p)))
        }
    }

    /// Whether it is part of a deck here: both roads are bridges.
    pub fn is_aloft(&self, roads: &[Road], attrs: &[WayAttrs], p: DVec2) -> bool {
        if let Some(aloft) = self.filling {
            return aloft;
        }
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
        if self.filling.is_some() {
            return self.lowest(p, FLOOR_MARGIN);
        }
        let (m, a) = (&roads[self.main], &roads[self.arm]);
        let main = m.surface(&m.nearest_in(self.main_intervals.clone(), p));
        let arm = a.surface(&a.nearest_in(self.arm_intervals.clone(), p));
        let own = if self.evened {
            self.lowest(p, FLOOR_MARGIN)
        } else {
            f64::INFINITY
        };
        if self.merge {
            return own.min(main).min(arm);
        }
        // Along the patch the distance from the main road grows with the
        // square of `u`, see the curves above.
        let from_main = self.depth + (p - self.stop).dot(self.out);
        let at = |distance: f64| {
            let share = ease((distance / self.depth).clamp(0.0, 1.0).sqrt());
            main + (arm - main) * share
        };
        let blend = at(from_main - FLOOR_MARGIN).min(at(from_main + FLOOR_MARGIN));
        own.min(blend)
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

    /// Level pavement of 10 by 10 m that starts at `west`.
    fn square(west: f64, up: f64) -> Mouth {
        let corner = DVec2::new(west, 0.0);
        let vertices = (0..121).map(|i| {
            let p = corner + DVec2::new(f64::from(i % 11), f64::from(i / 11));
            (p, up, PatchPart::Pavement)
        });
        let cells = (0..100u16).map(|i| i / 10 * 11 + i % 10);
        Mouth {
            node: 0,
            main: 0,
            arm: 0,
            vertices: vertices.collect(),
            indices: cells
                .flat_map(|a| [a, a + 1, a + 12, a, a + 12, a + 11])
                .collect(),
            outline: [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
                .map(|(x, y)| corner + DVec2::new(x, y))
                .to_vec(),
            folded: false,
            stop: DVec2::splat(500.0),
            out: DVec2::Y,
            depth: 10.0,
            merge: false,
            open_edge: Vec::new(),
            main_intervals: 0..0,
            arm_intervals: 0..0,
            filling: None,
            evened: false,
        }
    }

    #[test]
    fn a_short_road_climbs_where_there_is_room() {
        let (_, roads) = crate::clear::tests::two_bridges(60.0, 0.0);
        let mut stations = roads[0].stations[..7].to_vec();
        // It lies on one road up to the third and on the other from the fourth.
        for (i, s) in stations.iter_mut().enumerate() {
            s.up = if i < 3 { 21.5 } else { 20.0 };
        }
        let [first, last] = room_to_climb(&stations, [2, 3]);
        let (a, b) = (&stations[first], &stations[last]);
        assert!(first < 2 || last > 3);
        assert!((a.up - b.up) / (b.along - a.along) <= 0.2);
        // Nothing changes where it is not steep.
        stations.iter_mut().for_each(|s| s.up = 20.0);
        assert_eq!(room_to_climb(&stations, [2, 3]), [2, 3]);
    }

    #[test]
    fn a_side_does_not_hang_into_the_lanes_below() {
        let (_, roads) = crate::clear::tests::two_bridges(60.0, 0.0);
        let s = &roads[0].stations[roads[0].stations.len() / 2];
        let nearby = Nearby::new(&roads[..1]);
        let depth = |place: DVec2, above: f64| {
            let mut mouth = square(0.0, 0.0);
            let top = s.up + above;
            mouth.vertices = vec![
                (place, top, PatchPart::Skirt),
                (place, top - SKIRT, PatchPart::Skirt),
            ];
            clear_below(&mut mouth, &roads[..1], &nearby);
            let depth = mouth.vertices[0].1 - mouth.vertices[1].1;
            (depth * 100.0).round() / 100.0
        };
        assert_eq!(depth(s.pos, 4.0), SHORT_SKIRT);
        assert_eq!(depth(s.pos, 6.0), SHORT_SKIRT);
        assert_eq!(depth(s.offset(s.half_width + 1.0), 4.0), SHORT_SKIRT);
        // Beside the road, at its height, or far above it nothing is in the way.
        assert_eq!(depth(s.offset(s.half_width + 3.0), 4.0), SKIRT);
        assert_eq!(depth(s.pos, 1.0), SKIRT);
        assert_eq!(depth(s.pos, 9.0), SKIRT);
    }

    /// The pavement of a bridge ends in the middle of a way that goes on.
    #[test]
    fn a_way_is_paved_where_a_road_ends_on_a_bridge() {
        // A road wider than its pieces are long must not seem to go on, either.
        for wide in [0.0, 8.0] {
            the_way_is_paved_behind_the_end(wide);
        }
    }

    fn the_way_is_paved_behind_the_end(half_width: f64) {
        let (net, mut roads) = crate::clear::tests::two_bridges(60.0, 0.0);
        for s in &mut roads[0].stations {
            s.half_width = s.half_width.max(half_width);
        }
        let half = roads[0].stations.len() / 2;
        roads[0].drawn[1] = half;
        let end = roads[0].stations[half];
        let [from, to] = [-10.0, 20.0].map(|x| end.pos + end.forward() * x);
        let way = crate::clear::tests::connector(from, to, end.up);
        let mut lanes = [way.clone(), way];
        lanes[0].kind = LaneKind::Drive;
        lanes[0].next = vec![1];
        let slabs = fill_gaps(&net, &mut lanes, &roads, &[]);
        for x in [0.3, 1.0, 4.0, 8.0, 14.0] {
            let p = end.pos + end.forward() * x;
            let paved = slabs.iter().any(|s| s.distance(p) < 0.01);
            assert!(paved, "a hole {x} m after the end, {half_width}");
        }
    }

    /// A way keeps to the edge of its road, with one wheel on the next road,
    /// which begins to go down there.
    #[test]
    fn a_slab_begins_before_the_road_beside_it_has_sunk() {
        let width = crate::clear::tests::two_bridges(60.0, 0.0).1[0].stations[0].half_width;
        let (net, mut roads) = crate::clear::tests::two_bridges(2.0 * width, 0.0);
        for s in &mut roads[1].stations {
            s.up -= 0.08 * (s.pos.x + 20.0).clamp(0.0, 60.0);
        }
        let edge = roads[0].start().y + width - 0.5;
        let up = roads[0].stations[0].up;
        let [from, to] = [-40.0, 60.0].map(|x| DVec2::new(x, edge));
        let way = crate::clear::tests::connector(from, to, up);
        let mut lanes = [way.clone(), way];
        lanes[0].kind = LaneKind::Drive;
        lanes[0].next = vec![1];
        let slabs = fill_gaps(&net, &mut lanes, &roads, &[]);
        let wheel = |k: i32| {
            let p = DVec2::new(f64::from(k) * 0.25, edge + 0.8);
            let n = roads[1].nearest_in(0..roads[1].intervals.len(), p);
            let slabs = slabs.iter().filter(|s| s.distance(p) < 0.01);
            slabs.fold(roads[1].surface(&n), |h, s| h.max(s.surface(p)))
        };
        for k in -140..220 {
            let step = (wheel(k + 1) - wheel(k)).abs();
            assert!(
                step < 0.035,
                "a step of {step:.2} m at {}",
                f64::from(k) * 0.25
            );
        }
    }

    /// A ramp leaves a toll road that leans in a bend. The wedge between them
    /// has to end in the cross-section with which the ramp goes on.
    #[test]
    fn a_wedge_ends_as_its_ramp_begins() {
        use crate::osm::{OsmData, Way};
        let projection = geo::Island::Java.projection();
        let mut osm = OsmData::default();
        let mut add = |id: i64, p: DVec2| osm.nodes.insert(id, projection.inverse(p));
        // A quarter of a circle, and straight on from its middle.
        for k in 0..=20 {
            let angle = f64::from(k) * 0.075;
            let on = DVec2::new(angle.sin(), 1.0 - angle.cos()) * 300.0;
            add(k.into(), on);
        }
        let (from, angle) = (DVec2::new(0.6816, 0.2683) * 300.0, 0.75_f64);
        for k in 1..=10 {
            let way = DVec2::from_angle(angle - f64::from(k) * 0.02);
            add(100 + i64::from(k), from + way * 20.0 * f64::from(k));
        }
        let ramp = std::iter::once(10).chain(101..=110).collect();
        let ways: [(i64, Vec<i64>, &str); 2] = [
            (1, (0..=20).collect(), "motorway"),
            (2, ramp, "motorway_link"),
        ];
        for (id, nodes, class) in ways {
            let tags = [("highway", class), ("oneway", "yes"), ("maxspeed", "80")];
            osm.ways.push(Way {
                id,
                nodes,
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
        let far = DVec2::splat(900.0);
        let field = crate::dem::HeightField::from_fn(-far, far, 0, |p| Some(100.0 - p.y * 0.1));
        let (mut roads, _) = crate::road::build_roads(&net, &field, &[]);
        let mouths = build_mouths(&net, &mut roads, 8.0);
        let wedge = mouths.iter().find(|m| m.merge).expect("a merge");
        let arm = &roads[wedge.arm];
        let at = arm.stations.iter().find(|s| s.pos == wedge.stop).unwrap();
        assert!(at.left_slope.abs().max(at.right_slope.abs()) > 0.03);
        for side in [-1.0, 1.0] {
            let slope = if side < 0.0 {
                at.left_slope
            } else {
                at.right_slope
            };
            let up = at.up + slope * at.half_width;
            let edge = at.offset(side * at.half_width);
            let near = |v: &&(DVec2, f64, PatchPart)| {
                v.2 == PatchPart::Pavement && v.0.distance(edge) < 0.01
            };
            let there = wedge.vertices.iter().find(near).unwrap().1;
            assert!((there - up).abs() < 0.025, "{there} beside {up}");
        }
    }

    #[test]
    fn mouths_that_cover_each_other_get_one_height() {
        let mut mouths = [square(0.0, 10.0), square(6.0, 10.4), square(3.0, 16.0)];
        agree(&mut mouths);
        let [a, b, above] = &mouths;
        for x in 6..=10 {
            for y in 1..10 {
                let p = DVec2::new(f64::from(x), f64::from(y));
                let step = (a.surface(p) - b.surface(p)).abs();
                assert!(step < 0.03, "a step of {step:.2} m at {p}");
            }
        }
        // Where there is only one, and on another level, nothing changes.
        assert!((a.surface(DVec2::new(2.0, 5.0)) - 10.0).abs() < 1e-6);
        assert!((b.surface(DVec2::new(14.0, 5.0)) - 10.4).abs() < 1e-6);
        assert!(above.vertices.iter().all(|v| (v.1 - 16.0).abs() < 1e-6));
    }

    /// A mouth of other roads reaches over the edge of a street, 0.6 m higher.
    #[test]
    fn a_mouth_gives_way_to_the_road_beside_it() {
        let projection = geo::Island::Java.projection();
        let mut osm = crate::osm::OsmData::default();
        let nodes = [
            (1, -300.0, 0.0),
            (2, 300.0, 0.0),
            (3, -250.0, 400.0),
            (4, -250.0, 0.0),
        ];
        for (id, x, y) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        let ways: [(i64, &[i64], &str); 2] =
            [(1, &[1, 4, 2], "secondary"), (2, &[4, 3], "tertiary")];
        for (id, nodes, class) in ways {
            osm.ways.push(crate::osm::Way {
                id,
                nodes: nodes.to_vec(),
                tags: [("highway".to_string(), class.to_string())].into(),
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
        let field = crate::dem::HeightField::from_fn(-far, far, 0, |_| Some(10.0));
        let (roads, _) = crate::road::build_roads(&net, &field, &[]);
        let street = roads.iter().position(|r| {
            let n = r.nearest_in(0..r.intervals.len(), DVec2::ZERO);
            n.distance < 1.0
        });
        let street = street.expect("the street");
        let middle = roads[street].nearest_in(0..roads[street].intervals.len(), DVec2::ZERO);
        let edge = roads[street].half_width(&middle);
        let up = roads[street].surface(&middle);

        let mouth = |up: f64| {
            let mut mouth = square(0.0, up);
            mouth.main = 1 - street;
            mouth.arm = 1 - street;
            mouth.main_intervals = 0..1;
            for v in &mut mouth.vertices {
                v.0.y += edge - 2.5;
            }
            mouth
        };
        let mut mouths = [mouth(up + 0.6), mouth(up - 0.6)];
        give_way(&mut mouths, &roads);
        assert!(mouths.iter().all(|m| m.evened));
        for v in &mouths[0].vertices {
            let n = roads[street].nearest_in(0..roads[street].intervals.len(), v.0);
            if n.distance < edge - 0.1 {
                let below = roads[street].surface(&n) - v.1;
                assert!(
                    (0.0..0.05).contains(&below),
                    "{below:.2} m below the street"
                );
            } else if n.distance > edge {
                assert!((v.1 - up - 0.6).abs() < 1e-6, "changed too far away");
            }
        }
        // The same on its own side road, but only past where that begins.
        for (stop, lowered) in [(-40.0, true), (40.0, false)] {
            let mut own = mouth(up + 0.6);
            (own.main, own.arm) = (1 - street, street);
            (own.stop, own.out) = (DVec2::new(stop, 0.0), DVec2::X);
            let mut own = [own];
            give_way(&mut own, &roads);
            assert_eq!(own[0].evened, lowered);
        }
        // One that the street covers rises to it instead, a little at a time.
        let far = |v: &&(DVec2, f64, PatchPart)| {
            let n = roads[street].nearest_in(0..roads[street].intervals.len(), v.0);
            n.distance - edge
        };
        for v in &mouths[1].vertices {
            let (beside, below) = (far(&v), up - v.1);
            if beside < 0.0 {
                assert!(below < 0.2, "a kerb of {below:.2} m");
            }
            assert!(below <= 0.601 && below >= (0.6 * (beside / 6.0).min(1.0) - 0.3).max(0.0));
        }
    }

    /// A gap in the median between two carriageways of different heights.
    #[test]
    fn a_gap_in_a_median_climbs_beside_the_roads() {
        use crate::osm::{OsmData, Way};
        let projection = geo::Island::Java.projection();
        let mut osm = OsmData::default();
        let nodes = [
            (1, -300.0, 0.0),
            (2, 0.0, 0.0),
            (3, 300.0, 0.0),
            (4, -300.0, 14.0),
            (5, 0.0, 14.0),
            (6, 300.0, 14.0),
        ];
        for (id, x, y) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        let ways: [(i64, &[i64], &str); 3] = [
            (1, &[3, 2, 1], "secondary"),
            (2, &[4, 5, 6], "secondary"),
            (3, &[2, 5], "secondary_link"),
        ];
        for (id, nodes, class) in ways {
            let tags = [("highway", class), ("oneway", "yes")];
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
        let field =
            crate::dem::HeightField::from_fn(-far, far, 0, |p| Some(5.0 + 0.1 * p.y.max(0.0)));
        let (mut roads, _) = crate::road::build_roads(&net, &field, &[]);
        rest_on_main(&net, &mut roads);
        let gap = (0..roads.len())
            .min_by(|&a, &b| roads[a].length().total_cmp(&roads[b].length()))
            .unwrap();
        for s in &roads[gap].stations {
            for t in [-s.half_width, 0.0, s.half_width] {
                let p = s.offset(t);
                let slope = if t < 0.0 { s.left_slope } else { s.right_slope };
                let up = s.up + slope * t.abs();
                for (_, road) in roads.iter().enumerate().filter(|r| r.0 != gap) {
                    let n = road.nearest_in(0..road.intervals.len(), p);
                    if n.distance < road.half_width(&n) {
                        let step = (up - road.surface(&n)).abs();
                        assert!(step < 0.02, "{step:.2} m above the road at {p}");
                    }
                }
            }
        }
        let up: Vec<f64> = roads[gap].stations.iter().map(|s| s.up).collect();
        assert!(up.windows(2).all(|w| (w[1] - w[0]).abs() < 0.5), "{up:?}");
        let along: Vec<f64> = roads[gap].stations.iter().map(|s| s.along).collect();
        assert!(along.windows(2).all(|w| w[1] > w[0] + 0.2), "{along:?}");
    }
    /// A side road lies flat on the main road, which climbs past it. It must not
    /// turn over to its own crown at once behind that.
    #[test]
    fn a_side_road_turns_slowly_off_the_slope_of_the_main_road() {
        use crate::osm::{OsmData, Way};
        let projection = geo::Island::Java.projection();
        let mut osm = OsmData::default();
        let nodes = [
            (1, -300.0, 0.0),
            (2, 0.0, 0.0),
            (3, 300.0, 0.0),
            (4, 0.0, 300.0),
        ];
        for (id, x, y) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        let ways: [(i64, &[i64], &str); 2] =
            [(1, &[1, 2, 3], "primary"), (2, &[2, 4], "secondary")];
        for (id, nodes, class) in ways {
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: [("highway".to_string(), class.to_string())].into(),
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
        let field = crate::dem::HeightField::from_fn(-far, far, 0, |p| Some(100.0 + 0.06 * p.x));
        let (mut roads, _) = crate::road::build_roads(&net, &field, &[]);
        rest_on_main(&net, &mut roads);
        let side = (0..roads.len())
            .min_by(|&a, &b| roads[a].length().total_cmp(&roads[b].length()))
            .unwrap();
        let leans = |s: &RoadStation| [s.left_slope, s.right_slope];
        let stations = &roads[side].stations;
        let steepest = stations.iter().flat_map(leans).fold(0.0, f64::max);
        assert!(
            steepest > 0.04,
            "{steepest} is not the slope of the main road"
        );
        for w in stations.windows(2) {
            let [a, b] = [&w[0], &w[1]].map(leans);
            let turn = (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
            assert!(turn < 0.03, "turns {turn:.3} at {}", w[1].pos);
        }
    }
}
