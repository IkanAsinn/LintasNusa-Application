//! The ground under a dense city.
//!
//! The elevation rasters are surface models: they measure roofs, so a flat city
//! comes out as hills of 10 to 30 m, with pits between them. Where many
//! buildings stand, the ground is worked out from the low places around instead.
//! It is an estimate. Real hills are wider than buildings and stay.

use crate::in_parallel;
use crate::mapped::BuiltUp;
use glam::DVec2;
use std::collections::BTreeMap;

/// Distance of the samples, about that of the source.
pub(crate) const SPACING: f64 = 32.0;
/// Samples along each side of a tile.
const TILE: usize = 64;
/// How far to look for a place without a roof, in samples: 160 m.
const REACH: i32 = 5;
/// Share of the samples that may be lower than the ground: pits are mistakes.
const LOWER: f64 = 0.15;
/// The result is smoothed over so many samples: 128 m.
const SMOOTH: i32 = 4;
/// The ground may rise by so many metres within half a kilometre. Up to the first it
/// is flat, from the second on it is a hilly town and stays as it was measured.
const RELIEF: [f64; 2] = [14.0, 28.0];
const RELIEF_REACH: i32 = 16;
/// Samples around a tile that decide about it.
const MARGIN: usize = (2 * REACH + SMOOTH + RELIEF_REACH) as usize;

/// Height of the ground, and how much it counts against the measured surface.
#[derive(Clone, Copy, Default)]
struct Sample {
    ground: f32,
    weight: f32,
}

#[derive(Default)]
pub(crate) struct BareGround(BTreeMap<[i64; 2], Vec<Sample>>);

impl BareGround {
    /// `surface` has the measured heights of a square of samples, row by row
    /// from the south-west, with the index of the first and the number along
    /// each side. Not a number where there is sea.
    pub fn find(city: &BuiltUp, surface: impl Fn([i64; 2], usize) -> Vec<f64> + Sync) -> Self {
        let tiles = city.squares(SPACING * TILE as f64);
        let found = in_parallel(&tiles, |&[x, y]| {
            let own = [x, y].map(|i| i * TILE as i64);
            tile(own, city, &surface)
        });
        let some = tiles.into_iter().zip(found);
        Self(some.filter_map(|(at, t)| Some((at, t?))).collect())
    }

    /// Square metres where the ground is not what was measured.
    pub fn area(&self) -> f64 {
        let changed = self.0.values().flatten().filter(|s| s.weight > 0.0);
        changed.count() as f64 * SPACING * SPACING
    }

    /// The ground at `p`, where the surface is at `measured`.
    pub fn height(&self, p: DVec2, measured: f64) -> f64 {
        if self.0.is_empty() {
            return measured;
        }
        let q = p / SPACING;
        let t = q - q.floor();
        let first = [q.x.floor() as i64, q.y.floor() as i64];
        let (mut weight, mut change) = (0.0, 0.0);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let s = self.sample([first[0] + dx, first[1] + dy]);
            let near = |d: i64, t: f64| if d == 0 { 1.0 - t } else { t };
            let share = near(dx, t.x) * near(dy, t.y) * f64::from(s.weight);
            weight += share;
            change += share * (f64::from(s.ground) - measured);
        }
        if weight > 0.0 {
            measured + change
        } else {
            measured
        }
    }

    fn sample(&self, at: [i64; 2]) -> Sample {
        let side = TILE as i64;
        let tile = self.0.get(&at.map(|i| i.div_euclid(side)));
        let [x, y] = at.map(|i| i.rem_euclid(side) as usize);
        tile.map_or_else(Sample::default, |t| t[y * TILE + x])
    }
}

