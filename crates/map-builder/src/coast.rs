//! Which side of the mapped coastline is sea.
//!
//! OSM draws `natural=coastline` with land on the left and water on the right,
//! so one crossing to the west or east of a point settles where it lies.

use crate::osm::OsmData;
use geo::Mercator;
use glam::DVec2;

/// One crossing of a horizontal line with the coast.
#[derive(Clone, Copy, Debug)]
struct Crossing {
    x: f64,
    /// Sea lies east of a coast that runs north.
    sea_to_the_east: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Coast {
    segments: Vec<[DVec2; 2]>,
}

impl Coast {
    pub fn read(osm: &OsmData, projection: &Mercator) -> Self {
        let mut segments = Vec::new();
        for way in &osm.ways {
            if way.tag("natural") != Some("coastline") {
                continue;
            }
            let points: Vec<DVec2> = way
                .nodes
                .iter()
                .filter_map(|n| osm.nodes.get(n))
                .map(|&p| projection.forward(p))
                .collect();
            segments.extend(points.windows(2).map(|w| [w[0], w[1]]));
        }
        Self { segments }
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// The coast as seen from `count` lines from west to east, `spacing` apart.
    /// The first starts at `corner`.
    pub fn rows(&self, corner: DVec2, spacing: f64, count: usize) -> Rows {
        // Mapped points never lie on this odd offset.
        let north = |r: usize| corner.y + r as f64 * spacing + 1e-4;
        let mut crossings: Vec<Vec<Crossing>> = vec![Vec::new(); count];
        for [a, b] in &self.segments {
            let near = |y: f64| (y - corner.y) / spacing;
            let low = (near(a.y.min(b.y)) - 2.0).max(0.0) as usize;
            let high = (near(a.y.max(b.y)) + 2.0).max(0.0) as usize;
            for r in low..(high + 1).min(count) {
                let y = north(r);
                if (a.y > y) != (b.y > y) {
                    crossings[r].push(Crossing {
                        x: a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x),
                        sea_to_the_east: b.y > a.y,
                    });
                }
            }
        }
        for row in &mut crossings {
            row.sort_by(|a, b| a.x.total_cmp(&b.x));
        }
        let mut rows = Rows {
            crossings,
            whole: vec![false; count],
        };
        // A row without any coast is all sea or all land, like the west end of
        // the nearest row that has some.
        let known: Vec<(usize, bool)> = (0..count)
            .filter(|&r| !rows.crossings[r].is_empty())
            .map(|r| (r, rows.is_sea(r, corner.x)))
            .collect();
        for r in 0..count {
            let after = known.partition_point(|k| k.0 < r);
            let around = [after.checked_sub(1), Some(after)];
            let around = around.into_iter().flatten().filter_map(|i| known.get(i));
            rows.whole[r] = around.min_by_key(|k| k.0.abs_diff(r)).is_some_and(|k| k.1);
        }
        rows
    }
}

/// See [`Coast::rows`].
#[derive(Clone, Debug, Default)]
pub struct Rows {
    /// From west to east.
    crossings: Vec<Vec<Crossing>>,
    /// Whether a row without crossings is sea.
    whole: Vec<bool>,
}

impl Rows {
    pub fn is_sea(&self, row: usize, x: f64) -> bool {
        let crossings = &self.crossings[row];
        let Some(first) = crossings.first() else {
            return self.whole[row];
        };
        match crossings.partition_point(|c| c.x <= x) {
            0 => !first.sea_to_the_east,
            passed => crossings[passed - 1].sea_to_the_east,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Land west of a coast running north, and an island in the sea.
    fn coast() -> Coast {
        let line = |p: &[(f64, f64)]| -> Vec<[DVec2; 2]> {
            p.windows(2)
                .map(|w| [w[0], w[1]].map(|(x, y)| DVec2::new(x, y)))
                .collect()
        };
        let mut segments = line(&[(50.0, -10.0), (45.0, 40.0), (55.0, 80.0)]);
        // Counterclockwise: land on the left.
        segments.extend(line(&[
            (80.0, 20.0),
            (90.0, 20.0),
            (90.0, 30.0),
            (80.0, 30.0),
            (80.0, 20.0),
        ]));
        Coast { segments }
    }

    #[test]
    fn land_is_on_the_left_of_the_line() {
        let rows = coast().rows(DVec2::ZERO, 5.0, 21);
        let sea = |x: usize, y: usize| rows.is_sea(y / 5, x as f64);
        assert!(!sea(0, 25) && !sea(40, 25), "mainland");
        assert!(sea(60, 25) && sea(100, 25), "open water");
        assert!(!sea(85, 25), "island");
        assert!(sea(85, 50), "north of the island");
        // Above the last crossing the rows take over what the last one knew.
        assert!(!sea(0, 100));
    }
}
