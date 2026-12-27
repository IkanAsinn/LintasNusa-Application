//! Ground heights adapted to the roads.

use crate::angle_between;
use crate::dem::HeightField;
use crate::junction::Mouth;
use crate::landmark::Landmarks;
use crate::mapped::Mapped;
use crate::network::WayAttrs;
use crate::port::Harbours;
use crate::road::{Nearest, Road};
use crate::site::Forecourts;
use geo::ChunkId;
use glam::DVec2;
use map_format::{
    BASE_CELLS, BASE_SPACING, BASE_VERTS, FINE_PER_CELL, FINE_SPACING, FINE_VERTS, RefinedMask,
    TerrainPatch, TerrainTile, land, pack_normal, to_units,
};
use std::collections::BTreeMap;

/// Ground under and beside pavement stays this far below it.
pub const PAVEMENT_CLEARANCE: f64 = 0.12;
/// A little more where the pavement is bent in two directions.
const MOUTH_CLEARANCE: f64 = 0.18;
/// More for wide pavement in a hairpin, which is twisted on a climb. Reached
/// where the inner edge would be a point.
const TURN_CLEARANCE: f64 = 0.15;
/// Ground directly under a bridge deck stays at least this far below it.
const DECK_CLEARANCE: f64 = 0.5;
/// Diagonal of a refined cell: a triangle touching the shoulder has all its
/// corners within this distance.
const FINE_REACH: f64 = FINE_SPACING * std::f64::consts::SQRT_2 + 0.1;
/// Above this height unmapped wilderness is forest.
const MOUNTAIN: f64 = 250.0;
/// How far from the pavement slopes are cut bare.
const ROAD_CUT: f64 = 14.0;
/// Steeper ground than this is bare, if no forest holds it.
const STEEP: f64 = 0.62;
/// Rivers and ponds are drawn only on ground flatter than this, and this many
/// metres from the pavement.
const WATER_SLOPE: f64 = 0.25;
const BANK: f64 = 3.0;
/// Low ground is a beach if the sea is this many metres away.
const BEACH: [f64; 2] = [35.0, 90.0];
/// Steepest fill and cut close to the road.
const FILL_SLOPE: f64 = 0.55;
const CUT_SLOPE: f64 = 0.8;
/// Slopes get steeper with distance, so earthworks end within the reach.
const SLOPE_GROWTH: f64 = 0.012;

/// Ranks count from the middle of a road this wide.
const USUAL_HALF_WIDTH: f64 = 3.5;

/// The elevation of a city is that of its roofs, so the ground between is full
/// of mounds. Beside roads it is drawn to their level, by at most this much.
const MOST_LEVELLED: f64 = 9.0;

const INDEX_CELL: f64 = 64.0;
/// Mouths further away than this do not matter for anything.
const MOUTH_REACH: f64 = 70.0;

pub struct Ground<'a> {
    field: &'a HeightField,
    roads: &'a [Road],
    attrs: &'a [WayAttrs],
    mouths: &'a [Mouth],
    /// Mouths by place, with [`MOUTH_REACH`] around them.
    mouth_index: BTreeMap<(i32, i32), Vec<u32>>,
    /// See [`Mouth::paved_extent`].
    mouth_extents: Vec<[DVec2; 2]>,
    courts: &'a Forecourts,
    harbours: &'a Harbours,
    landmarks: &'a Landmarks,
    mapped: &'a Mapped,
    index: BTreeMap<(i32, i32), Vec<(u32, u32)>>,
    /// What [`turn_clearance`] says for every interval of every road.
    turns: Vec<Vec<f64>>,
    reach: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Structure {
    None,
    Bridge,
}

