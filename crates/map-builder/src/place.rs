//! Finds things by place, so that a build does not get slower per kilometre
//! the longer its region is.

use crate::road::{Nearest, Road};
use glam::DVec2;
use std::collections::{BTreeMap, BTreeSet};

const CELL: f64 = 64.0;

/// Numbers of things by the squares of the map that they may matter in.
#[derive(Default)]
pub struct Index(BTreeMap<(i32, i32), Vec<u32>>);

impl Index {
    fn cell(p: DVec2) -> (i32, i32) {
        let c = (p / CELL).floor();
        (c.x as i32, c.y as i32)
    }

    /// Enters a thing for every place in a rectangle.
    pub fn add(&mut self, thing: usize, [low, high]: [DVec2; 2]) {
        let (low, high) = (Self::cell(low), Self::cell(high));
        for y in low.1..=high.1 {
            for x in low.0..=high.0 {
                let list = self.0.entry((x, y)).or_default();
                if list.last() != Some(&(thing as u32)) {
                    list.push(thing as u32);
                }
            }
        }
    }

    /// Everything that may matter here, in the order in which it was added.
    pub fn at(&self, p: DVec2) -> impl Iterator<Item = usize> + '_ {
        let list = self.0.get(&Self::cell(p));
        list.into_iter().flatten().map(|&i| i as usize)
    }

    /// Everything that may matter in a rectangle.
    pub fn within(&self, low: DVec2, high: DVec2) -> BTreeSet<usize> {
        let (low, high) = (Self::cell(low), Self::cell(high));
        let rows = (low.1..=high.1).flat_map(|y| (low.0..=high.0).map(move |x| (x, y)));
        let lists = rows.filter_map(|c| self.0.get(&c));
        lists.flatten().map(|&i| i as usize).collect()
    }
}

/// The rectangles around the drawn part of all roads.
pub struct Extents(Vec<[DVec2; 2]>);

impl Extents {
    pub fn new(roads: &[Road]) -> Self {
        let around = |road: &Road| {
            let drawn = &road.stations[road.drawn[0]..=road.drawn[1]];
            let far = DVec2::splat(f64::INFINITY);
            drawn.iter().fold([far, -far], |[low, high], s| {
                [low.min(s.pos), high.max(s.pos)]
            })
        };
        Self(roads.iter().map(around).collect())
    }

    /// The nearest road at most `reach` away, the first of equally near ones.
    /// `roads` are those of [`Extents::new`].
    pub fn nearest(&self, roads: &[Road], p: DVec2, reach: f64) -> Option<(usize, Nearest)> {
        let mut best: Option<(usize, Nearest)> = None;
        for (r, &[low, high]) in self.0.iter().enumerate() {
            let limit = best.map_or(reach, |b| b.1.distance);
            // Rounding must not hide a road that is as near as this.
            if p.distance(p.clamp(low, high)) > limit + 1e-3 {
                continue;
            }
            let road = &roads[r];
            let n = road.nearest_in(road.drawn[0]..road.drawn[1], p);
            if n.distance <= reach && best.is_none_or(|b| n.distance < b.1.distance) {
                best = Some((r, n));
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_are_found_in_their_whole_rectangle_and_only_near_it() {
        let mut index = Index::default();
        index.add(3, [DVec2::new(-70.0, 10.0), DVec2::new(70.0, 20.0)]);
        index.add(4, [DVec2::new(0.0, 0.0), DVec2::new(1.0, 1.0)]);
        let at = |x: f64, y: f64| index.at(DVec2::new(x, y)).collect::<Vec<_>>();
        assert_eq!(at(-69.0, 11.0), [3]);
        assert_eq!(at(5.0, 5.0), [3, 4]);
        assert!(at(200.0, 5.0).is_empty());
    }
}
