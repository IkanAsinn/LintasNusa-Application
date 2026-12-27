//! "Pulau Contoh Barat", 4 x 4 km: low hills, plantations and a long straight.

use super::{Canvas, EAST, Guide, Line, OSM_FILE, PortSite, Sketch, write_source};
use crate::Result;
use crate::config::{Buildings, RegionSource, SpawnSource};
use crate::osm::OsmData;
use crate::terrain::value_noise;
use geo::{Island, LatLon};
use glam::DVec2;
use map_format::RegionText;
use std::path::Path;

/// Open sea, 28 km west of the other island.
const NEAR: LatLon = LatLon::new(-8.612, 105.232);
const CHUNKS: i32 = 8;
const PORT: PortSite = PortSite {
    at: DVec2::new(3580.0, 1600.0),
    heading_deg: 100.0,
};
const JUNCTION: [f64; 3] = [2900.0, 1790.0, 9.0];

/// Road shape as east, north, height in metres from the area's corner. The
/// loop runs clockwise. It starts as the straight continuation of the road from
/// the port and ends as a side road at the same junction, because the builder
/// cannot join the two ends of a ring yet.
const SHORE_ROAD: &[[f64; 3]] = &[
    JUNCTION,
    [2839.0, 1791.0, 9.0],
    [2786.0, 1766.0, 8.8],
    [2749.0, 1721.0, 8.6],
    [2736.0, 1664.0, 8.4],
    [2734.0, 1600.0, 8.3],
    [2734.0, 1480.0, 8.0],
    [2715.0, 1260.0, 7.5],
    [2630.0, 1040.0, 8.0],
    [2470.0, 870.0, 8.5],
    [2250.0, 800.0, 9.0],
];
const STRAIGHT: &[[f64; 3]] = &[
    [2250.0, 800.0, 9.0],
    [1910.0, 780.0, 10.0],
    [1570.0, 760.0, 10.0],
    [1230.0, 740.0, 9.5],
    [890.0, 720.0, 9.0],
];
const VILLAGE: &[[f64; 3]] = &[
    [890.0, 720.0, 9.0],
    [660.0, 780.0, 8.5],
    [500.0, 980.0, 8.0],
    [450.0, 1280.0, 7.5],
    [520.0, 1580.0, 8.0],
    [640.0, 1880.0, 9.0],
    [650.0, 2200.0, 9.0],
    [590.0, 2520.0, 9.0],
    [650.0, 2840.0, 11.0],
];
const HILLS: &[[f64; 3]] = &[
    [650.0, 2840.0, 11.0],
    [860.0, 3070.0, 19.0],
    [1140.0, 3150.0, 30.0],
    [1390.0, 3060.0, 41.0],
    [1560.0, 2870.0, 51.0],
    [1730.0, 2700.0, 57.0],
    [1960.0, 2650.0, 54.0],
    [2200.0, 2740.0, 45.0],
    [2420.0, 2860.0, 35.0],
    [2650.0, 2850.0, 25.0],
    [2830.0, 2690.0, 17.0],
    [2890.0, 2440.0, 12.0],
    [2885.0, 2120.0, 10.0],
    JUNCTION,
];
const TO_PORT: &[[f64; 3]] = &[JUNCTION, [3060.0, 1745.0, 7.5], [3220.0, 1690.0, 5.0]];

pub(super) fn write(dir: &Path) -> Result<()> {
    let canvas = Canvas::new(Island::Sumatra, NEAR, CHUNKS);
    let to_port = [TO_PORT, &PORT.road_end()].concat();
    let mut guide = Guide::default();
    for part in [SHORE_ROAD, STRAIGHT, VILLAGE, HILLS, &to_port] {
        guide.add(part);
    }
    let sheet = canvas.sheet(-120.0, canvas.size + 120.0, |p| land(&guide, p));
    let source = RegionSource {
        name: "Pulau Contoh Barat".into(),
        synthetic: true,
        island: canvas.island,
        attribution: "Data buatan untuk pengembangan. Bukan lokasi asli.".into(),
        facts: vec![
            "Pulau ini juga tidak ada di dunia nyata. Pulau Contoh berada sekitar 28 km di sebelah timurnya."
                .into(),
            "Kapal feri di game ini punya pintu di kedua ujung, jadi kendaraan masuk dan keluar tanpa mundur."
                .into(),
            "Di simpangan tanpa lampu di pulau ini, kendaraan dari arah perbukitan memberi jalan kepada kendaraan di jalan utama."
                .into(),
            "Dengan jarak dua detik dari kendaraan di depan, ada waktu untuk bereaksi kalau kendaraan itu mengerem."
                .into(),
        ],
        english: Some(RegionText {
            attribution: "Made-up data for development. Not a real place.".into(),
            facts: vec![
                "This island does not exist either. Pulau Contoh lies about 28 km to the east."
                    .into(),
                "The ferries in this game have a door at both ends, so nobody has to reverse on or off."
                    .into(),
                "At the junction without lights on this island, traffic from the hills gives way to the main road."
                    .into(),
                "Staying two seconds behind the vehicle ahead leaves time to react when it brakes."
                    .into(),
            ],
        }),
        bounds: canvas.bounds(),
        osm: vec![OSM_FILE.into()],
        dem: vec!["dem.tif".into()],
        overrides: None,
        max_hole_cells: 600,
        seed: 2,
        spawn: SpawnSource {
            at: canvas.lat_lon(DVec2::new(3140.0, 1718.0)),
            heading_deg: 290.0,
        },
        roads: None,
        streets: Vec::new(),
        corridor_m: None,
        ports: vec![PORT.source(&canvas, "Pelabuhan Contoh Barat", EAST)],
        landmarks: Vec::new(),
        buildings: Buildings::default(),
    };
    write_source(dir, &source, &draw(&canvas, &to_port), &[sheet], None)
}

