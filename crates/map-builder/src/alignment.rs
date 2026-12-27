//! Smooth plan (top-down shape) of a road through its OSM nodes.

use crate::road::lengths;
use glam::DVec2;

/// One node-to-node span of the input line.
#[derive(Clone, Copy, Debug)]
pub struct SpanRule {
    /// Standard deviation of the smoothing, in metres.
    pub smoothing: f64,
    /// The curve may move at most this far from the unsmoothed curve.
    pub max_shift: f64,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub points: Vec<DVec2>,
    /// Input span each output interval belongs to.
    pub interval_span: Vec<usize>,
    /// Output point of each key node, `None` for the others.
    pub node_point: Vec<Option<usize>>,
}

/// Distance over which the allowed shift grows from zero next to a fixed node.
const PIN_REACH: f64 = 15.0;

/// `fixed` nodes do not move at all. `key` nodes get an output point exactly on
/// them; both ends always do.
pub fn smooth_plan(
    nodes: &[DVec2],
    spans: &[SpanRule],
    fixed: &[bool],
    key: &[bool],
    spacing: f64,
) -> Plan {
    let last = nodes.len() - 1;
    let (guided, place) = keep_straights(nodes);
    let (base, index) = catmull_rom(&guided, 1.0);
    let node_index: Vec<usize> = place.iter().map(|&i| index[i]).collect();
    let span_of = |i: usize| node_index.partition_point(|&n| n <= i).clamp(1, last) - 1;
    let widest = spans.iter().map(|s| s.smoothing).fold(0.1, f64::max);

    let mut along = vec![0.0; base.len()];
    for i in 1..base.len() {
        along[i] = along[i - 1] + base[i].distance(base[i - 1]);
    }
    let pins: Vec<f64> = (0..=last)
        .filter(|&n| fixed[n] || n == 0 || n == last)
        .map(|n| along[node_index[n]])
        .collect();
    let rules: Vec<(f64, f64)> = (0..base.len())
        .map(|i| {
            let rule = spans[span_of(i)];
            let k = pins.partition_point(|&p| p < along[i]);
            let pin = [k.checked_sub(1), (k < pins.len()).then_some(k)]
                .into_iter()
                .flatten()
                .map(|k| (pins[k] - along[i]).abs())
                .fold(f64::INFINITY, f64::min);
            let t = (pin / PIN_REACH).min(1.0);
            let ease = t * t * (3.0 - 2.0 * t);
            let strength = 0.5 * (rule.smoothing / widest).powi(2);
            (strength, rule.max_shift * ease)
        })
        .collect();

    // Repeated averaging of about 1 m samples; variance adds up per round.
    let mut line = base.clone();
    let rounds = (2.0 * widest * widest).ceil() as usize;
    for _ in 0..rounds {
        let before = line.clone();
        for i in 1..line.len() - 1 {
            let (strength, limit) = rules[i];
            let middle = (before[i - 1] + before[i + 1]) / 2.0;
            let moved = before[i] + (middle - before[i]) * strength;
            line[i] = base[i] + (moved - base[i]).clamp_length_max(limit);
        }
    }

    let mut stops: Vec<usize> = (0..=last).filter(|&n| fixed[n]).collect();
    stops.extend([0, last]);
    round_corners(
        &mut line,
        &stops.iter().map(|&n| node_index[n]).collect::<Vec<_>>(),
    );

    let mut plan = Plan {
        points: vec![line[0]],
        interval_span: Vec::new(),
        node_point: vec![None; nodes.len()],
    };
    plan.node_point[0] = Some(0);
    let mut from = 0;
    for n in 1..=last {
        if !(key[n] || fixed[n] || n == last) {
            continue;
        }
        let part = &line[node_index[from]..=node_index[n]];
        resample(part, spacing, &mut plan.points);
        plan.node_point[n] = Some(plan.points.len() - 1);
        // Spans between two keys share their attributes, so the first one will do.
        plan.interval_span.resize(plan.points.len() - 1, from);
        from = n;
    }
    plan
}

