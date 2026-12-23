//! Smooth plan (top-down shape) of a road through its OSM nodes.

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
    let (base, node_index) = catmull_rom(nodes, 1.0);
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
