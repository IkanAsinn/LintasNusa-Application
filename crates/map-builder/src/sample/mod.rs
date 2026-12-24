//! Two invented islands for development, joined by a ferry. They lie in open
//! sea south of Java on purpose, so nobody can mistake them for real places.

mod east;
mod west;

use crate::config::{Bounds, PortSource, RegionSource};
use crate::dem::DemSheet;
use crate::osm::{OsmData, Way, write_xml};
use crate::port::ROAD_END;
use crate::terrain::hash01;
use crate::{Result, in_file};
use geo::{CHUNK_SIZE, ChunkId, Island, LatLon, Mercator};
use glam::{DVec2, DVec3};
use std::path::Path;

/// Folder names of the two regions. Their ports refer to each other by these.
pub const EAST: &str = "sample";
pub const WEST: &str = "sample_west";

/// DEMNAS resolution: 0.27 arc-seconds.
const PIXEL: f64 = 0.27 / 3600.0;
const OSM_NODE_SPACING: f64 = 32.0;
/// The elevation data reaches this far past the chunks.
const DEM_MARGIN: f64 = 120.0;
const OSM_FILE: &str = "sample.osm";

type Tags<'a> = &'a [(&'a str, &'a str)];

/// Writes the sources of both regions, each in its own folder in `parent`.
pub fn write_samples(parent: &Path) -> Result<()> {
    east::write(&parent.join(EAST))?;
    west::write(&parent.join(WEST))
}

/// The square an island is drawn on. Positions are metres east and north of
/// its south-west corner.
struct Canvas {
    island: Island,
    corner: DVec2,
    projection: Mercator,
    size: f64,
}

impl Canvas {
    /// `chunks` x `chunks`, starting with the one that contains `near`.
    fn new(island: Island, near: LatLon, chunks: i32) -> Self {
        let projection = island.projection();
        let first = ChunkId::containing(island, projection.forward(near));
        Self {
            island,
            corner: first.origin(),
            projection,
            size: f64::from(chunks) * CHUNK_SIZE,
        }
    }

    fn lat_lon(&self, local: DVec2) -> LatLon {
        self.projection.inverse(self.corner + local)
    }

    fn bounds(&self) -> Bounds {
        let low = self.lat_lon(DVec2::splat(1.0));
        let high = self.lat_lon(DVec2::splat(self.size - 1.0));
        Bounds {
            south: low.lat,
            west: low.lon,
            north: high.lat,
            east: high.lon,
        }
    }

    /// One survey sheet between two eastings. `land` gives NaN where the data
    /// has a gap; the sea has no data either.
    fn sheet(&self, west: f64, east: f64, land: impl Fn(DVec2) -> f64) -> DemSheet {
        let nw = self.lat_lon(DVec2::new(west, self.size + DEM_MARGIN));
        let se = self.lat_lon(DVec2::new(east, -DEM_MARGIN));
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
                let h = land(self.projection.forward(at) - self.corner);
                values.push(if h >= 0.3 {
                    // Steps of 1/32 m keep the file small.
                    ((h * 32.0).round() / 32.0) as f32
                } else {
                    f32::NAN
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
}

/// Middle of the quay edge and the way out to sea.
struct PortSite {
    at: DVec2,
    heading_deg: f64,
}

impl PortSite {
    fn forward(&self) -> DVec2 {
        let turn = self.heading_deg.to_radians();
        DVec2::new(libm::sin(turn), libm::cos(turn))
    }

    /// The last control points of the road to the yard, straight along the axis.
    fn road_end(&self) -> [[f64; 3]; 3] {
        [64.0, 32.0, 0.0].map(|back| {
            let p = self.at + self.forward() * (ROAD_END - back);
            [p.x, p.y, crate::port::LEVEL]
        })
    }

    /// Draws the coast so that the yard stands half on low land.
    fn shore(&self, p: DVec2, h: f64) -> f64 {
        let (forward, d) = (self.forward(), p - self.at);
        let (r, f) = (d.dot(DVec2::new(forward.y, -forward.x)), d.dot(forward));
        let outside = DVec2::new(
            (-72.0 - r).max(r - 48.0),
            (ROAD_END - 10.0 - f).max(f + 62.0),
        );
        let x = outside.max(DVec2::ZERO).length() / 34.0;
        h + (2.9 - h) * libm::exp(-x * x)
    }

    fn source(&self, canvas: &Canvas, name: &str, to: &str) -> PortSource {
        PortSource {
            name: name.into(),
            at: canvas.lat_lon(self.at),
            heading_deg: self.heading_deg,
            to: to.into(),
            to_port: 0,
            channel: Vec::new(),
        }
    }
}

/// Densified road shape used to give the land a plausible slope for a road.
#[derive(Default)]
struct Guide(Vec<DVec3>);

impl Guide {
    fn add(&mut self, line: &[[f64; 3]]) {
        for pair in line.windows(2) {
            let (a, b) = (DVec3::from(pair[0]), DVec3::from(pair[1]));
            let count = (a.distance(b) / 20.0).ceil() as usize;
            self.0
                .extend((0..count).map(|i| a.lerp(b, i as f64 / count as f64)));
        }
    }

    /// Pulls the ground towards the road, so it does not need huge cuts.
    fn pull(&self, p: DVec2, h: f64, strength: f64) -> f64 {
        let (mut sum, mut weight, mut nearest) = (0.0, 0.0, f64::INFINITY);
        for g in &self.0 {
            let d2 = p.distance_squared(g.truncate());
            nearest = nearest.min(d2);
            let w = 1.0 / (d2 + 400.0).powi(3);
            sum += w * g.z;
            weight += w;
        }
        let near = libm::exp(-nearest / (2.0 * 130.0 * 130.0));
        h + (sum / weight - h) * near * strength
    }
}

/// OSM data in the making. Ids are negative, as editors do for new things.
struct Sketch<'a> {
    canvas: &'a Canvas,
    data: OsmData,
    next_id: i64,
    /// Where roads meet, and the node there once it exists.
    joints: Vec<(DVec2, Option<i64>)>,
}

/// One OSM way through control points.
struct Line<'a> {
    way: i64,
    points: &'a [[f64; 3]],
    /// Where the road comes from and goes on to, so it has no kink there.
    around: [Option<[f64; 3]>; 2],
    tags: &'a [(&'a str, &'a str)],
    /// Node of another way to start from.
    start: Option<i64>,
    /// Digitised with small errors, as people do.
    sloppy: bool,
}

impl<'a> Sketch<'a> {
    fn new(canvas: &'a Canvas, joints: &[DVec2]) -> Self {
        Self {
            canvas,
            data: OsmData::default(),
            next_id: -1,
            joints: joints.iter().map(|&p| (p, None)).collect(),
        }
    }

