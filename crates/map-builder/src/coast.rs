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

    /// Is there sea at each `first + i * step` on the line `y`? `None` where no
    /// coast crosses that line at all.
    fn row(&self, y: f64, xs: impl Iterator<Item = f64>) -> Option<Vec<bool>> {
        let mut crossings: Vec<Crossing> = self
            .segments
            .iter()
            .filter(|[a, b]| (a.y > y) != (b.y > y))
            .map(|[a, b]| Crossing {
                x: a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x),
                sea_to_the_east: b.y > a.y,
            })
            .collect();
        crossings.sort_by(|a, b| a.x.total_cmp(&b.x));
        let first = crossings.first()?;
        let west_of_all = !first.sea_to_the_east;
        let mut next = 0;
        let mut sea = west_of_all;
        Some(
            xs.map(|x| {
                while next < crossings.len() && crossings[next].x <= x {
                    sea = crossings[next].sea_to_the_east;
                    next += 1;
                }
                sea
            })
            .collect(),
        )
    }

    /// Sea or land for a grid of points, row by row from the south-west corner.
    pub fn grid(&self, corner: DVec2, spacing: f64, columns: usize, rows: usize) -> Vec<bool> {
        // A row without any coast is all sea or all land, like the end of the
        // nearest row that has some.
        let mut out: Vec<Option<Vec<bool>>> = (0..rows)
            .map(|r| {
                // Mapped points never lie on this odd offset.
                let y = corner.y + r as f64 * spacing + 1e-4;
                self.row(y, (0..columns).map(|c| corner.x + c as f64 * spacing))
            })
            .collect();
        let known: Vec<(usize, bool)> = (0..rows)
            .filter_map(|r| Some((r, *out[r].as_ref()?.first()?)))
            .collect();
        for r in 0..rows {
            if out[r].is_some() {
                continue;
            }
            let nearest = known.iter().min_by_key(|(k, _)| k.abs_diff(r));
            out[r] = Some(vec![nearest.is_some_and(|&(_, sea)| sea); columns]);
        }
        out.into_iter().flatten().flatten().collect()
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
        let grid = coast().grid(DVec2::ZERO, 5.0, 21, 21);
        let sea = |x: usize, y: usize| grid[y / 5 * 21 + x / 5];
        assert!(!sea(0, 25) && !sea(40, 25), "mainland");
        assert!(sea(60, 25) && sea(100, 25), "open water");
        assert!(!sea(85, 25), "island");
        assert!(sea(85, 50), "north of the island");
        // Above the last crossing the rows take over what the last one knew.
        assert!(!sea(0, 100));
    }
}
