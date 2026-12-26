//! Writes what a finished map has around places, one thing per line, for
//! drawing: `around data/build/merak lat,lon ...` or `east,north ...`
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
        // Large numbers are metres on the map, as the drive test prints them.
        let p = if v[0].abs() > 1000.0 {
            DVec2::new(v[0], v[1])
        } else {
            island.projection().forward(LatLon::new(v[0], v[1]))
        };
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
            for strip in &chunk.roads {
                bridge_sides_mesh(strip)
                    .triangles()
                    .for_each(|t| line("side", world(t)));
            }
            for patch in &chunk.junctions {
                junction_mesh(patch)
                    .triangles()
                    .for_each(|t| line("mouth", world(t)));
            }
            terrain_mesh(&chunk.terrain)
                .triangles()
                .for_each(|t| line("ground", world(t)));
            rail_walls(&chunk.rails)
                .triangles()
                .for_each(|t| line("rail", world(t)));
            let thing = |what: String, q: QPoint| {
                let q = q.to_world(origin);
                let (east, north) = (q.east - p.x, q.north - p.y);
                if east.hypot(north) < 90.0 {
                    println!("object {east:.2} {north:.2} {:.2} {what}", q.up);
                }
            };
            for o in &chunk.objects {
                thing(format!("{:?} {:?}", o.kind, o.size_cm), o.position);
            }
            for s in &chunk.signs {
                thing(format!("sign {:?}", s.kind), s.position);
            }
            for t in &chunk.tolls {
                thing("toll".into(), t.position);
            }
            for h in chunk.signals.iter().flat_map(|s| &s.heads) {
                thing(format!("light {} {}", h.group, h.over_road), h.position);
            }
            for lane in &chunk.lanes {
                let points = lane.points.iter().map(|q| q.to_world(origin));
                line("lane", points.map(|q| [q.east, q.north, q.up]).collect());
            }
        }
    }
}
