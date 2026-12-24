//! Ferry ports: the ground under the yard, the basin, the road that ends
//! there, and open water between the two sample islands. The measures are
//! those of the terminal and ship models.

mod common;

use common::port::*;
use common::*;
use geo::LatLon;
use glam::DVec2;
use map_builder::sample::{EAST, WEST};
use map_format::*;

#[test]
fn ports_point_at_each_other() {
    let [east, west] = both();
    for (from, to, name) in [(east, west, WEST), (west, east, EAST)] {
        assert_eq!(port(from).to, name);
        assert!(port(from).to_port < to.built.manifest.ports.len());
    }
    // The manifest survives the trip through its file.
    let manifest = &east.built.manifest;
    let text = toml::to_string(manifest).unwrap();
    assert_eq!(&toml::from_str::<RegionManifest>(&text).unwrap(), manifest);
    let old = &text[..text.find("[[ports]]").unwrap()];
    assert_eq!(toml::from_str::<RegionManifest>(old).unwrap().ports, []);
}

#[test]
fn ground_stays_below_the_yard_and_meets_its_rim() {
    both().into_iter().for_each(check_yard_ground);
}

#[test]
fn a_ship_fits_into_the_basin() {
    both().into_iter().for_each(check_basin);
}

#[test]
fn the_road_ends_exactly_at_the_yard() {
    both().into_iter().for_each(check_yard_road);
}

#[test]
fn only_the_port_buildings_stand_on_the_yard() {
    both().into_iter().for_each(check_yard_buildings);
}

#[test]
fn port_buildings_do_not_overlap() {
    both().into_iter().for_each(check_yard_gaps);
}

fn lat_lon(region: &Region, p: DVec2) -> LatLon {
    region.built.manifest.island.projection().inverse(p)
}

/// Metres on a sphere, which is within half a percent of the ellipsoid.
fn distance(a: LatLon, b: LatLon) -> f64 {
    let [x, y] = [a, b].map(|p| [p.lat.to_radians(), p.lon.to_radians()]);
    let h = ((y[0] - x[0]) / 2.0).sin().powi(2)
        + x[0].cos() * y[0].cos() * ((y[1] - x[1]) / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * h.sqrt().asin()
}

#[test]
fn there_is_open_water_all_the_way() {
    let regions = both();
    let [a, b] = regions.map(|r| lat_lon(r, at(port(r), 0.0, 0.0)));
    let long = distance(a, b);
    println!("{:.2} km from port to port", long / 1000.0);
    assert!((24_000.0..32_000.0).contains(&long));

    // Work on the plane of the eastern island; the other one is 28 km away.
    let plane = regions[0].built.manifest.island.projection();
    let [a, b] = [a, b].map(|p| plane.forward(p));
    let [out_a, out_b] = regions.map(|r| axes(port(r))[0]);
    let straight: Vec<DVec2> = (0..=6000)
        .map(|i| a.lerp(b, f64::from(i) / 6000.0))
        .collect();
    // Leaves both ports straight ahead.
    let bend = |reach: f64| -> Vec<DVec2> {
        let points = [a, a + out_a * reach, b + out_b * reach, b];
        (0..=6000)
            .map(|i| {
                let t = f64::from(i) / 6000.0;
                let s = 1.0 - t;
                points[0] * (s * s * s)
                    + points[1] * (3.0 * s * s * t)
                    + points[2] * (3.0 * s * t * t)
                    + points[3] * (t * t * t)
            })
            .collect()
    };
    for (name, line) in [
        ("straight", straight),
        ("bend of 2 km", bend(2000.0)),
        ("bend of 6 km", bend(6000.0)),
    ] {
        let (mut highest, mut on_map) = (f64::NEG_INFINITY, 0);
        for p in line {
            if p.distance(a).min(p.distance(b)) < 300.0 {
                continue;
            }
            for region in regions {
                let there = region.built.manifest.island.projection();
                if let Some(h) = region.ground(there.forward(plane.inverse(p))) {
                    highest = highest.max(h);
                    on_map += 1;
                }
            }
        }
        println!("{name}: {on_map} points on the maps, ground up to {highest:.1} m");
        assert!(on_map > 20 && highest < -3.0, "{name}: ground at {highest}");
    }
}

#[test]
fn a_ship_has_200_m_of_map_ahead() {
    for region in both() {
        let port = port(region);
        for r in [-20.0, 0.0, 20.0] {
            for f in metres(0.0, 200.0) {
                assert!(region.ground(at(port, r, f)).is_some());
            }
        }
    }
}

#[test]
fn the_nearest_road_to_the_spawn_leads_there() {
    let region = west();
    let spawn = region.built.manifest.spawn;
    let away = DVec2::new(spawn.east, spawn.north).distance(at(port(region), 0.0, -150.0));
    println!("spawn {away:.0} m from the yard");
    assert!((100.0..600.0).contains(&away));
}