/// Extra clearance where flat triangles follow the pavement badly: in hairpins
/// ([`TURN_CLEARANCE`]) and where the banking changes quickly.
fn turn_clearance(road: &Road, i: usize) -> f64 {
    let last = road.stations.len() - 2;
    let around = i.saturating_sub(1)..=(i + 1).min(last);
    let extra = around.map(|i| {
        let [a, b] = [&road.stations[i], &road.stations[i + 1]];
        let turned = angle_between(a.right, b.right).abs();
        let tightness = turned * a.half_width / (b.along - a.along).max(1.0);
        let left = (a.left_slope - b.left_slope).abs();
        let twist = left.max((a.right_slope - b.right_slope).abs()) * a.half_width;
        TURN_CLEARANCE * ((tightness - 0.2) / 0.8).clamp(0.0, 1.0) + twist / 2.0
    });
    extra.fold(0.0, f64::max)
}

/// Distance to the edge of the asphalt, that of the shoulder included.
fn paved_distance(road: &Road, n: &Nearest) -> f64 {
    n.distance - road.half_width(n) - road.between(n, |s| s.paved(n.lateral))
}

impl<'a> Ground<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        field: &'a HeightField,
        roads: &'a [Road],
        attrs: &'a [WayAttrs],
        mouths: &'a [Mouth],
        courts: &'a Forecourts,
        harbours: &'a Harbours,
        landmarks: &'a Landmarks,
        mapped: &'a Mapped,
        reach: f64,
    ) -> Self {
        let mut index: BTreeMap<(i32, i32), Vec<(u32, u32)>> = BTreeMap::new();
        for (r, road) in roads.iter().enumerate() {
            for i in 0..road.intervals.len() {
                if !road.is_drawn(i) || road.attrs(i, attrs).tunnel {
                    continue;
                }
                let (a, b) = (&road.stations[i], &road.stations[i + 1]);
                let pad = DVec2::splat(
                    reach + a.half_width.max(b.half_width) + a.shoulders[0].max(a.shoulders[1]),
                );
                let low = ((a.pos.min(b.pos) - pad) / INDEX_CELL).floor();
                let high = ((a.pos.max(b.pos) + pad) / INDEX_CELL).floor();
                for y in low.y as i32..=high.y as i32 {
                    for x in low.x as i32..=high.x as i32 {
                        index.entry((x, y)).or_default().push((r as u32, i as u32));
                    }
                }
            }
        }
        let mut mouth_index: BTreeMap<(i32, i32), Vec<u32>> = BTreeMap::new();
        for (m, mouth) in mouths.iter().enumerate() {
            let [low, high] = mouth.extent();
            let low = ((low - MOUTH_REACH) / INDEX_CELL).floor();
            let high = ((high + MOUTH_REACH) / INDEX_CELL).floor();
            for y in low.y as i32..=high.y as i32 {
                for x in low.x as i32..=high.x as i32 {
                    mouth_index.entry((x, y)).or_default().push(m as u32);
                }
            }
        }
        Self {
            field,
            roads,
            attrs,
            mouths,
            mouth_index,
            mouth_extents: mouths.iter().map(Mouth::paved_extent).collect(),
            courts,
            harbours,
            landmarks,
            mapped,
            index,
            turns: roads
                .iter()
                .map(|r| {
                    (0..r.intervals.len())
                        .map(|i| turn_clearance(r, i))
                        .collect()
                })
                .collect(),
            reach,
        }
    }

    fn near(&self, p: DVec2) -> &[(u32, u32)] {
        let key = (p / INDEX_CELL).floor();
        self.index
            .get(&(key.x as i32, key.y as i32))
            .map_or(&[], Vec::as_slice)
    }

    /// All mouths less than `reach` away, up to [`MOUTH_REACH`], and some more.
    fn mouths_near(&self, p: DVec2, reach: f64) -> impl Iterator<Item = &'a Mouth> {
        let key = (p / INDEX_CELL).floor();
        let list = self.mouth_index.get(&(key.x as i32, key.y as i32));
        let near = move |m: &usize| {
            let [low, high] = self.mouth_extents[*m];
            // Rounding must not hide one.
            p.distance(p.clamp(low, high)) < reach + 1e-3
        };
        let list = list.into_iter().flatten().map(|&m| m as usize);
        list.filter(near).map(|m| &self.mouths[m])
    }

    /// Distance to the edge of the nearest pavement that lies on the ground,
    /// for the feet of bridges. Nothing beyond the reach.
    pub fn distance_below(&self, p: DVec2) -> f64 {
        let near = self.near(p).iter().filter_map(|&(r, i)| {
            let road = &self.roads[r as usize];
            if road.attrs(i as usize, self.attrs).bridge {
                return None;
            }
            let n = road.nearest_on(i as usize, p);
            Some(paved_distance(road, &n))
        });
        near.chain(self.mouths_near(p, self.reach).map(|m| m.distance(p)))
            .fold(self.reach, f64::min)
    }

    /// Is this dry land by nature? A road that lies below sea level there has an
    /// underpass with pumps, not the sea.
    pub fn is_dug(&self, p: DVec2) -> bool {
        self.field.sample(p) >= 0.0 && self.harbours.earthworks(p, self.reach).next().is_none()
    }

    /// Final ground height at any position. A pure function of the position, so
    /// neighbouring chunks agree on their shared edge.
    pub fn height(&self, p: DVec2) -> f64 {
        let mut h = self.field.sample(p);
        let mut limits: Vec<(f64, Structure, f64, f64)> = Vec::new();
        // Pavements whose edge is too near for a slope: road, distance, height.
        let mut touching: Vec<(u32, f64, f64)> = Vec::new();
        // Level of the roads on the ground around, by nearness, for cities.
        let (mut levels, mut weights, mut nearest) = (0.0, 0.0, 0.0_f64);
        // Bridges right above: road and surface.
        let mut decks: Vec<(u32, f64)> = Vec::new();
        for &(r, i) in self.near(p) {
            let road = &self.roads[r as usize];
            let n = road.nearest_on(i as usize, p);
            let half_width = road.half_width(&n);
            let shoulder = road.between(&n, |s| s.shoulder(n.lateral));
            let flat = half_width + shoulder + FINE_REACH;
            if n.distance > flat + self.reach {
                continue;
            }
            let x = (n.distance - flat).max(0.0);
            let surface = road.surface(&n);
            // Who is nearer counts from the edge, and pavement comes first.
            let edge = n.distance - half_width;
            let rank = if edge > 0.0 {
                edge + USUAL_HALF_WIDTH
            } else {
                1e-3 * n.distance
            };
            if road.attrs(i as usize, self.attrs).bridge {
                let high = surface - DECK_CLEARANCE + CUT_SLOPE * x;
                limits.push((rank, Structure::Bridge, f64::NEG_INFINITY, high));
                if x == 0.0 {
                    decks.push((r, surface));
                }
            } else {
                let nearness = 1.0 - x / self.reach;
                levels += surface * nearness.powi(4);
                weights += nearness.powi(4);
                nearest = nearest.max(nearness);
                let target = surface - PAVEMENT_CLEARANCE - self.turns[r as usize][i as usize];
                // Only the part of the road that is beside this point: further
                // along, a steep road is much lower.
                if x == 0.0 && (road.drawn[0]..road.drawn[1]).contains(&(i as usize)) {
                    match touching.iter_mut().find(|t| t.0 == r) {
                        Some(t) if t.1 <= n.distance => {}
                        Some(t) => *t = (r, n.distance, target),
                        None => touching.push((r, n.distance, target)),
                    }
                }
                limits.push((
                    rank,
                    Structure::None,
                    target - x * (FILL_SLOPE + SLOPE_GROWTH * x),
                    target + x * (CUT_SLOPE + SLOPE_GROWTH * x),
                ));
            }
        }
        if weights > 0.0 {
            // Fully up to half the reach.
            let t = (2.0 * nearest).min(1.0);
            let share = self.city(p) * t * t * (3.0 - 2.0 * t);
            let level = levels / weights - PAVEMENT_CLEARANCE;
            h += (level - h).clamp(-MOST_LEVELLED, MOST_LEVELLED) * share;
        }
        for court in self.courts.near(p) {
            let (surface, distance) = court.nearest(p);
            let x = (distance - FINE_REACH).max(0.0);
            if x > self.reach {
                continue;
            }
            // On the forecourt it decides, around it the road comes first.
            let rank = if distance > 0.0 { distance + 7.5 } else { 0.0 };
            let target = surface - PAVEMENT_CLEARANCE;
            limits.push((
                rank,
                Structure::None,
                target - x * (FILL_SLOPE + SLOPE_GROWTH * x),
                target + x * (CUT_SLOPE + SLOPE_GROWTH * x),
            ));
        }
        let yards = self.harbours.earthworks(p, self.reach);
        for e in yards.chain(self.landmarks.earthworks(p, self.reach)) {
            limits.push((e.rank, Structure::None, e.low, e.high));
        }
        // The nearest road decides last. At equal distance (the end of a
        // bridge) solid ground wins over the deck.
        limits.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| (b.1 == Structure::Bridge).cmp(&(a.1 == Structure::Bridge)))
        });
        for (_, _, low, high) in limits {
            h = h.max(low).min(high);
        }
        let mut floor: Option<f64> = None;
        for m in self.mouths_near(p, 1.5 + FINE_REACH) {
            if m.distance(p) >= 1.5 + FINE_REACH {
                continue;
            }
            let low = m.floor(self.roads, p).min(m.lowest(p, FINE_REACH)) - MOUTH_CLEARANCE;
            if m.is_aloft(self.roads, self.attrs, p) {
                h = h.min(low - (DECK_CLEARANCE - MOUTH_CLEARANCE));
            } else {
                floor = Some(floor.map_or(low, |f| f.min(low)));
            }
        }
        let concrete = self.courts.near(p);
        let concrete = concrete.filter_map(|c| Some(c.lowest(p, FINE_REACH)? - PAVEMENT_CLEARANCE));
        // Another road may pass close to the mouth, but lower.
        h = touching
            .iter()
            .map(|t| t.2)
            .chain(concrete)
            .fold(floor.unwrap_or(h), f64::min);
        // The foot of a higher road must not come up through a low bridge.
        for (r, surface) in decks {
            let ends = touching.iter().any(|t| t.0 == r);
            if !ends && h > surface - PAVEMENT_CLEARANCE {
                h = surface - DECK_CLEARANCE;
            }
        }
        h.min(self.harbours.basin(p))
    }

    /// Where people live: 0 is wilderness, 1 the middle of a village.
    pub fn settled(&self, p: DVec2) -> f64 {
        self.mapped.settled(p)
    }

    /// How much of a dense city this is, from 0 to 1.
    pub fn city(&self, p: DVec2) -> f64 {
        self.mapped.city(p)
    }

    /// Can a pole stand beside road `own`, with its foot at `up`? No other road
    /// may lead through it, and none above may be lower than its top.
    pub fn has_room_for_pole(
        &self,
        own: usize,
        p: DVec2,
        up: f64,
        tall: f64,
        on_bridge: bool,
    ) -> bool {
        /// Half the thickness of the pole, and room around it.
        const BESIDE: f64 = 0.3;
        /// The arm and its light are wider than the pole.
        const BELOW_DECK: f64 = 3.0;
        const DECK: f64 = 1.5;
        let others = self.near(p).iter().filter(|n| n.0 as usize != own);
        let free = others.into_iter().all(|&(r, i)| {
            let road = &self.roads[r as usize];
            let n = road.nearest_on(i as usize, p);
            let edge =
                n.distance - road.half_width(&n) - road.between(&n, |s| s.shoulder(n.lateral));
            if edge > BELOW_DECK {
                return true;
            }
            let above = road.surface(&n) - up;
            // Roads far below are none of its business, and neither are those
            // well above it.
            above < -4.0 || above - DECK > tall || (above < 3.5 && edge > BESIDE)
        });
        // Nor may it stand on asphalt where a road gets wider at once, its own
        // included.
        let beside = || {
            self.near(p).iter().all(|&(r, i)| {
                let road = &self.roads[r as usize];
                let n = road.nearest_on(i as usize, p);
                let ends = [i as usize, i as usize + 1].map(|i| &road.stations[i]);
                let level = ends.iter().any(|s| (s.up - up).abs() < 4.5);
                let paved = ends.map(|s| s.half_width + s.paved(n.lateral));
                !level || n.distance >= paved[0].max(paved[1]) + 0.1
            })
        };
        // On the ground the caller has looked for mouths already.
        let mouths = || self.mouths_near(p, 1.0).any(|m| m.distance(p) < 0.6);
        free && beside() && !(on_bridge && mouths())
    }

    /// Direction to the nearest road within reach, and how far its pavement is.
    pub fn toward_road(&self, p: DVec2) -> Option<(DVec2, f64)> {
        let near = self.near(p).iter().map(|&(r, i)| {
            let road = &self.roads[r as usize];
            let n = road.nearest_on(i as usize, p);
            let s = road.at(n.interval, n.t);
            (s.pos - p, n.distance - s.half_width)
        });
        let (way, distance) = near.min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((way.normalize_or_zero(), distance))
    }

    /// Distance from the nearest road, forecourt, port or landmark, up to the
    /// reach.
    pub fn road_distance(&self, p: DVec2) -> f64 {
        let yard = self.harbours.distance(p).min(self.landmarks.distance(p));
        self.pavement_distance(p).min(yard)
    }

    /// Distance from the nearest ferry port, 0 on its yard.
    pub fn port_distance(&self, p: DVec2) -> f64 {
        self.harbours.distance(p)
    }

    /// See [`Landmarks::carries`].
    pub fn on_landmark_bridge(&self, p: DVec2) -> bool {
        self.landmarks.carries(p)
    }

    /// Distance from the paving around the nearest landmark, 0 on it.
    pub fn landmark_distance(&self, p: DVec2) -> f64 {
        self.landmarks.distance(p)
    }

    fn pavement_distance(&self, p: DVec2) -> f64 {
        let road = self.near(p).iter().map(|&(r, i)| {
            let road = &self.roads[r as usize];
            let n = road.nearest_on(i as usize, p);
            paved_distance(road, &n)
        });
        let mouths = self.mouths_near(p, self.reach).map(|m| m.distance(p));
        road.chain(mouths)
            .chain([self.courts.distance(p)])
            .fold(self.reach, f64::min)
    }

    /// Does this 8 m cell (island-wide index) need the fine grid?
    pub fn is_refined(&self, x: i64, y: i64) -> bool {
        let center = (DVec2::new(x as f64, y as f64) + 0.5) * BASE_SPACING;
        let half_diagonal = BASE_SPACING * std::f64::consts::FRAC_1_SQRT_2;
        // The ground in the middle of a yard is out of sight.
        let edge = self.harbours.rim_distance(center);
        self.pavement_distance(center).min(edge) < 2.6 + 2.0 * FINE_REACH + half_diagonal
    }

    pub fn tile(&self, id: ChunkId) -> TerrainTile {
        let origin = id.origin();
        let cells = BASE_CELLS as i64;
        let first = [i64::from(id.x) * cells, i64::from(id.y) * cells];
        let mut refined = RefinedMask::default();
        for y in -1..=cells {
            for x in -1..=cells {
                if self.is_refined(first[0] + x, first[1] + y) {
                    refined.set(x as i32, y as i32);
                }
            }
        }
        let count = BASE_VERTS * BASE_VERTS;
        let mut tile = TerrainTile {
            heights: Vec::with_capacity(count),
            normals: Vec::with_capacity(count),
            classes: Vec::with_capacity(count),
            refined,
            patches: Vec::new(),
        };
        let mut heights = Heights::new(self, origin);
        for y in 0..BASE_VERTS {
            for x in 0..BASE_VERTS {
                let p = origin + DVec2::new(x as f64, y as f64) * BASE_SPACING;
                let at = [x, y].map(|v| (v * FINE_PER_CELL) as i32);
                let (cx, cy) = (x as i32, y as i32);
                let fine = [(cx - 1, cy - 1), (cx, cy - 1), (cx - 1, cy), (cx, cy)]
                    .iter()
                    .any(|&(x, y)| tile.refined.get(x, y));
                let normal = heights.normal(at, if fine { 1 } else { FINE_PER_CELL as i32 });
                let height = heights.at(at);
                tile.heights.push(to_units(height));
                tile.classes.push(self.land_class_at(p, height, normal));
                tile.normals.push(normal);
            }
        }
        for y in 0..BASE_CELLS {
            for x in 0..BASE_CELLS {
                if !tile.refined.get(x as i32, y as i32) {
                    continue;
                }
                let at = |i: usize| {
                    let (fx, fy) = (i % FINE_VERTS, i / FINE_VERTS);
                    [x * FINE_PER_CELL + fx, y * FINE_PER_CELL + fy].map(|v| v as i32)
                };
                tile.patches.push(TerrainPatch {
                    cell: [x as u8, y as u8],
                    heights: std::array::from_fn(|i| to_units(heights.at(at(i)))),
                    normals: std::array::from_fn(|i| heights.normal(at(i), 1)),
                });
            }
        }
        tile
    }

    /// Mountains of a real region where nobody lives. Not all forest is drawn
    /// in the map source.
    fn is_wild(&self, p: DVec2) -> bool {
        !self.mapped.buildings.is_empty() && self.settled(p) < 0.1
    }

    /// Steeper ground than this is bare. Trees hold on to steep slopes, except
    /// where a road is cut into them.
    fn bare_slope(&self, p: DVec2) -> f64 {
        let forest = self.mapped.land(p) == Some(land::FOREST)
            || self.is_wild(p) && self.field.sample(p) > MOUNTAIN;
        if forest && self.road_distance(p) > ROAD_CUT {
            0.80
        } else {
            STEEP
        }
    }

    /// Is this the beach? Plains can be as low as one far inland.
    fn is_near_sea(&self, p: DVec2) -> bool {
        BEACH.iter().any(|&away| {
            (0..8).any(|i| {
                let turn = f64::from(i) * std::f64::consts::FRAC_PI_4;
                self.field.sample(p + DVec2::from_angle(turn) * away) < 0.0
            })
        })
    }

    /// No road, port or paving on this ground. A bridge above does not count.
    fn is_open(&self, p: DVec2) -> bool {
        let yard = self.harbours.distance(p).min(self.landmarks.distance(p));
        self.distance_below(p)
            .min(yard)
            .min(self.courts.distance(p))
            > BANK
    }

    /// Is the ground between the buildings here paved? Downtown nearly all of it
    /// is, at the edge of a city in patches.
    fn is_paved(&self, p: DVec2) -> bool {
        let city = self.city(p);
        city > 0.2 && value_noise(p / 47.0) < 0.2 + city
    }

    /// Guess from height, slope and noise. Real land use arrives with later data.
    pub fn land_class(&self, p: DVec2, normal: [i8; 2]) -> u8 {
        self.land_class_at(p, self.height(p), normal)
    }

    /// The same where the height is known already.
    pub fn land_class_at(&self, p: DVec2, h: f64, normal: [i8; 2]) -> u8 {
        let steep = f64::from(normal[0]).hypot(f64::from(normal[1])) / 127.0;
        let patchy = value_noise(p / 90.0) + 0.5 * value_noise(p / 31.0);
        if h < -0.3 {
            land::SEA_FLOOR
        } else if steep < WATER_SLOPE && self.mapped.land(p) == Some(land::WATER) && self.is_open(p)
        {
            land::WATER
        } else if h < 1.8 + patchy && self.is_near_sea(p) {
            land::SAND
        } else if self.road_distance(p) < 2.0 {
            if self.is_paved(p) {
                land::PAVED
            } else {
                land::VERGE
            }
        } else if steep > STEEP && steep > self.bare_slope(p) {
            land::ROCK
        } else if let Some(class) = self.mapped.land(p) {
            match class {
                land::PAVED if !self.is_paved(p) => land::GRASS,
                // Too steep for it: a bank.
                land::WATER => land::GRASS,
                _ => class,
            }
        } else if self.is_paved(p) {
            land::PAVED
        } else if h > MOUNTAIN && self.is_wild(p) {
            land::FOREST
        } else if h < 35.0 && steep < 0.08 && patchy > 0.65 {
            land::FARMLAND
        } else if patchy > 0.62 || steep > 0.35 {
            land::FOREST
        } else {
            land::GRASS
        }
    }
}

