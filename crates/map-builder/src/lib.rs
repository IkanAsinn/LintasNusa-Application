//! Turns OpenStreetMap ways and elevation rasters into map chunks.
//!
//! Pipeline: `osm` + `dem` -> `network` (which ways form one road) ->
//! `alignment` (smooth plan) -> `profile` (smooth heights) -> `road` ->
//! `junction`, `passing`, `lanes`, `signals`, `port`, `terrain`, `scenery` -> `build`
//! (chunks on disk).

pub mod alignment;
pub mod build;
mod coast;
pub mod config;
pub mod dem;
pub mod glb;
pub mod junction;
pub mod lanes;
mod mapped;
pub mod network;
pub mod osm;
pub mod passing;
pub mod port;
pub mod profile;
pub mod rails;
pub mod road;
pub mod sample;
pub mod scenery;
pub mod signals;
pub mod site;
pub mod terrain;

/// Errors are for a person at a terminal, so plain text is enough.
pub type Result<T> = std::result::Result<T, String>;

/// Adds the file name to an error message.
pub fn in_file<T, E: std::fmt::Display>(
    result: std::result::Result<T, E>,
    path: &std::path::Path,
) -> Result<T> {
    result.map_err(|e| format!("{}: {e}", path.display()))
}