    fn node(&mut self, p: DVec2) -> i64 {
        let id = self.next_id;
        self.next_id -= 1;
        self.data.nodes.insert(id, rounded(self.canvas.lat_lon(p)));
        id
    }

    fn tagged(&mut self, p: DVec2, tags: Tags) {
        let id = self.node(p);
        self.data.node_tags.insert(id, invented(tags));
    }

    /// Tags the node of a joint.
    fn mark_joint(&mut self, joint: usize, tags: Tags) {
        let id = self.joints[joint].1.expect("no road reaches this joint");
        self.data.node_tags.insert(id, invented(tags));
    }

    fn way(&mut self, id: i64, nodes: Vec<i64>, tags: Tags) {
        self.data.ways.push(Way {
            id,
            nodes,
            tags: invented(tags),
        });
    }

    /// A curve through all control points. Returns its last node.
    fn line(&mut self, line: &Line) -> i64 {
        let count = line.points.len() as isize;
        let point = |i: isize| {
            let end = line.points[i.clamp(0, count - 1) as usize];
            let beyond = match i {
                -1 => line.around[0],
                i if i == count => line.around[1],
                _ => None,
            };
            DVec3::from(beyond.unwrap_or(end)).truncate()
        };
        let mut nodes = Vec::new();
        for i in 0..count - 1 {
            let [a, b, c, d] = [point(i - 1), point(i), point(i + 1), point(i + 2)];
            let steps = (b.distance(c) / OSM_NODE_SPACING).ceil().max(1.0) as usize;
            for k in usize::from(i > 0)..=steps {
                let t = k as f64 / steps as f64;
                let p = (b * 2.0
                    + (c - a) * t
                    + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t * t
                    + (b * 3.0 - a - c * 3.0 + d) * t * t * t)
                    / 2.0;
                let joint = self.joints.iter().position(|j| p.distance(j.0) < 1e-6);
                let id = match (joint.and_then(|j| self.joints[j].1), line.start) {
                    (Some(id), _) => id,
                    (None, Some(id)) if nodes.is_empty() => id,
                    _ if joint.is_some() || !line.sloppy => self.node(p),
                    _ => {
                        let id = self.next_id;
                        self.node(p + DVec2::new(hash01(id, 0, 7), hash01(id, 1, 7)) - 0.5)
                    }
                };
                if let Some(j) = joint {
                    self.joints[j].1 = Some(id);
                }
                nodes.push(id);
            }
        }
        let last = nodes[nodes.len() - 1];
        self.way(line.way, nodes, line.tags);
        last
    }
}

fn invented(tags: Tags) -> std::collections::BTreeMap<String, String> {
    let tags = tags.iter().chain(&[("synthetic", "yes")]);
    tags.map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// OSM stores seven decimals, about 1 cm.
fn rounded(p: LatLon) -> LatLon {
    LatLon::new((p.lat * 1e7).round() / 1e7, (p.lon * 1e7).round() / 1e7)
}

fn write_source(
    dir: &Path,
    source: &RegionSource,
    osm: &OsmData,
    sheets: &[DemSheet],
    overrides: Option<&str>,
) -> Result<()> {
    in_file(std::fs::create_dir_all(dir), dir)?;
    for (name, sheet) in source.dem.iter().zip(sheets) {
        sheet.write(&dir.join(name))?;
    }
    let write = |name: &str, text: &str| {
        let path = dir.join(name);
        in_file(std::fs::write(&path, text), &path)
    };
    let note = "DATA BUATAN / SYNTHETIC. Not a real place, not from OpenStreetMap.";
    write(&source.osm[0], &write_xml(osm, note))?;
    if let (Some(name), Some(text)) = (&source.overrides, overrides) {
        write(name, text)?;
    }
    let text = toml::to_string(source).map_err(|e| e.to_string())?;
    write("region.toml", &text)
}
