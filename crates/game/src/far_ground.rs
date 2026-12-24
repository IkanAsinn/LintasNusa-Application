//! Coarse ground where no chunk is loaded. A real region has thousands of
//! chunks, so whole blocks are one mesh and only the blocks around the player
//! are split into chunks that can be hidden one by one.

use crate::convert::Surface;
use crate::streamer::chunk_position;
use geo::{CHUNK_SIZE, ChunkId};
use glam::{DVec2, Vec3};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{Material, MeshInstance3D, Node3D};
use godot::prelude::*;
use map_format::{FAR_CELLS_PER_CHUNK, FarTerrain, MeshData, far_tile_mesh};
use std::collections::{HashMap, HashSet};

/// Side of a block in chunks.
const BLOCK: i32 = 8;
/// Ground lower than this is under opaque water.
const DEEP: f64 = -2.0;

struct Block {
    whole: Gd<MeshInstance3D>,
    /// One for each chunk, while one of them is loaded.
    tiles: HashMap<ChunkId, Gd<MeshInstance3D>>,
}

pub struct FarGround {
    far: FarTerrain,
    parent: Gd<Node3D>,
    material: Option<Gd<Material>>,
    origin: DVec2,
    blocks: HashMap<ChunkId, Block>,
    hidden: HashSet<ChunkId>,
}

impl FarGround {
    pub fn new(
        far: FarTerrain,
        parent: Gd<Node3D>,
        material: Option<Gd<Material>>,
        origin: DVec2,
    ) -> Self {
        let mut ground = Self {
            far,
            parent,
            material,
            origin,
            blocks: HashMap::new(),
            hidden: HashSet::new(),
        };
        let [wide, high] = ground.far.chunks.map(i32::from);
        for y in (0..high).step_by(BLOCK as usize) {
            for x in (0..wide).step_by(BLOCK as usize) {
                let corner = ground.id(x, y);
                let mut mesh = MeshData::default();
                for id in ground.tiles_of(corner) {
                    let by = id.origin() - corner.origin();
                    append(&mut mesh, ground.tile(id), by);
                }
                if mesh.is_empty() {
                    continue;
                }
                let whole = ground.show(&mesh, corner);
                let tiles = HashMap::new();
                ground.blocks.insert(corner, Block { whole, tiles });
            }
        }
        ground
    }

    fn id(&self, x: i32, y: i32) -> ChunkId {
        let [east, north] = self.far.first_chunk;
        ChunkId::new(self.far.island, east + x, north + y)
    }

    /// South-west chunk of the block around a chunk.
    fn corner(&self, id: ChunkId) -> ChunkId {
        let [east, north] = self.far.first_chunk;
        let (x, y) = (id.x - east, id.y - north);
        self.id(x - x.rem_euclid(BLOCK), y - y.rem_euclid(BLOCK))
    }

    /// Chunks of a block that are not all deep water.
    fn tiles_of(&self, corner: ChunkId) -> Vec<ChunkId> {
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

    fn tile(&self, id: ChunkId) -> MeshData {
        let [east, north] = self.far.first_chunk;
        far_tile_mesh(&self.far, (id.x - east) as usize, (id.y - north) as usize)
    }

    fn show(&mut self, mesh: &MeshData, id: ChunkId) -> Gd<MeshInstance3D> {
        let mut node = MeshInstance3D::new_alloc();
        node.set_mesh(&Surface::from(mesh).to_mesh());
        node.set_material_override(self.material.as_ref());
        node.set_position(chunk_position(id, self.origin));
        // Too far away and too coarse for shadows anybody could see.
        node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        self.parent.add_child(&node);
        node
    }

    /// The chunk itself is drawn now.
    pub fn hide(&mut self, id: ChunkId) {
        if !self.hidden.insert(id) {
            return;
        }
        let corner = self.corner(id);
        if self.blocks.get(&corner).is_some_and(|b| b.tiles.is_empty()) {
            let tiles: Vec<_> = self
                .tiles_of(corner)
                .into_iter()
                .map(|t| (t, self.tile(t)))
                .collect();
            for (t, mesh) in tiles {
                let node = self.show(&mesh, t);
                let block = self.blocks.get_mut(&corner).expect("just seen");
                block.tiles.insert(t, node);
            }
        }
        if let Some(block) = self.blocks.get_mut(&corner) {
            block.whole.set_visible(false);
            if let Some(tile) = block.tiles.get_mut(&id) {
                tile.set_visible(false);
            }
        }
    }

    /// The chunk is gone again.
    pub fn reveal(&mut self, id: ChunkId) {
        if !self.hidden.remove(&id) {
            return;
        }
        let corner = self.corner(id);
        let alone = !self.hidden.iter().any(|&h| self.corner(h) == corner);
        let Some(block) = self.blocks.get_mut(&corner) else {
            return;
        };
        if alone {
            block.whole.set_visible(true);
            for (_, mut tile) in block.tiles.drain() {
                tile.queue_free();
            }
        } else if let Some(tile) = block.tiles.get_mut(&id) {
            tile.set_visible(true);
        }
    }

    pub fn move_to_origin(&mut self, origin: DVec2) {
        self.origin = origin;
        for (&corner, block) in &mut self.blocks {
            block.whole.set_position(chunk_position(corner, origin));
            for (&id, tile) in &mut block.tiles {
                tile.set_position(chunk_position(id, origin));
            }
        }
    }

    pub fn close(&mut self) {
        for (_, mut block) in self.blocks.drain() {
            block.whole.queue_free();
            for (_, mut tile) in block.tiles.drain() {
                tile.queue_free();
            }
        }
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
    to.indices.extend(tile.indices.iter().map(|i| i + first));
}
