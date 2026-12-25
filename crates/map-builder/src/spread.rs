//! Room beside a ramp. The map draws roads as lines, and how wide they are is
//! often only known from their class. So a street that runs beside the ramp of
//! a flyover may partly lie below it, where the ramp is too low to pass under.
//! There both roads move aside until their pavements lie next to each other.

use crate::network::Network;
use crate::road::{Nearby, Road, is_other, per_station};
use glam::DVec2;
use std::collections::{BTreeMap, BTreeSet};

/// Pavements that cover each other with a step like this between them are in
/// the way of each other. Below it is no kerb, above it one can pass.
const STEP: std::ops::Range<f64> = 0.25..5.2;
/// They cover each other by at least this much, and are this far apart later.
const OVERLAP: f64 = 0.3;
const GAP: f64 = 0.35;
/// Roads whose centre lines are closer than this lie on top of each other on
/// purpose, one on pillars.
const STACKED: f64 = 1.2;
/// Cosine of the angle between roads that run beside each other.
const BESIDE: f64 = 0.94;
/// Nothing moves further than this, nor faster per metre along the road.
const FURTHEST: f64 = 3.6;
const FASTEST: f64 = 0.09;
/// Roads move this far around such a place, in metres.
const REACH: f64 = 90.0;
const ROUNDS: usize = 240;

/// Two roads that should lie beside each other: station `i` of road `c`, and
/// the closest interval of road `r`.
struct Pair {
    c: usize,
    i: usize,
    r: usize,
    k: usize,
    /// How much of the way the first one goes.
    share: f64,
    /// How far they may cover each other, less than nothing for a gap.
    allowed: f64,
}

