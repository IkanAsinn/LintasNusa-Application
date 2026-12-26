//! Toll gates where the map has them. The road gets wider there, by one lane
//! for each booth, and everybody drives slowly between the islands.
//!
//! The map only knows the place, sometimes the number of lanes. The rest are
//! estimates from `[toll]` in the road defaults.

use crate::build::yaw_units;
use crate::config::{TollDefaults, parse_surface};
use crate::lanes::Lane;
use crate::network::{Chain, Network};
use crate::osm::OsmData;
use crate::road::{Road, RoadStation};
use geo::{ChunkId, Island, WorldPos};
use glam::DVec2;
use map_format::{LaneKind, QPoint, RoadClass, TollGate, TollIsland, estimated};
use std::collections::BTreeMap;

/// Gates on roads this close to each other are one plaza.
const SAME_PLAZA: f64 = 45.0;
/// Half the length of an island, where nothing may be in the way.
const ISLAND_REACH: f64 = 13.0;
/// Half an island, half a car, and a little room.
const BESIDE: f64 = 2.3;
/// From the middle of an island to every lane: room for a bus, or else at
/// least for a car. Islands are straight, so in a bend they reach into a lane.
const ROOMY: f64 = 2.4;
const NARROW: f64 = 1.95;
/// A gate moves this far along the road, forward, if ways across a junction end
/// between its islands or its lanes do not lead straight through. If nothing
/// helps, islands are left out, and if that is a third of them, the gate.
const SHIFTS: [f64; 13] = [
    0.0, 4.0, -4.0, 8.0, -8.0, 12.0, -12.0, 16.0, -16.0, 20.0, -20.0, 24.0, -24.0,
];
/// From the edge of the plaza to the pavement of a road without a gate.
const CLEAR: f64 = 1.5;
/// Least length of the gate lanes on one side, and of the flare behind them.
const LEAST_REACH: f64 = 34.0;
const LEAST_FLARE: f64 = 20.0;
/// A road in a bend moves by at most this much to lead straight through a gate.
const MOST_STRAIGHTENED: f64 = 2.5;
/// Earth beside the outer islands.
const VERGE: f64 = 0.8;
/// The roof covers this much beyond the middle of the outer islands.
const EAVES: f64 = 1.6;

/// One direction of a toll plaza.
#[derive(Clone, Debug)]
pub struct Gate {
    pub chain: usize,
    /// Attributes of the stretch with the gate in its middle, used nowhere else.
    pub attr: usize,
    pub name: String,
    pub lanes: u8,
    /// Drives with the chain (1) or against it (-1).
    pub dir: f64,
    /// From the centre line of the map to the edges of the pavement at the
    /// gate, left and right along the chain.
    edges: [f64; 2],
    /// Metres over which the road gets wider, before and behind the stretch.
    flares: [f64; 2],
}

/// A gate of the map before it has its size.
struct Found {
    chain: usize,
    id: i64,
    /// Its place in the chain before anything is changed.
    node: usize,
    name: String,
    lanes: u8,
    dir: f64,
    room: [f64; 2],
}

