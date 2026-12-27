use geo::{ChunkId, Island};
use map_format::*;

fn sample_chunk() -> Chunk {
    let mut refined = RefinedMask::default();
    refined.set(3, 4);
    refined.set(-1, 64);
    let n = BASE_VERTS * BASE_VERTS;
    let point = |v: i32| QPoint {
        east: v,
        north: -v * 3,
        up: v + 7,
    };
    Chunk {
        id: ChunkId::new(Island::Sumatra, -12, 7),
        synthetic: true,
        terrain: TerrainTile {
            heights: (0..n as i32)
                .map(|i| (i * 7919) % 90_000 - 20_000)
                .collect(),
            normals: (0..n)
                .map(|i| [(i % 100) as i8, -((i % 50) as i8)])
                .collect(),
            classes: (0..n).map(|i| (i % 7) as u8).collect(),
            refined,
            patches: vec![TerrainPatch {
                cell: [3, 4],
                heights: std::array::from_fn(|i| i as i32 * 11 - 90),
                normals: [[1, -1]; 25],
            }],
        },
        roads: vec![RoadStrip {
            road: 9,
            class: RoadClass::Trunk,
            surface: RoadSurface::Concrete,
            lanes: 2,
            estimated: estimated::WIDTH | estimated::MAXSPEED,
            first_station: 41,
            stations: vec![Station {
                center: point(1234),
                right: [-32767, 5],
                half_width: 3584,
                shoulder: [1024, 900],
                paved: [800, 0],
                edge_rise: [-70, 80],
                flags: station_flags::BRIDGE,
                along: 123.5,
            }],
        }],
        junctions: vec![JunctionPatch {
            road: 9,
            surface: RoadSurface::Asphalt,
            vertices: vec![
                (point(1), PatchPart::Pavement),
                (point(2), PatchPart::Shoulder),
                (point(3), PatchPart::Skirt),
            ],
            indices: vec![0, 1, 2],
        }],
        lanes: vec![LanePiece {
            lane: 5,
            piece: 2,
            kind: LaneKind::Connector,
            road: 9,
            speed_limit_kmh: 60,
            width_cm: 350,
            junction: 3,
            control: LaneControl::Signal(1),
            points: (5..16).map(point).collect(),
            passing: (0..10).map(|i| i % 3 == 0).collect(),
            next: vec![LaneRef {
                chunk: (-11, 7),
                lane: 5,
                piece: 3,
            }],
        }],
        water: vec![WaterSurface {
            kind: WaterKind::River,
            level: 512,
            cells: (0..64).map(|i| 1 << i).collect(),
        }],
        objects: vec![ObjectPlacement {
            kind: ObjectKind::GuidePost,
            position: point(77),
            yaw: 16_384,
            size_cm: [12, 90, 12],
        }],
        power_spans: vec![PowerSpan {
            from: point(5),
            to: point(91),
            yaw: [3, 40_000],
        }],
        rails: vec![RailSpan {
            from: point(9),
            to: point(33),
            yaw: [16_384, 17_000],
            last: true,
        }],
        signals: vec![SignalPlan {
            junction: 3,
            middle: point(12),
            offset_s: 7,
            yellow_s: 3,
            clear_s: 2,
            phases: vec![SignalPhase {
                groups: 0b101,
                green_s: 25,
            }],
            heads: vec![SignalHead {
                position: point(14),
                yaw: 9,
                group: 2,
                over_road: true,
            }],
        }],
        tolls: vec![TollGate {
            position: point(40),
            yaw: 512,
            half_width_cm: 1234,
            pitch_cm: 510,
            name: "Contoh".into(),
            islands: vec![TollIsland {
                position: point(41),
                yaw: 513,
                grade: -12,
                booth: true,
            }],
        }],
        signs: vec![RoadSign {
            kind: SignKind::Exit,
            position: point(50),
            yaw: 700,
            value: 400,
            lines: vec!["Uji".into(), "Kota Contoh".into()],
        }],
    }
}

#[test]
fn chunk_survives_a_round_trip() {
    let chunk = sample_chunk();
    let bytes = encode_chunk(&chunk);
    assert_eq!(decode_chunk(&bytes).unwrap(), chunk);
    assert_eq!(
        bytes,
        encode_chunk(&chunk),
        "encoding must be deterministic"
    );
}

#[test]
fn damaged_files_are_rejected_without_panicking() {
    let good = encode_chunk(&sample_chunk());
    assert_eq!(decode_chunk(b"PNG"), Err(FormatError::NotAMapFile));

    let mut other_version = good.clone();
    other_version[4] = 99;
    assert_eq!(
        decode_chunk(&other_version),
        Err(FormatError::WrongVersion(99))
    );
    for cut in (0..good.len()).step_by(97) {
        assert!(decode_chunk(&good[..cut]).is_err(), "cut at {cut}");
    }
    for at in (0..good.len()).step_by(53) {
        let mut bad = good.clone();
        bad[at] ^= 0x55;
        // The key and flags are not covered by the checksum, so some flips still
        // decode. The requirement is only that nothing panics.
        let _ = decode_chunk(&bad);
    }
}

