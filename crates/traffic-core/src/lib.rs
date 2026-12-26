//! Drivers around the player: they keep left, follow, give way, stop at red
//! lights, overtake where the road allows it, and react to the player.
//!
//! Positions are metres on the plane of the island (east, north, up), the same
//! as `geo::WorldPos`. Nothing here knows about the game engine.

mod config;
mod driver;
mod graph;
mod path;
mod random;
mod traffic;

pub use config::{Class, Config, Kind, Manners};
pub use graph::{Graph, Lane};
pub use random::Random;
pub use traffic::{Actor, Blinker, Eye, Space, Traffic, Vehicle};
