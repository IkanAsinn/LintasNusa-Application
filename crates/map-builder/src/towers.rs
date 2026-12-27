//! Buildings of about five storeys and more, where the map source has them.
//!
//! Place, direction, ground area and height follow the source. Each stands as
//! one box; the game makes up what it looks like. Downtown, large offices,
//! hotels and flats without a height or a number of storeys get a guess, which
//! is counted apart. All others without are left to [`crate::scenery`], but for
//! low ones too large for its models: those are boxes as well.

use crate::build::yaw_units;
use crate::in_parallel_near;
use crate::mapped::{Footprint, Tall, Trade, Usage};
use crate::terrain::{Ground, hash01};
use geo::{ChunkId, Island, WorldPos};
use glam::DVec2;
use map_format::{ObjectKind, ObjectPlacement, QPoint};
use std::collections::{BTreeMap, BTreeSet};

/// Room for people on foot between a road and a tower, in metres from the edge
/// of the asphalt.
pub const BESIDE_THE_ROAD: f64 = 3.0;
/// Thinner ones are a row of shops, a stairwell or a mistake.
const THINNEST: f64 = 9.0;
/// Times its thickness a tower can be high. More is a mistake in the source.
const SLENDER: f64 = 14.0;
/// The object format has no room for longer walls.
const LONGEST: f64 = 600.0;
/// Outlines in the source are some metres off at times, and so are the widths
/// of roads. A tower gives way this far, or gets this much smaller.
const SHIFTS: [f64; 5] = [0.0, 1.5, 3.0, 4.5, 6.0];
const SHRINKS: [f64; 4] = [1.0, 0.9, 0.8, 0.7];
/// The model reaches this far below the ground.
const FOUNDATION: f64 = 5.0;
/// Steepest ground, from the lowest to the highest corner. In a hilly city the
/// elevation is still one of roofs. The lowest storeys may be in the ground, but
/// nothing hangs in the air.
const STEEPEST: f64 = 16.0;
/// Towers may touch, but not stand in each other by more than this.
const OVERLAP: f64 = 1.0;
/// Beside the sea and in the polders of the coast.
const LOWEST_GROUND: f64 = -2.0;
const LOWEST_FLOOR: f64 = 0.6;
/// Where a height is guessed: how much of a city it has to be, and how large
/// the building, in metres and square metres.
const GUESS_CITY: f64 = 0.5;
const GUESS_SHORT: f64 = 15.0;
const GUESS_AREA: f64 = 450.0;
/// Storeys of a guess. The highest towers of a city are always real ones.
const GUESS_LEVELS: [f64; 2] = [5.0, 22.0];
/// So many storeys and more, with no height and no other high building near,
/// are more likely a slip of the keyboard than a tower.
const LONELY_LEVELS: f32 = 20.0;
const LONELY: f64 = 2_000.0;
/// Company for those has at least so many storeys, or metres.
const HIGH_LEVELS: f32 = 8.0;
const HIGH: f32 = 28.0;
const CELL: f64 = 128.0;
/// Low buildings narrower than this are sheds, walls or mistakes.
const BLOCK_THINNEST: f64 = 6.0;
/// Without a use in the source, large ones in a city are a market or an office
/// about so often, and elsewhere a factory.
const BLOCK_SHOPS: f64 = 0.4;
const BLOCK_ROOMS: f64 = 0.35;

#[derive(Clone, Copy, Debug)]
pub struct Tower {
    /// The building in the source, see [`Footprint::id`].
    pub id: i64,
    pub kind: ObjectKind,
    pub at: DVec2,
    /// Half the width to the right, seen from the front, and half the depth.
    pub right: DVec2,
    pub front: DVec2,
    pub up: f64,
    pub height: f64,
    pub from: HeightFrom,
}

/// Where the height of a tower comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeightFrom {
    Source,
    /// The source has the number of storeys only.
    Levels,
    Guess,
}

impl Tower {
    /// To the nearest wall, or 0 inside.
    pub fn distance(&self, p: DVec2) -> f64 {
        let d = p - self.at;
        let beyond = |half: DVec2| {
            let length = half.length();
            (d.dot(half).abs() / length - length).max(0.0)
        };
        beyond(self.right).hypot(beyond(self.front))
    }

    fn overlaps(&self, other: &Self) -> bool {
        let d = other.at - self.at;
        let all = [self.right, self.front, other.right, other.front];
        all.iter().all(|axis| {
            let axis = axis.normalize();
            let reach: f64 = all.iter().map(|half| half.dot(axis).abs()).sum();
            d.dot(axis).abs() < reach - OVERLAP
        })
    }

