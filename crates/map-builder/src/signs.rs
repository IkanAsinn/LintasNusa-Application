//! Traffic signs: exits and toll gates with names from the map and measured
//! distances, speed limits, bends that need a warning, and kilometre posts.
//!
//! Drivers keep left, so signs stand on their left.

use crate::build::yaw_units;
use crate::lanes::direction;
use crate::network::Network;
use crate::osm::{OsmData, Tags};
use crate::road::{Road, STATION_SPACING, near};
use crate::site::Forecourts;
use crate::terrain::Ground;
use crate::{Result, angle_between, in_file};
use geo::{ChunkId, Island, WorldPos};
use glam::DVec2;
use map_format::{QPoint, RoadClass, RoadSign, SignKind, estimated};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

const BUILT_IN_RULES: &str = include_str!("../config/signs.toml");
/// Posts stand this far behind the shoulder, past the guard rail.
const BEHIND_SHOULDER: f64 = 0.75;
/// And this far from the pavement of any road.
const CLEAR: f64 = 0.45;
/// Two signs that look the same way are at least this far apart.
const APART: f64 = 22.0;
/// The ground may be this much lower than the road.
const DEEPEST: f64 = 5.0;
/// Steps in which a free place is looked for.
const STEP: f64 = 5.0;
/// The board between a ramp and the road needs this much room.
const GORE: f64 = 3.4;
/// Destinations are looked for this far along a ramp.
const RAMP_REACH: f64 = 400.0;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignRules {
    exit_ahead_m: Vec<u16>,
    toll_ahead_m: Vec<u16>,
    distances_after_m: f64,
    distances_most: usize,
    limit_after_m: f64,
    limit_again_m: f64,
    bend_push: f64,
    bend_least_deg: f64,
    bend_lead_s: f64,
    km_agree: f64,
    drop: Vec<String>,
    rename: BTreeMap<String, String>,
}

impl SignRules {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        match path {
            Some(p) => in_file(toml::from_str(&in_file(std::fs::read_to_string(p), p)?), p),
            None => toml::from_str(BUILT_IN_RULES).map_err(|e| e.to_string()),
        }
    }

    /// The places of a `destination` tag that belong on a sign.
    fn places(&self, tag: &str) -> Vec<String> {
        let mut places: Vec<String> = Vec::new();
        for name in tag.split([';', '/']).map(str::trim) {
            let name = self.rename.get(name).map_or(name, String::as_str);
            let known = places.iter().any(|p| p == name);
            if !name.is_empty() && !known && !self.drop.iter().any(|d| d == name) {
                places.push(name.to_owned());
            }
        }
        places
    }
}

/// A sign in world coordinates.
#[derive(Clone, Debug)]
pub struct Board {
    pub kind: SignKind,
    pub at: WorldPos,
    /// Driving direction of those who read it.
    pub ahead: DVec2,
    pub value: u16,
    pub lines: Vec<String>,
}

/// Where a ramp leaves a one-way road.
struct Exit {
    road: usize,
    sense: f64,
    along: f64,
    arm: usize,
    end: usize,
    number: String,
    name: String,
    places: Vec<String>,
}

struct Planner<'a> {
    net: &'a Network,
    roads: &'a [Road],
    ground: &'a Ground<'a>,
    courts: &'a Forecourts,
    /// Roads that merge into each road, and which of their ends does.
    ramps: Vec<Vec<(usize, usize)>>,
    boards: Vec<Board>,
}

pub fn plan_signs(
    osm: &OsmData,
    net: &Network,
    roads: &[Road],
    ground: &Ground,
    courts: &Forecourts,
    rules: &SignRules,
) -> Vec<Board> {
    let tags: BTreeMap<i64, &Tags> = osm.ways.iter().map(|w| (w.id, &w.tags)).collect();
    let mut ramps = vec![Vec::new(); roads.len()];
    for (a, road) in roads.iter().enumerate() {
        for (end, merge) in road.merges.iter().enumerate() {
            if let Some(merge) = merge {
                ramps[merge.main].push((a, end));
            }
        }
    }
    let mut plan = Planner {
        ramps,
        net,
        roads,
        ground,
        courts,
        boards: Vec::new(),
    };
    let exits = find_exits(osm, net, roads, &tags, rules);
    plan.exits(&exits, &tags, rules);
    plan.gates(rules);
    for r in 0..roads.len() {
        for sense in [1.0, -1.0] {
            plan.limits(r, sense, &tags, rules);
            plan.bends(r, sense, rules);
        }
    }
    plan.kilometres(osm, rules);
    plan.boards
}

