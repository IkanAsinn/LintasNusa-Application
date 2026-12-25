//! Roads made by hand, where it is known what a sensible driver does.

mod common;

use common::*;
use glam::{DVec2, DVec3};
use map_format::{LaneControl, LaneKind, LanePiece, SignalPhase, SignalPlan};
use traffic_core::{Actor, Blinker, Space};

const MINUTE: usize = 60 * 30;

#[test]
fn everybody_keeps_left_and_nobody_touches() {
    let mut t = traffic(&[straight(3000.0, true)], &[]);
    let actors = [away()];
    t.level = 3;
    t.fill(eye(DVec3::new(0.0, 1500.0, 0.0)), 7.0, &actors);
    assert!(t.vehicles.len() > 25, "only {}", t.vehicles.len());
    let mut watch = Watch::default();
    for _ in 0..4 * MINUTE {
        t.update(STEP, eye(DVec3::new(0.0, 1500.0, 0.0)), 7.0, &actors);
        watch.look(&t);
    }
    assert_eq!(watch.touched, Vec::<String>::new());
    assert!(watch.overtaken > 3, "overtook {} times", watch.overtaken);
    let part = watch.wrong_side as f64 / watch.seen as f64;
    assert!(part < 0.12, "{part} of the time on the wrong side");
}

#[test]
fn no_overtaking_over_a_solid_line() {
    let mut t = traffic(&[straight(3000.0, false)], &[]);
    t.level = 3;
    let eye = eye(DVec3::new(0.0, 1500.0, 0.0));
    t.fill(eye, 7.0, &[]);
    let mut watch = Watch::default();
    for _ in 0..2 * MINUTE {
        t.update(STEP, eye, 7.0, &[]);
        watch.look(&t);
    }
    assert_eq!(watch.overtaken, 0);
    assert_eq!(watch.touched, Vec::<String>::new());
}

#[test]
fn a_faster_car_passes_a_truck_and_returns() {
    let mut t = traffic(&[straight(3000.0, true)], &[]);
    only(&mut t, 2);
    let bus = t.put(kind("tenryu_liner"), lane(0), 260.0, &[]).unwrap();
    let car = t.put(kind("ryusei_gt"), lane(0), 200.0, &[]).unwrap();
    // The bus crawls.
    t.config.bus.top_speed_kmh = 30.0;
    let eye = eye(DVec3::new(0.0, 300.0, 0.0));
    let mut most: f64 = 0.0;
    let mut blinked = false;
    for _ in 0..MINUTE {
        t.update(STEP, eye, 0.0, &[]);
        let v = t.vehicles.iter().find(|v| v.id == car).unwrap();
        most = most.max(v.offset());
        blinked |= v.blinker == Blinker::Right;
    }
    let at = |id| t.vehicles.iter().find(|v| v.id == id).unwrap();
    assert!(most > 2.0 && blinked, "moved over by {most} m");
    assert!(at(car).front_axle.y > at(bus).front_axle.y + 50.0);
    assert!(at(car).offset().abs() < 0.3, "back in the lane");
}

#[test]
fn nobody_overtakes_into_the_player() {
    for start in [420.0, 520.0, 620.0, 760.0] {
        let mut t = traffic(&[straight(3000.0, true)], &[]);
        only(&mut t, 2);
        t.put(kind("tenryu_liner"), lane(0), 260.0, &[]).unwrap();
        t.put(kind("akatsuki_rs"), lane(0), 200.0, &[]).unwrap();
        t.config.bus.top_speed_kmh = 30.0;
        for i in 0..MINUTE / 2 {
            // The player comes the other way at 72 km/h.
            let y = start - 20.0 * i as f64 * STEP;
            let player = Actor {
                front: DVec3::new(1.75, y, 0.0),
                rear: DVec3::new(1.75, y + 4.6, 0.0),
                velocity: DVec2::new(0.0, -20.0),
                width: 1.8,
            };
            t.update(STEP, eye(player.front), 0.0, &[player]);
            for v in &t.vehicles {
                assert!(!touches(&t, v, &player), "from {start} m, after {i} steps");
            }
        }
    }
}

