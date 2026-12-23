//! Places plants, houses, power poles and wires by land class and road.
//!
//! Everything here is a guess for looks, repeatable for a given seed. Mapped
//! buildings and trees will replace it where real data has them.

use crate::build::yaw_units;
use crate::network::Network;
use crate::road::Road;
use crate::site::{Forecourts, Poi, PoiKind, qibla};
use crate::terrain::{Ground, hash01, value_noise};
use geo::{CHUNK_SIZE, ChunkId, Island, Mercator, WorldPos};
use glam::DVec2;
use map_format::*;
use std::collections::BTreeMap;

const POLE_SPACING: f64 = 45.0;
/// Poles further apart than this get no wire.
const MAX_SPAN: f64 = 150.0;
const LOT_SPACING: f64 = 19.0;
/// Radius around a house without other houses, trees or poles.
const HOUSE_CLEARANCE: f64 = 8.5;

fn placement(
    kind: ObjectKind,
    p: DVec2,
    up: f64,
    yaw: u16,
    scale: f64,
    id: ChunkId,
) -> ObjectPlacement {
    ObjectPlacement {
        kind,
        position: QPoint::from_world(WorldPos::new(p.x, p.y, up), id.origin()),
        yaw,
        size_cm: [(scale * 100.0).round() as u16; 3],
    }
}

/// Where people live: 0 is wilderness, 1 the middle of a village.
fn settled(p: DVec2) -> f64 {
    ((value_noise(p / 620.0 + DVec2::splat(37.5)) - 0.46) / 0.22).clamp(0.0, 1.0)
}

struct House {
    kind: ObjectKind,
    at: DVec2,
    up: f64,
    yaw: u16,
}

/// Houses and power lines along the roads.
pub struct Village {
    island: Island,
    houses: BTreeMap<ChunkId, Vec<House>>,
    poles: Vec<(DVec2, f64, u16)>,
    /// Indices of neighbouring poles.
    links: Vec<(usize, usize)>,
    /// Filling stations, prayer rooms and toilets.
    pub stops: usize,
}

impl Village {
    #[allow(clippy::too_many_arguments)]
    pub fn plan(
        seed: u64,
        island: Island,
        projection: &Mercator,
        net: &Network,
        roads: &[Road],
        ground: &Ground,
        courts: &Forecourts,
        pois: &[Poi],
    ) -> Self {
        let mut village = Self {
            island,
            houses: BTreeMap::new(),
            poles: Vec::new(),
            links: Vec::new(),
            stops: 0,
        };
        village.place_stops(projection, roads, ground, courts, pois);
        for (r, road) in roads.iter().enumerate() {
            village.build_houses(seed, r, road, net, ground);
        }
        for road in roads {
            village.raise_poles(road, net, ground);
        }
        village
    }

    fn add(&mut self, kind: ObjectKind, at: DVec2, up: f64, front: DVec2) {
        self.houses
            .entry(ChunkId::containing(self.island, at))
            .or_default()
            .push(House {
                kind,
                at,
                up,
                yaw: yaw_units(front.normalize()),
            });
    }

    fn place_stops(
        &mut self,
        projection: &Mercator,
        roads: &[Road],
        ground: &Ground,
        courts: &Forecourts,
        pois: &[Poi],
    ) {
        // Prayer rooms have their back to Mecca's side: the niche is there.
        let front_of_prayer = |p: DVec2| -qibla(projection.inverse(p));
        for court in &courts.list {
            let front = -court.away;
            self.add(ObjectKind::FuelStation, court.center(), court.level, front);
            // Seen from the road, toilets are at the left end and prayer at the
            // right one, as long as none are mapped here.
            let left = court.away.perp();
            let has = |kind| {
                pois.iter()
                    .any(|p| p.kind == kind && p.at.distance(court.center()) < 60.0)
            };
            let base = court.point(0.0, 0.0);
            if !has(PoiKind::Toilet) {
                let p = base + left * 18.0 + court.away * 28.5;
                self.add(ObjectKind::Restroom, p, court.level, front);
            }
            if !has(PoiKind::PrayerRoom) {
                let p = base - left * 18.0 + court.away * 27.5;
                self.add(ObjectKind::PrayerRoom, p, court.level, front_of_prayer(p));
            }
        }
        for poi in pois {
            let kind = match poi.kind {
                PoiKind::Fuel => continue,
                PoiKind::PrayerRoom => ObjectKind::PrayerRoom,
                PoiKind::Toilet => ObjectKind::Restroom,
            };
            let Some(up) = self.building_ground(poi.at, ground) else {
                continue;
            };
            let to_road = || {
                let nearest = roads
                    .iter()
                    .map(|r| (r, r.nearest_in(r.drawn[0]..r.drawn[1], poi.at)))
                    .min_by(|a, b| a.1.distance.total_cmp(&b.1.distance));
                nearest.map_or(DVec2::Y, |(r, n)| r.at(n.interval, n.t).pos - poi.at)
            };
            let front = match kind {
                ObjectKind::PrayerRoom => front_of_prayer(poi.at),
                _ => to_road(),
            };
            self.add(kind, poi.at, up, front);
        }
        self.stops = self.houses.values().map(Vec::len).sum();
    }

