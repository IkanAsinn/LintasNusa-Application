//! An invented city: a boulevard of two carriageways between towers, a street
//! that crosses it, a motorway on a long bridge over both, and small houses
//! behind. It lies in open sea south of Java, like the samples.

use geo::{CHUNK_SIZE, ChunkId, Island, LatLon};
use glam::DVec2;
use map_builder::dem::DemSheet;
use map_builder::osm::{OsmData, Way, write_xml};
use map_builder::terrain::hash01;
use std::path::{Path, PathBuf};

const NEAR: LatLon = LatLon::new(-8.9, 105.5);
const CHUNKS: i32 = 6;
const LEVEL: f32 = 12.0;
/// East of the south-west corner, and the way north.
pub const BOULEVARD: f64 = 1500.0;
pub const FLYOVER: f64 = 1300.0;
pub const STREET: f64 = 1900.0;
/// A smaller street goes north from there.
pub const LANE: f64 = 900.0;
/// A tower drawn on the boulevard by mistake, one that is far too thin, an
/// office without a height, and a mosque.
pub const ON_THE_ROAD: i64 = 1_000_001;
pub const TOO_THIN: i64 = 1_000_002;
pub const NO_HEIGHT: i64 = 1_000_003;
pub const NO_KIND: i64 = 1_000_005;
pub const MOSQUE: i64 = 1_000_004;
/// Low and large: a market with a number of storeys, a factory, and a stadium.
/// The place of the first; the others follow every 130 m to the north.
pub const LARGE: DVec2 = DVec2::new(-250.0, 2100.0);

struct Sketch {
    corner: DVec2,
    data: OsmData,
    next: i64,
}

impl Sketch {
    fn node(&mut self, p: DVec2) -> i64 {
        let at = Island::Java.projection().inverse(self.corner + p);
        let digits = |v: f64| (v * 1e7).round() / 1e7;
        self.data
            .nodes
            .insert(self.next, LatLon::new(digits(at.lat), digits(at.lon)));
        self.next += 1;
        self.next - 1
    }

    fn way(&mut self, id: i64, nodes: Vec<i64>, tags: &[(&str, &str)]) {
        let tags = tags.iter().chain(&[("synthetic", "yes")]);
        let tags = tags.map(|(k, v)| (k.to_string(), v.to_string())).collect();
        self.data.ways.push(Way { id, nodes, tags });
    }

    fn block(&mut self, id: i64, at: DVec2, size: DVec2, turn: f64, tags: &[(&str, &str)]) {
        let x = DVec2::from_angle(turn) * size.x / 2.0;
        let y = DVec2::from_angle(turn).perp() * size.y / 2.0;
        let mut nodes: Vec<i64> = [at - x - y, at + x - y, at + x + y, at - x + y]
            .into_iter()
            .map(|p| self.node(p))
            .collect();
        nodes.push(nodes[0]);
        self.way(id, nodes, tags);
    }
}

pub fn corner() -> DVec2 {
    ChunkId::containing(Island::Java, Island::Java.projection().forward(NEAR)).origin()
}

