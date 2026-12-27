//! Places plants, houses, power poles and wires by land class and road.
//!
//! Everything here is a guess for looks, repeatable for a given seed. Mapped
//! buildings and trees will replace it where real data has them.

use crate::Result;
use crate::build::yaw_units;
use crate::config::Buildings;
use crate::in_parallel_near;
use crate::lamps::{CITY, Lamps, has_lamps, has_power_line};
use crate::landmark;
use crate::mapped::{Footprint, Mapped};
use crate::network::Network;
use crate::place::Extents;
use crate::port::{self, Harbours};
use crate::road::Road;
use crate::site::{Forecourts, Poi, PoiKind, qibla};
use crate::street;
use crate::terrain::{Ground, hash01};
use crate::towers::Towers;
use geo::{CHUNK_SIZE, ChunkId, Island, Mercator, WorldPos};
use glam::DVec2;
use map_format::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const POLE_SPACING: f64 = 45.0;
/// Poles further apart than this get no wire.
const MAX_SPAN: f64 = 150.0;
const LOT_SPACING: f64 = 16.5;
/// Radius around a house without other houses, trees or poles.
const HOUSE_CLEARANCE: f64 = 8.0;
/// The middle of a house stays this far from the yard of a port.
const PORT_CLEARANCE: f64 = 16.0;
/// Fences stand this far behind the edge of the shoulder, past the poles.
const FENCE_LINE: f64 = 2.5;
/// Half the length of a fence model and where its gate is, right of the house.
const FENCE_HALF: f64 = 6.0;
const GATE_WALL: f64 = 2.9;
const GATE_WOOD: f64 = 1.9;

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

struct House {
    kind: ObjectKind,
    at: DVec2,
    up: f64,
    yaw: u16,
    /// Scale of the model, in percent.
    size: [u16; 3],
    /// Radius that holds the walls.
    reach: f64,
}

/// How a building stands on its lot, in metres.
struct Lot {
    kind: ObjectKind,
    /// From the shoulder of the road to the middle, and how much that varies.
    setback: [f64; 2],
    /// From the middle to the front, with steps and goods.
    front: f64,
    /// Width of the pavement for customers, or 0 for a home.
    court: f64,
}

impl Lot {
    /// Does the building keep off every road, also the ones beside and behind?
    fn is_clear(&self, at: DVec2, front: DVec2, ground: &Ground) -> bool {
        use ObjectKind::*;
        let half = match self.kind {
            GuardPost => 1.2,
            Kiosk => 1.5,
            Warung => 2.5,
            Workshop => 3.8,
            _ => 5.1,
        };
        let right = DVec2::new(front.y, -front.x);
        [-half, 0.0, half].into_iter().all(|x| {
            let mut depth = [-5.2_f64.min(half + 0.8), 0.0, self.front].into_iter();
            depth.all(|y| ground.road_distance(at + right * x + front * y) > 0.4)
        })
    }
}

/// Is every point on the edge of a rectangle beside the roads? `x` and `y` are
/// half its sides.
fn off_the_road(at: DVec2, x: DVec2, y: DVec2, ground: &Ground) -> bool {
    let steps = (x.length().max(y.length()) / 1.5).ceil() as i32;
    (-steps..=steps).all(|i| {
        let t = f64::from(i) / f64::from(steps);
        let edge = [x + y * t, y * t - x, y + x * t, x * t - y];
        edge.iter()
            .all(|&p| ground.road_distance(at + p) > BESIDE_THE_ROAD)
    })
}

/// What stands on a lot; more business in the middle of a village.
fn choose_lot(pick: f64, home: f64) -> Lot {
    use ObjectKind::*;
    let lots = [
        (0.11, Warung, [5.5, 1.5], 2.5, 5.0),
        (0.08, Kiosk, [5.6, 0.8], 2.4, 3.4),
        (0.07, Workshop, [5.4, 1.0], 3.6, 7.4),
        (0.03, GuardPost, [4.4, 0.8], 1.3, 0.0),
        (0.16 * home, Shophouse, [6.8, 0.8], 4.7, 9.3),
        (0.20, HouseGable, [9.5, 4.5], 4.9, 0.0),
        (0.15, HouseHip, [9.5, 4.5], 4.7, 0.0),
        (0.15, HouseModern, [10.6, 2.5], 6.6, 0.0),
        (0.09, HouseStilts, [9.5, 4.5], 5.4, 0.0),
    ];
    let mut left = pick * lots.iter().map(|l| l.0).sum::<f64>();
    let lot = lots.iter().find(|l| {
        left -= l.0;
        left < 0.0
    });
    let &(_, kind, setback, front, court) = lot.unwrap_or(&lots[0]);
    Lot {
        kind,
        setback,
        front,
        court,
    }
}

