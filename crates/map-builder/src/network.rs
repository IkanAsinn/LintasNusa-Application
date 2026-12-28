//! Groups OSM ways into continuous roads and finds the junctions between them.
//!
//! Only shared nodes connect roads. Ways that merely cross on the map stay
//! separate, which is what keeps flyovers from becoming junctions.

use crate::Result;
use crate::config::{Overrides, RoadDefaults, parse_surface};
use crate::osm::{OsmData, Way};
use crate::tolls::Gate;
use geo::Mercator;
use glam::DVec2;
use map_format::{RoadClass, RoadSurface, estimated};
use std::collections::{BTreeMap, BTreeSet};

/// [`crate::config::Deck`] on the plane of the island.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HighDeck {
    pub at: DVec2,
    pub up: f64,
    pub level: f64,
}

/// Attributes of one OSM way after filling in defaults and overrides.
#[derive(Clone, Debug, PartialEq)]
pub struct WayAttrs {
    pub way: i64,
    pub class: RoadClass,
    pub surface: RoadSurface,
    pub lanes: u8,
    pub half_width: f64,
    /// Outer and inner shoulder: on one-way roads the side of the slow lane and
    /// that of the median, otherwise both the same.
    pub shoulders: [f64; 2],
    /// How much of them is asphalt.
    pub paved: [f64; 2],
    pub speed_kmh: u8,
    pub max_grade: f64,
    pub deck: Option<HighDeck>,
    pub max_shift: f64,
    pub curve_smoothing: f64,
    pub profile_smoothing: f64,
    pub bridge: bool,
    pub tunnel: bool,
    /// A tunnel under something that is not on this map, such as a railway or a
    /// hill: open to the sky, but as deep as the tunnel. The ground is a field of
    /// heights and cannot lie above a road.
    pub cutting: bool,
    /// Traffic only in node order (1), only against it (-1), or both ways (0).
    pub oneway: i8,
    pub roundabout: bool,
    /// A ramp or slip road.
    pub link: bool,
    /// The lanes of a toll gate.
    pub toll: bool,
    /// Order in height where roads cross without meeting.
    pub layer: i8,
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
    /// A ring: its end is its start.
    pub closed: bool,
}

impl WayAttrs {
    /// Outer and inner values as left and right of a road whose stations run
    /// with (`false`) or against the direction of the way.
    pub fn sides(&self, [outer, inner]: [f64; 2], reversed: bool) -> [f64; 2] {
        // Everybody keeps left, so the slow lane is on the left.
        if (self.oneway < 0) == reversed {
            [outer, inner]
        } else {
            [inner, outer]
        }
    }
}

impl Chain {
    /// Metres from the start to a node.
    pub(crate) fn along(&self, node: usize) -> f64 {
        let spans = self.points[..=node].windows(2);
        spans.map(|w| w[0].distance(w[1])).sum()
    }

    /// Places a node at `along` metres from the start, unless one is there
    /// already, and returns its index.
    pub(crate) fn split(&mut self, along: f64, id: i64) -> usize {
        let mut walked = 0.0;
        for i in 0..self.spans.len() {
            let (a, b) = (self.points[i], self.points[i + 1]);
            let length = a.distance(b);
            if along < walked + 0.5 {
                return i;
            }
            if along <= walked + length - 0.5 {
                self.points
                    .insert(i + 1, a.lerp(b, (along - walked) / length));
                self.nodes.insert(i + 1, id);
                self.spans.insert(i, self.spans[i]);
                return i + 1;
            }
            walked += length;
        }
        self.spans.len()
    }
}

/// Two roads that cross at different heights.
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    pub at: DVec2,
    /// Indices of the chains; the same one twice where a ramp crosses itself.
    pub upper: usize,
    pub lower: usize,
    /// How far from the start of the upper and the lower chain.
    pub along: [f64; 2],
    /// The upper road stays on the ground, and the lower one was dug below it.
    pub dug: bool,
}

/// Which part of the source becomes roads. Everything by default.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub classes: Option<Vec<RoadClass>>,
    /// Ways to build whatever their class.
    pub also: BTreeSet<i64>,
    /// South-west and north-east corner; roads are cut off there.
    pub area: Option<[DVec2; 2]>,
    /// Neighbouring nodes, the smaller one first, that nothing connects.
    pub without: BTreeSet<[i64; 2]>,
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
    pub crossings: Vec<Crossing>,
    pub gates: Vec<Gate>,
    /// What looked wrong in the source, for the report.
    pub notes: Vec<String>,
}

impl Network {
    /// After nodes were added to roads.
    pub(crate) fn renumber_junctions(&mut self) {
        for (c, chain) in self.chains.iter().enumerate() {
            for (i, node) in chain.nodes.iter().enumerate() {
                if let Some(j) = self.junctions.get_mut(node)
                    && let Some((through, at)) = &mut j.through
                    && *through == c
                {
                    *at = i;
                }
            }
        }
    }
}

pub fn road_class(way: &Way) -> Option<RoadClass> {
    named_class(way.tag("highway")?)
}

