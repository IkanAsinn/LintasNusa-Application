//! Guard rails: where the source has them, and where a main road runs along a
//! drop. The second kind is an estimate, because few rails are mapped.

use crate::build::yaw_units;
use crate::junction::{EdgePoint, Mouth};
use crate::lanes::Lane;
use crate::network::{Network, WayAttrs};
use crate::place::Index;
use crate::road::{Nearby, Road};
use crate::scenery::Village;
use crate::site::Forecourts;
use crate::terrain::Ground;
use crate::{angle_between, in_parallel_near};
use geo::{ChunkId, Island, WorldPos};
use glam::DVec2;
use map_format::{QPoint, RailSpan, RoadClass, SHOULDER_DROP};
use std::collections::BTreeMap;

/// Distance of the rail from the outer edge of the shoulder.
const BEHIND_SHOULDER: f64 = 0.12;
/// No pavement, that of the shoulder included, is closer to a rail than this.
const CLEAR: f64 = 0.32;
/// A mapped rail belongs to the road edge this close to it.
const MAPPED_REACH: f64 = 3.5;
/// Ground this far behind the rail tells how deep a car would fall.
const LOOK_BEHIND: f64 = 12.0;
/// Drops that need a rail: on the outside of a turn, and anywhere.
const DROP_IN_TURN: f64 = 3.0;
const DROP: f64 = 6.0;
/// Turns sharper than this count as a turn.
const TURN_RADIUS: f64 = 160.0;
/// Shorter rails are left out, shorter gaps are closed.
const SHORTEST: f64 = 14.0;
const HOUSE_DISTANCE: f64 = 9.0;

/// Which intervals of a road have a rail on their left and right.
pub struct Rails(Vec<[Vec<bool>; 2]>);

impl Rails {
    pub fn plan(
        net: &Network,
        roads: &[Road],
        ground: &Ground,
        courts: &Forecourts,
        village: &Village,
        mapped: &[Vec<DVec2>],
    ) -> Self {
        let mut index = Index::default();
        for (m, line) in mapped.iter().enumerate() {
            for w in line.windows(2) {
                let reach = DVec2::splat(MAPPED_REACH);
                index.add(m, [w[0].min(w[1]) - reach, w[0].max(w[1]) + reach]);
            }
        }
        let place = |road: &Road, i: usize, side: usize| -> bool {
            let a = road.attrs(i, &net.attrs);
            if a.bridge || a.tunnel || road.in_junction(i) || road.in_junction(i + 1) {
                return false;
            }
            let s = &road.stations[i];
            let sign = SIDES[side];
            let p = s.offset(sign * (s.outer(sign) + BEHIND_SHOULDER));
            // Another road joins here or runs beside this one.
            if ground.road_distance(p) < (0.8 * (s.shoulder(sign) - s.paved(sign))).max(CLEAR)
                || courts.distance(p) < 1.0
                || village.is_taken(p, 0.4)
            {
                return false;
            }
            if index
                .at(p)
                .any(|m| distance_to(&mapped[m], p) < MAPPED_REACH)
            {
                return true;
            }
            let main = matches!(
                a.class,
                RoadClass::Motorway | RoadClass::Trunk | RoadClass::Primary
            );
            if !main || village.near_house(p, HOUSE_DISTANCE) {
                return false;
            }
            let next = &road.stations[i + 1];
            let bend = angle_between(s.right, next.right) / (next.along - s.along);
            // Clockwise is a turn to the right, whose outside is on the left.
            let outside = bend * sign > 1.0 / TURN_RADIUS;
            let drop = s.up - ground.height(p + s.right * sign * LOOK_BEHIND);
            drop > if outside { DROP_IN_TURN } else { DROP }
        };
        let all = in_parallel_near(roads, Road::start, |road| {
            [0, 1].map(|side| {
                let drawn = road.drawn[0]..road.drawn[1];
                let mut row: Vec<bool> = (0..road.intervals.len())
                    .map(|i| drawn.contains(&i) && place(road, i, side))
                    .collect();
                let along = |i: usize| road.stations[i].along;
                // First gaps, then short pieces. Gaps at a junction stay.
                for value in [false, true] {
                    let mut i = 0;
                    while i < row.len() {
                        let end = (i..row.len()).find(|&k| row[k] != row[i]);
                        let end = end.unwrap_or(row.len());
                        let inner = i > 0 && end < row.len();
                        let open = (i..end).any(|k| road.in_junction(k) || blocked(road, k, net));
                        if row[i] == value
                            && along(end) - along(i) < SHORTEST
                            && (value || (inner && !open))
                        {
                            row[i..end].fill(!value);
                        }
                        i = end;
                    }
                }
                // Filled gaps must not cross what stopped the rail there.
                for (i, on) in row.iter_mut().enumerate() {
                    let foot = |i: usize| {
                        let s = &road.stations[i];
                        s.offset(SIDES[side] * (s.outer(SIDES[side]) + BEHIND_SHOULDER))
                    };
                    let s = &road.stations[i];
                    let least = (0.8 * (s.shoulders[side] - s.paved[side])).max(CLEAR);
                    let ends = [foot(i), foot(i + 1)];
                    // Another road may cut in between two stations.
                    *on = *on
                        && [ends[0], (ends[0] + ends[1]) / 2.0]
                            .iter()
                            .all(|&p| ground.road_distance(p) >= least)
                        && courts.distance(ends[0]) >= 1.0
                        && !village.is_taken(ends[0], 0.4);
                }
                row
            })
        });
        Self(all)
    }

