//! Heights where roads are stacked closely. The heights of each road follow
//! from its own ground, bridge by bridge. In large interchanges that leaves
//! too little room between some of them, because what one road needs another
//! one takes away. Here everything around such a place is moved together, as
//! little as possible, until all of it fits.

use crate::network::{Network, WayAttrs};
use crate::road::{Nearby, Overpass, Road};
use glam::DVec2;
use std::collections::BTreeMap;

/// Crossings with less room than this need help, and get as much as `ROOM`.
const TOO_LOW: f64 = 5.9;
const ROOM: f64 = 6.5;
/// What lies further away than this keeps its height.
const REACH: f64 = 900.0;
/// Between two places of a road that move freely, in metres.
const SPACING: f64 = 12.0;
/// Grades may go this far beyond the limit of the road.
const STEEPER: f64 = 1.3;
/// Smallest radius of a crest or a dip, in metres.
const ROUND: f64 = 450.0;
const SWEEPS: usize = 900;
const SOFT: f64 = 0.3;
/// How easily something moves. Earth moves less than a bridge.
const ON_BRIDGE: f64 = 1.0;
const ON_GROUND: f64 = 0.2;

/// A station between two knots: their numbers, the share of the second one, and
/// the height of the station before anything moved.
#[derive(Clone, Copy)]
struct Place {
    knots: [usize; 2],
    share: f64,
    height: f64,
}

struct Knots {
    /// Station of each knot, per road, and the number of the first.
    of: BTreeMap<usize, (usize, Vec<usize>)>,
    /// How far each has moved, and how easily it does.
    moved: Vec<f64>,
    ease: Vec<f64>,
}

impl Knots {
    fn place(&self, roads: &[Road], r: usize, station: usize) -> Option<Place> {
        let (first, stations) = self.of.get(&r)?;
        let i = stations
            .partition_point(|&s| s <= station)
            .clamp(1, stations.len() - 1);
        let along = |s: usize| roads[r].stations[s].along;
        let (a, b) = (along(stations[i - 1]), along(stations[i]));
        Some(Place {
            knots: [first + i - 1, first + i],
            share: ((along(station) - a) / (b - a)).clamp(0.0, 1.0),
            height: roads[r].stations[station].up,
        })
    }

    fn at(&self, p: &Place) -> f64 {
        p.height + self.moved[p.knots[0]] * (1.0 - p.share) + self.moved[p.knots[1]] * p.share
    }

    /// Moves two places apart by `by`, or together if it is negative.
    fn part(&mut self, upper: &Place, lower: &Place, by: f64) {
        let pulls = [(upper, 1.0), (lower, -1.0)];
        let pulls =
            pulls.map(|(p, s)| [(p.knots[0], s * (1.0 - p.share)), (p.knots[1], s * p.share)]);
        let pulls = pulls.concat();
        let whole: f64 = pulls.iter().map(|&(k, w)| self.ease[k] * w * w).sum();
        if whole > 1e-9 {
            for (k, w) in pulls {
                self.moved[k] += by * self.ease[k] * w / whole;
            }
        }
    }
}

/// Two places that keep a difference in height, or at least that much.
struct Bond {
    upper: Place,
    lower: Place,
    /// As it was, if not given.
    apart: Option<f64>,
    /// Not more either.
    level: bool,
    /// Gives way to the others.
    soft: bool,
}

/// Where the pavements of two roads cover each other on the map.
struct Overlap {
    at: DVec2,
    upper: (usize, usize),
    lower: (usize, usize),
    apart: f64,
    level: bool,
    /// How far that is from the heights now.
    off: f64,
}

/// Overlapping roads closer in height than the first are one surface; further
/// apart than the second, one passes below the other. Between them one is a
/// ramp beside the other, which this cannot settle.
const SAME_LEVEL: f64 = 1.7;
const TWO_LEVELS: f64 = 3.8;
/// Around a crossing the two roads are apart on purpose, or on their way.
const CROSSING: f64 = 250.0;
/// Less room than at a crossing is enough at the edge of a pavement.
const EDGE_ROOM: f64 = 5.6;
/// A larger step inside a pavement is worth moving roads for.
const UNEVEN: f64 = 0.2;

