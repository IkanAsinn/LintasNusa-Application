//! Buildings and land use drawn in the map source.
//!
//! Where a region has mapped buildings, they decide where people live. The
//! synthetic samples have none and fall back to noise.

use crate::osm::{OsmData, Tags, Way};
use crate::terrain::value_noise;
use geo::{LatLon, Mercator};
use glam::DVec2;
use map_format::land;
use std::collections::{BTreeMap, HashSet};

const DENSITY_CELL: f64 = 64.0;
/// Buildings in three by three density cells in the middle of a village.
const VILLAGE: f64 = 45.0;
const LAND_CELL: f64 = 256.0;
/// Share of the ground under buildings where a dense city begins, and where it
/// is one in every respect. Villages along a road stay below.
const CITY: [f64; 2] = [0.10, 0.22];
/// Towers stand far apart. Above two storeys, more floors count like more
/// ground, up to so many times.
const MOST_FLOORS: f64 = 8.0;
/// An interchange or a park with a city all around is part of it: cells on each
/// side that are looked at.
const AROUND: i32 = 2;
/// Smaller than this is a shed, a tank or a mistake.
const SMALLEST: f64 = 16.0;

/// The smallest rectangle around a mapped building.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    /// The way in OSM, or the relation, which is negative. Guesses about the building depend on it, and so stay
    /// the same whatever else is in the file.
    pub id: i64,
    pub at: DVec2,
    /// Unit vector along the long side.
    pub along: DVec2,
    pub long: f64,
    pub short: f64,
    /// Storeys, if the source knows.
    pub levels: Option<u8>,
    /// Share of the rectangle that the outline covers.
    pub fill: f32,
    /// If it is a tall building, or could be one.
    pub tall: Option<Tall>,
    pub trade: Trade,
}

/// What goes on in a building, for the looks of large low ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trade {
    #[default]
    Unknown,
    Shops,
    Works,
    /// Schools, offices, hospitals and the like.
    Rooms,
    /// Nothing that a box would look like: a stadium, a mosque, a roof.
    Special,
}

impl Trade {
    fn read(tags: &Tags) -> Self {
        let tag = |key: &str| tags.get(key).map(String::as_str);
        if tag("amenity") == Some("place_of_worship")
            || matches!(tag("leisure"), Some("stadium" | "sports_centre"))
        {
            return Self::Special;
        }
        match tag("building") {
            Some("industrial" | "warehouse" | "factory" | "manufacture" | "hangar" | "works") => {
                Self::Works
            }
            Some("retail" | "mall" | "supermarket" | "market" | "commercial" | "shop") => {
                Self::Shops
            }
            Some(
                "office" | "school" | "university" | "college" | "hospital" | "public" | "civic"
                | "government" | "hotel" | "apartments" | "dormitory" | "residential",
            ) => Self::Rooms,
            Some(
                "roof" | "mosque" | "church" | "temple" | "cathedral" | "stadium" | "grandstand"
                | "greenhouse" | "construction" | "ruins" | "carport" | "storage_tank" | "silo"
                | "bridge" | "farm_auxiliary" | "shrine" | "monument",
            ) => Self::Special,
            _ if tag("shop").is_some() || tag("amenity") == Some("marketplace") => Self::Shops,
            _ if tag("man_made").is_some() => Self::Special,
            _ if tag("amenity").is_some() || tag("office").is_some() => Self::Rooms,
            _ => Self::Unknown,
        }
    }
}

/// A building of about five storeys or more, by the tags of the source. With
/// neither height nor storeys it only is of a kind that often is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tall {
    pub usage: Usage,
    /// Metres above the ground, where the source has them.
    pub height: Option<f32>,
    pub levels: Option<f32>,
}

/// What a tall building is for. It decides the looks, which are made up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    Office,
    Public,
    Hotel,
    Homes,
    Unknown,
}

/// From here on a building is a tower.
const TALL_LEVELS: f32 = 5.0;
const TALL_HEIGHT: f32 = 18.0;
/// Nothing in Indonesia is higher than this. More is a mistake in the source.
const HIGHEST: f32 = 400.0;
/// Nor does any have more storeys.
const MOST_LEVELS: f32 = 90.0;
/// From floor to floor in a building that exists. Heights outside of this do not
/// go with their number of storeys: a height in feet, or a mistake.
const STOREY: [f32; 2] = [2.2, 7.5];