/// Finds the gates and changes the roads that lead through them.
pub fn plan_gates(osm: &OsmData, net: &mut Network, toll: &TollDefaults) {
    let mut found: Vec<Found> = Vec::new();
    for (c, chain) in net.chains.iter().enumerate() {
        for (i, node) in chain.nodes.iter().enumerate() {
            let Some(tags) = osm.node_tags.get(node) else {
                continue;
            };
            if tags.get("barrier").is_none_or(|b| b != "toll_booth") {
                continue;
            }
            let (a, reversed) = chain.spans[i.min(chain.spans.len() - 1)];
            let attrs = &net.attrs[a];
            // Booths in the middle of a street are something else.
            if attrs.class != RoadClass::Motorway || attrs.oneway == 0 {
                net.notes.push(format!(
                    "gerbang tol di node {node} bukan di ruas tol searah, dilewati"
                ));
                continue;
            }
            // The larger one where a way with known lanes meets another one.
            let beside = [i.checked_sub(1), Some(i)].into_iter().flatten();
            let mapped = beside
                .filter_map(|s| chain.spans.get(s))
                .map(|s| &net.attrs[s.0])
                .filter(|a| a.estimated & estimated::LANES == 0)
                .map(|a| a.lanes);
            found.push(Found {
                chain: c,
                id: *node,
                node: i,
                name: tags.get("name").map(|n| place_name(n)).unwrap_or_default(),
                lanes: mapped.max().unwrap_or(0).max(toll.least_lanes),
                dir: f64::from(attrs.oneway) * if reversed { -1.0 } else { 1.0 },
                room: free_road(net, chain, i),
            });
        }
    }
    one_at_a_time(net, &mut found, 2.0 * toll.reach_m);
    let place = |f: &Found| net.chains[f.chain].points[f.node];
    let names: Vec<String> = found
        .iter()
        .map(|f| {
            let gap = |o: &&Found| place(o).distance(place(f));
            let named = found.iter().filter(|o| !o.name.is_empty());
            named
                .filter(|o| gap(o) < SAME_PLAZA)
                .min_by(|a, b| gap(a).total_cmp(&gap(b)))
                .map_or(String::new(), |o| o.name.clone())
        })
        .collect();
    let sizes: Vec<Option<(u8, [f64; 2])>> = (0..found.len())
        .map(|i| fit(net, &found, i, toll))
        .collect();

    let surface = parse_surface(&toll.surface).expect("checked on load");
    let mut added = 0;
    for ((f, name), size) in found.iter().zip(names).zip(sizes) {
        let least = f.room[0].min(f.room[1]);
        let reach = toll.reach_m.min(least - LEAST_FLARE);
        let Some((lanes, edges)) = size.filter(|_| reach >= LEAST_REACH) else {
            net.notes.push(format!(
                "gerbang tol {name} di node {} tidak muat dan tidak dibuat",
                f.id
            ));
            continue;
        };
        // Other gates on this road may have moved it on.
        let mut nodes = net.chains[f.chain].nodes.iter();
        let at = nodes.position(|&n| n == f.id).expect("still there");
        let along = net.chains[f.chain].along(at);
        let base = net.chains[f.chain].spans[at.min(net.chains[f.chain].spans.len() - 1)].0;
        let mut attrs = net.attrs[base].clone();
        attrs.lanes = lanes;
        attrs.toll = true;
        attrs.surface = surface;
        attrs.speed_kmh = toll.speed_kmh;
        attrs.max_grade = attrs.max_grade.min(toll.max_grade);
        attrs.estimated |= estimated::LANES | estimated::WIDTH | estimated::SURFACE;
        attrs.estimated |= estimated::MAXSPEED;
        let new = net.attrs.len();
        net.attrs.push(attrs);
        let mut cut = |along: f64| {
            added += 1;
            let id = crate::network::new_node((3 << 40) + added);
            net.chains[f.chain].split(along, id)
        };
        let first = cut(along - reach);
        let last = cut(along + reach);
        for span in &mut net.chains[f.chain].spans[first..last] {
            span.0 = new;
        }
        let growth = edges[0].max(edges[1]) - net.attrs[base].half_width;
        net.gates.push(Gate {
            chain: f.chain,
            attr: new,
            name,
            lanes,
            dir: f.dir,
            edges,
            flares: f
                .room
                .map(|r| (toll.flare * growth).min(r - reach).max(LEAST_FLARE)),
        });
    }
    net.renumber_junctions();
}

/// Some gates are drawn twice on the same road. Of those that would stand in
/// each other's way only one is built, best one with a name and many lanes.
fn one_at_a_time(net: &mut Network, found: &mut Vec<Found>, apart: f64) {
    let value = |f: &Found| (!f.name.is_empty(), f.lanes);
    let along = |f: &Found| net.chains[f.chain].along(f.node);
    let mut kept: Vec<Found> = Vec::new();
    let mut left_out = Vec::new();
    for f in found.drain(..) {
        // They come in the order of the road.
        let last = kept.last_mut();
        match last.filter(|k| k.chain == f.chain && along(&f) - along(k) < apart) {
            Some(before) if value(&f) > value(before) => {
                left_out.push(std::mem::replace(before, f).id);
            }
            Some(_) => left_out.push(f.id),
            None => kept.push(f),
        }
    }
    *found = kept;
    for id in left_out {
        net.notes.push(format!(
            "gerbang tol di node {id} terlalu dekat dengan gerbang lain di ruas yang sama, dilewati"
        ));
    }
}