/// How far to move every station of the roads that have to. The heights of the
/// roads tell where that is.
pub fn spread(roads: &[Road], net: &Network, at_port: &[[bool; 2]]) -> BTreeMap<usize, Vec<DVec2>> {
    let nearby = Nearby::new(roads);
    // The closest interval of every road beside a station.
    let beside = |c: usize, i: usize| -> Vec<(usize, usize, f64)> {
        let s = &roads[c].stations[i];
        let mut best: BTreeMap<usize, (f64, usize, f64)> = BTreeMap::new();
        for (r, k) in nearby.around(s.pos).filter(|n| is_other(c, i, n.0, n.1)) {
            let n = roads[r].nearest_on(k, s.pos);
            // What moves aside may come closer to the next one.
            let near = s.half_width + roads[r].half_width(&n) + FURTHEST;
            if n.distance < near && best.get(&r).is_none_or(|b| n.distance < b.0) {
                best.insert(r, (n.distance, k, n.t));
            }
        }
        let all = best.into_iter().map(|(r, (_, k, t))| (r, k, t));
        all.filter(|&(r, k, t)| {
            let o = roads[r].at(k, t);
            s.right.dot(o.right).abs() > BESIDE
        })
        .collect()
    };
    let merged = |a: usize, i: usize, b: usize| {
        let last = roads[a].stations.len() - 1;
        let mut ends = roads[a].merges.iter().zip([i, last - i]);
        ends.any(|(m, k)| m.is_some_and(|m| m.main == b && k <= m.parts))
    };
    // Signed step from the second road to the first, in the middle of what both
    // cover, and how much that is.
    let step = |c: usize, i: usize, (r, k, t): (usize, usize, f64)| {
        let (s, o) = (&roads[c].stations[i], roads[r].at(k, t));
        let distance = s.pos.distance(o.pos);
        let over = s.half_width + o.half_width - distance;
        let side = (o.pos - s.pos).normalize_or_zero();
        let share = (distance + s.half_width - o.half_width) / 2.0;
        let middle = s.pos + side * share.clamp(0.0, s.half_width);
        let height = |s: &crate::road::RoadStation| {
            let across = (middle - s.pos).dot(s.right);
            let slope = if across > 0.0 {
                s.right_slope
            } else {
                s.left_slope
            };
            s.up + slope * across.abs()
        };
        (height(s) - height(&o), over, distance)
    };
    let found: Vec<Vec<Vec<(usize, usize, f64)>>> = per_station(roads, beside);

    // Places where one is in the way of the other.
    let mut tight: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    let mut pairs_in_trouble: BTreeSet<[usize; 2]> = BTreeSet::new();
    for (c, stations) in found.iter().enumerate() {
        for (i, list) in stations.iter().enumerate() {
            for &(r, k, t) in list {
                let (step, over, distance) = step(c, i, (r, k, t));
                let bad = STEP.contains(&step.abs()) && over > OVERLAP && distance > STACKED;
                if bad && !merged(c, i, r) && !merged(r, k, c) {
                    tight.entry(c).or_default().insert(i);
                    tight.entry(r).or_default().insert(k);
                    pairs_in_trouble.insert([c.min(r), c.max(r)]);
                }
            }
        }
    }
    if tight.is_empty() {
        return BTreeMap::new();
    }

    let near_trouble = |c: usize, i: usize| {
        let along = |i: usize| roads[c].stations[i].along;
        tight.get(&c).is_some_and(|all| {
            let after = all.range(i..).next();
            let before = all.range(..=i).next_back();
            let mut both = after.into_iter().chain(before);
            both.any(|&n| (along(n) - along(i)).abs() < REACH)
        })
    };
    let rank = |c: usize, i: usize| {
        let a = roads[c].attrs(i.min(roads[c].intervals.len() - 1), &net.attrs);
        (a.link, a.class as u8)
    };
    let mut pairs = Vec::new();
    let mut moving: BTreeMap<usize, Vec<DVec2>> = BTreeMap::new();
    // Places that may move on each road, as metres along it and how far.
    let mut places: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
    for &c in tight.keys() {
        for (i, list) in found[c].iter().enumerate() {
            for &(r, k, t) in list {
                if !near_trouble(c, i) || merged(c, i, r) || merged(r, k, c) {
                    continue;
                }
                let (step, over, distance) = step(c, i, (r, k, t));
                if distance < STACKED || step.abs() >= STEP.end {
                    continue;
                }
                let trouble = pairs_in_trouble.contains(&[c.min(r), c.max(r)]);
                let share = match rank(c, i).cmp(&rank(r, k)) {
                    std::cmp::Ordering::Less => 0.3,
                    std::cmp::Ordering::Equal => 0.5,
                    std::cmp::Ordering::Greater => 0.7,
                };
                pairs.push(Pair {
                    c,
                    i,
                    r,
                    k,
                    share,
                    allowed: if trouble { -GAP } else { over.max(-GAP) },
                });
                for (road, i) in [(c, i), (r, k), (r, k + 1)] {
                    let still = || vec![DVec2::ZERO; roads[road].stations.len()];
                    moving.entry(road).or_insert_with(still);
                    let place = (roads[road].stations[i].along, FURTHEST);
                    places.entry(road).or_default().push(place);
                }
            }
        }
    }

    follow(net, roads, &mut places);
    for &c in places.keys() {
        let still = || vec![DVec2::ZERO; roads[c].stations.len()];
        moving.entry(c).or_insert_with(still);
    }
    // Whoever ends on a road that moves goes with it.
    let mut joints = Vec::new();
    for (node, junction) in &net.junctions {
        let through = junction.through.map(|(c, _)| (c, roads[c].passes[node]));
        let through = through.filter(|t| moving.contains_key(&t.0));
        let arms = junction.arms.iter().map(|&(c, end)| {
            let last = roads[c].stations.len() - 1;
            (c, end * last)
        });
        let arms: Vec<(usize, usize)> = arms.collect();
        if let Some(main) = through {
            for &(c, _) in &arms {
                let still = || vec![DVec2::ZERO; roads[c].stations.len()];
                moving.entry(c).or_insert_with(still);
            }
            joints.push((Some(main), arms));
        } else if arms.iter().any(|a| moving.contains_key(&a.0)) {
            joints.push((None, arms));
        }
    }
    let fixed = |c: usize, i: usize| {
        let road = &roads[c];
        let last = road.stations.len() - 1;
        let end = usize::from(i == last);
        road.closed || ((i == 0 || i == last) && (road.ends[end].is_none() || at_port[c][end]))
    };

    for round in 0..ROUNDS {
        // At the end only the shape of the roads counts.
        if round + 6 < ROUNDS {
            let mut push: BTreeMap<(usize, usize), (DVec2, f64)> = BTreeMap::new();
            for p in &pairs {
                let (s, o) = (&roads[p.c].stations[p.i], &roads[p.r]);
                let own = s.pos + moving[&p.c][p.i];
                let [a, b] = [p.k, p.k + 1].map(|k| o.stations[k].pos + moving[&p.r][k]);
                let line = b - a;
                let t = ((own - a).dot(line) / line.length_squared().max(1e-9)).clamp(0.0, 1.0);
                let away = own - a.lerp(b, t);
                let wide = o.stations[p.k]
                    .half_width
                    .max(o.stations[p.k + 1].half_width);
                let over = s.half_width + wide - away.length() - p.allowed;
                if over <= 0.0 {
                    continue;
                }
                let by = away.normalize_or_zero() * over * 0.6;
                let mut add = |c: usize, i: usize, by: DVec2| {
                    let all = push.entry((c, i)).or_default();
                    *all = (all.0 + by, all.1 + 1.0);
                };
                add(p.c, p.i, by * p.share);
                add(p.r, p.k, -by * (1.0 - p.share));
                add(p.r, p.k + 1, -by * (1.0 - p.share));
            }
            for ((c, i), (by, count)) in push {
                let all = moving.get_mut(&c).expect("both roads of a pair move");
                all[i] = (all[i] + by / count).clamp_length_max(FURTHEST);
            }
        }
        for (&c, moved) in &mut moving {
            settle(&roads[c], moved, |i| fixed(c, i));
        }
        for (main, arms) in &joints {
            let by = main.map_or(DVec2::ZERO, |(c, i)| moving[&c][i]);
            for &(c, i) in arms.iter().filter(|a| !fixed(a.0, a.1)) {
                if let Some(moved) = moving.get_mut(&c) {
                    moved[i] = by;
                }
            }
        }
    }
    moving.retain(|_, moved| moved.iter().any(|m| m.length() > 0.02));
    moving
}

