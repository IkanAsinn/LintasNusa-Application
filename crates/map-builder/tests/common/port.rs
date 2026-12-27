//! Checks on the port of a region. The measures are those of the models.

use super::Region;
use geo::WorldPos;
use glam::DVec2;
use map_format::*;

const LEVEL: f64 = 3.0;

pub fn port(region: &Region) -> &Port {
    let ports = &region.manifest.ports;
    assert_eq!(ports.len(), 1);
    &ports[0]
}

/// Forward and right.
pub fn axes(port: &Port) -> [DVec2; 2] {
    let turn = port.heading_deg.to_radians();
    let forward = DVec2::new(turn.sin(), turn.cos());
    [forward, DVec2::new(forward.y, -forward.x)]
}

pub fn at(port: &Port, r: f64, f: f64) -> DVec2 {
    let [forward, right] = axes(port);
    DVec2::new(port.east, port.north) + right * r + forward * f
}

/// `r` and `f`.
pub fn local(port: &Port, p: DVec2) -> DVec2 {
    let [forward, right] = axes(port);
    let d = p - DVec2::new(port.east, port.north);
    DVec2::new(d.dot(right), d.dot(forward))
}

/// Evenly from `a` to `b`, both included, at most a metre apart.
pub fn metres(a: f64, b: f64) -> impl Iterator<Item = f64> + Clone {
    let count = (b - a).ceil() as i32;
    (0..=count).map(move |i| a + (b - a) * f64::from(i) / f64::from(count))
}

pub fn check_yard_ground(region: &Region) {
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

pub fn check_basin(region: &Region) {
    let port = port(region);
    let mut shallowest = f64::NEG_INFINITY;
    for r in metres(-45.0, 45.0) {
        for f in metres(0.0, 200.0) {
            let p = at(port, r, f);
            // Also a chunk that knows it has water here.
            shallowest = shallowest.max(region.ground_at(p));
            let id = geo::ChunkId::containing(region.manifest.island, p);
            let cell = ((p - id.origin()) / BASE_SPACING).floor();
            let sea = &region.chunks[&id].water[0];
            assert!(sea.cells[cell.y as usize] >> cell.x as u32 & 1 == 1);
        }
    }
    println!("{}: at least {:.2} m deep", port.name, -shallowest);
    assert!(shallowest <= -7.0);
}

pub fn check_yard_road(region: &Region) {
    let port = port(region);
    let end = region
        .chunks
        .values()
        .flat_map(|c| c.roads.iter().map(move |r| (c, r)))
        .flat_map(|(c, r)| r.stations.iter().map(move |s| (c, r.road, s)))
        .map(|(c, road, s)| (s.center.to_world(c.id.origin()), s, road))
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
    let strips = region.chunks.values().flat_map(|c| {
        let own = c.roads.iter().filter(|r| r.road == end.2);
        own.flat_map(move |r| r.stations.iter().map(move |s| (c.id.origin(), s)))
    });
    for (origin, s) in strips {
        let pos = s.center.to_world(origin);
        let p = local(port, pos.plane());
        if p.y > -170.0 && p.x.abs() < 40.0 {
            assert!(p.x.abs() < 0.05, "{} m off the axis at {}", p.x, p.y);
            assert!((pos.up - LEVEL).abs() < 0.02, "up {} at {}", pos.up, p.y);
            let turned = s.right_vec().dot(axes(port)[1]).abs();
            assert!(turned > 0.99995, "{turned} at {}", p.y);
        }
    }
}

pub fn check_yard_buildings(region: &Region) {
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
    let places = &region.atlas.places;
    let shown = places.iter().find(|p| p.kind == PlaceKind::Port).unwrap();
    let q = local(port, DVec2::new(shown.at[0].into(), shown.at[1].into()));
    assert!(q.distance(DVec2::new(-12.0, -75.0)) < 1.0);
}

/// Buildings and benches at the port keep clear of each other.
pub fn check_yard_gaps(region: &Region) {
    // Radius of a circle around each model, from the footprints in the game.
    let radius = |kind| match kind {
        ObjectKind::PrayerRoom => 7.3,
        ObjectKind::Restroom => 4.4,
        ObjectKind::Warung => 2.7,
        ObjectKind::Kiosk => 1.9,
        _ => 0.9,
    };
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