#[test]
fn far_terrain_survives_a_round_trip() {
    let mut far = FarTerrain::new(Island::Java, false, [-5, 3], [12, 3]);
    assert_eq!(far.size(), [2, 1]);
    let n = FAR_SIDE * FAR_SIDE;
    let block = FarBlock {
        heights: (0..n as i32).map(|i| i * 1000).collect(),
        classes: vec![land::FOREST; n],
    };
    far.insert([1, 0], &block);
    assert_eq!(far.block([1, 0]).unwrap(), Some(block));
    assert_eq!(far.block([0, 0]).unwrap(), None);
    // One height before the block, and beyond the edge the last one again.
    assert_eq!(far.place([1, 0], FAR_SIDE).x, 3.0 * 512.0 - 64.0);
    assert_eq!(far.place([1, 0], 2 * FAR_SIDE - 1).x, 7.0 * 512.0);
    assert_eq!(FarTerrain::decode(&far.encode()).unwrap(), far);
}

#[test]
fn skyline_survives_a_round_trip() {
    let tower = ObjectPlacement {
        kind: ObjectKind::TowerHotel,
        size_cm: [3000, 12_345, 2000],
        ..sample_chunk().objects[0]
    };
    let mut skyline = Skyline {
        island: Island::Java,
        synthetic: true,
        towers: vec![([-7, 12], tower), ([3, 4], tower)],
    };
    let bytes = skyline.encode();
    assert_eq!(Skyline::decode(&bytes).unwrap(), skyline);
    assert!(Skyline::decode(&bytes[..bytes.len() - 9]).is_err());
    // Only towers belong there.
    skyline.towers[0].1.kind = ObjectKind::Bush;
    assert!(Skyline::decode(&skyline.encode()).is_err());
}

/// Players have maps with these numbers in them.
#[test]
fn numbers_of_object_kinds_never_change() {
    use ObjectKind::*;
    for (i, kind) in ObjectKind::ALL.into_iter().enumerate() {
        assert_eq!(kind as usize, i);
    }
    let known = [
        (BridgePier, 0),
        (Shophouse, 11),
        (Hall, 25),
        (Coconut, 26),
        (Bush, 32),
        (TowerGlass, 33),
        (LampPost, 37),
        (BlockWorks, 39),
    ];
    assert!(known.iter().all(|&(kind, n)| kind as u16 == n));
    let plants = ObjectKind::ALL.into_iter().filter(|k| k.is_plant());
    assert_eq!(plants.count(), 7);
    assert!(!LampPost.is_plant() && LampPost.is_model() && !TowerFlats.is_model());
}

#[test]
fn shared_world_points_give_identical_vertices() {
    // The same world point stored in two neighbouring chunks.
    let west = ChunkId::new(Island::Java, 100, -40);
    let east = west.offset(1, 0);
    let p = geo::WorldPos::new(101.0 * 512.0 + 3.337_123, -39.5 * 512.0 + 0.1, 42.424_242);
    let a = QPoint::from_world(p, west.origin()).to_local();
    let b = QPoint::from_world(p, east.origin()).to_local();
    assert_eq!(a.x - 512.0, b.x);
    assert_eq!((a.y, a.z), (b.y, b.z));
}

#[test]
fn a_strip_is_a_closed_kerb_that_follows_its_slope() {
    let piece = ObjectPlacement {
        kind: ObjectKind::Walk,
        yaw: 16_384,
        size_cm: ObjectPlacement::strip_size(2.2, -0.35, 7.0),
        ..sample_chunk().objects[0]
    };
    for (found, wanted) in piece.strip_m().into_iter().zip([2.2, -0.35, 7.0]) {
        assert!((found - wanted).abs() < 1e-9);
    }
    let mesh = strips_mesh(&[piece]);
    let middle = piece.position.to_local();
    // Towards the east it goes down.
    let top = |x: f32| {
        let all = mesh.positions.iter().map(|p| *p - middle);
        all.filter(|p| (p.x - x).abs() < 0.05 && p.y > -0.3)
            .fold(f32::MIN, |high, p| high.max(p.y))
    };
    assert!((top(3.5) + 0.175).abs() < 0.01 && (top(-3.5) - 0.175).abs() < 0.01);
    // Seen from outside all faces are counter-clockwise.
    for t in mesh.triangles() {
        let normal = (t[1] - t[0]).cross(t[2] - t[0]);
        let out = (t[0] + t[1] + t[2]) / 3.0 - middle + glam::Vec3::Y * 0.5;
        assert!(normal.dot(out) > 0.0, "{t:?}");
    }
    assert!(strips_mesh(&sample_chunk().objects).is_empty());
}