impl Tall {
    /// Does the source say that it is tall?
    pub fn is_known(&self) -> bool {
        self.height.is_some() || self.levels.is_some()
    }

    pub fn read(tags: &Tags) -> Option<Self> {
        let number = |key: &str| {
            let text = tags.get(key)?.trim();
            let text = text.strip_suffix('m').unwrap_or(text).trim_end();
            text.replace(',', ".").parse().ok()
        };
        let levels = number("building:levels").filter(|l: &f32| (1.0..=MOST_LEVELS).contains(l));
        let height = number("height").filter(|h: &f32| (2.0..=HIGHEST).contains(h));
        let height = match (height, levels) {
            (Some(h), Some(l)) if !(STOREY[0]..=STOREY[1]).contains(&(h / l)) => None,
            _ => height,
        };
        // Whoever wrote something there did not mean that it is unknown.
        if !tags.contains_key("building:levels") && !tags.contains_key("height") {
            let kind = tags.get("building")?.as_str();
            let often = ["office", "commercial", "hotel", "apartments", "condominium"];
            return often.contains(&kind).then_some(Self {
                usage: usage(tags)?,
                height: None,
                levels: None,
            });
        }
        // The number of storeys says more than a height that includes a spire.
        let is_tall = levels.map_or(height >= Some(TALL_HEIGHT), |l| l >= TALL_LEVELS);
        if !is_tall {
            return None;
        }
        Some(Self {
            usage: usage(tags)?,
            height,
            levels,
        })
    }
}

/// Nothing for buildings that are high in another way than a tower is.
fn usage(tags: &Tags) -> Option<Usage> {
    let tag = |key: &str| tags.get(key).map(String::as_str);
    if matches!(tag("tourism"), Some("hotel" | "hostel" | "apartment")) {
        return Some(Usage::Hotel);
    }
    Some(match tag("building")? {
        "office" | "commercial" | "retail" | "bank" | "mixed_use" | "mall" => Usage::Office,
        "hotel" => Usage::Hotel,
        "apartments" | "residential" | "dormitory" | "condominium" => Usage::Homes,
        "hospital" | "university" | "college" | "school" | "government" | "public" | "civic" => {
            Usage::Public
        }
        "yes" | "building" if tag("amenity") == Some("place_of_worship") => return None,
        "yes" | "building" => {
            if tag("office").is_some() || tag("shop").is_some() {
                Usage::Office
            } else if tag("amenity").is_some() {
                Usage::Public
            } else {
                Usage::Unknown
            }
        }
        _ => return None,
    })
}

/// Size of the squares that tell where a city has open ground.
const YARD_CELL: f64 = 14.0;

struct Area {
    class: u8,
    /// Corners of the rectangle around it.
    extent: [DVec2; 2],
    outline: Vec<DVec2>,
    holes: Vec<Vec<DVec2>>,
}

/// Share of the ground under buildings, by [`LAND_CELL`], see [`CITY`].
#[derive(Default)]
pub struct BuiltUp(BTreeMap<(i32, i32), f64>);

impl BuiltUp {
    pub fn measure(buildings: &[Footprint]) -> Self {
        let mut own: BTreeMap<(i32, i32), f64> = BTreeMap::new();
        for f in buildings {
            // Large ones reach into the cells around them.
            let tall = f.tall.and_then(|t| t.levels.or(t.height.map(|h| h / 3.6)));
            let floors = tall.map_or(f.levels.map_or(1.0, f64::from), f64::from);
            let floors = (floors / 2.0).clamp(1.0, MOST_FLOORS);
            let area = f.long * f.short * f64::from(f.fill) * floors;
            let steps = (f.long / 40.0).ceil().clamp(1.0, 12.0);
            for i in 0..steps as i32 {
                let away = ((f64::from(i) + 0.5) / steps - 0.5) * f.long;
                let at = cell(f.at + f.along * away, LAND_CELL);
                *own.entry(at).or_default() += area / steps / (LAND_CELL * LAND_CELL);
            }
        }
        let mut built_up = own.clone();
        let near = || (-AROUND..=AROUND).flat_map(|y| (-AROUND..=AROUND).map(move |x| (x, y)));
        for &(x, y) in own.keys() {
            for (dx, dy) in near() {
                let at = (x + dx, y + dy);
                built_up.entry(at).or_insert_with(|| {
                    let share = |(dx, dy)| own.get(&(at.0 + dx, at.1 + dy)).copied();
                    // One block of flats is no city.
                    let all = near().map(|d| share(d).unwrap_or(0.0).min(0.4));
                    let mean = all.sum::<f64>() / f64::from((2 * AROUND + 1).pow(2));
                    share((0, 0)).unwrap_or(0.0).max(mean)
                });
            }
        }
        Self(built_up)
    }

