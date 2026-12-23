//! Traffic on the whole sample island: bends, slopes, the bridge, the village
//! road for one car at a time and the junction.

mod common;

use common::*;
use glam::{DVec2, DVec3};
use map_builder::{build::build_region, config::RoadDefaults};
use map_format::LaneKind;
use std::collections::{BTreeMap, BTreeSet};
use traffic_core::{Eye, Traffic};

fn island() -> Traffic {
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/sample");
    let built = build_region(source.as_ref(), &RoadDefaults::load(None).unwrap()).unwrap();
    let mut t = Traffic::new(
        config(),
        std::env::var("SEED")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(11),
    );
    for c in &built.chunks {
        t.graph.add_chunk(c.id, &c.lanes, &c.signals);
    }
    t
}

/// Drives that together follow every lane of the island.
fn drives(t: &Traffic) -> Vec<Vec<DVec3>> {
    let mut seen = BTreeSet::new();
    let mut drives = Vec::new();
    for start in t.graph.lanes().filter(|l| l.kind == LaneKind::Drive) {
        let mut lane = start;
        let mut points = Vec::new();
        while seen.insert(lane.at) {
            points.extend(&lane.points[usize::from(!points.is_empty())..]);
            match lane.next.first().and_then(|&n| t.graph.lane(n)) {
                Some(next) => lane = next,
                None => break,
            }
        }
        if points.len() > 150 {
            drives.push(points);
        }
    }
    drives
}

#[test]
fn a_tour_of_the_island_without_a_scratch() {
    let mut t = island();
    let drives = drives(&t);
    t.level = 3;
    let mut watch = Watch::default();
    let mut speeds: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let mut stood: f64 = 0.0;
    let ids: Vec<String> = t.config.kinds.iter().map(|k| k.id.clone()).collect();
    let started = std::time::Instant::now();
    let mut steps = 0;
    for points in &drives {
        println!("{} points", points.len());
        let eye = |i: usize| Eye {
            position: points[i],
            direction: (points[i + 1] - points[i])
                .truncate()
                .normalize_or(DVec2::Y),
        };
        t.fill(eye(0), 7.0, &[]);
        // About 20 m/s along the points.
        for i in 0..(points.len() - 2) * 3 {
            steps += 1;
            t.update(STEP, eye(i / 3), 7.0, &[]);
            watch.look(&t);
            for v in &t.vehicles {
                if v.stood_for() > stood {
                    stood = v.stood_for();
                    if stood > 60.0 {
                        println!("{} stands at {:.0}", ids[v.kind], v.front_axle);
                    }
                }
                assert!(v.front_axle.is_finite() && v.rear_axle.is_finite());
                if i % 30 == 0 {
                    speeds.entry(&ids[v.kind]).or_default().push(v.speed * 3.6);
                }
            }
        }
    }
    println!(
        "{steps} steps in {:.1} s, {} overtakes, longest stand {stood:.0} s, wrong side {:.1} %",
        started.elapsed().as_secs_f64(),
        watch.overtaken,
        100.0 * watch.wrong_side as f64 / watch.seen as f64
    );
    for (id, s) in &speeds {
        let mean = s.iter().sum::<f64>() / s.len() as f64;
        println!("{id}: {mean:.0} km/h on average, {} samples", s.len());
    }
    assert_eq!(watch.touched, Vec::<String>::new());
    assert!(stood < 60.0, "somebody stood for {stood} s");
    assert!(watch.seen > steps * 10);
}
