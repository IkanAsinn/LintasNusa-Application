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
mod paving;
pub mod pbf;
pub mod port;
pub mod profile;
pub mod rails;
pub mod road;
pub mod sample;
pub mod scenery;
pub mod signals;
pub mod signs;
pub mod site;
pub mod terrain;
pub mod tolls;

/// Errors are for a person at a terminal, so plain text is enough.
pub type Result<T> = std::result::Result<T, String>;

/// Adds the file name to an error message.
pub fn in_file<T, E: std::fmt::Display>(
    result: std::result::Result<T, E>,
    path: &std::path::Path,
) -> Result<T> {
    result.map_err(|e| format!("{}: {e}", path.display()))
}

/// Runs `f` for every item on all cores. Results keep the input order, so the
/// output does not depend on scheduling.
pub(crate) fn in_parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut results: Vec<(usize, R)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(item) = items.get(i) else {
                            return done;
                        };
                        done.push((i, f(item)));
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("worker panicked"))
            .collect()
    });
    results.sort_by_key(|r| r.0);
    results.into_iter().map(|r| r.1).collect()
}