    fn extent(&self) -> DVec2 {
        self.right.abs() + self.front.abs()
    }

    /// Are all walls, and everything between them, beside the roads?
    fn is_clear(&self, ground: &Ground) -> bool {
        let edge = |half: DVec2| (half.length() / 1.5).ceil() as i32;
        let steps = [edge(self.right), edge(self.front)];
        let point = |x: i32, y: i32| {
            let [x, y] = [
                f64::from(x) / f64::from(steps[0]),
                f64::from(y) / f64::from(steps[1]),
            ];
            self.at + self.right * x + self.front * y
        };
        let clear = |x, y| {
            let p = point(x, y);
            let away = ground.road_distance(p);
            away > BESIDE_THE_ROAD
                && (away > 4.0 * BESIDE_THE_ROAD
                    || ground.is_beside_widest(p, None, BESIDE_THE_ROAD - 0.1))
        };
        let walls = (-steps[0]..=steps[0]).all(|x| clear(x, -steps[1]) && clear(x, steps[1]))
            && (-steps[1]..=steps[1]).all(|y| clear(-steps[0], y) && clear(steps[0], y));
        // A road that ends inside crosses no wall twice, but reaches further.
        let inside = || {
            let mut rows = (-steps[1]..=steps[1]).step_by(4);
            rows.all(|y| (-steps[0]..=steps[0]).step_by(4).all(|x| clear(x, y)))
        };
        walls && inside()
    }
}

/// What became of the tall buildings of the source.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Count {
    pub stand: usize,
    /// Of those that stand, how many have their height from the source, and how
    /// many a guess. The others have their number of storeys from the source.
    pub measured: usize,
    pub guessed: usize,
    /// Too thin, or in the way of a road or of another tower. Whatever fits
    /// there from the smaller models may stand instead.
    pub thin: usize,
    pub blocked: usize,
    pub steep: usize,
    /// See [`LONELY`].
    pub doubtful: usize,
    pub highest: f64,
    /// Large low buildings, which are none of the above, and how many of them
    /// have no number of storeys in the source.
    pub blocks: usize,
    pub blocks_guessed: usize,
}

#[derive(Default)]
pub struct Towers {
    pub list: Vec<Tower>,
    index: BTreeMap<(i32, i32), Vec<u32>>,
    pub count: Count,
}

enum Fate {
    Stands(Tower),
    Thin,
    Blocked,
    Steep,
}

impl Towers {
    pub fn plan(
        seed: u64,
        island: Island,
        buildings: &[Footprint],
        wanted: &BTreeSet<ChunkId>,
        ground: &Ground,
    ) -> Self {
        let tall: Vec<(&Footprint, Tall)> = buildings
            .iter()
            .filter(|f| wanted.contains(&ChunkId::containing(island, f.at)))
            .filter_map(|f| Some((f, f.tall?)))
            .filter(|(f, t)| t.is_known() || may_guess(f, ground))
            .collect();
        let doubtful = lonely(&tall);
        // Those that are known take the room first.
        let sure = tall.into_iter().filter(|t| !doubtful.contains(&t.0.id));
        let (known, guessed): (Vec<_>, Vec<_>) = sure.partition(|t| t.1.is_known());
        let tall = [known, guessed].concat();
        let found = in_parallel_near(&tall, |t| t.0.at, |(f, t)| stand(seed, f, t, ground));
        let mut towers = Self::default();
        towers.count.doubtful = doubtful.len();
        for ((_, tall), fate) in tall.iter().zip(found) {
            let count = &mut towers.count;
            let tower = match fate {
                Fate::Stands(tower) => tower,
                // Nobody said that it is a tower.
                _ if !tall.is_known() => continue,
                Fate::Thin => {
                    count.thin += 1;
                    continue;
                }
                Fate::Blocked => {
                    count.blocked += 1;
                    continue;
                }
                Fate::Steep => {
                    count.steep += 1;
                    continue;
                }
            };
            let reach = tower.extent();
            if towers.near(tower.at, reach).any(|t| t.overlaps(&tower)) {
                towers.count.blocked += usize::from(tall.is_known());
                continue;
            }
            towers.count.stand += 1;
            towers.count.measured += usize::from(tower.from == HeightFrom::Source);
            towers.count.guessed += usize::from(tower.from == HeightFrom::Guess);
            towers.count.highest = towers.count.highest.max(tower.height);
            towers.add(tower);
        }
        towers
    }

