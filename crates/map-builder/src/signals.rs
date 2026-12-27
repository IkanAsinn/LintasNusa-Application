//! Who goes first at a junction: the main road, or whoever has green.
//!
//! Traffic lights come from OSM `highway=traffic_signals`. Which roads have
//! green together, for how long, and where the poles stand is a guess: OSM does
//! not know it.

use crate::build::yaw_units;
use crate::lanes::Lane;
use crate::network::Network;
use crate::osm::OsmData;
use crate::road::Road;
use crate::site::Forecourts;
use crate::terrain::{Ground, hash01};
use geo::{ChunkId, Island, Mercator, WorldPos};
use glam::DVec2;
use map_format::*;
use std::collections::{BTreeMap, BTreeSet};

/// A sign or light mapped on a road belongs to a junction at most this far on.
const SIGN_REACH: f64 = 50.0;
/// Two paths whose centre lines come nearer than this cannot be used together.
const CLEARANCE: f64 = 2.4;
const YELLOW: u8 = 3;
const ALL_RED: u8 = 2;
/// A phase is stored as eight bits.
const MAX_GROUPS: usize = 8;
/// From the outer edge of the shoulder to the middle of a pole.
const POLE_CLEARANCE: f64 = 0.6;
/// How far the arm of a pole reaches to its lights.
const ARM: f64 = 3.6;

/// One side from which a junction is reached: the number of the junction, the
/// road and [`Lane::arm`].
type Side = (u32, usize, u8);

/// What OSM says about right of way.
#[derive(Debug, Default)]
pub struct Signs {
    signalled: BTreeSet<u32>,
    yields: BTreeSet<Side>,
}

/// Lanes that reach a junction together and always see the same light.
#[derive(Clone, Debug)]
pub struct Approach {
    pub road: usize,
    pub arm: u8,
    pub lanes: Vec<usize>,
    /// Station where the lanes end.
    pub station: usize,
}

impl Approach {
    /// 1 when driving with the stations, -1 against them.
    fn sense(&self) -> f64 {
        if matches!(self.arm, 0 | 3) { 1.0 } else { -1.0 }
    }
}

/// Lights of one junction before the poles have a place.
#[derive(Clone, Debug)]
pub struct Lights {
    pub junction: u32,
    pub node: i64,
    /// One group each, in this order.
    pub approaches: Vec<Approach>,
    pub phases: Vec<SignalPhase>,
    pub offset_s: u8,
}

/// Signs and lights stand on the junction itself or on a road shortly before it.
///
/// `clusters` as from [`crate::lanes::cluster_junctions`].
pub fn read_signs(
    osm: &OsmData,
    projection: &Mercator,
    net: &Network,
    clusters: &BTreeMap<i64, i64>,
) -> Signs {
    let number = numbers(net, clusters);
    let mut signs = Signs::default();
    for (c, chain) in net.chains.iter().enumerate() {
        let last = chain.nodes.len() - 1;
        for (i, node) in chain.nodes.iter().enumerate() {
            let Some(tags) = osm.node_tags.get(node) else {
                continue;
            };
            let light = match tags.get("highway").map(String::as_str) {
                Some("traffic_signals") => true,
                Some("give_way" | "stop") => false,
                _ => continue,
            };
            if let Some(&junction) = number.get(node) {
                // A sign on the junction itself does not say whom it is for.
                if light {
                    signs.signalled.insert(junction);
                }
                continue;
            }
            // Which drivers it is for, as seen along the chain.
            let (attr, reversed) = chain.spans[i.min(last - 1)];
            let tagged = tags
                .get("traffic_signals:direction")
                .or_else(|| tags.get("direction"));
            let along_way = match tagged.map(String::as_str) {
                Some("forward") => 1,
                Some("backward") => -1,
                _ => net.attrs[attr].oneway,
            };
            let along = if reversed { -along_way } else { along_way };
            let at = projection.forward(osm.nodes[node]);
            let next_junction = |sense: i8| {
                let (mut k, mut from, mut walked) = (i, at, 0.0);
                loop {
                    k = k.checked_add_signed(isize::from(sense))?;
                    let p = *chain.points.get(k)?;
                    walked += p.distance(from);
                    from = p;
                    if walked > SIGN_REACH {
                        return None;
                    }
                    if let Some(&junction) = number.get(&chain.nodes[k]) {
                        let arm = match (k, sense) {
                            (0, _) => 2,
                            (k, _) if k == last => 3,
                            (_, 1) => 0,
                            _ => 1,
                        };
                        return Some((walked, (junction, c, arm)));
                    }
                }
            };
            let nearest = [1, -1]
                .into_iter()
                .filter(|&s| along == 0 || s == along)
                .filter_map(next_junction)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            // Far from any junction it is a crossing for people on foot.
            let Some((_, side)) = nearest else { continue };
            if light {
                signs.signalled.insert(side.0);
            } else {
                signs.yields.insert(side);
            }
        }
    }
    signs
}

