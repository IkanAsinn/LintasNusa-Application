//! Buildings and land use drawn in the map source.
//!
//! Where a region has mapped buildings, they decide where people live. The
//! synthetic samples have none and fall back to noise.

use crate::osm::{OsmData, Tags, Way};
use crate::terrain::value_noise;
use geo::{LatLon, Mercator};
use glam::DVec2;
use map_format::land;
use std::collections::BTreeMap;

const DENSITY_CELL: f64 = 64.0;
/// Buildings in three by three density cells in the middle of a village.
const VILLAGE: f64 = 45.0;
const LAND_CELL: f64 = 256.0;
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
}

struct Area {
    class: u8,
    /// Corners of the rectangle around it.
    extent: [DVec2; 2],
    outline: Vec<DVec2>,
    holes: Vec<Vec<DVec2>>,
}

#[derive(Default)]
pub struct Mapped {
    pub buildings: Vec<Footprint>,
    density: BTreeMap<(i32, i32), u32>,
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
        mapped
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

    /// Land class of the mapped area here. A later one lies on top.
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
    Some(match tag("landuse")? {
        "forest" | "orchard" => land::FOREST,
        "farmland" | "farmyard" | "plant_nursery" => land::FARMLAND,
        "residential" | "industrial" | "commercial" | "retail" | "grass" | "meadow"
        | "cemetery" => land::GRASS,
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
        };
        best = Some((wide * deep, found));
    }
    best.map(|b| b.1)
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
