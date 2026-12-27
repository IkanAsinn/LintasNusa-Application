//! Landmarks: single buildings that people look for from far away.
//!
//! The game puts the model down. The builder levels the ground under its paving
//! and keeps trees and houses away from it.

use crate::config::LandmarkSource;
use crate::port::{Earthwork, signed_distance};
use geo::Mercator;
use glam::DVec2;
use map_format::Landmark;

/// The paving hides ground that is this much lower.
const BELOW: f64 = 0.12;
/// Every corner of a coarse triangle that touches the paving is this near.
const REACH: f64 = 11.5;
/// Beside the paving the ground may fall as steeply as this and more; the
/// retaining wall of the model goes nine metres down.
const FILL_SLOPE: f64 = 0.7;
const CUT_SLOPE: f64 = 0.45;
/// Slopes get steeper with distance, so earthworks end within the reach.
const SLOPE_GROWTH: f64 = 0.012;
/// Around the paving no trees hide the view.
pub const CLEARING: f64 = 14.0;

struct Site {
    landmark: Landmark,
    at: DVec2,
    /// To the front and to the right of it.
    front: DVec2,
    right: DVec2,
}

impl Site {
    /// Distance from its paving, below 0 on it.
    fn distance(&self, p: DVec2) -> f64 {
        let yard = self.landmark.kind.yard();
        yard.map_or(f64::INFINITY, |half| self.outside(half, p))
    }

    fn outside(&self, [x, y]: [f64; 2], p: DVec2) -> f64 {
        let d = p - self.at;
        signed_distance(
            DVec2::new(d.dot(self.right), d.dot(self.front)),
            [-x, x, -y, y],
        )
    }
}

#[derive(Default)]
pub struct Landmarks {
    list: Vec<Site>,
}

impl Landmarks {
    pub fn read(sources: &[LandmarkSource], projection: &Mercator) -> Self {
        let site = |s: &LandmarkSource| {
            let at = projection.forward(s.at);
            let turn = s.heading_deg.to_radians();
            let front = DVec2::new(libm::sin(turn), libm::cos(turn));
            Site {
                landmark: Landmark {
                    kind: s.kind,
                    name: s.name.clone(),
                    east: at.x,
                    north: at.y,
                    up: s.level_m,
                    heading_deg: s.heading_deg,
                },
                at,
                front,
                right: DVec2::new(front.y, -front.x),
            }
        };
        Self {
            list: sources.iter().map(site).collect(),
        }
    }

    pub fn placed(&self) -> impl Iterator<Item = &Landmark> {
        self.list.iter().map(|s| &s.landmark)
    }

    /// Distance from the nearest paving, 0 on it.
    pub fn distance(&self, p: DVec2) -> f64 {
        let all = self.list.iter().map(|s| s.distance(p).max(0.0));
        all.fold(f64::INFINITY, f64::min)
    }

    /// Whether the model of a bridge carries the road here.
    pub fn carries(&self, p: DVec2) -> bool {
        let spans = self
            .list
            .iter()
            .filter_map(|s| Some((s, s.landmark.kind.span()?)));
        spans.into_iter().any(|(s, half)| s.outside(half, p) < 0.0)
    }

    /// Limits for the ground around every landmark within `reach`.
    pub fn earthworks(&self, p: DVec2, reach: f64) -> impl Iterator<Item = Earthwork> + '_ {
        self.list.iter().filter_map(move |s| {
            let out = s.distance(p);
            if out > reach + REACH {
                return None;
            }
            let ground = s.landmark.up - BELOW;
            let slope = |x: f64, start: f64| x * (start + SLOPE_GROWTH * x);
            Some(Earthwork {
                rank: if out > 0.0 { out + 7.5 } else { 0.0 },
                low: ground - slope(out.max(0.0), FILL_SLOPE),
                high: ground + slope((out - REACH).max(0.0), CUT_SLOPE),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::{Island, LatLon};
    use map_format::LandmarkKind;

    #[test]
    fn the_ground_is_level_under_the_paving_and_free_further_out() {
        let projection = Island::Sumatra.projection();
        let at = LatLon::new(-5.8, 105.7);
        let source = LandmarkSource {
            kind: LandmarkKind::SigerTower,
            name: "Uji".into(),
            at,
            heading_deg: 90.0,
            level_m: 60.0,
            note: String::new(),
        };
        let landmarks = Landmarks::read(&[source], &projection);
        let [half_long, half_deep] = LandmarkKind::SigerTower.yard().unwrap();
        let middle = projection.forward(at);
        // It looks east, so its length lies north and south.
        assert_eq!(
            landmarks.distance(middle + DVec2::Y * (half_long - 0.1)),
            0.0
        );
        let beside = middle + DVec2::X * (half_deep + 5.0);
        assert!((landmarks.distance(beside) - 5.0).abs() < 1e-6);
        let limits = |p: DVec2| {
            let e = landmarks.earthworks(p, 45.0).next()?;
            Some((e.low, e.high))
        };
        assert_eq!(limits(middle), Some((59.88, 59.88)));
        let (low, high) = limits(beside).unwrap();
        assert!(low < 57.0 && high == 59.88, "{low} {high}");
        assert_eq!(limits(middle + DVec2::X * 200.0), None);
    }

    #[test]
    fn a_bridge_leaves_the_ground_alone_and_carries_the_road() {
        let projection = Island::Sumatra.projection();
        let at = LatLon::new(-2.99, 104.76);
        let source = LandmarkSource {
            kind: LandmarkKind::AmperaBridge,
            name: "Uji".into(),
            at,
            heading_deg: 90.0,
            level_m: 12.0,
            note: String::new(),
        };
        let landmarks = Landmarks::read(&[source], &projection);
        let middle = projection.forward(at);
        assert_eq!(landmarks.distance(middle), f64::INFINITY);
        assert_eq!(landmarks.earthworks(middle, 45.0).count(), 0);
        assert!(landmarks.carries(middle + DVec2::X * 100.0));
        assert!(!landmarks.carries(middle + DVec2::Y * 100.0));
    }
}
