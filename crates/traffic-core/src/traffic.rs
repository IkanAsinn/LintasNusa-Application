//! All vehicles around the player: who is there, and how they move.

use crate::config::{Class, Config};
use crate::driver::{
    Approach, BEHIND, Body, CAN_STOP, Decision, Myself, Pass, SIGHT, SLOPE, Who, rank,
};
use crate::graph::Graph;
use crate::path::{End, Path};
use crate::random::Random;
use glam::{DVec2, DVec3};
use map_format::{LaneControl, LaneKind, LaneRef, Light, NO_JUNCTION};

/// Drivers think ten times a second, not all in the same frame.
const THINK_S: f64 = 0.1;
/// Free road needed around a new vehicle.
const ROOM: f64 = 32.0;

/// Metres a new vehicle needs around it.
#[derive(Clone, Copy, Debug)]
pub struct Space {
    /// To everybody else on its way.
    pub room: f64,
    /// Whoever passes further to the side than this is not in the way.
    pub beside: f64,
    /// Before the next junction. Whoever is slow needs less of that.
    pub junction: f64,
}

impl Space {
    /// For a vehicle that appears at full speed.
    const AT_SPEED: Self = Self {
        room: ROOM,
        beside: f64::INFINITY,
        junction: 70.0,
    };
}

/// Somebody who is not steered here: the player.
#[derive(Clone, Copy, Debug)]
pub struct Actor {
    pub front: DVec3,
    pub rear: DVec3,
    pub velocity: DVec2,
    pub width: f64,
}

/// Where the player looks from. Nobody appears or vanishes in plain sight.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub position: DVec3,
    pub direction: DVec2,
}

