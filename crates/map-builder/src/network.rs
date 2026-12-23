//! Groups OSM ways into continuous roads and finds the junctions between them.
//!
//! Only shared nodes connect roads. Ways that merely cross on the map stay
//! separate, which is what keeps flyovers from becoming junctions.

use crate::Result;
use crate::config::{Overrides, RoadDefaults, parse_surface};
use crate::osm::{OsmData, Way};
use geo::Mercator;
use glam::DVec2;
use map_format::{RoadClass, RoadSurface, estimated};
use std::collections::BTreeMap;

/// Attributes of one OSM way after filling in defaults and overrides.
#[derive(Clone, Debug, PartialEq)]
pub struct WayAttrs {
    pub way: i64,
    pub class: RoadClass,
    pub surface: RoadSurface,
    pub lanes: u8,
    pub half_width: f64,
    pub shoulder: f64,
    pub speed_kmh: u8,
    pub max_grade: f64,
    pub max_shift: f64,
    pub curve_smoothing: f64,
    pub profile_smoothing: f64,
    pub bridge: bool,
    pub tunnel: bool,
    /// Traffic only in node order (1), only against it (-1), or both ways (0).
    pub oneway: i8,
    pub roundabout: bool,
    /// Bits from [`map_format::estimated`].
    pub estimated: u8,
}

/// A road that keeps going through junctions, as a list of OSM nodes.
#[derive(Clone, Debug)]
pub struct Chain {
    pub nodes: Vec<i64>,
    pub points: Vec<DVec2>,
    /// Attribute index and "against way direction" for each node-to-node span.
    pub spans: Vec<(usize, bool)>,
    /// Junction nodes at the start and end, if the road stops at another road.
    pub ends: [Option<i64>; 2],
}

#[derive(Clone, Debug, Default)]
pub struct Junction {
    /// Road that continues through, and the index of the node in it.
    pub through: Option<(usize, usize)>,
    /// Roads that stop here, and which of their ends (0 start, 1 end).
    pub arms: Vec<(usize, usize)>,
}

#[derive(Clone, Debug, Default)]
pub struct Network {
    pub attrs: Vec<WayAttrs>,
    pub chains: Vec<Chain>,
    pub junctions: BTreeMap<i64, Junction>,
}

pub fn road_class(way: &Way) -> Option<RoadClass> {
    let value = way.tag("highway")?;
    Some(match value.strip_suffix("_link").unwrap_or(value) {
        "motorway" => RoadClass::Motorway,
        "trunk" => RoadClass::Trunk,
        "primary" => RoadClass::Primary,
        "secondary" => RoadClass::Secondary,
        "tertiary" => RoadClass::Tertiary,
        "unclassified" | "residential" | "living_street" | "road" => RoadClass::Residential,
        "service" => RoadClass::Service,
        "track" => RoadClass::Track,
        _ => return None,
    })
}

/// Reads "7", "7.5 m" or "60 km/h". Other units count as missing.
fn leading_number(value: &str, unit: &str) -> Option<f64> {
    let value = value.trim();
    let number = value.strip_suffix(unit).unwrap_or(value).trim();
    number.parse().ok().filter(|v: &f64| *v > 0.0)
}

/// Reads a length in metres or feet: "7", "7.5 m", "7,5", "24 ft", "24'".
fn length(value: &str) -> Option<f64> {
    let value = value.trim().replace(',', ".");
    let feet = ["ft", "'"].iter().find_map(|unit| value.strip_suffix(unit));
    match feet {
        Some(number) => leading_number(number, "").map(|v| v * 0.3048),
        None => leading_number(&value, "m"),
    }
}

/// Reads `width:lanes`, such as "3.5|3.5|3".
fn sum_of_lanes(value: &str) -> Option<f64> {
    value.split('|').map(length).sum()
}

/// Lanes on a pavement of known width, when nobody counted them.
fn lanes_that_fit(width: f64, oneway: bool) -> f64 {
    if oneway {
        (width / 3.4).round().max(1.0)
    } else if width < 4.6 {
        1.0
    } else if width < 10.0 {
        2.0
    } else {
        2.0 * (width / 7.0).round().max(1.0)
    }
}

fn is_set(way: &Way, key: &str) -> bool {
    way.tag(key).is_some_and(|v| v != "no")
}