/// Two ramps may meet in a sharp point on a street that is not built, with no
/// other way to go. Nobody can drive that, so the point becomes a bend, further
/// back where the ramps are apart. `line` keeps its number of points, about 1 m
/// apart, and nothing moves at `stops`.
fn round_corners(line: &mut [DVec2], stops: &[usize]) {
    /// Metres before and after a place, and the turn between them that is a
    /// corner. The hairpins of mountain roads are wider.
    const NEAR: usize = 2;
    const SHARP: f64 = 0.87;
    /// The same for a road that goes back the way it came, seen from further
    /// away, by the angle after which it does.
    const TIGHT: f64 = 0.5;
    const FAR: usize = 8;
    const BACK: f64 = 1.6;
    /// Wide enough for a car, and how far from the corner the bend may begin.
    const RADIUS: f64 = 7.0;
    const FARTHEST: usize = 30;
    /// Below this no car gets around in one go.
    const DRIVABLE: f64 = 5.0;
    let turn_over = |line: &[DVec2], i: usize, far: usize| {
        let (a, b) = (line[i] - line[i - far], line[i + far] - line[i]);
        a.angle_to(b).abs()
    };
    let turn_at = |line: &[DVec2], i: usize| turn_over(line, i, NEAR);
    let is_corner = |line: &[DVec2], i: usize| {
        let turn = turn_at(line, i);
        let whole = i >= FAR && i + FAR < line.len();
        turn > SHARP || turn > TIGHT && whole && turn_over(line, i, FAR) > BACK
    };
    let tightest = |curve: &[DVec2]| {
        let radius = |w: &[DVec2]| {
            let (a, b) = (w[1] - w[0], w[2] - w[1]);
            (a.length() + b.length()) / 2.0 / a.angle_to(b).abs().max(1e-6)
        };
        curve.windows(3).map(radius).fold(f64::INFINITY, f64::min)
    };
    let mut from = 0;
    while let Some(i) = (from + NEAR..line.len().saturating_sub(NEAR)).find(|&i| {
        // The middle of the corner, where it turns most.
        is_corner(line, i)
            && (i + 1 + NEAR >= line.len() || turn_at(line, i + 1) <= turn_at(line, i))
    }) {
        let low = stops.iter().filter(|&&k| k <= i).max().map_or(0, |&k| k);
        let high = stops.iter().filter(|&&k| k >= i).min();
        let high = high.map_or(line.len() - 1, |&k| k);
        let room = (i - low.max(from)).min(high - i).saturating_sub(1);
        let mut best: Option<(f64, usize, Vec<DVec2>)> = None;
        for reach in NEAR + 1..=room.min(FARTHEST) {
            let (first, last) = (i - reach, i + reach);
            let (p, q) = (line[first], line[last]);
            let u = (p - line[first - 1]).normalize_or_zero();
            let v = (line[last + 1] - q).normalize_or_zero();
            let turn = u.angle_to(v).abs().max(1e-3);
            // The handles that make a circle where both sides are alike.
            let handle = p.distance(q) * (2.0 / 3.0) * (turn / 4.0).tan() / (turn / 2.0).sin();
            let (a, b) = (p + u * handle, q - v * handle);
            let curve: Vec<DVec2> = (0..=2 * reach)
                .map(|k| {
                    let t = k as f64 / (2 * reach) as f64;
                    let r = 1.0 - t;
                    p * (r * r * r)
                        + a * (3.0 * r * r * t)
                        + b * (3.0 * r * t * t)
                        + q * (t * t * t)
                })
                .collect();
            let radius = tightest(&curve);
            if best.as_ref().is_none_or(|b| radius > b.0) {
                best = Some((radius, first, curve));
            }
            if radius >= RADIUS {
                break;
            }
        }
        // Both sides too close together: the bend swings out beyond them.
        let reach = room.min(FARTHEST);
        if best.as_ref().is_some_and(|b| b.0 < DRIVABLE)
            && let Some(curve) = loop_around(&line[i - reach - 1..=i + reach + 1], RADIUS)
        {
            let radius = tightest(&curve);
            if best.as_ref().is_some_and(|b| radius > b.0) {
                best = Some((radius, i - reach - 1, curve));
            }
        }
        from = i + 1;
        if let Some((radius, first, curve)) = best
            && radius > tightest(&line[i - NEAR..=i + NEAR])
        {
            from = first + curve.len() - 1;
            line[first..first + curve.len()].copy_from_slice(&curve);
        }
    }
}

