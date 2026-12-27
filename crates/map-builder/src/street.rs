//! Pavements for people on foot, hedges, trees and fences along the large roads
//! of a city. The source has hardly any of these, so all of it is a guess; they
//! only stand where nothing else does.

use crate::build::yaw_units;
use crate::in_parallel_near;
use crate::lamps::CITY;
use crate::network::Network;
use crate::road::{Road, RoadStation};
use crate::scenery::Village;
use crate::terrain::{Ground, hash01};
use glam::DVec2;
use map_format::{ObjectKind, ObjectPlacement, RoadClass};

/// The kerb stands this far beside the asphalt, and the pavement is so wide.
const BESIDE_ASPHALT: f64 = 0.25;
const WIDE: f64 = 2.2;
/// Height of the kerb.
const KERB: f64 = 0.15;
/// From the pavement to a hedge, which is so wide.
const BEHIND: f64 = 0.05;
const HEDGE: f64 = 1.2;
/// A piece spans at most so many intervals, and no point of the road may be
/// further than this from it, sideways or in height.
const LONGEST: usize = 4;
const OFF: f64 = 0.06;
/// Pieces are straight, and yet stay this far from the asphalt of any road.
const OFF_ASPHALT: f64 = 0.12;
/// The ground at its outer edge may be so much lower or higher than its top.
const LOWER: f64 = 0.8;
const HIGHER: f64 = 0.10;
/// Smaller streets only have a pavement in the middle of a city.
const DOWNTOWN: f64 = 0.55;
/// Hedges and fences are cut into stretches, some of which are left out.
const STRETCH: f64 = 34.0;
const TREES: f64 = 17.0;
/// Room that a hedge, a tree and a fence need besides.
const FROM_LAMP: f64 = 5.0;
const FENCE: f64 = 12.0;

/// A thing and the room it takes, as places and a radius.
pub struct Piece {
    pub kind: ObjectKind,
    pub at: DVec2,
    pub up: f64,
    pub yaw: u16,
    pub size_cm: [u16; 3],
    pub room: f64,
}

/// Metres of pavement and of hedge, and the number of trees and fences.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Count {
    pub walks: f64,
    pub hedges: f64,
    pub trees: usize,
    pub fences: usize,
}

struct Side<'a> {
    road: &'a Road,
    side: f64,
    ground: &'a Ground<'a>,
}

impl Side<'_> {
    fn slope(&self, s: &RoadStation) -> f64 {
        if self.side < 0.0 {
            s.left_slope
        } else {
            s.right_slope
        }
    }

    /// Point so many metres beside the asphalt.
    fn point(&self, s: &RoadStation, beside: f64) -> DVec2 {
        s.offset(self.side * (s.half_width + s.paved(self.side) + beside))
    }

    fn top(&self, s: &RoadStation) -> f64 {
        s.up + self.slope(s) * (s.half_width + s.paved(self.side)) + KERB
    }

    /// Is the strip between two distances beside the asphalt free of other
    /// roads, and does the ground there go with its height?
    fn is_free(&self, s: &RoadStation, from: f64, to: f64) -> bool {
        let clear = |beside: f64| {
            let p = self.point(s, beside);
            self.ground.road_distance(p) >= beside - 0.1
        };
        let edge = self.ground.height(self.point(s, to));
        (-LOWER..HIGHER).contains(&(edge - self.top(s)))
            && clear(from)
            && clear((from + to) / 2.0)
            && clear(to)
    }

    /// A strip along the road between two stations.
    fn strip(&self, kind: ObjectKind, [i, k]: [usize; 2], from: f64, wide: f64) -> Piece {
        let ends = [i, k].map(|i| {
            let s = &self.road.stations[i];
            (self.point(s, from + wide / 2.0), self.top(s))
        });
        let [(a, up_a), (b, up_b)] = ends;
        let length = a.distance(b) + 0.03;
        Piece {
            kind,
            at: (a + b) / 2.0,
            up: (up_a + up_b) / 2.0,
            yaw: yaw_units((b - a).normalize()),
            size_cm: ObjectPlacement::strip_size(wide, up_b - up_a, length),
            room: length.min(wide) / 2.0,
        }
    }

    /// Strips along a run of stations, without those that would lie on asphalt.
    fn strips(
        &self,
        kind: ObjectKind,
        [first, last]: [usize; 2],
        from: f64,
        wide: f64,
    ) -> Vec<Piece> {
        let beside = |[i, k]: &[usize; 2]| {
            let (a, b) = (&self.road.stations[*i], &self.road.stations[*k]);
            (0..=8).all(|t| {
                let t = f64::from(t) / 8.0;
                [from, from + wide / 2.0, from + wide].iter().all(|&d| {
                    let p = self.point(a, d).lerp(self.point(b, d), t);
                    let up = self.top(a) + (self.top(b) - self.top(a)) * t;
                    self.ground.is_beside_widest(p, Some(up), OFF_ASPHALT)
                })
            })
        };
        let mut out = Vec::new();
        for [i, k] in self.cut(first, last, from + wide / 2.0) {
            let whole = beside(&[i, k]);
            let parts = if whole {
                vec![[i, k]]
            } else {
                (i..k).map(|i| [i, i + 1]).collect()
            };
            let good = parts.into_iter().filter(|p| whole || beside(p));
            out.extend(good.map(|p| self.strip(kind, p, from, wide)));
        }
        out
    }

    /// Cuts a run of stations into pieces that are straight enough.
    fn cut(&self, first: usize, last: usize, beside: f64) -> Vec<[usize; 2]> {
        let at = |i: usize| {
            let s = &self.road.stations[i];
            self.point(s, beside).extend(self.top(s))
        };
        let mut out = Vec::new();
        let mut i = first;
        while i < last {
            let mut k = (i + LONGEST).min(last);
            let is_straight = |k: usize| {
                let (a, b) = (at(i), at(k));
                (i + 1..k).all(|m| {
                    let t = (m - i) as f64 / (k - i) as f64;
                    a.lerp(b, t).distance(at(m)) < OFF.max(0.02 * a.distance(b))
                        && (a.lerp(b, t).z - at(m).z).abs() < OFF
                        && (at(m) - a).truncate().perp_dot((b - a).truncate()).abs()
                            < OFF * a.distance(b)
                })
            };
            while k > i + 1 && !is_straight(k) {
                k -= 1;
            }
            out.push([i, k]);
            i = k;
        }
        out
    }
}