fn find_overlaps(roads: &[Road], overpasses: &[Overpass]) -> Vec<Overlap> {
    const LEAST: f64 = 0.4;
    /// Around the junction of both there is a mouth instead.
    const MOUTH: f64 = 25.0;
    let nearby = Nearby::new(roads);
    let at_junction = |r: usize, i: usize| {
        let road = &roads[r];
        let along = |i: usize| road.stations[i].along;
        let last = road.stations.len() - 1;
        let ends = (0..2).filter(|&e| road.merges[e].is_none() && road.ends[e].is_some());
        let mut ends = ends.map(|e| e * last);
        ends.any(|e| (along(e) - along(i)).abs() < MOUTH)
    };
    let merged = |a: (usize, usize), b: usize| {
        let road = &roads[a.0];
        let last = road.stations.len() - 1;
        let from_end = [a.1, last - a.1];
        let mut both = road.merges.iter().zip(from_end);
        both.any(|(m, k)| m.is_some_and(|m| m.main == b && k <= m.parts))
    };
    let mut crossings: BTreeMap<[usize; 2], Vec<DVec2>> = BTreeMap::new();
    for o in overpasses {
        let pair = [o.upper.min(o.lower), o.upper.max(o.lower)];
        crossings.entry(pair).or_default().push(o.at);
    }
    let around = |c: usize, i: usize| -> Vec<Overlap> {
        if !i.is_multiple_of(3) || at_junction(c, i) {
            return Vec::new();
        }
        let s = &roads[c].stations[i];
        let mut best: BTreeMap<usize, crate::road::Nearest> = BTreeMap::new();
        for (r, k) in nearby
            .around(s.pos)
            .filter(|n| crate::road::is_other(c, i, n.0, n.1))
        {
            let n = roads[r].nearest_on(k, s.pos);
            if n.distance < 20.0 && best.get(&r).is_none_or(|b| n.distance < b.distance) {
                best.insert(r, n);
            }
        }
        let found = best.into_iter().filter_map(|(r, n)| {
            let o = roads[r].at(n.interval, n.t);
            let both = s.half_width + o.half_width;
            let place = n.interval + usize::from(n.t > 0.5);
            if both - n.distance < LEAST
                || at_junction(r, place)
                || merged((c, i), r)
                || merged((r, place), c)
            {
                return None;
            }
            // In the middle of what they share.
            let share = (n.distance + s.half_width - o.half_width) / 2.0;
            let middle = s.pos + (o.pos - s.pos).normalize_or_zero() * share.max(0.0);
            let slope = |road: &crate::road::RoadStation| {
                let side = (middle - road.pos).dot(road.right);
                let slope = if side > 0.0 {
                    road.right_slope
                } else {
                    road.left_slope
                };
                road.up + slope * side.abs()
            };
            let step = slope(s) - slope(&o);
            let level = step.abs() < SAME_LEVEL;
            let mut cross = crossings.get(&[c.min(r), c.max(r)]).into_iter().flatten();
            let crossed = level && cross.any(|p| p.distance(middle) < CROSSING);
            if crossed || (SAME_LEVEL..TWO_LEVELS).contains(&step.abs()) {
                return None;
            }
            let (own, other) = ((c, i), (r, place));
            let [(upper, a), (lower, b)] = if step >= 0.0 {
                [(own, s.up), (other, roads[r].stations[place].up)]
            } else {
                [(other, roads[r].stations[place].up), (own, s.up)]
            };
            let wanted = if level { 0.0 } else { EDGE_ROOM };
            Some(Overlap {
                at: middle,
                upper,
                lower,
                apart: a - b - step.abs() + wanted,
                level,
                off: if level {
                    step
                } else {
                    (wanted - step.abs()).max(0.0)
                },
            })
        });
        found.collect()
    };
    let all = crate::road::per_station(roads, around);
    all.into_iter().flatten().flatten().collect()
}