impl Eye {
    fn sees(&self, p: DVec3, up_to: f64) -> bool {
        let d = (p - self.position).truncate();
        let away = d.length();
        away < 25.0 || away < up_to && d.dot(self.direction) > 0.5 * away
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Blinker {
    #[default]
    Off,
    Left,
    Right,
}

pub struct Vehicle {
    pub id: u32,
    /// Index into `Config::kinds`.
    pub kind: usize,
    /// For the paint and the like, the same for the whole life of the vehicle.
    pub seed: u64,
    /// Ground below the middle of each axle.
    pub front_axle: DVec3,
    pub rear_axle: DVec3,
    pub speed: f64,
    pub acceleration: f64,
    /// Radians, to the right positive.
    pub steer: f64,
    /// Lean of a motorcycle in radians, to the right positive.
    pub lean: f64,
    /// Metres driven, for the wheels.
    pub driven: f64,
    pub brakes: bool,
    pub blinker: Blinker,
    pub horn: bool,
    path: Path,
    /// Front bumper along the path, and metres to the right of the lane's middle.
    s: f64,
    offset: f64,
    drift: f64,
    place: f64,
    pace: f64,
    headway: f64,
    impatience: f64,
    random: Random,
    decision: Decision,
    think_in: f64,
    waited: f64,
    blocked: f64,
    horn_left: f64,
}

impl Vehicle {
    pub fn forward(&self) -> DVec2 {
        (self.front_axle - self.rear_axle)
            .truncate()
            .normalize_or(DVec2::Y)
    }

    pub fn overtakes(&self) -> bool {
        self.decision.pass.is_some_and(|p| p.over_centre)
    }

    pub fn waits(&self) -> bool {
        self.decision.waits
    }

    /// Metres to the right of the middle of the lane.
    pub fn offset(&self) -> f64 {
        self.offset
    }

    pub fn road(&self) -> u32 {
        self.path.leg(self.s).road
    }

    /// Seconds since it last moved.
    pub fn stood_for(&self) -> f64 {
        self.waited.max(0.0)
    }

    pub fn reaches(&self, config: &Config) -> (DVec3, DVec3) {
        let kind = &config.kinds[self.kind];
        let u = (self.front_axle - self.rear_axle) / kind.wheelbase_m;
        let front = self.front_axle + u * kind.front_overhang_m;
        (front, front - u * kind.length_m)
    }
}

pub struct Traffic {
    pub config: Config,
    pub graph: Graph,
    pub vehicles: Vec<Vehicle>,
    /// How busy it is, an index into `Config::counts`.
    pub level: usize,
    random: Random,
    next_id: u32,
    /// Seconds on the clock that also runs the traffic lights. Whoever has
    /// such a clock already sets this before each update.
    pub clock: f64,
}

impl Traffic {
    pub fn new(config: Config, seed: u64) -> Self {
        Self {
            config,
            graph: Graph::default(),
            vehicles: Vec::new(),
            level: 0,
            random: Random::new(seed),
            next_id: 0,
            clock: 0.0,
        }
    }

    /// Fills the roads at once, also in sight. For the start of a drive.
    pub fn fill(&mut self, eye: Eye, hour: f64, actors: &[Actor]) {
        self.vehicles.clear();
        let wanted = self.config.wanted(self.level, hour);
        for _ in 0..wanted * 12 {
            if self.vehicles.len() >= wanted {
                break;
            }
            self.appear(eye, [55.0, self.config.vanish_m * 0.85], None, actors);
        }
    }

    /// Everybody within `radius` is taken away, for when the player is put
    /// somewhere else.
    pub fn clear_around(&mut self, at: DVec3, radius: f64) {
        self.vehicles.retain(|v| v.front_axle.distance(at) > radius);
    }

    /// Takes a vehicle off the road, for when it was hit and only physics moves
    /// it. Until it is back it has to be one of the actors.
    pub fn take(&mut self, id: u32) -> Option<Box<Vehicle>> {
        let i = self.vehicles.iter().position(|v| v.id == id)?;
        Some(Box::new(self.vehicles.remove(i)))
    }

    /// The direction in which a vehicle that was taken off would drive on, and
    /// how far to the right of its way it stands.
    pub fn way_of(v: &Vehicle, front_axle: DVec3) -> Option<(DVec2, f64)> {
        let on = v
            .path
            .project(front_axle, v.s - BEHIND, v.s + SIGHT, 15.0)?;
        Some((on.direction, on.right))
    }

    /// Drives on from where the vehicle stands now, if that is close enough to
    /// its way and roughly in line with it.
    pub fn put_back(
        &mut self,
        mut v: Box<Vehicle>,
        front_axle: DVec3,
        rear_axle: DVec3,
    ) -> Result<(), Box<Vehicle>> {
        let kind = &self.config.kinds[v.kind];
        let (from, to) = (v.s - BEHIND, v.s + SIGHT);
        let Some(on) = v.path.project(front_axle, from, to, 3.5) else {
            return Err(v);
        };
        let forward = (front_axle - rear_axle).truncate().normalize_or_zero();
        if forward.dot(on.direction) < 0.6 {
            return Err(v);
        }
        v.s = on.s + kind.front_overhang_m;
        v.offset = on.right;
        (v.front_axle, v.rear_axle) = (front_axle, rear_axle);
        (v.speed, v.acceleration, v.drift) = (0.0, 0.0, 0.0);
        (v.waited, v.blocked, v.think_in) = (0.0, 0.0, 0.0);
        v.decision = Decision {
            offset: v.offset,
            ..Decision::default()
        };
        self.vehicles.push(*v);
        Ok(())
    }

    /// Back to where it left its way, for one that cannot get there by itself.
    /// Fails as long as somebody is in that place.
    pub fn put_home(&mut self, mut v: Box<Vehicle>, actors: &[Actor]) -> Result<(), Box<Vehicle>> {
        const SPACE: Space = Space {
            room: 3.0,
            beside: 2.5,
            junction: 0.0,
        };
        let kind = &self.config.kinds[v.kind];
        if self.is_taken(&v.path, v.s, kind.length_m, SPACE, actors) {
            return Err(v);
        }
        let front = v.s - kind.front_overhang_m;
        let at = [front, front - kind.wheelbase_m].map(|s| v.path.at(s).0);
        v.offset = 0.0;
        self.put_back(v, at[0], at[1])
    }

    /// Is there somebody within `space` of a vehicle `long` metres in length
    /// at `s` of a path?
    fn is_taken(&self, path: &Path, s: f64, long: f64, space: Space, actors: &[Actor]) -> bool {
        let others = self.vehicles.iter().map(|v| v.reaches(&self.config));
        others
            .chain(actors.iter().map(|a| (a.front, a.rear)))
            .any(|(f, r)| {
                let (here, along) = path.at(s);
                let away = (f + r) / 2.0 - here;
                let side = away.truncate().perp_dot(along).abs();
                side < space.beside && away.length() < space.room + (long + f.distance(r)) / 2.0
            })
    }

    pub fn update(&mut self, dt: f64, eye: Eye, hour: f64, actors: &[Actor]) {
        self.clock += dt;
        self.come_and_go(eye, hour, actors);
        let thinks: Vec<bool> = self.vehicles.iter().map(|v| v.think_in <= dt).collect();
        if thinks.contains(&true) {
            let bodies = self.bodies(actors);
            for (i, _) in thinks.iter().enumerate().filter(|t| *t.1) {
                self.think(i, &bodies);
            }
        }
        for v in &mut self.vehicles {
            v.think_in -= dt;
            let kind = &self.config.kinds[v.kind];
            step(v, dt, kind.wheelbase_m, kind.front_overhang_m, kind.class);
        }
    }

    fn think(&mut self, i: usize, bodies: &[Body]) {
        let v = &mut self.vehicles[i];
        v.path
            .extend(&self.graph, v.s + SIGHT + 20.0, &mut v.random);
        v.path.trim(v.s - BEHIND - 20.0);
        let kind = &self.config.kinds[v.kind];
        let me = Myself {
            id: v.id,
            kind,
            manners: self.config.manners(kind.class),
            path: &v.path,
            s: v.s,
            speed: v.speed,
            offset: v.offset,
            place: v.place,
            pace: v.pace,
            headway: v.headway,
            impatience: v.impatience,
            pass: v.decision.pass,
            waited: v.waited,
            holds: v.decision.holds,
            squeezes: v.decision.squeezes,
        };
        let (graph, clock) = (&self.graph, self.clock);
        let green = |junction: u32, group: u8| {
            graph
                .signals
                .get(&junction)
                .is_none_or(|p| p.light(group, clock) == Light::Green)
        };
        let d = me.decide(bodies, graph, &green);
        v.decision = d;
        v.think_in = THINK_S;
        // Trucks and buses greet whom they overtake; everybody asks for room.
        if d.starts_pass && kind.class.is_heavy() && v.random.unit() < 0.4 {
            v.horn_left = 0.25;
        }
        if d.blocked && v.speed < 0.5 {
            v.blocked += THINK_S;
            if v.blocked > 4.0 {
                v.horn_left = v.random.between([0.2, 0.6]);
                v.blocked = -v.random.between([2.0, 7.0]);
            }
        } else if !d.blocked {
            v.blocked = 0.0;
        }
        v.blinker = blinker(v, d.pass);
    }

    fn bodies(&self, actors: &[Actor]) -> Vec<Body> {
        let mut bodies: Vec<Body> = Vec::with_capacity(self.vehicles.len() + actors.len());
        for v in &self.vehicles {
            let kind = &self.config.kinds[v.kind];
            let (front, rear) = v.reaches(&self.config);
            bodies.push(Body {
                who: Who::Vehicle(v.id),
                front,
                middle: (front + rear) / 2.0,
                rear,
                velocity: v.forward() * v.speed,
                half_width: kind.width_m / 2.0,
                length: kind.length_m,
                is_bike: kind.class == Class::Bike,
                overtakes: v.overtakes(),
                approaches: self.approaches(v, kind.length_m),
                merge: v
                    .path
                    .merge(&self.graph, v.s, 70.0)
                    .map(|(lane, at)| (lane, at - v.s)),
            });
        }
        for (i, a) in actors.iter().enumerate() {
            bodies.push(Body {
                who: Who::Actor(i),
                front: a.front,
                middle: (a.front + a.rear) / 2.0,
                rear: a.rear,
                velocity: a.velocity,
                half_width: a.width / 2.0,
                length: a.front.distance(a.rear),
                is_bike: false,
                overtakes: false,
                approaches: self.guess(a).into_iter().collect(),
                merge: None,
            });
        }
        bodies
    }

    /// To the junction that the tail is still in, and to those ahead.
    fn approaches(&self, v: &Vehicle, length: f64) -> Vec<Approach> {
        let ways = v.path.junctions(v.s - length);
        let near = ways.take_while(|w| v.path.legs[w.0].start - v.s < 150.0);
        near.map(|(first, control)| self.approach(v, first, control))
            .collect()
    }

    fn approach(&self, v: &Vehicle, first: usize, control: LaneControl) -> Approach {
        let leg = &v.path.legs[first];
        let entry = leg.start - v.s;
        let turn = |l: &&crate::path::Leg| l.at.lane == leg.at.lane;
        let turn: f64 = v.path.legs.iter().filter(turn).map(|l| l.turn).sum();
        let red = self.is_red(leg.junction, control);
        let manners = self.config.manners(self.config.kinds[v.kind].class);
        let inside = v.path.ahead(leg.start, leg.start + 30.0).iter();
        let through = inside
            .map(|n| (manners.cornering / n.bend.abs().max(1e-5)).sqrt())
            .fold(leg_limit(&v.path, first) * v.pace, f64::min);
        let begun = v.decision.holds == Some(leg.at.lane);
        let can_stop = begun || v.speed * v.speed / (2.0 * entry) < CAN_STOP;
        Approach {
            junction: leg.junction,
            entry,
            lanes: vec![leg.at.lane],
            rank: rank(control, turn),
            held: entry > 0.0 && red && can_stop,
            speed: v.speed,
            through,
            acceleration: manners.acceleration,
        }
    }

    fn is_red(&self, junction: u32, control: LaneControl) -> bool {
        let LaneControl::Signal(group) = control else {
            return false;
        };
        self.graph
            .signals
            .get(&junction)
            .is_some_and(|p| p.light(group, self.clock) != Light::Green)
    }

    /// Where the player may be going is not known, so every way counts.
    fn guess(&self, a: &Actor) -> Option<Approach> {
        let speed = a.velocity.length();
        let heading = (a.front - a.rear).truncate().normalize_or_zero();
        if speed < 1.0 {
            // Standing in the way is seen as an obstacle.
            return None;
        }
        let (lane, along) = self.graph.nearest(a.front, heading, 3.0)?;
        if lane.kind == LaneKind::Connector && lane.junction != NO_JUNCTION {
            return Some(Approach {
                junction: lane.junction,
                entry: -along,
                lanes: vec![lane.at.lane],
                rank: 3,
                held: false,
                speed,
                through: speed.min(6.0),
                acceleration: 2.0,
            });
        }
        let mut entry = lane.length - along;
        let mut lane = lane;
        while entry < 150.0 {
            let next: Vec<_> = lane
                .next
                .iter()
                .filter_map(|&n| self.graph.lane(n))
                .collect();
            let through = |l: &&&crate::graph::Lane| {
                l.kind == LaneKind::Connector && l.junction != NO_JUNCTION
            };
            if let Some(first) = next.iter().find(through) {
                let red = self.is_red(first.junction, lane.control);
                return Some(Approach {
                    junction: first.junction,
                    entry,
                    lanes: next.iter().map(|l| l.at.lane).collect(),
                    rank: rank(lane.control, 0.0),
                    held: red && speed * speed / (2.0 * entry.max(0.5)) < CAN_STOP,
                    speed,
                    through: speed.min(6.0),
                    acceleration: 2.0,
                });
            }
            lane = next.first()?;
            entry += lane.length;
        }
        None
    }

    fn come_and_go(&mut self, eye: Eye, hour: f64, actors: &[Actor]) {
        let vanish = self.config.vanish_m;
        let in_view = self.config.appear_in_view_m;
        let wanted = self.config.wanted(self.level, hour);
        let mut spare = self.vehicles.len().saturating_sub(wanted);
        self.vehicles.retain(|v| {
            let away = (v.front_axle - eye.position).truncate().length();
            if away > vanish {
                return false;
            }
            let seen = eye.sees(v.front_axle, in_view) || eye.sees(v.rear_axle, in_view);
            if seen {
                return true;
            }
            let ended = v.path.end != End::Open && v.path.length() - v.s < 30.0;
            let stuck = v.waited > 90.0;
            // Fewer are wanted now than before.
            let surplus = spare > 0 && away > 150.0;
            if surplus && !ended && !stuck {
                spare -= 1;
            }
            !(ended || stuck || surplus)
        });
        if self.vehicles.len() < wanted {
            let ring = self.config.appear_m;
            for _ in 0..3 {
                if self.appear(eye, ring, Some(in_view), actors) {
                    break;
                }
            }
        }
    }

    /// Tries one random place. `hidden` is the distance up to which it must
    /// not be in view.
    fn appear(&mut self, eye: Eye, ring: [f64; 2], hidden: Option<f64>, actors: &[Actor]) -> bool {
        let near = |p: DVec3| {
            let away = (p - eye.position).truncate().length();
            away > ring[0] && away < ring[1]
        };
        // Steps between points are about equally long.
        let steps = |l: &crate::graph::Lane| l.points.len() - 1;
        let total: usize = self
            .graph
            .lanes()
            .filter(|l| l.kind == LaneKind::Drive)
            .map(steps)
            .sum();
        if total == 0 {
            return false;
        }
        let mut pick = self.random.index(total);
        let mut lanes = self.graph.lanes().filter(|l| l.kind == LaneKind::Drive);
        let lane = lanes
            .find(|l| {
                let here = pick < steps(l);
                if !here {
                    pick -= steps(l);
                }
                here
            })
            .expect("the pick is below the total");
        let p = lane.points[pick];
        if !near(p) || hidden.is_some_and(|h| eye.sees(p, h)) {
            return false;
        }
        let road_width = lane.road_width;
        let config = &self.config;
        let share = |i: usize| {
            if road_width >= config.min_width(i) {
                config.kinds[i].share
            } else {
                0.0
            }
        };
        let sum: f64 = (0..config.kinds.len()).map(share).sum();
        let mut pick_kind = self.random.unit() * sum;
        let mut kind = 0;
        for i in 0..config.kinds.len() {
            if share(i) > 0.0 {
                kind = i;
                pick_kind -= share(i);
                if pick_kind < 0.0 {
                    break;
                }
            }
        }
        let along = lane.points[..=pick]
            .windows(2)
            .map(|w| w[0].truncate().distance(w[1].truncate()))
            .sum::<f64>();
        let at = lane.at;
        drop(lanes);
        self.put(kind, at, along, actors).is_some()
    }

    /// Puts a vehicle of a kind on a lane, unless there is no room for it.
    pub fn put(&mut self, kind: usize, at: LaneRef, along: f64, actors: &[Actor]) -> Option<u32> {
        self.put_between(kind, at, along, actors, Space::AT_SPEED)
    }

    /// The same with as much space as the caller finds enough.
    pub fn put_between(
        &mut self,
        kind: usize,
        at: LaneRef,
        along: f64,
        actors: &[Actor],
        space: Space,
    ) -> Option<u32> {
        let mut random = Random::new(self.random.bits());
        let (mut path, start) = {
            let min_width = self.config.min_width(kind);
            Path::new(&self.graph, at, BEHIND, min_width, &mut random)?
        };
        let s = start + along;
        let limit = self.graph.lane(at)?.limit;
        path.extend(&self.graph, s + SIGHT, &mut random);
        // Not at the very end of a road, nor in or right before a junction.
        let (from, to) = (s - 25.0, s + space.junction);
        let crosses = |l: &crate::path::Leg| {
            l.kind == LaneKind::Connector
                && l.junction != NO_JUNCTION
                && l.end > from
                && l.start < to
        };
        if path.length() < s + 80.0 || path.legs.iter().any(crosses) {
            return None;
        }
        let model = &self.config.kinds[kind];
        let class = model.class;
        if self.is_taken(&path, s, model.length_m, space, actors) {
            return None;
        }
        let m = self.config.manners(class);
        let axles = [
            path.at(s - model.front_overhang_m).0,
            path.at(s - model.front_overhang_m - model.wheelbase_m).0,
        ];
        let pace = random.between(m.pace);
        let bend = path
            .ahead(s, s + 40.0)
            .iter()
            .map(|n| (m.cornering / n.bend.abs().max(1e-5)).sqrt())
            .fold(limit * pace, f64::min);
        let uphill = m.power_speed(model, path.grade(s));
        let id = self.next_id;
        self.next_id += 1;
        let place = random.between(m.place_m);
        let mut v = Vehicle {
            id,
            kind,
            seed: random.bits(),
            front_axle: axles[0],
            rear_axle: axles[1],
            speed: bend.min(m.top_speed_kmh / 3.6).min(uphill) * 0.9,
            acceleration: 0.0,
            steer: 0.0,
            lean: 0.0,
            driven: 0.0,
            brakes: false,
            blinker: Blinker::Off,
            horn: false,
            path,
            s,
            offset: 0.0,
            drift: 0.0,
            place,
            pace,
            headway: random.between(m.headway_s),
            impatience: random.between(m.impatience_kmh) / 3.6,
            random,
            decision: Decision::default(),
            think_in: 0.0,
            waited: 0.0,
            blocked: 0.0,
            horn_left: 0.0,
        };
        // Already at its place in the lane.
        let room = model.width_m / 2.0 - v.path.leg(s).left_room;
        v.offset = place.max(room.min(0.0));
        let right = DVec2::new(v.forward().y, -v.forward().x) * v.offset;
        v.front_axle += right.extend(0.0);
        v.rear_axle += right.extend(0.0);
        self.vehicles.push(v);
        Some(id)
    }
}

fn leg_limit(path: &Path, first: usize) -> f64 {
    path.node(path.legs[first].start + 0.1).limit
}

fn blinker(v: &Vehicle, pass: Option<Pass>) -> Blinker {
    if let Some(p) = pass {
        return if p.abandoned {
            Blinker::Left
        } else if v.offset < p.place - 0.4 {
            Blinker::Right
        } else {
            Blinker::Off
        };
    }
    if v.offset - v.decision.offset > 0.8 {
        return Blinker::Left;
    }
    if let Some((first, _)) = v.path.junction(v.s)
        && v.path.legs[first].start - v.s < 45.0
    {
        let lane = v.path.legs[first].at.lane;
        let legs = v.path.legs.iter().filter(|l| l.at.lane == lane);
        let turn: f64 = legs.map(|l| l.turn).sum();
        if turn > 0.5 {
            return Blinker::Right;
        }
        if turn < -0.5 {
            return Blinker::Left;
        }
    }
    Blinker::Off
}

fn step(v: &mut Vehicle, dt: f64, wheelbase: f64, overhang: f64, class: Class) {
    v.horn_left = (v.horn_left - dt).max(0.0);
    v.horn = v.horn_left > 0.0;
    // Feet move the pedals in time, faster on the brake.
    let change = v.decision.acceleration - v.acceleration;
    v.acceleration += change.clamp(-20.0 * dt, 5.0 * dt);
    let before = v.speed;
    v.speed = (v.speed + v.acceleration * dt).max(0.0);
    if v.speed == 0.0 {
        v.acceleration = v.acceleration.max(0.0);
        if v.decision.acceleration < 0.05 {
            v.speed = 0.0;
        }
    }
    let moved = (before + v.speed) / 2.0 * dt;
    v.brakes = v.acceleration < -0.5 || v.speed < 0.1;
    v.waited = if v.speed < 0.3 { v.waited + dt } else { 0.0 };
    v.s += moved;
    v.driven += moved;

    // Sideways only while rolling, and gently.
    let slope = 0.22 + (SLOPE - 0.22) * ((8.0 - v.speed) / 5.0).clamp(0.0, 1.0);
    let fastest = (slope * v.speed).min(if class.is_heavy() { 1.0 } else { 1.4 });
    let wanted = ((v.decision.offset - v.offset) * 0.9).clamp(-fastest, fastest);
    v.drift += (wanted - v.drift).clamp(-3.0 * dt, 3.0 * dt);
    v.drift = v.drift.clamp(-fastest, fastest);
    v.offset += v.drift * dt;

    let place = |s: f64, offset: f64| {
        let (p, u) = v.path.at(s);
        p + (DVec2::new(u.y, -u.x) * offset).extend(0.0)
    };
    let front = place(v.s - overhang, v.offset);
    let old = v.forward();
    // The rear axle is pulled along, so long vehicles cut corners.
    let back = (v.rear_axle - front).truncate().normalize_or(-old);
    let mut rear = front.truncate() + back * wheelbase;
    let height = v.path.at(v.s - overhang - wheelbase).0.z;
    if rear.distance(v.path.at(v.s - overhang - wheelbase).0.truncate()) > 8.0 {
        rear = place(v.s - overhang - wheelbase, v.offset).truncate();
    }
    v.front_axle = front;
    v.rear_axle = rear.extend(height);
    if moved > 1e-4 {
        let bend = -old.angle_to(v.forward()) / moved;
        let steer = (wheelbase * bend).atan().clamp(-0.7, 0.7);
        let lean = (v.speed * v.speed * bend / 9.81).atan().clamp(-0.8, 0.8);
        let blend = (6.0 * dt).min(1.0);
        v.steer += (steer - v.steer) * blend;
        v.lean += (lean - v.lean) * blend;
    }
}