    /// Is there a rail on this side (-1 left, 1 right) of a station?
    pub fn beside(&self, road: usize, station: usize, side: f64) -> bool {
        let row = &self.0[road][usize::from(side > 0.0)];
        row.get(station).is_some_and(|&on| on) || (station > 0 && row[station - 1])
    }

    /// Length of all rails in metres.
    pub fn length(&self, roads: &[Road]) -> f64 {
        let spans = self.0.iter().zip(roads).flat_map(|(rows, road)| {
            let along = |i: usize| road.stations[i + 1].along - road.stations[i].along;
            let on = move |row: &Vec<bool>| -> f64 {
                (0..row.len()).filter(|&i| row[i]).map(along).sum()
            };
            rows.iter().map(on).collect::<Vec<_>>()
        });
        spans.fold(0.0, |all, length: f64| all + length)
    }

    /// Also those that close the gap in the railing of a bridge where another
    /// road joins.
    pub fn spans(
        &self,
        island: Island,
        roads: &[Road],
        mouths: &[Mouth],
    ) -> BTreeMap<ChunkId, Vec<RailSpan>> {
        let mut out: BTreeMap<ChunkId, Vec<RailSpan>> = BTreeMap::new();
        for (rows, road) in self.0.iter().zip(roads) {
            for (row, sign) in rows.iter().zip(SIDES) {
                for i in (0..row.len()).filter(|&i| row[i]) {
                    let ends = [i, i + 1].map(|k| {
                        let s = &road.stations[k];
                        let out = s.outer(sign) + BEHIND_SHOULDER;
                        let slope = if sign < 0.0 {
                            s.left_slope
                        } else {
                            s.right_slope
                        };
                        let p = s.offset(sign * out);
                        let up = s.up + slope * out - SHOULDER_DROP;
                        (WorldPos::new(p.x, p.y, up), yaw_units(-s.right * sign))
                    });
                    let [a, b] = [ends[0].0.plane(), ends[1].0.plane()];
                    // On the inside of a hairpin they come very close.
                    if a.distance(b) < 0.4 {
                        continue;
                    }
                    let id = ChunkId::containing(island, (a + b) / 2.0);
                    let last = !row.get(i + 1).is_some_and(|&on| on);
                    out.entry(id).or_default().push(RailSpan {
                        from: QPoint::from_world(ends[0].0, id.origin()),
                        to: QPoint::from_world(ends[1].0, id.origin()),
                        yaw: ends.map(|e| e.1),
                        last,
                    });
                }
            }
        }
        let mut index = Index::default();
        for (m, mouth) in mouths.iter().enumerate() {
            index.add(m, mouth.extent());
        }
        // Inside the pavement of any road, at the height of a railing there.
        let nearby = Nearby::new(roads);
        let on_pavement = |p: DVec2, up: f64| {
            nearby.around(p).any(|(r, k)| {
                let n = roads[r].nearest_on(k, p);
                n.distance < roads[r].half_width(&n) - 0.1
                    && (-ONE_LEVEL..BELOW_DECK).contains(&(roads[r].surface(&n) - up))
            })
        };
        let edges = mouths.iter().enumerate();
        for (m, [a, b]) in edges.flat_map(|(m, x)| x.open_edge.iter().map(move |e| (m, e))) {
            // Yet another road may join right there.
            let taken = [a.at, (a.at + b.at) / 2.0, b.at].iter().any(|&p| {
                let mut others = index.at(p).filter(|&o| o != m).map(|o| &mouths[o]);
                others.any(|o| {
                    let [low, high] = o.extent();
                    p.clamp(low, high) == p && o.distance(p) == 0.0
                })
            });
            let across = [a, b].iter().any(|e| on_pavement(e.at, e.up));
            if a.at.distance(b.at) < 0.4 || taken || across {
                continue;
            }
            let id = ChunkId::containing(island, (a.at + b.at) / 2.0);
            let foot = |e: &EdgePoint| {
                let at = WorldPos::new(e.at.x, e.at.y, e.up);
                QPoint::from_world(at, id.origin())
            };
            out.entry(id).or_default().push(RailSpan {
                from: foot(a),
                to: foot(b),
                yaw: [a, b].map(|e| yaw_units(e.toward)),
                last: true,
            });
        }
        out
    }
}

