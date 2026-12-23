#![allow(dead_code)]

use geo::{ChunkId, Island, WorldPos};
use glam::{DVec2, DVec3};
use map_format::*;
use std::collections::BTreeMap;
use traffic_core::{Actor, Config, Eye, Traffic, Vehicle};

/// Thirty steps a second, the slowest the game is meant to run.
pub const STEP: f64 = 1.0 / 30.0;

pub fn config() -> Config {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../godot/data");
    let read = |path: String| std::fs::read_to_string(path).ok();
    let text = read(format!("{data}/traffic.toml")).unwrap();
    Config::read(&text, |id| read(format!("{data}/vehicles/{id}.toml"))).unwrap()
}

pub fn kind(id: &str) -> usize {
    config().kinds.iter().position(|k| k.id == id).unwrap()
}

pub fn point(east: f64, north: f64) -> QPoint {
    QPoint::from_world(WorldPos::new(east, north, 0.0), DVec2::ZERO)
}

pub fn lane(lane: u32) -> LaneRef {
    LaneRef {
        chunk: (0, 0),
        lane,
        piece: 0,
    }
}

pub fn piece(id: u32, road: u32, points: &[[f64; 2]], passing: bool, next: &[u32]) -> LanePiece {
    let mut fine = Vec::new();
    for w in points.windows(2) {
        let (a, b) = (DVec2::from(w[0]), DVec2::from(w[1]));
        let n = (a.distance(b) / 2.0).ceil() as usize;
        fine.extend((0..n).map(|i| a.lerp(b, i as f64 / n as f64)));
    }
    fine.push(DVec2::from(points[points.len() - 1]));
    LanePiece {
        lane: id,
        piece: 0,
        kind: LaneKind::Drive,
        road,
        speed_limit_kmh: 60,
        width_cm: 350,
        junction: NO_JUNCTION,
        control: LaneControl::Free,
        passing: vec![passing; fine.len() - 1],
        points: fine.iter().map(|p| point(p.x, p.y)).collect(),
        next: next.iter().map(|&n| lane(n)).collect(),
    }
}

/// Road to the north. Lane 0 goes north on the left, lane 1 south.
pub fn straight(length: f64, passing: bool) -> Vec<LanePiece> {
    vec![
        piece(0, 0, &[[-1.75, 0.0], [-1.75, length]], passing, &[]),
        piece(1, 0, &[[1.75, length], [1.75, 0.0]], passing, &[]),
    ]
}

/// A road to the north and one to the east that cross at (0, 1010). Straight
/// on or to the left or right from everywhere.
pub fn crossroads(control: [LaneControl; 2]) -> [Vec<LanePiece>; 1] {
    // Unit vector of each arm, seen from the middle.
    let arms = [[0.0, -1.0], [0.0, 1.0], [-1.0, 0.0], [1.0, 0.0]].map(DVec2::from);
    let middle = DVec2::new(0.0, 1010.0);
    let place = |arm: DVec2, inward: bool, away: f64| {
        let heading = if inward { -arm } else { arm };
        let left = DVec2::new(-heading.y, heading.x);
        middle + arm * away + left * 1.75
    };
    let mut pieces = Vec::new();
    let mut connectors = 8;
    for (i, &arm) in arms.iter().enumerate() {
        let road = i as u32 / 2;
        let mut next = Vec::new();
        for (o, &out) in arms.iter().enumerate().filter(|a| a.0 != i) {
            let (a, d) = (place(arm, true, 14.0), place(out, false, 14.0));
            let (b, c) = (a - arm * 7.0, d - out * 7.0);
            let curve: Vec<[f64; 2]> = (0..=12)
                .map(|k| {
                    let t = f64::from(k) / 12.0;
                    let s = 1.0 - t;
                    let p =
                        a * s * s * s + b * 3.0 * s * s * t + c * 3.0 * s * t * t + d * t * t * t;
                    p.to_array()
                })
                .collect();
            let mut p = piece(connectors, o as u32 / 2, &curve, false, &[4 + o as u32]);
            p.kind = LaneKind::Connector;
            p.junction = 1;
            p.speed_limit_kmh = 30;
            pieces.push(p);
            next.push(connectors);
            connectors += 1;
        }
        let line = |inward: bool| {
            let ends = [place(arm, inward, 900.0), place(arm, inward, 14.0)];
            let ends = ends.map(|p| p.to_array());
            if inward { ends } else { [ends[1], ends[0]] }
        };
        let mut into = piece(i as u32, road, &line(true), false, &next);
        into.junction = 1;
        into.control = control[i / 2];
        pieces.push(into);
        pieces.push(piece(4 + i as u32, road, &line(false), false, &[]));
    }
    [pieces]
}

