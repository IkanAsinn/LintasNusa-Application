//! "Pulau Contoh", 5 x 5 km: a coast road, a mountain and a port in the south.

use super::{Canvas, Guide, Line, OSM_FILE, PortSite, Sketch, WEST, write_source};
use crate::Result;
use crate::config::{Buildings, RegionSource, SpawnSource};
use crate::osm::OsmData;
use crate::terrain::value_noise;
use geo::{Island, LatLon};
use glam::{DVec2, DVec3};
use map_format::RegionText;
use std::path::Path;

const NEAR: LatLon = LatLon::new(-8.6, 105.5);
const CHUNKS: i32 = 10;
const PORT: PortSite = PortSite {
    at: DVec2::new(2200.0, 250.0),
    heading_deg: 180.0,
};
const JUNCTION: DVec3 = DVec3::new(880.0, 2100.0, 8.0);

/// Road shape as east, north, height in metres from the area's corner.
const COAST_SOUTH: &[[f64; 3]] = &[
    [1720.0, 700.0, 9.0],
    [1450.0, 860.0, 8.0],
    [1180.0, 1120.0, 7.0],
    [1000.0, 1450.0, 6.5],
    [905.0, 1800.0, 7.0],
    [880.0, 2100.0, 8.0],
];
const COAST_NORTH: &[[f64; 3]] = &[
    [880.0, 2100.0, 8.0],
    [850.0, 2450.0, 7.0],
    [800.0, 2800.0, 7.5],
    [788.0, 3080.0, 8.0],
    [790.0, 3240.0, 8.5],
];
const BRIDGE: &[[f64; 3]] = &[[790.0, 3240.0, 8.5], [798.0, 3360.0, 8.5]];
const COAST_AFTER: &[[f64; 3]] = &[
    [798.0, 3360.0, 8.5],
    [835.0, 3560.0, 8.0],
    [930.0, 3800.0, 8.0],
    [1130.0, 4040.0, 9.0],
    [1420.0, 4200.0, 11.0],
    [1760.0, 4270.0, 14.0],
    [2080.0, 4240.0, 20.0],
];
const CLIMB: &[[f64; 3]] = &[
    [2080.0, 4240.0, 20.0],
    [2380.0, 4130.0, 34.0],
    [2600.0, 3930.0, 52.0],
    [2700.0, 3700.0, 70.0],
    [2640.0, 3480.0, 86.0],
    [2480.0, 3360.0, 100.0],
    [2425.0, 3230.0, 111.0],
    [2500.0, 3140.0, 119.0],
    [2650.0, 3120.0, 131.0],
    [2860.0, 3130.0, 147.0],
    [2985.0, 3090.0, 156.0],
    [3025.0, 3015.0, 162.0],
    [2960.0, 2955.0, 168.0],
    [2800.0, 2960.0, 180.0],
    [2620.0, 2945.0, 193.0],
    [2555.0, 2918.0, 197.0],
    [2535.0, 2880.0, 199.0],
    [2560.0, 2843.0, 201.0],
    [2640.0, 2822.0, 206.0],
    [2780.0, 2800.0, 215.0],
    [2950.0, 2760.0, 222.0],
    [3090.0, 2660.0, 226.0],
    [3130.0, 2520.0, 222.0],
    [3060.0, 2380.0, 212.0],
    [2900.0, 2290.0, 196.0],
    [2700.0, 2260.0, 178.0],
];
const STEEP: &[[f64; 3]] = &[
    [2700.0, 2260.0, 178.0],
    [2500.0, 2290.0, 146.0],
    [2300.0, 2310.0, 111.0],
    [2110.0, 2270.0, 78.0],
];
const DESCENT: &[[f64; 3]] = &[
    [2110.0, 2270.0, 78.0],
    [1950.0, 2180.0, 61.0],
    [1800.0, 2080.0, 48.0],
    [1620.0, 2050.0, 36.0],
    [1450.0, 2110.0, 26.0],
    [1280.0, 2170.0, 18.0],
    [1100.0, 2150.0, 11.5],
    [980.0, 2115.0, 9.0],
    [880.0, 2100.0, 8.0],
];

/// To the beach, starting at the node of the coast road nearest to its first
/// point.
const BEACH: &[[f64; 2]] = &[
    [845.0, 2450.0],
    [805.0, 2441.0],
    [762.0, 2436.0],
    [720.0, 2441.0],
    [676.0, 2455.0],
    [634.0, 2462.0],
    [596.0, 2458.0],
];

