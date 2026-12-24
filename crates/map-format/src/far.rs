use geo::{CHUNK_SIZE, Island};
use glam::DVec2;
use std::collections::BTreeMap;

use crate::UNIT;

/// Metres between far-terrain heights.
pub const FAR_SPACING: f64 = 64.0;
pub const FAR_CELLS_PER_CHUNK: usize = (CHUNK_SIZE / FAR_SPACING) as usize;
/// Chunks along a side of a block of coarse ground.
pub const FAR_BLOCK: usize = 8;
/// Coarse ground is drawn up to this far away, in metres. A region has none
/// where nobody can get this close.
pub const FAR_REACH: f64 = 32_000.0;
/// Ground lower than this is under opaque water.
pub const FAR_DEEP: f64 = -2.0;
const CELLS: usize = FAR_BLOCK * FAR_CELLS_PER_CHUNK;
/// Heights along a side of a block: also one on each side of it, for slopes.
pub const FAR_SIDE: usize = CELLS + 3;

/// Coarse ground for a whole region, drawn where no chunk is loaded. There can
/// be a whole island of it, so blocks stay packed until somebody needs them.
#[derive(Clone, Debug, PartialEq)]
pub struct FarTerrain {
    pub island: Island,
    pub synthetic: bool,
    /// Chunk index of the south-west corner.
    pub first_chunk: [i32; 2],
    /// Size in chunks.
    pub chunks: [u16; 2],
    /// By column and row of the block. Those far from all chunks and those deep
    /// under the sea are left out.
    pub(crate) blocks: BTreeMap<[u16; 2], Vec<u8>>,
}

impl FarTerrain {
    pub fn new(island: Island, synthetic: bool, first_chunk: [i32; 2], chunks: [u16; 2]) -> Self {
        Self {
            island,
            synthetic,
            first_chunk,
            chunks,
            blocks: BTreeMap::new(),
        }
    }

    /// How many blocks there can be, east and north.
    pub fn size(&self) -> [u16; 2] {
        self.chunks.map(|n| n.div_ceil(FAR_BLOCK as u16))
    }

    pub fn origin(&self) -> DVec2 {
        let [east, north] = self.first_chunk.map(f64::from);
        DVec2::new(east, north) * CHUNK_SIZE
    }

    /// Where a height of a block is. Beyond the edge of the region it repeats
    /// the last one.
    pub fn place(&self, block: [u16; 2], index: usize) -> DVec2 {
        let along = |i: usize, k: usize| {
            let last = i64::from(self.chunks[k]) * FAR_CELLS_PER_CHUNK as i64;
            let at = i64::from(block[k]) * CELLS as i64 + i as i64 - 1;
            at.clamp(0, last) as f64
        };
        let at = DVec2::new(along(index % FAR_SIDE, 0), along(index / FAR_SIDE, 1));
        self.origin() + at * FAR_SPACING
    }

    pub fn blocks(&self) -> impl Iterator<Item = [u16; 2]> {
        self.blocks.keys().copied()
    }

    pub fn has(&self, block: [u16; 2]) -> bool {
        self.blocks.contains_key(&block)
    }
}

/// One block, row-major from the south-west.
#[derive(Clone, Debug, PartialEq)]
pub struct FarBlock {
    /// In [`UNIT`]s, [`FAR_SIDE`] squared of them.
    pub heights: Vec<i32>,
    pub classes: Vec<u8>,
}

impl FarBlock {
    pub fn is_deep(&self) -> bool {
        let deep = (FAR_DEEP / UNIT) as i32;
        self.heights.iter().all(|&h| h <= deep)
    }

    /// Cells are counted from the south-west corner of the block.
    pub(crate) fn index(column: i64, row: i64) -> usize {
        (row + 1) as usize * FAR_SIDE + (column + 1) as usize
    }

    /// Is any part of this chunk above the deep sea?
    pub fn shows(&self, x: usize, y: usize) -> bool {
        const N: usize = FAR_CELLS_PER_CHUNK;
        (0..=N).any(|j| {
            (0..=N).any(|i| {
                let at = Self::index((x * N + i) as i64, (y * N + j) as i64);
                f64::from(self.heights[at]) * UNIT > FAR_DEEP
            })
        })
    }
}
