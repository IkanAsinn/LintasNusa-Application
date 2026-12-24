//! Writes what a finished map has around places, one thing per line, for
//! drawing: `around data/build/merak lat,lon ...`
use geo::{ChunkId, LatLon};
use glam::{DVec2, Vec3};
use map_builder::build::{read_chunk, read_manifest};
use map_format::*;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("map folder?");
    let dir = std::path::Path::new(&dir);
    let manifest = read_manifest(dir).unwrap();
    for place in args {
        let v: Vec<f64> = place.split(',').filter_map(|v| v.parse().ok()).collect();
        let island = manifest.island;
        let p = island.projection().forward(LatLon::new(v[0], v[1]));
        println!("place {place} {} {}", p.x, p.y);
        let home = ChunkId::containing(island, p);
        for id in (-1..=1).flat_map(|x| (-1..=1).map(move |y| home.offset(x, y))) {
            let Ok(chunk) = read_chunk(dir, id) else {
                continue;
            };
            let origin = id.origin();
            let line = |kind: &str, points: Vec<[f64; 3]>| {
                if points
                    .iter()
                    .all(|q| DVec2::new(q[0], q[1]).distance(p) > 90.0)
                {
                    return;
                }
                let at = |q: &[f64; 3]| format!("{:.2} {:.2} {:.2}", q[0] - p.x, q[1] - p.y, q[2]);
                println!(
                    "{kind} {}",
                    points.iter().map(at).collect::<Vec<_>>().join(" ")
                );
            };
            let world = |t: [Vec3; 3]| {
                let to = |q| geo::WorldPos::from_local(q, origin);
                t.map(to).map(|q| [q.east, q.north, q.up]).to_vec()
            };
            for strip in &chunk.roads {
                let bridge = strip.stations.iter().any(|s| s.has(station_flags::BRIDGE));
                let kind = if bridge { "bridge" } else { "road" };
                road_mesh(strip)
                    .triangles()
                    .for_each(|t| line(kind, world(t)));
            }
            for patch in &chunk.junctions {
                junction_mesh(patch)
                    .triangles()
                    .for_each(|t| line("mouth", world(t)));
            }
            rail_walls(&chunk.rails)
                .triangles()
                .for_each(|t| line("rail", world(t)));
            for lane in &chunk.lanes {
                let points = lane.points.iter().map(|q| q.to_world(origin));
                line("lane", points.map(|q| [q.east, q.north, q.up]).collect());
            }
        }
    }
}
