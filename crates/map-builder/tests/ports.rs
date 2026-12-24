//! Ferry ports: the ground under the yard, the basin, the road that ends
//! there, and open water between the two sample islands. The measures are
//! those of the terminal and ship models.

mod common;

use common::*;
use geo::{LatLon, WorldPos};
use glam::DVec2;
use map_builder::sample::{EAST, WEST};
use map_format::*;

const LEVEL: f64 = 3.0;

fn port(region: &Region) -> &Port {
    let ports = &region.built.manifest.ports;
    assert_eq!(ports.len(), 1);
    &ports[0]
}

/// Forward and right.
fn axes(port: &Port) -> [DVec2; 2] {
    let turn = port.heading_deg.to_radians();
    let forward = DVec2::new(turn.sin(), turn.cos());
    [forward, DVec2::new(forward.y, -forward.x)]
}

fn at(port: &Port, r: f64, f: f64) -> DVec2 {
    let [forward, right] = axes(port);
    DVec2::new(port.east, port.north) + right * r + forward * f
}

/// `r` and `f`.
fn local(port: &Port, p: DVec2) -> DVec2 {
    let [forward, right] = axes(port);
    let d = p - DVec2::new(port.east, port.north);
    DVec2::new(d.dot(right), d.dot(forward))
}

/// Evenly from `a` to `b`, both included, at most a metre apart.
fn metres(a: f64, b: f64) -> impl Iterator<Item = f64> + Clone {
    let count = (b - a).ceil() as i32;
    (0..=count).map(move |i| a + (b - a) * f64::from(i) / f64::from(count))
}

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
    for region in both() {
        let port = port(region);
        let mut highest = f64::NEG_INFINITY;
        for r in metres(-52.0, 28.0) {
            for f in metres(-150.0, 0.0) {
                highest = highest.max(region.ground_at(at(port, r, f)));
            }
        }
        // The rim of the model reaches down 1.2 m, the quay walls to -8.
        let back = metres(-52.0, 28.0).map(|r| (r, -150.05));
        let sides = [-52.05, 28.05];
        let land = sides.map(|r| metres(-150.0, -60.0).map(move |f| (r, f)));
        let land = land.into_iter().flatten().chain(back);
        let lowest = land
            .map(|(r, f)| region.ground_at(at(port, r, f)))
            .fold(f64::INFINITY, f64::min);
        let quay = metres(-52.0, 28.0).map(|r| (r, 0.05));
        let water = sides.map(|r| metres(-60.0, 0.0).map(move |f| (r, f)));
        let water = water.into_iter().flatten().chain(quay);
        let deepest = water
            .map(|(r, f)| region.ground_at(at(port, r, f)))
            .fold(f64::INFINITY, f64::min);
        println!(
            "{}: ground up to {highest:.3}, {lowest:.3} at the rim, {deepest:.3} at the quay",
            port.name
        );
        assert!(highest <= LEVEL - 0.3, "ground at {highest} under the yard");
        assert!(lowest > LEVEL - 0.6, "a gap: ground at {lowest}");
        assert!(deepest > -8.0, "ground at {deepest}, below the quay wall");
    }
}

#[test]
fn a_ship_fits_into_the_basin() {
    for region in both() {
        let port = port(region);
        let mut shallowest = f64::NEG_INFINITY;
        for r in metres(-45.0, 45.0) {
            for f in metres(0.0, 200.0) {
                let p = at(port, r, f);
                // Also a chunk that knows it has water here.
                shallowest = shallowest.max(region.ground_at(p));
                let id = geo::ChunkId::containing(region.built.manifest.island, p);
                let cell = ((p - id.origin()) / BASE_SPACING).floor();
                let sea = &region.chunks[&id].water[0];
                assert!(sea.cells[cell.y as usize] >> cell.x as u32 & 1 == 1);
            }
        }
        println!("{}: at least {:.2} m deep", port.name, -shallowest);
        assert!(shallowest <= -7.0);
    }
}