/// From the dead end of the coast road down to the port.
const TO_PORT: &[[f64; 3]] = &[
    [1720.0, 700.0, 9.0],
    [1850.0, 653.0, 8.2],
    [1990.0, 604.0, 6.8],
    [2085.0, 570.0, 5.6],
    [2141.0, 550.0, 4.8],
    [2171.0, 531.0, 4.3],
    [2193.0, 500.0, 3.6],
];

pub(super) fn write(dir: &Path) -> Result<()> {
    let canvas = Canvas::new(Island::Java, NEAR, CHUNKS);
    let to_port = [TO_PORT, &PORT.road_end()].concat();
    let mut guide = Guide::default();
    for part in [
        COAST_SOUTH,
        COAST_NORTH,
        BRIDGE,
        COAST_AFTER,
        CLIMB,
        STEEP,
        DESCENT,
        &to_port,
    ] {
        guide.add(part);
    }
    let sheets = [
        canvas.sheet(-120.0, 2300.0, |p| land(&guide, p)),
        // 25 cm higher, like two survey sheets that do not quite agree.
        canvas.sheet(2270.0, canvas.size + 120.0, |p| land(&guide, p) + 0.25),
    ];
    let source = RegionSource {
        name: "Pulau Contoh".into(),
        synthetic: true,
        island: canvas.island,
        attribution: "Data buatan untuk pengembangan. Bukan lokasi asli.".into(),
        facts: vec![
            "Pulau ini tidak ada di dunia nyata. Bentuknya dibuat untuk menguji game.".into(),
            "Di Indonesia, kendaraan berjalan di sisi kiri dan setir berada di kanan.".into(),
            "Satu kilometer di game sama dengan satu kilometer di peta.".into(),
            "Di turunan panjang, gigi rendah membantu menahan laju tanpa terus menginjak rem."
                .into(),
        ],
        english: Some(RegionText {
            attribution: "Made-up data for development. Not a real place.".into(),
            facts: vec![
                "This island does not exist. Its shape was made to test the game.".into(),
                "In Indonesia, traffic keeps to the left and the steering wheel is on the right."
                    .into(),
                "One kilometre in the game is one kilometre on the map.".into(),
                "On long descents a low gear holds the car back without constant braking.".into(),
            ],
        }),
        bounds: canvas.bounds(),
        osm: vec![OSM_FILE.into()],
        dem: vec!["dem_west.tif".into(), "dem_east.tif".into()],
        overrides: Some("overrides.toml".into()),
        max_hole_cells: 600,
        seed: 1,
        spawn: SpawnSource {
            at: canvas.lat_lon(DVec2::new(1000.0, 1450.0)),
            heading_deg: 350.0,
        },
        roads: None,
        streets: Vec::new(),
        corridor_m: None,
        ports: vec![PORT.source(&canvas, "Pelabuhan Contoh Timur", WEST)],
        landmarks: Vec::new(),
        buildings: Buildings::default(),
    };
    let overrides = "# Manual corrections per OSM way. Negative ids are synthetic ways.\n\
         [ways.\"-7\"]\nmax_grade = 0.19\n\
         note = \"Contoh tanjakan ekstrem yang sengaja tidak diratakan\"\n";
    let osm = draw(&canvas, &to_port);
    write_source(dir, &source, &osm, &sheets, Some(overrides))
}

