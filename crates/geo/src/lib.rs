//! Projection, world coordinates and chunk indexing. No engine types here.

mod chunk;
mod mercator;
mod origin;

pub use chunk::{CHUNK_SIZE, ChunkId};
pub use mercator::{Island, LatLon, Mercator};
pub use origin::{FloatingOrigin, ORIGIN_SHIFT_DISTANCE};

use glam::{DVec2, Vec3};

/// Position on one island's projected plane, in metres. Always `f64`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldPos {
    pub east: f64,
    pub north: f64,
    pub up: f64,
}

impl WorldPos {
    pub const fn new(east: f64, north: f64, up: f64) -> Self {
        Self { east, north, up }
    }

    pub fn plane(self) -> DVec2 {
        DVec2::new(self.east, self.north)
    }

    /// Engine-space position (`+X` east, `+Y` up, `-Z` north) relative to a local origin.
    /// The subtraction happens in `f64`; only the small result becomes `f32`.
    pub fn to_local(self, origin: DVec2) -> Vec3 {
        Vec3::new(
            (self.east - origin.x) as f32,
            self.up as f32,
            (origin.y - self.north) as f32,
        )
    }

    /// Inverse of [`WorldPos::to_local`].
    pub fn from_local(local: Vec3, origin: DVec2) -> Self {
        Self {
            east: origin.x + f64::from(local.x),
            north: origin.y - f64::from(local.z),
            up: f64::from(local.y),
        }
    }
}
