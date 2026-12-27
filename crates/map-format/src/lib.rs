//! On-disk chunk format and the meshes derived from it.
//!
//! The byte layout is documented in `docs/MAP_FORMAT.md`. Bump
//! [`FORMAT_VERSION`] whenever it changes.

mod atlas;
mod chunk;
mod codec;
mod far;
mod mesh;
mod region;
pub mod sea;
mod signal;
mod skyline;
mod store;
mod terrain;
mod wire;

pub use atlas::{ATLAS_FILE, Atlas, AtlasPlace, AtlasRoad, PlaceKind, simplify};
pub use chunk::*;
pub use codec::{FormatError, decode_chunk, encode_chunk};
pub use far::{
    FAR_BLOCK, FAR_CELLS_PER_CHUNK, FAR_REACH, FAR_SIDE, FAR_SPACING, FarBlock, FarTerrain,
};
pub use mesh::{
    MeshData, SHOULDER_DROP, bridge_sides_mesh, far_tile_mesh, junction_mesh, pave_shoulders,
    rail_mesh, rail_walls, road_mesh, road_pavement, strips_mesh, terrain_mesh,
};
pub use region::{
    Landmark, LandmarkKind, MANIFEST_FILE, Port, RegionManifest, RegionText, Spawn, chunk_file_name,
};
pub use signal::Light;
pub use skyline::Skyline;
pub use store::{ChunkStore, PACK_INDEX_FILE, pack_chunks, pack_file_name};
pub use terrain::{
    BASE_CELLS, BASE_SPACING, BASE_VERTS, FINE_PER_CELL, FINE_SPACING, FINE_VERTS, RefinedMask,
    TerrainPatch, TerrainTile, pack_normal, unpack_normal,
};

/// Version of the binary chunk and far-terrain files.
pub const FORMAT_VERSION: u16 = 8;

/// Positions are stored as integers of this many metres (1/1024 m). Both the
/// step and every coordinate inside a chunk are exact in `f32`, so two chunks
/// that store the same world point always produce the same vertex.
pub const UNIT: f64 = 1.0 / 1024.0;

/// Rounds metres to storage units.
pub fn to_units(metres: f64) -> i32 {
    (metres / UNIT).round() as i32
}

/// Storage units to metres.
pub fn from_units(units: i32) -> f64 {
    f64::from(units) * UNIT
}
