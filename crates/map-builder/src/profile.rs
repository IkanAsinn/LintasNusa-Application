//! Heights along a road: smooth, no steeper than allowed, and independent of
//! the ground under bridges and above tunnels.

use std::collections::BTreeSet;

/// Input per station (`ground`) and per interval between stations (the rest).
pub struct ProfileInput<'a> {
    /// Natural ground at each station.
    pub ground: &'a [f64],
    pub length: &'a [f64],
    /// Bridge or tunnel: ignore the ground.
    pub structure: &'a [bool],
    /// Stations where a bridge is not a straight line between its ends: its
    /// height is that of the ground there.
    pub supports: &'a BTreeSet<usize>,
    pub max_grade: &'a [f64],
    /// Standard deviation of the height smoothing, in metres.
    pub smoothing: &'a [f64],
    /// Fixed heights at the first and last station, where a road joins another.
    pub ends: [Option<f64>; 2],
}

pub struct Profile {
    pub heights: Vec<f64>,
    /// How much steeper than allowed the road had to be to reach fixed ends.
    /// 1.0 means the limits were kept.
    pub grade_excess: f64,
}

pub fn solve(input: &ProfileInput) -> Profile {
    let n = input.ground.len();
    let mut along = vec![0.0; n];
    for i in 1..n {
        along[i] = along[i - 1] + input.length[i - 1];
    }
    let mut raw = input.ground.to_vec();
    span_structures(&mut raw, &along, input.structure, input.supports);

    let station_smoothing: Vec<f64> = (0..n)
        .map(|i| {
            let left = input.smoothing[i.saturating_sub(1).min(n - 2)];
            left.min(input.smoothing[i.min(n - 2)])
        })
        .collect();
    let mut h = smooth(&raw, &along, &station_smoothing, [None, None]);
    // Averaging pulls the ground next to a bridge into it, so straighten again.
    span_structures(&mut h, &along, input.structure, input.supports);

    // Climb available between stations; grade limits make this a distance.
    let climb: Vec<f64> = (0..n - 1)
        .map(|i| input.length[i] * input.max_grade[i])
        .collect();
    let mut grade_excess = 1.0;
    if let [Some(a), Some(b)] = input.ends {
        let available: f64 = climb.iter().sum();
        grade_excess = ((a - b).abs() / available).max(1.0);
    }
    limit_grade(&mut h, &climb);
    pin_ends(&mut h, &climb, grade_excess, input.ends);

    // Round off the corners left by the limits. Averages of slopes never exceed
    // the steepest slope, so the limit survives.
    let rounding: Vec<f64> = station_smoothing
        .iter()
        .map(|s| (s * 0.35).max(6.0))
        .collect();
    let heights = smooth(&h, &along, &rounding, input.ends);
    Profile {
        heights,
        grade_excess,
    }
}