/// Without the words for "toll gate", which are on the roof anyway.
fn place_name(name: &str) -> String {
    let name = name.trim();
    let name = ["Gerbang Tol ", "GT "]
        .iter()
        .find_map(|p| name.strip_prefix(p))
        .unwrap_or(name);
    name.strip_suffix(" Toll Plaza").unwrap_or(name).to_owned()
}

/// Metres before and behind a node until a junction, a bridge or the end.
fn free_road(net: &Network, chain: &Chain, node: usize) -> [f64; 2] {
    let blocked = |i: usize| {
        let a = &net.attrs[chain.spans[i].0];
        a.bridge || a.tunnel
    };
    let mut room = [0.0; 2];
    for i in (0..node).rev() {
        if blocked(i) {
            break;
        }
        room[0] += chain.points[i].distance(chain.points[i + 1]);
        if net.junctions.contains_key(&chain.nodes[i]) {
            break;
        }
    }
    for i in node..chain.spans.len() {
        if blocked(i) {
            break;
        }
        room[1] += chain.points[i].distance(chain.points[i + 1]);
        if net.junctions.contains_key(&chain.nodes[i + 1]) {
            break;
        }
    }
    room
}

/// Lanes that fit between the other roads, and how far the pavement reaches to
/// the left and right of the chain.
fn fit(
    net: &Network,
    found: &[Found],
    which: usize,
    toll: &TollDefaults,
) -> Option<(u8, [f64; 2])> {
    let f = &found[which];
    let chain = &net.chains[f.chain];
    let at = chain.points[f.node];
    let (a, b) = (
        chain.points[f.node.saturating_sub(1)],
        chain.points[(f.node + 1).min(chain.points.len() - 1)],
    );
    let forward = (b - a).normalize_or_zero();
    let right = DVec2::new(forward.y, -forward.x);
    // How far the pavement may reach to either side.
    let mut room = [f64::INFINITY; 2];
    for (c, other) in net.chains.iter().enumerate() {
        if c == f.chain {
            continue;
        }
        let partner = found
            .iter()
            .any(|o| o.chain == c && other.points[o.node].distance(at) < SAME_PLAZA);
        for (i, w) in other.points.windows(2).enumerate() {
            // The part of this span beside the islands.
            let (from, to) = (w[0] - at, w[1] - at);
            let (s0, s1) = (from.dot(forward), to.dot(forward));
            let (low, high) = (s0.min(s1), s0.max(s1));
            if high < -ISLAND_REACH || low > ISLAND_REACH {
                continue;
            }
            for s in [low.max(-ISLAND_REACH), high.min(ISLAND_REACH)] {
                let t = if s1 == s0 { 0.0 } else { (s - s0) / (s1 - s0) };
                let lateral = from.lerp(to, t).dot(right);
                let away = if partner {
                    // Two islands stand back to back between them.
                    lateral.abs() / 2.0 - toll.island_m / 2.0
                } else {
                    lateral.abs() - net.attrs[other.spans[i].0].half_width - CLEAR
                };
                let side = usize::from(lateral > 0.0);
                room[side] = room[side].min(away);
            }
        }
    }
    // Drivers keep left, so the other direction is on their right.
    let (outer, inner) = if f.dir > 0.0 { (0, 1) } else { (1, 0) };
    (1..=f.lanes).rev().find_map(|lanes| {
        let width = f64::from(lanes) * toll.pitch_m;
        let near = (width / 2.0).min(room[inner]);
        let far = width - near;
        if far > room[outer] || (far - near) / 2.0 > toll.max_shift_m {
            return None;
        }
        let mut edges = [far; 2];
        edges[inner] = near;
        Some((lanes, edges))
    })
}

