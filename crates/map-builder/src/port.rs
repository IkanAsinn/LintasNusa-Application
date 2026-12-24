//! Ferry ports: a level yard at the water with a basin deep enough for a ship.
//!
//! The yard itself, the quay wall and the buildings at the gate are one model,
//! which the game puts down. The builder makes the ground fit under it. All
//! measures come from the frame of the port: `f` metres out to sea and `r`
//! metres to the right of that, from the middle of the quay edge.

use crate::Result;
use crate::config::PortSource;
use crate::network::Network;
use geo::Mercator;
use glam::DVec2;
use map_format::{ObjectKind, Port};

/// Top of the yard and of the road that ends there.
pub const LEVEL: f64 = 3.0;
/// The public road ends here, on the axis of the port.
pub const ROAD_END: f64 = -150.0;
/// The road is straight over this distance before the yard.
const LANDING: f64 = 30.0;
/// It gets level over this distance. The rounding of its heights reaches some
/// way into it, so the last stretch really is.
pub const LEVEL_STRETCH: f64 = 50.0;

/// Left, right, back and front, in the frame of the port.
pub type Area = [f64; 4];
const APRON: Area = [-52.0, 28.0, ROAD_END, 0.0];
/// Part of the yard with solid ground under it. Further out the model has a
/// quay wall down to [`WALL_FOOT`].
const FILLED: Area = [-52.0, 28.0, ROAD_END, -57.0];
const BASIN: Area = [-45.0, 45.0, 0.0, 200.0];
/// Nothing may stand here: the movable bridge with some room around it.
const LINK_SPAN: Area = [-6.0, 6.0, 0.0, 18.0];

/// Ground below the yard, out of sight. The road's own ground is higher.
const GROUND: f64 = LEVEL - 0.32;
const SEABED: f64 = -7.6;
const WALL_FOOT: f64 = -8.0;
/// Every corner of a triangle that touches an area lies this near to it: on
/// the fine grid and on the coarse one.
const FINE_REACH: f64 = 2.95;
const COARSE_REACH: f64 = 11.5;
const FILL_SLOPE: f64 = 0.55;
const CUT_SLOPE: f64 = 0.45;
/// Slopes get steeper with distance, so earthworks end within the reach.
const SLOPE_GROWTH: f64 = 0.012;
/// The slope of the dredged basin.
const BASIN_SLOPE: f64 = 0.4;
/// A road may end this far from where it should; it is moved the rest.
const MAX_ROAD_GAP: f64 = 4.0;
/// Cosine of the largest angle between the last stretch of road and the port.
const MIN_ALIGNMENT: f64 = 0.985;

/// Buildings on the free part of the yard: position and front in the frame.
const PLACED: [(ObjectKind, [f64; 2], [f64; 2]); 9] = [
    // Turned towards Mecca, whatever is written here.
    (ObjectKind::PrayerRoom, [-41.0, -43.5], [1.0, 0.0]),
    (ObjectKind::Restroom, [-45.2, -29.0], [1.0, 0.0]),
    (ObjectKind::Warung, [-46.0, -15.0], [0.0, -1.0]),
    (ObjectKind::Warung, [-40.0, -15.0], [0.0, -1.0]),
    (ObjectKind::Warung, [-34.0, -15.0], [0.0, -1.0]),
    (ObjectKind::Kiosk, [-28.8, -15.0], [0.0, -1.0]),
    (ObjectKind::Bench, [-27.5, -46.0], [1.0, 0.0]),
    (ObjectKind::Bench, [-27.5, -36.0], [1.0, 0.0]),
    (ObjectKind::Bench, [-27.5, -26.0], [1.0, 0.0]),
];

/// Distance outside an area, or how deep inside it as a negative number.
pub fn signed_distance(p: DVec2, [left, right, back, front]: Area) -> f64 {
    let out = DVec2::new((left - p.x).max(p.x - right), (back - p.y).max(p.y - front));
    out.max(DVec2::ZERO).length() + out.max_element().min(0.0)
}

pub struct Harbour {
    pub port: Port,
    origin: DVec2,
    forward: DVec2,
    right: DVec2,
}

