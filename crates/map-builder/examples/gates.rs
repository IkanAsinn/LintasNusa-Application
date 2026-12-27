//! Prints where the booths of all toll gates of a finished map stand, each as
//! `east,north`: `gates data/build/java`. They can go to the example `approaches`.
use geo::ChunkId;
use map_builder::build::{read_chunk, read_manifest};

fn main() {
    let dir = std::env::args().nth(1).expect("map folder?");
    let dir = std::path::Path::new(&dir);
    let manifest = read_manifest(dir).unwrap();
    for [x, y] in manifest.chunks {
        let id = ChunkId {
            island: manifest.island,
            x,
            y,
        };
        for gate in read_chunk(dir, id).unwrap().tolls {
            for island in gate.islands.iter().filter(|i| i.booth) {
                let at = island.position.to_world(id.origin());
                println!("{:.1},{:.1}", at.east, at.north);
            }
        }
    }
}
