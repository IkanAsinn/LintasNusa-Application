//! Profile of the longest road of a way: `climb data/sitinjau WAY [step]`.
//! Columns: metres along, place, ground, road, grade over 20 m, radius, width.
use map_builder::{build::plan_roads, config::RoadDefaults};

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [source, way, ..] = &a[..] else {
        return Err("climb SOURCE WAY [STEP]".into());
    };
    let step: f64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let plan = plan_roads(source.as_ref(), &RoadDefaults::load(None)?)?;
    let projection = plan.source.island.projection();
    let attrs = &plan.network.attrs;
    let has = |r: &map_builder::road::Road| {
        let mine = |&&(a, _): &&(usize, bool)| attrs[a].way.to_string() == *way;
        r.intervals.iter().filter(mine).count()
    };
    let road = plan.roads.iter().max_by_key(|r| has(r)).ok_or("no roads")?;
    let s = &road.stations;
    let at = |along: f64| s.partition_point(|p| p.along < along).min(s.len() - 1);
    let mut next = 0.0;
    for i in 0..s.len() {
        if s[i].along < next {
            continue;
        }
        next += step;
        let (b, c) = (at(s[i].along - 10.0), at(s[i].along + 10.0));
        let grade = (s[c].up - s[b].up) / (s[c].along - s[b].along).max(0.1);
        let (p, q, r) = (s[b].pos, s[i].pos, s[c].pos);
        let area = (q - p).perp_dot(r - p).abs();
        let radius = p.distance(q) * q.distance(r) * r.distance(p) / (2.0 * area).max(1e-9);
        let place = projection.inverse(q);
        let w = road.attrs(i.min(road.intervals.len() - 1), attrs);
        println!(
            "{:6.0} {:.5},{:.5} {:7.1} {:7.1} {:6.1}% R{:5.0} w{:.1} {}{}",
            s[i].along,
            place.lat,
            place.lon,
            road.ground[i],
            s[i].up,
            grade * 100.0,
            radius.min(9999.0),
            2.0 * s[i].half_width,
            w.way,
            if w.bridge { " bridge" } else { "" }
        );
    }
    Ok(())
}