    /// How much of a dense city this is: 0 in the countryside, 1 downtown.
    pub fn city(&self, p: DVec2) -> f64 {
        if self.0.is_empty() {
            return 0.0;
        }
        let q = p / LAND_CELL - 0.5;
        let (x, y) = cell(q, 1.0);
        let t = q - q.floor();
        let share = |dx: i32, dy: i32| {
            let share = self.0.get(&(x + dx, y + dy)).copied();
            share.unwrap_or(0.0)
        };
        let south = share(0, 0) * (1.0 - t.x) + share(1, 0) * t.x;
        let north = share(0, 1) * (1.0 - t.x) + share(1, 1) * t.x;
        let share = south * (1.0 - t.y) + north * t.y;
        ((share - CITY[0]) / (CITY[1] - CITY[0])).clamp(0.0, 1.0)
    }

    /// All squares of this size, counted from the origin, in which there may be
    /// a dense city.
    pub fn squares(&self, size: f64) -> Vec<[i64; 2]> {
        let dense = self.0.iter().filter(|c| *c.1 > CITY[0]);
        let mut found = std::collections::BTreeSet::new();
        for (&(x, y), _) in dense {
            // Heights and shares are blended with those of the next cell.
            let reach = [-1.0, 2.0].map(|d| {
                let p = (DVec2::new(f64::from(x), f64::from(y)) + d) * LAND_CELL;
                (p / size).floor()
            });
            for y in reach[0].y as i64..=reach[1].y as i64 {
                found.extend((reach[0].x as i64..=reach[1].x as i64).map(|x| [x, y]));
            }
        }
        found.into_iter().collect()
    }

    #[cfg(test)]
    pub fn everywhere(min: DVec2, max: DVec2) -> Self {
        let (low, high) = (cell(min, LAND_CELL), cell(max, LAND_CELL));
        let cells = (low.1..=high.1).flat_map(|y| (low.0..=high.0).map(move |x| ((x, y), 1.0)));
        Self(cells.collect())
    }
}

#[derive(Default)]
pub struct Mapped {
    pub buildings: Vec<Footprint>,
    density: BTreeMap<(i32, i32), u32>,
    built_up: BuiltUp,
    /// Squares of [`YARD_CELL`] in a city with a building in them.
    built: HashSet<(i32, i32)>,
    areas: Vec<Area>,
    /// Lines with a guard rail.
    pub guard_rails: Vec<Vec<DVec2>>,
    /// Areas made of several lines: used, and skipped because the file lacks a
    /// part of the outline.
    pub relations: [usize; 2],
    /// Areas by place, in the order of the source.
    index: BTreeMap<(i32, i32), Vec<u32>>,
}

