//! Invented 5 x 5 km island for development. It lies in open sea south of Java
//! on purpose, so nobody can mistake it for a real place.

use crate::config::{Bounds, RegionSource, SpawnSource};
use crate::dem::DemSheet;
use crate::osm::{OsmData, Way, write_xml};
use crate::terrain::{hash01, value_noise};
use crate::{Result, in_file};
use geo::{CHUNK_SIZE, ChunkId, Island, LatLon, Mercator};
use glam::{DVec2, DVec3};
use map_format::RegionText;
use std::path::Path;

const ISLAND: Island = Island::Java;
const NEAR: LatLon = LatLon::new(-8.6, 105.5);
const CHUNKS: i32 = 10;
/// DEMNAS resolution: 0.27 arc-seconds.
const PIXEL: f64 = 0.27 / 3600.0;
const OSM_NODE_SPACING: f64 = 32.0;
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

/// Control points, tags, and whether the part is a bridge.
type Part<'a> = (&'a [[f64; 3]], &'a [(&'a str, &'a str)], bool);

struct Sample {
    corner: DVec2,
    projection: Mercator,
    /// Densified road shape used to give the land a plausible slope for a road.
    guide: Vec<DVec3>,
}

pub fn write_sample(dir: &Path) -> Result<()> {
    in_file(std::fs::create_dir_all(dir), dir)?;
    let projection = ISLAND.projection();
    let first = ChunkId::containing(ISLAND, projection.forward(NEAR));
    let mut sample = Sample {
        corner: first.origin(),
        projection,
        guide: Vec::new(),
    };
    for part in [
        COAST_SOUTH,
        COAST_NORTH,
        BRIDGE,
        COAST_AFTER,
        CLIMB,
        STEEP,
        DESCENT,
    ] {
        for pair in part.windows(2) {
            let (a, b) = (DVec3::from(pair[0]), DVec3::from(pair[1]));
            let count = (a.distance(b) / 20.0).ceil() as usize;
            sample
                .guide
                .extend((0..count).map(|i| a.lerp(b, i as f64 / count as f64)));
        }
    }

    let size = f64::from(CHUNKS) * CHUNK_SIZE;
    let west = sample.sheet(-120.0, 2300.0, 0.0);
    // 25 cm higher, like two survey sheets that do not quite agree.
    let east = sample.sheet(2270.0, size + 120.0, 0.25);
    west.write(&dir.join("dem_west.tif"))?;
    east.write(&dir.join("dem_east.tif"))?;

    let osm = write_xml(
        &sample.osm(),
        "DATA BUATAN / SYNTHETIC. Not a real place, not from OpenStreetMap.",
    );
    let path = dir.join("sample.osm");
    in_file(std::fs::write(&path, osm), &path)?;

    let low = sample.lat_lon(DVec2::splat(1.0));
    let high = sample.lat_lon(DVec2::splat(size - 1.0));
    let source = RegionSource {
        name: "Pulau Contoh".into(),
        synthetic: true,
        island: ISLAND,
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
        bounds: Bounds {
            south: low.lat,
            west: low.lon,
            north: high.lat,
            east: high.lon,
        },
        osm: "sample.osm".into(),
        dem: vec!["dem_west.tif".into(), "dem_east.tif".into()],
        overrides: Some("overrides.toml".into()),
        max_hole_cells: 600,
        seed: 1,
        spawn: SpawnSource {
            at: sample.lat_lon(DVec2::new(1000.0, 1450.0)),
            heading_deg: 350.0,
        },
    };
    let text = toml::to_string(&source).map_err(|e| e.to_string())?;
    let path = dir.join("region.toml");
    in_file(std::fs::write(&path, text), &path)?;
    let path = dir.join("overrides.toml");
    in_file(
        std::fs::write(
            &path,
            "# Manual corrections per OSM way. Negative ids are synthetic ways.\n\
             [ways.\"-7\"]\nmax_grade = 0.19\n\
             note = \"Contoh tanjakan ekstrem yang sengaja tidak diratakan\"\n",
        ),
        &path,
    )
}