#[test]
fn traffic_waits_behind_the_player_or_goes_around() {
    let player = Actor {
        front: DVec3::new(-1.75, 402.3, 0.0),
        rear: DVec3::new(-1.75, 397.7, 0.0),
        velocity: DVec2::ZERO,
        width: 1.85,
    };
    for passing in [false, true] {
        let mut t = traffic(&[straight(3000.0, passing)], &[]);
        only(&mut t, 3);
        for (i, along) in [200.0, 250.0, 300.0].iter().enumerate() {
            let id = ["akari_7", "suzume_125", "tenryu_liner"][i];
            t.put(kind(id), lane(0), *along, &[player]).unwrap();
        }
        let mut horn = false;
        for _ in 0..MINUTE {
            t.update(STEP, eye(player.front), 0.0, &[player]);
            horn |= t.vehicles.iter().any(|v| v.horn);
            for v in &t.vehicles {
                assert!(!touches(&t, v, &player), "vehicle {}", v.id);
            }
        }
        let past = t.vehicles.iter().filter(|v| v.rear_axle.y > 405.0).count();
        assert_eq!(past, 3, "all of them go around the parked player");
        assert!(horn);
    }
}

#[test]
fn red_means_stop() {
    let plan = SignalPlan {
        junction: 1,
        middle: point(0.0, 1010.0),
        offset_s: 0,
        yellow_s: 3,
        clear_s: 2,
        phases: vec![
            SignalPhase {
                groups: 1,
                green_s: 20,
            },
            SignalPhase {
                groups: 2,
                green_s: 20,
            },
        ],
        heads: Vec::new(),
    };
    let mut t = traffic(
        &crossroads([LaneControl::Signal(0), LaneControl::Signal(1)]),
        &[plan],
    );
    t.level = 3;
    let eye = eye(DVec3::new(0.0, 1000.0, 0.0));
    t.fill(eye, 7.0, &[]);
    let mut watch = Watch::default();
    let mut before = std::collections::BTreeMap::new();
    let (mut crossed, mut waited) = (0, 0);
    for _ in 0..6 * MINUTE {
        t.update(STEP, eye, 7.0, &[]);
        watch.look(&t);
        let plan = &t.graph.signals[&1];
        for v in &t.vehicles {
            // Northbound over the stop line at 996 m.
            let y = v.front_axle.y;
            let was = before.insert(v.id, y).unwrap_or(y);
            if v.forward().y > 0.99 && was < 996.5 && y >= 996.5 {
                crossed += 1;
                let light = plan.light(0, t.clock);
                assert_ne!(light, map_format::Light::Red, "vehicle {}", v.id);
            }
            waited += usize::from(v.waits() && v.speed < 0.1);
        }
    }
    assert!(crossed > 10 && waited > 100, "{crossed} crossed, {waited}");
    assert_eq!(watch.touched, Vec::<String>::new());
}

#[test]
fn the_side_road_gives_way() {
    let mut t = traffic(&crossroads([LaneControl::Free, LaneControl::GiveWay]), &[]);
    t.level = 2;
    let eye = eye(DVec3::new(0.0, 1000.0, 0.0));
    t.fill(eye, 7.0, &[]);
    let mut watch = Watch::default();
    let mut from_side = 0;
    let mut before = std::collections::BTreeMap::new();
    for _ in 0..8 * MINUTE {
        t.update(STEP, eye, 7.0, &[]);
        watch.look(&t);
        for v in &t.vehicles {
            let x = v.front_axle.x;
            let was = before.insert(v.id, x).unwrap_or(x);
            from_side += usize::from(was < -14.0 && x >= -14.0);
        }
        let stuck = t.vehicles.iter().any(|v| v.stood_for() > 80.0);
        assert!(!stuck, "somebody waits for ever");
    }
    assert!(from_side > 3, "{from_side} came out of the side road");
    assert_eq!(watch.touched, Vec::<String>::new());
}