    fn build_houses(&mut self, seed: u64, r: usize, road: &Road, net: &Network, ground: &Ground) {
        let mut next = LOT_SPACING;
        for i in road.drawn[0]..road.drawn[1] {
            let s = &road.stations[i];
            if s.along < next {
                continue;
            }
            next = s.along + LOT_SPACING;
            let attrs = road.attrs(i, &net.attrs);
            if attrs.bridge || attrs.tunnel || attrs.class == RoadClass::Motorway {
                continue;
            }
            for side in [-1.0, 1.0] {
                let key = (i as i64 * 2 + i64::from(side > 0.0), r as i64);
                let random = |salt: u64| hash01(key.0, key.1, seed.wrapping_mul(131) + salt);
                if random(1) > settled(s.pos) * 0.85 {
                    continue;
                }
                let kind = match random(2) {
                    v if v < 0.20 => ObjectKind::Warung,
                    v if v < 0.62 => ObjectKind::HouseGable,
                    _ => ObjectKind::HouseHip,
                };
                let setback = match kind {
                    ObjectKind::Warung => 5.5 + 1.5 * random(3),
                    _ => 9.5 + 5.0 * random(3),
                };
                let at = s.offset(side * (s.half_width + s.shoulder + setback));
                let Some(up) = self.building_ground(at, ground) else {
                    continue;
                };
                // The front looks at the road, never quite in line.
                let front = -s.right * side + s.forward() * (random(4) - 0.5) * 0.10;
                self.add(kind, at, up, front);
            }
        }
    }

    /// Floor height, if the ground is dry, even and free enough for a house.
    fn building_ground(&self, at: DVec2, ground: &Ground) -> Option<f64> {
        let class = ground.land_class(at, [0, 0]);
        if class == land::SAND || class == land::SEA_FLOOR || ground.road_distance(at) < 5.0 {
            return None;
        }
        if self.near_house(at, 2.0 * HOUSE_CLEARANCE) {
            return None;
        }
        let corners = [
            (-5.0, -5.0),
            (5.0, -5.0),
            (5.0, 5.0),
            (-5.0, 5.0),
            (0.0, 0.0),
        ];
        let heights = corners.map(|(x, y)| ground.height(at + DVec2::new(x, y)));
        let low = heights.into_iter().fold(f64::INFINITY, f64::min);
        let high = heights.into_iter().fold(f64::NEG_INFINITY, f64::max);
        (low > 2.5 && high - low < 1.3).then_some(high)
    }

    fn near_house(&self, p: DVec2, distance: f64) -> bool {
        let id = ChunkId::containing(self.island, p);
        (-1..=1).any(|dx| {
            (-1..=1).any(|dy| {
                self.houses
                    .get(&id.offset(dx, dy))
                    .is_some_and(|list| list.iter().any(|h| h.at.distance(p) < distance))
            })
        })
    }

    fn raise_poles(&mut self, road: &Road, net: &Network, ground: &Ground) {
        let mut next = POLE_SPACING / 2.0;
        let mut last: Option<usize> = None;
        for i in road.drawn[0]..road.drawn[1] {
            let s = &road.stations[i];
            let attrs = road.attrs(i, &net.attrs);
            if attrs.tunnel || attrs.class == RoadClass::Motorway {
                last = None;
                continue;
            }
            let in_mouth = road.mouths.iter().any(|m| (m[0]..=m[1]).contains(&i));
            if s.along < next || attrs.bridge || in_mouth {
                continue;
            }
            let p = s.offset(-(s.half_width + s.shoulder + 1.4));
            let up = ground.height(p);
            if up < 0.8 || ground.road_distance(p) < 1.0 || self.near_house(p, 5.5) {
                continue;
            }
            next = s.along + POLE_SPACING;
            let index = self.poles.len();
            self.poles.push((p, up - 0.1, yaw_units(s.forward())));
            if let Some(before) = last
                && self.poles[before].0.distance(p) < MAX_SPAN
            {
                self.links.push((before, index));
            }
            last = Some(index);
        }
    }