/// A model that can stand in for a mapped building.
#[derive(Clone, Copy)]
struct Shape {
    /// What the data of a region call it.
    name: &'static str,
    kind: ObjectKind,
    share: f64,
    /// Half its width, then how far it reaches back and forward, in metres.
    half: f64,
    back: f64,
    front: f64,
    /// Where goods are sold, it stands beside a road.
    shop: bool,
    /// South-west and north-east corner of where it is at home, if not everywhere.
    home: Option<[DVec2; 2]>,
}

impl Shape {
    /// Typical of one region only. These stand alone and keep their looks.
    fn is_regional(&self) -> bool {
        use ObjectKind::*;
        matches!(self.kind, HouseLampung | HouseSunda | HouseMinang)
    }
}

/// Shares hold everywhere, unless the data of a region say otherwise.
const SHAPES: [Shape; 13] = {
    use ObjectKind::*;
    const fn shape(name: &'static str, kind: ObjectKind, share: f64, size: [f64; 3]) -> Shape {
        let [half, back, front] = size;
        Shape {
            name,
            kind,
            share,
            half,
            back,
            front,
            shop: false,
            home: None,
        }
    }
    const fn shop(shape: Shape) -> Shape {
        Shape {
            shop: true,
            ..shape
        }
    }
    [
        shape("house_gable", HouseGable, 0.34, [4.7, 4.3, 4.9]),
        shape("house_hip", HouseHip, 0.30, [5.1, 4.5, 4.7]),
        // With its carport.
        shape("house_modern", HouseModern, 0.16, [5.1, 4.6, 6.6]),
        shape("house_stilts", HouseStilts, 0.06, [4.2, 3.8, 5.4]),
        shape("house_lampung", HouseLampung, 0.0, [4.9, 4.4, 5.1]),
        shape("house_sunda", HouseSunda, 0.0, [4.3, 3.8, 3.9]),
        shape("house_minang", HouseMinang, 0.0, [6.8, 3.6, 5.9]),
        shop(shape("shophouse", Shophouse, 0.22, [4.8, 5.2, 4.8])),
        shop(shape("workshop", Workshop, 0.12, [3.8, 3.0, 3.9])),
        shop(shape("warung", Warung, 0.20, [2.5, 1.8, 2.7])),
        shop(shape("kiosk", Kiosk, 0.12, [1.5, 0.9, 2.4])),
        shop(shape("guard_post", GuardPost, 0.02, [1.4, 1.2, 1.2])),
        shape("hall", Hall, 0.30, [8.1, 6.1, 6.9]),
    ]
};

/// How many times more often a model stands downtown than in a village: flat
/// roofs and shops there, tiled roofs here. `city` is from 0 to 1.
fn in_city(kind: ObjectKind, city: f64) -> f64 {
    use ObjectKind::*;
    let downtown = match kind {
        Shophouse => 6.0,
        HouseModern => 4.0,
        HouseGable | HouseHip | Warung | GuardPost => 0.25,
        HouseStilts | HouseLampung | HouseSunda | HouseMinang => 0.0,
        Kiosk => 0.5,
        _ => 1.0,
    };
    1.0 + (downtown - 1.0) * city
}

/// The models of a region with their shares.
fn shapes_of(buildings: &Buildings, projection: &Mercator) -> Result<Vec<Shape>> {
    let known = |name: &String| SHAPES.iter().any(|s| s.name == name) || name == HORNED;
    if let Some(name) = buildings.only_in.keys().find(|name| !known(name)) {
        return Err(format!("buildings: {name} is no known model"));
    }
    if let Some((name, share)) = buildings.share.iter().find(|(name, share)| {
        !SHAPES.iter().any(|s| s.name == name.as_str()) || !(0.0..=1.0).contains(*share)
    }) {
        return Err(format!(
            "buildings: {name} = {share} is no known model with a share from 0 to 1"
        ));
    }
    let own = |s: &Shape| *buildings.share.get(s.name).unwrap_or(&s.share);
    let shapes = SHAPES.iter().map(|s| Shape {
        share: own(s),
        home: home_of(buildings, s.name, projection),
        ..*s
    });
    Ok(shapes.filter(|s| s.share > 0.0).collect())
}

const HORNED: &str = "horned_prayer_rooms";

fn home_of(buildings: &Buildings, name: &str, projection: &Mercator) -> Option<[DVec2; 2]> {
    let bounds = buildings.only_in.get(name)?;
    Some(bounds.corners(projection))
}

fn is_at_home(p: DVec2, home: Option<[DVec2; 2]>) -> bool {
    home.is_none_or(|[low, high]| p.clamp(low, high) == p)
}