/// Number of the junction that every node belongs to.
fn numbers(net: &Network, clusters: &BTreeMap<i64, i64>) -> BTreeMap<i64, u32> {
    let own: BTreeMap<i64, u32> = net.junctions.keys().copied().zip(0..).collect();
    clusters.iter().map(|(&n, to)| (n, own[to])).collect()
}

/// The sides of a junction that belong to its main road.
///
/// Usually that is the road going through. If exactly two sides are of the
/// highest class, the main road is those two, even if it turns here.
fn main_sides(net: &Network, roads: &[Road], nodes: &[i64], number: u32) -> BTreeSet<Side> {
    let mut sides: Vec<(RoadClass, bool, Side)> = Vec::new();
    let mut add = |road: usize, interval: usize, arm: u8| {
        let a = roads[road].attrs(interval, &net.attrs);
        sides.push((a.class, a.roundabout, (number, road, arm)));
    };
    for node in nodes {
        let junction = &net.junctions[node];
        if let Some((road, _)) = junction.through {
            let at = roads[road].passes[node];
            add(road, at - 1, 0);
            add(road, at, 1);
        }
        for &(road, end) in &junction.arms {
            let last = roads[road].intervals.len() - 1;
            add(road, if end == 0 { 0 } else { last }, 2 + end as u8);
        }
    }
    let set = |keep: &dyn Fn(&(RoadClass, bool, Side)) -> bool| -> BTreeSet<Side> {
        sides.iter().filter(|s| keep(s)).map(|s| s.2).collect()
    };
    let ring = set(&|s| s.1);
    if !ring.is_empty() {
        return ring;
    }
    let highest = sides.iter().map(|s| s.0).min().expect("junction has sides");
    let top = set(&|s| s.0 == highest);
    if top.len() == 2 {
        return top;
    }
    let through = set(&|s| s.2.2 < 2);
    match (through.is_empty(), top.len()) {
        (false, _) => through,
        (true, 1) => top,
        _ => BTreeSet::new(),
    }
}

/// Decides [`Lane::control`] for every lane that ends at a junction, marks the
/// stop lines and returns the lights. Junctions with more approaches than a
/// plan can hold get none and are listed in the second result.
pub fn control_junctions(
    net: &Network,
    roads: &mut [Road],
    lanes: &mut [Lane],
    signs: &Signs,
    clusters: &BTreeMap<i64, i64>,
) -> (Vec<Lights>, Vec<i64>) {
    let mut approaches: BTreeMap<u32, BTreeMap<(usize, u8), Approach>> = BTreeMap::new();
    for (l, lane) in lanes.iter().enumerate() {
        let (LaneKind::Drive, Some(junction)) = (lane.kind, lane.junction) else {
            continue;
        };
        if lane.next.is_empty() {
            continue;
        }
        let list = approaches.entry(junction).or_default();
        list.entry((lane.road, lane.arm))
            .or_insert_with(|| Approach {
                road: lane.road,
                arm: lane.arm,
                lanes: Vec::new(),
                station: lane.stations[1],
            })
            .lanes
            .push(l);
    }
    let mut members: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for (&node, &leader) in clusters {
        members.entry(leader).or_default().push(node);
    }
    let (mut lights, mut too_big) = (Vec::new(), Vec::new());
    for (&node, number) in net.junctions.keys().zip(0..) {
        let Some(list) = approaches.remove(&number) else {
            continue;
        };
        let list: Vec<Approach> = list.into_values().collect();
        let signalled = signs.signalled.contains(&number);
        if signalled && list.len() <= MAX_GROUPS {
            for (group, a) in list.iter().enumerate() {
                for &l in &a.lanes {
                    lanes[l].control = LaneControl::Signal(group as u8);
                }
                roads[a.road].stops.push(a.station);
            }
            let phases = plan_phases(net, roads, lanes, &list);
            let changes = f64::from(YELLOW + ALL_RED);
            let cycle: f64 = phases.iter().map(|p| f64::from(p.green_s) + changes).sum();
            lights.push(Lights {
                junction: number,
                node,
                approaches: list,
                phases,
                offset_s: (hash01(node, 0, 41) * cycle.min(255.0)) as u8,
            });
            continue;
        }
        if signalled {
            too_big.push(node);
        }
        let nodes = members.get(&node).map_or(&[][..], Vec::as_slice);
        let main = main_sides(net, roads, nodes, number);
        for a in &list {
            let side = (number, a.road, a.arm);
            if signs.yields.contains(&side) || !main.contains(&side) {
                for &l in &a.lanes {
                    lanes[l].control = LaneControl::GiveWay;
                }
            }
        }
    }
    (lights, too_big)
}