#[test]
fn the_same_seed_gives_the_same_traffic() {
    let run = || {
        let mut t = traffic(&[straight(3000.0, true)], &[]);
        t.level = 2;
        let eye = eye(DVec3::new(0.0, 1500.0, 0.0));
        t.fill(eye, 7.0, &[]);
        for _ in 0..MINUTE {
            t.update(STEP, eye, 7.0, &[]);
        }
        let places = t.vehicles.iter().map(|v| (v.id, v.front_axle.to_array()));
        places.collect::<Vec<_>>()
    };
    assert_eq!(run(), run());
}

#[test]
fn nobody_appears_or_vanishes_in_plain_sight() {
    let mut t = traffic(&[straight(3000.0, true)], &[]);
    t.level = 2;
    let mut known: std::collections::BTreeMap<u32, DVec3> = Default::default();
    for i in 0..3 * MINUTE {
        // The player drives north.
        let eye = eye(DVec3::new(-1.75, 400.0 + 15.0 * i as f64 * STEP, 1.5));
        t.update(STEP, eye, 7.0, &[]);
        let now: std::collections::BTreeMap<u32, DVec3> =
            t.vehicles.iter().map(|v| (v.id, v.front_axle)).collect();
        let ahead = |p: &DVec3| p.y > eye.position.y && p.distance(eye.position) < 500.0;
        for (id, p) in now.iter().filter(|(id, _)| !known.contains_key(id)) {
            assert!(!ahead(p), "{id} appears {} m ahead", p.y - eye.position.y);
        }
        for (id, p) in known.iter().filter(|(id, _)| !now.contains_key(id)) {
            assert!(!ahead(p), "{id} vanishes {} m ahead", p.y - eye.position.y);
        }
        known = now;
    }
    assert!(known.len() > 10);
}

#[test]
fn a_vehicle_that_was_pushed_far_away_gets_back_to_its_lane() {
    let mut t = traffic(&[straight(3000.0, true)], &[]);
    only(&mut t, 1);
    let eye = eye(DVec3::new(0.0, 300.0, 0.0));
    let id = t.put(kind("akari_7"), lane(0), 200.0, &[]).unwrap();
    t.update(STEP, eye, 0.0, &[]);
    let v = t.take(id).expect("it was there");
    let (front, rear) = (v.front_axle, v.rear_axle);
    let down = DVec3::new(30.0, 0.0, -12.0);
    let v = t.put_back(v, front + down, rear + down);
    let v = v.expect_err("it lies beside the road, far below");
    let player = Actor {
        front,
        rear,
        velocity: DVec2::ZERO,
        width: 1.8,
    };
    let v = t.put_home(v, &[player]).expect_err("the player is there");
    assert!(t.put_home(v, &[]).is_ok());
    assert!(t.vehicles[0].front_axle.distance(front) < 1.0);
    for _ in 0..MINUTE / 6 {
        t.update(STEP, eye, 0.0, &[]);
    }
    assert!(t.vehicles[0].speed > 8.0, "{}", t.vehicles[0].speed);
}

#[test]
fn a_vehicle_that_was_pushed_drives_on() {
    let mut t = traffic(&[straight(3000.0, true)], &[]);
    only(&mut t, 1);
    let eye = eye(DVec3::new(0.0, 300.0, 0.0));
    let id = t.put(kind("akari_7"), lane(0), 200.0, &[]).unwrap();
    t.update(STEP, eye, 0.0, &[]);
    let v = t.take(id).expect("it was there");
    assert!(t.vehicles.is_empty());
    // Across the road nobody can drive on, a little to the side they can.
    let (front, rear) = (v.front_axle, v.rear_axle);
    let middle = (front + rear) / 2.0;
    let across = DVec3::X * front.distance(rear) / 2.0;
    let v = t.put_back(v, middle + across, middle - across);
    let v = v.expect_err("it stands across the road");
    let aside = DVec3::X * 0.8;
    assert!(t.put_back(v, front + aside, rear + aside).is_ok());
    for _ in 0..MINUTE / 6 {
        t.update(STEP, eye, 0.0, &[]);
    }
    assert!(t.vehicles[0].speed > 8.0, "{}", t.vehicles[0].speed);
    assert!(t.vehicles[0].offset().abs() < 0.3);
}