pub fn way_attrs(way: &Way, defaults: &RoadDefaults, overrides: &Overrides) -> Option<WayAttrs> {
    let class = road_class(way)?;
    let base = defaults.class(class);
    let fix = overrides.ways.get(&way.id.to_string());
    let mut guessed = 0;
    let mut or_default = |value: Option<f64>, fallback: f64, bit: u8| {
        value.unwrap_or_else(|| {
            guessed |= bit;
            fallback
        })
    };
    let oneway = match way.tag("oneway") {
        Some("yes" | "true" | "1") => 1,
        Some("-1" | "reverse") => -1,
        Some(_) => 0,
        None => i8::from(class == RoadClass::Motorway || way.tag("junction") == Some("roundabout")),
    };
    // Widths come from the map wherever it has them, in this order.
    let measured = fix
        .and_then(|f| f.width_m)
        .or_else(|| way.tag("width").and_then(length))
        .or_else(|| way.tag("width:carriageway").and_then(length))
        .or_else(|| way.tag("width:lanes").and_then(sum_of_lanes));
    let known_width = measured.or_else(|| way.tag("est_width").and_then(length));
    let count = |key: &str| way.tag(key).and_then(|v| leading_number(v, ""));
    let known_lanes = fix
        .and_then(|f| f.lanes.map(f64::from))
        .or_else(|| count("lanes"))
        .or_else(|| Some(count("lanes:forward")? + count("lanes:backward")?));
    let usual_lanes = match known_width {
        // A narrow road is narrow, whatever its class usually looks like.
        Some(width) => lanes_that_fit(width, oneway != 0),
        // Defaults count both directions.
        None if oneway != 0 => (f64::from(base.lanes) / 2.0).ceil(),
        None => f64::from(base.lanes),
    };
    let lanes = or_default(known_lanes, usual_lanes, estimated::LANES)
        .round()
        .clamp(1.0, 12.0);
    let guess = known_width.unwrap_or(lanes * base.lane_width_m);
    let width = or_default(measured, guess, estimated::WIDTH).clamp(1.5, 60.0);
    let shoulder = fix
        .and_then(|f| f.shoulder_m)
        .or_else(|| way.tag("shoulder:width").and_then(length))
        .unwrap_or(base.shoulder_m.min(0.2 * width));
    let speed = or_default(
        way.tag("maxspeed").and_then(|v| leading_number(v, "km/h")),
        f64::from(base.speed_kmh),
        estimated::MAXSPEED,
    )
    .min(200.0);
    let surface = way.tag("surface").and_then(parse_surface);
    if surface.is_none() {
        guessed |= estimated::SURFACE;
    }
    Some(WayAttrs {
        way: way.id,
        class,
        surface: surface.unwrap_or(parse_surface(&base.surface).expect("checked on load")),
        lanes: lanes as u8,
        half_width: width / 2.0,
        shoulder,
        speed_kmh: speed as u8,
        max_grade: fix.and_then(|f| f.max_grade).unwrap_or(base.max_grade),
        max_shift: fix
            .and_then(|f| f.max_shift_m)
            .unwrap_or(defaults.max_shift_m),
        curve_smoothing: base.curve_smoothing_m,
        profile_smoothing: base.profile_smoothing_m,
        bridge: is_set(way, "bridge"),
        tunnel: is_set(way, "tunnel"),
        oneway,
        roundabout: way.tag("junction") == Some("roundabout"),
        estimated: guessed,
    })
}

/// Piece of a way between two places where ways end or meet.
struct Edge {
    nodes: Vec<i64>,
    attr: usize,
}

impl Edge {
    fn end_node(&self, end: usize) -> i64 {
        self.nodes[if end == 0 { 0 } else { self.nodes.len() - 1 }]
    }
}

type EdgeEnd = (usize, usize);