/// Shops are at most this far behind the edge of a road.
const SHOP_DISTANCE: f64 = 16.0;
/// Room around the foot of a lamp.
const LAMP_FOOT: f64 = 1.2;
/// Models are not stretched beyond this, in either direction.
const STRETCH: [f64; 2] = [0.55, 1.45];
/// Houses of a region keep more of their proportions.
const REGIONAL_STRETCH: [f64; 2] = [0.72, 1.35];
/// Eaves and steps stick out a little.
const BESIDE_THE_ROAD: f64 = 0.8;
/// Foundations reach this far down.
const FOUNDATION: f64 = 1.3;
/// Mapped buildings stand on ground from this height above the sea.
const LOWEST_MAPPED: f64 = 0.4;

/// What became of a mapped building, as an index of [`Village::mapped`].
#[derive(Clone, Copy)]
enum Fate {
    Stands,
    TooSmall,
    Blocked,
    Steep,
    TooLarge,
}

/// What a building needs for itself.
struct Room {
    at: DVec2,
    /// See [`Village::near_house`].
    from_houses: f64,
    /// See [`Village::is_taken`].
    reach: f64,
}

/// A house reaches this much less far to the road than its corners do.
const WITHIN_WALLS: f64 = 2.0;
/// For any building smaller than this, in square metres, there is a model.
const NEVER_TOO_LARGE: f64 = 60.0;

/// So many buildings are planned at once. More take more memory, fewer mean
/// going through the elevation of the region more often.
const AT_ONCE: usize = 1 << 20;