/// `stations` has the upper and the lower station of each crossing. Which ones
/// are still too low afterwards is seen from the heights.
pub fn make_room(
    roads: &mut [Road],
    net: &Network,
    overpasses: &[Overpass],
    stations: &[[usize; 2]],
    fixed: impl Fn(usize) -> [bool; 2],
) {
    let overlaps = find_overlaps(roads, overpasses);
    let uneven = overlaps.iter().filter(|o| o.off.abs() > UNEVEN);
    let low: Vec<_> = overpasses
        .iter()
        .filter(|o| o.clearance < TOO_LOW)
        .map(|o| o.at)
        .chain(uneven.map(|o| o.at))
        .collect();
    if low.is_empty() {
        return;
    }
    let mut near = crate::place::Index::default();
    for (i, at) in low.iter().enumerate() {
        near.add(i, [*at - REACH, *at + REACH]);
    }
    let away = |p: DVec2| {
        near.at(p)
            .map(|i| low[i].distance(p))
            .fold(f64::INFINITY, f64::min)
    };

    let mut knots = Knots {
        of: BTreeMap::new(),
        moved: Vec::new(),
        ease: Vec::new(),
    };
    for (r, road) in roads.iter().enumerate() {
        let ease: Vec<f64> = (0..road.stations.len())
            .map(|i| {
                let far = away(road.stations[i].pos) / REACH;
                let last = road.intervals.len() - 1;
                let on = [i.saturating_sub(1), i.min(last)];
                let bridge = on.iter().any(|&k| road.attrs(k, &net.attrs).bridge);
                let own = if bridge { ON_BRIDGE } else { ON_GROUND };
                own * ((1.0 - far) * 4.0).clamp(0.0, 1.0)
            })
            .collect();
        if ease.iter().all(|e| *e == 0.0) {
            continue;
        }
        let last = road.stations.len() - 1;
        let mut stations = vec![0];
        for i in 1..last {
            let from = road.stations[stations[stations.len() - 1]].along;
            let (here, end) = (road.stations[i].along, road.stations[last].along);
            if here - from >= SPACING && end - here >= SPACING / 2.0 {
                stations.push(i);
            }
        }
        stations.push(last);
        knots.ease.extend(stations.iter().map(|&s| ease[s]));
        let first = knots.moved.len();
        knots.moved.resize(first + stations.len(), 0.0);
        for (end, _) in fixed(r).iter().enumerate().filter(|f| *f.1) {
            let k = if end == 0 {
                first
            } else {
                knots.moved.len() - 1
            };
            knots.ease[k] = 0.0;
        }
        knots.of.insert(r, (first, stations));
    }

    let mut bonds: Vec<Bond> = Vec::new();
    let mut bond = |a: (usize, usize), b: (usize, usize), apart, level, soft| {
        let place = |(r, s)| knots.place(roads, r, s);
        if let (Some(upper), Some(lower)) = (place(a), place(b)) {
            bonds.push(Bond {
                upper,
                lower,
                apart,
                level,
                soft,
            });
        }
    };
    for (o, &[a, b]) in overpasses.iter().zip(stations) {
        bond((o.upper, a), (o.lower, b), Some(ROOM), false, false);
    }
    for o in &overlaps {
        bond(o.upper, o.lower, Some(o.apart), o.level, o.level);
    }
    for (node, junction) in &net.junctions {
        let ends = junction.arms.iter().map(|&(c, end)| {
            let last = roads[c].stations.len() - 1;
            (c, end * last)
        });
        let ends: Vec<(usize, usize)> = ends.collect();
        let through = junction.through.map(|(c, _)| (c, roads[c].passes[node]));
        let Some(first) = through.or(ends.first().copied()) else {
            continue;
        };
        for end in ends {
            if end != first && roads[end.0].merges.iter().all(Option::is_none) {
                bond(end, first, None, true, false);
            }
        }
    }
    for (r, road) in roads.iter().enumerate() {
        for (end, merge) in road.merges.iter().enumerate() {
            let Some(merge) = merge else {
                // The other end of a road that merges somewhere.
                continue;
            };
            let main = &roads[merge.main];
            for k in (0..merge.parts).step_by(3).chain([merge.parts]) {
                let own = road.from_end(end, k);
                let window = crate::road::near(main, merge.joint, k);
                let n = main.nearest_in(window, road.stations[own].pos);
                bond((r, own), (merge.main, n.interval), None, true, false);
            }
        }
    }
    // What was apart by the slope across the main road stays apart by it.
    let apart: Vec<f64> = bonds
        .iter()
        .map(|b| b.apart.unwrap_or(b.upper.height - b.lower.height))
        .collect();

    let runs: Vec<Run> = knots
        .of
        .iter()
        .map(|(&r, (first, stations))| Run::new(&roads[r], *first, stations, &net.attrs))
        .collect();
    for sweep in 0..SWEEPS {
        let left = 1.0 - sweep as f64 / SWEEPS as f64;
        let late = (3.0 * left).min(1.0);
        for run in &runs {
            run.settle(&mut knots, sweep % 2 == 0);
        }
        for (b, apart) in bonds.iter().zip(&apart) {
            let gap = knots.at(&b.upper) - knots.at(&b.lower) - apart;
            if b.level || gap < 0.0 {
                // Room to pass below comes before an even pavement.
                let share = if b.soft { SOFT * late } else { 1.0 };
                knots.part(&b.upper, &b.lower, -gap * share);
            }
        }
    }
    for (&r, (first, stations)) in &knots.of {
        let moved = &knots.moved[*first..first + stations.len()];
        if moved.iter().all(|m| m.abs() < 1e-3) {
            continue;
        }
        let along: Vec<f64> = stations
            .iter()
            .map(|&s| roads[r].stations[s].along)
            .collect();
        for s in &mut roads[r].stations {
            s.up += smooth_between(&along, moved, s.along);
        }
    }
}

