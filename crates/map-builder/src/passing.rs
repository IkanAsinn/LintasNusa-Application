//! Where a driver may cross the centre line to overtake.
//!
//! The rule: a two-way road with one lane each way that is wide enough, away
//! from junctions, not on a bridge or in a tunnel, and with a clear view for
//! [`VIEW_TIME`] seconds at the speed limit. That is room for about seven
//! seconds beside a slower vehicle while an oncoming one covers the same
//! distance: 233 m at 60 km/h.

use crate::network::{Network, WayAttrs};
use crate::road::Road;

/// Seconds at the speed limit that must be in view.
const VIEW_TIME: f64 = 14.0;
/// Height of the driver's eyes and of what has to be seen, in metres.
const EYE_HEIGHT: f64 = 1.05;
/// Beyond the shoulder the view ends here: trees, walls and cuttings.
const VERGE: f64 = 2.5;
const MIN_WIDTH: f64 = 5.5;
const JUNCTION_CLEARANCE: f64 = 60.0;
/// Shorter stretches are not worth starting for.
const MIN_LENGTH: f64 = 100.0;
/// Stations around a change in the number of lanes where traffic shifts.
const CHANGE_REACH: usize = 7;

/// Fills [`Road::passing`]. Needs the mouths of all junctions.
pub fn mark_passing(net: &Network, roads: &mut [Road]) {
    for road in roads {
        road.passing = passing(road, &net.attrs);
    }
}

fn passing(road: &Road, attrs: &[WayAttrs]) -> Vec<[bool; 2]> {
    let count = road.stations.len();
    let mut out: Vec<[bool; 2]> = (0..count)
        .map(|i| {
            if !is_plain(road, i, attrs) {
                return [false; 2];
            }
            let speed = touching(road, i)
                .map(|k| f64::from(road.attrs(k, attrs).speed_kmh) / 3.6)
                .fold(0.0, f64::max);
            [1, -1].map(|dir| sees(road, i, dir, speed * VIEW_TIME))
        })
        .collect();
    for d in 0..2 {
        let mut start = 0;
        for i in 0..=count {
            if i < count && out[i][d] {
                continue;
            }
            if i > start && road.stations[i - 1].along - road.stations[start].along < MIN_LENGTH {
                out[start..i].iter_mut().for_each(|s| s[d] = false);
            }
            start = i + 1;
        }
    }
    out
}

/// The intervals before and after a station.
fn touching(road: &Road, i: usize) -> impl Iterator<Item = usize> + use<> {
    i.saturating_sub(1)..(i + 1).min(road.intervals.len())
}

/// Everything but the view allows overtaking here.
fn is_plain(road: &Road, i: usize, attrs: &[WayAttrs]) -> bool {
    let s = &road.stations[i];
    let near = i.saturating_sub(CHANGE_REACH)..(i + CHANGE_REACH).min(road.intervals.len());
    let clear_of = |station: usize| (road.stations[station].along - s.along).abs();
    2.0 * s.half_width >= MIN_WIDTH - 1e-6
        && near
            .map(|k| road.attrs(k, attrs))
            .all(|a| a.lanes == 2 && a.oneway == 0)
        && touching(road, i).all(|k| {
            let a = road.attrs(k, attrs);
            !a.bridge && !a.tunnel
        })
        && (0..2)
            .all(|end| road.ends[end].is_none() || clear_of(road.drawn[end]) >= JUNCTION_CLEARANCE)
        && road
            .mouths
            .iter()
            .chain(&road.openings)
            .map(|o| o.stations)
            .all(|m| {
                !(m[0]..=m[1]).contains(&i)
                    && clear_of(m[0]).min(clear_of(m[1])) >= JUNCTION_CLEARANCE
            })
}

