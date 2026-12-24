//! Roads made by hand, where it is known what a sensible driver does.

mod common;

use common::*;
use glam::{DVec2, DVec3};
use map_format::{LaneControl, SignalPhase, SignalPlan};
use traffic_core::{Actor, Blinker};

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
