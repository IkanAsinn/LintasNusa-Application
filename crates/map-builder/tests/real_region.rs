//! The same checks on the real stretches. Their sources are too large for
//! Git, so without them (see `docs/ROADMAP.md`) there is nothing to check.
//!
//! `cargo test --release -p map-builder --test real_region -- --ignored`

mod common;

use common::port::*;
use common::*;
use glam::DVec2;
use map_format::LaneRef;
use map_format::sea::{Quay, ferry_course};
use std::sync::OnceLock;

/// Every check on one region. `$step` is the highest wall allowed between
/// roads close to each other, in metres. `$cut` is the share of the mapped roads
/// that only roads outside the region, or too small for it, connect to the rest.
macro_rules! checks {
    ($name:ident, $osm:expr, $step:literal, $cut:literal) => {
        mod $name {
            use super::*;

            pub fn region() -> &'static Region {
                static REGION: OnceLock<Region> = OnceLock::new();
                REGION.get_or_init(|| load(stringify!($name)))
            }

            #[test]
            #[ignore = "needs the raw data"]
            fn neighbouring_chunks_fit_together() {
                check_neighbours(region());
                check_triangles(region());
            }

            #[test]
            #[ignore = "needs the raw data"]
            fn road_pieces_join_exactly() {
                check_joints(region());
                check_lane_steps(region());
            }

            #[test]
            #[ignore = "needs the raw data"]
            fn there_is_road_under_every_lane() {
                check_lane_ground(region());
                check_lane_walls(region());
            }

            #[test]
            #[ignore = "needs the raw data"]
            fn wheels_meet_no_steps() {
                check_lane_bumps(region());
            }

            #[test]
            #[ignore = "needs the raw data"]
            fn terrain_never_covers_the_pavement() {
                check_clearance(region(), $step);
            }

            #[test]
            #[ignore = "needs the raw data"]
            fn village_things_stay_off_the_pavement() {
                check_village(region());
            }

            #[test]
            #[ignore = "needs the raw data"]
            fn gates_and_signs_stand_beside_the_lanes() {
                check_roadside(region());
            }

            #[test]
            #[ignore = "needs the raw data"]
            fn roads_lie_where_the_map_has_them() {
                check_against_source(region(), &$osm, $cut);
            }
        }
    };
}

checks!(bakauheni, ["lampung.osm.pbf"], 3.0, 0.01);
checks!(merak, ["banten.osm.pbf", "jakarta.osm.pbf"], 3.0, 0.03);
checks!(sitinjau, ["sitinjau-lauik.osm.gz"], 3.0, 0.05);

#[test]
#[ignore = "needs the raw data"]
fn yards_fit_into_the_real_ports() {
    for region in [bakauheni::region(), merak::region()] {
        check_yard_ground(region);
        check_basin(region);
        check_yard_road(region);
        check_yard_buildings(region);
        check_yard_gaps(region);
    }
}

/// From the yard far away and back again, with lanes only.
#[test]
#[ignore = "needs the raw data"]
fn lanes_lead_into_the_yards_and_out_of_them() {
    use std::collections::{HashMap, HashSet};
    for region in [bakauheni::region(), merak::region()] {
        let port = port(region);
        // Ends of all lanes, as seen from the port, and what follows on them.
        let mut lanes: HashMap<LaneRef, ([DVec2; 2], Vec<LaneRef>)> = HashMap::new();
        for (id, chunk) in &region.chunks {
            for lane in &chunk.lanes {
                let key = LaneRef {
                    chunk: (id.x, id.y),
                    lane: lane.lane,
                    piece: lane.piece,
                };
                let ends = [0, lane.points.len() - 1]
                    .map(|i| local(port, lane.points[i].to_world(id.origin()).plane()));
                lanes.insert(key, (ends, lane.next.clone()));
            }
        }
        let gate = |p: DVec2| p.distance(DVec2::new(0.0, -150.0)) < 4.0;
        let find = |end: usize| {
            let mut found = lanes.iter().filter(|(_, l)| gate(l.0[end]));
            *found.next().expect("a lane at the yard").0
        };
        let mut before: HashMap<LaneRef, Vec<LaneRef>> = HashMap::new();
        for (key, lane) in &lanes {
            for next in &lane.1 {
                before.entry(*next).or_default().push(*key);
            }
        }
        let reach = |from: LaneRef, next: &dyn Fn(LaneRef) -> Vec<LaneRef>| {
            let (mut seen, mut open) = (HashSet::from([from]), vec![from]);
            while let Some(lane) = open.pop() {
                open.extend(next(lane).into_iter().filter(|&n| seen.insert(n)));
            }
            seen
        };
        let out = reach(find(0), &|l| lanes[&l].1.clone());
        let back = reach(find(1), &|l| before.get(&l).cloned().unwrap_or_default());
        let furthest = |set: &mut dyn Iterator<Item = &LaneRef>| {
            set.map(|l| lanes[l].0[0].length()).fold(0.0, f64::max) / 1000.0
        };
        let [away, home, round] = [
            furthest(&mut out.iter()),
            furthest(&mut back.iter()),
            furthest(&mut out.intersection(&back)),
        ];
        println!(
            "{}: {away:.1} km out, {home:.1} km in, {round:.1} km and back",
            port.name
        );
        assert!(round > 3.0);
    }
}