/// Height of the island, negative in the sea, NaN where the data has a gap.
fn land(guide: &Guide, p: DVec2) -> f64 {
    // Clouds and steep slopes leave such gaps in real DEMs.
    if p.distance(DVec2::new(3700.0, 2300.0)) < 70.0 {
        return f64::NAN;
    }
    let wiggle = value_noise(p / 420.0) - 0.5 + 0.4 * (value_noise(p / 130.0) - 0.5);
    let d = ((p - DVec2::new(2600.0, 2550.0)) / DVec2::new(2180.0, 2230.0)).abs();
    let radius = libm::cbrt(d.x * d.x * d.x + d.y * d.y * d.y) + 0.05 * wiggle;
    let inland = 1.0 - radius;
    let mut h = 48.0 * inland;
    let fade = (inland / 0.35).clamp(0.0, 1.0);
    for (x, y, height, width) in [
        (3250.0, 2950.0, 215.0, 620.0),
        (3500.0, 1700.0, 150.0, 520.0),
        (2250.0, 1300.0, 60.0, 420.0),
        (3300.0, 4000.0, 90.0, 420.0),
    ] {
        let r2 = p.distance_squared(DVec2::new(x, y)) / (2.0 * width * width);
        h += height * libm::exp(-r2) * fade;
    }
    let rough = value_noise(p / 210.0) - 0.5 + 0.5 * (value_noise(p / 75.0) - 0.5);
    h += rough * h.max(0.0) * 0.35;

    h = guide.pull(p, h, (inland / 0.08).clamp(0.0, 1.0));
    h += 2.6 * (value_noise(p / 58.0) - 0.5) + 0.7 * (value_noise(p / 17.0) - 0.5);
    h = PORT.shore(p, h);

    // River valley under the bridge, flooded near the coast.
    let river = DVec2::new(p.x, p.y - 3300.0 - 25.0 * libm::sin((p.x - 794.0) / 170.0));
    let floor = -2.5 + 0.024 * (p.x - 950.0).max(0.0);
    let valley = floor + 0.4 * (river.y.abs() - 26.0).max(0.0);
    if p.x < 2050.0 { h.min(valley) } else { h }
}

fn draw(canvas: &Canvas, to_port: &[[f64; 3]]) -> OsmData {
    let coast = [
        ("highway", "primary"),
        ("lanes", "2"),
        ("width", "7"),
        ("surface", "asphalt"),
        ("maxspeed", "60"),
        ("name", "Jalan Contoh Pesisir"),
    ];
    let mountain = [
        ("highway", "secondary"),
        ("surface", "asphalt"),
        ("name", "Jalan Contoh Pegunungan"),
    ];
    let village = [
        ("highway", "secondary"),
        ("width", "4.5"),
        ("surface", "asphalt"),
        ("name", "Jalan Contoh Desa"),
    ];
    let bridge = [&coast[..], &[("bridge", "yes"), ("layer", "1")]].concat();
    let mut sketch = Sketch::new(canvas, &[JUNCTION.truncate()]);
    let mut previous = None;
    let parts: [(_, &[_]); 7] = [
        (COAST_SOUTH, &coast),
        (COAST_NORTH, &coast),
        (BRIDGE, &bridge),
        (COAST_AFTER, &coast),
        (CLIMB, &mountain),
        (STEEP, &mountain),
        (DESCENT, &village),
    ];
    for (index, (points, tags)) in parts.into_iter().enumerate() {
        previous = Some(sketch.line(&Line {
            way: -(index as i64 + 2),
            points,
            around: [None, None],
            tags,
            start: previous,
            sloppy: true,
        }));
    }
    let fuel = [("amenity", "fuel"), ("name", "SPBU Contoh")];
    sketch.tagged(DVec2::new(918.0, 1650.0), &fuel);
    let prayer = [
        ("amenity", "place_of_worship"),
        ("religion", "muslim"),
        ("name", "Musholla Contoh"),
    ];
    sketch.tagged(DVec2::new(1165.0, 4085.0), &prayer);
    sketch.mark_joint(0, &[("highway", "traffic_signals")]);

    let start = canvas.lat_lon(DVec2::from(BEACH[0]));
    let away = |id: &i64| {
        let p = sketch.data.nodes[id];
        (p.lat - start.lat).hypot(p.lon - start.lon)
    };
    let coast_nodes = sketch.data.ways[1].nodes.iter().copied();
    let mut nodes: Vec<i64> = coast_nodes
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .into_iter()
        .collect();
    nodes.extend(BEACH[1..].iter().map(|&p| sketch.node(DVec2::from(p))));
    // The last way of all, so the roads above keep their numbers.
    let beach = [
        ("highway", "residential"),
        ("width", "3.5"),
        ("surface", "asphalt"),
        ("name", "Jalan Contoh Pantai"),
    ];
    sketch.way(-1, nodes, &beach);

    // Continues the coast road, so both together stay road 0.
    let port = [
        ("highway", "primary"),
        ("lanes", "2"),
        ("width", "7"),
        ("surface", "asphalt"),
        ("maxspeed", "50"),
        ("name", "Jalan Contoh Pelabuhan"),
    ];
    let dead_end = sketch.data.ways[0].nodes[0];
    sketch.line(&Line {
        way: -9,
        points: to_port,
        around: [Some(COAST_SOUTH[1]), None],
        tags: &port,
        start: Some(dead_end),
        sloppy: false,
    });
    sketch.data
}
