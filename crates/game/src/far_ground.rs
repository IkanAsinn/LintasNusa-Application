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

impl Block {
    fn free(mut self) {
        self.whole.queue_free();
        for (_, mut tile) in self.tiles {
            tile.queue_free();
        }
    }
}

pub struct FarGround {
    island: Rc<Island>,
    parent: Gd<Node3D>,
    material: Option<Gd<Material>>,
    origin: DVec2,
    blocks: HashMap<ChunkId, Block>,
    hidden: HashSet<ChunkId>,
    /// Where the player was when somebody last looked which blocks are near.
    looked_from: DVec2,
    /// Blocks to come, the nearest last.
    missing: Vec<ChunkId>,
}

/// Metres to go before looking again.
const LOOK_AGAIN: f64 = 500.0;

impl FarGround {
    pub fn new(
        island: Rc<Island>,
        parent: Gd<Node3D>,
        material: Option<Gd<Material>>,
        origin: DVec2,
    ) -> Self {
        let mut ground = Self {
            island,
            parent,
            material,
            origin,
            blocks: HashMap::new(),
            hidden: HashSet::new(),
            looked_from: origin,
            missing: Vec::new(),
        };
        // The player starts close to the origin.
        ground.look_around(origin);
        while let Some(corner) = ground.missing.pop() {
            ground.add(corner);
        }
        ground
    }

    /// Call once per frame. Makes at most one block.
    pub fn update(&mut self, here: DVec2) {
        if here.distance(self.looked_from) > LOOK_AGAIN {
            self.look_around(here);
        }
        if let Some(corner) = self.missing.pop() {
            self.add(corner);
        }
    }

    fn look_around(&mut self, here: DVec2) {
        self.looked_from = here;
        for corner in self.island.forget(here) {
            if let Some(block) = self.blocks.remove(&corner) {
                block.free();
            }
        }
        self.missing = self.island.blocks_near(here);
        self.missing.retain(|c| !self.blocks.contains_key(c));
        self.missing.reverse();
    }

    fn add(&mut self, corner: ChunkId) {
        let Some(mesh) = self.island.mesh(corner) else {
            return;
        };
        let whole = self.show(&mesh, corner);
        let tiles = HashMap::new();
        self.blocks.insert(corner, Block { whole, tiles });
        let hidden = self.hidden.iter().copied();
        let inside: Vec<_> = hidden
            .filter(|&id| self.island.corner(id) == corner)
            .collect();
        for id in inside {
            self.make_way(id);
        }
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
        if self.hidden.insert(id) {
            self.make_way(id);
        }
    }

    fn make_way(&mut self, id: ChunkId) {
        let corner = self.island.corner(id);
        if self.blocks.get(&corner).is_some_and(|b| b.tiles.is_empty()) {
            for (t, tile) in self.island.tiles(corner) {
                let node = self.show(&Surface::from(&tile).to_mesh(), t);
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
        for (_, block) in self.blocks.drain() {
            block.free();
        }
    }
}
