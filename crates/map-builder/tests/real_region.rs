//! The same checks on the real stretches. Their sources are too large for
//! Git, so without them (see `docs/ROADMAP.md`) there is nothing to check.
//!
//! `cargo test --release -p map-builder --test real_region -- --ignored`

mod common;

use common::port::*;
use common::*;
use geo::ChunkId;
use glam::DVec2;
use map_builder::build::{read_chunk, read_manifest};
use map_builder::config::{RegionSource, read_toml};
use map_builder::{in_parallel, osm, pbf};
use map_format::LaneRef;
use map_format::sea::{Quay, ferry_course};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// All chunks of a finished map.
fn chunks_of(name: &str) -> BTreeSet<ChunkId> {
    let dir = map_dir(name);
    let island = read_manifest(&dir).expect("build the map first").island;
    let files = std::fs::read_dir(dir.join("chunks")).unwrap();
    let ids: BTreeSet<ChunkId> = files
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter_map(|f| {
            let (x, y) = f.strip_suffix(".lnc")?.split_once('_')?.1.split_once('_')?;
            Some(ChunkId::new(island, x.parse().ok()?, y.parse().ok()?))
        })
        .collect();
    assert!(ids.len() > 100, "{} chunks", ids.len());
    ids
}

/// Checks on one region after another part of it: a whole island does not fit
/// into memory. `step` is the highest wall allowed between roads close to each
/// other, in metres. `known` is how many places may still be wrong, by kind of
/// fault: interchanges on several levels are not perfect yet, see the roadmap.
fn check(name: &str, step: f64, known: &[(&str, usize)]) {
    /// Chunks along each side of a window.
    const WINDOW: i32 = 12;
    let ids = chunks_of(name);
    let windows: BTreeSet<(i32, i32)> = ids
        .iter()
        .map(|i| (i.x.div_euclid(WINDOW), i.y.div_euclid(WINDOW)))
        .collect();
    let windows: Vec<_> = windows.into_iter().collect();
    let totals = [const { AtomicUsize::new(0) }; 4];
    let bad: Vec<(&str, usize, String)> = in_parallel(&windows, |&(x, y)| {
        let of = |i: ChunkId| (i.x.div_euclid(WINDOW), i.y.div_euclid(WINDOW)) == (x, y);
        let r = window(name, &ids, of);
        let count = |k: usize, n: usize| {
            totals[k].fetch_add(n, Ordering::Relaxed);
        };
        let checks: [(&str, &dyn Fn()); 11] = [
            ("neighbours", &|| count(0, check_neighbours(&r))),
            ("triangles", &|| check_triangles(&r)),
            ("joints", &|| count(1, check_joints(&r))),
            ("lane steps", &|| check_lane_steps(&r)),
            ("lane ground", &|| check_lane_ground(&r)),
            ("lane buried", &|| check_lane_buried(&r)),
            ("lane walls", &|| check_lane_walls(&r)),
            ("lane bumps", &|| check_lane_bumps(&r)),
            ("clearance", &|| count(2, check_clearance(&r, step))),
            ("village", &|| count(3, check_village(&r))),
            ("roadside", &|| check_roadside(&r)),
        ];
        let failed = checks.iter().filter_map(|(what, check)| {
            let error = catch_unwind(AssertUnwindSafe(check)).err()?;
            let text = error.downcast_ref::<String>().cloned();
            let text = text.unwrap_or("an assertion failed".into());
            let places = text.matches(" m at ").count().max(1);
            Some((*what, places, format!("{what}: {text}")))
        });
        failed.collect::<Vec<_>>()
    })
    .concat();
    let totals = totals.map(|t| t.into_inner());
    println!("borders, joints, points, things: {totals:?}");
    let mut found: BTreeMap<&str, usize> = BTreeMap::new();
    for (what, places, text) in &bad {
        *found.entry(what).or_default() += places;
        println!("{text}");
    }
    println!("faults in {name}: {found:?}, known {known:?}");
    let allowed = |what: &str| known.iter().find(|k| k.0 == what).map_or(0, |k| k.1);
    let more = found.iter().filter(|(what, n)| **n > allowed(what));
    let more: Vec<_> = more.collect();
    assert!(more.is_empty(), "more faults than known: {more:?}");
    let least = [100, 100, 1_000_000, 1000];
    assert!(totals.iter().zip(least).all(|(t, l)| *t > l), "{totals:?}");
}