pub(crate) fn named_class(value: &str) -> Option<RoadClass> {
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

/// Lanes of a motorway are 3.5 m or more. Some have a width in the map that
/// leaves two metres for each, drawn from a blurred picture: less than this is
/// not believed.
const MOTORWAY_LANE_M: f64 = 3.3;
/// The same for rough widths of national and provincial roads. Measured ones
/// are believed there, and smaller roads really are that narrow.
const LARGE_ROAD_LANE_M: f64 = 2.75;

/// Beside a paved shoulder at least this much earth falls to the ground.
pub const LEAST_VERGE: f64 = 0.4;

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

/// Is the road not open to cars? The most specific tag decides. A private road
/// is one that somebody may drive on.
fn is_closed(way: &Way) -> bool {
    const KEYS: [&str; 4] = ["motorcar", "motor_vehicle", "vehicle", "access"];
    const CLOSED: [&str; 7] = [
        "no",
        "bus",
        "psv",
        "bicycle",
        "foot",
        "emergency",
        "military",
    ];
    let value = KEYS.iter().find_map(|key| way.tag(key));
    value.is_some_and(|v| CLOSED.contains(&v))
}

fn is_set(way: &Way, key: &str) -> bool {
    way.tag(key).is_some_and(|v| v != "no")
}

pub fn way_attrs(way: &Way, defaults: &RoadDefaults, overrides: &Overrides) -> Option<WayAttrs> {
    let fix = overrides.ways.get(&way.id.to_string());
    let own = road_class(way)?;
    let class = fix
        .and_then(|f| f.class.as_deref())
        .map_or(Some(own), named_class)?;
    let base = defaults.class(class);
    let names = [way.tag("highway"), fix.and_then(|f| f.class.as_deref())];
    let link = names.iter().flatten().any(|name| name.ends_with("_link"));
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
    let count = |key: &str| way.tag(key).and_then(|v| leading_number(v, ""));
    let known_lanes = fix
        .and_then(|f| f.lanes.map(f64::from))
        .or_else(|| count("lanes"))
        .or_else(|| Some(count("lanes:forward")? + count("lanes:backward")?));
    let least_lanes = known_lanes.unwrap_or(if oneway == 0 { 2.0 } else { 1.0 });
    let motorway = class == RoadClass::Motorway;
    let least_measured = if motorway && !link {
        least_lanes * MOTORWAY_LANE_M
    } else {
        0.0
    };
    let least_rough = match class {
        RoadClass::Motorway => least_lanes * MOTORWAY_LANE_M,
        RoadClass::Trunk | RoadClass::Primary => least_lanes * LARGE_ROAD_LANE_M,
        _ => 0.0,
    };
    let measured = fix.and_then(|f| f.width_m).or_else(|| {
        way.tag("width")
            .and_then(length)
            .or_else(|| way.tag("width:carriageway").and_then(length))
            .or_else(|| way.tag("width:lanes").and_then(sum_of_lanes))
            .filter(|w| *w >= least_measured)
    });
    let rough = way.tag("est_width").and_then(length);
    let rough = rough.filter(|w| *w >= least_rough);
    let known_width = measured.or(rough);
    let usual_lanes = match known_width {
        // A narrow road is narrow, whatever its class usually looks like.
        Some(width) => lanes_that_fit(width, oneway != 0),
        None if link => {
            if oneway != 0 {
                1.0
            } else {
                2.0
            }
        }
        // Defaults count both directions.
        None if oneway != 0 => {
            let half = (f64::from(base.lanes) / 2.0).ceil();
            // Larger roads are only split or one-way to have room for passing.
            if class <= RoadClass::Tertiary {
                half.max(2.0)
            } else {
                half
            }
        }
        None => f64::from(base.lanes),
    };
    let lanes = or_default(known_lanes, usual_lanes, estimated::LANES)
        .round()
        .clamp(1.0, 12.0);
    let lane_width = if link && lanes < 2.0 {
        defaults.link.lane_width_m
    } else {
        base.lane_width_m
    };
    let guess = known_width.unwrap_or(lanes * lane_width);
    let width = or_default(measured, guess, estimated::WIDTH).clamp(1.5, 60.0);
    // On an undivided road both directions get the same, so that nobody drives on
    // a line. Three narrow lanes are two wide ones.
    let lanes = if oneway == 0 && lanes > 1.0 {
        lanes - lanes % 2.0
    } else {
        lanes
    };
    let shoulder = fix
        .and_then(|f| f.shoulder_m)
        .or_else(|| way.tag("shoulder:width").and_then(length))
        .unwrap_or_else(|| {
            let usual = if link {
                defaults.link.shoulder_m
            } else {
                base.shoulder_m
            };
            // Motorways have a full hard shoulder beside each carriageway.
            match class {
                RoadClass::Motorway if !link => usual,
                _ => usual.min(0.2 * width),
            }
        });
    let (mut shoulders, mut paved) = ([shoulder; 2], [0.0; 2]);
    if let Some(c) = base.carriageway.as_ref().filter(|_| oneway != 0 && !link) {
        shoulders[1] = c.inner_shoulder_m.min(shoulder);
        // Some earth is left, or there would be a kerb.
        let most = shoulders.map(|s| (s - LEAST_VERGE).max(0.0));
        paved = [c.paved_outer_m.min(most[0]), c.paved_inner_m.min(most[1])];
    }
    let speed = or_default(
        way.tag("maxspeed").and_then(|v| leading_number(v, "km/h")),
        f64::from(if way.tag("junction") == Some("roundabout") {
            defaults.roundabout_kmh.min(base.speed_kmh)
        } else if link {
            defaults.link.speed_kmh
        } else {
            base.speed_kmh
        }),
        estimated::MAXSPEED,
    )
    .min(200.0);
    let surface = way.tag("surface").and_then(parse_surface);
    if surface.is_none() {
        guessed |= estimated::SURFACE;
    }
    let (bridge, tunnel) = (is_set(way, "bridge"), is_set(way, "tunnel"));
    let layer = way.tag("layer").and_then(|v| v.trim().parse().ok());
    Some(WayAttrs {
        way: way.id,
        class,
        surface: surface.unwrap_or(parse_surface(&base.surface).expect("checked on load")),
        lanes: lanes as u8,
        half_width: width / 2.0,
        shoulders,
        paved,
        speed_kmh: speed as u8,
        max_grade: fix.and_then(|f| f.max_grade).unwrap_or(base.max_grade),
        max_shift: fix
            .and_then(|f| f.max_shift_m)
            .unwrap_or(defaults.max_shift_m),
        curve_smoothing: base.curve_smoothing_m,
        profile_smoothing: fix
            .and_then(|f| f.profile_smoothing_m)
            .unwrap_or(base.profile_smoothing_m),
        bridge,
        tunnel,
        deck: None,
        cutting: false,
        oneway,
        roundabout: way.tag("junction") == Some("roundabout"),
        link,
        toll: false,
        layer: layer.unwrap_or(i8::from(bridge) - i8::from(tunnel)),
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

/// Moves the node nearest to `from` by `shift`, and its neighbours less the
/// further they are along the way, up to `over` metres.
fn shift_nodes(
    nodes: &[i64],
    places: &mut BTreeMap<i64, DVec2>,
    from: DVec2,
    shift: DVec2,
    over: f64,
) {
    let line: Vec<DVec2> = nodes.iter().map(|n| places[n]).collect();
    let far = |i: &usize| line[*i].distance_squared(from);
    let Some(middle) = (0..line.len()).min_by(|a, b| far(a).total_cmp(&far(b))) else {
        return;
    };
    for (i, n) in nodes.iter().enumerate() {
        let between = &line[i.min(middle)..=i.max(middle)];
        let along: f64 = between.windows(2).map(|p| p[0].distance(p[1])).sum();
        if along < over {
            let part = 0.5 + 0.5 * (std::f64::consts::PI * along / over).cos();
            places.insert(*n, line[i] + shift * part);
        }
    }
}

pub fn build_network(
    osm: &OsmData,
    projection: &Mercator,
    defaults: &RoadDefaults,
    overrides: &Overrides,
    selection: &Selection,
) -> Result<Network> {
    for (id, fix) in &overrides.ways {
        if let Some(class) = &fix.class
            && named_class(class).is_none()
        {
            return Err(format!("override for way {id}: unknown class '{class}'"));
        }
    }
    let known: BTreeSet<String> = osm.ways.iter().map(|w| w.id.to_string()).collect();
    let missing = overrides.ways.keys().filter(|id| !known.contains(*id));
    let missing: Vec<&str> = missing.map(String::as_str).collect();
    if !missing.is_empty() {
        return Err(format!(
            "override for way {}, which is not in the OSM data",
            missing.join(", ")
        ));
    }
    let mut net = Network::default();
    let mut places: BTreeMap<i64, DVec2> = BTreeMap::new();
    let mut ways = Vec::new();
    let mut closed = Vec::new();
    for way in &osm.ways {
        let Some(mut attrs) = way_attrs(way, defaults, overrides) else {
            continue;
        };
        // Whoever gives a way a class, or draws one, wants to see it.
        let fix = overrides.ways.get(&way.id.to_string());
        if fix.is_some_and(|f| f.leave_out) {
            continue;
        }
        attrs.deck = fix.and_then(|f| f.deck).map(|d| HighDeck {
            at: projection.forward(d.at),
            up: d.up_m,
            level: d.level_m,
        });
        let named = way.id < 0
            || selection.also.contains(&way.id)
            || fix.is_some_and(|f| f.class.is_some());
        let wanted = |classes: &Vec<RoadClass>| named || classes.contains(&attrs.class);
        if !selection.classes.as_ref().is_none_or(wanted) {
            continue;
        }
        if !named && is_closed(way) {
            closed.push(way.id);
            continue;
        }
        let mut nodes = way.nodes.clone();
        nodes.dedup();
        for n in &nodes {
            let Some(&at) = osm.nodes.get(n) else {
                return Err(format!("way {} uses missing node {n}", way.id));
            };
            places.insert(*n, projection.forward(at));
        }
        for m in fix.iter().flat_map(|f| &f.moved) {
            let [from, to] = [m.from, m.to].map(|p| projection.forward(p));
            shift_nodes(&nodes, &mut places, from, to - from, m.over_m);
        }
        // Two nodes in the same place have no direction between them.
        nodes.dedup_by(|b, a| places[a].distance(places[b]) < 0.05);
        let pieces = match selection.area {
            Some(area) => clip(&nodes, area, &mut places),
            None => vec![nodes],
        };
        let pieces: Vec<_> = pieces.into_iter().filter(|p| p.len() >= 2).collect();
        if !pieces.is_empty() {
            ways.extend(pieces.into_iter().map(|p| (p, net.attrs.len())));
            net.attrs.push(attrs);
        }
    }
    if !closed.is_empty() {
        net.notes.push(format!(
            "{} way tertutup untuk mobil menurut OSM dan tidak dibuat: {closed:?}",
            closed.len()
        ));
    }
    if selection.classes.is_some() {
        drop_islands(&mut ways, &places, projection, &mut net.notes);
    }

    if !selection.without.is_empty() {
        let is_left = |a: i64, b: i64| !selection.without.contains(&[a.min(b), a.max(b)]);
        ways = ways
            .iter()
            .flat_map(|(nodes, attr)| {
                let parts = nodes.chunk_by(|a, b| is_left(*a, *b));
                let parts = parts.filter(|p| p.len() >= 2);
                parts.map(|p| (p.to_vec(), *attr)).collect::<Vec<_>>()
            })
            .collect();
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
    let position = |id: i64| places[&id];
    let mut partner: BTreeMap<EdgeEnd, EdgeEnd> = BTreeMap::new();
    for (&node, ends) in &meeting {
        let outward = |&(edge, end): &EdgeEnd| {
            let n = &edges[edge].nodes;
            let next = if end == 0 { n[1] } else { n[n.len() - 2] };
            (position(next) - position(node)).normalize_or_zero()
        };
        type Score = (bool, bool, u8, f64);
        let mut best: Option<(Score, EdgeEnd, EdgeEnd)> = None;
        for (i, a) in ends.iter().enumerate() {
            for b in &ends[i + 1..] {
                if a.0 == b.0 {
                    continue;
                }
                // -1 when the road goes straight on, +1 for a U-turn.
                let bend = outward(a).dot(outward(b));
                let rank = |e: &EdgeEnd| {
                    let a = &net.attrs[edges[e.0].attr];
                    2 * a.class as u8 + u8::from(a.link)
                };
                // A roundabout goes on around, however tight it is.
                let ring = |e: &EdgeEnd| net.attrs[edges[e.0].attr].roundabout;
                let leaves_ring = !(ring(a) && ring(b));
                let score = (leaves_ring, bend > -0.5, rank(a) + rank(b), bend);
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
            closed: partner.contains_key(&start),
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
        if chain.closed {
            move_seam(&mut chain, new_node(net.chains.len()));
        }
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
    separate_grades(&mut net);
    Ok(net)
}

/// Ids for nodes that are not in the source. The offset keeps the kinds apart.
pub(crate) fn new_node(index: usize) -> i64 {
    i64::MIN + index as i64
}

/// Lets a ring start in the middle of its longest side, away from junctions.
fn move_seam(chain: &mut Chain, id: i64) {
    let side = |i: usize| chain.points[i].distance(chain.points[i + 1]);
    let longest = (0..chain.spans.len())
        .max_by(|&a, &b| side(a).total_cmp(&side(b)))
        .expect("ring has sides");
    let middle = (chain.points[longest] + chain.points[longest + 1]) / 2.0;
    let count = chain.spans.len();
    let turn = |k: usize| (longest + 1 + k) % count;
    let mut nodes = vec![id];
    let mut points = vec![middle];
    let mut spans = vec![chain.spans[longest]];
    for k in 0..count {
        nodes.push(chain.nodes[turn(k)]);
        points.push(chain.points[turn(k)]);
        spans.push(chain.spans[turn(k)]);
    }
    nodes.push(id);
    points.push(middle);
    chain.nodes = nodes;
    chain.points = points;
    chain.spans = spans;
}

/// Pieces of a way inside the area, with new nodes on its border.
fn clip(
    nodes: &[i64],
    [low, high]: [DVec2; 2],
    places: &mut BTreeMap<i64, DVec2>,
) -> Vec<Vec<i64>> {
    let inside = |p: DVec2| p.cmpge(low).all() && p.cmple(high).all();
    let mut pieces: Vec<Vec<i64>> = Vec::new();
    let mut open = false;
    for w in nodes.windows(2) {
        let (a, b) = (places[&w[0]], places[&w[1]]);
        let (enters, leaves) = (!inside(a), !inside(b));
        if enters && leaves {
            open = false;
            continue;
        }
        let mut border = || {
            let (from, to) = if leaves { (a, b) } else { (b, a) };
            let d = to - from;
            let limit = DVec2::select(d.cmpgt(DVec2::ZERO), high, low);
            let t = ((limit - from) / d).to_array();
            // A direction without movement never reaches its border.
            let t = t.into_iter().filter(|t| t.is_finite()).fold(1.0, f64::min);
            let id = new_node((1 << 40) + places.len());
            places.insert(id, from + d * t);
            id
        };
        let first = if enters { border() } else { w[0] };
        let second = if leaves { border() } else { w[1] };
        if !open {
            pieces.push(vec![first]);
        }
        pieces.last_mut().expect("just added").push(second);
        open = !leaves;
    }
    for p in &mut pieces {
        p.dedup_by(|b, a| places[a].distance(places[b]) < 0.05);
    }
    pieces
}

/// Without the small roads some parts cannot be reached. Keeps the largest
/// connected part and notes what is left out.
fn drop_islands(
    ways: &mut Vec<(Vec<i64>, usize)>,
    places: &BTreeMap<i64, DVec2>,
    projection: &Mercator,
    notes: &mut Vec<String>,
) {
    let mut at: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    for (w, (nodes, _)) in ways.iter().enumerate() {
        nodes.iter().for_each(|&n| at.entry(n).or_default().push(w));
    }
    let length = |w: usize| -> f64 {
        let pairs = ways[w].0.windows(2);
        pairs.map(|p| places[&p[0]].distance(places[&p[1]])).sum()
    };
    let mut seen = vec![false; ways.len()];
    let mut parts: Vec<(f64, Vec<usize>)> = Vec::new();
    for start in 0..ways.len() {
        if std::mem::replace(&mut seen[start], true) {
            continue;
        }
        let mut part = vec![start];
        let mut next = 0;
        while next < part.len() {
            for w in ways[part[next]].0.iter().flat_map(|n| &at[n]) {
                if !std::mem::replace(&mut seen[*w], true) {
                    part.push(*w);
                }
            }
            next += 1;
        }
        parts.push((part.iter().map(|&w| length(w)).sum(), part));
    }
    parts.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut keep = vec![false; ways.len()];
    if let Some((_, part)) = parts.first() {
        part.iter().for_each(|&w| keep[w] = true);
    }
    if parts.len() > 1 {
        let lost: f64 = parts[1..].iter().map(|p| p.0).sum();
        notes.push(format!(
            "{} bagian jalan tidak tersambung ke jaringan utama dan tidak dibuat ({:.1} km)",
            parts.len() - 1,
            lost / 1000.0
        ));
        for (length, part) in &parts[1..] {
            let nodes = &ways[part[0]].0;
            let at = projection.inverse(places[&nodes[nodes.len() / 2]]);
            notes.push(format!(
                "Tidak tersambung: {:.1} km di {:.4}, {:.4}",
                length / 1000.0,
                at.lat,
                at.lon
            ));
        }
    }
    let mut kept = keep.into_iter();
    ways.retain(|_| kept.next().unwrap_or(false));
}

/// Tunnels up to this length are underpasses, open to the sky.
const UNDERPASS: f64 = 150.0;
/// Bridges added for that reach this far past the edge of the road below.
const ABUTMENT: f64 = 3.0;
/// Roads that meet this close to where their lines cross do not pass each
/// other: no road climbs that fast. The lines are only drawn a little off.
const SAME_PLACE: f64 = 30.0;

/// Nodes within [`SAME_PLACE`] metres along the chain from a place on span `i`.
fn nodes_near(chain: &Chain, i: usize, at: DVec2) -> BTreeSet<i64> {
    let mut found = BTreeSet::new();
    let before: Vec<usize> = (0..=i).rev().collect();
    let after: Vec<usize> = (i + 1..chain.points.len()).collect();
    for way in [before, after] {
        let (mut last, mut far) = (at, 0.0);
        for k in way {
            far += last.distance(chain.points[k]);
            if far > SAME_PLACE {
                break;
            }
            last = chain.points[k];
            found.insert(chain.nodes[k]);
        }
    }
    found
}

/// Length of the tunnel around a stretch, which may be several ways.
fn tunnel_length(attrs: &[WayAttrs], chain: &Chain, at: usize) -> f64 {
    let inside = |i: &usize| attrs[chain.spans[*i].0].tunnel;
    let before = (0..at).rev().take_while(inside);
    let all = before.chain((at..chain.spans.len()).take_while(inside));
    all.map(|i| chain.points[i].distance(chain.points[i + 1]))
        .sum()
}

/// Finds all places where roads cross without a shared node and makes sure the
/// upper one is a bridge there.
fn separate_grades(net: &mut Network) {
    const CELL: f64 = 200.0;
    let mut cells: BTreeMap<(i32, i32), Vec<(usize, usize)>> = BTreeMap::new();
    for (c, chain) in net.chains.iter().enumerate() {
        for (i, w) in chain.points.windows(2).enumerate() {
            let (low, high) = (w[0].min(w[1]) / CELL, w[0].max(w[1]) / CELL);
            for y in low.y.floor() as i32..=high.y.floor() as i32 {
                for x in low.x.floor() as i32..=high.x.floor() as i32 {
                    cells.entry((x, y)).or_default().push((c, i));
                }
            }
        }
    }
    let pairs: BTreeSet<[(usize, usize); 2]> = cells
        .values()
        .flat_map(|list| {
            let pairs = list.iter().enumerate();
            pairs.flat_map(|(k, &a)| list[k + 1..].iter().map(move |&b| [a.min(b), a.max(b)]))
        })
        .collect();

    // Stretches of upper roads that need a deck, by distance along the chain.
    let mut decks: BTreeMap<usize, Vec<[f64; 2]>> = BTreeMap::new();
    let mut opened: BTreeSet<usize> = BTreeSet::new();
    for [a, b] in pairs {
        let ends = |(c, i): (usize, usize)| {
            let chain: &Chain = &net.chains[c];
            (
                [chain.nodes[i], chain.nodes[i + 1]],
                [chain.points[i], chain.points[i + 1]],
            )
        };
        let ((na, pa), (nb, pb)) = (ends(a), ends(b));
        if na.iter().any(|n| nb.contains(n)) {
            continue;
        }
        let (da, db) = (pa[1] - pa[0], pb[1] - pb[0]);
        let cross = da.perp_dot(db);
        let t = (pb[0] - pa[0]).perp_dot(db) / cross;
        let u = (pb[0] - pa[0]).perp_dot(da) / cross;
        if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&u) {
            continue; // also when parallel, where both are not numbers
        }
        let attr = |(c, i): (usize, usize)| net.chains[c].spans[i].0;
        let (la, lb) = (net.attrs[attr(a)].layer, net.attrs[attr(b)].layer);
        let at = pa[0] + da * t;
        if la == lb {
            net.notes.push(format!(
                "way {} dan {} bersilangan di lapisan yang sama tanpa simpangan",
                net.attrs[attr(a)].way,
                net.attrs[attr(b)].way
            ));
            continue;
        }
        let near = |(c, i): (usize, usize)| nodes_near(&net.chains[c], i, at);
        if !near(a).is_disjoint(&near(b)) {
            continue;
        }
        let (upper, lower) = if la > lb { (a, b) } else { (b, a) };
        let along = [upper, lower].map(|(c, i)| {
            let points = &net.chains[c].points;
            let before = points[..=i].windows(2).map(|w| w[0].distance(w[1]));
            before.sum::<f64>() + points[i].distance(at)
        });
        let (above, below) = (&net.attrs[attr(upper)], &net.attrs[attr(lower)]);
        // The road above a long tunnel may only cross the hill that it is for.
        let long =
            below.tunnel && tunnel_length(&net.attrs, &net.chains[lower.0], lower.1) > UNDERPASS;
        if below.tunnel && !long {
            opened.insert(attr(lower));
        }
        net.crossings.push(Crossing {
            at,
            upper: upper.0,
            lower: lower.0,
            along,
            dug: !long && (above.layer <= 0 || below.tunnel && !above.bridge),
        });
        if !net.attrs[attr(upper)].bridge {
            let along = along[0];
            let sine = (cross / (da.length() * db.length())).abs().max(0.3);
            let above = net.attrs[attr(upper)].half_width;
            let reach =
                (below.half_width + below.shoulders[0] + ABUTMENT) / sine + above * (1.0 - sine);
            let list = decks.entry(upper.0).or_default();
            list.push([along - reach, along + reach]);
        }
    }
    for attr in opened {
        net.attrs[attr].tunnel = false;
    }
    for attr in net.attrs.iter_mut().filter(|a| a.tunnel) {
        attr.tunnel = false;
        attr.cutting = true;
    }
    let mut added = 0;
    for (c, mut list) in decks {
        list.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut joined: Vec<[f64; 2]> = Vec::new();
        for [from, to] in list {
            match joined.last_mut() {
                Some(last) if from < last[1] + 12.0 => last[1] = last[1].max(to),
                _ => joined.push([from, to]),
            }
        }
        for [from, to] in joined {
            let mut place = |along: f64| {
                added += 1;
                net.chains[c].split(along, new_node((2 << 40) + added))
            };
            let first = place(from);
            let last = place(to);
            for i in first..last {
                let (attr, reversed) = net.chains[c].spans[i];
                let deck = WayAttrs {
                    bridge: true,
                    ..net.attrs[attr].clone()
                };
                // Junctions keep pointing at the right node, see below.
                net.chains[c].spans[i] = (net.attrs.len(), reversed);
                net.attrs.push(deck);
            }
        }
    }
    net.renumber_junctions();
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
            &Selection::default(),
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
        assert_eq!(n.crossings.len(), 1);
        let c = n.crossings[0];
        assert!(n.attrs[n.chains[c.upper].spans[0].0].bridge);
        assert!(c.at.distance(n.chains[c.lower].points[0]) > 50.0);
    }

    /// The end of a flyover, and a street that joins it right behind.
    #[test]
    fn roads_that_meet_right_away_do_not_cross() {
        let crossings = |meet: f64| {
            let deck = [("highway", "trunk"), ("bridge", "yes"), ("layer", "1")];
            let n = net(
                &[
                    (1, &[1, 2], &deck),
                    (2, &[2, 3, 4], &[("highway", "trunk")]),
                    (3, &[5, 6, 3], &[("highway", "tertiary")]),
                ],
                &[
                    (1, -2.0, 0.0),
                    (2, 0.0, 0.0),
                    (3, meet, 0.0),
                    (4, 5.0, 0.0),
                    (5, -1.0, 0.1),
                    (6, -0.02, -0.02),
                ],
            );
            n.crossings.len()
        };
        assert_eq!(crossings(0.05), 0);
        assert_eq!(crossings(2.0), 1);
    }

    #[test]
    fn a_tunnel_without_a_road_above_is_a_cutting() {
        let n = net(
            &[
                (1, &[1, 2], &[("highway", "primary")]),
                (2, &[2, 3], &[("highway", "primary"), ("tunnel", "yes")]),
            ],
            &[(1, 0.0, -1.0), (2, 0.0, 0.0), (3, 0.0, 0.5)],
        );
        let cutting: Vec<bool> = n.attrs.iter().map(|a| a.cutting).collect();
        assert_eq!(cutting, [false, true]);
        assert!(n.attrs.iter().all(|a| !a.tunnel));
    }

    #[test]
    fn a_road_over_the_hill_leaves_a_long_tunnel_a_cutting() {
        let ways: [TestWay; 4] = [
            (1, &[1, 2], &[("highway", "primary")]),
            // One tunnel of 440 m, drawn as two ways. The road crosses the short one.
            (
                2,
                &[2, 3],
                &[("highway", "primary"), ("tunnel", "yes"), ("layer", "-1")],
            ),
            (
                3,
                &[3, 4],
                &[("highway", "primary"), ("tunnel", "yes"), ("layer", "-1")],
            ),
            (4, &[5, 6], &[("highway", "tertiary")]),
        ];
        let nodes = |far: f64| {
            [
                (1, 0.0, -2.0),
                (2, 0.0, 0.0),
                (3, 0.0, 1.0),
                (4, 0.0, far),
                (5, -2.0, (1.0 + far) / 2.0),
                (6, 2.0, (1.0 + far) / 2.0),
            ]
        };
        let n = net(&ways, &nodes(1.9));
        assert!(n.attrs.iter().filter(|a| a.way == 3).all(|a| a.cutting));
        // An underpass on its own is open anyway.
        let short: [TestWay; 3] = [ways[0], (2, &[2, 3], ways[1].2), (4, &[5, 6], ways[3].2)];
        let nodes = [
            (1, 0.0, -2.0),
            (2, 0.0, 0.0),
            (3, 0.0, 1.0),
            (5, -2.0, 0.5),
            (6, 2.0, 0.5),
        ];
        let n = net(&short, &nodes);
        assert_eq!(n.crossings.len(), 1);
        assert!(n.attrs.iter().all(|a| !a.cutting && !a.tunnel));
    }

    #[test]
    fn a_roundabout_without_a_limit_is_slow() {
        let ring = ("junction", "roundabout");
        let n = net(
            &[
                (1, &[1, 2, 3, 1], &[("highway", "primary"), ring]),
                (2, &[1, 4], &[("highway", "primary")]),
            ],
            &[(1, 0.0, 0.0), (2, 0.1, 0.1), (3, 0.2, 0.0), (4, 0.0, -1.0)],
        );
        let speeds: Vec<f64> = n.attrs.iter().map(|a| a.speed_kmh.into()).collect();
        assert!(
            speeds.contains(&30.0) && speeds.iter().any(|s| *s > 30.0),
            "{speeds:?}"
        );
    }

    #[test]
    fn an_underpass_becomes_a_bridge_of_the_road_above() {
        let n = net(
            &[
                (1, &[1, 2], &[("highway", "motorway")]),
                (2, &[3, 5], &[("highway", "tertiary")]),
                (
                    3,
                    &[5, 6],
                    &[("highway", "tertiary"), ("tunnel", "yes"), ("layer", "-1")],
                ),
                (4, &[6, 4], &[("highway", "tertiary")]),
            ],
            &[
                (1, -2.0, 0.0),
                (2, 2.0, 0.0),
                (3, 0.0, -1.0),
                (4, 0.0, 1.0),
                (5, 0.0, -0.1),
                (6, 0.0, 0.1),
            ],
        );
        assert!(n.attrs.iter().all(|a| !a.tunnel));
        let motorway = &n.chains[n.crossings[0].upper];
        let decks: Vec<bool> = motorway.spans.iter().map(|s| n.attrs[s.0].bridge).collect();
        assert_eq!(decks, [false, true, false]);
        let length = motorway.points[1].distance(motorway.points[2]);
        assert!((10.0..20.0).contains(&length), "{length}");
        assert!(n.crossings[0].dug);
    }

    #[test]
    fn a_ring_starts_away_from_its_junctions() {
        let ring = &[("highway", "primary"), ("junction", "roundabout")][..];
        let n = net(
            &[
                (1, &[1, 2, 3, 4, 1], ring),
                (2, &[1, 5], &[("highway", "tertiary")]),
                (3, &[3, 6], &[("highway", "tertiary")]),
            ],
            &[
                (1, -0.3, 0.0),
                (2, 0.0, -0.3),
                (3, 0.3, 0.0),
                (4, 0.0, 0.3),
                (5, -2.0, 0.0),
                (6, 2.0, 0.0),
            ],
        );
        let c = n.chains.iter().position(|c| c.closed).unwrap();
        let chain = &n.chains[c];
        assert_eq!(chain.points[0], *chain.points.last().unwrap());
        assert_eq!(chain.spans.len(), 5);
        for node in [1, 3] {
            let (through, at) = n.junctions[&node].through.unwrap();
            assert_eq!((through, chain.nodes[at]), (c, node));
            assert_eq!(n.junctions[&node].arms.len(), 1);
        }
    }

    #[test]
    fn only_the_chosen_classes_inside_the_area_are_kept() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        for (id, x) in [(1, -500.0), (2, 50.0), (3, 400.0), (4, 90.0), (5, 95.0)] {
            let y = if id > 3 { 60.0 } else { 0.0 };
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        for (id, nodes, class) in [
            (1, vec![1, 2, 3], "trunk"),
            (2, vec![2, 4], "residential"),
            (3, vec![4, 5], "trunk"),
        ] {
            osm.ways.push(Way {
                id,
                nodes,
                tags: [("highway".to_owned(), class.to_owned())].into(),
            });
        }
        let selection = Selection {
            classes: Some(vec![RoadClass::Trunk, RoadClass::Secondary]),
            area: Some([DVec2::splat(-100.0), DVec2::splat(100.0)]),
            ..Selection::default()
        };
        let defaults = RoadDefaults::load(None).unwrap();
        let none = Overrides::default();
        let n = build_network(&osm, &projection, &defaults, &none, &selection).unwrap();
        assert_eq!(n.chains.len(), 1, "way 3 cannot be reached");
        assert_eq!(n.notes.len(), 2, "and is noted, with its place");
        let x: Vec<f64> = n.chains[0].points.iter().map(|p| p.x.round()).collect();
        assert_eq!(x, [-100.0, 50.0, 100.0]);

        // An override of the class brings the lane in as well.
        let lane: Overrides = toml::from_str("[ways.\"2\"]\nclass = \"secondary\"").unwrap();
        let n = build_network(&osm, &projection, &defaults, &lane, &selection).unwrap();
        assert!(n.attrs.iter().any(|a| a.class == RoadClass::Secondary));
        assert!(n.notes.is_empty(), "way 3 is reached through it");
    }

    /// Both leave the same trunk road; the second one is a little straighter.
    #[test]
    fn an_override_says_which_way_goes_on_and_which_is_left_out() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        let nodes = [(1, -300.0, 0.0), (2, 0.0, 0.0), (3, 300.0, 30.0)];
        for (id, x, y) in nodes.into_iter().chain([(4, 300.0, -20.0)]) {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        for (id, nodes) in [(1, vec![1, 2]), (2, vec![2, 3]), (3, vec![2, 4])] {
            osm.ways.push(Way {
                id,
                nodes,
                tags: [("highway".to_owned(), "trunk".to_owned())].into(),
            });
        }
        let defaults = RoadDefaults::load(None).unwrap();
        let roads = |overrides: &str| {
            let overrides: Overrides = toml::from_str(overrides).unwrap();
            let selection = Selection::default();
            let n = build_network(&osm, &projection, &defaults, &overrides, &selection).unwrap();
            let mut roads: Vec<Vec<i64>> = n.chains.iter().map(|c| c.nodes.clone()).collect();
            roads.sort();
            roads
        };
        assert_eq!(roads(""), [vec![1, 2, 4], vec![2, 3]]);
        let link = "[ways.\"3\"]\nclass = \"trunk_link\"";
        assert_eq!(roads(link), [vec![1, 2, 3], vec![2, 4]]);
        assert_eq!(roads("[ways.\"3\"]\nleave_out = true"), [vec![1, 2, 3]]);
    }

    /// The legs of a hairpin: only the one that is named moves, although the
    /// other is just as near.
    #[test]
    fn moved_nodes_take_their_neighbours_along_the_way_with_them() {
        let nodes = [1, 2, 3, 4, 5, 6];
        let line = [
            (0., 0.),
            (10., 0.),
            (20., 0.),
            (20., 6.),
            (10., 6.),
            (0., 6.),
        ];
        let before: BTreeMap<i64, DVec2> = nodes.into_iter().zip(line.map(DVec2::from)).collect();
        let mut places = before.clone();
        let up = DVec2::new(0.0, 4.0);
        shift_nodes(&nodes, &mut places, DVec2::new(10.0, 5.5), up, 15.0);
        assert_eq!(places[&5], before[&5] + up);
        for n in [4, 6] {
            let by = places[&n] - before[&n];
            assert!(by.x == 0.0 && (0.9..1.1).contains(&by.y), "{by}");
        }
        for n in [1, 2, 3] {
            assert_eq!(places[&n], before[&n]);
        }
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
    fn an_odd_lane_of_an_undivided_road_makes_the_others_wider() {
        let road = attrs_of(&[("highway", "primary"), ("lanes", "3"), ("width", "10.5")]);
        assert_eq!((road.lanes, road.half_width), (2, 5.25));
        let tags = [("highway", "primary"), ("lanes", "3"), ("oneway", "yes")];
        assert_eq!(attrs_of(&tags).lanes, 3);
    }

    #[test]
    fn roads_closed_to_cars_are_left_out_and_noted() {
        let n = net(
            &[
                (1, &[1, 2], &[("highway", "motorway"), ("access", "no")]),
                (2, &[1, 3], &[("highway", "primary"), ("access", "bus")]),
                (
                    3,
                    &[1, 4],
                    &[
                        ("highway", "primary"),
                        ("access", "no"),
                        ("motorcar", "yes"),
                    ],
                ),
                (4, &[1, 5], &[("highway", "primary"), ("access", "private")]),
            ],
            &[
                (1, 0.0, 0.0),
                (2, 1.0, 0.0),
                (3, -1.0, 0.0),
                (4, 0.0, 1.0),
                (5, 0.0, -1.0),
            ],
        );
        let ways: Vec<i64> = n.attrs.iter().map(|a| a.way).collect();
        assert_eq!(ways, [3, 4]);
        assert!(
            n.notes.iter().any(|n| n.contains("[1, 2]")),
            "{:?}",
            n.notes
        );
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
        // Three lanes of a motorway do not fit on six metres.
        for key in ["width", "est_width"] {
            let blurred = attrs_of(&[("highway", "motorway"), ("lanes", "3"), (key, "6")]);
            assert!((blurred.half_width - 5.4).abs() < 1e-9);
            assert_ne!(blurred.estimated & estimated::WIDTH, 0);
            let wide = attrs_of(&[("highway", "motorway"), ("lanes", "3"), (key, "10.5")]);
            assert_eq!(wide.half_width, 5.25);
        }
        // Nor do two directions of a national road on less than three.
        let trunk = |key| attrs_of(&[("highway", "trunk"), (key, "2.7")]).half_width;
        assert_eq!((trunk("est_width"), trunk("width")), (3.5, 1.35));
        let trunk = attrs_of(&[("highway", "trunk"), ("est_width", "5.6")]);
        assert_eq!(trunk.half_width, 2.8);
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