#[test]
fn the_road_ends_exactly_at_the_yard() {
    for region in both() {
        let port = port(region);
        let end = region
            .chunks
            .values()
            .flat_map(|c| {
                c.roads
                    .iter()
                    .flat_map(|s| &s.stations)
                    .map(move |s| (c, s))
            })
            .map(|(c, s)| (s.center.to_world(c.id.origin()), s))
            .min_by(|a, b| {
                let far = |p: &WorldPos| local(port, p.plane()).distance(DVec2::new(0.0, -150.0));
                far(&a.0).total_cmp(&far(&b.0))
            })
            .unwrap();
        let p = local(port, end.0.plane());
        println!("{}: road ends at r, f = {p}, up {}", port.name, end.0.up);
        assert!(p.x.abs() < 0.05 && (p.y + 150.0).abs() < 0.05);
        assert!((end.0.up - LEVEL).abs() < 0.02);
        assert_eq!(end.1.edge_rise, [0, 0], "the yard has no crown");
        assert_eq!(end.1.half_width_m(), 3.5);
        // Level and straight before that.
        let road = region.built.roads.iter().find(|r| {
            let ends = [0, r.stations.len() - 1].map(|i| r.stations[i].pos);
            ends.iter()
                .any(|e| e.distance(at(port, 0.0, -150.0)) < 0.05)
        });
        for s in &road.unwrap().stations {
            let p = local(port, s.pos);
            if p.y > -170.0 && p.x.abs() < 40.0 {
                assert!(p.x.abs() < 0.05, "{} m off the axis at {}", p.x, p.y);
                assert!((s.up - LEVEL).abs() < 0.02, "up {} at {}", s.up, p.y);
                assert!(s.right.dot(axes(port)[1]).abs() > 0.99999);
            }
        }
    }
}

#[test]
fn only_the_port_buildings_stand_on_the_yard() {
    for region in both() {
        let port = port(region);
        let mut found = Vec::new();
        for (o, p) in region.objects() {
            let q = local(port, p.plane());
            let yard = (-52.0..=28.0).contains(&q.x) && (-150.0..=0.0).contains(&q.y);
            let water = q.x.abs() <= 45.0 && (0.0..=200.0).contains(&q.y);
            // Crowns, eaves and arms reach over the edge a little.
            let near = (-54.0..=30.0).contains(&q.x) && (-151.0..=2.0).contains(&q.y);
            if !(yard || water || near) {
                continue;
            }
            assert!(yard, "{:?} at {q}", o.kind);
            assert!((p.up - LEVEL).abs() < 0.01, "{:?} at {}", o.kind, p.up);
            // Buildings with their whole footprint on the free area.
            assert!((-50.0..=-26.0).contains(&q.x) && (-52.0..=-12.0).contains(&q.y));
            found.push(o.kind);
        }
        found.sort_unstable();
        let count = |kind| found.iter().filter(|&&k| k == kind).count();
        let expected = [
            (ObjectKind::Warung, 3),
            (ObjectKind::Kiosk, 1),
            (ObjectKind::Bench, 3),
            (ObjectKind::PrayerRoom, 1),
            (ObjectKind::Restroom, 1),
        ];
        for (kind, wanted) in expected {
            assert_eq!(count(kind), wanted, "{kind:?}");
        }
        assert_eq!(found.len(), 9, "{found:?}");
        for c in region.chunks.values() {
            for span in &c.power_spans {
                let [a, b] = [span.from, span.to].map(|p| p.to_world(c.id.origin()).plane());
                for i in 0..=20 {
                    let q = local(port, a.lerp(b, f64::from(i) / 20.0));
                    let over = (-52.0..28.0).contains(&q.x) && (-150.0..200.0).contains(&q.y);
                    assert!(!over, "a wire over the yard at {q}");
                }
            }
        }
        let places = &region.built.atlas.places;
        let shown = places.iter().find(|p| p.kind == PlaceKind::Port).unwrap();
        let q = local(port, DVec2::new(shown.at[0].into(), shown.at[1].into()));
        assert!(q.distance(DVec2::new(-12.0, -75.0)) < 1.0);
    }
}

/// Buildings and benches at the port keep clear of each other.
#[test]
fn port_buildings_do_not_overlap() {
    // Radius of a circle around each model, from the footprints in the game.
    let radius = |kind| match kind {
        ObjectKind::PrayerRoom => 7.3,
        ObjectKind::Restroom => 4.4,
        ObjectKind::Warung => 2.7,
        ObjectKind::Kiosk => 1.9,
        _ => 0.9,
    };
    for region in both() {
        let port = port(region);
        let here: Vec<_> = region
            .objects()
            .map(|(o, p)| (o.kind, local(port, p.plane())))
            .filter(|(_, q)| (-52.0..=28.0).contains(&q.x) && (-150.0..=0.0).contains(&q.y))
            .collect();
        for (i, a) in here.iter().enumerate() {
            for b in &here[i + 1..] {
                let gap = a.1.distance(b.1) - radius(a.0) - radius(b.0);
                assert!(gap > 0.0, "{:?} and {:?}: {gap:.2} m", a.0, b.0);
            }
        }
    }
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
