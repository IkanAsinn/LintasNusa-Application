//! Places to stop at: filling stations with their forecourt, prayer rooms and
//! toilets, from mapped points of interest.

use crate::network::Network;
use crate::osm::OsmData;
use crate::place::Extents;
use crate::road::{Road, RoadStation};
use geo::{LatLon, Mercator};
use glam::DVec2;
use map_format::*;
use std::collections::BTreeMap;

/// A station is drawn at the road it belongs to, if one is this near.
const MAX_ROAD_DISTANCE: f64 = 80.0;
/// Forecourt along the road and away from it.
const HALF_WIDTH: f64 = 24.0;
const DEPTH: f64 = 34.0;
const COLUMN_SPACING: f64 = 2.0;
/// Distance from the road over which its slope turns into the level forecourt.
const RAMP: f64 = 9.0;
const ROWS: [f64; 12] = [
    -0.3, 0.0, 1.0, 2.0, 3.5, 5.0, 6.5, 8.0, 9.0, 16.0, 25.0, DEPTH,
];
const SKIRT: f64 = 0.7;
const INDEX_CELL: f64 = 64.0;

/// The Kaaba, which prayer rooms face.
const KAABA: LatLon = LatLon::new(21.4225, 39.8262);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoiKind {
    Fuel,
    PrayerRoom,
    Toilet,
}

#[derive(Clone, Copy, Debug)]
pub struct Poi {
    pub kind: PoiKind,
    pub at: DVec2,
}

/// Points and closed outlines with a known tag, in order of their ids.
pub fn read_pois(osm: &OsmData, projection: &Mercator) -> Vec<Poi> {
    let kind = |tags: &crate::osm::Tags| {
        let tag = |k: &str| tags.get(k).map(String::as_str);
        Some(match (tag("amenity")?, tag("religion")) {
            ("fuel", _) => PoiKind::Fuel,
            ("place_of_worship", Some("muslim")) => PoiKind::PrayerRoom,
            ("toilets", _) => PoiKind::Toilet,
            _ => return None,
        })
    };
    let points = osm.node_tags.iter().filter_map(|(id, tags)| {
        let at = projection.forward(*osm.nodes.get(id)?);
        Some(Poi {
            kind: kind(tags)?,
            at,
        })
    });
    let outlines = osm.ways.iter().filter_map(|way| {
        let kind = kind(&way.tags)?;
        let corners: Vec<DVec2> = way.nodes[1.min(way.nodes.len())..]
            .iter()
            .filter_map(|id| osm.nodes.get(id))
            .map(|&p| projection.forward(p))
            .collect();
        let count = corners.len() as f64;
        (count > 2.0).then(|| Poi {
            kind,
            at: corners.iter().sum::<DVec2>() / count,
        })
    });
    points.chain(outlines).collect()
}

/// Direction to Mecca along the shortest path over the globe.
pub fn qibla(from: LatLon) -> DVec2 {
    let (lat, to) = (from.lat.to_radians(), KAABA.lat.to_radians());
    let turn = (KAABA.lon - from.lon).to_radians();
    let east = libm::sin(turn);
    let north = libm::cos(lat) * libm::tan(to) - libm::sin(lat) * libm::cos(turn);
    DVec2::new(east, north).normalize()
}

struct Column {
    /// Along the forecourt and away from it, where the pavement of the road ends.
    u: f64,
    v: f64,
    up: f64,
}

/// Level concrete beside the road, joined to it without a step.
pub struct Forecourt {
    pub road: usize,
    /// On the edge of the pavement, in the middle of the forecourt.
    base: DVec2,
    along: DVec2,
    pub away: DVec2,
    pub level: f64,
    columns: Vec<Column>,
}

impl Forecourt {
    fn new(road_index: usize, road: &Road, n: &crate::road::Nearest) -> Self {
        let middle = road.at(n.interval, n.t);
        let side = if n.lateral < 0.0 { -1.0 } else { 1.0 };
        let edge = |along: f64| {
            let (i, t) = road.locate(along);
            let s = road.at(i, t);
            let slope = if side < 0.0 {
                s.left_slope
            } else {
                s.right_slope
            };
            (
                s.offset(side * s.half_width),
                s.up + slope * s.half_width - 0.012,
            )
        };
        let base = edge(middle.along).0;
        let away = middle.right * side;
        let along = middle.forward();
        let count = (2.0 * HALF_WIDTH / COLUMN_SPACING) as i32;
        let columns: Vec<Column> = (0..=count)
            .map(|k| {
                let (p, up) = edge(middle.along + f64::from(k) * COLUMN_SPACING - HALF_WIDTH);
                let d = p - base;
                Column {
                    u: d.dot(along),
                    v: d.dot(away),
                    up,
                }
            })
            .collect();
        let level = columns.iter().map(|c| c.up).sum::<f64>() / columns.len() as f64 + 0.05;
        Self {
            road: road_index,
            base,
            along,
            away,
            level,
            columns,
        }
    }