impl Sample {
    fn lat_lon(&self, local: DVec2) -> LatLon {
        self.projection.inverse(self.corner + local)
    }

    fn sheet(&self, west: f64, east: f64, offset: f64) -> DemSheet {
        let size = f64::from(CHUNKS) * CHUNK_SIZE;
        let nw = self.lat_lon(DVec2::new(west, size + 120.0));
        let se = self.lat_lon(DVec2::new(east, -120.0));
        // Snap to a common pixel grid, as real sheets do.
        let snap = |v: f64| (v / PIXEL).round() * PIXEL;
        let north_west = LatLon::new(snap(nw.lat), snap(nw.lon));
        let width = ((se.lon - north_west.lon) / PIXEL).ceil() as usize;
        let height = ((north_west.lat - se.lat) / PIXEL).ceil() as usize;
        let mut values = Vec::with_capacity(width * height);
        for row in 0..height {
            for column in 0..width {
                let at = LatLon::new(
                    north_west.lat - row as f64 * PIXEL,
                    north_west.lon + column as f64 * PIXEL,
                );
                let p = self.projection.forward(at) - self.corner;
                let h = self.land(p) + offset;
                // A gap in the data, as clouds and steep slopes leave in real DEMs.
                let hole = p.distance(DVec2::new(3700.0, 2300.0)) < 70.0;
                values.push(if h < 0.3 || hole {
                    f32::NAN
                } else {
                    // Steps of 1/32 m keep the file small.
                    ((h * 32.0).round() / 32.0) as f32
                });
            }
        }
        DemSheet {
            width,
            height,
            north_west,
            step: LatLon::new(PIXEL, PIXEL),
            values,
        }
    }

    /// Height of the invented island, negative in the sea.
    fn land(&self, p: DVec2) -> f64 {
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

        // Pull the ground towards the road, so the road does not need huge cuts.
        let (mut sum, mut weight, mut nearest) = (0.0, 0.0, f64::INFINITY);
        for g in &self.guide {
            let d2 = p.distance_squared(g.truncate());
            nearest = nearest.min(d2);
            let w = 1.0 / (d2 + 400.0).powi(3);
            sum += w * g.z;
            weight += w;
        }
        let pull = libm::exp(-nearest / (2.0 * 130.0 * 130.0)) * (inland / 0.08).clamp(0.0, 1.0);
        h += (sum / weight - h) * pull;
        h += 2.6 * (value_noise(p / 58.0) - 0.5) + 0.7 * (value_noise(p / 17.0) - 0.5);

        // River valley under the bridge, flooded near the coast.
        let river = DVec2::new(p.x, p.y - 3300.0 - 25.0 * libm::sin((p.x - 794.0) / 170.0));
        let floor = -2.5 + 0.024 * (p.x - 950.0).max(0.0);
        let valley = floor + 0.4 * (river.y.abs() - 26.0).max(0.0);
        if p.x < 2050.0 { h.min(valley) } else { h }
    }