/// A way there and back again as wide as a turning place, with the same ends and
/// as many points as `line`: straight to a circle around the corner in the
/// middle, along it, and straight back.
fn loop_around(line: &[DVec2], radius: f64) -> Option<Vec<DVec2>> {
    const ROUNDS: usize = 10;
    const STEPS: usize = 24;
    /// Points at both ends that keep the direction the way comes from.
    const LEAD: usize = 4;
    let last = line.len() - 1;
    if last < 4 * LEAD {
        return None;
    }
    let (p, q, corner) = (line[LEAD], line[last - LEAD], line[last / 2]);
    let side = (corner - p).perp_dot(q - corner).signum();
    let sine = |from: DVec2| radius / from.distance(corner);
    if sine(p).max(sine(q)) > 0.7 {
        return None;
    }
    // Where a line from outside touches the circle.
    let touch = |from: DVec2, side: f64| {
        let to = corner - from;
        let turn = DVec2::from_angle(-side * sine(from).asin());
        from + turn.rotate(to) * (1.0 - sine(from) * sine(from)).sqrt()
    };
    let (a, b) = (touch(p, side) - corner, touch(q, -side) - corner);
    let sweep = (side * a.angle_to(b)).rem_euclid(std::f64::consts::TAU);
    let mut way = vec![line[0], p];
    way.extend((0..=STEPS).map(|k| {
        let angle = side * sweep * k as f64 / STEPS as f64;
        corner + DVec2::from_angle(angle).rotate(a)
    }));
    way.extend([q, line[last]]);

    let along = lengths(&way);
    let step = along[along.len() - 1] / last as f64;
    let mut points: Vec<DVec2> = (0..=last)
        .map(|k| {
            let at = k as f64 * step;
            let i = along.partition_point(|&l| l <= at).clamp(1, way.len() - 1);
            let t = (at - along[i - 1]) / (along[i] - along[i - 1]);
            way[i - 1].lerp(way[i], t)
        })
        .collect();
    (points[0], points[last]) = (line[0], line[last]);
    // Without a corner where it leaves the straight.
    for _ in 0..ROUNDS {
        let before = points.clone();
        for i in 1..last {
            points[i] = (before[i - 1] + 2.0 * before[i] + before[i + 1]) / 4.0;
        }
    }
    Some(points)
}

/// A straight has only the nodes at its ends, however long it is, and a curve
/// has many. So where a long span follows a short one, or turns a corner, a
/// point on the long one keeps the bend from running on into the straight.
/// Returns the points and the place of each node among them.
fn keep_straights(nodes: &[DVec2]) -> (Vec<DVec2>, Vec<usize>) {
    const LONG: f64 = 100.0;
    const LEAST: f64 = 30.0;
    /// Cosine of the turn at one node that no curve of long spans makes.
    const CORNER: f64 = 0.87;
    let span = |i: usize| nodes[i + 1] - nodes[i];
    let (mut points, mut place) = (vec![nodes[0]], vec![0]);
    for i in 0..nodes.len() - 1 {
        let whole = span(i).length();
        let guide = |neighbour: Option<DVec2>| {
            let other = neighbour?;
            let turn = other.normalize_or_zero().dot(span(i) / whole);
            let reach = if turn < CORNER {
                LEAST
            } else {
                other.length().max(LEAST)
            };
            (whole > LONG && whole > 3.0 * reach).then_some(reach / whole)
        };
        let before = guide(i.checked_sub(1).map(span));
        let after = guide((i + 2 < nodes.len()).then(|| span(i + 1)));
        let guides = [before, after.map(|t| 1.0 - t)];
        points.extend(
            guides
                .iter()
                .flatten()
                .map(|&t| nodes[i].lerp(nodes[i + 1], t)),
        );
        points.push(nodes[i + 1]);
        place.push(points.len() - 1);
    }
    (points, place)
}