/// Do people have a pavement here, where there is room for one?
pub fn has_walks(class: RoadClass, ground: &Ground, p: DVec2) -> bool {
    let least = match class {
        RoadClass::Trunk | RoadClass::Primary => CITY,
        RoadClass::Secondary | RoadClass::Tertiary => DOWNTOWN,
        _ => return false,
    };
    ground.city(p) >= least
}

/// Everything beside the roads, in their order.
pub fn plan(
    seed: u64,
    net: &Network,
    roads: &[Road],
    ground: &Ground,
    village: &Village,
) -> Vec<Piece> {
    let all: Vec<usize> = (0..roads.len()).collect();
    let found = in_parallel_near(
        &all,
        |&r| roads[r].start(),
        |&r| {
            let mut out = Vec::new();
            for side in [-1.0, 1.0] {
                let side = Side {
                    road: &roads[r],
                    side,
                    ground,
                };
                along(seed, r, &side, net, village, &mut out);
            }
            out
        },
    );
    found.into_iter().flatten().collect()
}

fn along(seed: u64, r: usize, side: &Side, net: &Network, village: &Village, out: &mut Vec<Piece>) {
    let (road, ground) = (side.road, side.ground);
    let outer = BESIDE_ASPHALT + WIDE;
    let has = |i: usize| {
        let a = road.attrs(i, &net.attrs);
        let s = &road.stations[i];
        // On the side of the fast lane there is a median.
        let median = f64::from(a.oneway) * side.side > 0.0;
        (!a.bridge && !a.tunnel && !road.in_junction(i) && has_walks(a.class, ground, s.pos))
            .then_some(median)
    };
    let range = road.drawn[0]..road.drawn[1];
    // At both ends of an interval, as it goes on in a straight line.
    let free = |i: usize, from: f64, to: f64| {
        [i, i + 1].iter().all(|&k| {
            let s = &road.stations[k];
            !road.in_junction(k)
                && side.is_free(s, from, to)
                && !village.towers.is_near(side.point(s, to), 0.15)
                && !village.near_wall(side.point(s, (from + to) / 2.0), (to - from) / 2.0)
        })
    };
    let runs = |keep: &dyn Fn(usize) -> bool| {
        let mut runs: Vec<[usize; 2]> = Vec::new();
        for i in range.clone().filter(|&i| keep(i)) {
            match runs.last_mut() {
                Some(run) if run[1] == i => run[1] = i + 1,
                _ => runs.push([i, i + 1]),
            }
        }
        runs.retain(|run| run[1] - run[0] > 1);
        runs
    };

    let walk = |i: usize| has(i) == Some(false) && free(i, BESIDE_ASPHALT, outer);
    for [first, last] in runs(&walk) {
        out.extend(side.strips(ObjectKind::Walk, [first, last], BESIDE_ASPHALT, WIDE));
    }

    // Behind the pavement, and in the median right beside the road.
    let random = |i: usize, salt: i64| {
        let stretch = (road.stations[i].along / STRETCH) as i64;
        hash01(
            r as i64,
            stretch * 2 + i64::from(side.side > 0.0),
            seed.wrapping_mul(179) + salt as u64,
        )
    };
    let open = |i: usize, from: f64, to: f64| {
        free(i, from, to) && {
            let s = &road.stations[i];
            let p = side.point(s, (from + to) / 2.0);
            // A gap at the end of each stretch lets people and cars through.
            s.along % STRETCH < STRETCH - 7.0
                && !village.is_taken(p, 0.3)
                && !village.near_wall(p, 3.0)
        }
    };
    let behind = outer + BEHIND;
    let hedge = |i: usize| match has(i) {
        Some(true) => open(i, BESIDE_ASPHALT, BESIDE_ASPHALT + HEDGE + 0.3),
        Some(false) => random(i, 1) < 0.62 && open(i, behind, behind + HEDGE),
        None => false,
    };
    for [first, last] in runs(&hedge) {
        let from = if has(first) == Some(true) {
            BESIDE_ASPHALT
        } else {
            behind
        };
        out.extend(side.strips(ObjectKind::Hedge, [first, last], from, HEDGE));
        // Trees grow in it.
        let mut next = road.stations[first].along + 2.0;
        for i in first..last {
            let s = &road.stations[i];
            let p = side.point(s, from + HEDGE / 2.0);
            if s.along < next
                || village.lamps.is_near(p, FROM_LAMP)
                || village.near_house(p, 9.0)
                || village.towers.is_near(p, 3.0)
                || !ground.is_beside_widest(p, Some(side.top(s)), 0.4)
            {
                continue;
            }
            next = s.along + TREES;
            let dice = |salt: u64| {
                hash01(
                    r as i64,
                    i as i64 * 2 + i64::from(side.side > 0.0),
                    seed.wrapping_mul(181) + salt,
                )
            };
            let scale = 0.62 + 0.30 * dice(1);
            out.push(Piece {
                kind: if dice(2) < 0.7 {
                    ObjectKind::TreeRound
                } else {
                    ObjectKind::TreeTall
                },
                at: p,
                up: side.top(s),
                yaw: (dice(3) * 65535.0) as u16,
                size_cm: [(scale * 100.0) as u16; 3],
                room: 1.0,
            });
        }
    }

    // Walls around the grounds of what stands further back.
    let from = behind + 0.5;
    let mut next = 0.0;
    for i in range.clone() {
        let s = &road.stations[i];
        if s.along < next || has(i) != Some(false) || random(i, 1) < 0.62 || random(i, 2) > 0.8 {
            continue;
        }
        let steps = i..(i + (FENCE / 3.0) as usize).min(range.end - 1);
        let p = side.point(s, from);
        let Some(end) = steps.clone().last().map(|k| &road.stations[k + 1]) else {
            continue;
        };
        let q = side.point(end, from);
        if (p.distance(q) - FENCE).abs() > 0.9
            || !steps.clone().all(|k| open(k, from - 0.3, from + 0.3))
            || steps
                .clone()
                .any(|k| side.point(&road.stations[k], from + 5.0).distance(p) > 40.0)
            || !village.towers.is_near((p + q) / 2.0, 70.0)
        {
            continue;
        }
        let way = (q - p).normalize();
        let front = -s.right * side.side;
        // Models look along their front, so along the wall is their right.
        let front = if front.dot(way.perp()) > 0.0 {
            way.perp()
        } else {
            -way.perp()
        };
        let at = (p + q) / 2.0;
        let up = [p, at, q].map(|p| ground.height(p));
        if up.iter().any(|u| (u - up[1]).abs() > 0.35) {
            continue;
        }
        next = s.along + FENCE + 0.1;
        let stretch = (p.distance(q) / FENCE * 100.0).round() as u16;
        out.push(Piece {
            kind: ObjectKind::FenceWall,
            at,
            up: up[0].min(up[1]).min(up[2]),
            yaw: yaw_units(front),
            size_cm: [stretch, 100, 100],
            room: 1.0,
        });
    }
}