    fn add(&mut self, tower: Tower) {
        let index = self.list.len() as u32;
        self.list.push(tower);
        for cell in cells(tower.at, tower.extent()) {
            self.index.entry(cell).or_default().push(index);
        }
    }

    /// Adds low buildings that are too large for the models of a village.
    pub fn add_blocks(&mut self, seed: u64, buildings: &[&Footprint], ground: &Ground) {
        let place = |f: &&Footprint| f.at;
        let found = in_parallel_near(buildings, place, |f| block(seed, f, ground));
        for (f, fate) in buildings.iter().zip(found) {
            let Fate::Stands(tower) = fate else {
                continue;
            };
            if self
                .near(tower.at, tower.extent())
                .any(|t| t.overlaps(&tower))
            {
                continue;
            }
            self.count.blocks += 1;
            self.count.blocks_guessed += usize::from(f.levels.is_none());
            self.add(tower);
        }
    }

    /// Those with a part in the rectangle around a place, and some more, maybe
    /// several times.
    fn near(&self, p: DVec2, reach: DVec2) -> impl Iterator<Item = &Tower> {
        let lists = cells(p, reach).filter_map(|c| self.index.get(&c));
        lists.flatten().map(|&i| &self.list[i as usize])
    }

    /// Is a tower closer than this?
    pub fn is_near(&self, p: DVec2, distance: f64) -> bool {
        let distance = distance.max(0.0);
        self.near(p, DVec2::splat(distance))
            .any(|t| t.distance(p) <= distance)
    }

    pub fn placements(&self, island: Island) -> impl Iterator<Item = (ChunkId, ObjectPlacement)> {
        self.list.iter().map(move |t| {
            let id = ChunkId::containing(island, t.at);
            let size = [t.right.length() * 2.0, t.height, t.front.length() * 2.0];
            let object = ObjectPlacement {
                kind: t.kind,
                position: QPoint::from_world(WorldPos::new(t.at.x, t.at.y, t.up), id.origin()),
                yaw: yaw_units(t.front.normalize()),
                size_cm: size.map(|v| (v * 100.0).round() as u16),
            };
            (id, object)
        })
    }
}

fn cells(p: DVec2, reach: DVec2) -> impl Iterator<Item = (i32, i32)> {
    let low = ((p - reach) / CELL).floor();
    let high = ((p + reach) / CELL).floor();
    (low.y as i32..=high.y as i32)
        .flat_map(move |y| (low.x as i32..=high.x as i32).map(move |x| (x, y)))
}

/// The looks go with what the building is for. Where the source does not say,
/// they are a guess.
fn kind(usage: Usage, height: f64, random: f64) -> ObjectKind {
    use ObjectKind::*;
    match usage {
        Usage::Hotel => TowerHotel,
        Usage::Homes => TowerFlats,
        Usage::Public => TowerOffice,
        // High offices are nearly all of glass.
        Usage::Office if random < if height > 60.0 { 0.75 } else { 0.40 } => TowerGlass,
        Usage::Office => TowerOffice,
        Usage::Unknown if random < 0.40 => TowerGlass,
        Usage::Unknown if random < 0.75 => TowerOffice,
        Usage::Unknown => TowerFlats,
    }
}

/// As large as the outline, also where that leaves a corner out.
fn sides(f: &Footprint) -> [f64; 2] {
    let shrink = f64::from(f.fill).sqrt();
    [f.long, f.short].map(|v| (v * shrink).min(LONGEST))
}

fn may_guess(f: &Footprint, ground: &Ground) -> bool {
    let [long, short] = sides(f);
    short >= GUESS_SHORT && long * short >= GUESS_AREA && ground.city(f.at) >= GUESS_CITY
}

/// More on more ground, but most are not very high.
fn guess_levels(area: f64, random: f64) -> f64 {
    let [low, high] = GUESS_LEVELS;
    let size = ((area - GUESS_AREA) / 2_000.0).clamp(0.0, 1.0);
    let most = low + (high - low) * (0.35 + 0.65 * size);
    (low + (most - low) * random * random).round()
}