/// Do two paths through a junction cross, touch or end in the same lane?
fn paths_conflict(a: &Lane, b: &Lane) -> bool {
    if a.next.iter().any(|n| b.next.contains(n)) {
        return true;
    }
    let to_segment = |p: DVec2, s: &[WorldPos]| {
        let (from, d) = (s[0].plane(), s[1].plane() - s[0].plane());
        let t = ((p - from).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
        p.distance(from + d * t)
    };
    // Points are at most 2 m apart, so crossing lines always come this near.
    let near = |x: &Lane, y: &Lane| {
        x.points.iter().any(|p| {
            y.points
                .windows(2)
                .any(|s| to_segment(p.plane(), s) < CLEARANCE)
        })
    };
    near(a, b) || near(b, a)
}

/// Puts approaches that cannot meet into one phase; the others follow one after
/// the other, as is usual in Indonesia. Nobody with green has to yield.
fn plan_phases(
    net: &Network,
    roads: &[Road],
    lanes: &[Lane],
    approaches: &[Approach],
) -> Vec<SignalPhase> {
    let paths = |a: &Approach| -> Vec<&Lane> {
        let next = a.lanes.iter().flat_map(|&l| &lanes[l].next);
        next.map(|&n| &lanes[n]).collect()
    };
    let conflict = |a: usize, b: usize| {
        let (a, b) = (paths(&approaches[a]), paths(&approaches[b]));
        a.iter().any(|x| b.iter().any(|y| paths_conflict(x, y)))
    };
    let mut phases: Vec<Vec<usize>> = Vec::new();
    for g in 0..approaches.len() {
        match phases
            .iter_mut()
            .find(|p| p.iter().all(|&o| !conflict(o, g)))
        {
            Some(phase) => phase.push(g),
            None => phases.push(vec![g]),
        }
    }
    let green = |g: usize| {
        let a = &approaches[g];
        let road = &roads[a.road];
        let interval = if a.sense() > 0.0 {
            a.station - 1
        } else {
            a.station
        };
        let attrs = road.attrs(interval, &net.attrs);
        match (attrs.class, attrs.lanes) {
            (RoadClass::Residential | RoadClass::Service | RoadClass::Track, _) | (_, 1) => 15,
            (RoadClass::Tertiary, _) => 18,
            (RoadClass::Secondary, _) => 20,
            _ => 25,
        }
    };
    phases
        .iter()
        .map(|p| SignalPhase {
            groups: p.iter().fold(0, |bits, g| bits | 1 << g),
            green_s: p.iter().map(|&g| green(g)).max().expect("not empty"),
        })
        .collect()
}

/// A pole with lights in world coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Pole {
    pub at: WorldPos,
    /// Driving direction of those who look at it.
    pub ahead: DVec2,
    pub group: u8,
    pub over_road: bool,
}