/// How a road widens towards its gates.
pub struct Plaza {
    /// 0 on the usual road, 1 at the gate.
    share: f64,
    half_width: f64,
}

impl Plaza {
    /// For every point of a road. Moves the points to the middle of the plaza.
    pub fn lay_out(
        gates: &[Gate],
        chain: usize,
        points: &mut [DVec2],
        intervals: &[(usize, bool)],
    ) -> Vec<Plaza> {
        let mut plazas: Vec<Plaza> = points
            .iter()
            .map(|_| Plaza {
                share: 0.0,
                half_width: 0.0,
            })
            .collect();
        for gate in gates.iter().filter(|g| g.chain == chain) {
            let Some([first, last]) = gate.stretch(intervals) else {
                continue;
            };
            let along = crate::road::lengths(points);
            let before = points.to_vec();
            let half_width = (gate.edges[0] + gate.edges[1]) / 2.0;
            let shift = (gate.edges[1] - gate.edges[0]) / 2.0;
            for (i, plaza) in plazas.iter_mut().enumerate() {
                let outside = [along[first] - along[i], along[i] - along[last]];
                let t = outside
                    .iter()
                    .zip(gate.flares)
                    .map(|(away, flare)| (1.0 - away / flare).clamp(0.0, 1.0))
                    .fold(1.0, f64::min);
                let share = t * t * (3.0 - 2.0 * t);
                if share <= plaza.share {
                    continue;
                }
                *plaza = Plaza { share, half_width };
                let (a, b) = (i.saturating_sub(1), (i + 1).min(before.len() - 1));
                let forward = (before[b] - before[a]).normalize_or_zero();
                points[i] = before[i] + DVec2::new(forward.y, -forward.x) * shift * share;
            }
            straighten(points, (along[first] + along[last]) / 2.0, along[last]);
        }
        plazas
    }

    pub fn apply(&self, s: &mut RoadStation) {
        let t = self.share;
        s.half_width += (self.half_width - s.half_width) * t;
        for k in 0..2 {
            s.shoulders[k] += (VERGE - s.shoulders[k]) * t;
            // Gone long before the gate, so that it does not look like a lane.
            s.paved[k] *= (1.0 - 2.0 * t).max(0.0);
        }
    }
}

/// Makes a road straight between the islands, which are, `middle` metres along
/// it. Follows its bend again `end` metres along it, and as far before.
fn straighten(points: &mut [DVec2], middle: f64, end: f64) {
    let along = crate::road::lengths(points);
    let at = |s: f64| {
        let i = along.partition_point(|&a| a < s).clamp(1, along.len() - 1);
        let t = (s - along[i - 1]) / (along[i] - along[i - 1]).max(1e-9);
        points[i - 1].lerp(points[i], t.clamp(0.0, 1.0))
    };
    let half = ISLAND_REACH + 2.0;
    let (a, b) = (at(middle - half), at(middle + half));
    let ahead = (b - a).normalize_or_zero();
    // Between the chord and the middle of the bend.
    let origin = ((a + b) / 2.0 + at(middle)) / 2.0;
    let moves: Vec<DVec2> = points
        .iter()
        .zip(&along)
        .map(|(p, s)| {
            let t = ((end - middle - (s - middle).abs()) / (end - middle - half)).clamp(0.0, 1.0);
            let line = origin + ahead * (*p - origin).dot(ahead);
            (line - *p) * (t * t * (3.0 - 2.0 * t))
        })
        .collect();
    let most = moves.iter().map(|m| m.length()).fold(0.0, f64::max);
    let share = (MOST_STRAIGHTENED / most.max(1e-9)).min(1.0);
    for (p, m) in points.iter_mut().zip(moves) {
        *p += m * share;
    }
}

