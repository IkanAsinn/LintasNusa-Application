//! Turns OpenStreetMap ways and elevation rasters into map chunks.
//!
//! Pipeline: `osm` + `dem` -> `network` (which ways form one road) ->
//! `alignment` (smooth plan) -> `profile` (smooth heights) -> `road` ->
//! `junction`, `passing`, `lanes`, `signals`, `port`, `landmark`, `terrain`, `scenery` -> `build`
//! (chunks on disk).

pub mod alignment;
mod bare;
pub mod build;
mod clear;
pub mod clock;
mod coast;
pub mod config;
pub mod dem;
pub mod fetch;
pub mod glb;
pub mod junction;
pub mod lamps;
pub mod landmark;
pub mod lanes;
mod mapped;
pub mod network;
pub mod osm;
pub mod passing;
mod paving;
pub mod pbf;
mod place;
pub mod port;
pub mod profile;
pub mod rails;
pub mod road;
pub mod sample;
pub mod scenery;
pub mod signals;
pub mod signs;
pub mod site;
mod spread;
mod stack;
pub mod street;
pub mod terrain;
pub mod tolls;
pub mod towers;

/// Errors are for a person at a terminal, so plain text is enough.
pub type Result<T> = std::result::Result<T, String>;

/// Angle from one direction to another, counterclockwise. The same on every
/// system, unlike what the standard library works out.
pub(crate) fn angle_between(a: glam::DVec2, b: glam::DVec2) -> f64 {
    libm::atan2(a.perp_dot(b), a.dot(b))
}

/// Adds the file name to an error message.
pub fn in_file<T, E: std::fmt::Display>(
    result: std::result::Result<T, E>,
    path: &std::path::Path,
) -> Result<T> {
    result.map_err(|e| format!("{}: {e}", path.display()))
}

/// Runs `f` for every item on all cores. Results keep the input order, so the
/// output does not depend on scheduling.
pub fn in_parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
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

/// The same, but goes through the items by place. Neighbours come soon after
/// each other, so what is worked out for one is still there for the next. The
/// results are in the order of the items.
pub(crate) fn in_parallel_near<T: Sync, R: Send>(
    items: &[T],
    place: impl Fn(&T) -> glam::DVec2,
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    const SQUARE: f64 = 2048.0;
    let mut order: Vec<([i64; 2], usize)> = items
        .iter()
        .map(|t| (place(t) / SQUARE).floor())
        .map(|c| [c.x as i64, c.y as i64])
        .zip(0..)
        .collect();
    order.sort_unstable();
    let found = in_parallel(&order, |&(_, i)| f(&items[i]));
    let mut found: Vec<(usize, R)> = order.iter().map(|o| o.1).zip(found).collect();
    found.sort_by_key(|r| r.0);
    found.into_iter().map(|r| r.1).collect()
}
