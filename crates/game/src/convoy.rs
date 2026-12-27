//! Those who take the ferry too: they queue, drive aboard one after another,
//! stand on the deck, and leave on the other side. Unlike the traffic they
//! follow ways given beforehand, in the coordinates of a port or a ship.

use crate::convert::{quat_to_godot, to_godot};
use crate::traffic::{Others, Player, Pose, Solid};
use crate::traffic_model::{Shell, Signals};
use crate::voyage::{BERTH, Frame};
use geo::WorldPos;
use glam::{DVec2, DVec3, Mat3, Quat, Vec2, Vec3};
use godot::classes::World3D;
use godot::prelude::*;
use traffic_core::Actor;

/// Height of the yard and the link span, and of the car deck.
pub const YARD: f32 = 3.0;
pub const DECK: f32 = 3.3;
/// Queue lanes, right of the middle of the port, and where they stop.
pub const QUEUES: [f32; 4] = [-6.0, -9.5, -13.0, -16.5];
pub const STOP: f32 = 32.0;
/// Lanes on the car deck, right of its middle.
const LANES: [f32; 4] = [-1.75, 5.25, -5.25, 1.75];
/// How far forward and back one may stand on the deck.
const FRONT: f32 = 44.0;
/// Speeds in the yard and aboard.
const PACE: f32 = 4.2;
const ABOARD: f32 = 2.4;
const PULL: f32 = 1.1;
const BRAKE: f32 = 1.6;
const GAP: f32 = 1.6;
/// With so many in the queue, others only drop somebody off.
const CROWD: usize = 14;

/// Where something carries the convoy: position and direction of its
/// coordinates, and the point the engine measures from.
#[derive(Clone, Copy)]
pub struct Mount {
    pub at: WorldPos,
    pub turn: Quat,
    pub origin: DVec2,
}

impl Mount {
    pub fn of(frame: Frame, origin: DVec2) -> Self {
        Self {
            at: frame.at,
            turn: frame.turn(),
            origin,
        }
    }

    pub fn to_world(self, p: Vec3) -> WorldPos {
        let p = self.turn * p;
        WorldPos::new(
            self.at.east + f64::from(p.x),
            self.at.north - f64::from(p.z),
            self.at.up + f64::from(p.y),
        )
    }

    pub fn to_local(self, p: WorldPos) -> Vec3 {
        let d = Vec3::new(
            (p.east - self.at.east) as f32,
            (p.up - self.at.up) as f32,
            -(p.north - self.at.north) as f32,
        );
        self.turn.inverse() * d
    }

    pub fn transform(&self) -> Transform3D {
        Transform3D::new(
            Basis::from_quaternion(quat_to_godot(self.turn)),
            to_godot(self.at.to_local(self.origin)),
        )
    }
}

/// Coordinates of a ship that has turned round on the spot.
pub fn turned(p: Vec3) -> Vec3 {
    Vec3::new(-p.x, p.y, -p.z)
}

/// From the port to the ship in it, both looking out to sea.
fn aboard(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.y, p.z + BERTH as f32)
}

/// Smooth line through points of the port: right, and forward to the sea.
fn way(points: &[[f32; 2]]) -> Vec<Vec3> {
    let point = |i: isize| Vec2::from(points[i.clamp(0, points.len() as isize - 1) as usize]);
    let mut out = Vec::new();
    for i in 0..points.len() as isize - 1 {
        let [a, b, c, d] = [point(i - 1), point(i), point(i + 1), point(i + 2)];
        // Tangents fit the length of each part, so that no part bulges.
        let long = b.distance(c);
        let from = (c - a).normalize_or(c - b) * long;
        let to = (d - b).normalize_or(c - b) * long;
        let count = long.ceil().max(1.0) as usize;
        for k in 0..count {
            let t = k as f32 / count as f32;
            let (t2, t3) = (t * t, t * t * t);
            let p = b * (2.0 * t3 - 3.0 * t2 + 1.0)
                + from * (t3 - 2.0 * t2 + t)
                + c * (3.0 * t2 - 2.0 * t3)
                + to * (t3 - t2);
            out.push(p);
        }
    }
    out.push(point(points.len() as isize - 1));
    out.iter()
        .map(|p| Vec3::new(p.x, height(p.y), -p.y))
        .collect()
}

