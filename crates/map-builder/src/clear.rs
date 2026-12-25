//! Ways through junctions that keep a car away from the side of another
//! bridge. Where ramps come together, one is often just above the other, and a
//! lane that moves over slowly would lead right under its edge.

use crate::lanes::Lane;
use crate::network::WayAttrs;
use crate::road::{Nearby, Road};
use glam::DVec2;
use map_format::LaneKind;

/// Half a wide car, and how far from the other bridge the middle of it stays.
const HALF: f64 = 1.0;
const ROOM: f64 = 1.5;
/// A deck whose surface is this far above the way is in the way of a car: less
/// is a step at most, more has room below its 1.1 m.
const IN_THE_WAY: std::ops::Range<f64> = 0.5..3.2;
/// Metres to the side, at most, and per metre along the way.
const FURTHEST: f64 = 1.2;
const TAPER: f64 = 0.05;
/// There has to be pavement at this height where the way moves to.
const LEVEL: f64 = 0.5;

pub fn keep_clear(lanes: &mut [Lane], roads: &[Road], attrs: &[WayAttrs]) {
    let nearby = Nearby::new(roads);
    for lane in lanes.iter_mut().filter(|l| l.kind == LaneKind::Connector) {
        let last = lane.points.len() - 1;
        let at: Vec<DVec2> = lane.points.iter().map(|p| p.plane()).collect();
        let right = |i: usize| {
            let along = at[(i + 1).min(last)] - at[i.saturating_sub(1)];
            -along.normalize_or_zero().perp()
        };
        // To the right of the way, and never at its ends.
        let wanted = |i: usize| -> f64 {
            let mut push = [0.0f64; 2];
            for (r, k) in nearby.around(at[i]) {
                let road = &roads[r];
                if !road.is_drawn(k) || !road.attrs(k, attrs).bridge {
                    continue;
                }
                let n = road.nearest_on(k, at[i]);
                let o = road.at(k, n.t);
                let room = n.distance - o.outer(n.lateral);
                if room >= ROOM || !IN_THE_WAY.contains(&(road.surface(&n) - lane.points[i].up)) {
                    continue;
                }
                let side = usize::from((at[i] - o.pos).dot(right(i)) > 0.0);
                push[side] = push[side].max(ROOM - room);
            }
            (push[1] - push[0]).clamp(-FURTHEST, FURTHEST)
        };
        let mut moves: Vec<f64> = (0..=last).map(wanted).collect();
        if moves.iter().all(|m| *m == 0.0) {
            continue;
        }
        // It comes and goes slowly. At the ends the lanes before and after go on.
        let along = |i: usize| at[i].distance(at[i - 1]) * TAPER;
        let ease = |here: f64, beside: f64, step: f64| {
            let most = (beside.abs() - step).max(0.0).copysign(beside);
            if most.abs() > here.abs() { most } else { here }
        };
        for i in 1..=last {
            moves[i] = ease(moves[i], moves[i - 1], along(i));
        }
        for i in (0..last).rev() {
            moves[i] = ease(moves[i], moves[i + 1], along(i + 1));
        }
        let mut room = 0.0;
        for i in 0..=last {
            moves[i] = moves[i].clamp(-room, room);
            room += if i < last { along(i + 1) } else { 0.0 };
        }
        room = 0.0;
        for i in (0..=last).rev() {
            moves[i] = moves[i].clamp(-room, room);
            room += if i > 0 { along(i) } else { 0.0 };
        }
        let paved = |i: usize| {
            let edge = at[i] + right(i) * (moves[i] + HALF.copysign(moves[i]));
            nearby.around(edge).any(|(r, k)| {
                let n = roads[r].nearest_on(k, edge);
                n.distance < roads[r].half_width(&n)
                    && (roads[r].surface(&n) - lane.points[i].up).abs() < LEVEL
            })
        };
        if !(1..last).all(|i| moves[i] == 0.0 || paved(i)) {
            continue;
        }
        let moved: Vec<DVec2> = (0..=last).map(|i| at[i] + right(i) * moves[i]).collect();
        for (p, to) in lane.points.iter_mut().zip(moved) {
            (p.east, p.north) = (to.x, to.y);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::network::Network;
    use geo::WorldPos;
    use map_format::LaneControl;

    /// Two bridges from west to east, 300 m long, the second one `apart` metres
    /// north of the first and `above` it.
    pub(crate) fn two_bridges(apart: f64, above: f64) -> (Network, Vec<Road>) {
        let projection = geo::Island::Java.projection();
        let mut osm = crate::osm::OsmData::default();
        for (id, x, y) in [
            (1, -150.0, 0.0),
            (2, 150.0, 0.0),
            (3, -150.0, apart),
            (4, 150.0, apart),
        ] {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        let tags = [("highway", "primary"), ("oneway", "yes"), ("bridge", "yes")];
        for (id, nodes) in [(1, vec![1, 2]), (2, vec![3, 4])] {
            osm.ways.push(crate::osm::Way {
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
        let far = DVec2::splat(400.0);
        let field = crate::dem::HeightField::from_fn(-far, far, 0, |_| Some(5.0));
        let (mut roads, _) = crate::road::build_roads(&net, &field, &[]);
        assert_eq!(roads.len(), 2);
        roads.sort_by(|a, b| a.start().y.total_cmp(&b.start().y));
        let up = roads[0].stations[0].up;
        for (road, up) in roads.iter_mut().zip([up, up + above]) {
            for s in &mut road.stations {
                s.up = up;
            }
        }
        (net, roads)
    }

    /// A way through a junction, 2 m from point to point.
    pub(crate) fn connector(from: DVec2, to: DVec2, up: f64) -> Lane {
        let steps = (from.distance(to) / 2.0).ceil() as usize;
        let points = (0..=steps).map(|i| {
            let p = from.lerp(to, i as f64 / steps as f64);
            WorldPos::new(p.x, p.y, up)
        });
        Lane {
            kind: LaneKind::Connector,
            road: 0,
            speed_kmh: 40,
            width: 3.0,
            points: points.collect(),
            next: Vec::new(),
            junction: None,
            arm: 0,
            stations: [0; 2],
            control: LaneControl::Free,
            passing: vec![false; steps],
        }
    }

    #[test]
    fn a_way_keeps_away_from_the_edge_of_a_bridge_above() {
        let moved = |above: f64| {
            let (net, mut roads) = two_bridges(8.0, above);
            let edge = 8.0 - roads[1].stations[20].outer(1.0);
            // Only the middle of the other bridge is there.
            roads[1].drawn = [40, 100];
            let y = edge - 0.7;
            let up = roads[0].stations[0].up;
            let mut lanes = [connector(DVec2::new(-140.0, y), DVec2::new(140.0, y), up)];
            keep_clear(&mut lanes, &roads, &net.attrs);
            let points = &lanes[0].points;
            for w in points.windows(2) {
                let aside = (w[1].north - w[0].north).abs();
                assert!(aside < 2.0 * TAPER + 0.01, "{aside:.2} m aside at once");
            }
            assert_eq!([points[0].north, points[140].north], [y, y]);
            y - points[70].north
        };
        assert!((moved(1.3) - 0.8).abs() < 0.05, "{}", moved(1.3));
        // A step at most, and room for a car below.
        assert_eq!(moved(0.1), 0.0);
        assert_eq!(moved(6.0), 0.0);
    }
}