/// By chunk, as they are stored.
pub fn store_signs(boards: &[Board], island: Island) -> BTreeMap<ChunkId, Vec<RoadSign>> {
    let mut out: BTreeMap<ChunkId, Vec<RoadSign>> = BTreeMap::new();
    for b in boards {
        let id = ChunkId::containing(island, b.at.plane());
        out.entry(id).or_default().push(RoadSign {
            kind: b.kind,
            position: QPoint::from_world(b.at, id.origin()),
            yaw: yaw_units(b.ahead),
            value: b.value,
            lines: b.lines.clone(),
        });
    }
    out
}

type WayTags<'a> = BTreeMap<i64, &'a Tags>;

/// The first places named on the way from one end of a road.
fn destination(
    net: &Network,
    road: &Road,
    from: usize,
    sense: f64,
    tags: &WayTags,
    rules: &SignRules,
) -> Vec<String> {
    let start = road.stations[from].along;
    let mut i = if sense > 0.0 {
        Some(from)
    } else {
        from.checked_sub(1)
    };
    while let Some(k) = i.filter(|&k| k < road.intervals.len()) {
        if (road.stations[k].along - start).abs() > RAMP_REACH {
            break;
        }
        let way = road.attrs(k, &net.attrs).way;
        if let Some(value) = tags.get(&way).and_then(|t| t.get("destination")) {
            return rules.places(value);
        }
        i = if sense > 0.0 {
            Some(k + 1)
        } else {
            k.checked_sub(1)
        };
    }
    Vec::new()
}

fn find_exits(
    osm: &OsmData,
    net: &Network,
    roads: &[Road],
    tags: &WayTags,
    rules: &SignRules,
) -> Vec<Exit> {
    let mut exits = Vec::new();
    for (node, junction) in &net.junctions {
        let Some((main, _)) = junction.through else {
            continue;
        };
        let road = &roads[main];
        let joint = road.passes[node];
        let sense = f64::from(direction(
            road,
            joint.min(road.intervals.len() - 1),
            &net.attrs,
        ));
        if sense == 0.0 {
            continue;
        }
        for &(arm, end) in &junction.arms {
            let ramp = &roads[arm];
            let first = if end == 0 {
                0
            } else {
                ramp.intervals.len() - 1
            };
            let away = if end == 0 { 1 } else { -1 };
            if arm == main || ramp.merges[end].is_none() {
                continue;
            }
            if direction(ramp, first, &net.attrs) != away {
                continue;
            }
            let from = if end == 0 { 0 } else { ramp.stations.len() - 1 };
            let own = osm.node_tags.get(node);
            let tag = |key: &str| {
                let own =
                    own.filter(|t| t.get("highway").is_some_and(|h| h == "motorway_junction"));
                own.and_then(|t| t.get(key)).cloned().unwrap_or_default()
            };
            exits.push(Exit {
                road: main,
                sense,
                along: road.stations[joint].along,
                arm,
                end,
                number: tag("ref"),
                name: tag("name"),
                places: destination(net, ramp, from, f64::from(away), tags, rules),
            });
        }
    }
    exits
}

impl Exit {
    /// Number, name and places, without saying anything twice.
    fn lines(&self) -> Vec<String> {
        let places = self.places.iter().filter(|p| **p != self.name).take(3);
        [self.number.clone(), self.name.clone()]
            .into_iter()
            .chain(places.cloned())
            .collect()
    }

    fn says_something(&self) -> bool {
        !self.name.is_empty() || !self.places.is_empty()
    }
}

