//! Reading `.osm.pbf` against the same map in XML.

#[path = "common/pbf.rs"]
mod writer;

use geo::LatLon;
use map_builder::build::build_into;
use map_builder::config::RoadDefaults;
use map_builder::osm::{Area, OsmData, Relation, Tags, Way};
use map_builder::pbf::{Along, Wanted, read};
use map_format::FarTerrain;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const NEEDS: [&str; 2] = ["OsmSchema-V0.6", "DenseNodes"];

/// An empty folder of its own for each test.
fn folder(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn file(name: &str, content: &[u8]) -> PathBuf {
    let path = folder(name).join("map.osm.pbf");
    std::fs::write(&path, content).unwrap();
    path
}

fn way(id: i64, nodes: &[i64], tags: &[(&str, &str)]) -> Way {
    Way {
        id,
        nodes: nodes.to_vec(),
        tags: texts(tags),
    }
}

fn texts(tags: &[(&str, &str)]) -> Tags {
    let owned = tags.iter().map(|(k, v)| ((*k).into(), (*v).into()));
    owned.collect()
}

/// A road from west to east, things beside it, and a lake around it all.
fn map() -> OsmData {
    let mut data = OsmData::default();
    for i in 0..20 {
        let lon = 105.0 + 0.01 * i as f64;
        data.nodes.insert(1 + i, LatLon::new(-5.5, lon));
        data.nodes.insert(101 + i, LatLon::new(-5.3012345, lon));
    }
    for (id, lat, lon) in [(201, -5.9, 104.0), (202, -5.9, 106.0), (203, -5.0, 105.1)] {
        data.nodes.insert(id, LatLon::new(lat, lon));
    }
    data.node_tags.insert(
        5,
        texts(&[("highway", "traffic_signals"), ("name", "Simpang é")]),
    );
    data.node_tags.insert(105, texts(&[("amenity", "fuel")]));
    data.ways = vec![
        way(10, &(1..=20).collect::<Vec<_>>(), &[("highway", "trunk")]),
        way(11, &[104, 105, 106], &[("building", "yes")]),
        way(12, &[5, 6, 7], &[("building", "yes")]),
        way(13, &[201, 202], &[]),
        way(14, &[202, 5, 201], &[]),
        way(15, &[106, 107], &[("natural", "coastline")]),
    ];
    data.relations = vec![Relation {
        id: 30,
        members: vec![(13, false), (14, false), (12, true)],
        tags: texts(&[("natural", "water"), ("type", "multipolygon")]),
    }];
    data
}

fn area(south: f64, west: f64, north: f64, east: f64) -> Area {
    Area([LatLon::new(south, west), LatLon::new(north, east)])
}

fn ids(data: &OsmData) -> Vec<i64> {
    data.ways.iter().map(|w| w.id).collect()
}

#[test]
fn both_forms_of_nodes_give_the_whole_map_back() {
    let everything = Wanted {
        area: area(-90.0, -180.0, 90.0, 180.0),
        along: None,
        shorten: None,
        nodes: Vec::new(),
    };
    for dense in [true, false] {
        let path = file(
            &format!("whole_{dense}"),
            &writer::write(&map(), dense, &NEEDS),
        );
        assert_eq!(read(&[path], &everything).unwrap(), map());
    }
}

#[test]
fn only_what_touches_the_area_is_kept_and_stays_whole() {
    let path = file("part", &writer::write(&map(), true, &NEEDS));
    let area = area(-5.6, 105.035, -5.4, 105.045);
    let found = read(
        &[path],
        &Wanted {
            area,
            along: None,
            shorten: None,
            nodes: Vec::new(),
        },
    )
    .unwrap();
    // 13 lies elsewhere, but belongs to an outline of which 14 is a part.
    assert_eq!(ids(&found), [10, 12, 13, 14]);
    assert_eq!(found.ways[0].nodes.len(), 20);
    assert!(found.nodes.contains_key(&201) && !found.nodes.contains_key(&105));
    assert_eq!(found.relations, map().relations);
    assert_eq!(found.node_tags.len(), 1);
}

#[test]
fn along_a_road_only_land_and_water_are_kept_further_away() {
    let path = file("along", &writer::write(&map(), true, &NEEDS));
    let is_road = |_: i64, tags: &Tags| tags.contains_key("highway");
    let wanted = Wanted {
        area: area(-6.0, 104.9, -5.0, 105.3),
        along: Some(Along {
            is_road: &is_road,
            is_left_out: &|_, _| false,
            reach_m: 3000.0,
        }),
        shorten: None,
        nodes: Vec::new(),
    };
    let found = read(&[path], &wanted).unwrap();
    assert_eq!(ids(&found), [10, 12, 13, 14, 15]);
    assert!(!found.node_tags.contains_key(&105));
}

#[test]
fn files_side_by_side_become_one_map() {
    let (mut west, mut east) = (map(), map());
    west.nodes.remove(&20);
    west.ways.retain(|w| w.id != 15);
    east.ways.retain(|w| w.id != 11);
    let write = |name, data| file(name, &writer::write(data, true, &NEEDS));
    let paths = [write("west", &west), write("east", &east)];
    let everything = Wanted {
        area: area(-90.0, -180.0, 90.0, 180.0),
        along: None,
        shorten: None,
        nodes: Vec::new(),
    };
    assert_eq!(read(&paths, &everything).unwrap(), map());
    // Alone, the west lacks the last node of the road.
    let alone = read(&paths[..1], &everything).unwrap();
    assert_eq!(alone.ways[0].nodes, (1..20).collect::<Vec<_>>());
}

#[test]
fn broken_and_unknown_files_are_refused() {
    let everything = Wanted {
        area: area(-90.0, -180.0, 90.0, 180.0),
        along: None,
        shorten: None,
        nodes: Vec::new(),
    };
    let error = |name: &str, content: &[u8]| {
        let error = read(&[file(name, content)], &everything).unwrap_err();
        assert!(error.contains("map.osm.pbf"), "{error}");
        error
    };
    let good = writer::write(&map(), true, &NEEDS);
    let newer = writer::write(&map(), true, &["HistoricalInformation"]);
    assert!(error("newer", &newer).contains("HistoricalInformation"));
    assert!(error("xml", b"<?xml version=\"1.0\"?>").contains("not an .osm.pbf"));
    let length = |at: usize| u32::from_be_bytes(good[at..at + 4].try_into().unwrap()) as usize;
    assert!(length(0) < good.len());
    assert!(error("empty", b"").contains("no map"));
    for cut in [2, 9, good.len() / 2, good.len() - 1] {
        error("cut", &good[..cut]);
    }
    // Whatever is damaged, the reader neither panics nor asks for much memory.
    for at in 0..good.len() {
        let mut bad = good.clone();
        bad[at] ^= 0x55;
        let _ = read(&[file("damaged", &bad)], &everything);
    }
}

/// Every file below a folder.
fn collect(root: &Path, folder: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(root, &path, out);
        } else {
            let name = path.strip_prefix(root).unwrap().to_owned();
            out.insert(name, std::fs::read(&path).unwrap());
        }
    }
}

