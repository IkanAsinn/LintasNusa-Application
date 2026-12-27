//! Lists the roads around places: `inspect data/bakauheni lat,lon ...`
//! or `east,north ...`
use geo::LatLon;
use map_builder::{build::plan_roads, config::RoadDefaults};
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let source = args.next().ok_or("source folder?")?;
    let plan = plan_roads(source.as_ref(), &RoadDefaults::load(None)?)?;
    for low in [2.0, 4.0, 5.0, 5.5, 5.9, 6.2] {
        let n = plan.overpasses.iter().filter(|o| o.clearance < low);
        println!("{} crossings below {low} m", n.count());
    }
    for place in args {
        let v: Vec<f64> = place.split(',').filter_map(|v| v.parse().ok()).collect();
        let projection = plan.source.island.projection();
        let p = if v[0].abs() < 90.0 {
            projection.forward(LatLon::new(v[0], v[1]))
        } else {
            glam::DVec2::new(v[0], v[1])
        };
        println!("== {place}");
        for (r, road) in plan.roads.iter().enumerate() {
            let n = road.nearest_in(0..road.intervals.len(), p);
            if n.distance > 30.0 {
                continue;
            }
            let a = road.attrs(n.interval, &plan.network.attrs);
            let s = road.at(n.interval, n.t);
            let ends = [n.interval, road.intervals.len() - n.interval];
            let ahead = s.forward();
            println!(
                "{r:5} way {:10} {:?}{}{} w{:.1} off {:5.1} up {:5.1} ground {:5.1} dir {:4.0} from ends {ends:?} merges {:?}",
                a.way,
                a.class,
                if a.link { " link" } else { "" },
                if a.bridge { " BRIDGE" } else { "" },
                2.0 * s.half_width,
                n.distance,
                road.surface(&n),
                road.ground[n.interval],
                ahead.x.atan2(ahead.y).to_degrees(),
                road.merges.map(|m| m.map(|m| (m.main, m.opens, m.parts))),
            );
        }
        for (c, o) in plan.network.crossings.iter().zip(&plan.overpasses) {
            if c.at.distance(p) < 60.0 {
                let away = c.at - p;
                println!(
                    "      {} over {} at {:.0},{:.0}, {:.0} m and {:.0} m along, room {:.1}",
                    c.upper, c.lower, away.x, away.y, c.along[0], c.along[1], o.clearance
                );
            }
        }
    }
    Ok(())
}
