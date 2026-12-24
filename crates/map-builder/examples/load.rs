//! What stands in the chunks around a place: `load data/build/bakauheni east,north`
use glam::DVec2;
use map_format::*;
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let v: Vec<f64> = a[1].split(',').filter_map(|v| v.parse().ok()).collect();
    let (mut kinds, mut n, mut patches, mut stations) = (BTreeMap::new(), 0, 0, 0);
    for f in std::fs::read_dir(format!("{}/chunks", a[0])).unwrap() {
        let c = decode_chunk(&std::fs::read(f.unwrap().path()).unwrap()).unwrap();
        if (c.id.origin() + 256.0).distance(DVec2::new(v[0], v[1])) > 1800.0 {
            continue;
        }
        n += 1;
        patches += c.terrain.patches.len();
        stations += c.roads.iter().map(|r| r.stations.len()).sum::<usize>();
        for o in &c.objects {
            *kinds.entry(format!("{:?}", o.kind)).or_insert(0) += 1;
        }
    }
    println!("{n} chunks, {patches} patches, {stations} stations, {kinds:?}");
}