/// Height of the island, negative in the sea.
fn land(guide: &Guide, p: DVec2) -> f64 {
    // Other noise than on the first island.
    let q = p + DVec2::new(7310.0, -4170.0);
    let wiggle = value_noise(q / 520.0) - 0.5 + 0.35 * (value_noise(q / 150.0) - 0.5);
    let d = ((p - DVec2::new(1850.0, 1960.0)) / DVec2::new(1660.0, 1600.0)).abs();
    let radius = libm::pow(libm::pow(d.x, 2.5) + libm::pow(d.y, 2.5), 0.4) + 0.07 * wiggle;
    // A wide bay in the north-east and a cape in the south-west.
    let bump = |x: f64, y: f64, width: f64| {
        libm::exp(-p.distance_squared(DVec2::new(x, y)) / (2.0 * width * width))
    };
    let inland =
        1.0 - radius - 1.15 * bump(3330.0, 3500.0, 400.0) + 0.16 * bump(330.0, 560.0, 330.0);
    let mut h = 34.0 * inland;
    let fade = (inland / 0.4).clamp(0.0, 1.0);
    for (x, y, height, width) in [
        (1480.0, 2330.0, 88.0, 400.0),
        (2280.0, 2380.0, 46.0, 330.0),
        (2150.0, 3080.0, 40.0, 260.0),
        (1050.0, 1500.0, 16.0, 420.0),
    ] {
        let r2 = p.distance_squared(DVec2::new(x, y)) / (2.0 * width * width);
        h += height * libm::exp(-r2) * fade;
    }
    let rough = value_noise(q / 260.0) - 0.5 + 0.4 * (value_noise(q / 90.0) - 0.5);
    h += rough * h.max(0.0) * 0.22;
    h = guide.pull(p, h, (inland / 0.08).clamp(0.0, 1.0));
    h += 1.7 * (value_noise(q / 70.0) - 0.5) + 0.5 * (value_noise(q / 19.0) - 0.5);
    PORT.shore(p, h)
}

fn draw(canvas: &Canvas, to_port: &[[f64; 3]]) -> OsmData {
    let main = |name, speed| {
        [
            ("highway", "primary"),
            ("lanes", "2"),
            ("width", "7"),
            ("surface", "asphalt"),
            ("maxspeed", speed),
            ("name", name),
        ]
    };
    let side = |name, speed| {
        [
            ("highway", "secondary"),
            ("lanes", "2"),
            ("width", "6.5"),
            ("surface", "asphalt"),
            ("maxspeed", speed),
            ("name", name),
        ]
    };
    let mut sketch = Sketch::new(canvas, &[DVec2::new(JUNCTION[0], JUNCTION[1])]);
    let ring: [(&[_], _); 4] = [
        (SHORE_ROAD, main("Jalan Lingkar Contoh", "60")),
        (STRAIGHT, main("Jalan Kebun Contoh", "60")),
        (VILLAGE, side("Jalan Kampung Contoh", "50")),
        (HILLS, side("Jalan Bukit Contoh", "50")),
    ];
    let mut previous = None;
    for (i, (points, tags)) in ring.iter().enumerate() {
        let before = match i {
            0 => TO_PORT[1],
            _ => ring[i - 1].0[ring[i - 1].0.len() - 2],
        };
        previous = Some(sketch.line(&Line {
            way: -(i as i64 + 2),
            points,
            around: [Some(before), ring.get(i + 1).map(|r| r.0[1])],
            tags,
            start: previous,
            sloppy: true,
        }));
    }
    sketch.line(&Line {
        way: -1,
        points: to_port,
        around: [Some(SHORE_ROAD[1]), None],
        tags: &main("Jalan Pelabuhan Contoh", "50"),
        start: None,
        sloppy: false,
    });
    let fuel = [("amenity", "fuel"), ("name", "SPBU Contoh Barat")];
    sketch.tagged(DVec2::new(1570.0, 795.0), &fuel);
    let prayer = [
        ("amenity", "place_of_worship"),
        ("religion", "muslim"),
        ("name", "Musholla Contoh Barat"),
    ];
    sketch.tagged(DVec2::new(680.0, 2060.0), &prayer);
    sketch.data
}