/// Along the whole way of the ferry, in both directions.
#[test]
#[ignore = "needs the raw data"]
fn the_ferry_keeps_clear_of_land() {
    let regions = [bakauheni::region(), merak::region()];
    // Both coasts of the strait.
    let corner = |lat, lon| geo::LatLon { lat, lon };
    let wanted = map_builder::pbf::Wanted {
        area: map_builder::osm::Area([corner(-6.1, 105.6), corner(-5.7, 106.1)]),
        along: None,
        shorten: None,
    };
    let files = ["lampung", "banten"];
    let files = files.map(|f| source_dir("raw/osm").join(f).with_extension("osm.pbf"));
    let osm = map_builder::pbf::read(&files, &wanted).unwrap();
    for [from, to] in [regions, [regions[1], regions[0]]] {
        let [here, there] = [from, to].map(|r| r.built.manifest.island.projection());
        assert_eq!(port(from).to_port, 0);
        let across = Quay::from(port(to)).mapped(|p| here.forward(there.inverse(p)));
        let course = ferry_course(&Quay::from(port(from)), &across);
        let mut land = Vec::new();
        for way in &osm.ways {
            // Piers and breakwaters stop a ship as well.
            let stops = way.tag("natural") == Some("coastline")
                || matches!(way.tag("man_made"), Some("breakwater" | "pier"));
            if stops {
                let nodes = way.nodes.iter().filter_map(|n| osm.nodes.get(n));
                let points: Vec<DVec2> = nodes.map(|&p| here.forward(p)).collect();
                land.extend(points.windows(2).map(|w| [w[0], w[1]]));
            }
        }
        // Neither coast is missing.
        let ends = [course[0], course[course.len() - 1]];
        for e in ends {
            assert!(land.iter().any(|l| l[0].distance(e) < 1000.0));
        }
        let (mut nearest, mut at, mut length) = (f64::INFINITY, DVec2::ZERO, 0.0);
        for w in course.windows(2) {
            let step = w[0].distance(w[1]);
            length += step;
            for i in 0..(step / 20.0).ceil() as usize {
                let p = w[0].lerp(w[1], i as f64 * 20.0 / step);
                // At the berth it lies next to a pier.
                if ends.iter().any(|e| e.distance(p) < 250.0) {
                    continue;
                }
                for [a, b] in &land {
                    let d = *b - *a;
                    let t = (p - *a).dot(d) / d.length_squared().max(1e-9);
                    let away = p.distance(*a + d * t.clamp(0.0, 1.0));
                    if away < nearest {
                        (nearest, at) = (away, p);
                    }
                }
            }
        }
        let tightest = course
            .windows(3)
            .map(|w| (w[1] - w[0], w[2] - w[1]))
            .filter(|(u, v)| u.length() > 1.0 && v.length() > 1.0)
            .map(|(u, v)| u.length().min(v.length()) / u.angle_to(v).abs().max(1e-12))
            .fold(f64::INFINITY, f64::min);
        println!(
            "{} to {}: {:.1} km, bends of {tightest:.0} m, {nearest:.0} m from land at {}",
            from.built.manifest.name,
            to.built.manifest.name,
            length / 1000.0,
            from.describe(at)
        );
        assert!(nearest > 100.0 && tightest > 230.0);
    }
}