/// Every approach gets a pole on its left at the stop line, and one with an arm
/// over the road behind the junction, where the first in line can see it.
pub fn place_poles(
    lights: &Lights,
    net: &Network,
    roads: &[Road],
    lanes: &[Lane],
    ground: &Ground,
    courts: &Forecourts,
) -> Vec<Pole> {
    let mut poles: Vec<Pole> = Vec::new();
    for (group, a) in lights.approaches.iter().enumerate() {
        let road = &roads[a.road];
        let end = &road.stations[a.station];
        let ahead = end.forward() * a.sense();
        let free = |p: DVec2, poles: &[Pole]| {
            ground.road_distance(p) >= end.shoulders[0].min(0.8) + 0.3
                && courts.distance(p) > 0.5
                && poles.iter().all(|o| o.at.plane().distance(p) > 1.0)
        };
        let pole = |p: DVec2, over_road: bool, on_bridge: bool| Pole {
            // On a bridge the ground is far below.
            at: WorldPos::new(
                p.x,
                p.y,
                if on_bridge {
                    end.up
                } else {
                    ground.height(p) - 0.05
                },
            ),
            ahead,
            group: group as u8,
            over_road,
        };
        // Beside a road: a number of stations on in driving direction, left (1)
        // or right (-1) of its drivers.
        let beside = |road: &Road, from: usize, sense: f64, steps: isize, left: f64| {
            let last = road.stations.len() as isize - 1;
            let i = (from as isize + steps * sense as isize).clamp(0, last) as usize;
            let s = &road.stations[i];
            let side = -left * sense;
            (s.offset(side * (s.outer(side) + POLE_CLEARANCE)), i)
        };
        let on_bridge = |road: &Road, i: usize| {
            let i = i.min(road.intervals.len() - 1);
            road.attrs(i, &net.attrs).bridge
        };
        let near = |left: f64, poles: &[Pole]| {
            // Back from the stop line until nothing is in the way.
            let spots = (0..4).map(|k| beside(road, a.station, a.sense(), -k, left).0);
            spots.clone().find(|&p| free(p, poles)).or_else(|| {
                // Better on somebody's forecourt than nowhere.
                (left > 0.0).then(|| spots.clone().next()).flatten()
            })
        };
        let bridge = on_bridge(road, a.station);

        // Straight on, at the left of the road behind the junction.
        let exit = a.lanes.iter().flat_map(|&l| &lanes[l].next).find_map(|&n| {
            let out = &lanes[*lanes[n].next.first()?];
            let sense = if out.stations[1] > out.stations[0] {
                1.0
            } else {
                -1.0
            };
            let s = &roads[out.road].stations[out.stations[0]];
            (s.forward().dot(ahead) * sense > 0.8).then_some((out, sense))
        });
        let far = match exit {
            Some((out, sense)) => (0..4)
                .map(|k| beside(&roads[out.road], out.stations[0], sense, k, 1.0))
                .filter(|&(_, i)| !on_bridge(&roads[out.road], i))
                .map(|(p, _)| p)
                .find(|&p| free(p, &poles)),
            // The road ends here: opposite, on the far side of the main road.
            None => net.junctions[&lights.node].through.and_then(|(main, _)| {
                let main = &roads[main];
                let at = main.passes[&lights.node];
                let s = &main.stations[at];
                let side = s.right.dot(ahead).signum();
                // Stations run to the left of the drivers, or to their right.
                let to_left = s.forward().dot(ahead.perp()).signum();
                let steps = (ARM / crate::road::STATION_SPACING).round() as isize;
                (steps..steps + 4)
                    .map(|k| {
                        let i = at.saturating_add_signed(k * to_left as isize);
                        let s = &main.stations[i.min(main.stations.len() - 1)];
                        s.offset(side * (s.outer(side) + POLE_CLEARANCE))
                    })
                    .find(|&p| free(p, &poles))
            }),
        };
        let left = near(1.0, &poles).expect("falls back to the first spot");
        poles.push(pole(left, far.is_none(), bridge));
        match far {
            Some(p) => poles.push(pole(p, true, false)),
            None => {
                if let Some(p) = near(-1.0, &poles) {
                    poles.push(pole(p, false, bridge));
                }
            }
        }
    }
    poles
}