/// Centripetal Catmull-Rom through every node. Returns samples about `step`
/// apart and the sample index of each node.
fn catmull_rom(nodes: &[DVec2], step: f64) -> (Vec<DVec2>, Vec<usize>) {
    let n = nodes.len();
    let at = |i: isize| -> DVec2 {
        if i < 0 {
            nodes[0] * 2.0 - nodes[1]
        } else if i as usize >= n {
            nodes[n - 1] * 2.0 - nodes[n - 2]
        } else {
            nodes[i as usize]
        }
    };
    let mut out = vec![nodes[0]];
    let mut index = vec![0];
    for i in 0..n as isize - 1 {
        let p = [at(i - 1), at(i), at(i + 1), at(i + 2)];
        let knot = |a: DVec2, b: DVec2| a.distance(b).sqrt().max(1e-3);
        let t1 = knot(p[0], p[1]);
        let t2 = t1 + knot(p[1], p[2]);
        let t3 = t2 + knot(p[2], p[3]);
        let count = (p[1].distance(p[2]) / step).ceil().max(1.0) as usize;
        for k in 1..count {
            let t = t1 + (t2 - t1) * k as f64 / count as f64;
            let mix = |a: DVec2, b: DVec2, ta: f64, tb: f64| {
                a * ((tb - t) / (tb - ta)) + b * ((t - ta) / (tb - ta))
            };
            let a1 = mix(p[0], p[1], 0.0, t1);
            let a2 = mix(p[1], p[2], t1, t2);
            let a3 = mix(p[2], p[3], t2, t3);
            let b1 = mix(a1, a2, 0.0, t2);
            let b2 = mix(a2, a3, t1, t3);
            out.push(mix(b1, b2, t1, t2));
        }
        out.push(p[2]);
        index.push(out.len() - 1);
    }
    (out, index)
}

