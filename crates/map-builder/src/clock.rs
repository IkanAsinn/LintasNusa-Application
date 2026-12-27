//! Says on stderr how long each part of a build took, if asked to.

use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();

/// From now on [`mark`] prints.
pub fn start() {
    START.get_or_init(Instant::now);
}

/// Something is finished. Seconds since the start, then the memory in use now
/// and at most so far, where the system tells.
pub fn mark(what: &str) {
    let Some(start) = START.get() else { return };
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let megabytes = |key: &str| {
        let line = status.lines().find_map(|l| l.strip_prefix(key));
        let kilobytes = line.and_then(|l| l.trim_matches([':', ' ', '\t', 'k', 'B']).parse().ok());
        kilobytes.map_or("?".into(), |k: u64| (k / 1024).to_string())
    };
    eprintln!(
        "{:7.1} s {:>6} MB (most {:>6} MB)  {what}",
        start.elapsed().as_secs_f64(),
        megabytes("VmRSS"),
        megabytes("VmHWM"),
    );
}
