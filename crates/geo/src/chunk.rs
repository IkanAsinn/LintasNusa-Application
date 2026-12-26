use crate::{Island, WorldPos};
use glam::DVec2;
use std::fmt;

/// Chunk edge length in metres.
pub const CHUNK_SIZE: f64 = 512.0;

/// Index of one square map tile on an island. `x` grows east, `y` grows north.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkId {
    pub island: Island,
    pub x: i32,
    pub y: i32,
}

impl ChunkId {
    pub const fn new(island: Island, x: i32, y: i32) -> Self {
        Self { island, x, y }
    }

    /// The chunk containing a plane position. A point on a shared edge belongs
    /// to the eastern or northern chunk.
    pub fn containing(island: Island, p: DVec2) -> Self {
        Self::new(
            island,
            (p.x / CHUNK_SIZE).floor() as i32,
            (p.y / CHUNK_SIZE).floor() as i32,
        )
    }

    pub fn of(island: Island, p: WorldPos) -> Self {
        Self::containing(island, p.plane())
    }

    /// South-west corner.
    pub fn origin(self) -> DVec2 {
        DVec2::new(f64::from(self.x), f64::from(self.y)) * CHUNK_SIZE
    }

    pub fn center(self) -> DVec2 {
        self.origin() + DVec2::splat(CHUNK_SIZE / 2.0)
    }

    pub fn offset(self, dx: i32, dy: i32) -> Self {
        Self::new(self.island, self.x + dx, self.y + dy)
    }

    /// Distance from a point to the nearest part of the chunk square.
    pub fn distance_to(self, p: DVec2) -> f64 {
        let half = CHUNK_SIZE / 2.0;
        let d = (p - self.center()).abs() - DVec2::splat(half);
        d.max(DVec2::ZERO).length()
    }
}

impl fmt::Display for ChunkId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}_{}_{}", self.island.code(), self.x, self.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_positions_floor_down() {
        let id = ChunkId::containing(Island::Java, DVec2::new(-0.5, 511.9));
        assert_eq!((id.x, id.y), (-1, 0));
        assert_eq!(id.origin(), DVec2::new(-512.0, 0.0));
    }

    #[test]
    fn distance_is_zero_inside() {
        let id = ChunkId::new(Island::Java, 0, 0);
        assert_eq!(id.distance_to(DVec2::new(10.0, 10.0)), 0.0);
        assert_eq!(id.distance_to(DVec2::new(612.0, 100.0)), 100.0);
    }
}
