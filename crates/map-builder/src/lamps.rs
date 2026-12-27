//! Lamps on masts of their own along the roads of a city, on the ground
//! and on bridges. Where exactly they stand is a guess: the source has hardly
//! any.

use crate::build::yaw_units;
use crate::in_parallel_near;
use crate::network::Network;
use crate::road::{Road, RoadStation};
use crate::terrain::Ground;
use crate::towers::Towers;
use geo::{ChunkId, Island, WorldPos};
use glam::DVec2;
use map_format::{ObjectKind, ObjectPlacement, QPoint, RoadClass};
use std::collections::BTreeMap;

/// Metres from one lamp to the next.
const SPACING: f64 = 36.0;
/// From here on a place is city enough, see [`crate::mapped::Mapped::city`].
pub const CITY: f64 = 0.35;
/// Wider pavement has lamps on both sides.
const WIDE: f64 = 11.5;
/// From the outer edge of the shoulder. On a bridge that edge has a railing
/// 25 cm thick, and masts stand on it.
const BESIDE_SHOULDER: f64 = 0.55;
const ON_RAILING: f64 = 0.0;
/// Height of the model.
pub const TALL: f64 = 10.0;
const MOTORWAY_SCALE: f64 = 1.15;
const STREET_SCALE: f64 = 0.8;
/// Lower lamps light less, so on smaller streets they stand closer.
const STREET_SPACING: f64 = 30.0;
/// So long a lamp waits for room on its side of the road.
const INSTEAD: f64 = 8.0;
/// Lamps stay this far from the middle of a toll gate, which has its own roof.
const GATE: f64 = 90.0;
/// And from traffic lights and signs.
const BESIDE_POLES: f64 = 2.0;

#[derive(Clone, Copy, Debug)]
pub struct Lamp {
    pub at: DVec2,
    pub up: f64,
    /// See [`ObjectKind::LampPost`].
    yaw: u16,
    scale: f64,
}

/// Do the roads of this class have lamps of their own here? Others have them on
/// the poles of the power line.
pub fn has_lamps(class: RoadClass, ground: &Ground, p: DVec2) -> bool {
    class <= RoadClass::Tertiary && ground.city(p) > CITY
}

/// Smaller streets still have a power line on their left.
pub fn has_power_line(class: RoadClass) -> bool {
    class > RoadClass::Primary
}

#[derive(Default)]
pub struct Lamps {
    pub list: Vec<Lamp>,
    pub on_bridges: usize,
    /// Along streets that are smaller than the large roads.
    pub on_streets: usize,
    /// Lamps by square, to find those near a point.
    index: BTreeMap<(i32, i32), Vec<u32>>,
}

/// Size of those squares.
const CELL: f64 = 32.0;

fn cell(p: DVec2) -> (i32, i32) {
    let c = (p / CELL).floor();
    (c.x as i32, c.y as i32)
}

