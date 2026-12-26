//! The whole region at a glance, for the map the player looks at.

use glam::DVec2;
use serde::{Deserialize, Serialize};

pub const ATLAS_FILE: &str = "atlas.toml";

/// Positions are whole metres on the island plane, east and north.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Atlas {
    pub roads: Vec<AtlasRoad>,
    pub places: Vec<AtlasPlace>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AtlasRoad {
    pub name: String,
    pub width_m: f32,
    pub points: Vec<[i32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AtlasPlace {
    pub kind: PlaceKind,
    pub at: [i32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    Fuel,
    Prayer,
    Toilet,
    Port,
}

/// Leaves out points that lie within `tolerance` of the line without them.
pub fn simplify(points: &[DVec2], tolerance: f64) -> Vec<DVec2> {
    let mut keep = vec![false; points.len()];
    let mut open = vec![(0, points.len().saturating_sub(1))];
    while let Some((a, b)) = open.pop() {
        if points.is_empty() {
            break;
        }
        keep[a] = true;
        keep[b] = true;
        let along = points[b] - points[a];
        let far = (a + 1..b)
            .map(|i| {
                let to = points[i] - points[a];
                let t = (to.dot(along) / along.length_squared().max(1e-9)).clamp(0.0, 1.0);
                (i, (to - along * t).length())
            })
            .max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, distance)) = far
            && distance > tolerance
        {
            open.push((a, i));
            open.push((i, b));
        }
    }
    let kept = points.iter().zip(keep).filter(|p| p.1);
    kept.map(|p| *p.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_lines_stay_near_the_real_ones() {
        let road: Vec<DVec2> = (0..400)
            .map(|i| {
                let t = f64::from(i) * 0.05;
                DVec2::new(t * 40.0, (t * 0.9).sin() * 90.0)
            })
            .collect();
        let line = simplify(&road, 1.0);
        assert!(line.len() < road.len() / 4);
        assert_eq!((line[0], line.last()), (road[0], road.last()));
        for p in &road {
            let near = line.windows(2).any(|w| {
                let d = w[1] - w[0];
                let t = ((*p - w[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                (*p - w[0] - d * t).length() <= 1.0 + 1e-9
            });
            assert!(near, "{p}");
        }
        assert!(simplify(&[], 1.0).is_empty());
    }
}