/// `$step` is that of [`check`]. `$cut` is the share of the mapped roads that
/// only roads outside the region, or too small for it, connect to the rest.
/// `$round` is that of [`check_ways_round`].
macro_rules! checks {
    ($name:ident, $osm:expr, $step:literal, $cut:literal, $round:literal, $known:expr) => {
        mod $name {
            use super::*;

            #[test]
            #[ignore = "needs the raw data"]
            fn everything_fits_together() {
                check(stringify!($name), $step, &$known);
            }

            #[test]
            #[ignore = "needs the raw data"]
            fn roads_lie_where_the_map_has_them() {
                check_against_source(stringify!($name), &$osm, $cut);
            }

            #[test]
            #[ignore = "needs the raw data"]
            fn its_port_can_be_used() {
                check_port(stringify!($name));
            }

            #[test]
            #[ignore = "needs the raw data"]
            fn one_can_drive_there_and_back() {
                check_ways_round(stringify!($name), $round);
            }
        }
    };
}

// In the city of Bandar Lampung, on 1,400 km of roads. The rest has none.
const BANDAR_LAMPUNG: [(&str, usize); 3] = [("clearance", 3), ("lane bumps", 4), ("lane walls", 2)];
checks!(
    bakauheni,
    ["lampung.osm.pbf"],
    3.0,
    0.01,
    0.80,
    BANDAR_LAMPUNG
);
// Nearly all of them are in the interchanges of Jakarta, on 5,300 km of roads.
// Lane ground also counts pavement that leans, where one wheel is 15 to 40 cm
// higher or lower than the middle of the lane, and where a ramp leaves the road
// it forks from at another height: -6.1980, 106.8559 is the steepest.
// Lane walls are ramps that leave a viaduct while still beside it.
// On the bare ground of D100 all heights are others: 85 in all, 82 before, with
// four more walls, three more of lane ground and four bumps less.
const JAKARTA: [(&str, usize); 6] = [
    ("clearance", 32),
    ("lane bumps", 13),
    ("lane ground", 9),
    ("lane walls", 11),
    ("roadside", 1),
    ("village", 18),
];
checks!(
    merak,
    ["banten.osm.pbf", "jakarta.osm.pbf"],
    3.0,
    0.03,
    0.92,
    JAKARTA
);
// Clearance is pavement whose edge is 3 m or more above the ground, on all of them.
// On 13,000 km of roads. Lane ground is leaning or stepped pavement too. Most of
// the bumps are steps where ramps join the toll viaducts of Jakarta, see above.
// A car got past the walls and bumps on each of the 106 lanes that lead there.
const JAVA: [(&str, usize); 6] = [
    ("clearance", 28),
    ("lane bumps", 7),
    ("lane ground", 2),
    ("lane walls", 5),
    ("roadside", 3),
    ("village", 15),
];
checks!(
    java,
    [
        "banten.osm.pbf",
        "jakarta.osm.pbf",
        "west_java.osm.pbf",
        "central_java.osm.pbf",
        "yogyakarta.osm.pbf",
        "east_java.osm.pbf"
    ],
    3.0,
    0.03,
    0.93,
    JAVA
);
const SUMATRA: [(&str, usize); 5] = [
    ("clearance", 35),
    ("lane bumps", 2),
    ("lane buried", 1),
    ("lane walls", 1),
    ("village", 1),
];
checks!(
    sumatra,
    [
        "lampung.osm.pbf",
        "south_sumatra.osm.pbf",
        "bengkulu.osm.pbf",
        "jambi.osm.pbf",
        "west_sumatra.osm.pbf",
        "riau.osm.pbf",
        "north_sumatra.osm.pbf",
        "aceh.osm.pbf"
    ],
    3.0,
    0.03,
    0.92,
    SUMATRA
);
checks!(sitinjau, ["west_sumatra.osm.pbf"], 3.0, 0.05, 0.99, []);

/// The ferry port of a map, with the land some kilometres around it.
fn harbour(name: &str) -> Option<Region> {
    let manifest = read_manifest(&map_dir(name)).expect("build the map first");
    let port = manifest.ports.first()?;
    let at = ChunkId::containing(manifest.island, DVec2::new(port.east, port.north));
    let near = |i: ChunkId| (i.x - at.x).abs().max((i.y - at.y).abs()) <= 25;
    Some(window(name, &chunks_of(name), near))
}