/// The knots of one road, from start to end.
struct Run {
    first: usize,
    /// Before anything moved.
    heights: Vec<f64>,
    length: Vec<f64>,
    climb: Vec<f64>,
}

impl Run {
    fn new(road: &Road, first: usize, stations: &[usize], attrs: &[WayAttrs]) -> Self {
        let at = |s: usize| &road.stations[s];
        let pairs = || stations.windows(2);
        let length: Vec<f64> = pairs().map(|w| at(w[1]).along - at(w[0]).along).collect();
        let climb = pairs().zip(&length).map(|(w, length)| {
            let grades = (w[0]..w[1]).map(|i| road.attrs(i, attrs).max_grade);
            let limit = STEEPER * length * grades.fold(0.0, f64::max);
            // Whatever was there before is allowed.
            limit.max((at(w[1]).up - at(w[0]).up).abs())
        });
        Self {
            first,
            heights: stations.iter().map(|&s| at(s).up).collect(),
            climb: climb.collect(),
            length,
        }
    }

    /// One pass over the limits on slopes and on how fast they change.
    fn settle(&self, knots: &mut Knots, forward: bool) {
        let count = self.length.len();
        for n in 0..count {
            let i = if forward { n } else { count - 1 - n };
            let (a, b) = (self.first + i, self.first + i + 1);
            let rise = self.heights[i + 1] + knots.moved[b] - self.heights[i] - knots.moved[a];
            let excess = rise - rise.clamp(-self.climb[i], self.climb[i]);
            let ease = knots.ease[a] + knots.ease[b];
            if excess != 0.0 && ease > 0.0 {
                knots.moved[a] += excess * knots.ease[a] / ease;
                knots.moved[b] -= excess * knots.ease[b] / ease;
            }
            if i == 0 {
                continue;
            }
            // Only what the moves add to a bend has to stay gentle.
            let z = self.first + i - 1;
            let (l1, l2) = (self.length[i - 1], self.length[i]);
            let bend =
                (knots.moved[b] - knots.moved[a]) / l2 - (knots.moved[a] - knots.moved[z]) / l1;
            let most = (l1 + l2) / 2.0 / ROUND;
            let excess = bend - bend.clamp(-most, most);
            if excess != 0.0 {
                let pulls = [(z, 1.0 / l1), (a, -1.0 / l1 - 1.0 / l2), (b, 1.0 / l2)];
                let whole: f64 = pulls.iter().map(|&(k, w)| knots.ease[k] * w * w).sum();
                if whole > 1e-12 {
                    for (k, w) in pulls {
                        knots.moved[k] -= excess * knots.ease[k] * w / whole;
                    }
                }
            }
        }
    }
}