/// Heights in and around one chunk, each worked out once: most are asked for
/// again for the slopes beside them.
struct Heights<'a> {
    ground: &'a Ground<'a>,
    origin: DVec2,
    /// Not a number where nobody asked yet.
    known: Vec<f64>,
}

impl<'a> Heights<'a> {
    /// Slopes at the border reach one coarse cell into the next chunk.
    const AROUND: i32 = FINE_PER_CELL as i32;
    const SIDE: i32 = (BASE_CELLS * FINE_PER_CELL) as i32 + 1 + 2 * Self::AROUND;

    fn new(ground: &'a Ground<'a>, origin: DVec2) -> Self {
        Self {
            ground,
            origin,
            known: vec![f64::NAN; (Self::SIDE * Self::SIDE) as usize],
        }
    }

    /// `at` counts fine steps from the south-west corner. Such places have no
    /// rounding error, so it does not matter from which chunk one looks.
    fn at(&mut self, [x, y]: [i32; 2]) -> f64 {
        let place = (y + Self::AROUND) * Self::SIDE + x + Self::AROUND;
        let known = &mut self.known[place as usize];
        if known.is_nan() {
            let p = self.origin + DVec2::new(f64::from(x), f64::from(y)) * FINE_SPACING;
            *known = self.ground.height(p);
        }
        *known
    }