/// Straight line in height across every run of structure intervals, from
/// support to support.
fn span_structures(h: &mut [f64], along: &[f64], structure: &[bool], supports: &BTreeSet<usize>) {
    let mut i = 0;
    while i < structure.len() {
        if !structure[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < structure.len() && structure[i] && (i == start || !supports.contains(&i)) {
            i += 1;
        }
        let (a, b) = (h[start], h[i]);
        for k in start..=i {
            let t = (along[k] - along[start]) / (along[i] - along[start]);
            h[k] = a + (b - a) * t;
        }
    }
}

/// Gaussian average. Beyond an end the line is mirrored; a fixed end is
/// mirrored through its point, which keeps it exactly where it is.
fn smooth(h: &[f64], along: &[f64], sigma: &[f64], ends: [Option<f64>; 2]) -> Vec<f64> {
    let n = h.len();
    let total = along[n - 1];
    let at = |i: isize| -> (f64, f64) {
        if i < 0 {
            let k = ((-i) as usize).min(n - 1);
            let mirrored = ends[0].map_or(h[k], |e| 2.0 * e - h[k]);
            (-along[k], mirrored)
        } else if i as usize >= n {
            let k = (2 * (n - 1)).saturating_sub(i as usize);
            let mirrored = ends[1].map_or(h[k], |e| 2.0 * e - h[k]);
            (2.0 * total - along[k], mirrored)
        } else {
            (along[i as usize], h[i as usize])
        }
    };
    let average = |i: usize| {
        let reach = 3.0 * sigma[i];
        let (mut sum, mut weight) = (h[i], 1.0);
        // Symmetric window, so a straight slope stays unchanged at any spacing.
        for k in 1..n as isize {
            let (sa, ha) = at(i as isize - k);
            let (sb, hb) = at(i as isize + k);
            let d = ((along[i] - sa) + (sb - along[i])) / 2.0;
            if d > reach {
                break;
            }
            let w = libm::exp(-0.5 * (d / sigma[i]) * (d / sigma[i]));
            sum += w * (ha + hb);
            weight += 2.0 * w;
        }
        sum / weight
    };
    // Motorways are long enough to be worth all cores.
    const PART: usize = 1500;
    let parts: Vec<usize> = (0..n).step_by(PART).collect();
    let mut out: Vec<f64> = if parts.len() == 1 {
        (0..n).map(average).collect()
    } else {
        let part = |&from: &usize| (from..n.min(from + PART)).map(average).collect::<Vec<_>>();
        crate::in_parallel(&parts, part).concat()
    };
    if let Some(e) = ends[0] {
        out[0] = e;
    }
    if let Some(e) = ends[1] {
        out[n - 1] = e;
    }
    out
}

/// Middle of the lowest line above and the highest line below `h` that respect
/// the climb limits. The result respects them everywhere.
fn limit_grade(h: &mut [f64], climb: &[f64]) {
    let n = h.len();
    let (mut above, mut below) = (h.to_vec(), h.to_vec());
    for i in 1..n {
        above[i] = above[i].max(above[i - 1] - climb[i - 1]);
        below[i] = below[i].min(below[i - 1] + climb[i - 1]);
    }
    for i in (0..n - 1).rev() {
        above[i] = above[i].max(above[i + 1] - climb[i]);
        below[i] = below[i].min(below[i + 1] + climb[i]);
    }
    for i in 0..n {
        h[i] = (above[i] + below[i]) / 2.0;
    }
}

fn pin_ends(h: &mut [f64], climb: &[f64], excess: f64, ends: [Option<f64>; 2]) {
    let n = h.len();
    if let Some(e) = ends[0] {
        let mut room = 0.0;
        for i in 0..n {
            h[i] = h[i].clamp(e - room, e + room);
            room += climb.get(i).unwrap_or(&0.0) * excess;
        }
    }
    if let Some(e) = ends[1] {
        let mut room = 0.0;
        for i in (0..n).rev() {
            h[i] = h[i].clamp(e - room, e + room);
            if i > 0 {
                room += climb[i - 1] * excess;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Case {
        ground: Vec<f64>,
        structure: Vec<bool>,
        max_grade: Vec<f64>,
        ends: [Option<f64>; 2],
    }

    impl Case {
        fn new(n: usize, ground: impl Fn(f64) -> f64) -> Self {
            Self {
                ground: (0..n).map(|i| ground(i as f64 * 3.0)).collect(),
                structure: vec![false; n - 1],
                max_grade: vec![0.10; n - 1],
                ends: [None, None],
            }
        }

        fn solve(&self) -> Profile {
            let n = self.structure.len();
            solve(&ProfileInput {
                ground: &self.ground,
                length: &vec![3.0; n],
                structure: &self.structure,
                supports: &BTreeSet::new(),
                max_grade: &self.max_grade,
                smoothing: &vec![25.0; n],
                ends: self.ends,
            })
        }
    }

    fn steepest(h: &[f64]) -> f64 {
        h.windows(2)
            .map(|w| (w[1] - w[0]).abs() / 3.0)
            .fold(0.0, f64::max)
    }

    #[test]
    fn grade_limit_holds_on_rough_ground() {
        let case = Case::new(600, |s| {
            40.0 * (s / 90.0).sin() + 6.0 * (s / 11.0).sin() + if s > 900.0 { 30.0 } else { 0.0 }
        });
        assert!(steepest(&case.ground) > 0.5);
        let h = case.solve().heights;
        assert!(steepest(&h) <= 0.10 + 1e-9, "{}", steepest(&h));
    }

    #[test]
    fn a_really_steep_climb_survives_with_an_override() {
        // 18 % for 300 m, as on a mountain pass.
        let climb = |s: f64| 0.18 * (s - 300.0).clamp(0.0, 300.0);
        let mut case = Case::new(300, climb);
        let flattened = steepest(&case.solve().heights);
        assert!(flattened <= 0.10 + 1e-9);
        case.max_grade = vec![0.20; 299];
        let kept = steepest(&case.solve().heights);
        assert!((0.17..0.20).contains(&kept), "{kept}");
    }

    #[test]
    fn bridges_ignore_the_valley_and_tunnels_ignore_the_hill() {
        for sign in [-1.0, 1.0] {
            let mut case = Case::new(300, |s| {
                20.0 + sign * 60.0 * (-((s - 450.0) / 50.0f64).powi(2)).exp()
            });
            (110..190).for_each(|i| case.structure[i] = true);
            let h = case.solve().heights;
            let furthest = h.iter().map(|h| (h - 20.0).abs()).fold(0.0, f64::max);
            assert!(furthest < 1.0, "followed the terrain by {furthest} m");
        }
    }

    #[test]
    fn fixed_ends_are_exact() {
        let mut case = Case::new(200, |s| 10.0 + s * 0.05);
        case.ends = [Some(13.0), Some(36.5)];
        let p = case.solve();
        assert_eq!(p.heights[0], 13.0);
        assert_eq!(p.heights[199], 36.5);
        assert_eq!(p.grade_excess, 1.0);
        assert!(steepest(&p.heights) <= 0.10 + 1e-9);
        case.ends = [Some(0.0), Some(100.0)];
        assert!(
            case.solve().grade_excess > 1.5,
            "impossible climb is reported"
        );
    }

    #[test]
    fn constant_slope_is_untouched() {
        let case = Case::new(200, |s| 5.0 + 0.07 * s);
        let h = case.solve().heights;
        for i in 40..160 {
            assert!((h[i] - case.ground[i]).abs() < 1e-9);
        }
    }
}