/// Ids of those that nothing speaks for but a large number of storeys.
fn lonely(tall: &[(&Footprint, Tall)]) -> BTreeSet<i64> {
    let is_high = |t: &Tall| t.levels >= Some(HIGH_LEVELS) || t.height >= Some(HIGH);
    let square = |p: DVec2| {
        let c = (p / LONELY).floor();
        (c.x as i32, c.y as i32)
    };
    let mut high: BTreeMap<(i32, i32), Vec<&Footprint>> = BTreeMap::new();
    for (f, _) in tall.iter().filter(|t| is_high(&t.1)) {
        high.entry(square(f.at)).or_default().push(f);
    }
    let has_company = |f: &Footprint| {
        let (x, y) = square(f.at);
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                let list = high.get(&(x + dx, y + dy));
                let mut others = list.into_iter().flatten().filter(|o| o.id != f.id);
                others.any(|o| o.at.distance(f.at) < LONELY)
            })
        })
    };
    let odd = tall
        .iter()
        .filter(|(_, t)| t.height.is_none() && t.levels >= Some(LONELY_LEVELS));
    odd.filter(|(f, _)| !has_company(f))
        .map(|(f, _)| f.id)
        .collect()
}

fn stand(seed: u64, f: &Footprint, tall: &Tall, ground: &Ground) -> Fate {
    let random = hash01(f.id, 17, seed.wrapping_mul(157));
    let [long, short] = sides(f);
    let from = match tall {
        Tall {
            height: Some(_), ..
        } => HeightFrom::Source,
        Tall {
            levels: Some(_), ..
        } => HeightFrom::Levels,
        _ => HeightFrom::Guess,
    };
    let levels = tall.levels.map(f64::from).or_else(|| {
        let random = hash01(f.id, 19, seed.wrapping_mul(163));
        (from == HeightFrom::Guess).then(|| guess_levels(long * short, random))
    });
    let guess = tall.height.map_or(levels.unwrap_or(0.0) * 3.8, f64::from);
    let kind = kind(tall.usage, guess, random);
    let height = tall
        .height
        .map(f64::from)
        .unwrap_or_else(|| levels.unwrap_or(0.0) * kind.storey_m().expect("a tower"));
    if short < THINNEST || height > SLENDER * short {
        return Fate::Thin;
    }
    settle(f, kind, height, from, ground)
}

/// A large building of a few storeys. Its height is that number times a guess,
/// or a guess altogether.
fn block(seed: u64, f: &Footprint, ground: &Ground) -> Fate {
    let random = |salt: i64| hash01(f.id, salt, seed.wrapping_mul(167));
    let [long, short] = sides(f);
    if short < BLOCK_THINNEST || f.trade == Trade::Special {
        return Fate::Thin;
    }
    let city = ground.city(f.at);
    let (shops, rooms) = (BLOCK_SHOPS * city, BLOCK_ROOMS * city);
    let pick = random(23);
    let trade = match f.trade {
        Trade::Unknown if pick < shops => Trade::Shops,
        Trade::Unknown if pick < shops + rooms => Trade::Rooms,
        Trade::Unknown => Trade::Works,
        known => known,
    };
    let (kind, guess) = match trade {
        // A row of shops is narrow, and a large market often has three floors.
        Trade::Shops if long * short > 3_000.0 => (ObjectKind::BlockShops, 2.0 + 2.0 * random(29)),
        Trade::Shops => (ObjectKind::BlockShops, 1.0 + 1.2 * random(29)),
        Trade::Rooms if random(31) < 0.6 => (ObjectKind::TowerOffice, 1.6 + 2.6 * random(29)),
        Trade::Rooms => (ObjectKind::TowerFlats, 1.6 + 2.6 * random(29)),
        _ => (ObjectKind::BlockWorks, 1.0),
    };
    let levels = f.levels.filter(|l| (1..=5).contains(l));
    let storey = kind.storey_m().expect("a box");
    let height = if kind == ObjectKind::BlockWorks {
        storey * (0.9 + 0.5 * random(37))
    } else {
        storey * levels.map_or(guess.round(), f64::from)
    };
    let from = levels.map_or(HeightFrom::Guess, |_| HeightFrom::Levels);
    settle(f, kind, height, from, ground)
}