/// Writes the source files into a folder and returns it.
pub fn write(folder: &Path) -> PathBuf {
    let size = f64::from(CHUNKS) * CHUNK_SIZE;
    let mut s = Sketch {
        corner: corner(),
        data: OsmData::default(),
        next: 1,
    };
    // The boulevard, joined with the street at two junctions.
    let turn = s.node(DVec2::new(LANE, STREET));
    let mut street = vec![s.node(DVec2::new(60.0, STREET)), turn];
    let mut lane = vec![turn];
    for i in 1..=11 {
        lane.push(s.node(DVec2::new(LANE, STREET + 60.0 * f64::from(i))));
    }
    let tags = [
        ("highway", "tertiary"),
        ("surface", "asphalt"),
        ("name", "Jalan Contoh Kecil"),
    ];
    s.way(4, lane, &tags);
    for (id, x, way) in [(1, -13.0, 1.0), (2, 13.0, -1.0)] {
        let cross = s.node(DVec2::new(BOULEVARD + x, STREET));
        let mut nodes = Vec::new();
        for y in (60..size as i32 - 40).step_by(60) {
            let y = f64::from(y);
            if (y - STREET).abs() < 30.0 {
                nodes.push(cross);
            } else {
                nodes.push(s.node(DVec2::new(BOULEVARD + x, y)));
            }
        }
        street.push(cross);
        if way < 0.0 {
            nodes.reverse();
        }
        s.way(
            id,
            nodes,
            &[
                ("highway", "primary"),
                ("oneway", "yes"),
                ("lanes", "4"),
                ("surface", "asphalt"),
                ("name", "Jalan Contoh Raya"),
            ],
        );
    }
    street.push(s.node(DVec2::new(size - 60.0, STREET)));
    s.way(
        3,
        street,
        &[
            ("highway", "primary"),
            ("lanes", "4"),
            ("name", "Jalan Contoh"),
        ],
    );
    // The motorway: up in the west, over the city, down in the east.
    for (id, y, way) in [(10, 8.0, -1.0), (20, -8.0, 1.0)] {
        let mut points: Vec<i64> = (60..size as i32 - 40)
            .step_by(60)
            .map(|x| s.node(DVec2::new(f64::from(x), FLYOVER + y)))
            .collect();
        let tags = [
            ("highway", "motorway"),
            ("oneway", "yes"),
            ("lanes", "2"),
            ("name", "Tol Contoh"),
        ];
        let bridge = [&tags[..], &[("bridge", "yes"), ("layer", "1")]].concat();
        let ends = [8, points.len() - 9];
        if way < 0.0 {
            points.reverse();
        }
        s.way(id, points[..=ends[0]].to_vec(), &tags);
        s.way(id + 1, points[ends[0]..=ends[1]].to_vec(), &bridge);
        s.way(id + 2, points[ends[1]..].to_vec(), &tags);
    }
    // Towers in rows along the boulevard.
    let mut id = 100;
    for row in 0..42 {
        for (column, side) in [(1, -1.0), (2, 1.0), (3, -1.0), (4, 1.0)] {
            let dice = |salt: u64| hash01(row, column, salt);
            let back = if column > 2 { 78.0 } else { 0.0 };
            let y = 90.0 + 68.0 * row as f64 + 8.0 * dice(1);
            let near = |line: f64, room: f64| (y - line).abs() < room;
            if near(FLYOVER, 46.0) || near(STREET, 42.0) || dice(2) < 0.15 {
                continue;
            }
            let wide = DVec2::new(26.0 + 20.0 * dice(3), 24.0 + 22.0 * dice(4));
            let x = BOULEVARD + side * (58.0 + back + 8.0 * dice(5));
            let downtown = (1.0 - (y - 1500.0).abs() / 1500.0).max(0.0);
            let levels = 6.0 + (dice(6) * dice(6) * 62.0 * downtown).round();
            let (kind, storey) = match (dice(7) * 4.0) as i32 {
                0 | 1 => ("office", 4.1),
                2 => ("hotel", 3.4),
                _ => ("apartments", 3.1),
            };
            let levels_text = format!("{levels}");
            let height = format!("{:.1}", levels * storey);
            let mut tags = vec![("building", kind), ("building:levels", &levels_text[..])];
            if dice(8) < 0.5 {
                tags.push(("height", &height));
            }
            s.block(id, DVec2::new(x, y), wide, 0.12 * (dice(9) - 0.5), &tags);
            id += 1;
        }
    }
    // Homes behind them, and small towers among those.
    for row in 0..185 {
        for column in 0..190 {
            let p = DVec2::new(
                40.0 + 16.0 * f64::from(column),
                40.0 + 16.0 * f64::from(row),
            );
            let away = (p.x - BOULEVARD).abs();
            let line = (p.y - FLYOVER).abs().min((p.y - STREET).abs());
            let large = (p - DVec2::new(BOULEVARD, 130.0) - LARGE).abs();
            if large.x < 70.0 && large.y < 190.0 {
                continue;
            }
            if (p.x - LANE).abs() < 22.0 && p.y > STREET && p.y < STREET + 680.0 {
                continue;
            }
            if away < 190.0 || line < 34.0 || hash01(row.into(), column.into(), 31) < 0.2 {
                continue;
            }
            s.block(id, p, DVec2::new(11.0, 9.0), 0.0, &[("building", "house")]);
            id += 1;
        }
    }
    let on = |x: f64, y: f64| DVec2::new(BOULEVARD + x, y);
    let tall = [("building", "office"), ("building:levels", "20")];
    s.block(
        ON_THE_ROAD,
        on(-14.0, 700.0),
        DVec2::splat(30.0),
        0.0,
        &tall,
    );
    s.block(
        TOO_THIN,
        on(-182.0, 600.0),
        DVec2::new(6.0, 14.0),
        0.0,
        &tall,
    );
    s.block(
        NO_HEIGHT,
        on(-182.0, 640.0),
        DVec2::splat(30.0),
        0.0,
        &tall[..1],
    );
    s.block(
        NO_KIND,
        on(-182.0, 740.0),
        DVec2::splat(30.0),
        0.0,
        &[("building", "yes")],
    );
    let mosque = [("building", "mosque"), ("height", "40")];
    let large: [&[(&str, &str)]; 3] = [
        &[("building", "retail"), ("building:levels", "3")],
        &[("building", "industrial")],
        &[("building", "yes"), ("leisure", "stadium")],
    ];
    for (i, tags) in large.into_iter().enumerate() {
        let p = on(LARGE.x, LARGE.y + 130.0 * i as f64);
        s.block(1_000_010 + i as i64, p, DVec2::new(110.0, 80.0), 0.0, tags);
    }
    s.block(MOSQUE, on(-182.0, 690.0), DVec2::splat(24.0), 0.0, &mosque);

    let projection = Island::Java.projection();
    let at = |p: DVec2| projection.inverse(corner() + p);
    let (low, high) = (at(DVec2::splat(1.0)), at(DVec2::splat(size - 1.0)));
    let step = 0.27 / 3600.0;
    let north_west = LatLon::new(high.lat + 0.002, low.lon - 0.002);
    let count = |degrees: f64| (degrees / step).ceil() as usize;
    let (width, height) = (
        count(high.lon - low.lon + 0.004),
        count(high.lat - low.lat + 0.004),
    );
    let dem = DemSheet {
        width,
        height,
        north_west,
        step: LatLon::new(step, step),
        values: vec![LEVEL; width * height],
    };
    std::fs::create_dir_all(folder).unwrap();
    dem.write(&folder.join("dem.tif")).unwrap();
    let note = "DATA BUATAN / SYNTHETIC. Not a real place, not from OpenStreetMap.";
    std::fs::write(folder.join("city.osm"), write_xml(&s.data, note)).unwrap();
    let start = at(on(-16.0, 200.0));
    let region = format!(
        r#"
name = "Kota Contoh"
synthetic = true
island = "java"
attribution = "Data buatan untuk pengembangan. Bukan lokasi asli."
facts = ["Kota ini tidak ada di dunia nyata."]
osm = ["city.osm"]
dem = ["dem.tif"]
max_hole_cells = 600
seed = 3

[bounds]
south = {}
west = {}
north = {}
east = {}

[spawn]
heading_deg = 0.0

[spawn.at]
lat = {}
lon = {}
"#,
        low.lat, low.lon, high.lat, high.lon, start.lat, start.lon
    );
    std::fs::write(folder.join("region.toml"), region).unwrap();
    folder.to_owned()
}