/// The plan as it is stored, in the chunk that holds the junction.
pub fn finish(
    lights: &Lights,
    poles: &[Pole],
    net: &Network,
    roads: &[Road],
    island: Island,
) -> (ChunkId, SignalPlan) {
    let junction = &net.junctions[&lights.node];
    let middle = match (junction.through, &lights.approaches[0]) {
        (Some((road, _)), _) => roads[road].stations[roads[road].passes[&lights.node]],
        (None, a) => {
            let s = &roads[a.road].stations;
            if a.sense() > 0.0 {
                s[s.len() - 1]
            } else {
                s[0]
            }
        }
    };
    let id = ChunkId::containing(island, middle.pos);
    let origin = id.origin();
    let plan = SignalPlan {
        junction: lights.junction,
        middle: QPoint::from_world(WorldPos::new(middle.pos.x, middle.pos.y, middle.up), origin),
        offset_s: lights.offset_s,
        yellow_s: YELLOW,
        clear_s: ALL_RED,
        phases: lights.phases.clone(),
        heads: poles
            .iter()
            .map(|p| SignalHead {
                position: QPoint::from_world(p.at, origin),
                yaw: yaw_units(p.ahead),
                group: p.group,
                over_road: p.over_road,
            })
            .collect(),
    };
    (id, plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Overrides, RoadDefaults};
    use crate::dem::HeightField;
    use crate::junction::{Mouth, build_mouths};
    use crate::lanes::{build_lanes, cluster_junctions};
    use crate::network::{Selection, build_network};
    use crate::osm::Way;

    type Tags<'a> = &'a [(&'a str, &'a str)];

    struct Town {
        net: Network,
        roads: Vec<Road>,
        lanes: Vec<Lane>,
        lights: Vec<Lights>,
        field: HeightField,
        mouths: Vec<Mouth>,
    }

    /// Flat land with nodes given in metres.
    fn town(nodes: &[(i64, f64, f64, Tags)], ways: &[(&[i64], Tags)]) -> Town {
        let projection = Island::Java.projection();
        let own = |tags: Tags| -> crate::osm::Tags {
            tags.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let mut osm = OsmData::default();
        for &(id, x, y, tags) in nodes {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
            if !tags.is_empty() {
                osm.node_tags.insert(id, own(tags));
            }
        }
        for (i, (nodes, tags)) in ways.iter().enumerate() {
            osm.ways.push(Way {
                id: i as i64 + 1,
                nodes: nodes.to_vec(),
                tags: own(tags),
            });
        }
        let defaults = RoadDefaults::load(None).unwrap();
        let net = build_network(
            &osm,
            &projection,
            &defaults,
            &Overrides::default(),
            &Selection::default(),
        )
        .unwrap();
        let far = DVec2::splat(600.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(5.0));
        let (mut roads, _) = crate::road::build_roads(&net, &field, &[]);
        let mouths = build_mouths(&net, &mut roads, defaults.corner_radius_m);
        crate::passing::mark_passing(&net, &mut roads);
        let clusters = cluster_junctions(&net, &roads);
        let mut lanes = build_lanes(&net, &roads, &clusters);
        let signs = read_signs(&osm, &projection, &net, &clusters);
        let (lights, too_big) = control_junctions(&net, &mut roads, &mut lanes, &signs, &clusters);
        assert!(too_big.is_empty());
        Town {
            net,
            roads,
            lanes,
            lights,
            field,
            mouths,
        }
    }

    impl Town {
        /// Control of the lanes that reach junction 0, by the side of the
        /// junction they come from.
        fn from(&self, side: DVec2) -> BTreeSet<String> {
            let lanes = self.lanes.iter().filter(|l| l.junction == Some(0));
            lanes
                .filter(|l| l.kind == LaneKind::Drive)
                .filter(|l| l.points[0].plane().normalize().dot(side) > 0.8)
                .map(|l| format!("{:?}", l.control))
                .collect()
        }

        fn poles(&self) -> Vec<Pole> {
            let courts = Forecourts::default();
            let harbours = crate::port::Harbours::default();
            let landmarks = crate::landmark::Landmarks::default();
            let mapped = crate::mapped::Mapped::default();
            let ground = Ground::new(
                &self.field,
                &self.roads,
                &self.net.attrs,
                &self.mouths,
                &courts,
                &harbours,
                &landmarks,
                &mapped,
                70.0,
            );
            place_poles(
                &self.lights[0],
                &self.net,
                &self.roads,
                &self.lanes,
                &ground,
                &courts,
            )
        }

        /// No two paths with green together may meet, and every approach gets
        /// its turn and a pole to look at.
        fn check_lights(&self) {
            let lights = &self.lights[0];
            for (p, phase) in lights.phases.iter().enumerate() {
                let open: Vec<&Approach> = (0..lights.approaches.len())
                    .filter(|g| phase.groups >> g & 1 != 0)
                    .map(|g| &lights.approaches[g])
                    .collect();
                assert!(!open.is_empty() && phase.green_s >= 10, "phase {p}");
                for (i, a) in open.iter().enumerate() {
                    for b in &open[i + 1..] {
                        for x in a.lanes.iter().flat_map(|&l| &self.lanes[l].next) {
                            for y in b.lanes.iter().flat_map(|&l| &self.lanes[l].next) {
                                assert!(!paths_conflict(&self.lanes[*x], &self.lanes[*y]));
                            }
                        }
                    }
                }
            }
            let all = lights.phases.iter().fold(0, |bits, p| bits | p.groups);
            assert_eq!(u32::from(all), (1 << lights.approaches.len()) - 1);

            let poles = self.poles();
            for (g, a) in lights.approaches.iter().enumerate() {
                let own: Vec<&Pole> = poles.iter().filter(|p| p.group == g as u8).collect();
                assert_eq!(own.len(), 2, "approach {a:?}");
                assert_eq!(own.iter().filter(|p| p.over_road).count(), 1);
                let end = &self.roads[a.road].stations[a.station];
                let left = (own[0].at.plane() - end.pos).dot(own[0].ahead.perp());
                assert!(left > end.outer(-1.0), "{left}");
                for l in &a.lanes {
                    assert_eq!(self.lanes[*l].control, LaneControl::Signal(g as u8));
                }
            }
            for p in &poles {
                for m in &self.mouths {
                    assert!(m.distance(p.at.plane()) > 0.5);
                }
                for r in &self.roads {
                    let n = r.nearest_in(0..r.intervals.len(), p.at.plane());
                    assert!(n.distance > r.at(n.interval, n.t).half_width + 0.5);
                }
            }
        }
    }

    const PRIMARY: Tags = &[("highway", "primary")];
    const VILLAGE: Tags = &[("highway", "residential")];
    const LIGHTS: Tags = &[("highway", "traffic_signals")];
    const WEST: (i64, f64, f64, Tags) = (1, -300.0, 0.0, &[]);
    const EAST: (i64, f64, f64, Tags) = (2, 300.0, 0.0, &[]);
    const NORTH: (i64, f64, f64, Tags) = (3, 0.0, 300.0, &[]);
    const SOUTH: (i64, f64, f64, Tags) = (4, 0.0, -300.0, &[]);

    fn only(control: &str) -> BTreeSet<String> {
        [control.to_owned()].into()
    }

    #[test]
    fn a_side_road_gives_way_to_the_road_going_through() {
        let t = town(
            &[WEST, EAST, NORTH, (5, 0.0, 0.0, &[])],
            &[(&[1, 5, 2], PRIMARY), (&[3, 5], VILLAGE)],
        );
        assert!(t.lights.is_empty());
        assert_eq!(t.from(DVec2::NEG_X), only("Free"));
        assert_eq!(t.from(DVec2::X), only("Free"));
        assert_eq!(t.from(DVec2::Y), only("GiveWay"));
        assert!(t.roads.iter().all(|r| r.stops.is_empty()));
    }

    #[test]
    fn a_main_road_that_turns_keeps_the_right_of_way() {
        let t = town(
            &[WEST, EAST, NORTH, (5, 0.0, 0.0, &[])],
            &[(&[1, 5], PRIMARY), (&[5, 2], VILLAGE), (&[3, 5], PRIMARY)],
        );
        assert_eq!(t.from(DVec2::NEG_X), only("Free"));
        assert_eq!(t.from(DVec2::Y), only("Free"));
        assert_eq!(t.from(DVec2::X), only("GiveWay"));
    }

    #[test]
    fn a_mapped_sign_overrules_the_class() {
        // On the main road, 20 m before the junction for those from the west.
        let sign: Tags = &[("highway", "stop"), ("direction", "forward")];
        let t = town(
            &[WEST, EAST, NORTH, (5, 0.0, 0.0, &[]), (6, -20.0, 0.0, sign)],
            &[(&[1, 6, 5, 2], PRIMARY), (&[3, 5], VILLAGE)],
        );
        assert_eq!(t.from(DVec2::NEG_X), only("GiveWay"));
        assert_eq!(t.from(DVec2::X), only("Free"));
    }

    #[test]
    fn connectors_and_last_pieces_know_their_junction() {
        let t = town(
            &[WEST, EAST, NORTH, (5, 0.0, 0.0, &[])],
            &[(&[1, 5, 2], PRIMARY), (&[3, 5], VILLAGE)],
        );
        let mut chunks = BTreeSet::new();
        for x in -2..=1 {
            for y in -2..=1 {
                chunks.insert(ChunkId::new(Island::Java, x, y));
            }
        }
        let cut = crate::lanes::cut_into_chunks(&t.lanes, Island::Java, &chunks);
        let mut leading = 0;
        for piece in cut.values().flatten() {
            let to_connector = piece.next.iter().any(|n| {
                let id = ChunkId::new(Island::Java, n.chunk.0, n.chunk.1);
                let next = cut[&id]
                    .iter()
                    .find(|p| (p.lane, p.piece) == (n.lane, n.piece));
                next.unwrap().kind == LaneKind::Connector
            });
            let expected = piece.kind == LaneKind::Connector || to_connector;
            assert_eq!(piece.junction == 0, expected, "{piece:?}");
            assert_eq!(piece.junction == NO_JUNCTION, !expected);
            let drive = piece.kind == LaneKind::Drive;
            assert!(piece.control == LaneControl::Free || (to_connector && drive));
            leading += usize::from(to_connector && drive);
        }
        assert_eq!(leading, 3);
    }

    #[test]
    fn lights_at_a_t_junction_never_open_crossing_paths() {
        let t = town(
            &[WEST, EAST, NORTH, (5, 0.0, 0.0, LIGHTS)],
            &[(&[1, 5, 2], PRIMARY), (&[3, 5], VILLAGE)],
        );
        assert_eq!(t.lights.len(), 1);
        assert_eq!(t.lights[0].phases.len(), 3);
        t.check_lights();
    }

    #[test]
    fn lights_at_a_wide_crossing_never_open_crossing_paths() {
        let wide: Tags = &[("highway", "primary"), ("lanes", "4")];
        let t = town(
            &[WEST, EAST, NORTH, SOUTH, (5, 0.0, 0.0, LIGHTS)],
            &[(&[1, 5, 2], wide), (&[3, 5, 4], PRIMARY)],
        );
        assert_eq!(t.lights[0].approaches.len(), 4);
        assert_eq!(t.lights[0].phases.len(), 4);
        t.check_lights();
    }

    #[test]
    fn two_one_way_roads_need_two_phases() {
        let one_way: Tags = &[("highway", "primary"), ("oneway", "yes")];
        let t = town(
            &[WEST, EAST, NORTH, SOUTH, (5, 0.0, 0.0, LIGHTS)],
            &[(&[1, 5, 2], one_way), (&[3, 5, 4], one_way)],
        );
        assert_eq!(t.lights[0].phases.len(), 2);
        t.check_lights();
    }

    #[test]
    fn lights_mapped_before_the_junction_count_but_a_crossing_far_away_does_not() {
        let nodes = |x: f64| {
            [
                WEST,
                EAST,
                NORTH,
                (5, 0.0, 0.0, &[] as Tags),
                (6, x, 0.0, LIGHTS),
            ]
        };
        let ways: [(&[i64], Tags); 2] = [(&[1, 6, 5, 2], PRIMARY), (&[3, 5], VILLAGE)];
        assert_eq!(town(&nodes(-15.0), &ways).lights.len(), 1);
        assert!(town(&nodes(-120.0), &ways).lights.is_empty());
    }

    #[test]
    fn traffic_on_a_roundabout_goes_first() {
        let ring: Tags = &[("highway", "primary"), ("junction", "roundabout")];
        let t = town(
            &[
                WEST,
                (5, -40.0, 0.0, &[]),
                (6, 0.0, 40.0, &[]),
                (7, 40.0, 0.0, &[]),
                (8, 0.0, -40.0, &[]),
                EAST,
            ],
            &[
                (&[5, 6, 7, 8, 5], ring),
                (&[1, 5], PRIMARY),
                (&[7, 2], PRIMARY),
            ],
        );
        let mut seen = [0, 0];
        for l in &t.lanes {
            if l.kind != LaneKind::Drive || l.next.is_empty() || l.junction.is_none() {
                continue;
            }
            let on_ring = t.roads[l.road]
                .attrs(l.stations[0].min(l.stations[1]), &t.net.attrs)
                .roundabout;
            let expected = if on_ring {
                LaneControl::Free
            } else {
                LaneControl::GiveWay
            };
            assert_eq!(l.control, expected);
            seen[usize::from(on_ring)] += 1;
        }
        assert!(seen[0] >= 2 && seen[1] >= 2, "{seen:?}");
    }

    /// A street that is one-way between the carriageways of a wide road, and
    /// two-way on both sides of it.
    #[test]
    fn nobody_drives_against_one_way_traffic_inside_a_junction() {
        const WIDE: Tags = &[("highway", "trunk"), ("oneway", "yes")];
        const STREET: Tags = &[("highway", "secondary")];
        const LINK: Tags = &[("highway", "secondary"), ("oneway", "yes")];
        let nodes = [
            (1, -8.0, -300.0, &[] as Tags),
            (2, -8.0, 0.0, &[]),
            (3, -8.0, 300.0, &[]),
            (4, 8.0, 300.0, &[]),
            (5, 8.0, 0.0, &[]),
            (6, 8.0, -300.0, &[]),
            (7, -300.0, 0.0, &[]),
            (8, 300.0, 0.0, &[]),
        ];
        let ways: [(&[i64], Tags); 5] = [
            (&[1, 2, 3], WIDE),
            (&[4, 5, 6], WIDE),
            (&[7, 2], STREET),
            (&[2, 5], LINK),
            (&[5, 8], STREET),
        ];
        let town = town(&nodes, &ways);
        // Where lanes that come from a side lead to, as a compass point.
        let side = |p: DVec2| match (p.x.abs() > p.y.abs(), p.x > 0.0, p.y > 0.0) {
            (true, true, _) => 'E',
            (true, false, _) => 'W',
            (_, _, true) => 'N',
            _ => 'S',
        };
        let exits = |from: char| -> BTreeSet<char> {
            let of = town.lanes.iter().filter(|l| {
                l.kind == LaneKind::Drive
                    && l.junction.is_some()
                    && side(l.points[0].plane()) == from
            });
            of.flat_map(|l| &l.next)
                .flat_map(|&c| &town.lanes[c].next)
                .map(|&l| side(town.lanes[l].points.last().unwrap().plane()))
                .collect()
        };
        assert_eq!(exits('E'), BTreeSet::from(['S']), "only a turn to the left");
        assert_eq!(exits('W'), BTreeSet::from(['N', 'E', 'S']));
        assert_eq!(exits('S'), BTreeSet::from(['N', 'E', 'W']));
        assert_eq!(exits('N'), BTreeSet::from(['S', 'E']));
        // And the way through leads over pavement, not across the corners.
        for l in town.lanes.iter().filter(|l| l.kind == LaneKind::Connector) {
            for p in &l.points {
                let on = town.mouths.iter().any(|m| m.distance(p.plane()) < 0.1)
                    || town.roads.iter().any(|r| {
                        r.stations.iter().any(|s| {
                            let d = p.plane() - s.offset(0.0);
                            d.length() < s.half_width + 0.5
                        })
                    });
                assert!(on, "a connector leaves the pavement at {:?}", p.plane());
            }
        }
    }

    /// A one-way ring whose first point lies right behind a side road.
    #[test]
    fn a_ring_goes_on_past_its_first_point() {
        const RING: Tags = &[("highway", "secondary"), ("junction", "roundabout")];
        const STREET: Tags = &[("highway", "secondary")];
        let corner = |id: i64, degrees: f64| {
            let p = DVec2::from_angle(degrees.to_radians()) * 40.0;
            (id, p.x, p.y, &[] as Tags)
        };
        // Clockwise, as with traffic on the left.
        let mut nodes: Vec<_> = (0..12)
            .map(|k| corner(k + 1, 90.0 - 30.0 * k as f64))
            .collect();
        nodes.push((20, 0.0, 400.0, &[]));
        nodes.push((21, 0.0, -400.0, &[]));
        for first in 0..12 {
            let ring: Vec<i64> = (0..=12).map(|k| (first + k) % 12 + 1).collect();
            let ways: [(&[i64], Tags); 3] = [(&ring, RING), (&[20, 1], STREET), (&[21, 7], STREET)];
            let town = town(&nodes, &ways);
            for north in [true, false] {
                let from = DVec2::new(0.0, if north { 400.0 } else { -400.0 });
                let ends = ways_from(&town, from);
                assert!(
                    ends.contains(&!north),
                    "from {from} on a ring that starts at node {}",
                    ring[0]
                );
            }
        }
    }

    /// Whether the road ends that can be reached from a place lie in the north.
    fn ways_from(town: &Town, from: DVec2) -> BTreeSet<bool> {
        let near = |l: &Lane| l.points[0].plane().distance(from) < 20.0;
        let mut open: Vec<usize> = (0..town.lanes.len())
            .filter(|&i| near(&town.lanes[i]))
            .collect();
        let mut seen = BTreeSet::new();
        let mut ends = BTreeSet::new();
        while let Some(i) = open.pop() {
            if seen.insert(i) {
                let l = &town.lanes[i];
                let end = l.points.last().unwrap().plane();
                if l.next.is_empty() && end.length() > 300.0 {
                    ends.insert(end.y > 0.0);
                }
                open.extend(&l.next);
            }
        }
        ends
    }
}