impl Harbour {
    fn new(source: &PortSource, projection: &Mercator) -> Self {
        let origin = projection.forward(source.at);
        let turn = source.heading_deg.to_radians();
        let forward = DVec2::new(libm::sin(turn), libm::cos(turn));
        Self {
            port: Port {
                name: source.name.clone(),
                east: origin.x,
                north: origin.y,
                heading_deg: source.heading_deg,
                to: source.to.clone(),
                to_port: source.to_port,
                channel: source
                    .channel
                    .iter()
                    .map(|&p| projection.forward(p).into())
                    .collect(),
            },
            origin,
            forward,
            right: DVec2::new(forward.y, -forward.x),
        }
    }

    /// Point `r` metres right of the axis and `f` metres out to sea.
    pub fn point(&self, r: f64, f: f64) -> DVec2 {
        self.origin + self.right * r + self.forward * f
    }

    /// Where the map shows the port.
    pub fn middle(&self) -> DVec2 {
        self.point((APRON[0] + APRON[1]) / 2.0, ROAD_END / 2.0)
    }

    /// `r` and `f` of a point.
    fn local(&self, p: DVec2) -> DVec2 {
        let d = p - self.origin;
        DVec2::new(d.dot(self.right), d.dot(self.forward))
    }

    /// Kind, position and front of everything that stands on the yard.
    pub fn placed(&self) -> impl Iterator<Item = (ObjectKind, DVec2, DVec2)> + '_ {
        PLACED.iter().map(|&(kind, [r, f], front)| {
            let front = self.right * front[0] + self.forward * front[1];
            (kind, self.point(r, f), front)
        })
    }
}

/// The ground around one yard at one place.
pub struct Earthwork {
    /// Smaller decides later; 0 on the yard.
    pub rank: f64,
    pub low: f64,
    pub high: f64,
}

/// One road end that has to meet a yard.
pub struct RoadEnd {
    pub chain: usize,
    /// 0 start, 1 end.
    pub end: usize,
}

#[derive(Default)]
pub struct Harbours {
    pub list: Vec<Harbour>,
}

impl Harbours {
    pub fn read(sources: &[PortSource], projection: &Mercator) -> Self {
        Self {
            list: sources
                .iter()
                .map(|s| Harbour::new(s, projection))
                .collect(),
        }
    }

    /// Finds the road that ends at each yard and moves its end into place.
    pub fn connect(&self, net: &mut Network) -> Result<Vec<RoadEnd>> {
        let mut found = Vec::new();
        for harbour in &self.list {
            let wanted = harbour.point(0.0, ROAD_END);
            let name = &harbour.port.name;
            let gap = |&(c, end): &(usize, usize)| {
                let points = &net.chains[c].points;
                points[end * (points.len() - 1)].distance(wanted)
            };
            let ends = net.chains.iter().enumerate().flat_map(|(c, chain)| {
                (0..2)
                    .filter(|&e| chain.ends[e].is_none())
                    .map(move |e| (c, e))
            });
            let nearest = ends.min_by(|a, b| gap(a).total_cmp(&gap(b)));
            let Some((chain, end)) = nearest.filter(|e| gap(e) <= MAX_ROAD_GAP) else {
                let seen = nearest.map_or("no road has an open end".into(), |e| {
                    format!("the nearest open end of a road is {:.1} m away", gap(&e))
                });
                return Err(format!(
                    "port \"{name}\": no road ends at its yard, {:.0} m behind the quay at east \
                     {:.1}, north {:.1} ({seen})",
                    -ROAD_END, wanted.x, wanted.y
                ));
            };
            let points = &mut net.chains[chain].points;
            let last = points.len() - 1;
            points[end * last] = wanted;
            // As far back as the level stretch goes.
            let inward = |k: usize| if end == 0 { k } else { last - k };
            let mut k = 1;
            while k < last && points[inward(k)].distance(wanted) < LANDING {
                k += 1;
            }
            for k in 1..=k {
                let along = (wanted - points[inward(k)]).normalize_or_zero();
                if along.dot(harbour.forward) < MIN_ALIGNMENT {
                    return Err(format!(
                        "port \"{name}\": the last {LANDING:.0} m of its road must be straight and \
                         point along heading {:.1}",
                        harbour.port.heading_deg
                    ));
                }
            }
            found.push(RoadEnd { chain, end });
        }
        Ok(found)
    }

