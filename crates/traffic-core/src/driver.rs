//! What one driver sees and decides. Nothing is changed here, so the order in
//! which drivers think does not matter.

use crate::config::{Class, Kind, LONG, Manners};
use crate::graph::Graph;
use crate::path::{End, Path};
use glam::{DVec2, DVec3};
use map_format::{LaneControl, LaneKind, LaneRef};

pub const GRAVITY: f64 = 9.81;
/// A driver knows the road this far ahead.
pub const SIGHT: f64 = 420.0;
/// Path kept behind a vehicle, to see who comes from there.
pub const BEHIND: f64 = 60.0;
/// Part of the shoulder that may be used to let somebody pass.
const SHOULDER: f64 = 0.6;
const HARDEST_BRAKING: f64 = 6.5;
/// Who would have to brake harder than this for a red light drives on.
pub const CAN_STOP: f64 = 3.5;
/// Seconds that two stand nose to nose before they squeeze past each other, and
/// how far they then go over the edge of the road.
const NOSE_TO_NOSE: f64 = 3.0;
const VERGE: f64 = 1.3;
/// Metres sideways per metre ahead when going around something slowly.
pub const SLOPE: f64 = 0.7;

/// Somebody on the road, as the others see them.
#[derive(Clone, Debug)]
pub struct Body {
    pub who: Who,
    pub front: DVec3,
    pub middle: DVec3,
    pub rear: DVec3,
    pub velocity: DVec2,
    pub half_width: f64,
    pub length: f64,
    pub is_bike: bool,
    /// Moves over the lane for oncoming traffic at the moment.
    pub overtakes: bool,
    /// To the junction it is in and the next ones.
    pub approaches: Vec<Approach>,
    /// The lane that it shares soon with those from the lane beside it, and how
    /// many metres of its own are left until there.
    pub merge: Option<(LaneRef, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Who {
    Vehicle(u32),
    /// The player, on foot or in a vehicle.
    Actor(usize),
}

/// How somebody stands to the junction in front of them or around them.
#[derive(Clone, Debug)]
pub struct Approach {
    pub junction: u32,
    /// Metres from the front to where the junction begins; negative inside.
    pub entry: f64,
    /// Lanes through the junction that they take, or may take.
    pub lanes: Vec<u32>,
    pub rank: u8,
    /// Will stop at a red light.
    pub held: bool,
    pub speed: f64,
    /// Highest speed on the way through.
    pub through: f64,
    pub acceleration: f64,
}

impl Approach {
    /// Earliest and latest guess for the seconds until `inside` metres after
    /// the entry are reached.
    fn seconds(&self, inside: f64) -> [f64; 2] {
        let far = self.entry + inside;
        if far <= 0.0 {
            return [0.0; 2];
        }
        let quick = self.through.max(self.speed);
        let early = time_for(far, self.speed, self.acceleration, quick);
        // Slows down before the junction, or never gets faster than through it.
        let slow = self.through.clamp(2.0, 9.0);
        let brakes = (self.speed * self.speed - slow * slow).max(0.0) / 3.0;
        let braked = brakes.min(self.entry.max(0.0));
        let late = if self.speed > slow {
            let cruise = (self.entry - braked).max(0.0).min(far);
            cruise / self.speed
                + 2.0 * braked.min(far - cruise) / (self.speed + slow)
                + (far - cruise - braked).max(0.0) / slow
        } else {
            time_for(far, self.speed, 0.6 * self.acceleration, slow)
        };
        [early, late.max(early) * 1.15 + 0.4]
    }
}

/// Somebody seen from the path of the driver who thinks.
#[derive(Clone, Copy, Debug)]
struct Seen<'a> {
    body: &'a Body,
    /// Nearest and furthest point ahead of the own front bumper, in metres.
    near: f64,
    far: f64,
    /// Sides, in metres to the right of the lane's middle.
    left: f64,
    right: f64,
    /// Speed along the path, negative towards the driver.
    along: f64,
    /// Points towards the driver, moving or not.
    faces: bool,
}

impl Seen<'_> {
    /// The player may stand anywhere, but others who stop will come.
    fn comes(&self) -> bool {
        self.along < -0.5 || self.faces && self.along < 0.5 && self.is_vehicle()
    }