/// Of the pavement, `f` metres in front of the quay.
fn height(f: f32) -> f32 {
    let ramp = ((f - 14.0) / 6.0).clamp(0.0, 1.0);
    if f > 14.0 {
        YARD + 0.03 + (DECK - YARD - 0.03) * ramp
    } else {
        YARD
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Doing {
    /// In the queue, or on the deck.
    Stands,
    Drives,
    /// Has reached the end of its way.
    There,
}

/// Where somebody is going.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Bound {
    /// To a place in one of the queue lanes.
    Queue(usize),
    Ship,
    /// Off the ship, and to the road.
    Road,
    /// Has dropped somebody off, and turns round.
    Home,
}

struct Rider {
    kind: usize,
    bound: Bound,
    shell: Shell,
    size: [f32; 3],
    axles: [f32; 2],
    ground: f32,
    /// Behind the front bumper: the front axle and the end.
    overhang: f32,
    path: Vec<Vec3>,
    /// Of the front bumper along the way.
    s: f32,
    speed: f32,
    doing: Doing,
    before: (Vec3, Quat),
    now: (Vec3, Quat),
    driven: [f64; 2],
    steer: f32,
    brakes: bool,
    solid: Option<Solid>,
    /// Where on its way it stops for a ticket, and how long still.
    ticket: Option<(f32, f32)>,
}

/// Something in the way, in the coordinates of the convoy.
#[derive(Clone, Copy)]
struct Block {
    middle: Vec2,
    along: Vec2,
    half: Vec2,
}

impl Block {
    fn covers(&self, p: Vec2, room: f32) -> bool {
        let d = p - self.middle;
        let across = Vec2::new(-self.along.y, self.along.x);
        d.dot(self.along).abs() < self.half.x + room && d.dot(across).abs() < self.half.y + room
    }
}

impl Rider {
    /// Stands at the end of a way.
    fn new(others: &Others, kind: usize, shell: Shell, bound: Bound, path: Vec<Vec3>) -> Self {
        let design = others.design(kind);
        let mut r = Self {
            kind,
            bound,
            shell,
            size: design.size,
            axles: design.axles,
            ground: design.ground,
            overhang: others.kinds()[kind].front_overhang_m as f32,
            s: 0.0,
            path,
            speed: 0.0,
            doing: Doing::Stands,
            before: (Vec3::ZERO, Quat::IDENTITY),
            now: (Vec3::ZERO, Quat::IDENTITY),
            driven: [0.0; 2],
            steer: 0.0,
            brakes: false,
            solid: None,
            ticket: None,
        };
        r.s = r.length();
        r.pose();
        r.before = r.now;
        r
    }

    fn at(&self, s: f32) -> Vec3 {
        let mut left = s;
        let mut k = 0;
        while k < self.path.len() - 2 {
            let long = self.path[k].distance(self.path[k + 1]);
            if left < long {
                break;
            }
            left -= long;
            k += 1;
        }
        let step = self.path[k + 1] - self.path[k];
        self.path[k] + step.normalize_or_zero() * left
    }

    fn length(&self) -> f32 {
        self.path.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    /// Takes a new way that begins under the rear axle.
    fn follow(&mut self, path: Vec<Vec3>, s: f32) {
        self.path = path;
        self.s = s;
    }

    fn pose(&mut self) {
        let front = self.at(self.s - self.overhang);
        let wheelbase = self.axles[1] - self.axles[0];
        let rear = self.at(self.s - self.overhang - wheelbase);
        let back = (rear - front).normalize_or(Vec3::Z);
        let right = Vec3::Y.cross(back).normalize_or(Vec3::X);
        let turn = Quat::from_mat3(&Mat3::from_cols(right, back.cross(right), back));
        let axle = turn * Vec3::new(0.0, self.ground, self.axles[0]);
        self.now = (front - axle, turn);
    }

    fn block(&self) -> Block {
        let (at, turn) = self.now;
        let back = turn * Vec3::Z;
        let nose = at + back * (self.axles[0] - self.overhang);
        let half = self.size[2] / 2.0;
        let middle = nose + back * half;
        Block {
            middle: Vec2::new(middle.x, middle.z),
            along: Vec2::new(back.x, back.z).normalize_or(Vec2::Y),
            half: Vec2::new(half, self.size[0] / 2.0),
        }
    }
}

#[derive(Default)]
pub struct Convoy {
    riders: Vec<Rider>,
    /// Those that may drive, in this order, one after another.
    order: Vec<usize>,
}

impl Convoy {
    pub fn count(&self) -> usize {
        self.riders.len()
    }

    /// Everybody stands where he was going.
    pub fn is_settled(&self) -> bool {
        self.order.is_empty()
            && self
                .riders
                .iter()
                .all(|r| r.bound != Bound::Ship || r.doing != Doing::Drives)
    }

    /// Nobody of the queue is before the link span any more.
    pub fn has_passed_the_gate(&self) -> bool {
        self.order.is_empty()
            && self
                .riders
                .iter()
                .all(|r| r.bound != Bound::Ship || r.now.0.z < 12.0)
    }

    pub fn clear(&mut self, others: &mut Others) {
        self.order.clear();
        for r in self.riders.drain(..) {
            if let Some(design) = others.designs().get_mut(r.kind) {
                design.put_away(r.shell);
            }
        }
    }

    /// Fills the queue of a port with people from anywhere.
    pub fn queue_up(&mut self, others: &mut Others, count: usize, seed: u64) {
        self.clear(others);
        if others.designs().len() < others.kinds().len() {
            return;
        }
        let mut bits = seed | 1;
        let mut random = |n: usize| {
            bits = bits
                .wrapping_mul(0x5851_F42D_4C95_7F2D)
                .wrapping_add(0x1405_7B7E_F767_814F);
            (bits >> 33) as usize % n
        };
        let mut ends = [STOP; QUEUES.len()];
        for i in 0..count {
            let total: f64 = others.kinds().iter().map(|k| k.share).sum();
            let mut pick = random(10_000) as f64 / 10_000.0 * total;
            let kind = others
                .kinds()
                .iter()
                .position(|k| {
                    pick -= k.share;
                    pick < 0.0
                })
                .unwrap_or(0);
            // The last lane is left to whoever comes next.
            let lane = i % (QUEUES.len() - 1);
            let shell = others.dress(kind, seed.wrapping_add(i as u64 * 7919));
            let long = others.design(kind).size[2];
            let (x, f) = (QUEUES[lane], ends[lane] + 0.6);
            ends[lane] = f + long + 1.3 + random(100) as f32 / 100.0;
            let path = way(&[[x, -f - 24.0], [x, -f]]);
            let r = Rider::new(others, kind, shell, Bound::Queue(lane), path);
            self.riders.push(r);
        }
    }

    /// Lane by lane onto the ship, those in front first.
    pub fn go_aboard(&mut self) {
        let mut ends = [FRONT; LANES.len()];
        // Whoever still drives up takes the next ship.
        let place = |i: usize| match self.riders[i].bound {
            Bound::Queue(lane) => (lane, self.riders[i].now.0.z),
            _ => (0, 0.0),
        };
        let mut order: Vec<usize> = (0..self.riders.len())
            .filter(|&i| {
                let r = &self.riders[i];
                matches!(r.bound, Bound::Queue(_)) && r.doing != Doing::Drives
            })
            .collect();
        order.sort_by(|a, b| {
            let (a, b) = (place(*a), place(*b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        for (n, &i) in order.iter().enumerate() {
            let r = &mut self.riders[i];
            // Two lanes fill first, so the player finds an empty one.
            let lane = n % (LANES.len() - 1);
            let bumper = ends[lane];
            ends[lane] -= r.size[2] + 1.0;
            let x = LANES[lane];
            let (from, nose) = (r.at(r.s - 20.0), r.at(r.s));
            r.bound = Bound::Ship;
            r.speed = 0.0;
            let goal = BERTH as f32 + bumper;
            let path = way(&[
                [from.x, -from.z],
                [nose.x, -nose.z],
                [nose.x, -STOP + 0.5],
                [nose.x * 0.45, -15.0],
                [-1.6, 0.0],
                [-1.4, 10.0],
                [x * 0.35, 22.0],
                [x, 38.0],
                [x, goal],
            ]);
            r.follow(path, from.distance(nose));
        }
        order.reverse();
        self.order = order;
    }

    /// Whoever still stands ashore stays there.
    pub fn leave_the_rest(&mut self, others: &mut Others) {
        self.order.clear();
        let (stay, go): (Vec<Rider>, Vec<Rider>) = std::mem::take(&mut self.riders)
            .into_iter()
            .partition(|r| r.bound != Bound::Ship || r.now.0.z > -28.0);
        self.riders = go;
        for r in stay {
            others.designs()[r.kind].put_away(r.shell);
        }
    }

    /// From the coordinates of the port to those of the ship in it.
    pub fn cast_off(&mut self) {
        for r in &mut self.riders {
            r.doing = Doing::Stands;
            r.speed = 0.0;
            r.path.iter_mut().for_each(|p| *p = aboard(*p));
            r.pose();
            r.before = r.now;
        }
    }

    /// The other way round, in a port where the ship lies the other way, and
    /// off they go.
    pub fn land(&mut self) {
        for r in &mut self.riders {
            let ashore = |p: Vec3| {
                let p = turned(p);
                Vec3::new(p.x, p.y, p.z - BERTH as f32)
            };
            let (nose, tail) = (ashore(r.at(r.s)), ashore(r.at(r.s - 18.0)));
            let start = -nose.z;
            let mut points = vec![[tail.x, -tail.z], [nose.x, start]];
            if start > 34.0 {
                points.push([nose.x, 30.0]);
            }
            points.extend([
                [nose.x * 0.35, 24.0],
                [1.4, 12.0],
                [1.8, 0.0],
                [6.5, -14.0],
                [9.0, -30.0],
                [9.0, -118.0],
                [5.0, -138.0],
                [1.75, -151.0],
                [1.75, -160.0],
            ]);
            let s = tail.distance(nose);
            r.bound = Bound::Road;
            r.follow(way(&points), s);
            r.pose();
            r.before = r.now;
        }
        let mut order: Vec<usize> = (0..self.riders.len()).collect();
        // Nearest to the ramp first.
        order.sort_by(|a, b| {
            let z = |i: &usize| self.riders[*i].now.0.z;
            z(a).total_cmp(&z(b))
        });
        self.order = order;
    }

    /// One step of the physics. `solid` is where their bodies are.
    pub fn step(
        &mut self,
        others: &mut Others,
        player: &Player,
        shown: &Mount,
        solid: &Mount,
        world: &Gd<World3D>,
        dt: f32,
    ) {
        let flat = |p: Vec3| Vec2::new(p.x, p.z);
        let of = |a: &Actor| {
            let point = |p: DVec3| flat(shown.to_local(WorldPos::new(p.x, p.y, p.z)));
            let (front, rear) = (point(a.front), point(a.rear));
            Block {
                middle: (front + rear) / 2.0,
                along: (front - rear).normalize_or(Vec2::Y),
                half: Vec2::new(front.distance(rear) / 2.0, a.width as f32 / 2.0),
            }
        };
        let people: Vec<Block> = std::iter::once(&player.car)
            .chain(&player.walker)
            .map(of)
            .collect();
        // The next one goes once the one before is well on its way. Whoever
        // still comes to the queue is none of their business.
        if let Some(&next) = self.order.last() {
            let clear = self
                .riders
                .iter()
                .filter(|r| r.doing == Doing::Drives)
                .filter(|r| matches!(r.bound, Bound::Ship | Bound::Road))
                .all(|r| r.s - self.riders[next].s.min(24.0) > r.size[2] + 16.0);
            if clear {
                self.riders[next].doing = Doing::Drives;
                self.order.pop();
            }
        }
        let blocks: Vec<Block> = self.riders.iter().map(Rider::block).collect();
        for i in 0..self.riders.len() {
            let r = &mut self.riders[i];
            r.before = r.now;
            r.driven[0] = r.driven[1];
            if r.doing != Doing::Drives {
                r.speed = 0.0;
                r.brakes = false;
                continue;
            }
            let left = r.length() - r.s;
            let mut free = left;
            let room = r.size[0] / 2.0;
            let mut ahead = 0.4;
            while ahead < 14.0 && ahead < left {
                let p = flat(r.at(r.s + ahead));
                let hit = |b: &Block| b.covers(p, room * 0.8);
                let taken = blocks.iter().enumerate().any(|(k, b)| k != i && hit(b));
                if taken || people.iter().any(hit) {
                    free = (ahead - GAP).max(0.0);
                    break;
                }
                ahead += 0.7;
            }
            if let Some((s, wait)) = &mut r.ticket {
                free = free.min((*s - r.s).max(0.0));
                if r.s > *s - 0.4 {
                    *wait -= dt;
                }
                if *wait < 0.0 {
                    r.ticket = None;
                }
            }
            let inside = -r.now.0.z > 8.0;
            let top = if inside { ABOARD } else { PACE };
            let wanted = top.min((2.0 * BRAKE * 0.6 * free).sqrt());
            let change = (wanted - r.speed).clamp(-BRAKE * 2.0 * dt, PULL * dt);
            r.brakes = wanted < r.speed - 0.05 || r.speed < 0.05;
            r.speed = (r.speed + change).max(0.0);
            r.s += r.speed * dt;
            r.driven[1] += f64::from(r.speed * dt);
            let yaw = |q: Quat| (q * Vec3::Z).x.atan2((q * Vec3::Z).z);
            let facing = yaw(r.now.1);
            r.pose();
            let turned = (yaw(r.now.1) - facing + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            // As much lock as the bend needs.
            let wheelbase = r.axles[1] - r.axles[0];
            if r.speed > 0.2 {
                let lock = (-turned / (r.speed * dt) * wheelbase)
                    .atan()
                    .clamp(-0.6, 0.6);
                r.steer += (lock - r.steer) * (6.0 * dt).min(1.0);
            }
            if left < 0.12 {
                r.doing = Doing::There;
            }
        }
        for r in &mut self.riders {
            let design = &others.designs()[r.kind];
            let body = r.solid.get_or_insert_with(|| Solid::parked(design, world));
            let at = solid.to_world(r.now.0);
            let pose = Pose {
                position: DVec3::new(at.east, at.north, at.up),
                orientation: solid.turn * r.now.1,
                ..Pose::NONE
            };
            body.carry(&pose, DVec3::ZERO, solid.origin);
        }
    }

    /// Whoever comes down the road to the port gets a ticket and queues up.
    pub fn welcome(&mut self, others: &mut Others, port: &Mount) {
        others.guests = self.guests(port);
        let local = |p: DVec3| port.to_local(WorldPos::new(p.x, p.y, p.z));
        let comes = others.bumpers().find_map(|(id, front, rear)| {
            let (front, rear) = (local(front), local(rear));
            // While the ship was away the road filled up, and whoever was
            // overtaking then stands beside the others, in the way out.
            let here = (150.0..166.0).contains(&front.z) && (-4.5..4.5).contains(&front.x);
            (here && rear.z > front.z + 1.0).then_some((id, front, rear))
        });
        let Some((id, nose, rear)) = comes else {
            return;
        };
        let back = (rear - nose).normalize_or(Vec3::Z);
        let tail = nose + back * 20.0;
        let start = [
            [tail.x, -tail.z],
            [nose.x, -nose.z],
            [nose.x, -nose.z + 3.0],
        ];
        // The shortest queue. The last lane is left to the player.
        let end = |lane: usize| {
            self.riders
                .iter()
                .filter(|r| r.bound == Bound::Queue(lane))
                .map(|r| r.path.last().map_or(0.0, |p| p.z) + r.size[2])
                .fold(STOP - 1.0, f32::max)
        };
        let ends: Vec<f32> = (0..QUEUES.len() - 1).map(end).collect();
        let lane = (0..ends.len()).min_by(|&a, &b| ends[a].total_cmp(&ends[b]));
        let Some(lane) = lane.filter(|&l| ends[l] < 80.0) else {
            return;
        };
        let waiting = self.waiting();
        // Not everybody comes for the ship. With enough of them in the queue
        // the small ones only bring somebody, and turn round in the yard.
        // Whoever blocks the way out may not wait until it is clear.
        let stays = waiting < CROWD || others.vehicle_length(id) > 5.4 || nose.x > 0.0;
        // One at a time, and nobody turns round where the ship unloads.
        let busy = |r: &Rider| match r.bound {
            Bound::Home => true,
            Bound::Road => r.now.0.z > 20.0,
            _ => false,
        };
        let close = |r: &Rider| {
            let tail = r.at(r.s - r.size[2]);
            tail.x < 0.5 && tail.z > nose.z - 2.5
        };
        if self.riders.iter().any(|r| close(r) || (!stays && busy(r))) {
            return;
        }
        let Some((kind, shell, speed)) = others.release(id) else {
            return;
        };
        let (x, gate) = (QUEUES[lane], if lane < 2 { -5.0 } else { -11.0 });
        let rest: &[[f32; 2]] = if stays {
            &[
                [gate, -127.0],
                [gate, -110.0],
                [x, -96.0],
                [x, -ends[lane] - 1.6],
            ]
        } else {
            &[
                [0.0, -135.0],
                [5.5, -128.5],
                [11.0, -134.0],
                [8.0, -143.0],
                [1.75, -153.0],
                [1.75, -160.0],
            ]
        };
        let bound = if stays {
            Bound::Queue(lane)
        } else {
            Bound::Home
        };
        let mut r = Rider::new(others, kind, shell, bound, way(&[&start, rest].concat()));
        r.s = nose.distance(tail);
        r.speed = (speed as f32).min(PACE);
        r.doing = Doing::Drives;
        r.pose();
        r.before = r.now;
        // The front window comes to a stop beside the booth.
        let booth = (0..r.length() as usize).find(|&s| r.at(s as f32).z < 120.0);
        r.ticket = booth.filter(|_| stays).map(|s| (s as f32, 3.0));
        self.riders.push(r);
    }

    /// How many stand in the queue or drive there.
    pub fn waiting(&self) -> usize {
        let queues = |r: &&Rider| matches!(r.bound, Bound::Queue(_));
        self.riders.iter().filter(queues).count()
    }

    /// Those near the road, as the traffic sees them.
    fn guests(&self, port: &Mount) -> Vec<Actor> {
        let near = self.riders.iter().filter(|r| r.now.0.z > 125.0);
        near.map(|r| {
            let point = |s: f32| {
                let p = port.to_world(r.at(s));
                DVec3::new(p.east, p.north, p.up)
            };
            let (front, rear) = (point(r.s), point(r.s - r.size[2]));
            Actor {
                front,
                rear,
                width: f64::from(r.size[0]),
                velocity: (front - rear).truncate().normalize_or_zero() * f64::from(r.speed),
            }
        })
        .collect()
    }

    /// Fronts of everybody, for the barriers.
    pub fn noses(&self) -> impl Iterator<Item = Vec3> {
        self.riders.iter().map(|r| r.at(r.s))
    }

    /// Those at the end of the yard become part of the traffic.
    pub fn hand_over(&mut self, others: &mut Others, player: &Player, port: &Mount) {
        let mut i = 0;
        while i < self.riders.len() {
            let r = &self.riders[i];
            if r.doing != Doing::There || !matches!(r.bound, Bound::Road | Bound::Home) {
                i += 1;
                continue;
            }
            let mut r = self.riders.swap_remove(i);
            // Places in the order name riders, and one of them moved.
            let moved = self.riders.len();
            for o in &mut self.order {
                if *o == moved {
                    *o = i;
                }
            }
            r.solid = None;
            let nose = port.to_world(r.at(r.s));
            let f = port.turn * r.now.1 * Vec3::NEG_Z;
            let heading = DVec2::new(f.x.into(), (-f.z).into());
            let nose = DVec3::new(nose.east, nose.north, nose.up);
            match others.adopt(r.kind, Box::new(r.shell), nose, heading, player) {
                Ok(()) => {}
                Err(shell) => {
                    r.shell = *shell;
                    self.riders.push(r);
                    // The last one again: later, but keep the order right.
                    return;
                }
            }
        }
    }

    pub fn draw(&mut self, others: &mut Others, mount: &Mount, t: f32, lamps: bool, night: f32) {
        let day = if night < 0.4 { 1.8 } else { 1.0 };
        for r in &mut self.riders {
            let design = &others.designs()[r.kind];
            let at = mount.to_world(r.before.0.lerp(r.now.0, t));
            let turn = mount.turn * r.before.1.slerp(r.now.1, t);
            r.shell.root.set_transform(Transform3D::new(
                Basis::from_quaternion(quat_to_godot(turn)),
                to_godot(at.to_local(mount.origin)),
            ));
            let driven = r.driven[0] + (r.driven[1] - r.driven[0]) * f64::from(t);
            design.pose(&mut r.shell, Transform3D::IDENTITY, r.steer, driven);
            let on = |yes: bool| f32::from(u8::from(yes));
            let awake = r.doing == Doing::Drives;
            let head = awake && (lamps || design.is_bike);
            r.shell.show(Signals {
                front: [on(head), 0.0, 0.0, day],
                back: [on(head), on(awake && r.brakes), 0.0],
            });
        }
    }

    /// For tests: metres to whoever stands before a point on the ship at its
    /// berth.
    pub fn room_ahead(&self, from: Vec3, ahead: Vec3) -> f32 {
        let from = from - Vec3::Z * BERTH as f32;
        let blocks: Vec<Block> = self.riders.iter().map(Rider::block).collect();
        (0..80)
            .map(|i| i as f32 * 0.5)
            .find(|d| {
                let p = from + ahead * *d;
                blocks.iter().any(|b| b.covers(Vec2::new(p.x, p.z), 0.5))
            })
            .unwrap_or(40.0)
    }

    /// For tests: how many are aboard, how many leave, and the least room between two of them.
    pub fn report(&self) -> (usize, usize, f32) {
        let bound = |b: Bound| self.riders.iter().filter(move |r| r.bound == b);
        let leaving = bound(Bound::Road).count();
        let aboard = bound(Bound::Ship).filter(|r| r.now.0.z < -20.0).count();
        let blocks: Vec<Block> = self.riders.iter().map(Rider::block).collect();
        let mut least = f32::INFINITY;
        for (i, a) in blocks.iter().enumerate() {
            for b in &blocks[i + 1..] {
                for (x, y) in [(a, b), (b, a)] {
                    let across = Vec2::new(-x.along.y, x.along.x);
                    for k in 0..6 {
                        let (u, v) = ((k / 2) as f32 - 1.0, (k % 2) as f32 * 2.0 - 1.0);
                        let p = x.middle + x.along * (x.half.x * u) + across * (x.half.y * v);
                        let d = p - y.middle;
                        let side = Vec2::new(-y.along.y, y.along.x);
                        let out =
                            (d.dot(y.along).abs() - y.half.x).max(d.dot(side).abs() - y.half.y);
                        if out < least {
                            least = out;
                        }
                    }
                }
            }
        }
        (aboard, leaving, least)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ways_are_smooth_and_end_where_they_should() {
        for x in QUEUES {
            for lane in LANES {
                let line = way(&[
                    [x, -56.0],
                    [x, -STOP],
                    [x * 0.45, -15.0],
                    [-1.6, 0.0],
                    [-1.4, 10.0],
                    [lane * 0.35, 22.0],
                    [lane, 38.0],
                    [lane, 100.0],
                ]);
                assert_eq!(line[0], Vec3::new(x, YARD, 56.0));
                let end = *line.last().unwrap();
                assert!(end.distance(Vec3::new(lane, DECK, -100.0)) < 1e-4);
                for w in line.windows(3) {
                    let (a, b) = (w[1] - w[0], w[2] - w[1]);
                    assert!(a.length() < 1.6 && a.angle_between(b) < 0.25, "{w:?}");
                }
                // Over the link span and through the door, a bus wide.
                for p in line.iter().filter(|p| (0.0..22.0).contains(&-p.z)) {
                    assert!(p.x.abs() < 2.6, "{p}");
                }
            }
        }
    }

    #[test]
    fn mounts_carry_there_and_back() {
        let mount = Mount {
            at: WorldPos::new(-496_000.0, -142_000.0, -600.0),
            turn: Quat::from_rotation_y(-2.0) * Quat::from_rotation_z(0.01),
            origin: DVec2::ZERO,
        };
        let p = Vec3::new(5.25, 3.3, -44.0);
        assert!(mount.to_local(mount.to_world(p)).distance(p) < 1e-4);
        assert_eq!(turned(turned(p)), p);
    }
}
