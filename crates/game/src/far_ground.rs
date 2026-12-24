//! Coarse ground where no chunk is loaded. A real region has thousands of
//! chunks, so whole blocks are one mesh and only the blocks around the player
//! are split into chunks that can be hidden one by one.

use crate::convert::Surface;
use crate::island::Island;
use crate::streamer::chunk_position;
use geo::ChunkId;
use glam::DVec2;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{ArrayMesh, Material, MeshInstance3D, Node3D};
use godot::prelude::*;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

struct Block {
    whole: Gd<MeshInstance3D>,
    /// One for each chunk, while one of them is loaded.
    tiles: HashMap<ChunkId, Gd<MeshInstance3D>>,
}

pub struct FarGround {
    island: Rc<Island>,
    parent: Gd<Node3D>,
    material: Option<Gd<Material>>,
    origin: DVec2,
    blocks: HashMap<ChunkId, Block>,
    hidden: HashSet<ChunkId>,
}

impl FarGround {
    pub fn new(
        island: Rc<Island>,
        parent: Gd<Node3D>,
        material: Option<Gd<Material>>,
        origin: DVec2,
    ) -> Self {
        let mut ground = Self {
            island: island.clone(),
            parent,
            material,
            origin,
            blocks: HashMap::new(),
            hidden: HashSet::new(),
        };
        for (corner, mesh) in &island.blocks {
            let whole = ground.show(mesh, *corner);
            let tiles = HashMap::new();
            ground.blocks.insert(*corner, Block { whole, tiles });
        }
        ground
    }

    fn show(&mut self, mesh: &Gd<ArrayMesh>, id: ChunkId) -> Gd<MeshInstance3D> {
        let mut node = MeshInstance3D::new_alloc();
        node.set_mesh(mesh);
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
        let corner = self.island.corner(id);
        if self.blocks.get(&corner).is_some_and(|b| b.tiles.is_empty()) {
            for t in self.island.tiles_of(corner) {
                let mesh = Surface::from(&self.island.tile(t)).to_mesh();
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
        let corner = self.island.corner(id);
        let alone = !self.hidden.iter().any(|&h| self.island.corner(h) == corner);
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