    fn is_vehicle(&self) -> bool {
        matches!(self.body.who, Who::Vehicle(_))
    }

    fn within(&self, low: f64, high: f64) -> bool {
        self.left < high && self.right > low
    }

    fn beside(&self, length: f64, spare: f64) -> bool {
        self.near < spare && self.far > -length - spare
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass {
    /// Last one of those that are overtaken.
    pub last: Who,
    pub place: f64,
    pub over_centre: bool,
    /// Given up: falls back behind.
    pub abandoned: bool,
}

/// Everything a driver needs to know about themselves.
pub struct Myself<'a> {
    pub id: u32,
    pub kind: &'a Kind,
    pub manners: &'a Manners,
    pub path: &'a Path,
    /// Front bumper along the path.
    pub s: f64,
    pub speed: f64,
    pub offset: f64,
    pub place: f64,
    pub pace: f64,
    pub headway: f64,
    pub impatience: f64,
    pub pass: Option<Pass>,
    pub waited: f64,
    /// See [`Decision`].
    pub holds: Option<u32>,
    pub squeezes: Option<Who>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Decision {
    pub acceleration: f64,
    pub offset: f64,
    pub pass: Option<Pass>,
    /// Waits at a red light or for others at a junction.
    pub waits: bool,
    /// The way through that junction. Who has begun to stop does so.
    pub holds: Option<u32>,
    /// On a road that is too narrow for both: creeps past this one on the verge.
    pub squeezes: Option<Who>,
    /// The player stands in the way.
    pub blocked: bool,
    /// Begins to overtake now.
    pub starts_pass: bool,
}

/// Seconds to cover `distance` when speeding up from `v` to at most `top`.
pub fn time_for(distance: f64, v: f64, acceleration: f64, top: f64) -> f64 {
    if distance <= 0.0 {
        return 0.0;
    }
    let (a, top) = (acceleration.max(0.05), top.max(v).max(0.1));
    let ramp = (top - v) / a;
    let covered = (v + top) / 2.0 * ramp;
    if covered >= distance {
        (-v + (v * v + 2.0 * a * distance).sqrt()) / a
    } else {
        ramp + (distance - covered) / top
    }
}

/// How the way through a junction ranks: the main road before the side road,
/// and straight on before a turn across the oncoming lane.
pub fn rank(control: LaneControl, turn: f64) -> u8 {
    let road = match control {
        LaneControl::Free | LaneControl::Signal(_) => 2,
        LaneControl::GiveWay => 0,
    };
    road + u8::from(turn < 0.5)
}

impl Myself<'_> {
    fn half(&self) -> f64 {
        self.kind.width_m / 2.0
    }

    /// What the engine can add at this speed and slope.
    fn power(&self, speed: f64, grade: f64) -> f64 {
        let drive = 0.8 * self.kind.power_kw * 1000.0 / (self.kind.mass_kg * speed.max(3.0));
        let drag = 0.0005 * speed * speed;
        (drive - drag - GRAVITY * (grade + 0.012)).min(self.manners.acceleration)
    }

    /// Highest speed that the road allows here and just ahead.
    fn road_speed(&self) -> f64 {
        let m = self.manners;
        let top = m.top_speed_kmh / 3.6;
        let mut best = (self.path.node(self.s).limit * self.pace).min(top);
        let brake = 0.7 * m.braking;
        let reach = self.speed * self.speed / (2.0 * brake) + 25.0;
        for n in self.path.ahead(self.s - self.kind.length_m, self.s + reach) {
            let distance = (n.s - self.s).max(0.0);
            let bend = (m.cornering / n.bend.abs().max(1e-5)).sqrt();
            let here = bend.min(n.limit * self.pace);
            best = best.min((here * here + 2.0 * brake * distance).sqrt());
        }
        let grade = self.path.grade(self.s);
        if self.kind.class.is_heavy() && grade < -0.04 {
            // Low gear on the way down.
            best = best.min((16.0 + 80.0 * (grade + 0.04)).max(6.0));
        }
        best
    }

    /// Intelligent Driver Model: speeds up freely or keeps the distance.
    fn follow(&self, gap: f64, along: f64, headway: f64) -> f64 {
        let m = self.manners;
        let v = self.speed;
        let closing = v * (v - along) / (2.0 * (m.acceleration * m.braking).sqrt());
        let wanted = m.standing_gap_m + (v * headway + closing).max(0.0);
        m.acceleration * (1.0 - (wanted / gap.max(0.1)).powi(2))
    }

    /// Stop with the front bumper at a line ahead.
    fn stop_at(&self, distance: f64) -> f64 {
        let v = self.speed;
        if distance < 0.6 {
            return -HARDEST_BRAKING.min(v / 0.3 + 0.5);
        }
        let least = v * v / (2.0 * distance);
        let gentle = self.follow(distance + self.manners.standing_gap_m - 0.4, 0.0, 0.4);
        if least > 0.8 * self.manners.braking {
            gentle.min(-least)
        } else {
            gentle
        }
    }

    fn look<'a>(&self, bodies: &'a [Body]) -> Vec<Seen<'a>> {
        let me = Who::Vehicle(self.id);
        let here = self.path.at(self.s).0;
        let mut seen = Vec::new();
        for body in bodies {
            if body.who == me || body.middle.distance_squared(here) > (SIGHT + 30.0).powi(2) {
                continue;
            }
            let (from, to) = (self.s - BEHIND, self.s + SIGHT);
            let project = |p, from, to| self.path.project(p, from, to, 9.0);
            let Some(middle) = project(body.middle, from, to) else {
                continue;
            };
            // The path may come back close to the other end.
            let half = body.length / 2.0 + 3.0;
            let (from, to) = (middle.s - half, middle.s + half);
            let ends = [body.front, body.rear].map(|p| project(p, from, to));
            let ends = ends.map(|e| e.unwrap_or(middle));
            // How far the body reaches along and across the path.
            let across = body.half_width;
            let forward = (body.front - body.rear).truncate().normalize_or_zero();
            let faces = middle.direction.dot(forward) < -0.7;
            let along = middle.direction.dot(forward).abs();
            let reach = across * (1.0 - along * along).max(0.0).sqrt();
            let side = across * along;
            let all = [middle, ends[0], ends[1]];
            let least = |f: fn(&crate::path::Projection) -> f64| {
                all.iter().map(f).fold(f64::INFINITY, f64::min)
            };
            let most = |f: fn(&crate::path::Projection) -> f64| {
                all.iter().map(f).fold(f64::NEG_INFINITY, f64::max)
            };
            seen.push(Seen {
                body,
                near: least(|p| p.s) - reach - self.s,
                far: most(|p| p.s) + reach - self.s,
                left: least(|p| p.right) - side,
                right: most(|p| p.right) + side,
                along: body.velocity.dot(middle.direction),
                faces,
            });
        }
        seen.sort_by(|a, b| a.near.total_cmp(&b.near));
        seen
    }

    pub fn decide(
        &self,
        bodies: &[Body],
        graph: &Graph,
        light: &dyn Fn(u32, u8) -> bool,
    ) -> Decision {
        let seen = self.look(bodies);
        let half = self.half();
        let m = self.manners;
        let leg = *self.path.leg(self.s);
        let grade = self.path.grade(self.s);
        let mut top = self.road_speed();
        let mut acceleration: f64 = self.power(self.speed, grade);
        let mut out = Decision::default();
        let ahead = |s: &&Seen| s.near + s.far > -self.kind.length_m;

        // Place in the lane, further left when somebody comes who needs room.
        let leftmost = half - leg.left_room - SHOULDER;
        // In a bend the tail comes in and the nose swings out, so further left.
        let bend = self.path.node(self.s).bend.abs();
        let swing = (self.kind.wheelbase_m.powi(2) * bend / 2.0).min(0.8);
        let place = self.place - swing;
        let mut offset = place.max(leftmost.min(0.0));
        // Two who stand nose to nose on a narrow road both move onto the verge.
        let near = |o: &&Seen| o.near < 7.0 && o.far > -self.kind.length_m - 1.0;
        let facing = seen.iter().filter(near).find(|o| {
            let known = self.squeezes == Some(o.body.who);
            o.faces && o.is_vehicle() && (known || self.waited > NOSE_TO_NOSE && o.along > -0.5)
        });
        out.squeezes = facing.map(|o| o.body.who);
        let leftmost = leftmost - if facing.is_some() { VERGE } else { 0.0 };
        for o in seen.iter().filter(ahead).filter(|o| o.comes()) {
            let meeting = o.near.max(0.0) / (self.speed - o.along).max(1.0);
            let free = o.left - 0.45 - half;
            if out.squeezes == Some(o.body.who) {
                offset = free.max(leftmost).min(offset);
                top = top.min(1.4);
                continue;
            }
            if meeting < 5.0 && o.near < 120.0 && o.right > -half && free < offset {
                offset = free.max(leftmost).min(offset);
                let left_over = o.left - (offset + half);
                if left_over < 0.35 && meeting < 3.0 {
                    top = top.min(if left_over < 0.15 { 3.0 } else { 7.0 });
                }
            }
        }

        // Junction: red light, or others who go first.
        let mut to_stop = f64::INFINITY;
        for (first, control) in self.path.junctions(self.s) {
            let entry = self.path.legs[first].start - self.s;
            if entry > 90.0 {
                break;
            }
            if entry <= 0.0 {
                continue;
            }
            let lane = self.path.legs[first].at.lane;
            let junction = self.path.legs[first].junction;
            let needed = self.speed * self.speed / (2.0 * entry.max(0.1));
            let begun = self.holds == Some(lane);
            let held = match control {
                LaneControl::Signal(group) => {
                    !light(junction, group) && (begun || needed < CAN_STOP)
                }
                _ => false,
            };
            let blocked = (begun || needed < 5.5) && self.must_wait(bodies, graph, lane);
            if held || blocked {
                to_stop = entry;
                acceleration = acceleration.min(self.stop_at(entry));
                out.waits = true;
                out.holds = Some(lane);
                break;
            }
        }
        if let Some(a) = self.zip(bodies) {
            acceleration = acceleration.min(a);
        }

        // End of the known road.
        if self.path.end != End::Open {
            let left = self.path.length() - self.s;
            if left < 60.0 {
                acceleration = acceleration.min(self.stop_at(left - 1.0));
            }
            to_stop = to_stop.min(left);
        }

        // Overtaking that is under way.
        let mut pass = self.pass;
        if self.waited > 3.0 && pass.is_some_and(|p| matches!(p.last, Who::Vehicle(_))) {
            // Everybody stands now, so there is nothing to overtake.
            pass = None;
        }
        if let Some(p) = &mut pass {
            match seen.iter().find(|o| o.body.who == p.last) {
                Some(last) if last.far > -self.kind.length_m - 2.0 - 0.25 * self.speed => {
                    let left = (last.far + self.kind.length_m + 2.0).max(0.0);
                    let faster = (self.speed - last.along).max(0.5);
                    let time = time_for(
                        left,
                        faster,
                        self.power(self.speed, grade).max(0.1),
                        faster + 4.0,
                    );
                    let danger = p.over_centre
                        && seen.iter().any(|o| {
                            o.comes()
                                && o.near > 0.0
                                && o.within(p.place - half - 0.2, p.place + half + 0.2)
                                && o.near / (self.speed - o.along).max(1.0) < time + 1.0
                        });
                    let short = p.over_centre && to_stop < self.speed * time;
                    if (danger || short) && last.far > 0.0 {
                        p.abandoned = true;
                    }
                    if p.abandoned {
                        top = top.min((last.along - 3.0).max(0.0));
                    } else {
                        offset = p.place;
                        top = top
                            .max(self.path.node(self.s).limit.min(m.top_speed_kmh / 3.6) * 1.05)
                            .min(self.bend_speed());
                    }
                    // Has to be slow enough in time for the one it returns behind.
                    let moving = last.along > 1.0;
                    for o in seen.iter().filter(|o| !o.comes() && o.near > last.far) {
                        if moving && o.within(self.place - half, self.place + half) {
                            let gap = (o.near - m.standing_gap_m - 2.0).max(0.0);
                            let along = o.along.max(0.0);
                            top = top.min((along * along + m.braking * gap).sqrt());
                        }
                    }
                    let clear = !seen.iter().any(|o| {
                        !o.comes()
                            && o.beside(self.kind.length_m, 1.5)
                            && o.within(self.place - half, self.place + half)
                    });
                    if p.abandoned && clear && last.near > 1.0 {
                        pass = None;
                    }
                }
                _ => pass = None,
            }
        }

        // Whoever is ahead on the strip between here and where this one is going.
        let spare = if self.kind.class == Class::Bike {
            0.15
        } else {
            0.25
        };
        let settling = pass.is_some_and(|p| !p.abandoned);
        let mut leader: Option<&Seen> = None;
        for o in seen.iter().filter(ahead) {
            let extra = if o.comes() || settling { 0.08 } else { spare };
            let mut low = self.offset.min(offset) - half - extra;
            let mut high = self.offset.max(offset) + half + extra;
            if settling {
                // Moves over in time: only what the body itself would touch counts,
                // and what waits in the lane it moves to.
                let near = o.near < 1.2 * self.speed.max(4.0);
                if near {
                    (low, high) = (self.offset - half - extra, self.offset + half + extra);
                } else {
                    (low, high) = (offset - half - extra, offset + half + extra);
                }
            }
            if !o.within(low, high) || o.far < 0.0 && o.near < 0.0 {
                continue;
            }
            if out.squeezes == Some(o.body.who) {
                continue;
            }
            let overtaken = pass
                .is_some_and(|p| p.last == o.body.who || !o.comes() && o.right < p.place - half);
            let headway = if overtaken { 0.25 } else { self.headway };
            // Somebody who comes in the own lane will move back; if not, stop.
            let along = if o.comes() && o.near > 60.0 {
                0.0
            } else {
                o.along
            };
            let mut gap = o.near;
            if matches!(o.body.who, Who::Actor(_)) && along.abs() < 0.5 {
                if overtaken {
                    // Past somebody who stands: around the corner in one go.
                    let over = o.right + 0.2 + half - self.offset;
                    if gap > 0.7 * over / SLOPE {
                        top = top.min(2.6);
                        continue;
                    }
                }
                // Leaves room to steer around.
                let over = o.right + 0.2 + half - self.place;
                gap -= (over / SLOPE + 1.6 - self.manners.standing_gap_m).max(0.0);
            }
            let follow = self.follow(gap, along, headway);
            if follow < acceleration {
                acceleration = follow;
            }
            if leader.is_none_or(|l| o.near < l.near) {
                leader = Some(o);
            }
        }

        if let Some(l) = leader {
            out.blocked =
                matches!(l.body.who, Who::Actor(_)) && l.near < 12.0 && l.along.abs() < 1.0;
            // Having gone around a motorcycle does not help against the next one.
            if pass.is_none_or(|p| !p.over_centre && p.last != l.body.who)
                && let Some(p) = self.plan(&seen, l, top, to_stop, grade)
            {
                pass = Some(p);
                offset = p.place;
                out.starts_pass = true;
            }
        }

        // Nobody moves sideways into somebody who is right there.
        let towards = offset - self.offset;
        let (low, high) = if towards > 0.0 {
            (self.offset + half, offset + half + 0.1)
        } else {
            (offset - half - 0.1, self.offset - half)
        };
        if towards.abs() > 0.1
            && seen.iter().any(|o| {
                let extra = 1.0 + 0.4 * (o.along - self.speed).max(0.0);
                o.beside(self.kind.length_m, extra)
                    && o.within(low, high)
                    && !o.within(self.offset - half, self.offset + half)
            })
        {
            offset = self.offset;
        }

        // Down to the speed that the road allows.
        let ease = (top - self.speed) * 0.9;
        acceleration = acceleration.min(ease.max(-0.9 * m.braking));
        out.acceleration = acceleration.max(-HARDEST_BRAKING);
        out.offset = offset;
        out.pass = pass;
        out
    }

    fn bend_speed(&self) -> f64 {
        self.path
            .ahead(self.s, self.s + 60.0)
            .iter()
            .map(|n| (self.manners.cornering / n.bend.abs().max(1e-5)).sqrt())
            .fold(f64::INFINITY, f64::min)
    }

    /// Whether the way past the leader is free for long enough.
    fn plan(
        &self,
        seen: &[Seen],
        leader: &Seen,
        top: f64,
        to_stop: f64,
        grade: f64,
    ) -> Option<Pass> {
        let half = self.half();
        let length = self.kind.length_m;
        let leg = self.path.leg(self.s);
        if leader.comes() || leg.kind != LaneKind::Drive || leader.near < 0.5 {
            return None;
        }
        let stands = leader.along < 0.5;
        // Who stands in a queue is not overtaken, but the player may be parked.
        let parked = stands && matches!(leader.body.who, Who::Actor(_)) && self.waited > 2.0;
        if stands && !parked || self.waited < 0.0 {
            return None;
        }
        let near = if parked {
            25.0
        } else {
            12.0 + 2.2 * self.speed
        };
        if leader.near > near || top - leader.along < self.impatience {
            return None;
        }
        // All those who drive too close to each other to slip in between.
        let mut end = *leader;
        for o in seen.iter().filter(|o| o.near > leader.near && !o.comes()) {
            if o.within(leader.left - 0.3, leader.right + 0.3)
                && o.near < end.far + length + 10.0 + 0.8 * self.speed
            {
                end = *o;
            }
        }
        if !stands && end.along < 0.5 {
            // Looks at the one who stands there first.
            return None;
        }
        let widest = seen
            .iter()
            .filter(|o| !o.comes() && o.near >= leader.near - 0.1 && o.far <= end.far + 0.1)
            .map(|o| {
                let clearance = match o.body.length {
                    _ if o.body.is_bike => 0.5,
                    l if l > LONG => 1.0,
                    _ => 0.75,
                };
                o.right + clearance
            })
            .fold(f64::NEG_INFINITY, f64::max);
        let place = (widest + half).max(self.offset);
        let centre = leg.oncoming.map_or(leg.width / 2.0, |d| d / 2.0);
        let over_centre = place + half > centre + 0.1;
        let room = leg.oncoming.map_or(leg.width / 2.0, |d| d + leg.left_room);
        if place + half > room + 0.2 {
            return None;
        }

        let limit = self.path.node(self.s).limit;
        let fast = (limit * 1.05)
            .max(top)
            .min(self.manners.top_speed_kmh / 3.6)
            .min(self.bend_speed());
        let slow = leader.along.max(end.along).max(0.0);
        let gain = self.power((self.speed + fast) / 2.0, grade.max(0.0));
        if gain < 0.15 || fast < slow + 1.5 {
            return None;
        }
        let distance = end.far + length + 3.0 + 0.3 * slow;
        let time = 0.8 + time_for(distance, (self.speed - slow).max(0.0), gain, fast - slow);
        let way = slow * time + distance;
        if time > 16.0 || way > to_stop - 15.0 || way > SIGHT - 40.0 {
            return None;
        }
        // The tail of a long vehicle comes across in a bend.
        let long = leader.body.length > LONG || end.body.length > LONG;
        let bends = |n: &crate::path::Node| n.bend.abs() > 0.008;
        if long && self.path.ahead(self.s, self.s + way).iter().any(bends) {
            return None;
        }
        // No junction in between, and only where the line allows it.
        let until = self.s + way;
        let crosses =
            |l: &crate::path::Leg| l.kind == LaneKind::Connector || l.control != LaneControl::Free;
        if self
            .path
            .legs
            .iter()
            .any(|l| l.end > self.s && l.start < until && crosses(l))
        {
            return None;
        }
        if over_centre && !parked && !self.path.ahead(self.s, until).iter().all(|n| n.passing) {
            return None;
        }
        let (low, high) = (place - half - 0.3, place + half + 0.3);
        let busy = seen.iter().any(|o| {
            if !o.within(low, high) || o.body.who == leader.body.who {
                return false;
            }
            if o.comes() {
                return o.near > -length && o.near < way - o.along * time + 30.0 + 1.5 * fast;
            }
            if o.near > 0.0 {
                return o.near < distance + 10.0;
            }
            // Somebody already overtakes from behind.
            o.far > -8.0 - 4.0 * (o.along - self.speed).max(0.0)
        });
        let followed = seen
            .iter()
            .any(|o| o.body.overtakes && o.near < 0.0 && o.near > -40.0 && !o.comes());
        if busy || over_centre && followed {
            return None;
        }
        Some(Pass {
            last: end.body.who,
            place,
            over_centre,
            abandoned: false,
        })
    }

    /// Where two lanes become one, whoever is nearer to that goes first, and the
    /// other one leaves room behind them.
    fn zip(&self, bodies: &[Body]) -> Option<f64> {
        let me = bodies.iter().find(|b| b.who == Who::Vehicle(self.id))?;
        let (lane, left) = me.merge?;
        let first = bodies.iter().filter_map(|o| {
            let (theirs, ahead) = o.merge?;
            let sooner = (ahead, o.who) < (left, me.who);
            (theirs == lane && o.who != me.who && sooner)
                .then(|| (left - ahead - o.length, o.velocity.length()))
        });
        let (gap, speed) = first.min_by(|a, b| a.0.total_cmp(&b.0))?;
        // There is time to fall back gently.
        let hard = if left > 25.0 { 1.8 } else { 3.5 };
        Some(self.follow(gap, speed, 0.7 * self.headway).max(-hard))
    }

    fn must_wait(&self, bodies: &[Body], graph: &Graph, lane: u32) -> bool {
        let me = bodies.iter().find(|b| b.who == Who::Vehicle(self.id));
        let mine = me.and_then(|b| b.approaches.iter().find(|a| a.lanes.contains(&lane)));
        let Some(mine) = mine else {
            return false;
        };
        // The longer the wait, the smaller the gap that will do.
        let spare = (1.2 - 0.04 * self.waited.max(0.0)).max(0.2);
        let blocks = |o: &Body, a: &Approach, other: u32| {
            let Some(c) =
                graph.crossing((lane, self.kind.length_m > LONG), (other, o.length > LONG))
            else {
                return false;
            };
            if a.entry + c.other[1] + o.length < 0.0 {
                return false;
            }
            let reach = mine.seconds(c.mine[0])[0];
            let gone = a.seconds(c.other[1] + o.length)[1];
            if gone < reach {
                return false;
            }
            if a.entry < a.speed * a.speed / 9.0 {
                // They are inside already, or cannot stop any more.
                return true;
            }
            let first = (a.rank, -a.entry, o.who) > (mine.rank, -mine.entry, Who::Vehicle(self.id));
            let clear = mine.seconds(c.mine[1] + self.kind.length_m)[1];
            let mut needed = clear + spare;
            if self.waited > 20.0 {
                // Pushes in: the others still have the room to brake for it.
                needed = needed.min(3.2);
            }
            !a.held && first && a.seconds(c.other[0])[0] < needed
        };
        bodies.iter().any(|o| {
            o.approaches.iter().any(|a| {
                a.junction == mine.junction
                    && o.who != Who::Vehicle(self.id)
                    && a.lanes.iter().any(|&other| blocks(o, a, other))
            })
        })
    }
}