/// Houses and power lines along the roads.
pub struct Village {
    island: Island,
    shapes: Arc<[Shape]>,
    /// Share of the prayer rooms with a horned roof, the seed for it, and where.
    horned: (f64, u64, Option<[DVec2; 2]>),
    houses: BTreeMap<ChunkId, Vec<House>>,
    /// Fences, pavement and other small things around them.
    props: BTreeMap<ChunkId, Vec<ObjectPlacement>>,
    /// Where those leave no room for trees and poles.
    taken: BTreeMap<ChunkId, Vec<(DVec2, f64)>>,
    /// Place, height, direction, and whether a lamp hangs there.
    poles: Vec<(DVec2, f64, u16, bool)>,
    /// Their indices by chunk.
    poles_in: BTreeMap<ChunkId, Vec<usize>>,
    /// Indices of neighbouring poles.
    links: Vec<(usize, usize)>,
    /// Filling stations, prayer rooms and toilets.
    pub stops: usize,
    /// How many mapped buildings stand, and how many do not because they are
    /// too small, in the way, on a slope or too large for any model.
    pub mapped: [usize; 5],
    /// How many of those have a look of the region.
    pub regional: usize,
    pub towers: Towers,
    pub lamps: Lamps,
    pub street: street::Count,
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
        harbours: &Harbours,
        pois: &[Poi],
        occupied: &[DVec2],
        mapped: &Mapped,
        wanted: &BTreeSet<ChunkId>,
        buildings: &Buildings,
    ) -> Result<Self> {
        let home = home_of(buildings, HORNED, projection);
        let horned = (buildings.horned_prayer_rooms, seed, home);
        let shapes: Arc<[Shape]> = shapes_of(buildings, projection)?.into();
        let mut village = Self::empty(island, shapes.clone(), horned);
        for &p in occupied {
            village.take(p, 2.5);
        }
        // The largest first: smaller buildings are easier to do without.
        village.towers = Towers::plan(seed, island, &mapped.buildings, wanted, ground);
        let large = {
            let towers: BTreeSet<i64> = village.towers.list.iter().map(|t| t.id).collect();
            let all = mapped.buildings.iter();
            let all = all.filter(|f| f.long * f.short >= NEVER_TOO_LARGE);
            let all = all.filter(|f| !towers.contains(&f.id));
            all.filter(|f| wanted.contains(&ChunkId::containing(island, f.at)))
                .collect::<Vec<&Footprint>>()
        };
        let fates = in_parallel_near(
            &large,
            |f| f.at,
            |f| {
                let mut alone = Self::empty(island, shapes.clone(), horned);
                matches!(alone.stand(seed, f, ground).0, Fate::TooLarge)
            },
        );
        let large = large.into_iter().zip(fates).filter(|f| f.1);
        let large: Vec<_> = large.map(|f| f.0).collect();
        village.towers.add_blocks(seed, &large, ground);
        village.lamps = Lamps::plan(net, roads, ground, &village.towers, occupied);
        for i in 0..village.lamps.list.len() {
            village.take(village.lamps.list[i].at, LAMP_FOOT);
        }
        village.place_stops(projection, roads, ground, courts, pois);
        village.furnish_ports(projection, harbours);
        let towers: BTreeSet<i64> = village.towers.list.iter().map(|t| t.id).collect();
        let buildings: Vec<&Footprint> = mapped
            .buildings
            .iter()
            .filter(|f| !towers.contains(&f.id))
            .filter(|f| wanted.contains(&ChunkId::containing(island, f.at)))
            .collect();
        for some in buildings.chunks(AT_ONCE) {
            // Each as if it were alone, on all cores. Then one by one, as who
            // comes first takes the room.
            let place = |f: &&Footprint| f.at;
            let found = in_parallel_near(some, place, |f| {
                let mut alone = Self::empty(island, shapes.clone(), horned);
                let result = alone.stand(seed, f, ground);
                (alone, result)
            });
            for (alone, (fate, room)) in found {
                let fate = if room.is_some_and(|r| village.has_no(&r)) {
                    Fate::Blocked
                } else {
                    fate
                };
                village.mapped[fate as usize] += 1;
                if matches!(fate, Fate::Stands) {
                    village.absorb(alone);
                }
            }
        }
        let invented = mapped.buildings.is_empty();
        for (r, road) in roads.iter().enumerate().filter(|_| invented) {
            village.build_houses(seed, r, road, net, ground);
        }
        for road in roads {
            village.raise_poles(road, net, ground);
        }
        for piece in street::plan(seed, net, roads, ground, &village) {
            let count = &mut village.street;
            let long = f64::from(piece.size_cm[2]) / 100.0;
            match piece.kind {
                ObjectKind::Walk => count.walks += long,
                ObjectKind::Hedge => count.hedges += long,
                ObjectKind::FenceWall => count.fences += 1,
                _ => count.trees += 1,
            }
            village.put(piece.kind, piece.at, piece.up, piece.yaw, piece.size_cm);
            village.take(piece.at, piece.room);
        }
        Ok(village)
    }

    fn empty(island: Island, shapes: Arc<[Shape]>, horned: (f64, u64, Option<[DVec2; 2]>)) -> Self {
        Self {
            island,
            shapes,
            horned,
            houses: BTreeMap::new(),
            props: BTreeMap::new(),
            taken: BTreeMap::new(),
            poles: Vec::new(),
            poles_in: BTreeMap::new(),
            links: Vec::new(),
            stops: 0,
            mapped: [0; 5],
            regional: 0,
            towers: Towers::default(),
            lamps: Lamps::default(),
            street: street::Count::default(),
        }
    }

    /// Is something else in the room that a building needs?
    fn has_no(&self, room: &Room) -> bool {
        self.near_house(room.at, room.from_houses) || self.is_taken(room.at, room.reach)
    }

    /// Takes over a building that was planned alone.
    fn absorb(&mut self, alone: Self) {
        self.regional += alone.regional;
        for (id, list) in alone.houses {
            self.houses.entry(id).or_default().extend(list);
        }
        for (id, list) in alone.props {
            self.props.entry(id).or_default().extend(list);
        }
        for (id, list) in alone.taken {
            self.taken.entry(id).or_default().extend(list);
        }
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
                size: [100; 3],
                reach: HOUSE_CLEARANCE,
            });
    }

    fn prayer_room(&self, p: DVec2) -> ObjectKind {
        let (share, seed, home) = self.horned;
        let place = p.round();
        if hash01(place.x as i64, place.y as i64, seed.wrapping_mul(173)) < share
            && is_at_home(p, home)
        {
            ObjectKind::Surau
        } else {
            ObjectKind::PrayerRoom
        }
    }

    fn place_stops(
        &mut self,
        projection: &Mercator,
        roads: &[Road],
        ground: &Ground,
        courts: &Forecourts,
        pois: &[Poi],
    ) {
        let extents = Extents::new(roads);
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
                self.add(self.prayer_room(p), p, court.level, front_of_prayer(p));
            }
        }
        for poi in pois {
            let kind = match poi.kind {
                PoiKind::Fuel => continue,
                PoiKind::PrayerRoom => self.prayer_room(poi.at),
                PoiKind::Toilet => ObjectKind::Restroom,
            };
            let Some(up) = self.building_ground(poi.at, ground, LOWEST_MAPPED) else {
                continue;
            };
            let to_road = || {
                let nearest = extents.nearest(roads, poi.at, f64::INFINITY);
                nearest.map_or(DVec2::Y, |(r, n)| roads[r].at(n.interval, n.t).pos - poi.at)
            };
            let front = match poi.kind {
                PoiKind::PrayerRoom => front_of_prayer(poi.at),
                _ => to_road(),
            };
            self.add(kind, poi.at, up, front);
        }
        self.stops = self.houses.values().map(Vec::len).sum();
    }

    /// The yard is bare; travellers wait, eat and pray here.
    fn furnish_ports(&mut self, projection: &Mercator, harbours: &Harbours) {
        for (kind, at, front) in harbours.list.iter().flat_map(|h| h.placed()) {
            match kind {
                ObjectKind::Bench => {
                    self.put(kind, at, port::LEVEL, yaw_units(front), [100; 3]);
                    continue;
                }
                ObjectKind::PrayerRoom => {
                    self.add(kind, at, port::LEVEL, -qibla(projection.inverse(at)));
                }
                _ => self.add(kind, at, port::LEVEL, front),
            }
            self.stops += 1;
        }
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
                if random(1) > (ground.settled(s.pos) * 1.4).min(0.92) {
                    continue;
                }
                let lot = choose_lot(random(2), ground.settled(s.pos));
                let setback = lot.setback[0] + lot.setback[1] * random(3);
                let at = s.offset(side * (s.outer(side) + setback));
                let Some(up) = self.building_ground(at, ground, 2.5) else {
                    continue;
                };
                // The front looks at the road, never quite in line.
                let front = -s.right * side + s.forward() * (random(4) - 0.5) * 0.10;
                if !lot.is_clear(at, front.normalize(), ground) {
                    continue;
                }
                self.add(lot.kind, at, up, front);
                let front = front.normalize();
                let edge = (at - s.pos).dot(-front) - s.outer(side);
                self.furnish(&lot, at, front, edge, s.shoulder(side), ground, &random);
            }
        }
    }

    /// Puts the model that fits best on a mapped building, or a row of them. It
    /// only stands if the room is free that comes second, if any.
    fn stand(&mut self, seed: u64, f: &Footprint, ground: &Ground) -> (Fate, Option<Room>) {
        let random = |salt: u64| hash01(f.id, 11, seed.wrapping_mul(151) + salt);
        let road = ground.toward_road(f.at);
        let shop = road.is_some_and(|(_, distance)| distance - f.short / 2.0 < SHOP_DISTANCE);
        let city = ground.city(f.at);
        // The door is on the side of the road, or else on a long side.
        let sides = [f.along.perp(), -f.along.perp(), f.along, -f.along];
        let front = match road {
            Some((way, distance)) if distance < 60.0 => {
                let facing = |d: &DVec2| way.dot(*d) + 0.05 * d.dot(sides[0]).abs();
                let best = sides
                    .into_iter()
                    .max_by(|a, b| facing(a).total_cmp(&facing(b)));
                best.expect("four sides")
            }
            _ => sides[usize::from(random(1) < 0.5)],
        };
        let [wide, deep] = if front.dot(f.along).abs() > 0.5 {
            [f.short, f.long]
        } else {
            [f.long, f.short]
        };

        // How well each model fits, alone or in a row of equal ones.
        let fits = self.shapes.iter().filter_map(|s| {
            // Downtown they are along the small streets as well, which not
            // every map has.
            let anywhere = s.kind == ObjectKind::Shophouse && city > 0.5;
            if s.shop && !shop && !anywhere || !is_at_home(f.at, s.home) {
                return None;
            }
            let row = (wide / (2.0 * s.half)).round().max(1.0);
            // Deep ones are two, back to back.
            let rows = (deep / (s.back + s.front)).round().max(1.0);
            let limits = if s.is_regional() {
                REGIONAL_STRETCH
            } else {
                STRETCH
            };
            let most = if s.is_regional() {
                1.0
            } else if s.kind == ObjectKind::Shophouse {
                8.0
            } else {
                2.0
            };
            if row > most || rows > most.min(2.0) {
                return None;
            }
            let stretch = [
                wide / row / (2.0 * s.half),
                deep / rows / (s.back + s.front),
            ];
            if stretch.iter().any(|v| *v < limits[0] || *v > limits[1]) {
                return None;
            }
            let odd: f64 = stretch.iter().map(|v| libm::log(*v).powi(2)).sum();
            let tall = f.levels.is_some_and(|l| l > 1)
                && !matches!(s.kind, ObjectKind::Shophouse | ObjectKind::HouseModern);
            // Hardly anybody lives in a hall.
            let odd_one = tall || s.kind == ObjectKind::Hall && wide * deep < 300.0;
            let share = s.share * libm::exp(-9.0 * odd) * if odd_one { 0.03 } else { 1.0 };
            let share = share * in_city(s.kind, city);
            Some((s, [row, rows], stretch, share / (row * rows).min(6.0)))
        });
        let fits: Vec<_> = fits.collect();
        let mut left = random(2) * fits.iter().map(|f| f.3).sum::<f64>();
        let chosen = fits.iter().find(|f| {
            left -= f.3;
            left <= 0.0
        });
        let Some(&(&shape, [row, rows], stretch, _)) = chosen.or(fits.last()) else {
            let small = wide * deep <= 60.0;
            let fate = if small {
                Fate::TooSmall
            } else {
                Fate::TooLarge
            };
            return (fate, None);
        };

        // Outlines are some metres off at times: give way to the road.
        let right = DVec2::new(front.y, -front.x);
        let around = |at: DVec2, wide: f64, deep: f64| {
            let (x, y) = (right * wide / 2.0, front * deep / 2.0);
            [
                at - x - y,
                at - y,
                at + x - y,
                at - x,
                at,
                at + x,
                at - x + y,
                at + y,
                at + x + y,
            ]
        };
        let clear = |at: &DVec2| off_the_road(*at, right * wide / 2.0, front * deep / 2.0, ground);
        let away = road.map_or(DVec2::ZERO, |r| -r.0);
        let mut tries = (0..=4).map(|i| f.at + away * f64::from(i));
        let Some(at) = tries.find(clear) else {
            return (Fate::Blocked, None);
        };
        let reach = wide.hypot(deep) / 2.0;
        if ground.port_distance(at) < reach {
            return (Fate::Blocked, None);
        }
        let room = Some(Room {
            at,
            from_houses: HOUSE_CLEARANCE + 0.6 * wide.min(deep) - 3.0,
            reach,
        });
        let [across, depth] = stretch;
        let tall = (across * depth).sqrt().clamp(0.88, 1.15);
        let size = [across, tall, depth].map(|v| (v * 100.0).round() as u16);
        let [step, part] = [wide / row, deep / rows];
        let mut units = Vec::new();
        for i in 0..(row * rows) as usize {
            let (x, y) = ((i % row as usize) as f64, (i / row as usize) as f64);
            let middle = at + right * step * (x - (row - 1.0) / 2.0)
                - front * part * (y - (rows - 1.0) / 2.0);
            let heights = around(middle, step, part).map(|c| ground.height(c));
            let low = heights.into_iter().fold(f64::INFINITY, f64::min);
            let high = heights.into_iter().fold(f64::NEG_INFINITY, f64::max);
            if low < LOWEST_MAPPED || high - low > 2.0 * FOUNDATION {
                return (Fate::Steep, room);
            }
            units.push((middle, y, high.min(low + FOUNDATION)));
        }
        for (middle, y, up) in units {
            let facing = if y > 0.0 { -front } else { front };
            // The origin of a model is not in its middle.
            let p = middle - facing * (shape.front - shape.back) / 2.0 * depth;
            let id = ChunkId::containing(self.island, p);
            self.houses.entry(id).or_default().push(House {
                kind: shape.kind,
                at: p,
                up,
                yaw: yaw_units(facing),
                size,
                reach: step.hypot(part) / 2.0,
            });
        }
        self.regional += usize::from(shape.is_regional());
        let origin = at + front * (deep / 2.0 - shape.front * depth);

        // Yards and paths, where the building faces a road close by.
        if let Some((way, distance)) = ground.toward_road(origin)
            && way.dot(front) > 0.97
            && distance < 24.0
        {
            let lot = Lot {
                kind: shape.kind,
                setback: [0.0; 2],
                front: shape.front * depth,
                court: if shape.shop { wide } else { 0.0 },
            };
            let shoulder = 1.0;
            if distance - shoulder > lot.front + 0.5 {
                self.furnish(
                    &lot,
                    origin,
                    front,
                    distance - shoulder,
                    shoulder,
                    ground,
                    &random,
                );
            }
        }
        (Fate::Stands, room)
    }

    /// What people put between their house and the road. `edge` is how far the
    /// shoulder is from the middle of the house, `random` the dice of the lot.
    #[allow(clippy::too_many_arguments)]
    fn furnish(
        &mut self,
        lot: &Lot,
        at: DVec2,
        front: DVec2,
        edge: f64,
        shoulder: f64,
        ground: &Ground,
        random: &dyn Fn(u64) -> f64,
    ) {
        use ObjectKind::*;
        let right = DVec2::new(front.y, -front.x);
        let point = |x: f64, y: f64| at + right * x + front * y;
        // Clear of this road and of any other one nearby.
        let free = |p: DVec2, margin: f64| ground.road_distance(p) >= shoulder + margin;
        let yaw = yaw_units(front);

        if lot.court > 0.0 {
            self.pave(
                point(0.0, 0.0),
                front,
                right,
                lot.court,
                [lot.front - 1.2, edge],
                shoulder,
                ground,
            );
            if random(5) < 0.45 {
                let x = (lot.court / 2.0 + 0.6) * if random(6) < 0.5 { -1.0 } else { 1.0 };
                self.put_banner(point(x, edge - 1.0), yaw, shoulder, ground);
            }
            return;
        }
        if lot.kind == GuardPost {
            return;
        }
        let kind = match (lot.kind, random(5)) {
            (HouseStilts | HouseLampung | HouseSunda | HouseMinang, v) => {
                (v < 0.55).then_some(FenceWood)
            }
            (_, v) if v < 0.42 => Some(FenceWall),
            (_, v) if v < 0.66 => Some(FenceWood),
            _ => None,
        };
        let line = edge - FENCE_LINE;
        let posts = [-1.0, -0.5, 0.0, 0.5, 1.0].map(|t| point(t * FENCE_HALF, line));
        let heights = posts.map(|p| ground.height(p));
        let low = heights.into_iter().fold(f64::INFINITY, f64::min);
        let high = heights.into_iter().fold(f64::NEG_INFINITY, f64::max);
        let fits = high - low < 0.55
            && line > lot.front + 0.5
            && posts.iter().all(|&p| free(p, FENCE_LINE - 0.9));
        let kind = kind.filter(|_| fits);
        if let Some(kind) = kind {
            self.put(kind, posts[2], (low + high) / 2.0 + 0.05, yaw, [100; 3]);
            for p in posts {
                self.take(p, 1.9);
            }
        }
        let (gate, wide) = match (kind, lot.kind) {
            (Some(FenceWall), HouseModern) => (GATE_WALL, 2.9),
            (Some(FenceWall), _) => (GATE_WALL, 1.4),
            (Some(_), _) => (GATE_WOOD, 1.2),
            (None, HouseModern) => (2.6, 2.9),
            _ => (0.0, 1.2),
        };
        // Some still walk over the grass.
        if random(6) < 0.75 {
            self.pave(
                point(gate, 0.0),
                front,
                right,
                wide,
                [lot.front + 0.1, edge],
                shoulder,
                ground,
            );
        }
        if random(7) < 0.16 {
            let p = point(-4.4, edge - 1.3);
            if free(p, 0.9) {
                self.put(Bench, p, ground.height(p), yaw, [100; 3]);
                self.take(p, 1.6);
            }
        }
        if random(8) < 0.10 {
            self.put_banner(point(gate - 2.6, edge - 1.1), yaw, shoulder, ground);
        }
    }

    fn put_banner(&mut self, p: DVec2, yaw: u16, shoulder: f64, ground: &Ground) {
        if ground.road_distance(p) >= shoulder + 0.6 {
            self.put(ObjectKind::Banner, p, ground.height(p), yaw, [100; 3]);
            self.take(p, 1.2);
        }
    }

    /// Slabs along `front` between two distances, each at the height of its
    /// ground, until the land gets too steep or a road comes near.
    #[allow(clippy::too_many_arguments)]
    fn pave(
        &mut self,
        from: DVec2,
        front: DVec2,
        right: DVec2,
        wide: f64,
        [start, end]: [f64; 2],
        shoulder: f64,
        ground: &Ground,
    ) {
        let count = ((end - start) / 1.3).round().max(1.0);
        let long = (end - start) / count;
        if long < 0.4 {
            return;
        }
        let mut before: Option<f64> = None;
        for i in 0..count as usize {
            let p = from + front * (start + (i as f64 + 0.5) * long);
            let corners = [-1.0, 1.0].map(|t| p + front * long / 2.0 + right * t * wide / 2.0);
            let up = ground.height(p);
            if before.is_some_and(|b| (b - up).abs() > 0.16)
                || corners
                    .iter()
                    .any(|&c| ground.road_distance(c) < shoulder - 0.25)
            {
                return;
            }
            before = Some(up);
            let size = [wide, 0.05, long + 0.01].map(|v| (v * 100.0).round() as u16);
            self.put(ObjectKind::Paving, p, up, yaw_units(front), size);
            self.take(p, wide / 2.0);
        }
    }

    fn put(&mut self, kind: ObjectKind, p: DVec2, up: f64, yaw: u16, size_cm: [u16; 3]) {
        let id = ChunkId::containing(self.island, p);
        self.props.entry(id).or_default().push(ObjectPlacement {
            size_cm,
            ..placement(kind, p, up, yaw, 1.0, id)
        });
    }

    fn take(&mut self, p: DVec2, radius: f64) {
        let id = ChunkId::containing(self.island, p);
        self.taken.entry(id).or_default().push((p, radius));
    }

    /// Is a tower, a fence or something else this close?
    pub fn is_taken(&self, p: DVec2, margin: f64) -> bool {
        if self.towers.is_near(p, margin) {
            return true;
        }
        let id = ChunkId::containing(self.island, p);
        (-1..=1).any(|dx| {
            (-1..=1).any(|dy| {
                let list = self.taken.get(&id.offset(dx, dy));
                list.is_some_and(|l| l.iter().any(|t| t.0.distance(p) < t.1 + margin))
            })
        })
    }

    /// Floor height, if the ground is dry, even and free enough for a house.
    fn building_ground(&self, at: DVec2, ground: &Ground, lowest: f64) -> Option<f64> {
        let class = ground.land_class(at, [0, 0]);
        if class == land::SAND || class == land::SEA_FLOOR || ground.road_distance(at) < 5.0 {
            return None;
        }
        if ground.port_distance(at) < PORT_CLEARANCE {
            return None;
        }
        if self.near_house(at, 2.0 * HOUSE_CLEARANCE) || self.towers.is_near(at, HOUSE_CLEARANCE) {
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
        (low > lowest && high - low < 1.3).then_some(high)
    }

    /// Is a point closer to the walls of a house than this? Those of rows and
    /// shops are taken for circles that are a little too small.
    pub fn near_wall(&self, p: DVec2, distance: f64) -> bool {
        self.near_house(p, HOUSE_CLEARANCE + distance - WITHIN_WALLS)
    }

    pub fn near_house(&self, p: DVec2, distance: f64) -> bool {
        let id = ChunkId::containing(self.island, p);
        (-1..=1).any(|dx| {
            (-1..=1).any(|dy| {
                self.houses.get(&id.offset(dx, dy)).is_some_and(|list| {
                    let near = |h: &House| h.at.distance(p) < distance - HOUSE_CLEARANCE + h.reach;
                    list.iter().any(near)
                })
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
            let in_mouth = road.in_junction(i);
            if s.along < next || attrs.bridge || in_mouth {
                continue;
            }
            // Where masts with lamps line the road, the cables are in the ground.
            let has_lamps = has_lamps(attrs.class, ground, s.pos);
            if has_lamps && !has_power_line(attrs.class) {
                last = None;
                continue;
            }
            let p = s.offset(-(s.outer(-1.0) + 1.4));
            let up = ground.height(p);
            if up < 0.8
                || ground.road_distance(p) < 1.0
                || self.near_house(p, 5.0)
                || self.is_taken(p, -0.9)
            {
                continue;
            }
            next = s.along + POLE_SPACING;
            let index = self.poles.len();
            let lit = !has_lamps && (ground.settled(p) > 0.25 || ground.city(p) > CITY);
            self.poles.push((p, up - 0.1, yaw_units(s.forward()), lit));
            let id = ChunkId::containing(self.island, p);
            self.poles_in.entry(id).or_default().push(index);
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
            .map(|h| ObjectPlacement {
                size_cm: h.size,
                ..placement(h.kind, h.at, h.up, h.yaw, 1.0, id)
            })
            .collect();
        for &i in self.poles_in.get(&id).into_iter().flatten() {
            let (p, up, yaw, lit) = self.poles[i];
            out.push(placement(ObjectKind::PowerPole, p, up, yaw, 1.0, id));
            if lit {
                out.push(placement(ObjectKind::StreetLamp, p, up, yaw, 1.0, id));
            }
        }
        out.extend(self.props.get(&id).into_iter().flatten());
        out
    }

    pub fn spans(&self) -> BTreeMap<ChunkId, Vec<PowerSpan>> {
        let mut out: BTreeMap<ChunkId, Vec<PowerSpan>> = BTreeMap::new();
        for &(a, b) in &self.links {
            let id = ChunkId::containing(self.island, self.poles[a].0);
            let foot = |i: usize| {
                let (p, up, ..) = self.poles[i];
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

/// Coconuts hardly grow higher than this.
const COCONUT_LIMIT: f64 = 600.0;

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
                // In a hole in the pavement.
                land::PAVED => (0.02, 0.0, [0.0, 0.0, 0.0, 0.75, 0.25, 0.0]),
                _ => (0.0, 0.0, [0.0; 6]),
            };
            let mut mix = mix;
            if up > COCONUT_LIMIT {
                mix[3] += mix[0] + mix[1];
                mix[0] = 0.0;
                mix[1] = 0.0;
            }
            // What grows downtown is planted for shade.
            let city = ground.city(p);
            if class == land::GRASS && city > 0.2 {
                trees = 0.17;
                bushes = 0.12;
            } else if city > 0.0 {
                let kept = 1.0 - 0.75 * city;
                trees *= kept;
                bushes *= kept;
            }
            if city > 0.0 {
                for i in [0, 1, 2] {
                    mix[3] += mix[i] * city;
                    mix[i] *= 1.0 - city;
                }
            }
            // People plant along roads and around their homes.
            let home = ground.settled(p) * (1.0 - city);
            if trees > 0.0 && class != land::FOREST && from_road < 32.0 {
                trees += 0.07 + 0.16 * home;
                if class != land::PAVED {
                    bushes += 0.10 * (1.0 - city);
                }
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
            if from_road < clearance
                || village.towers.is_near(p, clearance)
                || ground.landmark_distance(p) < landmark::CLEARING
                || village.near_house(p, HOUSE_CLEARANCE)
                || village.is_taken(p, 0.3)
            {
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