/// Lane 0 to the north, a way through junction 1, `between` metres of lane 1,
/// a way through junction 2 whose rule is `control`, and lane 2.
fn two_junctions(between: f64, control: LaneControl) -> Vec<LanePiece> {
    let ends = [0.0, 400.0, 412.0, 412.0 + between, 432.0 + between, 1300.0];
    let next: [(u32, &[u32]); 5] = [(0, &[10]), (10, &[1]), (1, &[11]), (11, &[2]), (2, &[])];
    let mut pieces: Vec<LanePiece> = next
        .iter()
        .zip(ends.windows(2))
        .map(|(&(id, next), w)| piece(id, 0, &[[0.0, w[0]], [0.0, w[1]]], false, next))
        .collect();
    for (i, junction) in [(0, 1), (1, 1), (2, 2), (3, 2)] {
        pieces[i].junction = junction;
    }
    pieces[1].kind = LaneKind::Connector;
    pieces[3].kind = LaneKind::Connector;
    pieces[2].control = control;
    pieces
}

/// Group 0 never gets green.
fn always_red(junction: u32) -> SignalPlan {
    SignalPlan {
        junction,
        middle: point(0.0, 400.0),
        offset_s: 0,
        yellow_s: 3,
        clear_s: 2,
        phases: vec![SignalPhase {
            groups: 2,
            green_s: 20,
        }],
        heads: Vec::new(),
    }
}

#[test]
fn heavy_vehicles_stay_at_a_light_that_is_always_red() {
    // Also when the light is right behind another junction.
    for between in [8.0, 24.0, 200.0] {
        for id in ["tenryu_liner", "goriki_6", "daitetsu_26", "akari_7"] {
            for seed in 0..6 {
                let mut t = traffic(
                    &[two_junctions(between, LaneControl::Signal(0))],
                    &[always_red(2)],
                );
                only(&mut t, 1);
                let start = 150.0 + 7.0 * f64::from(seed);
                t.put(kind(id), lane(0), start, &[]).expect("free road");
                let eye = eye(DVec3::new(0.0, 400.0, 0.0));
                for _ in 0..MINUTE {
                    t.update(STEP, eye, 0.0, &[]);
                }
                let v = &t.vehicles[0];
                let front = v.reaches(&t.config).0.y;
                let line = 412.0 + between;
                assert!(v.speed < 0.1, "{id} still moves");
                assert!((line - 4.0..line + 0.1).contains(&front), "{id}: {front}");
            }
        }
    }
}

#[test]
fn two_who_meet_on_a_narrow_road_get_past_each_other() {
    for width in [200, 250, 300] {
        for (a, b) in [
            ("akari_7", "akari_7"),
            ("goriki_6", "akari_7"),
            ("goriki_6", "goriki_6"),
        ] {
            // Both directions share one strip, as the map builder makes it.
            let mut pieces = vec![
                piece(0, 0, &[[0.0, 0.0], [0.0, 3000.0]], false, &[]),
                piece(1, 0, &[[0.0, 3000.0], [0.0, 0.0]], false, &[]),
            ];
            for p in &mut pieces {
                (p.width_cm, p.speed_limit_kmh) = (width, 40);
            }
            let mut t = traffic(&[pieces], &[]);
            only(&mut t, 2);
            t.put(kind(a), lane(0), 300.0, &[]).unwrap();
            t.put(kind(b), lane(1), 2500.0, &[]).unwrap();
            let eye = eye(DVec3::new(0.0, 400.0, 0.0));
            let mut watch = Watch::default();
            for _ in 0..2 * MINUTE {
                t.update(STEP, eye, 0.0, &[]);
                watch.look(&t);
            }
            let [north, south] = [0, 1].map(|i| t.vehicles.get(i).map(|v| v.front_axle.y));
            let past = north.is_none() || south.is_none() || north > south;
            assert!(past, "{a} and {b} at {width} cm");
            assert_eq!(watch.touched, Vec::<String>::new());
        }
    }
}

