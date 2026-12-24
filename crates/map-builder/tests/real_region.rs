//! The same checks on the first real stretch. Its sources are too large for
//! Git, so without them (see `docs/ROADMAP.md`) there is nothing to check.
//!
//! `cargo test --release -p map-builder --test real_region -- --ignored`

mod common;

use common::*;
use std::sync::OnceLock;

fn region() -> &'static Region {
    static REGION: OnceLock<Region> = OnceLock::new();
    REGION.get_or_init(|| load("bakauheni"))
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
}

#[test]
#[ignore = "needs the raw data"]
fn terrain_never_covers_the_pavement() {
    // Walls of up to 3.7 m stand between roads close to each other.
    check_clearance(region(), 3.0);
}

#[test]
#[ignore = "needs the raw data"]
fn village_things_stay_off_the_pavement() {
    check_village(region());
}

/// Points of the source every few metres against the finished centre lines.
#[test]
#[ignore = "needs the raw data"]
fn roads_lie_where_the_map_has_them() {
    use geo::ChunkId;
    let r = region();
    let island = r.built.manifest.island;
    let projection = island.projection();
    let path = source_dir("bakauheni").join("../raw/osm/selat-sunda.osm.gz");
    let osm = map_builder::osm::read(&path).unwrap();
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
    // One mapped road is not connected to any other.
    assert!((missing.len() as f64) < 0.01 * offsets.len() as f64);
}
