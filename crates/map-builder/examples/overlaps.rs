//! Lists where roads cover each other at different heights: `overlaps data/merak`
use map_builder::{build::plan_roads, config::RoadDefaults};
use std::collections::BTreeMap;
fn main() -> Result<(), String> {
    let source = std::env::args().nth(1).ok_or("source folder?")?;
    let plan = plan_roads(source.as_ref(), &RoadDefaults::load(None)?)?;
    let roads = &plan.roads;
    let projection = plan.source.island.projection();
    let mut cells: BTreeMap<[i64; 2], Vec<(usize, usize)>> = BTreeMap::new();
    for (r, road) in roads.iter().enumerate() {
        for i in 0..road.intervals.len() {
            let c = (road.stations[i].pos / 20.0).floor().as_i64vec2();
            cells.entry(c.to_array()).or_default().push((r, i));
        }
    }
    let mut all = 0;
    for (c, road) in roads.iter().enumerate() {
        let mut runs: BTreeMap<usize, Vec<(usize, f64, f64)>> = BTreeMap::new();
        for (i, s) in road.stations.iter().enumerate() {
            let at = (s.pos / 20.0).floor().as_i64vec2();
            let mut best: BTreeMap<usize, (f64, usize)> = BTreeMap::new();
            for x in -1..=1 {
                for y in -1..=1 {
                    for &(r, k) in cells.get(&[at.x + x, at.y + y]).into_iter().flatten() {
                        let d = roads[r].nearest_on(k, s.pos).distance;
                        if (r > c || r == c && k > i + 40) && best.get(&r).is_none_or(|b| d < b.0) {
                            best.insert(r, (d, k));
                        }
                    }
                }
            }
            for (r, (_, k)) in best {
                let n = roads[r].nearest_on(k, s.pos);
                let o = roads[r].at(k, n.t);
                let over = s.half_width + o.half_width - n.distance;
                if over < 0.4 || s.right.dot(o.right).abs() < 0.8 {
                    continue;
                }
                let share = ((n.distance + s.half_width - o.half_width) / 2.0).max(0.0);
                let side = (o.pos - s.pos).dot(s.right).signum();
                let p = s.offset(side * share);
                let own = s.up
                    + share
                        * if side > 0.0 {
                            s.right_slope
                        } else {
                            s.left_slope
                        };
                let m = roads[r].nearest_on(k, p);
                let step = own - roads[r].surface(&m);
                if (0.3..4.5).contains(&step.abs()) {
                    runs.entry(r).or_default().push((i, step, over));
                }
            }
        }
        for (r, run) in runs {
            let worst = run.iter().max_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
            let p = projection.inverse(road.stations[worst.0].pos);
            let steps = run.iter().map(|s| s.1);
            let a = road.attrs(worst.0.min(road.intervals.len() - 1), &plan.network.attrs);
            println!(
                "{:.6},{:.6} roads {c} {r} {:?}{} {} stations {}..{} of {}, step {:.1}..{:.1}, over {:.1}, merges {:?} {:?}",
                p.lat,
                p.lon,
                a.class,
                if a.link { " link" } else { "" },
                run.len(),
                run[0].0,
                run[run.len() - 1].0,
                road.stations.len(),
                steps.clone().fold(f64::INFINITY, f64::min),
                steps.fold(-99.0, f64::max),
                worst.2,
                road.merges.map(|m| m.map(|m| (m.main, m.parts))),
                roads[r].merges.map(|m| m.map(|m| (m.main, m.parts))),
            );
            all += run.len();
        }
    }
    println!("{all} stations");
    Ok(())
}
