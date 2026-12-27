//! Hard shoulders where there is room for them: not across the mouth of a ramp
//! and not over the pavement next to it.

use crate::network::LEAST_VERGE;
use crate::road::{Nearby, Road};
use crate::site::Forecourts;

const SIDES: [f64; 2] = [-1.0, 1.0];
/// The asphalt gets wider by at most this much per metre of road.
const TAPER: f64 = 1.0 / 12.0;
/// Between the hard shoulders of two carriageways.
const MEDIAN: f64 = 0.3;
/// Pavements further apart than this in height have nothing to do with each other.
const LEVEL: f64 = 2.5;
/// Up to this difference one pavement may reach the other.
const FLUSH: f64 = 0.04;

/// Narrows the paved part of every shoulder to what fits. It never gets wider,
/// so whatever was planned around the whole shoulder stays right.
pub fn fit_shoulders(roads: &mut [Road], courts: &Forecourts) {
    let nearby = Nearby::new(roads);
    let room = |c: usize, i: usize, k: usize| -> f64 {
        let road = &roads[c];
        let (s, side) = (&road.stations[i], SIDES[k]);
        let mut all = road.mouths.iter().chain(&road.openings);
        if all.any(|o| o.side == side && (o.stations[0]..=o.stations[1]).contains(&i)) {
            return 0.0;
        }
        let edge = s.offset(side * s.half_width);
        if courts.distance(edge) < s.paved[k] {
            return 0.0;
        }
        let slope = [s.left_slope, s.right_slope][k];
        let own = s.paved[k].min(s.shoulders[k] - LEAST_VERGE.min(s.shoulders[k]));
        nearby
            .around(edge)
            .filter(|&(r, _)| r != c)
            .filter_map(|(r, at)| {
                let n = roads[r].nearest_on(at, edge);
                let o = roads[r].at(at, n.t);
                let gap = n.distance - o.half_width;
                if gap > s.paved[k] + o.shoulder(n.lateral) + LEAST_VERGE {
                    return None;
                }
                let up = s.up + slope * (s.half_width + gap.clamp(0.0, s.paved[k]));
                let step = (roads[r].surface(&n) - up).abs();
                let theirs = o.paved(n.lateral);
                Some(match step {
                    _ if step > LEVEL => return None,
                    _ if theirs > 0.0 => (gap - MEDIAN) * s.paved[k] / (s.paved[k] + theirs),
                    _ if step < FLUSH => gap,
                    _ => gap - LEAST_VERGE,
                })
            })
            .fold(own, f64::min)
            .max(0.0)
    };
    let all: Vec<Vec<[f64; 2]>> = roads
        .iter()
        .enumerate()
        .map(|(c, road)| {
            let stations = road.stations.iter().enumerate();
            stations
                .map(|(i, s)| [0, 1].map(|k| if s.paved[k] > 0.0 { room(c, i, k) } else { 0.0 }))
                .collect()
        })
        .collect();
    for (road, mut wide) in roads.iter_mut().zip(all) {
        for (end, at) in road.drawn.into_iter().enumerate() {
            // Where it begins on another road there is no shoulder yet.
            if road.ends[end].is_some() {
                wide[at] = [0.0; 2];
            }
        }
        let along: Vec<f64> = road.stations.iter().map(|s| s.along).collect();
        let last = wide.len() - 1;
        let order = (1..=last).map(|i| (i, i - 1));
        for (i, before) in order.chain((0..last).rev().map(|i| (i, i + 1))) {
            for k in 0..2 {
                let most = wide[before][k] + TAPER * (along[i] - along[before]).abs();
                wide[i][k] = wide[i][k].min(most);
            }
        }
        for (s, wide) in road.stations.iter_mut().zip(wide) {
            s.paved = wide;
        }
    }
}
