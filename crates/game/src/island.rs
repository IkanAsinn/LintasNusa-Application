//! Everything about a map that is needed as soon as it opens: its index, its
//! roads for the player's map, and its coarse ground. It is read once and then
//! shared, because the ship turns one island into the far shore of the other
//! while the player looks on.

use crate::convert::Surface;
use crate::streamer::{read_atlas, read_far, read_manifest};
use geo::{CHUNK_SIZE, ChunkId};
use glam::{DVec2, Vec3};
use godot::classes::ArrayMesh;
use godot::prelude::*;
use map_format::{Atlas, FAR_CELLS_PER_CHUNK, FarTerrain, MeshData, RegionManifest, far_tile_mesh};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Side of a block of coarse ground in chunks.
pub const BLOCK: i32 = 8;
/// Ground lower than this is under opaque water.
const DEEP: f64 = -2.0;

pub struct Island {
    pub folder: PathBuf,
    pub manifest: RegionManifest,
    pub atlas: Atlas,
    far: FarTerrain,
    /// The coarse ground, by the south-west chunk of each block.
    pub blocks: Vec<(ChunkId, Gd<ArrayMesh>)>,
}

impl Island {
    pub fn read(folder: &Path) -> Result<Rc<Self>, String> {
        let manifest = read_manifest(folder)?;
        let mut island = Self {
            atlas: read_atlas(folder)?,
            far: read_far(folder, &manifest)?,
            folder: folder.to_owned(),
            manifest,
            blocks: Vec::new(),
        };
        let [wide, high] = island.far.chunks.map(i32::from);
        for y in (0..high).step_by(BLOCK as usize) {
            for x in (0..wide).step_by(BLOCK as usize) {
                let corner = island.id(x, y);
                let mut mesh = MeshData::default();
                for id in island.tiles_of(corner) {
                    append(&mut mesh, island.tile(id), id.origin() - corner.origin());
                }
                if !mesh.is_empty() {
                    let mesh = Surface::from(&mesh).to_mesh();
                    island.blocks.push((corner, mesh));
                }
            }
        }
        Ok(Rc::new(island))
    }

    fn id(&self, x: i32, y: i32) -> ChunkId {
        let [east, north] = self.far.first_chunk;
        ChunkId::new(self.far.island, east + x, north + y)
    }

    /// South-west chunk of the block around a chunk.
    pub fn corner(&self, id: ChunkId) -> ChunkId {
        let [east, north] = self.far.first_chunk;
        let (x, y) = (id.x - east, id.y - north);
        self.id(x - x.rem_euclid(BLOCK), y - y.rem_euclid(BLOCK))
    }

    /// Chunks of a block that are not all deep water.
    pub fn tiles_of(&self, corner: ChunkId) -> Vec<ChunkId> {
        let [east, north] = self.far.first_chunk;
        let [wide, high] = self.far.chunks.map(i32::from);
        let inside = |id: &ChunkId| id.x - east < wide && id.y - north < high;
        (0..BLOCK * BLOCK)
            .map(|i| corner.offset(i % BLOCK, i / BLOCK))
            .filter(inside)
            .filter(|id| {
                let n = FAR_CELLS_PER_CHUNK;
                let (c, r) = ((id.x - east) as usize * n, (id.y - north) as usize * n);
                (0..=n).any(|j| (0..=n).any(|i| self.far.height(c + i, r + j) > DEEP))
            })
            .collect()
    }

    /// Coarse ground of one chunk.
    pub fn tile(&self, id: ChunkId) -> MeshData {
        let [east, north] = self.far.first_chunk;
        far_tile_mesh(&self.far, (id.x - east) as usize, (id.y - north) as usize)
    }
}

/// Adds a tile that lies `by` metres east and north of the corner.
fn append(to: &mut MeshData, tile: MeshData, by: DVec2) {
    let first = to.positions.len() as u32;
    let [east, north] = [by.x as f32, by.y as f32];
    debug_assert_eq!(by % CHUNK_SIZE, DVec2::ZERO);
    let moved = tile
        .positions
        .iter()
        .map(|p| *p + Vec3::new(east, 0.0, -north));
    to.positions.extend(moved);
    to.normals.extend(tile.normals);
    to.colors.extend(tile.colors);
    to.blend.extend(tile.blend);
    to.uvs
        .extend(tile.uvs.iter().map(|uv| [uv[0] + east, uv[1] + north]));
    to.uv2s.extend(tile.uv2s);
    to.rules.extend(tile.rules);
    to.margins.extend(tile.margins);
    to.indices.extend(tile.indices.iter().map(|i| i + first));
}