/// Looks for a place beside the roads, close to where the source has it.
fn settle(f: &Footprint, kind: ObjectKind, height: f64, from: HeightFrom, ground: &Ground) -> Fate {
    let [long, short] = sides(f);
    // The front looks at the road, if there is one.
    let sides = [f.along.perp(), -f.along.perp(), f.along, -f.along];
    let road = ground.toward_road(f.at);
    let front = road.map_or(sides[0], |(way, _)| {
        let best = sides
            .into_iter()
            .max_by(|a, b| way.dot(*a).total_cmp(&way.dot(*b)));
        best.expect("four sides")
    });
    let [wide, deep] = if front.dot(f.along).abs() > 0.5 {
        [short, long]
    } else {
        [long, short]
    };
    let right = DVec2::new(front.y, -front.x);
    let away = road.map_or(DVec2::ZERO, |r| -r.0);
    let tries = SHRINKS.iter().flat_map(|size| SHIFTS.map(|by| (*size, by)));
    let mut tries = tries.map(|(size, by)| Tower {
        id: f.id,
        kind,
        at: f.at + away * by,
        right: right * wide / 2.0 * size,
        front: front * deep / 2.0 * size,
        up: 0.0,
        height,
        from,
    });
    let Some(mut tower) = tries.find(|t| t.is_clear(ground)) else {
        return Fate::Blocked;
    };
    let corners = [
        (-1.0, -1.0),
        (1.0, -1.0),
        (1.0, 1.0),
        (-1.0, 1.0),
        (0.0, 0.0),
    ];
    let heights = corners.map(|(x, y)| ground.height(tower.at + tower.right * x + tower.front * y));
    let low = heights.into_iter().fold(f64::INFINITY, f64::min);
    let high = heights.into_iter().fold(f64::NEG_INFINITY, f64::max);
    if low < LOWEST_GROUND || high < LOWEST_FLOOR || high - low > STEEPEST {
        return Fate::Steep;
    }
    tower.up = ((low + high) / 2.0)
        .min(low + FOUNDATION - 0.5)
        .max(LOWEST_FLOOR);
    Fate::Stands(tower)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tower(at: DVec2, turn: f64) -> Tower {
        let front = DVec2::from_angle(turn);
        Tower {
            id: 1,
            kind: ObjectKind::TowerGlass,
            at,
            right: DVec2::new(front.y, -front.x) * 20.0,
            front: front * 10.0,
            up: 0.0,
            height: 80.0,
            from: HeightFrom::Source,
        }
    }

    #[test]
    fn distances_count_from_the_walls() {
        let t = tower(DVec2::new(100.0, 50.0), 0.3);
        assert_eq!(t.distance(t.at + t.right * 0.9 - t.front * 0.9), 0.0);
        assert!((t.distance(t.at + t.right * 1.5) - 10.0).abs() < 1e-9);
        let corner = t.at + t.right * 1.15 + t.front * 1.4;
        assert!((t.distance(corner) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn a_guess_is_never_a_landmark() {
        assert_eq!(guess_levels(450.0, 0.0), 5.0);
        assert!(guess_levels(450.0, 1.0) <= 11.0);
        assert_eq!(guess_levels(90_000.0, 1.0), 22.0);
        let all = (0..1000).map(|i| guess_levels(1_500.0, f64::from(i) / 1000.0));
        let middle = all.sum::<f64>() / 1000.0;
        assert!((6.0..11.0).contains(&middle), "{middle}");
    }

    #[test]
    fn a_very_high_building_needs_a_height_or_company() {
        let one = |id: i64, east: f64| Footprint {
            id,
            at: DVec2::new(east, 0.0),
            along: DVec2::X,
            long: 30.0,
            short: 30.0,
            levels: None,
            fill: 1.0,
            tall: None,
            trade: Trade::Unknown,
        };
        let tall = |levels: Option<f32>, height: Option<f32>| Tall {
            usage: Usage::Office,
            height,
            levels,
        };
        let places = [0.0, 10_000.0, 11_500.0, 20_000.0, 30_000.0];
        let places = [1, 2, 3, 4, 5].map(|i| one(i, places[i as usize - 1]));
        let all = [
            (&places[0], tall(Some(33.0), None)),
            (&places[1], tall(Some(33.0), None)),
            (&places[2], tall(Some(9.0), None)),
            (&places[3], tall(Some(33.0), Some(120.0))),
            (&places[4], tall(Some(12.0), None)),
        ];
        assert_eq!(lonely(&all), BTreeSet::from([1]));
    }

    #[test]
    fn towers_do_not_stand_in_each_other() {
        let a = tower(DVec2::ZERO, 0.0);
        // 20 m deep towards the east, 40 m wide.
        assert!(!a.overlaps(&tower(DVec2::new(19.5, 0.0), 0.0)));
        assert!(a.overlaps(&tower(DVec2::new(18.0, 0.0), 0.0)));
        assert!(a.overlaps(&tower(DVec2::new(28.0, 0.0), 1.57)));
        // The boxes around them would overlap, but not the towers.
        let turned = tower(DVec2::new(24.0, 31.0), 0.78);
        assert!(!tower(DVec2::ZERO, 0.78).overlaps(&tower(DVec2::new(15.0, 15.0), 0.78)));
        assert!(!a.overlaps(&turned));
    }
}