#[test]
fn two_lanes_become_one_like_a_zip() {
    let mut met = 0;
    for behind in 0..14 {
        for other in ["akari_7", "suzume_125", "goriki_6"] {
            let mut pieces = vec![
                piece(0, 0, &[[-3.5, 0.0], [-3.5, 400.0]], false, &[2]),
                piece(1, 0, &[[0.0, 0.0], [0.0, 400.0]], false, &[3]),
                piece(2, 0, &[[-3.5, 400.0], [-1.75, 424.0]], false, &[4]),
                piece(3, 0, &[[0.0, 400.0], [-1.75, 424.0]], false, &[4]),
                piece(4, 0, &[[-1.75, 424.0], [-1.75, 2500.0]], false, &[]),
            ];
            pieces[2].kind = LaneKind::Connector;
            pieces[3].kind = LaneKind::Connector;
            let mut t = traffic(&[pieces], &[]);
            only(&mut t, 2);
            let beside = Space {
                room: 0.0,
                beside: 2.0,
                junction: 10.0,
            };
            t.put(kind("akari_7"), lane(0), 300.0, &[]).unwrap();
            let at = 300.0 - f64::from(behind);
            let second = t.put_between(kind(other), lane(1), at, &[], beside);
            met += usize::from(second.is_some());
            let eye = eye(DVec3::new(0.0, 420.0, 0.0));
            let mut watch = Watch::default();
            for _ in 0..MINUTE / 2 {
                t.update(STEP, eye, 0.0, &[]);
                watch.look(&t);
            }
            assert_eq!(watch.touched, Vec::<String>::new());
            let through = |v: &traffic_core::Vehicle| v.front_axle.y > 450.0;
            assert!(t.vehicles.iter().all(through));
        }
    }
    assert!(met > 30, "{met}");
}

#[test]
fn buses_use_one_way_roads_with_several_lanes() {
    let lanes = |count: u32| -> Vec<LanePiece> {
        let x = |k: u32| 3.5 * f64::from(k);
        (0..count)
            .map(|k| piece(k, 0, &[[x(k), 0.0], [x(k), 3000.0]], false, &[]))
            .collect()
    };
    let bus = kind("tenryu_liner");
    for (count, allowed) in [(1, false), (2, true)] {
        let t = traffic(&[lanes(count)], &[]);
        let wide = t.graph.lane(lane(0)).unwrap().road_width;
        assert_eq!(wide, 3.5 * f64::from(count));
        assert_eq!(wide >= t.config.min_width(bus), allowed);
    }
}

#[test]
fn nobody_chooses_a_dead_end() {
    for end in [60.0, 900.0] {
        let mut pieces = vec![
            piece(0, 0, &[[0.0, 0.0], [0.0, 400.0]], false, &[10, 11]),
            piece(10, 0, &[[0.0, 400.0], [0.0, 420.0]], false, &[1]),
            piece(11, 1, &[[0.0, 400.0], [14.0, 412.0]], false, &[2]),
            piece(1, 0, &[[0.0, 420.0], [0.0, 2000.0]], false, &[]),
            piece(2, 1, &[[14.0, 412.0], [14.0 + end, 412.0]], false, &[]),
        ];
        for i in [1, 2] {
            (pieces[i].kind, pieces[i].junction) = (LaneKind::Connector, 1);
        }
        let mut turned = 0;
        for start in 0..12 {
            let mut t = traffic(&[pieces.clone()], &[]);
            only(&mut t, 1);
            for _ in 0..start {
                t.clear_around(DVec3::ZERO, 1e4);
                t.put(kind("akari_7"), lane(0), 200.0, &[]).unwrap();
            }
            for _ in 0..MINUTE / 2 {
                t.update(STEP, eye(DVec3::new(0.0, 400.0, 0.0)), 0.0, &[]);
            }
            turned += t.vehicles.iter().filter(|v| v.front_axle.x > 13.0).count();
        }
        assert_eq!(turned > 0, end > 180.0, "{turned} turned into {end} m");
    }
}