/// Finds where lanes lead across the edge of a bridge, such as where a toll
/// plaza gets wide on one, or so close along it that a car cannot pass, so that
/// its railing leaves room there.
pub fn open_railings(lanes: &[Lane], roads: &mut [Road], attrs: &[WayAttrs]) {
    /// Half a car and some room, and how far along the lane that counts.
    const HALF: f64 = 1.3;
    /// Nothing passes a railing closer than this.
    const TOUCHING: f64 = 1.15;
    const AROUND: f64 = 16.0;
    /// A railing this far below a lane or above it does not touch a car there.
    const BELOW: f64 = -1.0;
    const ABOVE: f64 = 1.6;
    let nearby = Nearby::new(roads);
    let cross = |[a, b]: [DVec2; 2], [c, d]: [DVec2; 2]| {
        let side = |a: DVec2, b: DVec2, p: DVec2| (b - a).perp_dot(p - a) > 0.0;
        side(a, b, c) != side(a, b, d) && side(c, d, a) != side(c, d, b)
    };
    let found = in_parallel_near(lanes, start_of, |lane| {
        // Railings that the lane crosses between two of its points, or that a
        // car there touches.
        let between = |k: usize, reach: f64| -> Vec<(usize, usize, usize)> {
            let [a, b] = [k, k + 1].map(|k| lane.points[k]);
            let way = [a.plane(), b.plane()];
            let bridge = |&(r, i): &(usize, usize)| roads[r].attrs(i, attrs).bridge;
            let sides = nearby.around(way[0]).filter(bridge);
            let sides = sides.flat_map(|(r, i)| [(r, i, 0), (r, i, 1)]);
            sides
                .filter(|&(r, i, k)| {
                    let ends = [i, i + 1].map(|i| {
                        let s = &roads[r].stations[i];
                        s.offset(SIDES[k] * s.outer(SIDES[k]))
                    });
                    let close = |p: &DVec2| distance_to(&way, *p) < reach;
                    let at_car = [i, i + 1].iter().any(|&i| {
                        let s = &roads[r].stations[i];
                        let edge = s.up + s.half_width * [s.left_slope, s.right_slope][k];
                        let above = [a.up, b.up].map(|up| edge - up);
                        above[0].min(above[1]) < ABOVE && above[0].max(above[1]) > BELOW
                    });
                    at_car && roads[r].is_drawn(i) && (cross(way, ends) || ends.iter().any(close))
                })
                .collect()
        };
        let steps = 0..lane.points.len().saturating_sub(1);
        let mut open = Vec::new();
        for at in steps.clone() {
            for (r, i, side) in between(at, TOUCHING) {
                open.push((r, i, side));
                let here = lane.points[at].plane();
                let near = |k: &usize| lane.points[*k].plane().distance(here) < AROUND;
                for k in steps.clone().filter(near) {
                    let beside = between(k, HALF).into_iter();
                    open.extend(beside.filter(|b| b.0 == r && b.2 == side));
                }
            }
        }
        open
    });
    for (r, i, side) in found.into_iter().flatten() {
        for i in [i, i + 1] {
            roads[r].crossed.entry(i).or_default()[side] = true;
        }
    }
}