impl Mapped {
    /// Takes the buildings out of `osm`: two lists of all of them would be large.
    pub fn read(osm: &mut OsmData, projection: &Mercator) -> Self {
        let buildings = std::mem::take(&mut osm.buildings);
        let osm = &*osm;
        let mut mapped = Self::default();
        let line = |nodes: &[i64]| -> Vec<DVec2> {
            let nodes = nodes.iter().filter_map(|id| osm.nodes.get(id));
            nodes.map(|&p| projection.forward(p)).collect()
        };
        // Large areas first: what is drawn in them lies on top.
        let by_id: BTreeMap<i64, &Way> = osm.ways.iter().map(|w| (w.id, w)).collect();
        let mut courtyards = Vec::new();
        for relation in &osm.relations {
            let building = is_building(&relation.tags);
            let class = land_of(&relation.tags).filter(|_| !building);
            if !building && class.is_none() {
                continue;
            }
            let rings = |inner: bool| {
                let members = relation.members.iter().filter(|m| m.1 == inner);
                join_rings(members.map(|m| by_id.get(&m.0).map(|w| &w.nodes[..])))
            };
            let (outer, whole) = rings(false);
            let (inner, _) = rings(true);
            if !whole {
                mapped.relations[1] += 1;
                continue;
            }
            mapped.relations[0] += 1;
            let holes: Vec<Vec<DVec2>> = inner.iter().map(|r| line(&r[1..])).collect();
            for ring in outer {
                let outline = line(&ring[1..]);
                match class {
                    Some(class) => mapped.add_area(class, outline, holes.clone()),
                    // Ids of ways and relations have nothing to do with each other.
                    None => {
                        let found = footprint(-relation.id, &relation.tags, &outline);
                        courtyards.extend(found);
                    }
                }
            }
        }
        mapped.buildings = buildings;
        mapped.buildings.extend(courtyards);
        for way in &osm.ways {
            if way.tag("barrier") == Some("guard_rail") {
                mapped.guard_rails.push(line(&way.nodes));
                continue;
            }
            let closed = way.nodes.len() > 3 && way.nodes.first() == way.nodes.last();
            if !closed {
                continue;
            }
            let outline = || line(&way.nodes[1..]);
            if is_building(&way.tags) {
                let found = footprint(way.id, &way.tags, &outline());
                mapped.buildings.extend(found);
            } else if let Some(class) = land_of(&way.tags) {
                mapped.add_area(class, outline(), Vec::new());
            }
        }
        // Who comes first takes the room, wherever the building was read. Some
        // are in both lists, as part of an area.
        mapped.buildings.sort_by_key(|f| f.id);
        mapped.buildings.dedup_by_key(|f| f.id);
        for f in &mapped.buildings {
            *mapped.density.entry(cell(f.at, DENSITY_CELL)).or_default() += 1;
        }
        mapped.built_up = BuiltUp::measure(&mapped.buildings);
        for f in &mapped.buildings {
            if mapped.built_up.city(f.at) <= 0.0 {
                continue;
            }
            let steps = |length: f64| (length / YARD_CELL).ceil().max(1.0) as i32;
            let (along, across) = (steps(f.long), steps(f.short));
            for i in 0..=along {
                for k in 0..=across {
                    let x = (f64::from(i) / f64::from(along) - 0.5) * f.long;
                    let y = (f64::from(k) / f64::from(across) - 0.5) * f.short;
                    let p = f.at + f.along * x + f.along.perp() * y;
                    mapped.built.insert(cell(p, YARD_CELL));
                }
            }
        }
        mapped
    }

    /// How much of a dense city this is: 0 in the countryside, 1 downtown.
    pub fn city(&self, p: DVec2) -> f64 {
        self.built_up.city(p)
    }

    /// Has the source no building here and in the squares around? Only for
    /// places in a city.
    pub fn is_open(&self, p: DVec2) -> bool {
        let (x, y) = cell(p, YARD_CELL);
        let mut around = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)));
        !around.any(|c| self.built.contains(&c))
    }

    fn add_area(&mut self, class: u8, outline: Vec<DVec2>, holes: Vec<Vec<DVec2>>) {
        let far = DVec2::splat(f64::INFINITY);
        let low = outline.iter().copied().fold(far, DVec2::min);
        let high = outline.iter().copied().fold(-far, DVec2::max);
        let extent = [low, high];
        let (low, high) = (cell(low, LAND_CELL), cell(high, LAND_CELL));
        let index = self.areas.len() as u32;
        for y in low.1..=high.1 {
            for x in low.0..=high.0 {
                self.index.entry((x, y)).or_default().push(index);
            }
        }
        self.areas.push(Area {
            class,
            extent,
            outline,
            holes,
        });
    }

    /// Land class of the mapped area here. A later one lies on top. Where the
    /// source has houses, shops or factories it is [`land::PAVED`], whether that
    /// is a city or a village.
    pub fn land(&self, p: DVec2) -> Option<u8> {
        let list = self.index.get(&cell(p, LAND_CELL))?;
        let mut areas = list.iter().rev().map(|&i| &self.areas[i as usize]);
        let inside = |a: &&Area| {
            p.clamp(a.extent[0], a.extent[1]) == p
                && contains(&a.outline, p)
                && !a.holes.iter().any(|hole| contains(hole, p))
        };
        areas.find(inside).map(|a| a.class)
    }

    /// Where people live: 0 is wilderness, 1 the middle of a village.
    pub fn settled(&self, p: DVec2) -> f64 {
        if self.buildings.is_empty() {
            let noise = value_noise(p / 620.0 + DVec2::splat(37.5));
            return ((noise - 0.46) / 0.22).clamp(0.0, 1.0);
        }
        // Cells count less the further away their middle is.
        let (x, y) = cell(p, DENSITY_CELL);
        let mut count = 0.0;
        for cy in y - 2..=y + 2 {
            for cx in x - 2..=x + 2 {
                let Some(&n) = self.density.get(&(cx, cy)) else {
                    continue;
                };
                let middle = (DVec2::new(f64::from(cx), f64::from(cy)) + 0.5) * DENSITY_CELL;
                let away = middle.distance(p) / (2.0 * DENSITY_CELL);
                count += f64::from(n) * (1.5 - 1.5 * away).clamp(0.0, 1.0);
            }
        }
        (count / VILLAGE).min(1.0)
    }
}