impl Planner<'_> {
    fn is_motorway(&self, road: usize, along: f64) -> bool {
        let road = &self.roads[road];
        let a = road.attrs(road.locate(along).0, &self.net.attrs);
        a.class == RoadClass::Motorway && !a.link
    }

    /// Is this place free for a sign that is read by traffic going `ahead`?
    fn is_free(&self, p: DVec2, up: f64, ahead: DVec2) -> bool {
        self.ground.road_distance(p) >= CLEAR
            && self.ground.port_distance(p) > 1.0
            && self.courts.distance(p) > 1.0
            && up - self.ground.height(p) < DEEPEST
            && self.boards.iter().all(|b| {
                let away = b.at.plane().distance(p);
                away > if b.ahead.dot(ahead) > 0.5 { APART } else { 1.5 }
            })
    }

    /// The place on the left of a road nearest to `along`, at most `slack` away.
    fn beside(&self, r: usize, sense: f64, along: f64, slack: f64) -> Option<(WorldPos, DVec2)> {
        let road = &self.roads[r];
        let steps = (slack / STEP) as i32;
        let tries = (0..=steps).flat_map(|k| [f64::from(k) * STEP, f64::from(-k) * STEP]);
        tries
            .map(|away| along + away)
            .filter(|a| (1.0..road.length() - 1.0).contains(a))
            .find_map(|along| {
                let (i, t) = road.locate(along);
                let a = road.attrs(i, &self.net.attrs);
                let drawn = (road.drawn[0]..road.drawn[1]).contains(&i);
                // Before a bend in a two-way road may come a one-way part of it.
                let own = f64::from(direction(road, i, &self.net.attrs));
                let against = own != 0.0 && own != sense;
                if a.bridge || a.tunnel || a.toll || !drawn || against || road.in_junction(i) {
                    return None;
                }
                let s = road.at(i, t);
                let side = -sense;
                let slope = if side < 0.0 {
                    s.left_slope
                } else {
                    s.right_slope
                };
                let up = s.up + slope * s.half_width;
                let p = s.offset(side * (s.outer(side) + BEHIND_SHOULDER));
                let ahead = s.forward() * sense;
                self.is_free(p, up, ahead)
                    .then_some((WorldPos::new(p.x, p.y, up), ahead))
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn stand(
        &mut self,
        kind: SignKind,
        road: usize,
        sense: f64,
        along: f64,
        slack: f64,
        value: u16,
        lines: Vec<String>,
    ) -> bool {
        let Some((at, ahead)) = self.beside(road, sense, along, slack) else {
            return false;
        };
        self.boards.push(Board {
            kind,
            at,
            ahead,
            value,
            lines,
        });
        true
    }

    fn exits(&mut self, exits: &[Exit], tags: &WayTags, rules: &SignRules) {
        for e in exits.iter().filter(|e| e.says_something()) {
            if self.is_motorway(e.road, e.along) {
                self.gore(e);
                for &metres in &rules.exit_ahead_m {
                    let along = e.along - e.sense * f64::from(metres);
                    let slack = 0.03 * f64::from(metres);
                    let kind = SignKind::ExitAhead;
                    self.stand(kind, e.road, e.sense, along, slack, metres, e.lines());
                }
            } else {
                self.fork(e, tags, rules);
            }
        }
        for e in exits {
            if !self.is_motorway(e.road, e.along) {
                continue;
            }
            let from = e.along + e.sense * rules.distances_after_m;
            let mut next: Vec<(f64, &str)> = exits
                .iter()
                .filter(|o| (o.road, o.sense) == (e.road, e.sense) && !o.name.is_empty())
                .map(|o| ((o.along - from) * e.sense, o.name.as_str()))
                .filter(|o| o.0 > 1500.0)
                .collect();
            next.sort_by(|a, b| a.0.total_cmp(&b.0));
            next.dedup_by(|b, a| a.1 == b.1);
            let lines: Vec<String> = next
                .iter()
                .take(rules.distances_most)
                .flat_map(|(away, name)| [(*name).to_owned(), format!("{:.0}", away / 1000.0)])
                .collect();
            if !lines.is_empty() {
                self.stand(SignKind::Distances, e.road, e.sense, from, 60.0, 0, lines);
            }
        }
    }

    /// In the wedge between the road and the ramp.
    fn gore(&mut self, e: &Exit) {
        let (road, ramp) = (&self.roads[e.road], &self.roads[e.arm]);
        let Some(merge) = ramp.merges[e.end] else {
            return;
        };
        let most = (merge.parts + 40).min(ramp.intervals.len());
        let place = (merge.parts..most).find_map(|k| {
            let s = &ramp.stations[ramp.from_end(e.end, k)];
            let n = road.nearest_in(near(road, merge.joint, k), s.pos);
            let m = road.at(n.interval, n.t);
            let gap = n.lateral.abs() - m.half_width - s.half_width;
            let edge = m.half_width + gap * 0.5;
            let bridge = road.attrs(n.interval, &self.net.attrs).bridge;
            let up = m.up
                + if n.lateral < 0.0 {
                    m.left_slope
                } else {
                    m.right_slope
                } * m.half_width;
            let p = m.offset(edge.copysign(n.lateral));
            (gap >= GORE && !bridge).then_some((WorldPos::new(p.x, p.y, up), m.forward() * e.sense))
        });
        if let Some((at, ahead)) =
            place.filter(|(at, ahead)| self.is_free(at.plane(), at.up, *ahead))
        {
            self.boards.push(Board {
                kind: SignKind::Exit,
                at,
                ahead,
                value: 0,
                lines: e.lines(),
            });
        }
    }

    /// Two ways on: each gets a board with an arrow, on its own side.
    fn fork(&mut self, e: &Exit, tags: &WayTags, rules: &SignRules) {
        let road = &self.roads[e.road];
        let Some(merge) = self.roads[e.arm].merges[e.end] else {
            return;
        };
        let straight = destination(self.net, road, merge.joint, e.sense, tags, rules);
        // Seen by the driver.
        let on_right = merge.side * e.sense > 0.0;
        let kinds = [SignKind::GuideLeft, SignKind::GuideRight];
        let ways = [(on_right, &e.places), (!on_right, &straight)];
        // Shortly before the fork, one behind the other on the left.
        for (k, (right, places)) in ways.into_iter().enumerate() {
            if places.is_empty() || straight == e.places {
                continue;
            }
            let along = e.along - e.sense * (25.0 + 30.0 * k as f64);
            let lines = places.iter().take(3).cloned().collect();
            self.stand(
                kinds[usize::from(right)],
                e.road,
                e.sense,
                along,
                12.0,
                0,
                lines,
            );
        }
    }

    fn gates(&mut self, rules: &SignRules) {
        for g in &self.net.gates {
            let road = &self.roads[g.chain];
            let Some(at) = g.middle(road) else {
                continue;
            };
            let before = if g.dir > 0.0 { at } else { road.length() - at };
            let on_ramp =
                !self.is_motorway(g.chain, (at - 100.0 * g.dir).clamp(0.0, road.length()));
            for &metres in &rules.toll_ahead_m {
                let away = f64::from(metres);
                // Not where the next junction is still to come.
                if before < away + 20.0 || (!on_ramp && metres < 500) {
                    continue;
                }
                let lines = vec![g.name.clone()];
                let along = at - g.dir * away;
                let kind = SignKind::TollAhead;
                let stands = self.stand(kind, g.chain, g.dir, along, 0.05 * away, metres, lines);
                if on_ramp && stands {
                    break;
                }
            }
        }
    }

    /// Intervals of a road in the order in which this direction drives them.
    fn driven(&self, r: usize, sense: f64) -> Vec<usize> {
        let road = &self.roads[r];
        let all = road.drawn[0]..road.drawn[1];
        let allowed = |&i: &usize| {
            let own = f64::from(direction(road, i, &self.net.attrs));
            own == 0.0 || own == sense
        };
        if sense > 0.0 {
            all.filter(allowed).collect()
        } else {
            all.rev().filter(allowed).collect()
        }
    }

    fn limits(&mut self, r: usize, sense: f64, tags: &WayTags, rules: &SignRules) {
        let road = &self.roads[r];
        // Who drives onto the road has not seen the sign.
        let joins: Vec<f64> = self.ramps[r]
            .iter()
            .filter_map(|&(a, end)| {
                let ramp = &self.roads[a];
                let m = ramp.merges[end]?;
                let i = if end == 0 {
                    0
                } else {
                    ramp.intervals.len() - 1
                };
                let into = if end == 0 { -1 } else { 1 };
                let part = road.stations[m.joint].along + sense * STATION_SPACING * m.parts as f64;
                (direction(ramp, i, &self.net.attrs) == into).then_some(part)
            })
            .collect();
        let mut posted: Option<(u8, f64)> = None;
        let mut wanted: Vec<(f64, u8, i64)> = Vec::new();
        for i in self.driven(r, sense) {
            let a = road.attrs(i, &self.net.attrs);
            let known = a.estimated & estimated::MAXSPEED == 0 && !a.toll;
            if !known || a.class > RoadClass::Secondary {
                posted = None;
                continue;
            }
            let along = road.stations[i].along;
            let again = posted.is_none_or(|(speed, since)| {
                let gone = (along - since) * sense;
                let joined = joins
                    .iter()
                    .any(|j| (j - since) * sense > 0.0 && (along - j) * sense >= 0.0);
                speed != a.speed_kmh || gone > rules.limit_again_m || joined
            });
            if again {
                posted = Some((a.speed_kmh, along));
                wanted.push((along, a.speed_kmh, a.way));
            }
        }
        for (k, &(along, speed, way)) in wanted.iter().enumerate() {
            let end = wanted
                .get(k + 1)
                .map_or(f64::INFINITY, |n| (n.0 - along) * sense);
            // Gone before anybody has read it.
            if end < 80.0 {
                continue;
            }
            let from = along + sense * (rules.limit_after_m + 30.0);
            let kind = SignKind::SpeedLimit;
            self.stand(kind, r, sense, from, 30.0, speed.into(), Vec::new());
            let least = tags.get(&way).and_then(|t| t.get("minspeed"));
            if let Some(least) = least.and_then(|v| v.parse().ok()) {
                let from = from + sense * 40.0;
                self.stand(
                    SignKind::LeastSpeed,
                    r,
                    sense,
                    from,
                    30.0,
                    least,
                    Vec::new(),
                );
            }
        }
    }

    fn bends(&mut self, r: usize, sense: f64, rules: &SignRules) {
        let road = &self.roads[r];
        let driven = self.driven(r, sense);
        let last = road.stations.len() - 1;
        // Where each sharp bend begins and ends, and how far it turns to the right.
        let mut bends: Vec<(f64, f64, f64, f64)> = Vec::new();
        for i in driven {
            let a = road.attrs(i, &self.net.attrs);
            if a.class > RoadClass::Tertiary || a.roundabout || a.toll || road.in_junction(i) {
                continue;
            }
            let (from, to) = (i.saturating_sub(3), (i + 4).min(last));
            let (s, e) = (&road.stations[from], &road.stations[to]);
            let turn = -angle_between(s.right, e.right) * sense;
            let speed = f64::from(a.speed_kmh) / 3.6;
            if turn.abs() / (e.along - s.along) * speed * speed < rules.bend_push {
                continue;
            }
            let here = road.stations[i].along;
            let (next, step) = (&road.stations[i + 1], &road.stations[i]);
            let part = -angle_between(step.right, next.right) * sense;
            match bends.last_mut() {
                Some(b) if (here - b.1).abs() < 30.0 && b.2 * turn > 0.0 => {
                    (b.1, b.2) = (here, b.2 + part);
                }
                _ => bends.push((here, here, part, speed)),
            }
        }
        bends.retain(|b| b.2.abs().to_degrees() > rules.bend_least_deg);
        let mut told = f64::NEG_INFINITY;
        for (k, b) in bends.iter().enumerate() {
            if b.0 * sense < told {
                continue;
            }
            let next = bends.get(k + 1);
            let other = next.filter(|n| (n.0 - b.1) * sense < 80.0 && n.2 * b.2 < 0.0);
            let kind = match (b.2 > 0.0, other.is_some()) {
                (false, false) => SignKind::BendLeft,
                (true, false) => SignKind::BendRight,
                (false, true) => SignKind::BendsLeft,
                (true, true) => SignKind::BendsRight,
            };
            let lead = (b.3 * rules.bend_lead_s).clamp(40.0, 150.0);
            let from = b.0 - sense * lead;
            if self.stand(kind, r, sense, from, 20.0, 0, Vec::new()) {
                // One sign is enough for a row of bends.
                told = other.map_or(b.1, |n| n.1) * sense + 150.0;
            }
        }
    }

    /// Exit numbers of toll roads are kilometres, so the zero point follows
    /// from where the exits are.
    fn kilometres(&mut self, osm: &OsmData, rules: &SignRules) {
        // Agreeing exits, road, zero point in kilometres, and sense of counting.
        let mut fits: Vec<(usize, usize, f64, f64)> = Vec::new();
        for (r, road) in self.roads.iter().enumerate() {
            let known: Vec<(f64, f64)> = road
                .passes
                .iter()
                .filter_map(|(node, &at)| {
                    let tags = osm.node_tags.get(node)?;
                    let along = road.stations[at].along / 1000.0;
                    let number = tags.get("ref")?.parse::<f64>().ok()?;
                    let named = tags.get("highway")? == "motorway_junction";
                    (named && self.is_motorway(r, along * 1000.0)).then_some((along, number))
                })
                .collect();
            let best = [1.0, -1.0]
                .into_iter()
                .filter_map(|way| {
                    let mut zero: Vec<f64> = known.iter().map(|(a, n)| n - way * a).collect();
                    zero.sort_by(f64::total_cmp);
                    let middle = *zero.get(zero.len() / 2)?;
                    let agrees =
                        |k: &&(f64, f64)| (k.1 - way * k.0 - middle).abs() < rules.km_agree;
                    let mut numbers: Vec<f64> = known.iter().filter(agrees).map(|k| k.1).collect();
                    numbers.sort_by(f64::total_cmp);
                    numbers.dedup();
                    (numbers.len() >= 2).then_some((numbers.len(), r, middle, way))
                })
                .max_by_key(|f| f.0);
            fits.extend(best);
        }
        fits.sort_by_key(|f| (std::cmp::Reverse(f.0), f.1));
        let mut posts: Vec<(i64, DVec2)> = Vec::new();
        for (_, r, zero, way) in fits {
            let road = &self.roads[r];
            let ends = [zero, zero + way * road.length() / 1000.0];
            let (low, high) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
            for km in low.ceil().max(1.0) as i64..=high.floor() as i64 {
                let mut along = (km as f64 - zero) * way * 1000.0;
                // Both carriageways have it in the same place.
                let place = road.at(road.locate(along).0, road.locate(along).1).pos;
                let twin = posts
                    .iter()
                    .find(|p| p.0 == km && p.1.distance(place) < 1500.0);
                match twin {
                    Some(&(_, p)) => {
                        let n = road.nearest_in(0..road.intervals.len(), p);
                        if n.distance > 60.0 {
                            continue;
                        }
                        along = road.at(n.interval, n.t).along;
                    }
                    None => posts.push((km, place)),
                }
                let sense = f64::from(direction(road, road.locate(along).0, &self.net.attrs));
                if sense != 0.0 && self.is_motorway(r, along) {
                    let kind = SignKind::KmPost;
                    self.stand(kind, r, sense, along, 10.0, km as u16, Vec::new());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_corrected_and_companies_left_out() {
        let rules = SignRules::load(None).unwrap();
        let places = |tag| rules.places(tag).join(", ");
        assert_eq!(
            places("Kota Baru;Kedaton;Kota Bandur Lampung"),
            "Kota Baru, Kedaton, Bandar Lampung"
        );
        assert_eq!(
            places("Cilegon Barat;Krakatau Steel;Anyer/Carita"),
            "Cilegon Barat, Anyer, Carita"
        );
        assert_eq!(
            places("Bandar Lampung; Pelabuhan Penyeberangan ASDP"),
            "Bandar Lampung, Pelabuhan"
        );
        assert_eq!(places("yes"), "");
    }
}
