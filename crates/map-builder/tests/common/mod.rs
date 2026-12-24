//! Both sample regions, built once per test program.
#![allow(dead_code)]

use geo::ChunkId;
use glam::DVec2;
use map_builder::build::{Built, build_region};
use map_builder::config::RoadDefaults;
use map_builder::sample::{EAST, WEST};
use map_format::*;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

pub struct Region {
    pub built: Built,
    /// As the game sees them, after a trip through the file format.
    pub chunks: BTreeMap<ChunkId, Chunk>,
}

pub fn source_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data")
        .join(name)
}

pub fn build(name: &str) -> Built {
    build_region(&source_dir(name), &RoadDefaults::load(None).unwrap()).unwrap()
}

fn load(name: &str) -> Region {
    let built = build(name);
    let chunks = built
        .chunks
        .iter()
        .map(|c| (c.id, decode_chunk(&encode_chunk(c)).unwrap()))
        .collect();
    Region { built, chunks }
}

pub fn east() -> &'static Region {
    static REGION: OnceLock<Region> = OnceLock::new();
    REGION.get_or_init(|| load(EAST))
}

pub fn west() -> &'static Region {
    static REGION: OnceLock<Region> = OnceLock::new();
    REGION.get_or_init(|| load(WEST))
}

pub fn both() -> [&'static Region; 2] {
    std::thread::scope(|s| {
        let west = s.spawn(west);
        [east(), west.join().unwrap()]
    })
}

impl Region {
    /// Ground height from whichever chunk holds the point.
    pub fn ground_at(&self, p: DVec2) -> f64 {
        self.ground(p).expect("outside the region")
    }

    /// Nothing outside the region, where the game shows open sea.
    pub fn ground(&self, p: DVec2) -> Option<f64> {
        let id = ChunkId::containing(self.built.manifest.island, p);
        let local = p - id.origin();
        Some(self.chunks.get(&id)?.terrain.height_at(local.x, local.y))
    }

    /// All objects with their world position.
    pub fn objects(&self) -> impl Iterator<Item = (&ObjectPlacement, geo::WorldPos)> {
        self.chunks.values().flat_map(|c| {
            let origin = c.id.origin();
            c.objects
                .iter()
                .map(move |o| (o, o.position.to_world(origin)))
        })
    }
}
