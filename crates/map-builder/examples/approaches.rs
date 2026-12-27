//! Prints where to begin driving to pass a place on every lane that leads over
//! it: `approaches data/build/java east,north ...`, one per line, for
//! `--drive-test`. A drive begins where the piece of lane under `--start` begins
//! and counts its `--distance` from there, so that is printed too. The places are
//! those the checks of a finished map print.
use geo::ChunkId;
use glam::DVec2;
use map_builder::build::{read_chunk, read_manifest};
use map_format::LaneRef;
use std::collections::{BTreeMap, BTreeSet};

/// Of the lane from the place. A wall can reach into the lanes next to it.
const BESIDE: f64 = 8.0;
/// To drive before the place.
const BEFORE: f64 = 90.0;
/// And after it.
const AFTER: f64 = 150.0;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("map folder?");
    let dir = std::path::Path::new(&dir);
    let manifest = read_manifest(dir).unwrap();
    let projection = manifest.island.projection();
    let mut printed: Vec<DVec2> = Vec::new();
    for place in args {
        let v: Vec<f64> = place.split(',').filter_map(|v| v.parse().ok()).collect();
        let place = DVec2::new(v[0], v[1]);
        let home = ChunkId::containing(manifest.island, place);
        let mut lanes: BTreeMap<LaneRef, Vec<DVec2>> = BTreeMap::new();
        let mut before: BTreeMap<LaneRef, Vec<LaneRef>> = BTreeMap::new();
        for id in (-2..=2).flat_map(|x| (-2..=2).map(move |y| home.offset(x, y))) {
            let Ok(chunk) = read_chunk(dir, id) else {
                continue;
            };
            for lane in &chunk.lanes {
                let key = LaneRef {
                    chunk: (id.x, id.y),
                    lane: lane.lane,
                    piece: lane.piece,
                };
                let at = lane.points.iter();
                lanes.insert(key, at.map(|p| p.to_world(id.origin()).plane()).collect());
                for next in &lane.next {
                    before.entry(*next).or_default().push(key);
                }
            }
        }
        for (key, points) in &lanes {
            let Some(over) = points.iter().position(|p| p.distance(place) < BESIDE) else {
                continue;
            };
            let mut seen = BTreeSet::from([*key]);
            let mut open = vec![(*key, over, 0.0)];
            while let Some((key, mut at, mut driven)) = open.pop() {
                let points = &lanes[&key];
                while at > 0 && driven < BEFORE {
                    driven += points[at].distance(points[at - 1]);
                    at -= 1;
                }
                let earlier = before.get(&key).into_iter().flatten();
                let earlier: Vec<_> = earlier.filter(|k| seen.insert(**k)).collect();
                if driven < BEFORE && !earlier.is_empty() {
                    open.extend(earlier.iter().map(|k| (**k, lanes[k].len() - 1, driven)));
                    continue;
                }
                if printed.iter().all(|p| p.distance(points[at]) > 1.0) {
                    printed.push(points[at]);
                    let start = projection.inverse(points[at]);
                    let piece = points[..=at].windows(2);
                    let begin: f64 = piece.map(|w| w[0].distance(w[1])).sum();
                    println!(
                        "--start={:.6},{:.6} --distance={:.0}",
                        start.lat,
                        start.lon,
                        begin + driven + AFTER
                    );
                }
            }
        }
    }
}
