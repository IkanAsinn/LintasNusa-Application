//! Everything about a map that is needed as soon as it opens: its index, its
//! roads for the player's map, and its coarse ground. It is read once and then
//! shared, because the ship turns one island into the far shore of the other
//! while the player looks on.

use crate::convert::Surface;
use crate::streamer::{read_atlas, read_far, read_manifest, read_skyline};
use geo::{CHUNK_SIZE, ChunkId};
use glam::{DVec2, Vec3};
use godot::classes::ArrayMesh;
use godot::prelude::*;
use map_format::{
    Atlas, ChunkStore, FAR_BLOCK, FAR_REACH, FarBlock, FarTerrain, MeshData, RegionManifest,
    Skyline, far_tile_mesh,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// Side of a block of coarse ground in metres.
const BLOCK_SIZE: f64 = FAR_BLOCK as f64 * CHUNK_SIZE;
/// Coarse ground this far beyond the reach stays, so that it does not come and
/// go when somebody turns around.
const KEEP: f64 = 6_000.0;

pub struct Island {
    pub folder: PathBuf,
    pub manifest: RegionManifest,
    pub chunks: Arc<ChunkStore>,
    pub atlas: Atlas,
    /// Without towers for a map that has no list of them.
    pub skyline: Skyline,
    far: FarTerrain,
    /// Finished blocks of coarse ground, by their south-west chunk.
    meshes: RefCell<HashMap<ChunkId, Gd<ArrayMesh>>>,
}

impl Island {
    /// Makes the coarse ground around a place already.
    pub fn read(
        folder: &Path,
        around: impl FnOnce(&RegionManifest) -> DVec2,
    ) -> Result<Rc<Self>, String> {
        let manifest = read_manifest(folder)?;
        let around = around(&manifest);
        let island = Self {
            atlas: read_atlas(folder)?,
            far: read_far(folder, &manifest)?,
            skyline: read_skyline(folder, &manifest)?,
            chunks: Arc::new(ChunkStore::open(folder)?),
            folder: folder.to_owned(),
            manifest,
            meshes: RefCell::default(),
        };
        for corner in island.blocks_near(around) {
            island.mesh(corner);
        }
        Ok(Rc::new(island))
    }

    fn id(&self, [x, y]: [u16; 2]) -> ChunkId {
        let [east, north] = self.far.first_chunk;
        let size = FAR_BLOCK as i32;
        let (x, y) = (i32::from(x) * size, i32::from(y) * size);
        ChunkId::new(self.far.island, east + x, north + y)
    }

    /// Column and row of the block with this chunk.
    fn block_of(&self, id: ChunkId) -> [u16; 2] {
        let [east, north] = self.far.first_chunk;
        [id.x - east, id.y - north].map(|v| (v / FAR_BLOCK as i32) as u16)
    }

    /// South-west chunk of the block around a chunk.
    pub fn corner(&self, id: ChunkId) -> ChunkId {
        self.id(self.block_of(id))
    }

    /// Blocks that can be seen from here, the nearest first.
    pub fn blocks_near(&self, here: DVec2) -> Vec<ChunkId> {
        let home = ((here - self.far.origin()) / BLOCK_SIZE).floor();
        let reach = (FAR_REACH / BLOCK_SIZE).ceil() as i32 + 1;
        let mut near = Vec::new();
        for y in home.y as i32 - reach..=home.y as i32 + reach {
            for x in home.x as i32 - reach..=home.x as i32 + reach {
                let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
                    continue;
                };
                let corner = self.id([x, y]);
                let away = distance(corner, here);
                if away < FAR_REACH && self.far.has([x, y]) {
                    near.push((away, corner));
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.into_iter().map(|n| n.1).collect()
    }

    fn unpack(&self, corner: ChunkId) -> Option<FarBlock> {
        let block = self.far.block(self.block_of(corner));
        block.unwrap_or_else(|e| {
            godot_error!("coarse ground at {corner:?}: {e}");
            None
        })
    }

    /// Coarse ground of the chunks in a block that are not all deep water.
    pub fn tiles(&self, corner: ChunkId) -> Vec<(ChunkId, MeshData)> {
        let Some(block) = self.unpack(corner) else {
            return Vec::new();
        };
        let [east, north] = self.far.first_chunk;
        let [wide, high] = self.far.chunks.map(i32::from);
        let mut tiles = Vec::new();
        for (y, x) in (0..FAR_BLOCK).flat_map(|y| (0..FAR_BLOCK).map(move |x| (y, x))) {
            let id = corner.offset(x as i32, y as i32);
            if id.x - east < wide && id.y - north < high && block.shows(x, y) {
                tiles.push((id, far_tile_mesh(&block, x, y)));
            }
        }
        tiles
    }

    /// Coarse ground of a whole block, unless it is all deep water.
    pub fn mesh(&self, corner: ChunkId) -> Option<Gd<ArrayMesh>> {
        if let Some(mesh) = self.meshes.borrow().get(&corner) {
            return Some(mesh.clone());
        }
        let mut all = MeshData::default();
        for (id, tile) in self.tiles(corner) {
            append(&mut all, tile, id.origin() - corner.origin());
        }
        if all.is_empty() {
            return None;
        }
        let mesh = Surface::from(&all).to_mesh();
        self.meshes.borrow_mut().insert(corner, mesh.clone());
        Some(mesh)
    }

    /// Lets go of coarse ground that is far away from here, and says which.
    pub fn forget(&self, here: DVec2) -> Vec<ChunkId> {
        let mut meshes = self.meshes.borrow_mut();
        let is_far = |id: &&ChunkId| distance(**id, here) > FAR_REACH + KEEP;
        let gone: Vec<ChunkId> = meshes.keys().filter(is_far).copied().collect();
        for id in &gone {
            meshes.remove(id);
        }
        gone
    }
}

/// From a place to the nearest point of a block.
fn distance(corner: ChunkId, here: DVec2) -> f64 {
    let low = corner.origin();
    here.clamp(low, low + BLOCK_SIZE).distance(here)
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