/// Adds the ends of roads that end on a road that may move, of those that end on
/// these, and so on, until nothing moves there any more.
fn follow(net: &Network, roads: &[Road], places: &mut BTreeMap<usize, Vec<(f64, f64)>>) {
    const LEAST: f64 = 0.05;
    let most = |places: &BTreeMap<usize, Vec<(f64, f64)>>, c: usize, along: f64| {
        let there = places.get(&c).into_iter().flatten();
        let there = there.map(|&(at, far)| far - FASTEST * (at - along).abs());
        there.fold(0.0, f64::max)
    };
    loop {
        let mut more = false;
        for (node, junction) in &net.junctions {
            let Some((main, _)) = junction.through.filter(|t| places.contains_key(&t.0)) else {
                continue;
            };
            let by = most(
                places,
                main,
                roads[main].stations[roads[main].passes[node]].along,
            );
            if by < LEAST {
                continue;
            }
            for &(arm, end) in &junction.arms {
                let along = end as f64 * roads[arm].length();
                if most(places, arm, along) < by - 1e-6 {
                    places.entry(arm).or_default().push((along, by));
                    more = true;
                }
            }
        }
        if !more {
            return;
        }
    }
}

/// Keeps a road from moving aside too suddenly, and rounds its new shape.
fn settle(road: &Road, moved: &mut [DVec2], fixed: impl Fn(usize) -> bool) {
    let last = moved.len() - 1;
    for i in (0..=last).filter(|&i| fixed(i)) {
        moved[i] = DVec2::ZERO;
    }
    let most = |i: usize| FASTEST * (road.stations[i + 1].along - road.stations[i].along);
    for i in 0..last {
        moved[i + 1] = moved[i] + (moved[i + 1] - moved[i]).clamp_length_max(most(i));
    }
    for i in (0..last).rev() {
        moved[i] = moved[i + 1] + (moved[i] - moved[i + 1]).clamp_length_max(most(i));
    }
    for _ in 0..2 {
        let before = moved.to_vec();
        for i in 1..last {
            moved[i] = before[i].lerp((before[i - 1] + before[i + 1]) / 2.0, 0.7);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Overrides, RoadDefaults};
    use crate::dem::HeightField;
    use crate::network::{Selection, build_network};
    use crate::osm::{OsmData, Way};
    use geo::Island;

    /// A ramp of a flyover, drawn 5 m beside a street.
    #[test]
    fn a_street_makes_room_for_the_ramp_beside_it() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        let nodes = [
            (1, 0.0, -900.0),
            (2, 0.0, -700.0),
            (3, 0.0, 900.0),
            (4, 5.0, -900.0),
            (5, 5.0, -700.0),
            (6, 5.0, 900.0),
            (7, -300.0, -700.0),
            (8, 300.0, -700.0),
        ];
        for (id, x, y) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        // A road across connects both.
        let ways: [&[i64]; 3] = [&[1, 2, 3], &[4, 5, 6], &[7, 2, 5, 8]];
        for (id, nodes) in (1..).zip(ways) {
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: [("highway", "secondary")]
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .into_iter()
                    .collect(),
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
        let far = DVec2::splat(1500.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(10.0));
        let (mut roads, _) = crate::road::build_roads(&net, &field, &[]);
        let ends = vec![[false; 2]; roads.len()];
        assert!(spread(&roads, &net, &ends).is_empty(), "level roads move");

        let near = |r: &Road| {
            r.stations
                .iter()
                .any(|s| s.pos.y.abs() < 10.0 && (2.0..8.0).contains(&s.pos.x))
        };
        let ramp = roads.iter().position(near).expect("the ramp");
        for s in &mut roads[ramp].stations {
            s.up += (2.5 - (s.pos.y.abs() / 100.0)).clamp(0.0, 2.0);
        }
        let moved = spread(&roads, &net, &ends);
        for (&c, by) in &moved {
            let road = &roads[c];
            for (i, w) in by.windows(2).enumerate() {
                let along = road.stations[i + 1].along - road.stations[i].along;
                assert!((w[1] - w[0]).length() < 1.2 * FASTEST * along, "a kink");
            }
            for (s, by) in road.stations.iter().zip(by) {
                assert!(by.length() <= FURTHEST + 1e-9);
                assert!(s.pos.y.abs() < 450.0 || by.length() < 0.3, "far away");
            }
        }
        let middle = |c: usize| {
            let road = &roads[c];
            let near = |i: &usize| road.stations[*i].pos.y.abs();
            let i = (0..road.stations.len()).min_by(|a, b| near(a).total_cmp(&near(b)));
            let i = i.expect("no road is empty");
            let by = moved.get(&c).map_or(DVec2::ZERO, |m| m[i]);
            (road.stations[i].pos + by, road.stations[i].half_width)
        };
        let is_street = |r: &Road| {
            r.stations
                .iter()
                .any(|s| s.pos.y.abs() < 10.0 && s.pos.x.abs() < 2.0)
        };
        let street = roads.iter().position(is_street).expect("the street");
        let (a, b) = (middle(ramp), middle(street));
        let room = a.0.distance(b.0) - a.1 - b.1;
        assert!(room > 0.0, "they still cover each other by {:.2} m", -room);
    }

    /// C ends on A, and D on C close to that, but D's junction has the lowest id.
    #[test]
    fn a_road_follows_the_road_that_follows() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        let nodes = [
            (100, 9.0, 0.0),
            (200, 0.0, 0.0),
            (301, 0.0, -300.0),
            (302, 0.0, 300.0),
            (303, 300.0, 0.0),
            (304, 9.0, 300.0),
        ];
        for (id, x, y) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        let ways: [(i64, &[i64], &str); 3] = [
            (1, &[301, 200, 302], "primary"),
            (2, &[200, 100, 303], "secondary"),
            (3, &[100, 304], "tertiary"),
        ];
        for (id, nodes, class) in ways {
            osm.ways.push(Way {
                id,
                nodes: nodes.to_vec(),
                tags: [("highway".to_string(), class.to_string())].into(),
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
        let far = DVec2::splat(600.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(5.0));
        let (roads, _) = crate::road::build_roads(&net, &field, &[]);
        let of = |way: i64| {
            let is = |r: &Road| net.attrs[r.intervals[0].0].way == way;
            roads.iter().position(is).unwrap()
        };
        let middle = roads[of(1)].length() / 2.0;
        let mut places = BTreeMap::from([(of(1), vec![(middle, FURTHEST)])]);
        follow(&net, &roads, &mut places);
        let most = |way: i64| places[&of(way)].iter().map(|p| p.1).fold(0.0, f64::max);
        assert!((most(2) - FURTHEST).abs() < 0.2, "{}", most(2));
        assert!(
            (most(3) - (FURTHEST - 9.0 * FASTEST)).abs() < 0.3,
            "{}",
            most(3)
        );
    }
}