    /// Limits for the ground from every yard within `reach`.
    pub fn earthworks(&self, p: DVec2, reach: f64) -> impl Iterator<Item = Earthwork> + '_ {
        self.list.iter().filter_map(move |h| {
            let p = h.local(p);
            let yard = signed_distance(p, APRON);
            if yard > reach + FINE_REACH {
                return None;
            }
            let out = |area: Area, reach: f64| (signed_distance(p, area) - reach).max(0.0);
            let slope = |x: f64, start: f64| x * (start + SLOPE_GROWTH * x);
            // Behind the quay wall the ground may lie anywhere above its foot.
            let foot = SEABED - slope(out(APRON, COARSE_REACH), FILL_SLOPE);
            let low = GROUND - slope(out(FILLED, FINE_REACH), FILL_SLOPE);
            Some(Earthwork {
                rank: if yard > FINE_REACH { yard + 7.5 } else { 0.0 },
                low: low.max(foot),
                high: GROUND + slope(out(APRON, FINE_REACH), CUT_SLOPE),
            })
        })
    }

    /// Ground is dug down to this for ships.
    pub fn basin(&self, p: DVec2) -> f64 {
        self.list
            .iter()
            .map(|h| {
                let x = (signed_distance(h.local(p), BASIN) - COARSE_REACH).max(0.0);
                SEABED + BASIN_SLOPE * x
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// Distance from the nearest yard, 0 on it.
    pub fn distance(&self, p: DVec2) -> f64 {
        self.nearest(p, |p| {
            let link = signed_distance(p, LINK_SPAN);
            signed_distance(p, APRON).min(link).max(0.0)
        })
    }

    /// Distance from the rim of the nearest yard, where the ground is seen
    /// next to the model.
    pub fn rim_distance(&self, p: DVec2) -> f64 {
        self.nearest(p, |p| signed_distance(p, APRON).abs())
    }

    fn nearest(&self, p: DVec2, distance: impl Fn(DVec2) -> f64) -> f64 {
        self.list
            .iter()
            .map(|h| distance(h.local(p)))
            .fold(f64::INFINITY, f64::min)
    }
}

const _: () = assert!(SEABED > WALL_FOOT && SEABED < -7.0);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Overrides, RoadDefaults};
    use crate::network::{Selection, build_network};
    use crate::osm::{OsmData, Way};
    use geo::{Island, LatLon};

    /// A port heading east and a road along its axis that stops `gap` metres
    /// before the yard and arrives at an angle.
    fn connect(gap: f64, sideways: f64) -> Result<Vec<RoadEnd>> {
        let projection = Island::Java.projection();
        let port = PortSource {
            name: "Uji".into(),
            at: LatLon::new(-7.3, 110.0),
            heading_deg: 90.0,
            to: "b".into(),
            to_port: 0,
            channel: Vec::new(),
        };
        let mut osm = OsmData::default();
        for (id, x, y) in [
            (1, -400.0, 0.0),
            (2, -200.0, sideways),
            (3, ROAD_END - gap, 0.0),
        ] {
            osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
        }
        osm.ways.push(Way {
            id: 1,
            nodes: vec![1, 2, 3],
            tags: [("highway".into(), "primary".into())].into(),
        });
        let defaults = RoadDefaults::load(None).unwrap();
        let mut net = build_network(
            &osm,
            &projection,
            &defaults,
            &Overrides::default(),
            &Selection::default(),
        )
        .unwrap();
        let ends = Harbours::read(&[port], &projection).connect(&mut net)?;
        let end = net.chains[0].points[2];
        assert!(end.distance(DVec2::new(ROAD_END, 0.0)) < 1e-6);
        Ok(ends)
    }

    #[test]
    fn a_road_is_led_to_the_yard_or_missed_loudly() {
        let ends = connect(1.5, 0.0).unwrap();
        assert_eq!((ends[0].chain, ends[0].end), (0, 1));
        let error = connect(20.0, 0.0).err().unwrap();
        assert!(
            error.contains("Uji") && error.contains("20.0 m away"),
            "{error}"
        );
        let error = connect(0.0, 30.0).err().unwrap();
        assert!(error.contains("straight"), "{error}");
    }

    #[test]
    fn distances_to_an_area_have_a_sign() {
        let area = [-2.0, 2.0, 0.0, 10.0];
        for (p, expected) in [
            ((0.0, 5.0), -2.0),
            ((5.0, 5.0), 3.0),
            ((0.0, 9.5), -0.5),
            ((5.0, 14.0), 5.0),
        ] {
            assert_eq!(signed_distance(p.into(), area), expected);
        }
    }
}