pub fn traffic(chunks: &[Vec<LanePiece>], signals: &[SignalPlan]) -> Traffic {
    let mut t = Traffic::new(config(), 5);
    for (i, pieces) in chunks.iter().enumerate() {
        t.graph
            .add_chunk(ChunkId::new(Island::Java, i as i32, 0), pieces, signals);
    }
    t
}

/// Keeps exactly the vehicles that the test puts on the road.
pub fn only(t: &mut Traffic, count: usize) {
    t.config.counts = vec![count];
    t.config.hours = vec![1.0; 24];
    t.config.appear_m = [1e6, 1e6];
}

pub fn eye(position: DVec3) -> Eye {
    Eye {
        position,
        direction: DVec2::Y,
    }
}

/// A player who is nowhere near.
pub fn away() -> Actor {
    Actor {
        front: DVec3::new(500.0, 500.0, 0.0),
        rear: DVec3::new(500.0, 495.0, 0.0),
        velocity: DVec2::ZERO,
        width: 1.8,
    }
}

type Corners = [DVec2; 4];

fn corners(front: DVec3, rear: DVec3, width: f64) -> Corners {
    let (f, r) = (front.truncate(), rear.truncate());
    let side = (f - r).perp().normalize_or_zero() * width / 2.0;
    [f + side, f - side, r - side, r + side]
}

pub fn outline(t: &Traffic, v: &Vehicle) -> Corners {
    let k = &t.config.kinds[v.kind];
    let u = (v.front_axle - v.rear_axle) / k.wheelbase_m;
    let front = v.front_axle + u * k.front_overhang_m;
    corners(front, front - u * k.length_m, k.width_m)
}

pub fn overlap(a: &Corners, b: &Corners) -> bool {
    let apart = |a: &Corners, b: &Corners| {
        (0..4).any(|i| {
            let axis = (a[(i + 1) % 4] - a[i]).perp();
            let reach = |c: &Corners| {
                let d = c.map(|p| p.dot(axis));
                (
                    d.iter().copied().fold(f64::INFINITY, f64::min),
                    d.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                )
            };
            let (a, b) = (reach(a), reach(b));
            a.1 < b.0 || b.1 < a.0
        })
    };
    !apart(a, b) && !apart(b, a)
}

pub fn touches(t: &Traffic, v: &Vehicle, a: &Actor) -> bool {
    overlap(&outline(t, v), &corners(a.front, a.rear, a.width))
}

/// Counts what happens on the road.
#[derive(Default)]
pub struct Watch {
    pub touched: Vec<String>,
    pub overtaken: usize,
    pub seen: usize,
    pub wrong_side: usize,
    passing: BTreeMap<u32, bool>,
    pairs: std::collections::BTreeSet<(u32, u32)>,
}

impl Watch {
    pub fn look(&mut self, t: &Traffic) {
        let outlines: Vec<Corners> = t.vehicles.iter().map(|v| outline(t, v)).collect();
        for (i, v) in t.vehicles.iter().enumerate() {
            self.seen += 1;
            self.wrong_side += usize::from(v.offset() > 1.2);
            let now = v.overtakes();
            if now && !self.passing.insert(v.id, now).unwrap_or(false) {
                self.overtaken += 1;
            }
            self.passing.insert(v.id, now);
            for (j, w) in t.vehicles.iter().enumerate().skip(i + 1) {
                if v.front_axle.distance(w.front_axle) < 20.0
                    && overlap(&outlines[i], &outlines[j])
                    && self.pairs.insert((v.id, w.id))
                {
                    let name = |v: &Vehicle| {
                        format!(
                            "{} {} at {:.0} {:.0} heading {:.1} {:.1}, {:.1} m/s, offset {:.1}, passes {}",
                            t.config.kinds[v.kind].id,
                            v.id,
                            v.front_axle.x,
                            v.front_axle.y,
                            v.forward().x,
                            v.forward().y,
                            v.speed,
                            v.offset(),
                            v.overtakes(),
                        )
                    };
                    self.touched
                        .push(format!("{:.1} s: {} / {}", t.clock(), name(v), name(w)));
                }
            }
        }
    }
}
