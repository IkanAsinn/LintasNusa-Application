use crate::UNIT;
use geo::{CHUNK_SIZE, Island};
use glam::DVec2;

/// Metres between far-terrain heights.
pub const FAR_SPACING: f64 = 64.0;
pub const FAR_CELLS_PER_CHUNK: usize = (CHUNK_SIZE / FAR_SPACING) as usize;

/// Coarse ground for a whole region, drawn where no chunk is loaded.
#[derive(Clone, Debug, PartialEq)]
pub struct FarTerrain {
    pub island: Island,
    pub synthetic: bool,
    /// Chunk index of the south-west corner.
    pub first_chunk: [i32; 2],
    /// Size in chunks.
    pub chunks: [u16; 2],
    /// Row-major from the south-west, in [`UNIT`]s.
    pub heights: Vec<i32>,
    pub classes: Vec<u8>,
}

impl FarTerrain {
    pub fn columns(&self) -> usize {
        usize::from(self.chunks[0]) * FAR_CELLS_PER_CHUNK + 1
    }

    pub fn rows(&self) -> usize {
        usize::from(self.chunks[1]) * FAR_CELLS_PER_CHUNK + 1
    }

    pub fn origin(&self) -> DVec2 {
        DVec2::new(
            f64::from(self.first_chunk[0]),
            f64::from(self.first_chunk[1]),
        ) * CHUNK_SIZE
    }

    pub fn height(&self, column: usize, row: usize) -> f64 {
        f64::from(self.heights[row * self.columns() + column]) * UNIT
    }
}