impl Gate {
    /// First and last station of its stretch.
    fn stretch(&self, intervals: &[(usize, bool)]) -> Option<[usize; 2]> {
        let own = |i: &(usize, bool)| i.0 == self.attr;
        let first = intervals.iter().position(own)?;
        let last = intervals.iter().rposition(own)?;
        Some([first, last + 1])
    }

    /// Where the booths stand on the finished road.
    pub fn middle(&self, road: &Road) -> Option<f64> {
        let [first, last] = self.stretch(&road.intervals)?;
        Some((road.stations[first].along + road.stations[last].along) / 2.0)
    }
}

/// Middle of an island, driving direction, rise of the road, and whether it has
/// a booth.
type Place = (WorldPos, DVec2, f64, bool);

/// Everything stands in one row across all roads.
fn stand_in_a_row(gates: &[&Gate], roads: &[Road], center: DVec2) -> Vec<Place> {
    let mut islands = Vec::new();
    for gate in gates {
        let road = &roads[gate.chain];
        let n = road.nearest_in(0..road.intervals.len(), center);
        let row = road.at(n.interval, n.t);
        let ahead = road.locate(row.along + 6.0);
        let ahead = road.at(ahead.0, ahead.1);
        let grade = (ahead.up - row.up) / (ahead.along - row.along).max(1.0) * gate.dir;
        for lane in 0..=gate.lanes {
            // From the right of the driver to the left.
            let lateral = row.half_width * (1.0 - 2.0 * f64::from(lane) / f64::from(gate.lanes));
            let t = lateral * gate.dir;
            let slope = if t < 0.0 {
                row.left_slope
            } else {
                row.right_slope
            };
            let p = row.offset(t);
            let place = WorldPos::new(p.x, p.y, row.up + slope * t.abs());
            // Nobody drives on the left of the last one.
            islands.push((place, row.forward() * gate.dir, grade, lane < gate.lanes));
        }
    }
    islands
}

/// Lanes that come near a gate: ways across a junction, which do not lead
/// between the islands, and the others.
fn around<'a>(lanes: &'a [Lane], gates: &[&Gate], center: DVec2) -> [Vec<&'a Lane>; 2] {
    let near = |l: &&Lane| {
        let ends = [l.points.first(), l.points.last()].into_iter().flatten();
        ends.map(|p| p.plane().distance(center))
            .any(|away| away < 150.0)
    };
    let own = |l: &&Lane| gates.iter().any(|g| g.chain == l.road);
    lanes
        .iter()
        .filter(|l| near(l) || (l.kind != LaneKind::Connector && own(l)))
        .partition::<Vec<_>, _>(|l| l.kind == LaneKind::Connector)
        .into()
}

/// From the middle line of the islands to the nearest of these lanes.
fn free_beside(islands: &[Place], lanes: &[&Lane]) -> f64 {
    let beside = islands.iter().flat_map(|i| offsets(i, lanes));
    beside.map(f64::abs).fold(f64::INFINITY, f64::min)
}

/// Whether an island leaves room for the lanes beside it, and the one of its
/// booth, on the left, is there.
fn is_of_use(island: &Place, lanes: &[&Lane], pitch: f64) -> bool {
    let own = |o: f64| (-pitch..0.0).contains(&o);
    offsets(island, lanes).all(|o| o.abs() > NARROW)
        && (!island.3 || offsets(island, lanes).any(own))
}

/// How far to the right of the middle line of an island lanes pass it.
fn offsets<'a>(island: &'a Place, lanes: &'a [&Lane]) -> impl Iterator<Item = f64> + 'a {
    let (at, forward, ..) = island;
    let points = lanes.iter().flat_map(|l| &l.points);
    let points = points.filter(|p| (p.up - at.up).abs() < 3.0);
    let points = points.map(|p| p.plane() - at.plane());
    points
        .filter(|off| off.dot(*forward).abs() < ISLAND_REACH)
        .map(|off| off.perp_dot(*forward))
}

