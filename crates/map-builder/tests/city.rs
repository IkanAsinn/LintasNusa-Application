//! Towers and lamps in an invented city.
//!
//! `LINTAS_CITY=data/build/city cargo test -p map-builder --test city` also
//! writes the finished map there, to look at it in the game.

mod common;

use common::city::{self, BOULEVARD, FLYOVER, LANE, LARGE, STREET};
use common::*;
use geo::{ChunkId, WorldPos};
use glam::DVec2;
use map_builder::build::{Built, build_into, build_region, pack, read_chunk, read_manifest};
use map_builder::config::RoadDefaults;
use map_format::*;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("lintas-city-{name}-{}", std::process::id()))
}

fn defaults() -> RoadDefaults {
    RoadDefaults::load(None).unwrap()
}

fn built() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| {
        let folder = city::write(&temp("source"));
        if let Some(out) = std::env::var_os("LINTAS_CITY") {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
            build_into(&folder, &defaults(), &root.join(out)).unwrap();
        }
        let built = build_region(&folder, &defaults()).unwrap();
        std::fs::remove_dir_all(folder).unwrap();
        built
    })
}

fn objects() -> impl Iterator<Item = (ChunkId, &'static ObjectPlacement, WorldPos)> {
    built().chunks.iter().flat_map(|c| {
        let of = |o: &'static ObjectPlacement| (c.id, o, o.position.to_world(c.id.origin()));
        c.objects.iter().map(of)
    })
}

/// Pavement of a road, with its height.
fn stations() -> impl Iterator<Item = (DVec2, f64, f64, bool)> {
    built().roads.iter().flat_map(|r| {
        let bridge = |i: usize| {
            let attrs = r.attrs(i.min(r.intervals.len() - 1), &built().network.attrs);
            attrs.bridge
        };
        let all = r.stations.iter().enumerate();
        all.map(move |(i, s)| {
            let paved = s.half_width + s.paved(-1.0).max(s.paved(1.0));
            (s.pos, s.up, paved, bridge(i))
        })
    })
}

fn wall_distance(o: &ObjectPlacement, at: DVec2, p: DVec2) -> f64 {
    let turn = f64::from(o.yaw) / 65536.0 * std::f64::consts::TAU;
    let front = DVec2::new(turn.sin(), turn.cos());
    let d = DVec2::new((p - at).perp_dot(front), (p - at).dot(front)).abs();
    let half = DVec2::new(f64::from(o.size_cm[0]), f64::from(o.size_cm[2])) / 200.0;
    (d - half).max(DVec2::ZERO).length()
}