    /// Houses and poles in one chunk.
    pub fn objects_in(&self, id: ChunkId) -> Vec<ObjectPlacement> {
        let houses = self.houses.get(&id).into_iter().flatten();
        let mut out: Vec<_> = houses
            .map(|h| placement(h.kind, h.at, h.up, h.yaw, 1.0, id))
            .collect();
        for &(p, up, yaw) in &self.poles {
            if ChunkId::containing(self.island, p) == id {
                out.push(placement(ObjectKind::PowerPole, p, up, yaw, 1.0, id));
            }
        }
        out
    }

    pub fn spans(&self) -> BTreeMap<ChunkId, Vec<PowerSpan>> {
        let mut out: BTreeMap<ChunkId, Vec<PowerSpan>> = BTreeMap::new();
        for &(a, b) in &self.links {
            let id = ChunkId::containing(self.island, self.poles[a].0);
            let foot = |i: usize| {
                let (p, up, _) = self.poles[i];
                QPoint::from_world(WorldPos::new(p.x, p.y, up), id.origin())
            };
            out.entry(id).or_default().push(PowerSpan {
                from: foot(a),
                to: foot(b),
                yaw: [a, b].map(|i| self.poles[i].2),
            });
        }
        out
    }
}

pub fn scatter_plants(
    id: ChunkId,
    seed: u64,
    ground: &Ground,
    tile: &TerrainTile,
    village: &Village,
) -> Vec<ObjectPlacement> {
    use ObjectKind::*;
    const GRID: i64 = 64;
    let step = CHUNK_SIZE / GRID as f64;
    let mut out = Vec::new();
    for y in 0..GRID {
        for x in 0..GRID {
            let key = (i64::from(id.x) * GRID + x, i64::from(id.y) * GRID + y);
            let random = |salt: u64| hash01(key.0, key.1, seed.wrapping_mul(97) + salt);
            let local = DVec2::new(x as f64 + random(1), y as f64 + random(2)) * step;
            let vertex = (local / BASE_SPACING).round();
            let class = tile.classes[vertex.y as usize * BASE_VERTS + vertex.x as usize];
            let p = id.origin() + local;
            let up = tile.height_at(local.x, local.y);
            let from_road = ground.road_distance(p);
            // Shares of cells with a tree and with a bush, then the mix of trees:
            // coconut, young coconut, banana, round, wide, tall.
            let beach = up < 7.0;
            let (mut trees, mut bushes, mix) = match class {
                land::FOREST => (0.52, 0.34, [0.02, 0.01, 0.05, 0.38, 0.17, 0.37]),
                land::GRASS if beach => (0.10, 0.05, [0.62, 0.22, 0.04, 0.08, 0.04, 0.0]),
                land::GRASS => (0.05, 0.06, [0.20, 0.08, 0.17, 0.30, 0.17, 0.08]),
                land::SAND if up > 1.6 => (0.05, 0.02, [0.70, 0.30, 0.0, 0.0, 0.0, 0.0]),
                land::FARMLAND => (0.007, 0.004, [0.42, 0.16, 0.30, 0.08, 0.04, 0.0]),
                _ => (0.0, 0.0, [0.0; 6]),
            };
            // People plant along roads and around their homes.
            let home = settled(p);
            if trees > 0.0 && class != land::FOREST && from_road < 32.0 {
                trees += 0.07 + 0.16 * home;
                bushes += 0.10;
            }
            let pick = random(3);
            let (kind, clearance) = if pick < trees {
                let mut left = random(4) * mix.iter().sum::<f64>();
                let kinds = [
                    (Coconut, 3.6),
                    (CoconutYoung, 4.4),
                    (Banana, 3.6),
                    (TreeRound, 4.8),
                    (TreeWide, 5.6),
                    (TreeTall, 5.0),
                ];
                let index = mix.iter().position(|share| {
                    left -= share;
                    left < 0.0
                });
                kinds[index.unwrap_or(0)]
            } else if pick < trees + bushes {
                (Bush, 2.8)
            } else {
                continue;
            };
            if from_road < clearance || village.near_house(p, HOUSE_CLEARANCE) {
                continue;
            }
            let scale = match kind {
                Bush => 0.6 + 0.8 * random(5),
                Banana => 0.8 + 0.4 * random(5),
                _ => 0.72 + 0.52 * random(5),
            };
            let yaw = (random(6) * 65535.0) as u16;
            out.push(placement(kind, p, up, yaw, scale, id));
        }
    }
    out
}