    /// From the slope between the places `step` fine steps on either side.
    fn normal(&mut self, [x, y]: [i32; 2], step: i32) -> [i8; 2] {
        let wide = 2.0 * f64::from(step) * FINE_SPACING;
        let e = (self.at([x + step, y]) - self.at([x - step, y])) / wide;
        let n = (self.at([x, y + step]) - self.at([x, y - step])) / wide;
        let length = (1.0 + e * e + n * n).sqrt();
        pack_normal(-e / length, -n / length)
    }
}

/// Repeatable pseudo-random value in 0..1 for a lattice point.
pub fn hash01(x: i64, y: i64, salt: u64) -> f64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ salt.wrapping_mul(0x1656_67B1_9E37_79F9);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((h ^ (h >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// Smooth noise in 0..1 with features about one unit wide.
pub fn value_noise(p: DVec2) -> f64 {
    let cell = p.floor();
    let f = p - cell;
    let f = f * f * (3.0 - 2.0 * f);
    let (x, y) = (cell.x as i64, cell.y as i64);
    let south = hash01(x, y, 1) * (1.0 - f.x) + hash01(x + 1, y, 1) * f.x;
    let north = hash01(x, y + 1, 1) * (1.0 - f.x) + hash01(x + 1, y + 1, 1) * f.x;
    south * (1.0 - f.y) + north * f.y
}
