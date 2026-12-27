//! Lists the sharpest turns of lanes: `turns data/merak`
use map_builder::build::plan_roads;
use map_builder::config::RoadDefaults;
use map_builder::junction::{build_mouths, settle_connectors};
use map_builder::lanes::{build_lanes, cluster_junctions};
use std::collections::BTreeSet;
fn main() -> Result<(), String> {
    let source = std::env::args().nth(1).ok_or("source folder?")?;
    let defaults = RoadDefaults::load(None)?;
    let mut plan = plan_roads(source.as_ref(), &defaults)?;
    let mouths = build_mouths(&plan.network, &mut plan.roads, defaults.corner_radius_m);
    let clusters = cluster_junctions(&plan.network, &plan.roads);
    let mut lanes = build_lanes(&plan.network, &plan.roads, &clusters);
    settle_connectors(&mut lanes, &plan.roads, &mouths);
    let projection = plan.source.island.projection();
    let mut all = Vec::new();
    let mut count = [0; 5];
    for lane in &lanes {
        let p: Vec<_> = lane.points.iter().map(|p| p.plane()).collect();
        let mut worst = (f64::INFINITY, 0);
        for i in 1..p.len().max(1) - 1 {
            let (a, b) = (p[i] - p[i - 1], p[i + 1] - p[i]);
            let r = (a.length() + b.length()) / 2.0 / a.angle_to(b).abs().max(1e-6);
            if r < worst.0 {
                worst = (r, i);
            }
        }
        for (n, limit) in count.iter_mut().zip([2.0, 3.0, 4.0, 5.0, 6.0]) {
            *n += usize::from(worst.0 < limit);
        }
        if worst.0 < 6.0 {
            let g = projection.inverse(p[worst.1]);
            let turn = (p[1] - p[0])
                .angle_to(p[p.len() - 1] - p[p.len() - 2])
                .to_degrees();
            let text = format!(
                "{:.6},{:.6} {:?} {} km/h, {} points, turns {turn:.0}, {:.1} m across, at {}",
                g.lat,
                g.lon,
                lane.kind,
                lane.speed_kmh,
                p.len(),
                p[0].distance(p[p.len() - 1]),
                worst.1
            );
            all.push((
                worst.0,
                text,
                (p[worst.1] / 10.0).floor().as_i64vec2().to_array(),
            ));
        }
    }
    println!(
        "lanes sharper than 2, 3, 4, 5, 6 m: {count:?} of {}",
        lanes.len()
    );
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut seen = BTreeSet::new();
    for (r, text, cell) in all {
        if seen.insert(cell) {
            println!("{r:5.2} m {text}");
        }
    }
    Ok(())
}
