//! Lists the roads around places: `inspect data/bakauheni lat,lon ...`
use geo::LatLon;
use map_builder::{build::plan_roads, config::RoadDefaults};
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let source = args.next().ok_or("source folder?")?;
    let plan = plan_roads(source.as_ref(), &RoadDefaults::load(None)?)?;
    for place in args {
        let v: Vec<f64> = place.split(',').filter_map(|v| v.parse().ok()).collect();
        let p = plan
            .source
            .island
            .projection()
            .forward(LatLon::new(v[0], v[1]));
        println!("== {place}");
        for o in plan.overpasses.iter().filter(|o| o.at.distance(p) < 600.0) {
            println!(
                "over: {} over {} clear {:.1} at {:.0} m",
                o.upper,
                o.lower,
                o.clearance,
                o.at.distance(p)
            );
        }
        for (r, road) in plan.roads.iter().enumerate() {
            let n = road.nearest_in(0..road.intervals.len(), p);
            if n.distance > 40.0 {
                continue;
            }
            let a = road.attrs(n.interval, &plan.network.attrs);
            println!("road {r} way {} {:?} link={} oneway={} bridge={} hw={:.1} dist={:.1} station {}/{} drawn={:?} mouths={:?} open={:?} merges={:?}", a.way, a.class, a.link, a.oneway, a.bridge, a.half_width, n.distance, n.interval, road.intervals.len(), road.drawn, road.mouths.iter().filter(|m| m.stations[0] <= n.interval+20 && m.stations[1]+20 >= n.interval).collect::<Vec<_>>(), road.openings.iter().filter(|m| m.stations[0] <= n.interval+20 && m.stations[1]+20 >= n.interval).collect::<Vec<_>>(), road.merges);
            let show = |i: usize| {
                let s = &road.stations[i];
                format!(
                    "{i}:{:.1}/{:.1}{}",
                    s.up,
                    road.ground[i],
                    if i < road.intervals.len() && road.attrs(i, &plan.network.attrs).bridge {
                        "B"
                    } else {
                        ""
                    }
                )
            };
            let from = n.interval.saturating_sub(24);
            let to = (n.interval + 24).min(road.stations.len() - 1);
            println!(
                "   {}",
                (from..=to)
                    .step_by(3)
                    .map(show)
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
    }
    Ok(())
}