    fn osm(&self) -> OsmData {
        let mut data = OsmData::default();
        let mut next_id = -1i64;
        let mut junction_id = None;
        let mut previous: Option<i64> = None;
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
        let bridge = [("bridge", "yes"), ("layer", "1")];
        let parts: [Part; 7] = [
            (COAST_SOUTH, &coast, false),
            (COAST_NORTH, &coast, false),
            (BRIDGE, &coast, true),
            (COAST_AFTER, &coast, false),
            (CLIMB, &mountain, false),
            (STEEP, &mountain, false),
            (DESCENT, &village, false),
        ];
        // Curve through all control points of the loop, digitised with small errors.
        for (index, (part, tags, is_bridge)) in parts.into_iter().enumerate() {
            let point = |i: isize| {
                let clamped = i.clamp(0, part.len() as isize - 1) as usize;
                DVec3::from(part[clamped]).truncate()
            };
            let mut nodes = Vec::new();
            for i in 0..part.len() as isize - 1 {
                let [a, b, c, d] = [point(i - 1), point(i), point(i + 1), point(i + 2)];
                let count = (b.distance(c) / OSM_NODE_SPACING).ceil().max(1.0) as usize;
                let first = usize::from(i > 0);
                for k in first..=count {
                    let t = k as f64 / count as f64;
                    let p = (b * 2.0
                        + (c - a) * t
                        + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t * t
                        + (b * 3.0 - a - c * 3.0 + d) * t * t * t)
                        / 2.0;
                    let is_junction = p.distance(JUNCTION.truncate()) < 1e-6;
                    let id = match (is_junction, junction_id, nodes.is_empty(), previous) {
                        (true, Some(id), ..) => id,
                        // First node of a way is the last one of the way before.
                        (false, _, true, Some(id)) => id,
                        _ => {
                            let id = next_id;
                            next_id -= 1;
                            let jitter = DVec2::new(hash01(id, 0, 7), hash01(id, 1, 7)) - 0.5;
                            let p = if is_junction { p } else { p + jitter };
                            data.nodes.insert(id, rounded(self.lat_lon(p)));
                            id
                        }
                    };
                    if is_junction {
                        junction_id = Some(id);
                    }
                    nodes.push(id);
                }
            }
            previous = nodes.last().copied();
            let extra = if is_bridge { &bridge[..] } else { &[] };
            data.ways.push(Way {
                id: -(index as i64 + 2),
                nodes,
                tags: tags
                    .iter()
                    .chain(extra)
                    .chain(&[("synthetic", "yes")])
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            });
        }
        let stops: [(DVec2, &[(&str, &str)]); 2] = [
            (
                DVec2::new(918.0, 1650.0),
                &[("amenity", "fuel"), ("name", "SPBU Contoh")],
            ),
            (
                DVec2::new(1165.0, 4085.0),
                &[
                    ("amenity", "place_of_worship"),
                    ("religion", "muslim"),
                    ("name", "Musholla Contoh"),
                ],
            ),
        ];
        for (p, tags) in stops {
            let id = next_id;
            next_id -= 1;
            data.nodes.insert(id, rounded(self.lat_lon(p)));
            let tags = tags.iter().chain(&[("synthetic", "yes")]);
            let tags = tags.map(|(k, v)| (k.to_string(), v.to_string()));
            data.node_tags.insert(id, tags.collect());
        }
        let tagged = |tags: &[(&str, &str)]| {
            let tags = tags.iter().chain(&[("synthetic", "yes")]);
            tags.map(|(k, v)| (k.to_string(), v.to_string())).collect()
        };
        let lights = junction_id.expect("the loop meets itself");
        let tags = tagged(&[("highway", "traffic_signals")]);
        data.node_tags.insert(lights, tags);

        let start = self.lat_lon(DVec2::from(BEACH[0]));
        let away = |id: &i64| {
            let p = data.nodes[id];
            (p.lat - start.lat).hypot(p.lon - start.lon)
        };
        let coast_nodes = data.ways[1].nodes.iter().copied();
        let mut nodes: Vec<i64> = coast_nodes
            .min_by(|a, b| away(a).total_cmp(&away(b)))
            .into_iter()
            .collect();
        for &p in &BEACH[1..] {
            data.nodes
                .insert(next_id, rounded(self.lat_lon(DVec2::from(p))));
            nodes.push(next_id);
            next_id -= 1;
        }
        // The last way of all, so the roads above keep their numbers.
        data.ways.push(Way {
            id: -1,
            nodes,
            tags: tagged(&[
                ("highway", "residential"),
                ("width", "3.5"),
                ("surface", "asphalt"),
                ("name", "Jalan Contoh Pantai"),
            ]),
        });
        data
    }
}

/// OSM stores seven decimals, about 1 cm.
fn rounded(p: LatLon) -> LatLon {
    LatLon::new((p.lat * 1e7).round() / 1e7, (p.lon * 1e7).round() / 1e7)
}