    /// Does another road lead over, under or through it?
    fn is_crossed(&self, roads: &[Road]) -> bool {
        const CLEAR: f64 = 1.0;
        // Its own road counts too where it comes back in a hairpin.
        let own = &roads[self.road];
        let here = own.nearest_in(0..own.stations.len() - 1, self.base);
        let middle = own.at(here.interval, here.t).along;
        let beside = |r: usize, s: &RoadStation| {
            r == self.road && (s.along - middle).abs() < HALF_WIDTH + 10.0
        };
        let crossing = |s: &RoadStation| {
            let d = s.pos - self.base;
            let beside = d.dot(self.along).abs() - HALF_WIDTH;
            let v = d.dot(self.away);
            v > 0.0 && beside.max(v - DEPTH) < s.half_width + CLEAR
        };
        roads.iter().enumerate().any(|(r, road)| {
            let near = |s: &&RoadStation| s.pos.distance(self.base) < 100.0 && !beside(r, s);
            road.stations.iter().filter(near).any(crossing)
        })
    }

    /// Point `u` metres along the road and `v` metres away from its edge.
    pub fn point(&self, u: f64, v: f64) -> DVec2 {
        self.base + self.along * u + self.away * v
    }

    /// Edge of the road at `u`: how far away and how high.
    fn edge(&self, u: f64) -> (f64, f64) {
        let i = self
            .columns
            .partition_point(|c| c.u <= u)
            .clamp(1, self.columns.len() - 1);
        let (a, b) = (&self.columns[i - 1], &self.columns[i]);
        let t = ((u - a.u) / (b.u - a.u)).clamp(0.0, 1.0);
        (a.v + (b.v - a.v) * t, a.up + (b.up - a.up) * t)
    }

    /// Height of the concrete at the nearest point of the forecourt, and the
    /// distance to it.
    pub fn nearest(&self, p: DVec2) -> (f64, f64) {
        let d = p - self.base;
        let (first, last) = (self.columns[0].u, self.columns[self.columns.len() - 1].u);
        let u = d.dot(self.along).clamp(first, last);
        let (edge, up) = self.edge(u);
        let v = d.dot(self.away).clamp(edge, DEPTH.max(edge));
        let height = up + (self.level - up) * smooth((v - edge) / RAMP);
        (height, self.point(u, v).distance(p))
    }

    /// The lowest concrete within `reach` of a place, nothing if there is none.
    /// The ramp from the road is steep and bent.
    pub fn lowest(&self, p: DVec2, reach: f64) -> Option<f64> {
        let (here, distance) = self.nearest(p);
        let further = self.nearest(p + self.away * reach).0;
        (distance < reach).then_some(here.min(further))
    }

    /// The concrete as a patch of pavement.
    pub fn patch(&self, id: geo::ChunkId) -> JunctionPatch {
        let mut points: Vec<(DVec2, f64, PatchPart)> = Vec::new();
        let mut indices: Vec<u16> = Vec::new();
        let rows = ROWS.len();
        let column = |c: &Column| -> Vec<(DVec2, f64)> {
            ROWS.iter()
                .map(|&r| {
                    let v = if r <= RAMP {
                        c.v + r
                    } else {
                        // The back is straight even where the road is not.
                        c.v + RAMP + (DEPTH - c.v - RAMP) * (r - RAMP) / (DEPTH - RAMP)
                    };
                    let up = c.up + (self.level - c.up) * smooth(r / RAMP);
                    (self.point(c.u, v), up)
                })
                .collect()
        };
        let grid: Vec<Vec<(DVec2, f64)>> = self.columns.iter().map(column).collect();
        // Counterclockwise from above, on either side of the road.
        let flip = self.along.perp_dot(self.away) < 0.0;
        let mut quad = |a: usize, b: usize, c: usize, d: usize| {
            let [a, b, c, d] = [a, b, c, d].map(|i| i as u16);
            if flip {
                indices.extend([a, c, b, a, d, c]);
            } else {
                indices.extend([a, b, c, a, c, d]);
            }
        };
        for line in &grid {
            points.extend(line.iter().map(|&(p, up)| (p, up, PatchPart::Pavement)));
        }
        for c in 0..grid.len() - 1 {
            for r in 0..rows - 1 {
                let a = c * rows + r;
                quad(a, a + rows, a + rows + 1, a + 1);
            }
        }
        // Skirts at both ends and at the back.
        let last = grid.len() - 1;
        let left: Vec<_> = grid[0].iter().rev().copied().collect();
        let back: Vec<_> = grid.iter().map(|line| line[rows - 1]).rev().collect();
        for rim in [left, grid[last].clone(), back] {
            let start = points.len();
            for (p, up) in &rim {
                points.push((*p, *up, PatchPart::Skirt));
                points.push((*p, *up - SKIRT, PatchPart::Skirt));
            }
            for i in 0..rim.len() - 1 {
                let a = start + 2 * i;
                quad(a, a + 1, a + 3, a + 2);
            }
        }
        JunctionPatch {
            road: self.road as u32,
            surface: RoadSurface::Concrete,
            vertices: points
                .into_iter()
                .map(|(p, up, part)| {
                    let world = geo::WorldPos::new(p.x, p.y, up);
                    (QPoint::from_world(world, id.origin()), part)
                })
                .collect(),
            indices,
        }
    }