pub fn build_network(
    osm: &OsmData,
    projection: &Mercator,
    defaults: &RoadDefaults,
    overrides: &Overrides,
) -> Result<Network> {
    for id in overrides.ways.keys() {
        if !osm.ways.iter().any(|w| w.id.to_string() == *id) {
            return Err(format!(
                "override for way {id}, which is not in the OSM data"
            ));
        }
    }
    let mut net = Network::default();
    let mut ways = Vec::new();
    for way in &osm.ways {
        let Some(attrs) = way_attrs(way, defaults, overrides) else {
            continue;
        };
        let mut nodes = way.nodes.clone();
        nodes.dedup();
        if let Some(missing) = nodes.iter().find(|n| !osm.nodes.contains_key(n)) {
            return Err(format!("way {} uses missing node {missing}", way.id));
        }
        if nodes.len() >= 2 {
            ways.push((nodes, net.attrs.len()));
            net.attrs.push(attrs);
        }
    }

    // Number of road segments touching each node.
    let mut degree: BTreeMap<i64, usize> = BTreeMap::new();
    for (nodes, _) in &ways {
        for pair in nodes.windows(2) {
            *degree.entry(pair[0]).or_default() += 1;
            *degree.entry(pair[1]).or_default() += 1;
        }
    }

    let mut edges = Vec::new();
    for (nodes, attr) in ways {
        let mut start = 0;
        for i in 1..nodes.len() {
            if i == nodes.len() - 1 || degree[&nodes[i]] >= 3 {
                edges.push(Edge {
                    nodes: nodes[start..=i].to_vec(),
                    attr,
                });
                start = i;
            }
        }
    }

    let mut meeting: BTreeMap<i64, Vec<EdgeEnd>> = BTreeMap::new();
    for (i, e) in edges.iter().enumerate() {
        for end in 0..2 {
            meeting.entry(e.end_node(end)).or_default().push((i, end));
        }
    }
    let position = |id: i64| projection.forward(osm.nodes[&id]);
    let mut partner: BTreeMap<EdgeEnd, EdgeEnd> = BTreeMap::new();
    for (&node, ends) in &meeting {
        let outward = |&(edge, end): &EdgeEnd| {
            let n = &edges[edge].nodes;
            let next = if end == 0 { n[1] } else { n[n.len() - 2] };
            (position(next) - position(node)).normalize_or_zero()
        };
        let mut best: Option<((bool, u8, f64), EdgeEnd, EdgeEnd)> = None;
        for (i, a) in ends.iter().enumerate() {
            for b in &ends[i + 1..] {
                if a.0 == b.0 {
                    continue;
                }
                // -1 when the road goes straight on, +1 for a U-turn.
                let bend = outward(a).dot(outward(b));
                let rank = |e: &EdgeEnd| net.attrs[edges[e.0].attr].class as u8;
                let score = (bend > -0.5, rank(a) + rank(b), bend);
                if best.as_ref().is_none_or(|(s, ..)| score < *s) {
                    best = Some((score, *a, *b));
                }
            }
        }
        if let Some((_, a, b)) = best {
            partner.insert(a, b);
            partner.insert(b, a);
        }
        if ends.len() >= 3 {
            net.junctions.insert(node, Junction::default());
        }
    }

    let mut used = vec![false; edges.len()];
    let open_ends = (0..edges.len()).flat_map(|i| [(i, 0), (i, 1)]);
    let loose: Vec<EdgeEnd> = open_ends
        .clone()
        .filter(|e| !partner.contains_key(e))
        .chain(open_ends) // whatever is left forms closed loops
        .collect();
    for start in loose {
        if used[start.0] {
            continue;
        }
        let mut steps = Vec::new();
        let mut at = Some(start);
        while let Some((edge, end)) = at.filter(|e| !used[e.0]) {
            used[edge] = true;
            steps.push((edge, end == 1));
            at = partner.get(&(edge, 1 - end)).copied();
        }
        // Follow the way direction where most of the road does.
        if steps.iter().filter(|s| s.1).count() * 2 > steps.len() {
            steps.reverse();
            steps.iter_mut().for_each(|s| s.1 = !s.1);
        }
        let mut chain = Chain {
            nodes: Vec::new(),
            points: Vec::new(),
            spans: Vec::new(),
            ends: [None, None],
        };
        for &(edge, reversed) in &steps {
            let e = &edges[edge];
            let mut nodes = e.nodes.clone();
            if reversed {
                nodes.reverse();
            }
            let skip = usize::from(!chain.nodes.is_empty());
            chain
                .spans
                .extend(vec![(e.attr, reversed); nodes.len() - 1]);
            chain.nodes.extend(&nodes[skip..]);
        }
        chain.points = chain.nodes.iter().map(|&n| position(n)).collect();
        net.chains.push(chain);
    }

    for (c, chain) in net.chains.iter_mut().enumerate() {
        let last = chain.nodes.len() - 1;
        for (i, node) in chain.nodes.iter().enumerate() {
            let Some(j) = net.junctions.get_mut(node) else {
                continue;
            };
            match i {
                0 => {
                    j.arms.push((c, 0));
                    chain.ends[0] = Some(*node);
                }
                _ if i == last => {
                    j.arms.push((c, 1));
                    chain.ends[1] = Some(*node);
                }
                _ => j.through = Some((c, i)),
            }
        }
    }
    Ok(net)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::{Island, LatLon};

    type TestWay<'a> = (i64, &'a [i64], &'a [(&'a str, &'a str)]);

    fn net(ways: &[TestWay], nodes: &[(i64, f64, f64)]) -> Network {
        let mut osm = OsmData::default();
        for &(id, x, y) in nodes {
            // About 111 m per 0.001 degree.
            osm.nodes
                .insert(id, LatLon::new(-7.0 + y * 1e-3, 110.0 + x * 1e-3));
        }
        for (id, nodes, tags) in ways {
            osm.ways.push(Way {
                id: *id,
                nodes: nodes.to_vec(),
                tags: tags
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            });
        }
        build_network(
            &osm,
            &Island::Java.projection(),
            &RoadDefaults::load(None).unwrap(),
            &Overrides::default(),
        )
        .unwrap()
    }

    #[test]
    fn crossing_without_shared_node_is_not_a_junction() {
        let n = net(
            &[
                (1, &[1, 2], &[("highway", "primary")]),
                (
                    2,
                    &[3, 4],
                    &[("highway", "motorway"), ("bridge", "yes"), ("layer", "1")],
                ),
            ],
            &[(1, -1.0, 0.0), (2, 1.0, 0.0), (3, 0.0, -1.0), (4, 0.0, 1.0)],
        );
        assert!(n.junctions.is_empty());
        assert_eq!(n.chains.len(), 2);
        assert!(n.attrs[1].bridge);
    }

    #[test]
    fn shared_node_makes_a_junction_with_the_main_road_going_through() {
        let n = net(
            &[
                (1, &[1, 5], &[("highway", "primary")]),
                (2, &[5, 2], &[("highway", "primary")]),
                (3, &[5, 3], &[("highway", "residential")]),
            ],
            &[(1, -1.0, 0.0), (2, 1.0, 0.1), (3, 0.0, 1.0), (5, 0.0, 0.0)],
        );
        assert_eq!(n.chains.len(), 2);
        let j = &n.junctions[&5];
        let (main, index) = j.through.unwrap();
        assert_eq!(n.chains[main].nodes[index], 5);
        assert_eq!(n.chains[main].nodes.len(), 3);
        assert_eq!(j.arms.len(), 1);
    }

    #[test]
    fn ways_split_at_a_bridge_become_one_road() {
        let n = net(
            &[
                (1, &[1, 2], &[("highway", "trunk")]),
                (2, &[2, 3], &[("highway", "trunk"), ("bridge", "yes")]),
                (3, &[4, 3], &[("highway", "trunk")]),
            ],
            &[(1, 0.0, 0.0), (2, 1.0, 0.0), (3, 2.0, 0.0), (4, 3.0, 0.0)],
        );
        assert_eq!(n.chains.len(), 1);
        assert_eq!(n.chains[0].nodes, [1, 2, 3, 4]);
        assert_eq!(n.chains[0].spans[2], (2, true));
    }

    #[test]
    fn missing_tags_are_marked_as_estimates() {
        let n = net(
            &[
                (1, &[1, 2], &[("highway", "primary"), ("width", "7.5 m")]),
                (
                    2,
                    &[1, 3],
                    &[("highway", "primary"), ("maxspeed", "40 mph")],
                ),
            ],
            &[(1, 0.0, 0.0), (2, 1.0, 0.0), (3, -1.0, 0.0)],
        );
        assert_eq!(n.attrs[0].half_width, 3.75);
        assert_eq!(n.attrs[0].estimated & estimated::WIDTH, 0);
        assert_ne!(n.attrs[0].estimated & estimated::LANES, 0);
        assert_ne!(n.attrs[1].estimated & estimated::MAXSPEED, 0);
    }

    fn attrs_of(tags: &[(&str, &str)]) -> WayAttrs {
        let way = Way {
            id: 5,
            nodes: vec![1, 2],
            tags: tags
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        };
        way_attrs(
            &way,
            &RoadDefaults::load(None).unwrap(),
            &Overrides::default(),
        )
        .unwrap()
    }

    #[test]
    fn width_follows_the_map() {
        let village = attrs_of(&[("highway", "residential"), ("width", "3")]);
        assert_eq!((village.half_width, village.lanes), (1.5, 1));
        assert_eq!(village.estimated & estimated::WIDTH, 0);
        let city = attrs_of(&[("highway", "residential"), ("width", "14,5 m")]);
        assert_eq!((city.half_width, city.lanes), (7.25, 4));
        let lanes = attrs_of(&[("highway", "primary"), ("width:lanes", "3.5|3.5|3")]);
        assert_eq!(lanes.half_width, 5.0);
        let feet = attrs_of(&[("highway", "primary"), ("width", "20 ft")]);
        assert!((feet.half_width - 3.048).abs() < 1e-9);
        // A rough width is used, but stays marked as an estimate.
        let rough = attrs_of(&[("highway", "tertiary"), ("est_width", "4")]);
        assert_eq!((rough.half_width, rough.lanes), (2.0, 1));
        assert_ne!(rough.estimated & estimated::WIDTH, 0);
    }

    #[test]
    fn one_carriageway_of_a_motorway_has_half_of_the_lanes() {
        let toll = attrs_of(&[("highway", "motorway")]);
        assert_eq!(toll.lanes, 2);
        assert!((toll.half_width - 3.6).abs() < 1e-9);
        let split = attrs_of(&[("highway", "trunk"), ("oneway", "yes"), ("lanes", "3")]);
        assert_eq!(split.lanes, 3);
    }
}