fn start_of(lane: &Lane) -> DVec2 {
    lane.points[0].plane()
}

/// Roads further above or below than this do not touch.
const ONE_LEVEL: f64 = 2.5;
/// A bridge has to be this far above the edge of a junction for a rail there.
const BELOW_DECK: f64 = 4.0;

const SIDES: [f64; 2] = [-1.0, 1.0];

fn blocked(road: &Road, i: usize, net: &Network) -> bool {
    let a = road.attrs(i, &net.attrs);
    a.bridge || a.tunnel
}

fn distance_to(line: &[DVec2], p: DVec2) -> f64 {
    let pairs = line.windows(2).map(|w| {
        let along = w[1] - w[0];
        let t = (p - w[0]).dot(along) / along.length_squared().max(1e-9);
        (w[0] + along * t.clamp(0.0, 1.0)).distance(p)
    });
    pairs.fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osm::{OsmData, Way};
    use map_format::LaneKind;

    /// A lane leaves a bridge through its edge, another one stays beside it.
    #[test]
    fn a_railing_opens_only_where_a_lane_leads_across() {
        let projection = Island::Java.projection();
        let mut osm = OsmData::default();
        for (id, x) in [(1, -150.0), (2, 150.0)] {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, 0.0)));
        }
        let tags = [("highway", "primary"), ("oneway", "yes"), ("bridge", "yes")];
        osm.ways.push(Way {
            id: 1,
            nodes: vec![1, 2],
            tags: tags.map(|(k, v)| (k.to_string(), v.to_string())).into(),
        });
        let net = crate::network::build_network(
            &osm,
            &projection,
            &crate::config::RoadDefaults::load(None).unwrap(),
            &crate::config::Overrides::default(),
            &crate::network::Selection::default(),
        )
        .unwrap();
        let far = DVec2::splat(400.0);
        let field = crate::dem::HeightField::from_fn(-far, far, 0, |_| Some(5.0));
        let (mut roads, _) = crate::road::build_roads(&net, &field, &[]);
        let middle = roads[0].stations[roads[0].stations.len() / 2];
        let edge = middle.outer(1.0);
        let lane = |aside: [f64; 2]| {
            let points = (0..=20).map(|k| {
                let t = f64::from(k) / 20.0;
                let p = middle.offset(aside[0] + (aside[1] - aside[0]) * t)
                    + middle.right.perp() * (40.0 * (t - 0.5));
                WorldPos::new(p.x, p.y, middle.up)
            });
            crate::lanes::Lane {
                kind: LaneKind::Connector,
                road: 0,
                speed_kmh: 40,
                width: 3.0,
                points: points.collect(),
                next: Vec::new(),
                junction: None,
                arm: 0,
                stations: [0; 2],
                control: map_format::LaneControl::Free,
                passing: vec![false; 20],
            }
        };
        open_railings(&[lane([edge - 1.25; 2])], &mut roads, &net.attrs);
        assert!(roads[0].crossed.is_empty(), "{:?}", roads[0].crossed);
        // A car there would hang over the edge, or stand at the end of the
        // railing where the bridge gets wider.
        let mut along = roads.clone();
        open_railings(&[lane([edge - 0.4; 2])], &mut along, &net.attrs);
        assert!(!along[0].crossed.is_empty());
        open_railings(&[lane([edge - 3.0, edge + 3.0])], &mut roads, &net.attrs);
        let open = &roads[0].crossed;
        let along = |i: &usize| roads[0].stations[*i].along - middle.along;
        let reach = open
            .keys()
            .map(along)
            .fold((0.0f64, 0.0f64), |r, a| (r.0.min(a), r.1.max(a)));
        // 6 m to the side on 40 m, and half a car more on both sides.
        assert!(reach.0 < -8.0 && reach.1 > 8.0, "{reach:?}");
        assert!(reach.0 > -18.0 && reach.1 < 18.0, "{reach:?}");
        assert!(open.values().all(|sides| *sides == [false, true]));
    }
}