fn is_building(tags: &Tags) -> bool {
    tags.get("building")
        .is_some_and(|b| !["no", "roof", "bridge", "construction"].contains(&b.as_str()))
}

/// `outline` has the corners in the plane, each once. Nothing for a building
/// that is too small.
fn footprint(id: i64, tags: &Tags, outline: &[DVec2]) -> Option<Footprint> {
    let mut f = smallest_rectangle(outline)?;
    f.id = id;
    f.levels = tags.get("building:levels").and_then(|l| l.parse().ok());
    f.tall = Tall::read(tags);
    f.trade = Trade::read(tags);
    (f.long * f.short >= SMALLEST).then_some(f)
}

/// Is this a building and nothing else? Then its way is not needed once its
/// footprint is known, for which see [`Mapped::read`]. The inner result is
/// empty for a building that is too small.
pub fn only_a_building(
    way: &Way,
    places: &[LatLon],
    projection: &Mercator,
) -> Option<Option<Footprint>> {
    const OTHER_USES: [&str; 5] = ["highway", "barrier", "amenity", "natural", "landuse"];
    let closed = way.nodes.len() > 3 && way.nodes.first() == way.nodes.last();
    if !closed || !is_building(&way.tags) || OTHER_USES.iter().any(|k| way.tags.contains_key(k)) {
        return None;
    }
    let outline = places[1..].iter().map(|&p| projection.forward(p));
    Some(footprint(way.id, &way.tags, &outline.collect::<Vec<_>>()))
}

fn cell(p: DVec2, size: f64) -> (i32, i32) {
    let c = (p / size).floor();
    (c.x as i32, c.y as i32)
}

/// Joins lines that share their ends to closed rings. False if some do not
/// close, or are not in the file.
fn join_rings<'a>(lines: impl Iterator<Item = Option<&'a [i64]>>) -> (Vec<Vec<i64>>, bool) {
    let all: Vec<Option<&[i64]>> = lines.collect();
    let mut whole = all.iter().all(Option::is_some);
    let mut left: Vec<Vec<i64>> = all.into_iter().flatten().map(<[i64]>::to_vec).collect();
    left.retain(|l| l.len() > 1);
    let mut rings = Vec::new();
    while let Some(mut ring) = left.pop() {
        while ring.first() != ring.last() {
            let end = ring.last().copied();
            let next = left
                .iter()
                .position(|l| l.first().copied() == end || l.last().copied() == end);
            let Some(next) = next else { break };
            let mut line = left.swap_remove(next);
            if line.first().copied() != end {
                line.reverse();
            }
            ring.extend(&line[1..]);
        }
        if ring.first() == ring.last() && ring.len() > 3 {
            rings.push(ring);
        } else {
            whole = false;
        }
    }
    (rings, whole)
}