impl Lamps {
    /// Is a lamp this close? For distances up to [`CELL`].
    pub fn is_near(&self, p: DVec2, distance: f64) -> bool {
        let (x, y) = cell(p);
        let squares = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)));
        squares
            .filter_map(|c| self.index.get(&c))
            .flatten()
            .any(|&i| self.list[i as usize].at.distance(p) < distance)
    }

    pub fn plan(
        net: &Network,
        roads: &[Road],
        ground: &Ground,
        towers: &Towers,
        occupied: &[DVec2],
    ) -> Self {
        let mut poles: BTreeMap<(i32, i32), Vec<DVec2>> = BTreeMap::new();
        for &p in occupied {
            poles.entry(cell(p)).or_default().push(p);
        }
        let taken = |p: DVec2| {
            let (x, y) = cell(p);
            let around = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)));
            let mut near = around.filter_map(|c| poles.get(&c)).flatten();
            near.any(|q| q.distance(p) < BESIDE_POLES)
        };
        let is_gate = |attr: usize| net.gates.iter().any(|g| g.attr == attr);
        let along_road = |&r: &usize| {
            let road = &roads[r];
            let mut found: Vec<(Lamp, bool, bool)> = Vec::new();
            let range = road.drawn[0]..road.drawn[1];
            // Only these are worth looking for gates.
            let large = range
                .clone()
                .any(|i| road.attrs(i, &net.attrs).class <= RoadClass::Tertiary);
            if !large {
                return found;
            }
            let gates: Vec<DVec2> = range
                .clone()
                .filter(|&i| is_gate(road.intervals[i].0))
                .map(|i| road.stations[i].pos)
                .collect();
            let mut next = [SPACING / 2.0; 2];
            for i in range.clone() {
                let s = &road.stations[i];
                let attrs = road.attrs(i, &net.attrs);
                if s.along < next[0].min(next[1])
                    || attrs.tunnel
                    || road.in_junction(i)
                    || !has_lamps(attrs.class, ground, s.pos)
                    || gates.iter().any(|g| g.distance(s.pos) < GATE)
                {
                    continue;
                }
                let wide = 2.0 * s.half_width + s.paved(-1.0) + s.paved(1.0) > WIDE;
                let street = has_power_line(attrs.class);
                // On the left of one-way traffic, as the other side is a median,
                // and across from the power line of a street.
                let main = if attrs.oneway < 0 || street && attrs.oneway == 0 {
                    1.0
                } else {
                    -1.0
                };
                for side in [main, -main] {
                    let k = usize::from(side > 0.0);
                    let other = next[1 - k];
                    // Without room on its side, a lamp stands on the other one.
                    let instead = !wide && s.along > other + INSTEAD;
                    if s.along < next[k] || side != main && !wide && !instead {
                        continue;
                    }
                    // The next interval may be a bridge that begins here.
                    let Some(lamp) = place(r, s, side, attrs.bridge, attrs.class, ground) else {
                        continue;
                    };
                    if taken(lamp.at) || towers.is_near(lamp.at, 0.5) {
                        continue;
                    }
                    next[k] = s.along + if street { STREET_SPACING } else { SPACING };
                    found.push((lamp, attrs.bridge, street));
                    if !wide {
                        next = [next[k]; 2];
                        break;
                    }
                }
            }
            found
        };
        let all: Vec<usize> = (0..roads.len()).collect();
        let found = in_parallel_near(&all, |&r| roads[r].start(), along_road);
        let mut lamps = Self::default();
        for (lamp, bridge, street) in found.into_iter().flatten() {
            lamps.on_bridges += usize::from(bridge);
            lamps.on_streets += usize::from(street);
            let index = lamps.list.len() as u32;
            lamps.index.entry(cell(lamp.at)).or_default().push(index);
            lamps.list.push(lamp);
        }
        lamps
    }

    pub fn placements(&self, island: Island) -> impl Iterator<Item = (ChunkId, ObjectPlacement)> {
        self.list.iter().map(move |l| {
            let id = ChunkId::containing(island, l.at);
            let object = ObjectPlacement {
                kind: ObjectKind::LampPost,
                position: QPoint::from_world(WorldPos::new(l.at.x, l.at.y, l.up), id.origin()),
                yaw: l.yaw,
                size_cm: [(l.scale * 100.0).round() as u16; 3],
            };
            (id, object)
        })
    }
}

fn place(
    r: usize,
    s: &RoadStation,
    side: f64,
    bridge: bool,
    class: RoadClass,
    ground: &Ground,
) -> Option<Lamp> {
    let beside = if bridge { ON_RAILING } else { BESIDE_SHOULDER };
    let at = s.offset(side * (s.outer(side) + beside));
    let scale = match class {
        RoadClass::Motorway => MOTORWAY_SCALE,
        _ if has_power_line(class) => STREET_SCALE,
        _ => 1.0,
    };
    let up = if bridge {
        // The pavement goes on with the slope of the lanes, the rest is flat.
        let slope = if side < 0.0 {
            s.left_slope
        } else {
            s.right_slope
        };
        s.up + slope * (s.half_width + s.paved(side)) - 0.15
    } else {
        let up = ground.height(at) - 0.1;
        // Not in a pit beside an underpass, and not on a wall above the road.
        if (up - s.up).abs() > 2.5 || ground.road_distance(at) < 0.3 {
            return None;
        }
        up
    };
    if !ground.has_room_for_pole(r, at, up, TALL * scale, bridge) {
        return None;
    }
    // The arm reaches to the right of the yaw, over the road.
    let forward = s.forward() * -side;
    Some(Lamp {
        at,
        up,
        yaw: yaw_units(forward),
        scale,
    })
}