#[test]
fn towers_follow_the_source() {
    let report = &built().report;
    println!(
        "{}",
        report
            .lines()
            .filter(|l| l.contains("tinggi"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let is_low = |o: &ObjectPlacement| o.kind.is_block();
    let towers: Vec<_> = objects()
        .filter(|o| o.1.kind.is_tower() && !is_low(o.1))
        .collect();
    assert!(towers.len() > 80, "{} towers", towers.len());
    let kinds: BTreeSet<_> = towers.iter().map(|t| t.1.kind).collect();
    assert_eq!(kinds.len(), 4, "{kinds:?}");
    // The highest has 53 storeys or so. Heights are whole storeys or measured.
    let highest = towers.iter().map(|t| t.1.size_cm[1]).max().unwrap();
    assert!((9_000..30_000).contains(&highest), "{highest}");
    assert!(towers.iter().all(|t| t.1.size_cm[1] >= 1_550));
    // The far view shows the same ones.
    let skyline = built().skyline.towers.iter();
    let skyline: Vec<_> = skyline.filter(|t| !is_low(&t.1)).collect();
    let far: BTreeSet<_> = skyline
        .iter()
        .map(|(c, t)| (*c, t.position.east, t.size_cm))
        .collect();
    let near = towers
        .iter()
        .map(|(id, t, _)| ([id.x, id.y], t.position.east, t.size_cm));
    assert_eq!(far, near.collect());
    assert_eq!(skyline.len(), towers.len());
}

#[test]
fn large_low_buildings_stand_as_what_they_are() {
    let found = |i: i32| {
        let north = LARGE + DVec2::new(BOULEVARD, 130.0 * f64::from(i));
        let mut near = objects().filter(|o| o.1.kind.is_tower());
        near.find(|(_, o, at)| wall_distance(o, at.plane(), city::corner() + north) < 1.0)
            .map(|o| o.1)
    };
    let shops = found(0).expect("a market");
    assert_eq!(shops.kind, ObjectKind::BlockShops);
    // Three storeys and the foundation.
    assert!((1_440..=1_960).contains(&shops.size_cm[1]), "{shops:?}");
    assert_eq!(found(1).expect("a factory").kind, ObjectKind::BlockWorks);
    assert!(found(2).is_none(), "a stadium is no box");
    let report = &built().report;
    assert!(report.contains("Bangunan besar dan rendah dari peta: 2, 1 di antaranya"));
}

/// Both ends of a piece, in the middle of its surface.
fn ends(o: &ObjectPlacement, at: WorldPos) -> [(DVec2, f64); 2] {
    let turn = f64::from(o.yaw) / 65536.0 * std::f64::consts::TAU;
    let [_, rise, long] = o.strip_m();
    [-0.5, 0.5].map(|t| {
        let ahead = DVec2::new(turn.sin(), turn.cos()) * long * t;
        (at.plane() + ahead, at.up + rise * t)
    })
}

#[test]
fn people_can_walk_along_the_boulevard() {
    let kind = |kind| objects().filter(move |o| o.1.kind == kind);
    let walks: Vec<_> = kind(ObjectKind::Walk)
        .map(|(_, o, at)| ends(o, at))
        .collect();
    let length: f64 = walks.iter().map(|[a, b]| a.0.distance(b.0)).sum();
    println!("{length:.0} m of pavement");
    assert!(length > 6_000.0, "{length:.0} m");
    // Each piece goes on where another one ended, without a step.
    let all: Vec<_> = walks.iter().flatten().collect();
    let next = |p: &(DVec2, f64)| {
        let near = all.iter().filter(|q| q.0.distance(p.0) < 0.12);
        near.clone().all(|q| (q.1 - p.1).abs() < 0.04) && near.count() > 1
    };
    let joined = all.iter().filter(|p| next(p)).count();
    assert!(joined * 10 > all.len() * 9, "{joined} of {}", all.len());
    // The kerb is as high as one, beside the asphalt and never on it.
    let stations: Vec<_> = stations().collect();
    for (p, up) in &all {
        let near = stations.iter().filter(|s| (s.1 - up).abs() < 3.0);
        let nearest = near
            .map(|s| (s.0.distance(*p) - s.2, s.1))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        assert!(nearest.0 > 1.2, "{nearest:?} at {p}");
    }
    assert!(kind(ObjectKind::Hedge).count() > 100);
    assert!(built().report.contains("Semuanya tebakan"));
}

#[test]
fn what_cannot_be_a_tower_is_none() {
    let corner = city::corner();
    let near = |x: f64, y: f64| {
        let p = corner + DVec2::new(BOULEVARD + x, y);
        let mut towers = objects().filter(|o| o.1.kind.is_tower());
        towers.any(|(_, o, at)| wall_distance(o, at.plane(), p) < 1.0)
    };
    assert!(!near(-14.0, 700.0), "on the road");
    assert!(!near(-182.0, 600.0), "too thin");
    assert!(!near(-182.0, 740.0), "neither a height nor a use");
    assert!(!near(-182.0, 690.0), "a mosque");
    let line = built().report.lines().find(|l| l.contains("Gedung tinggi"));
    let line = line.unwrap();
    assert!(line.contains("1 terlalu ramping"), "{line}");
    assert!(line.contains(" 1 menutup"), "{line}");
}

#[test]
fn a_guessed_height_is_reported_as_one() {
    let p = city::corner() + DVec2::new(BOULEVARD - 182.0, 640.0);
    let mut towers = objects().filter(|o| o.1.kind.is_tower());
    let guess = towers.find(|(_, o, at)| wall_distance(o, at.plane(), p) < 1.0);
    // 22 storeys at most, and the foundation.
    let height = guess.expect("an office downtown").1.size_cm[1];
    assert!((1_500..9_300).contains(&height), "{height}");
    let report = &built().report;
    assert!(report.contains("Gedung dengan tinggi perkiraan: 1,"));
}

#[test]
fn towers_leave_room_beside_every_road_and_bridge() {
    let stations: Vec<_> = stations().collect();
    let mut closest = f64::INFINITY;
    for (_, o, at) in objects().filter(|o| o.1.kind.is_tower()) {
        for (p, _, paved, _) in &stations {
            if p.distance(at.plane()) < 120.0 {
                closest = closest.min(wall_distance(o, at.plane(), *p) - paved);
            }
        }
    }
    println!("closest wall {closest:.2} m from the asphalt");
    assert!(closest >= 2.9, "{closest}");
}

#[test]
fn nothing_else_stands_in_a_tower() {
    let towers: Vec<_> = objects().filter(|o| o.1.kind.is_tower()).collect();
    for (_, o, p) in objects() {
        let loose = [
            ObjectKind::BridgePier,
            ObjectKind::GuidePost,
            ObjectKind::Paving,
        ];
        if o.kind.is_tower() || loose.contains(&o.kind) {
            continue;
        }
        for (_, t, at) in &towers {
            let gap = wall_distance(t, at.plane(), p.plane());
            assert!(gap > 0.0, "{:?} in {:?} at {p:?}", o.kind, t.kind);
        }
    }
}

#[test]
fn lamps_line_roads_also_on_bridges() {
    let stations: Vec<_> = stations().collect();
    let corner = city::corner();
    let (mut bridge, mut boulevard, mut lane) = (0, 0, 0);
    for (_, o, foot) in objects().filter(|o| o.1.kind == ObjectKind::LampPost) {
        let near = stations
            .iter()
            .filter(|s| s.0.distance(foot.plane()) < 40.0);
        let level = near.clone().filter(|s| (s.1 - foot.up).abs() < 3.0);
        let nearest = level.map(|s| (s.0.distance(foot.plane()) - s.2, s));
        let (gap, station) = nearest.min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        assert!((0.0..4.0).contains(&gap), "{gap} at {foot:?}");
        // The arm reaches over that road.
        let turn = f64::from(o.yaw) / 65536.0 * std::f64::consts::TAU;
        let right = DVec2::new(turn.cos(), -turn.sin());
        assert!(right.dot(station.0 - foot.plane()) > 0.0);
        // No deck is in its way.
        let mut above = near.filter(|s| s.0.distance(foot.plane()) < s.2);
        assert!(!above.any(|s| (1.0..11.5).contains(&(s.1 - foot.up))));
        bridge += usize::from(station.3);
        let local = foot.plane() - corner;
        boulevard += usize::from((local.x - BOULEVARD).abs() < 40.0);
        if (local.x - LANE).abs() < 12.0 && local.y > STREET + 20.0 {
            lane += 1;
            // Lower ones, across from the power line.
            assert_eq!(o.size_cm[1], 80);
            assert!(local.x > LANE);
        }
        assert!(!station.3 || (local.y - FLYOVER).abs() < 25.0);
    }
    println!("{bridge} lamps on the bridge, {boulevard} on the boulevard, {lane} in a street");
    assert!(bridge > 50 && boulevard > 50);
    // 660 m of it.
    assert!(lane >= 15, "{lane}");
    let wired = objects()
        .filter(|o| o.1.kind == ObjectKind::PowerPole)
        .filter(|o| {
            let local = o.2.plane() - corner;
            (local.x - LANE).abs() < 12.0 && local.y > STREET + 20.0
        });
    assert!(wired.count() >= 8);
}

#[test]
fn few_palms_grow_downtown() {
    let corner = city::corner();
    let palms = objects().filter(|(_, o, p)| {
        let palm = matches!(o.kind, ObjectKind::Coconut | ObjectKind::CoconutYoung);
        palm && (p.plane() - corner - DVec2::new(BOULEVARD, 1500.0))
            .abs()
            .max_element()
            < 1000.0
    });
    let count = palms.count();
    // There would be 604 with the plants of a village.
    assert!(count < 60, "{count} palms on 4 square kilometres");
}

#[test]
fn downtown_is_paved_and_has_few_tiled_roofs() {
    let middle = city::corner() + DVec2::new(BOULEVARD, 1500.0);
    let mut classes = [0; land::COUNT as usize];
    for c in &built().chunks {
        for y in 0..BASE_VERTS {
            for x in 0..BASE_VERTS {
                let p = c.id.origin() + DVec2::new(x as f64, y as f64) * BASE_SPACING;
                if (p - middle).abs().max_element() < 900.0 {
                    classes[c.terrain.classes[y * BASE_VERTS + x] as usize] += 1;
                }
            }
        }
    }
    let all: i32 = classes.iter().sum();
    let paved = f64::from(classes[land::PAVED as usize]) / f64::from(all);
    let count = |kinds: &[ObjectKind]| objects().filter(|o| kinds.contains(&o.1.kind)).count();
    let tiled = count(&[ObjectKind::HouseGable, ObjectKind::HouseHip]);
    let flat = count(&[ObjectKind::HouseModern, ObjectKind::Shophouse]);
    println!("{:.0}% paved, {tiled} tiled, {flat} flat", paved * 100.0);
    assert!(paved > 0.5, "{classes:?}");
    assert!(flat > tiled, "{flat} flat roofs, {tiled} tiled ones");
}

#[test]
fn a_city_fits_together_like_every_map() {
    let chunks = built().chunks.iter();
    let region = Region::new(
        built().manifest.clone(),
        built().atlas.clone(),
        chunks.map(|c| (c.id, c.clone())).collect(),
    );
    check_neighbours(&region);
    check_triangles(&region);
    check_lane_walls(&region);
    assert!(check_village(&region) > 1000);
}

#[test]
fn a_map_with_towers_is_built_twice_the_same_and_packed_whole() {
    let source = city::write(&temp("twice"));
    let out = [temp("one"), temp("two"), temp("packed")];
    for folder in &out[..2] {
        build_into(&source, &defaults(), folder).unwrap();
    }
    let manifest = read_manifest(&out[0]).unwrap();
    let skyline = manifest.skyline.clone().unwrap();
    let read = |folder: &PathBuf, name: &str| std::fs::read(folder.join(name)).unwrap();
    let chunks = manifest.chunks.iter();
    let ids = chunks.map(|c| ChunkId::new(manifest.island, c[0], c[1]));
    let names = ids.clone().map(chunk_file_name);
    for name in names.chain([skyline.clone(), MANIFEST_FILE.into()]) {
        assert_eq!(read(&out[0], &name), read(&out[1], &name), "{name}");
    }
    pack(&out[0], &out[2], 512 << 20).unwrap();
    assert_eq!(read(&out[0], &skyline), read(&out[2], &skyline));
    for id in ids {
        assert_eq!(read_chunk(&out[0], id), read_chunk(&out[2], id));
    }
    for folder in out.iter().chain([&source]) {
        std::fs::remove_dir_all(folder).unwrap();
    }
}