    pub fn center(&self) -> DVec2 {
        self.point(0.0, DEPTH / 2.0)
    }
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// All forecourts, found quickly by place.
#[derive(Default)]
pub struct Forecourts {
    pub list: Vec<Forecourt>,
    index: BTreeMap<(i32, i32), Vec<usize>>,
}

impl Forecourts {
    /// One per filling station that stands at a level enough road.
    pub fn plan(pois: &[Poi], net: &Network, roads: &[Road], reach: f64) -> Self {
        let mut out = Self::default();
        let extents = Extents::new(roads);
        for poi in pois.iter().filter(|p| p.kind == PoiKind::Fuel) {
            let Some((r, n)) = extents.nearest(roads, poi.at, MAX_ROAD_DISTANCE) else {
                continue;
            };
            let road = &roads[r];
            let along = road.at(n.interval, n.t).along;
            // The whole front needs plain road: no end, bridge or junction.
            let (low, high) = (along - HALF_WIDTH - 6.0, along + HALF_WIDTH + 6.0);
            if low < 0.0 || high > road.length() {
                continue;
            }
            let (first, last) = (road.locate(low).0, road.locate(high).0);
            let plain = (first..=last).all(|i| {
                let a = road.attrs(i, &net.attrs);
                let in_mouth = road.in_junction(i);
                road.is_drawn(i) && !a.bridge && !a.tunnel && !in_mouth
            });
            let rise = (road.stations[last].up - road.stations[first].up).abs();
            if !plain || rise > 2.4 {
                continue;
            }
            let court = Forecourt::new(r, road, &n);
            if court.is_crossed(roads) {
                continue;
            }
            if out
                .list
                .iter()
                .any(|c| c.center().distance(court.center()) < 80.0)
            {
                continue;
            }
            let around = DVec2::splat(HALF_WIDTH.hypot(DEPTH / 2.0) + reach + 4.0);
            let low = ((court.center() - around) / INDEX_CELL).floor();
            let high = ((court.center() + around) / INDEX_CELL).floor();
            for y in low.y as i32..=high.y as i32 {
                for x in low.x as i32..=high.x as i32 {
                    out.index.entry((x, y)).or_default().push(out.list.len());
                }
            }
            out.list.push(court);
        }
        out
    }

    pub fn near(&self, p: DVec2) -> impl Iterator<Item = &Forecourt> {
        let key = (p / INDEX_CELL).floor();
        self.index
            .get(&(key.x as i32, key.y as i32))
            .into_iter()
            .flatten()
            .map(|&i| &self.list[i])
    }

    pub fn distance(&self, p: DVec2) -> f64 {
        self.near(p)
            .map(|c| c.nearest(p).1)
            .fold(f64::INFINITY, f64::min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osm::Way;
    use geo::Island;

    #[test]
    fn no_forecourt_where_its_own_road_comes_back_behind_it() {
        let projection = Island::Java.projection();
        // A straight, and a hairpin that leads back `gap` metres beside it.
        let crossed = |gap: f64| {
            let mut osm = OsmData::default();
            let way = [
                (-150.0, 0.0),
                (60.0, 0.0),
                (80.0, gap / 2.0),
                (60.0, gap),
                (-150.0, gap),
            ];
            for (id, &(x, y)) in (1..).zip(&way) {
                osm.nodes.insert(id, projection.inverse(DVec2::new(x, y)));
            }
            osm.ways.push(Way {
                id: 1,
                nodes: vec![1, 2, 3, 4, 5],
                tags: [("highway".to_string(), "primary".to_string())].into(),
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
            let (roads, _) = crate::road::build_roads(&net, &field, &[]);
            let road = &roads[0];
            let at = road.nearest_in(0..road.stations.len() - 1, DVec2::new(-40.0, 8.0));
            assert!(at.distance > 5.0, "the station is beside the road");
            Forecourt::new(0, road, &at).is_crossed(&roads)
        };
        assert!(crossed(28.0));
        assert!(!crossed(70.0));
    }

    #[test]
    fn qibla_matches_published_directions() {
        // Published by Indonesian prayer schedules: Jakarta 295.1, Banda Aceh 292.1.
        for (lat, lon, expected) in [(-6.175, 106.827, 295.15), (5.553, 95.317, 292.1)] {
            let d = qibla(LatLon::new(lat, lon));
            let bearing = d.x.atan2(d.y).to_degrees().rem_euclid(360.0);
            assert!((bearing - expected).abs() < 0.3, "{bearing}");
        }
    }
}