/// The yard fits into the real port, and lanes lead from it far away and back.
fn check_port(name: &str) {
    let Some(region) = &harbour(name) else {
        return;
    };
    check_yard_ground(region);
    check_basin(region);
    check_yard_road(region);
    check_yard_buildings(region);
    check_yard_gaps(region);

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
    // Far away they lead out of the window.
    let after = |l: LaneRef| {
        let next = lanes[&l].1.iter().copied();
        next.filter(|n| lanes.contains_key(n)).collect::<Vec<_>>()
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
    let out = reach(find(0), &|l| after(l));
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

/// Along the whole way of the ferry, in both directions.
#[test]
#[ignore = "needs the raw data"]
fn the_ferry_keeps_clear_of_land() {
    let [west, east] = &["bakauheni", "merak"].map(|n| harbour(n).expect("a port"));
    // Both coasts of the strait.
    let corner = |lat, lon| geo::LatLon { lat, lon };
    let wanted = pbf::Wanted {
        area: osm::Area([corner(-6.1, 105.6), corner(-5.7, 106.1)]),
        along: None,
        shorten: None,
        nodes: Vec::new(),
    };
    let files = ["lampung", "banten"];
    let files = files.map(|f| source_dir("raw/osm").join(f).with_extension("osm.pbf"));
    let osm = pbf::read(&files, &wanted).unwrap();
    for [from, to] in [[west, east], [east, west]] {
        let [here, there] = [from, to].map(|r| r.manifest.island.projection());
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
            from.manifest.name,
            to.manifest.name,
            length / 1000.0,
            from.describe(at)
        );
        assert!(nearest > 100.0 && tightest > 230.0);
    }
}

/// Classes of the roads that a region has.
fn classes_of(name: &str) -> Vec<String> {
    let file = source_dir(name).join("region.toml");
    let source: RegionSource = read_toml(&file).unwrap();
    source.roads.expect("a real region names its classes")
}

fn is_road(classes: &[String], tags: &osm::Tags) -> bool {
    let class = tags.get("highway").map_or("", String::as_str);
    classes.iter().any(|c| c == class.trim_end_matches("_link"))
}

/// The roads of the source itself, without what the build adds to them.
fn roads_around(
    island: geo::Island,
    ids: &BTreeSet<ChunkId>,
    paths: &[PathBuf],
    classes: &[String],
) -> osm::OsmData {
    if let [path] = paths
        && path.extension().is_none_or(|e| e != "pbf")
    {
        return osm::read(path).unwrap();
    }
    let projection = island.projection();
    let origins = ids.iter().map(|id| id.origin());
    let (low, high) = origins.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), p| {
        (a.min(p), b.max(p + geo::CHUNK_SIZE))
    });
    let wanted = pbf::Wanted {
        area: osm::Area([low, high].map(|p| projection.inverse(p))),
        along: Some(pbf::Along {
            is_road: &|_, tags| is_road(classes, tags),
            is_left_out: &|_, _| false,
            reach_m: 1.0,
        }),
        shorten: Some(&|way, _| (!is_road(classes, &way.tags)).then_some(None)),
        nodes: Vec::new(),
    };
    pbf::read(paths, &wanted).unwrap()
}

