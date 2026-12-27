//! Finds the ways between a node and the nearest main road, for regions that
//! only have main roads: `link data/merak NODE ...`
use map_builder::{build::plan_roads, config::RoadDefaults};
use std::collections::{BTreeMap, BinaryHeap};

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let source = args.next().ok_or("source folder?")?;
    let plan = plan_roads(source.as_ref(), &RoadDefaults::load(None)?)?;
    let osm = &plan.osm;
    let mut next: BTreeMap<i64, Vec<(i64, usize, u64)>> = BTreeMap::new();
    let mut main = std::collections::BTreeSet::new();
    let flat = plan.source.island.projection();
    for (w, way) in osm.ways.iter().enumerate() {
        let Some(class) = way.tags.get("highway") else {
            continue;
        };
        if ["motorway", "trunk", "motorway_link", "trunk_link"].contains(&&class[..]) {
            main.extend(way.nodes.iter().copied());
        }
        for n in way.nodes.windows(2) {
            let [a, b] = [n[0], n[1]].map(|n| flat.forward(osm.nodes[&n]));
            let far = (a.distance(b) * 100.0) as u64;
            next.entry(n[0]).or_default().push((n[1], w, far));
            next.entry(n[1]).or_default().push((n[0], w, far));
        }
    }
    for from in args {
        let from: i64 = from.parse().map_err(|_| "a node number")?;
        let mut heap = BinaryHeap::from([(std::cmp::Reverse(0u64), from, from, 0usize)]);
        let mut before: BTreeMap<i64, (i64, usize)> = BTreeMap::new();
        while let Some((far, node, last, way)) = heap.pop() {
            if before.contains_key(&node) {
                continue;
            }
            before.insert(node, (last, way));
            if main.contains(&node) {
                println!("== {from}: {} m to node {node}", far.0 / 100);
                let mut at = node;
                while at != from {
                    let (last, way) = before[&at];
                    let way = &osm.ways[way];
                    let class = way.tags.get("highway").map(|c| c.to_string());
                    let oneway = way.tags.get("oneway").map(|c| c.to_string());
                    println!("{} {class:?} oneway {oneway:?} at {at}", way.id);
                    at = last;
                }
                break;
            }
            for &(to, way, step) in next.get(&node).into_iter().flatten() {
                heap.push((std::cmp::Reverse(far.0 + step), to, node, way));
            }
        }
    }
    Ok(())
}