/// A smooth curve through values at some places of a road.
fn smooth_between(along: &[f64], values: &[f64], at: f64) -> f64 {
    let last = along.len() - 1;
    let i = along.partition_point(|&a| a <= at).clamp(1, last);
    let (a, b) = (i - 1, i);
    let slope = |k: usize| {
        let (p, q) = (k.saturating_sub(1), (k + 1).min(last));
        (values[q] - values[p]) / (along[q] - along[p])
    };
    let length = along[b] - along[a];
    let t = ((at - along[a]) / length).clamp(0.0, 1.0);
    let (t2, t3) = (t * t, t * t * t);
    values[a] * (2.0 * t3 - 3.0 * t2 + 1.0)
        + values[b] * (3.0 * t2 - 2.0 * t3)
        + slope(a) * length * (t3 - 2.0 * t2 + t)
        + slope(b) * length * (t3 - t2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Overrides, RoadDefaults};
    use crate::dem::HeightField;
    use crate::network::{Selection, build_network};
    use crate::osm::{OsmData, Way};
    use geo::Island;

    /// Two bridges over a road, close to each other, one connected to the next:
    /// all heights were flattened before, and make room again together.
    #[test]
    fn stacked_roads_part_and_stay_gentle() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        let nodes = [
            (1, -2500.0, 0.0),
            (2, 2500.0, 0.0),
            (3, 0.0, -2500.0),
            (4, 0.0, -150.0),
            (5, 0.0, 150.0),
            (6, 0.0, 2500.0),
            (7, 60.0, -2500.0),
            (8, 60.0, -150.0),
            (9, 60.0, 150.0),
            (10, 60.0, 2500.0),
        ];
        for (id, x, y) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        let bridge = [("bridge", "yes"), ("layer", "1")];
        type Tag = (&'static str, &'static str);
        let ways: [(&[i64], &[Tag]); 7] = [
            (&[1, 2], &[]),
            (&[3, 4], &[]),
            (&[4, 5], &bridge),
            (&[5, 6], &[]),
            (&[7, 8], &[]),
            (&[8, 9], &bridge),
            (&[9, 10], &[]),
        ];
        for (id, (nodes, tags)) in (1..).zip(ways) {
            let tags = tags.iter().chain(&[("highway", "trunk")]);
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: tags.map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            });
        }
        let net = build_network(
            &osm,
            &projection,
            &RoadDefaults::load(None).unwrap(),
            &Overrides::default(),
            &Selection::default(),
        )
        .unwrap();
        let far = DVec2::splat(3000.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(10.0));
        let (mut roads, crossings) = crate::road::build_roads(&net, &field, &[]);
        assert_eq!(crossings.len(), 2);

        // As if there had been no room at all.
        let stations = crossings.iter().map(|o| {
            [o.upper, o.lower].map(|r| {
                let all = 0..roads[r].intervals.len();
                roads[r].nearest_in(all, o.at).interval
            })
        });
        let stations: Vec<[usize; 2]> = stations.collect();
        for s in roads.iter_mut().flat_map(|r| &mut r.stations) {
            s.up = 10.0;
        }
        let flat: Vec<Overpass> = crossings
            .iter()
            .map(|o| Overpass {
                clearance: 0.0,
                ..*o
            })
            .collect();
        make_room(&mut roads, &net, &flat, &stations, |_| [false; 2]);

        for (o, [a, b]) in flat.iter().zip(stations) {
            let room = roads[o.upper].stations[a].up - roads[o.lower].stations[b].up;
            assert!(room > TOO_LOW, "{room:.2} m of room");
        }
        for road in &roads {
            for (i, w) in road.stations.windows(2).enumerate() {
                let grade = (w[1].up - w[0].up).abs() / (w[1].along - w[0].along);
                let limit = STEEPER * road.attrs(i, &net.attrs).max_grade;
                assert!(grade < 1.1 * limit, "{grade:.3} is steeper than {limit:.3}");
                if w[0].pos.length() > REACH + 100.0 {
                    assert_eq!(w[0].up, 10.0, "moved far away");
                }
            }
        }
    }
}