/// Builds the region from an XML file and from the same data as PBF.
fn check_same_map(name: &str, xml: &str) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../data")
        .join(name);
    let raw = source.parent().unwrap().join("raw").canonicalize().unwrap();
    let raw = raw.to_str().unwrap();
    let xml = format!("{raw}/osm/{xml}");
    let text = std::fs::read_to_string(source.join("region.toml")).unwrap();
    let line = text.lines().find(|l| l.starts_with("osm = ")).unwrap();
    let to = folder(&format!("same_{name}"));
    let data = map_builder::osm::read(Path::new(&xml)).unwrap();
    std::fs::write(to.join("map.osm.pbf"), writer::write(&data, true, &NEEDS)).unwrap();

    let defaults = RoadDefaults::load(None).unwrap();
    let maps = [("xml", xml.as_str()), ("pbf", "../map.osm.pbf")].map(|(kind, osm)| {
        let from = to.join(format!("from_{kind}"));
        std::fs::create_dir_all(&from).unwrap();
        let text = text
            .replace(line, &format!("osm = [\"{osm}\"]"))
            .replace("../raw", raw);
        std::fs::write(from.join("region.toml"), text).unwrap();
        std::fs::copy(source.join("overrides.toml"), from.join("overrides.toml")).unwrap();
        let to = to.join(kind);
        build_into(&from, &defaults, &to).unwrap();
        let mut files = BTreeMap::new();
        collect(&to, &to, &mut files);
        // It counts everything in the source, and PBF leaves out what lies far
        // from the region.
        files.remove(Path::new("report.txt")).unwrap();
        files
    });
    let [xml, pbf] = &maps;
    assert!(xml.len() > 100 && xml.keys().eq(pbf.keys()));
    // Land far outside the region is not read from PBF, so on the horizon it is
    // guessed from the height there. The heights are the same.
    let far = Path::new("far.lnf");
    let [a, b] = [xml, pbf].map(|m| FarTerrain::decode(&m[far]).unwrap());
    assert!(a.blocks().eq(b.blocks()));
    for at in a.blocks() {
        let [a, b] = [&a, &b].map(|far| far.block(at).unwrap().unwrap().heights);
        assert_eq!(a, b);
    }
    let differ: Vec<_> = xml
        .iter()
        .filter(|(k, v)| pbf[*k] != **v && *k != far)
        .map(|f| f.0)
        .collect();
    assert!(
        differ.is_empty(),
        "{} of {} files differ: {differ:?}",
        differ.len(),
        xml.len()
    );
}

#[test]
#[ignore = "needs the raw data"]
fn merak_is_the_same_from_pbf() {
    check_same_map("merak", "selat-sunda.osm.gz");
}

#[test]
#[ignore = "needs the raw data"]
fn sitinjau_is_the_same_from_pbf() {
    check_same_map("sitinjau", "sitinjau-lauik.osm.gz");
}
