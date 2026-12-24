//! The same checks on the first real stretch. Its sources are too large for
//! Git, so without them (see `docs/ROADMAP.md`) there is nothing to check.
//!
//! `cargo test --release -p map-builder --test real_region -- --ignored`

mod common;

use common::*;
use std::sync::OnceLock;

fn region() -> &'static Region {
    static REGION: OnceLock<Region> = OnceLock::new();
    REGION.get_or_init(|| load("bakauheni"))
}

#[test]
#[ignore = "needs the raw data"]
fn neighbouring_chunks_fit_together() {
    check_neighbours(region());
    check_triangles(region());
}

#[test]
#[ignore = "needs the raw data"]
fn road_pieces_join_exactly() {
    check_joints(region());
}

#[test]
#[ignore = "needs the raw data"]
fn terrain_never_covers_the_pavement() {
    // Walls of up to 3.7 m stand between roads close to each other.
    check_clearance(region(), 3.0);
}

#[test]
#[ignore = "needs the raw data"]
fn village_things_stay_off_the_pavement() {
    check_village(region());
}
