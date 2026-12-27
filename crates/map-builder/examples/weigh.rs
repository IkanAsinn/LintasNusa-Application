use map_builder::osm::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    map_builder::clock::start();
    let p = map_builder::build::plan_roads(
        std::path::Path::new(&dir),
        &map_builder::config::RoadDefaults::load(None).unwrap(),
    )
    .unwrap();
    let o: &OsmData = &p.osm;
    let str_ = |t: &Tags| {
        t.iter()
            .map(|(k, v)| 48 + 16.max(k.len()) + 16.max(v.len()))
            .sum::<usize>()
    };
    let mb = |b: usize| b >> 20;
    println!("nodes {} = {} MB", o.nodes.len(), mb(o.nodes.len() * 32));
    println!(
        "node tags {} = {} MB",
        o.node_tags.len(),
        mb(o.node_tags.values().map(|t| 40 + str_(t)).sum())
    );
    println!(
        "buildings {} = {} MB",
        o.buildings.len(),
        mb(o.buildings.len() * std::mem::size_of_val(&o.buildings[0]))
    );
    for (name, f) in [
        (
            "land",
            (|w: &Way| w.tag("natural").or(w.tag("landuse")).is_some()) as fn(&Way) -> bool,
        ),
        ("highway", |w| w.tag("highway").is_some()),
        ("building", |w| w.tag("building").is_some()),
        ("all", |_| true),
    ] {
        let w: Vec<&Way> = o.ways.iter().filter(|w| f(w)).collect();
        println!(
            "{name} {} nodes {} MB, {} MB",
            w.len(),
            mb(w.iter().map(|w| w.nodes.capacity() * 8).sum()),
            mb(w.iter().map(|w| 56 + str_(&w.tags)).sum())
        );
    }
    println!(
        "roads {} stations {}",
        p.roads.len(),
        p.roads.iter().map(|r| r.stations.len()).sum::<usize>()
    );
    std::process::exit(0);
}

#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;