/// Can a driver in the left lane at station `i` see the oncoming lane for
/// `wanted` metres? The line of sight has to stay between the verges and above
/// the road.
fn sees(road: &Road, i: usize, dir: isize, wanted: f64) -> bool {
    let side = dir as f64;
    let from = &road.stations[i];
    let eye = from.offset(-side * from.half_width / 2.0);
    let eye_up = from.up + EYE_HEIGHT;
    // Outermost directions that pass between all verges so far, and the
    // steepest one that touches the road.
    let mut bounds: Option<[glam::DVec2; 2]> = None;
    let mut crest = f64::NEG_INFINITY;
    let mut at = i;
    loop {
        let Some(next) = at.checked_add_signed(dir) else {
            return false;
        };
        let Some(s) = road.stations.get(next) else {
            return false;
        };
        let to = s.offset(side * s.half_width / 2.0) - eye;
        let slope = (s.up + EYE_HEIGHT - eye_up) / to.length();
        let inside = bounds
            .is_none_or(|[left, right]| left.perp_dot(to) <= 0.0 && right.perp_dot(to) >= 0.0);
        if !inside || slope < crest {
            return false;
        }
        if (s.along - from.along).abs() >= wanted {
            return true;
        }
        let [left, right] = [-side, side].map(|k| s.offset(k * (s.outer(k) + VERGE)) - eye);
        bounds = Some(match bounds {
            None => [left, right],
            Some([l, r]) => [
                if l.perp_dot(left) < 0.0 { left } else { l },
                if r.perp_dot(right) > 0.0 { right } else { r },
            ],
        });
        crest = crest.max((s.up - eye_up) / (s.pos - eye).length());
        at = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Overrides, RoadDefaults};
    use crate::network::way_attrs;
    use crate::osm::Way;
    use crate::road::Opening;
    use crate::road::RoadStation;
    use glam::DVec2;
    use std::collections::BTreeMap;

    fn attrs(tags: &[(&str, &str)]) -> WayAttrs {
        let way = Way {
            id: 1,
            nodes: vec![1, 2],
            tags: tags
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        };
        let defaults = RoadDefaults::load(None).unwrap();
        way_attrs(&way, &defaults, &Overrides::default()).unwrap()
    }

    /// A road of `length` metres with a given bend per metre and height.
    fn road(
        length: f64,
        attrs: &WayAttrs,
        bend: impl Fn(f64) -> f64,
        up: impl Fn(f64) -> f64,
    ) -> Road {
        let count = (length / 3.0) as usize;
        let (mut p, mut heading) = (DVec2::ZERO, 0.0f64);
        let mut stations = Vec::new();
        for i in 0..=count {
            let along = i as f64 * 3.0;
            let forward = DVec2::new(heading.sin(), heading.cos());
            stations.push(RoadStation {
                pos: p,
                up: up(along),
                right: DVec2::new(forward.y, -forward.x),
                half_width: attrs.half_width,
                shoulders: attrs.shoulders,
                paved: attrs.paved,
                left_slope: 0.0,
                right_slope: 0.0,
                along,
            });
            p += forward * 3.0;
            heading += bend(along) * 3.0;
        }
        Road {
            intervals: vec![(0, false); count],
            ends: [None, None],
            passes: BTreeMap::new(),
            drawn: [0, count],
            mouths: Vec::new(),
            openings: Vec::new(),
            shared: Vec::new(),
            crossed: BTreeMap::new(),
            merges: [None; 2],
            closed: false,
            grade_excess: 1.0,
            ground: Vec::new(),
            passing: Vec::new(),
            stops: Vec::new(),
            stations,
        }
    }

    const PLAIN: &[(&str, &str)] = &[("highway", "primary"), ("maxspeed", "60")];

    /// Metres of road where each direction may pass.
    fn lengths(p: &[[bool; 2]]) -> [f64; 2] {
        [0, 1].map(|d| p.iter().filter(|s| s[d]).count() as f64 * 3.0)
    }

    #[test]
    fn a_straight_level_road_allows_passing_until_its_end_comes_near() {
        let a = attrs(PLAIN);
        let p = passing(&road(999.0, &a, |_| 0.0, |_| 5.0), &[a]);
        let last = p.iter().rposition(|s| s[0]).unwrap() as f64 * 3.0;
        // 233 m at 60 km/h.
        assert!((760.0..770.0).contains(&last), "{last}");
        let first = p.iter().position(|s| s[1]).unwrap() as f64 * 3.0;
        assert!((230.0..240.0).contains(&first), "{first}");
        assert_eq!(p[150], [true; 2]);
    }

    #[test]
    fn nobody_passes_before_a_crest() {
        let a = attrs(PLAIN);
        // Six percent up and down again, rounded over the top at 600 m.
        let up = |s: f64| -0.06 * ((s - 600.0).powi(2) + 900.0).sqrt();
        let p = passing(&road(1200.0, &a, |_| 0.0, up), &[a]);
        let at = |metres: usize| p[metres / 3];
        // Drivers going up cannot see behind the crest until they are on it.
        for metres in (402..560).step_by(3) {
            assert!(!at(metres)[0], "with the stations at {metres}");
            assert!(!at(1200 - metres)[1], "against them at {metres}");
        }
        // Far before it and after it the slope itself is in view.
        assert!(at(300)[0] && at(750)[0] && at(900)[1] && at(450)[1]);
    }

    #[test]
    fn a_bend_hides_oncoming_traffic() {
        let a = attrs(PLAIN);
        let bent = |radius: f64| {
            let r = road(1500.0, &a, |_| 1.0 / radius, |_| 0.0);
            lengths(&passing(&r, std::slice::from_ref(&a)))
        };
        assert_eq!(bent(300.0), [0.0; 2]);
        let wide = bent(3000.0);
        assert!(wide[0] > 1000.0 && wide[1] > 1000.0, "{wide:?}");
    }

    #[test]
    fn both_directions_see_each_other() {
        // The same road with its stations counted from the other end.
        let a = attrs(PLAIN);
        let bend = |s: f64| (s / 170.0).sin() / 500.0;
        let up = |s: f64| 4.0 * (s / 260.0).sin();
        let r = road(3000.0, &a, bend, up);
        let mut turned = r.clone();
        turned.stations.reverse();
        for s in &mut turned.stations {
            s.right = -s.right;
            s.along = r.length() - s.along;
        }
        let there = passing(&r, std::slice::from_ref(&a));
        let mut back = passing(&turned, std::slice::from_ref(&a));
        back.reverse();
        let [with, against] = lengths(&there);
        assert!(with > 200.0 && against > 200.0 && with < 2500.0);
        for (i, (x, y)) in there.iter().zip(&back).enumerate() {
            assert_eq!(x[0], y[1], "station {i}");
            assert_eq!(x[1], y[0], "station {i}");
        }
    }

    #[test]
    fn narrow_wide_and_one_way_roads_have_no_passing() {
        for tags in [
            &[("highway", "secondary"), ("width", "4.5")][..],
            &[("highway", "residential")],
            &[("highway", "primary"), ("lanes", "4")],
            &[("highway", "primary"), ("oneway", "yes"), ("lanes", "2")],
            &[("highway", "primary"), ("bridge", "yes")],
        ] {
            let a = attrs(tags);
            let r = road(2000.0, &a, |_| 0.0, |_| 0.0);
            assert_eq!(lengths(&passing(&r, &[a])), [0.0; 2], "{tags:?}");
        }
    }

    #[test]
    fn junctions_keep_their_distance() {
        let a = attrs(PLAIN);
        let mut r = road(1500.0, &a, |_| 0.0, |_| 0.0);
        r.mouths.push(Opening {
            stations: [247, 253],
            side: 1.0,
        });
        let p = passing(&r, &[a]);
        for i in 247 - 19..=253 + 19 {
            assert_eq!(p[i], [false; 2], "station {i}");
        }
        assert_eq!(p[247 - 21], [true; 2]);
        assert_eq!(p[253 + 21], [true; 2]);
    }
}