fn tile(
    own: [i64; 2],
    city: &BuiltUp,
    surface: &impl Fn([i64; 2], usize) -> Vec<f64>,
) -> Option<Vec<Sample>> {
    let place = |x: usize, y: usize| {
        DVec2::new((own[0] + x as i64) as f64, (own[1] + y as i64) as f64) * SPACING
    };
    let cells = || (0..TILE).flat_map(|y| (0..TILE).map(move |x| (x, y)));
    let dense: Vec<f64> = cells().map(|(x, y)| city.city(place(x, y))).collect();
    if dense.iter().all(|&d| d == 0.0) {
        return None;
    }
    let side = TILE + 2 * MARGIN;
    let measured = surface(own.map(|i| i - MARGIN as i64), side);
    let near = disc(REACH, 1);
    // Down into the gaps between the roofs, then up again by as much, which
    // leaves slopes where they are.
    let low = filter(&measured, side, &near, |v| ranked(v, false));
    let ground = filter(&low, side, &near, |v| ranked(v, true));
    let ground = filter(&ground, side, &disc(SMOOTH, 1), |v| {
        v.iter().sum::<f64>() / v.len() as f64
    });
    let around = disc(RELIEF_REACH, 2);
    let samples = cells().zip(dense).map(|((x, y), dense)| {
        let at = (y + MARGIN) * side + x + MARGIN;
        if dense == 0.0 || measured[at].is_nan() {
            return Sample::default();
        }
        let (mut least, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
        for h in values(&ground, side, at, &around) {
            least = least.min(h);
            most = most.max(h);
        }
        let flat = (RELIEF[1] - (most - least)) / (RELIEF[1] - RELIEF[0]);
        Sample {
            ground: ground[at] as f32,
            weight: (dense * flat.clamp(0.0, 1.0)) as f32,
        }
    });
    Some(samples.collect())
}

/// Steps to the samples of a round area.
fn disc(reach: i32, step: usize) -> Vec<(i32, i32)> {
    let line = || (-reach..=reach).step_by(step);
    let all = line().flat_map(|y| line().map(move |x| (x, y)));
    all.filter(|(x, y)| x * x + y * y <= reach * reach)
        .collect()
}

fn values<'a>(
    from: &'a [f64],
    side: usize,
    at: usize,
    area: &'a [(i32, i32)],
) -> impl Iterator<Item = f64> + 'a {
    let (x, y) = ((at % side) as i32, (at / side) as i32);
    let inside = 0..side as i32;
    let found = area.iter().filter_map(move |(dx, dy)| {
        let (x, y) = (x + dx, y + dy);
        (inside.contains(&x) && inside.contains(&y)).then(|| from[y as usize * side + x as usize])
    });
    found.filter(|h| !h.is_nan())
}

/// `pick` gets the known values around each known one.
fn filter(
    from: &[f64],
    side: usize,
    area: &[(i32, i32)],
    pick: impl Fn(&mut [f64]) -> f64,
) -> Vec<f64> {
    let mut near = Vec::with_capacity(area.len());
    let all = (0..from.len()).map(|at| {
        if from[at].is_nan() {
            return f64::NAN;
        }
        near.clear();
        near.extend(values(from, side, at, area));
        pick(&mut near)
    });
    all.collect()
}

/// The value with [`LOWER`] of the others below it, or above.
fn ranked(values: &mut [f64], from_above: bool) -> f64 {
    let last = values.len() - 1;
    let skip = (last as f64 * LOWER) as usize;
    let index = if from_above { last - skip } else { skip };
    *values.select_nth_unstable_by(index, f64::total_cmp).1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Roofs of 60 m by 60 m, 20 m high, on half of the ground, and a pit.
    fn roofs(p: DVec2) -> f64 {
        let block = (p / 64.0).floor();
        let odd = (block.x as i64 + block.y as i64).rem_euclid(2) == 0;
        let pit = p.distance(DVec2::splat(1024.0)) < 50.0;
        if pit {
            -20.0
        } else if odd {
            20.0
        } else {
            0.0
        }
    }

    fn found(city: &BuiltUp, land: impl Fn(DVec2) -> f64 + Sync) -> BareGround {
        BareGround::find(city, |[x, y], side| {
            let side = side as i64;
            let cells = (0..side).flat_map(|r| (0..side).map(move |c| (x + c, y + r)));
            cells
                .map(|(x, y)| land(DVec2::new(x as f64, y as f64) * SPACING))
                .collect()
        })
    }

    fn places() -> impl Iterator<Item = DVec2> {
        (0..60).flat_map(|y| (0..60).map(move |x| DVec2::new(f64::from(x), f64::from(y)) * 33.0))
    }

    #[test]
    fn roofs_and_pits_go_and_a_gentle_slope_stays() {
        let city = BuiltUp::everywhere(DVec2::splat(-1024.0), DVec2::splat(3072.0));
        let slope = |p: DVec2| 5.0 + 0.008 * p.x;
        let land = |p: DVec2| slope(p) + roofs(p);
        let bare = found(&city, land);
        for p in places() {
            let h = bare.height(p, land(p));
            assert!((h - slope(p)).abs() < 1.6, "{p}: {h} and {}", slope(p));
        }
    }

    #[test]
    fn hills_and_the_countryside_stay_as_measured() {
        let city = BuiltUp::everywhere(DVec2::splat(-1024.0), DVec2::splat(3072.0));
        let hill = |p: DVec2| 40.0 * (p.x / 400.0).sin() + 0.02 * p.y;
        let bare = found(&city, hill);
        assert_eq!(bare.area(), 0.0);
        for p in places() {
            assert_eq!(bare.height(p, hill(p)), hill(p));
        }
        let bare = found(&BuiltUp::default(), roofs);
        assert!(places().all(|p| bare.height(p, roofs(p)) == roofs(p)));
    }

    #[test]
    fn the_sea_does_not_count() {
        let city = BuiltUp::everywhere(DVec2::splat(-1024.0), DVec2::splat(3072.0));
        let land = |p: DVec2| if p.x < 1000.0 { f64::NAN } else { 2.0 };
        let bare = found(&city, land);
        assert!((bare.height(DVec2::new(1040.0, 900.0), 9.0) - 2.0).abs() < 1e-6);
        assert_eq!(bare.height(DVec2::new(500.0, 900.0), 7.0), 7.0);
    }
}