fn land_of(tags: &Tags) -> Option<u8> {
    let tag = |key: &str| tags.get(key).map(String::as_str);
    if let Some(natural) = tag("natural") {
        return Some(match natural {
            "wood" => land::FOREST,
            "grassland" | "scrub" | "heath" => land::GRASS,
            "sand" | "beach" => land::SAND,
            "bare_rock" => land::ROCK,
            _ => return None,
        });
    }
    if let Some("park" | "garden" | "golf_course" | "pitch" | "nature_reserve") = tag("leisure") {
        return Some(land::GRASS);
    }
    Some(match tag("landuse")? {
        "forest" | "orchard" => land::FOREST,
        "farmland" | "farmyard" | "plant_nursery" => land::FARMLAND,
        "residential" | "industrial" | "commercial" | "retail" => land::PAVED,
        "grass" | "meadow" | "cemetery" | "recreation_ground" | "village_green" => land::GRASS,
        "quarry" => land::ROCK,
        _ => return None,
    })
}

fn contains(outline: &[DVec2], p: DVec2) -> bool {
    let mut inside = false;
    for (i, a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// One side of it always lies along a side of the outline (for the convex
/// outlines nearly all buildings have).
fn smallest_rectangle(outline: &[DVec2]) -> Option<Footprint> {
    let mut best: Option<(f64, Footprint)> = None;
    for (i, a) in outline.iter().enumerate() {
        let side = outline[(i + 1) % outline.len()] - *a;
        if side.length() < 0.3 {
            continue;
        }
        let u = side.normalize();
        let v = u.perp();
        let reach = |axis: DVec2| {
            let all = outline.iter().map(|p| (*p - *a).dot(axis));
            all.fold([f64::INFINITY, f64::NEG_INFINITY], |[l, h], d| {
                [l.min(d), h.max(d)]
            })
        };
        let ([u0, u1], [v0, v1]) = (reach(u), reach(v));
        let (wide, deep) = (u1 - u0, v1 - v0);
        if best.is_some_and(|b| b.0 <= wide * deep) {
            continue;
        }
        let along = if wide >= deep { u } else { v };
        let found = Footprint {
            id: 0,
            at: *a + u * (u0 + u1) / 2.0 + v * (v0 + v1) / 2.0,
            along,
            long: wide.max(deep),
            short: wide.min(deep),
            levels: None,
            fill: 1.0,
            tall: None,
            trade: Trade::Unknown,
        };
        best = Some((wide * deep, found));
    }
    let (around, mut found) = best?;
    let ends = outline.iter().zip(outline.iter().cycle().skip(1));
    let twice: f64 = ends
        .map(|(a, b)| (*a - outline[0]).perp_dot(*b - outline[0]))
        .sum();
    found.fill = (twice.abs() / 2.0 / around.max(1e-9)).clamp(0.05, 1.0) as f32;
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_building_keeps_its_place_size_and_direction() {
        let along = DVec2::from_angle(0.4);
        let corner = |x: f64, y: f64| DVec2::new(400.0, 90.0) + along * x + along.perp() * y;
        // An L of 12 by 8 m.
        let outline = [
            corner(-6.0, -4.0),
            corner(6.0, -4.0),
            corner(6.0, 0.0),
            corner(1.0, 0.0),
            corner(1.0, 4.0),
            corner(-6.0, 4.0),
        ];
        let f = smallest_rectangle(&outline).unwrap();
        assert!(f.at.distance(DVec2::new(400.0, 90.0)) < 1e-9);
        assert!((f.long - 12.0).abs() < 1e-9 && (f.short - 8.0).abs() < 1e-9);
        assert!(f.along.dot(along).abs() > 1.0 - 1e-12);
        assert!((f.fill - 76.0 / 96.0).abs() < 1e-6);
    }

    #[test]
    fn tall_buildings_are_known_by_storeys_or_height() {
        let read = |list: &[(&str, &str)]| {
            let tags = list.iter().map(|(k, v)| (k.to_string(), v.to_string()));
            Tall::read(&tags.collect())
        };
        let office = read(&[("building", "office"), ("building:levels", "32")]).unwrap();
        assert_eq!((office.usage, office.height), (Usage::Office, None));
        let hotel = [
            ("building", "yes"),
            ("tourism", "hotel"),
            ("height", "91,5 m"),
        ];
        let hotel = read(&hotel).unwrap();
        assert_eq!((hotel.usage, hotel.height), (Usage::Hotel, Some(91.5)));
        // A house, a minaret, and buildings that nothing is known of.
        assert_eq!(read(&[("building", "yes"), ("building:levels", "4")]), None);
        assert_eq!(read(&[("building", "yes")]), None);
        assert_eq!(read(&[("building", "house")]), None);
        // An office without any number may be tall, unless it says it is low.
        assert!(!read(&[("building", "office")]).unwrap().is_known());
        assert_eq!(
            read(&[("building", "office"), ("building:levels", "2")]),
            None
        );
        // A slip of the keyboard, and a height in feet.
        assert_eq!(
            read(&[("building", "office"), ("building:levels", "123")]),
            None
        );
        assert_eq!(read(&[("building", "mosque"), ("height", "60")]), None);
        let feet = [
            ("building", "yes"),
            ("building:levels", "10"),
            ("height", "130"),
        ];
        assert_eq!(read(&feet).unwrap().height, None);
    }

    #[test]
    fn a_city_is_where_buildings_cover_the_ground() {
        let mut m = Mapped::default();
        assert_eq!(m.city(DVec2::ZERO), 0.0);
        let mut add = |step: i32, size: f64, east: f64| {
            for i in 0..1024 / step * (1024 / step) {
                let at = DVec2::new(
                    f64::from(i % (1024 / step) * step),
                    f64::from(i / (1024 / step) * step),
                );
                let side = |x: f64, y: f64| at + DVec2::new(east + x, y);
                let outline = [
                    side(0.0, 0.0),
                    side(size, 0.0),
                    side(size, size),
                    side(0.0, size),
                ];
                m.buildings.extend(smallest_rectangle(&outline));
            }
        };
        // A quarter of the ground, and a village with a twenty-fifth of it.
        add(64, 32.0, 0.0);
        add(64, 12.8, 5000.0);
        m.built_up = BuiltUp::measure(&m.buildings);
        assert_eq!(m.city(DVec2::splat(512.0)), 1.0);
        assert_eq!(m.city(DVec2::new(5512.0, 512.0)), 0.0);
    }

    #[test]
    fn villages_are_where_the_buildings_are() {
        let mut m = Mapped::default();
        for i in 0..60 {
            let at = DVec2::new(f64::from(i % 10) * 18.0, f64::from(i / 10) * 18.0);
            *m.density.entry(cell(at, DENSITY_CELL)).or_default() += 1;
            m.buildings.push(Footprint {
                id: 0,
                at,
                along: DVec2::X,
                long: 10.0,
                short: 8.0,
                levels: None,
                fill: 1.0,
                tall: None,
                trade: Trade::Unknown,
            });
        }
        assert!(m.settled(DVec2::new(80.0, 50.0)) > 0.8);
        assert_eq!(m.settled(DVec2::new(900.0, 50.0)), 0.0);
    }

    #[test]
    fn areas_give_the_land_class() {
        let mut m = Mapped::default();
        let square = |low: f64, high: f64| {
            vec![
                DVec2::new(low, low),
                DVec2::new(high, low),
                DVec2::new(high, high),
                DVec2::new(low, high),
            ]
        };
        let hole = square(400.0, 450.0);
        m.add_area(land::FARMLAND, square(0.0, 600.0), vec![hole]);
        m.add_area(land::FOREST, square(200.0, 300.0), Vec::new());
        assert_eq!(m.land(DVec2::splat(100.0)), Some(land::FARMLAND));
        assert_eq!(m.land(DVec2::splat(250.0)), Some(land::FOREST));
        assert_eq!(m.land(DVec2::splat(420.0)), None);
        assert_eq!(m.land(DVec2::splat(700.0)), None);
    }

    #[test]
    fn lines_join_to_rings() {
        let lines: [&[i64]; 4] = [&[1, 2, 3], &[5, 4, 3], &[5, 1], &[7, 8, 9, 7]];
        let (mut rings, whole) = join_rings(lines.into_iter().map(Some));
        rings.sort_by_key(Vec::len);
        assert!(whole && rings.len() == 2);
        assert_eq!((rings[0].len(), rings[1].len()), (4, 6));
        assert!(!join_rings([Some(lines[0]), Some(lines[1])].into_iter()).1);
        assert!(!join_rings([Some(lines[3]), None].into_iter()).1);
    }
}