/// The gates as they are stored, with one roof over both directions.
pub fn place_gates(
    net: &Network,
    roads: &[Road],
    lanes: &[Lane],
    toll: &TollDefaults,
    island: Island,
) -> BTreeMap<ChunkId, Vec<TollGate>> {
    let station = |g: &Gate| {
        let road = &roads[g.chain];
        let (i, t) = road.locate(g.middle(road)?);
        Some(road.at(i, t))
    };
    let gates: Vec<(&Gate, RoadStation)> = net
        .gates
        .iter()
        .filter_map(|g| Some((g, station(g)?)))
        .collect();
    let mut done = vec![false; gates.len()];
    let mut out: BTreeMap<ChunkId, Vec<TollGate>> = BTreeMap::new();
    for i in 0..gates.len() {
        if done[i] {
            continue;
        }
        let near: Vec<usize> = (i..gates.len())
            .filter(|&k| !done[k] && gates[k].1.pos.distance(gates[i].1.pos) < SAME_PLAZA)
            .collect();
        near.iter().for_each(|&k| done[k] = true);
        let count = near.len() as f64;
        let forward = gates[i].1.forward() * gates[i].0.dir;
        let right = DVec2::new(forward.y, -forward.x);
        let mapped = near.iter().map(|&k| gates[k].1.pos).sum::<DVec2>() / count;
        let near: Vec<&Gate> = near.iter().map(|&k| gates[k].0).collect();
        let [crossing, along] = around(lanes, &near, mapped);
        let mut row: Option<(usize, f64, DVec2, Vec<Place>)> = None;
        for shift in SHIFTS {
            let center = mapped + forward * shift;
            let mut islands = stand_in_a_row(&near, roads, center);
            if free_beside(&islands, &crossing) < BESIDE {
                continue;
            }
            // One that is in the way is left out, and its lane has no booth.
            let all = islands.len();
            islands.retain(|i| is_of_use(i, &along, toll.pitch_m));
            let gone = all - islands.len();
            let free = free_beside(&islands, &along).min(ROOMY);
            let better = row
                .as_ref()
                .is_none_or(|r| gone < r.0 || (gone == r.0 && free > r.1));
            if gone * 3 <= all && better {
                row = Some((gone, free, center, islands));
            }
            if gone == 0 && free >= ROOMY {
                break;
            }
        }
        let Some((.., center, islands)) = row else {
            continue;
        };
        let top = islands.iter().map(|i| i.0.up);
        let top = top.fold(f64::NEG_INFINITY, f64::max);
        let reach = |sign: f64| {
            let beside = islands
                .iter()
                .map(|i| (i.0.plane() - center).dot(right) * sign);
            beside.fold(0.0, f64::max) + EAVES
        };
        let (low, high) = (-reach(-1.0), reach(1.0));
        let middle = center + right * (low + high) / 2.0;
        let id = ChunkId::containing(island, middle);
        let stored = TollGate {
            position: QPoint::from_world(WorldPos::new(middle.x, middle.y, top), id.origin()),
            yaw: yaw_units(forward),
            half_width_cm: ((high - low) * 50.0).round() as u16,
            pitch_cm: (toll.pitch_m * 100.0).round() as u16,
            name: gates[i].0.name.clone(),
            islands: islands
                .iter()
                .map(|&(place, heading, grade, booth)| TollIsland {
                    position: QPoint::from_world(place, id.origin()),
                    yaw: yaw_units(heading),
                    grade: (grade * 1000.0).round() as i8,
                    booth,
                })
                .collect(),
        };
        out.entry(id).or_default().push(stored);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Overrides, RoadDefaults};
    use crate::dem::HeightField;
    use crate::lanes::{build_lanes, cluster_junctions};
    use crate::network::{Selection, build_network};
    use crate::osm::Way;
    use crate::road::build_roads;

    /// Two ramps beside each other, driven in opposite directions, with a gate.
    fn plaza(apart: f64, lanes: Option<&str>) -> (Network, Vec<Road>, RoadDefaults) {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        for (id, x, y) in [
            (1, -300.0, 0.0),
            (2, 4.0, 0.0),
            (3, 300.0, 0.0),
            (4, 300.0, apart),
            (5, 0.0, apart),
            (6, -300.0, apart),
        ] {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        let text = |(k, v): (&str, &str)| (k.to_string(), v.to_string());
        for (id, name) in [(2, "Contoh Toll Plaza"), (5, "")] {
            let tags = [("barrier", "toll_booth"), ("name", name)].map(text);
            osm.node_tags.insert(id, tags.into());
        }
        // Everybody keeps left, so the one in the north leads east.
        for (id, nodes) in [(1, vec![3, 2, 1]), (2, vec![6, 5, 4])] {
            let mut tags = vec![("highway", "motorway_link"), ("oneway", "yes")];
            tags.extend(lanes.map(|l| ("lanes", l)));
            osm.ways.push(Way {
                id,
                nodes,
                tags: tags.into_iter().map(text).collect(),
            });
        }
        let defaults = RoadDefaults::load(None).unwrap();
        let mut net = build_network(
            &osm,
            &projection,
            &defaults,
            &Overrides::default(),
            &Selection::default(),
        )
        .unwrap();
        plan_gates(&osm, &mut net, &defaults.toll);
        let far = DVec2::splat(600.0);
        let field = HeightField::from_fn(-far, far, 0, |_| Some(10.0));
        let (roads, _) = build_roads(&net, &field, &[]);
        (net, roads, defaults)
    }

    #[test]
    fn lanes_lead_between_the_islands_of_both_directions() {
        for (apart, tag, expected) in [(15.0, Some("3"), 3), (10.0, None, 2)] {
            let (net, roads, defaults) = plaza(apart, tag);
            assert_eq!(net.gates.len(), 2, "{:?}", net.notes);
            assert!(net.gates.iter().all(|g| g.lanes == expected));
            let lanes = build_lanes(&net, &roads, &cluster_junctions(&net, &roads));
            let stored = place_gates(&net, &roads, &lanes, &defaults.toll, Island::Java);
            let gates: Vec<_> = stored
                .iter()
                .flat_map(|(id, list)| list.iter().map(move |g| (id.origin(), g)))
                .collect();
            let [(origin, gate)] = gates[..] else {
                panic!("one roof for both directions")
            };
            assert_eq!(gate.name, "Contoh");
            assert_eq!(gate.islands.len(), 2 * (usize::from(expected) + 1));
            let islands: Vec<DVec2> = gate
                .islands
                .iter()
                .map(|i| i.position.to_world(origin).plane())
                .collect();
            // Nothing stands in anything else.
            for (i, a) in islands.iter().enumerate() {
                for b in &islands[..i] {
                    let gap = a.distance(*b) - defaults.toll.island_m;
                    assert!(gap > -0.1, "{gap}");
                }
            }
            let mut through = 0;
            for lane in &lanes {
                for w in lane.points.windows(2) {
                    let (a, b) = (w[0].plane(), w[1].plane());
                    if a.x.min(b.x) > islands[0].x || a.x.max(b.x) <= islands[0].x {
                        continue;
                    }
                    through += 1;
                    assert_eq!(lane.speed_kmh, defaults.toll.speed_kmh);
                    let free = islands.iter().map(|i| (i.y - a.y).abs());
                    let free = free.fold(f64::INFINITY, f64::min);
                    assert!((free - defaults.toll.pitch_m / 2.0).abs() < 0.1, "{free}");
                }
            }
            assert_eq!(through, 2 * usize::from(expected));
        }
    }

    #[test]
    fn a_gate_makes_way_for_a_junction() {
        let (net, roads, defaults) = plaza(15.0, None);
        let graph = build_lanes(&net, &roads, &cluster_junctions(&net, &roads));
        // Ways across a junction that end this far to the east, over all lanes.
        let gate = |until: f64| {
            let mut lanes = graph.clone();
            for y in [-6.0, -4.0, -2.0, 0.0, 2.0, 4.0, 6.0, 13.0, 15.0, 17.0] {
                let mut way = graph[0].clone();
                way.kind = LaneKind::Connector;
                let points = (0..200).map(|i| until - f64::from(i));
                way.points = points.map(|x| WorldPos::new(x, y, 10.0)).collect();
                lanes.push(way);
            }
            let stored = place_gates(&net, &roads, &lanes, &defaults.toll, Island::Java);
            let mut gates = stored.iter().flat_map(|(id, list)| list.iter().zip([id]));
            let found = gates
                .next()
                .map(|(g, id)| g.position.to_world(id.origin()).east);
            assert!(gates.next().is_none());
            found
        };
        let usual = gate(-100.0).unwrap();
        assert!((usual - 2.0).abs() < 4.0, "{usual}");
        let moved = gate(0.0).unwrap();
        assert!((13.0..30.0).contains(&moved), "{moved}");
        assert_eq!(gate(90.0), None);
    }

    #[test]
    fn islands_do_not_stand_in_a_lane_that_bends() {
        let (net, roads, defaults) = plaza(15.0, None);
        let straight = build_lanes(&net, &roads, &cluster_junctions(&net, &roads));
        // The lanes turn to the north from this far east on, `bend` metres over
        // the first 10 m. They lead west in the south and east in the north.
        let islands = |from: f64, bend: f64| {
            let mut lanes = straight.clone();
            for lane in &mut lanes {
                for p in &mut lane.points {
                    let past = (p.east - from).max(0.0) / 10.0;
                    p.north += bend * past * past;
                }
            }
            let stored = place_gates(&net, &roads, &lanes, &defaults.toll, Island::Java);
            let gates = stored.iter().flat_map(|(id, l)| l.iter().zip([id]));
            let mut east = Vec::new();
            for (gate, id) in gates {
                for island in &gate.islands {
                    let at = island.position.to_world(id.origin()).plane();
                    let steps = lanes.iter().flat_map(|l| &l.points);
                    for p in steps.filter(|p| (p.east - at.x).abs() < 10.75) {
                        assert!((p.north - at.y).abs() > 2.0, "{at} {p:?}");
                    }
                    east.push(at.x);
                }
            }
            east.first().copied()
        };
        let usual = islands(100.0, 1.0).unwrap();
        assert!((usual - 2.0).abs() < 4.0, "{usual}");
        let moved = islands(0.0, 1.0).unwrap();
        assert!((-20.0..-2.0).contains(&moved), "{moved}");
        assert_eq!(islands(-60.0, 1.0), None);
    }

    #[test]
    fn of_two_gates_in_a_row_one_is_built() {
        let (mut net, ..) = plaza(15.0, None);
        let gate = |node, name: &str| Found {
            chain: 0,
            id: node as i64,
            node,
            name: name.into(),
            lanes: 2,
            dir: 1.0,
            room: [100.0; 2],
        };
        let last = net.chains[0].points.len() - 1;
        let length = net.chains[0].along(last);
        let mut found = vec![gate(0, ""), gate(1, "Contoh"), gate(last, "")];
        let near = net.chains[0].along(1) + 1.0;
        assert!(length - near > near);
        one_at_a_time(&mut net, &mut found, near);
        assert_eq!(found.iter().map(|f| f.node).collect::<Vec<_>>(), [1, last]);
        assert!(net.notes.last().unwrap().contains("node 0 terlalu dekat"));
    }

    #[test]
    fn a_gate_without_room_is_left_out_and_noted() {
        // With less room there is one lane less, down to one.
        let (net, ..) = plaza(5.0, None);
        assert!(net.gates.len() == 2 && net.gates.iter().all(|g| g.lanes == 1));
        let (net, ..) = plaza(1.0, None);
        assert!(net.gates.is_empty());
        assert!(net.notes.iter().any(|n| n.contains("tidak muat")));
    }

    #[test]
    fn names_lose_the_words_for_a_gate() {
        assert_eq!(place_name("GT Serang Barat"), "Serang Barat");
        assert_eq!(place_name("Gerbang Tol Cikeusal"), "Cikeusal");
        assert_eq!(place_name("Kota Baru Toll Plaza"), "Kota Baru");
        assert_eq!(place_name("Merak"), "Merak");
    }
}