/// How much of the lanes, by length, belongs to one network in which every place
/// can be reached from every other, if one turns round where a road leaves the
/// map. A single junction that is closed one way can cut off a whole province.
fn check_ways_round(name: &str, least: f64) {
    /// Between both sides of a road that ends, in metres.
    const ACROSS: f64 = 40.0;
    let dir = map_dir(name);
    let island = read_manifest(&dir).unwrap().island;
    let all: Vec<ChunkId> = chunks_of(name).into_iter().collect();
    let pieces = in_parallel(&all, |&id| {
        let chunk = read_chunk(&dir, id).unwrap();
        let piece = |l: &map_format::LanePiece| {
            let points: Vec<DVec2> = l
                .points
                .iter()
                .map(|p| p.to_world(id.origin()).plane())
                .collect();
            let length: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
            let next: Vec<_> = l.next.iter().map(|n| (n.chunk, n.lane, n.piece)).collect();
            let ends = [points[0], points[points.len() - 1]];
            let shut = l.junction != map_format::NO_JUNCTION;
            (((id.x, id.y), l.lane, l.piece), next, length, ends, shut)
        };
        chunk.lanes.iter().map(piece).collect::<Vec<_>>()
    })
    .concat();
    let index: HashMap<_, usize> = pieces.iter().enumerate().map(|(i, p)| (p.0, i)).collect();
    let mut next: Vec<Vec<usize>> = pieces
        .iter()
        .map(|p| p.1.iter().filter_map(|n| index.get(n).copied()).collect())
        .collect();
    let turned = |next: &[Vec<usize>]| {
        let mut back = vec![Vec::new(); next.len()];
        for (i, ways) in next.iter().enumerate() {
            for &j in ways {
                back[j].push(i);
            }
        }
        back
    };
    // Turning round.
    let square = |p: DVec2| (p / ACROSS).floor().as_ivec2();
    let mut begins: HashMap<glam::IVec2, Vec<usize>> = HashMap::new();
    for (i, from) in turned(&next).iter().enumerate() {
        if from.is_empty() {
            begins.entry(square(pieces[i].3[0])).or_default().push(i);
        }
    }
    for (i, piece) in pieces.iter().enumerate() {
        if next[i].is_empty() && !piece.4 {
            let end = piece.3[1];
            let around = (0..9).map(|k| square(end) + glam::IVec2::new(k % 3 - 1, k / 3 - 1));
            let near = around.filter_map(|at| begins.get(&at)).flatten().copied();
            next[i] = near
                .filter(|&j| pieces[j].3[0].distance(end) < ACROSS)
                .collect();
        }
    }
    let back = turned(&next);
    let reached = |from: usize, ways: &[Vec<usize>]| {
        let mut seen = vec![false; ways.len()];
        let mut open = vec![from];
        seen[from] = true;
        while let Some(i) = open.pop() {
            for &j in &ways[i] {
                if !seen[j] {
                    seen[j] = true;
                    open.push(j);
                }
            }
        }
        seen
    };
    // Some lane of that network: a few tries find it.
    let total: f64 = pieces.iter().map(|p| p.2).sum();
    let tries = (0..20).map(|k| k * pieces.len() / 20);
    let (share, out, home) = tries
        .map(|from| {
            let (out, home) = (reached(from, &next), reached(from, &back));
            let both = (0..pieces.len()).filter(|&i| out[i] && home[i]);
            (both.map(|i| pieces[i].2).sum::<f64>() / total, out, home)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    let of = |on: &[bool]| {
        (0..on.len())
            .filter(|&i| on[i])
            .map(|i| pieces[i].2)
            .sum::<f64>()
            / total
    };
    println!(
        "{name}: {:.0} km of lanes, {:.1}% there and back, {:.1}% only there, {:.1}% only back",
        total / 1000.0,
        100.0 * share,
        100.0 * (of(&out) - share),
        100.0 * (of(&home) - share)
    );
    // Where the rest begins, the largest part of it first.
    let mut part = vec![false; pieces.len()];
    let mut parts = Vec::new();
    for start in 0..pieces.len() {
        if part[start] || (out[start] && home[start]) {
            continue;
        }
        let (mut length, mut open) = (0.0, vec![start]);
        part[start] = true;
        while let Some(i) = open.pop() {
            length += pieces[i].2;
            for &j in next[i].iter().chain(&back[i]) {
                if !part[j] && !(out[j] && home[j]) {
                    part[j] = true;
                    open.push(j);
                }
            }
        }
        parts.push((length, start));
    }
    parts.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (length, i) in parts.iter().take(10) {
        let at = island.projection().inverse(pieces[*i].3[0]);
        println!(
            "  {:.0} km with {:.6}, {:.6}",
            length / 1000.0,
            at.lat,
            at.lon
        );
    }
    assert!(share > least, "{share:.3}, not {least}");
}

/// Points of the source every few metres against the finished centre lines.
fn check_against_source(name: &str, osm: &[&str], cut_off: f64) {
    let ids = chunks_of(name);
    let dir = map_dir(name);
    let island = read_manifest(&dir).unwrap().island;
    let projection = island.projection();
    let describe = |p: DVec2| {
        let at = projection.inverse(p);
        format!("{:.6}, {:.6}", at.lat, at.lon)
    };
    let paths: Vec<_> = osm.iter().map(|f| source_dir("raw/osm").join(f)).collect();
    let classes = classes_of(name);
    let osm = roads_around(island, &ids, &paths, &classes);
    let all: Vec<ChunkId> = ids.iter().copied().collect();
    let lines = in_parallel(&all, |&id| {
        let chunk = read_chunk(&dir, id).unwrap();
        let pairs = chunk.roads.iter().flat_map(|r| r.stations.windows(2));
        let ends =
            |w: &[map_format::Station]| [0, 1].map(|i| w[i].center.to_world(id.origin()).plane());
        (id, pairs.map(ends).collect::<Vec<_>>())
    });
    let stations: HashMap<ChunkId, Vec<[DVec2; 2]>> = lines.into_iter().collect();
    let (mut offsets, mut missing, mut length) = (Vec::new(), Vec::new(), 0.0);
    for way in &osm.ways {
        if !is_road(&classes, &way.tags) {
            continue;
        }
        let nodes = way.nodes.iter().filter_map(|n| osm.nodes.get(n));
        let points: Vec<_> = nodes.map(|&p| projection.forward(p)).collect();
        for pair in points.windows(2) {
            let steps = (pair[0].distance(pair[1]) / 5.0).ceil().max(1.0);
            for i in 0..steps as usize {
                let p = pair[0].lerp(pair[1], i as f64 / steps);
                let id = ChunkId::containing(island, p);
                if !ids.contains(&id) {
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
        describe(offsets[offsets.len() - 1].1),
        100.0 * missing.len() as f64 / (missing.len() + offsets.len()) as f64,
        missing.first().map(|&p| describe(p)),
    );
    // Ramps are moved aside where they would lie on the road that they join.
    assert!(at(0.5) < 0.5 && at(0.95) < 1.5 && at(0.99) < 5.0);
    assert!((missing.len() as f64) < cut_off * offsets.len() as f64);
}