/// The source itself, without what the build adds to it.
fn read_around(r: &Region, paths: &[std::path::PathBuf]) -> map_builder::osm::OsmData {
    use map_builder::{osm, pbf};
    if let [path] = paths
        && path.extension().is_none_or(|e| e != "pbf")
    {
        return osm::read(path).unwrap();
    }
    let projection = r.built.manifest.island.projection();
    let origins = r.chunks.keys().map(|id| id.origin());
    let (low, high) = origins.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), p| {
        (a.min(p), b.max(p + geo::CHUNK_SIZE))
    });
    let wanted = pbf::Wanted {
        area: osm::Area([low, high].map(|p| projection.inverse(p))),
        along: None,
        shorten: None,
    };
    pbf::read(paths, &wanted).unwrap()
}

/// Points of the source every few metres against the finished centre lines.
fn check_against_source(r: &Region, osm: &[&str], cut_off: f64) {
    use geo::ChunkId;
    let island = r.built.manifest.island;
    let projection = island.projection();
    let paths: Vec<_> = osm.iter().map(|f| source_dir("raw/osm").join(f)).collect();
    let osm = read_around(r, &paths);
    let mut stations: std::collections::HashMap<ChunkId, Vec<[glam::DVec2; 2]>> =
        Default::default();
    for road in &r.built.roads {
        for pair in road.stations.windows(2) {
            let id = ChunkId::containing(island, pair[0].pos);
            stations
                .entry(id)
                .or_default()
                .push([pair[0].pos, pair[1].pos]);
        }
    }
    let wanted = ["motorway", "trunk", "primary", "secondary", "tertiary"];
    let (mut offsets, mut missing, mut length) = (Vec::new(), Vec::new(), 0.0);
    for way in &osm.ways {
        let class = way.tag("highway").unwrap_or("");
        if !wanted.contains(&class.trim_end_matches("_link")) {
            continue;
        }
        let nodes = way.nodes.iter().filter_map(|n| osm.nodes.get(n));
        let points: Vec<_> = nodes.map(|&p| projection.forward(p)).collect();
        for pair in points.windows(2) {
            let steps = (pair[0].distance(pair[1]) / 5.0).ceil().max(1.0);
            for i in 0..steps as usize {
                let p = pair[0].lerp(pair[1], i as f64 / steps);
                let id = ChunkId::containing(island, p);
                if !r.chunks.contains_key(&id) {
                    continue;
                }
                let around = (-1..=1).flat_map(|x| (-1..=1).map(move |y| id.offset(x, y)));
                let near = around.filter_map(|id| stations.get(&id)).flatten();
                let off = near
                    .map(|[a, b]| {
                        let d = *b - *a;
                        let t = (p - *a).dot(d) / d.length_squared().max(1e-9);
                        p.distance(*a + d * t.clamp(0.0, 1.0))
                    })
                    .fold(f64::INFINITY, f64::min);
                length += pair[0].distance(pair[1]) / steps;
                if off > 25.0 {
                    missing.push(p);
                } else {
                    offsets.push((off, p));
                }
            }
        }
    }
    offsets.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = |share: f64| offsets[((offsets.len() - 1) as f64 * share) as usize].0;
    println!(
        "{:.1} km, {} points: median {:.2} m, 95% {:.2} m, 99% {:.2} m, largest {:.2} m at {}; {:.1}% not built, first at {:?}",
        length / 1000.0,
        offsets.len(),
        at(0.5),
        at(0.95),
        at(0.99),
        at(1.0),
        r.describe(offsets[offsets.len() - 1].1),
        100.0 * missing.len() as f64 / (missing.len() + offsets.len()) as f64,
        missing.first().map(|&p| r.describe(p)),
    );
    assert!(at(0.5) < 0.5 && at(0.99) < 3.0);
    assert!((missing.len() as f64) < cut_off * offsets.len() as f64);
}