/// Appends evenly spaced points along `line`, without its first point.
fn resample(line: &[DVec2], spacing: f64, out: &mut Vec<DVec2>) {
    let length: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    let count = (length / spacing).round().max(1.0) as usize;
    let mut i = 0;
    let mut walked = 0.0;
    for k in 1..count {
        let target = length * k as f64 / count as f64;
        while walked + line[i].distance(line[i + 1]) < target {
            walked += line[i].distance(line[i + 1]);
            i += 1;
        }
        let t = (target - walked) / line[i].distance(line[i + 1]);
        out.push(line[i].lerp(line[i + 1], t));
    }
    out.push(line[line.len() - 1]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zigzag() -> Vec<DVec2> {
        (0..20)
            .map(|i| DVec2::new(f64::from(i) * 30.0, if i % 2 == 0 { 0.0 } else { 9.0 }))
            .collect()
    }

    #[test]
    fn a_long_straight_after_a_bend_stays_straight() {
        let mut nodes: Vec<DVec2> = (0..12)
            .map(|i| DVec2::from_angle(f64::from(i) * 0.1).perp() * -1300.0)
            .collect();
        let end = nodes[11] + DVec2::from_angle(1.1) * 1700.0;
        nodes.push(end);
        let rule = SpanRule {
            smoothing: 12.0,
            max_shift: 8.0,
        };
        let count = nodes.len();
        let no = vec![false; count];
        let plan = smooth_plan(&nodes, &vec![rule; count - 1], &no, &no, 3.0);
        let straight = &nodes[count - 2..];
        let past = |p: &&DVec2| p.distance(nodes[count - 2]) > 200.0;
        let far = |p: &DVec2| distance_to_line(*p, straight);
        let most = plan.points[plan.points.len() - 400..]
            .iter()
            .filter(past)
            .map(far)
            .fold(0.0, f64::max);
        assert!(most < 1.0, "{most} m beside the straight");
    }

    #[test]
    fn a_corner_between_long_spans_does_not_swing_out() {
        let nodes = [[0.0, 0.0], [200.0, 0.0], [200.0, 120.0], [400.0, 120.0]].map(DVec2::from);
        let rule = SpanRule {
            smoothing: 5.0,
            max_shift: 3.0,
        };
        let plan = smooth_plan(&nodes, &[rule; 3], &[false; 4], &[false; 4], 3.0);
        let far = |p: &DVec2| distance_to_line(*p, &nodes);
        let most = plan.points.iter().map(far).fold(0.0, f64::max);
        assert!(most < 4.0, "{most} m from the road");
    }

    /// An exit to a street that is not built, and the way back up from there.
    /// Two carriageways 3 m apart that meet 20 m after a side street.
    #[test]
    fn a_turn_between_carriageways_swings_out() {
        let leg = |k: usize, side: f64| DVec2::new(k as f64, side * (1.5 + 0.1 * k as f64));
        let mut line: Vec<DVec2> = (0..=40).rev().map(|k| leg(k, -1.0)).collect();
        line.push(DVec2::new(-1.0, 0.0));
        line.extend((0..=40).map(|k| leg(k, 1.0)));
        // As the averaging leaves it.
        for _ in 0..6 {
            let before = line.clone();
            for i in 30..=52 {
                line[i] = (before[i - 1] + before[i + 1]) / 2.0;
            }
        }
        let before = line.clone();
        let stops = [0, 20, 62, line.len() - 1];
        round_corners(&mut line, &stops);
        for k in stops.into_iter().chain(0..=20).chain(62..line.len()) {
            assert_eq!(line[k], before[k]);
        }
        for w in line.windows(3) {
            let (a, b) = (w[1] - w[0], w[2] - w[1]);
            let radius = a.length().min(b.length()) / a.angle_to(b).abs().max(1e-6);
            assert!(radius > 4.5, "{radius} m at {}", w[1]);
            assert!(a.length() < 2.5, "{} m at {}", a.length(), w[1]);
        }
    }

    #[test]
    fn a_sharp_point_between_two_ramps_becomes_a_bend() {
        let side = |sense: f64| DVec2::new(sense * 0.42, -0.91);
        let mut nodes: Vec<DVec2> = (0..=8)
            .map(|i| side(-1.0) * (64.0 - 8.0 * f64::from(i)))
            .collect();
        nodes.extend((1..=8).map(|i| side(1.0) * (8.0 * f64::from(i))));
        let tightest = |plan: &Plan| {
            let turns = plan.points.windows(3).map(|w| {
                let (a, b) = (w[1] - w[0], w[2] - w[1]);
                a.length() / a.angle_to(b).abs().max(1e-6)
            });
            turns.fold(f64::INFINITY, f64::min)
        };
        let rule = SpanRule {
            smoothing: 5.0,
            max_shift: 2.0,
        };
        let plan = |fixed: &[usize]| {
            let is = |i: usize| i == 0 || i == nodes.len() - 1 || fixed.contains(&i);
            let fixed: Vec<bool> = (0..nodes.len()).map(is).collect();
            let key: Vec<bool> = (0..nodes.len()).map(|i| i == 8 || fixed[i]).collect();
            smooth_plan(&nodes, &[rule; 16], &fixed, &key, 3.0)
        };
        let bend = plan(&[]);
        assert!(tightest(&bend) > 5.5, "{}", tightest(&bend));
        assert!(bend.points.iter().all(|p| p.y < -2.0));
        // Where another road joins, the point stays.
        let joined = plan(&[8]);
        assert_eq!(joined.points[joined.node_point[8].unwrap()], nodes[8]);
    }

    fn distance_to_line(p: DVec2, line: &[DVec2]) -> f64 {
        line.windows(2)
            .map(|w| {
                let d = w[1] - w[0];
                let t = ((p - w[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                p.distance(w[0] + d * t)
            })
            .fold(f64::INFINITY, f64::min)
    }

    fn plan(max_shift: f64, fixed: &[usize]) -> Plan {
        let nodes = zigzag();
        let rule = SpanRule {
            smoothing: 12.0,
            max_shift,
        };
        let mut pin = vec![false; nodes.len()];
        fixed.iter().for_each(|&i| pin[i] = true);
        smooth_plan(&nodes, &[rule; 19], &pin, &vec![false; nodes.len()], 3.0)
    }

    #[test]
    fn shift_from_original_nodes_is_limited() {
        for limit in [0.5, 1.5, 3.0] {
            let p = plan(limit, &[]);
            let worst = zigzag()
                .iter()
                .map(|&n| distance_to_line(n, &p.points))
                .fold(0.0, f64::max);
            // 3 m chords cut a few centimetres inside the curve.
            assert!(worst <= limit + 0.1, "limit {limit}, moved {worst}");
            assert!(worst > limit * 0.5, "smoothing had no effect");
        }
    }

    #[test]
    fn fixed_nodes_and_ends_stay_exactly_in_place() {
        let p = plan(3.0, &[7]);
        let nodes = zigzag();
        for n in [0, 7, 19] {
            assert_eq!(p.points[p.node_point[n].unwrap()], nodes[n]);
        }
        assert_eq!(p.interval_span.len(), p.points.len() - 1);
    }

    #[test]
    fn spacing_is_even() {
        let p = plan(2.0, &[]);
        for w in p.points.windows(2) {
            let d = w[0].distance(w[1]);
            assert!((2.5..3.5).contains(&d), "{d}");
        }
    }
}
