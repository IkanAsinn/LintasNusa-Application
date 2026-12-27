use crate::params::{Axle, BikeParams};
use crate::powertrain::{Gear, Powertrain, ShiftMode, Situation};
use crate::tire::{Slip, Tire};
use crate::vehicle::{AIR_DENSITY, RAY_MARGIN};
use crate::*;
use glam::Vec3;

/// Front and rear.
pub const BIKE_WHEELS: usize = 2;
const FRONT: usize = 0;
const REAR: usize = 1;

const SUBSTEPS: usize = 16;
/// Share of the sideways force that comes from the tilt of the tyre itself.
const CAMBER_SHARE: f32 = 0.9;
/// Share of the grip a rider dares to use for turning.
const TRUST: f32 = 0.85;
/// Below the first speed the handlebar steers, above the second the lean does.
const LEAN_STEERS: [f32; 2] = [2.0, 6.0];
/// Stiffness of the rider's balance in 1/s, on the ground and in the air.
const BALANCE: [f32; 2] = [12.0, 5.0];
/// Steering per angle that the rear wheel slides sideways.
const COUNTERSTEER: f32 = 0.7;
/// Slide angle that is normal in a turn, and how fast the rider turns the nose
/// back into the direction of travel beyond it, in 1/s.
const CALM_SLIDE: f32 = 0.02;
const REALIGN: f32 = 4.0;
/// How firmly the rider holds the line, in 1/s.
const HOLD: f32 = 8.0;
/// Steering against a turn that is faster than wanted, in rad per rad/s.
const STEADY: f32 = 0.1;
/// Force and speed of a rider who walks the bike backwards.
const WALK_FORCE: f32 = 260.0;
const WALK_SPEED: f32 = 0.9;

/// Two wheels in line and a rider who keeps them upright.
///
/// The host's rigid body really leans. The rider leans it to the angle where
/// weight and turning force are in balance, and the front wheel follows from
/// that angle. So in a steady turn the tyres carry the bike by themselves, and
/// the rider only pushes to change the lean.
pub struct Bike {
    params: BikeParams,
    powertrain: Powertrain,
    wheels: [WheelState; BIKE_WHEELS],
    tires: [Tire; BIKE_WHEELS],
    forward_speed: f32,
    acceleration: f32,
    pub(crate) fuel_l: f64,
    /// The key: off while nobody rides.
    pub ignition: bool,
    lean: f32,
    /// Lean the rider is going for, and how fast it changes.
    aim: [f32; 2],
    curvature: f32,
    foot_down: f32,
    /// Smoothed load of each wheel over its load at rest.
    pressed: [f32; BIKE_WHEELS],
    /// Smoothed grip of the ground.
    surface: f32,
    /// Curvature that the front wheel is set for.
    path: f32,
    /// Slide angle of the rear wheel beyond the normal, positive to the right.
    slide: f32,
    /// Slow correction of that curvature towards the wanted line.
    trim: f32,
    /// Torque of the rider in roll and in yaw in the last step.
    pub(crate) help: [f32; 2],
}

/// Rolling direction of a wheel on the ground.
#[derive(Clone, Copy)]
struct Track {
    along: Vec3,
    across: Vec3,
    /// Speed of the contact point along both.
    speed: [f32; 2],
    /// Tangent of the tilt towards `across`.
    camber: f32,
    grip: f32,
}

impl Bike {
    pub fn new(params: BikeParams) -> Self {
        Self {
            powertrain: Powertrain::new(&params.engine),
            wheels: Default::default(),
            tires: Default::default(),
            forward_speed: 0.0,
            acceleration: 0.0,
            fuel_l: f64::from(params.fuel.start_l),
            ignition: true,
            lean: 0.0,
            aim: [0.0; 2],
            curvature: 0.0,
            foot_down: 1.0,
            pressed: [1.0; BIKE_WHEELS],
            surface: 1.0,
            path: 0.0,
            slide: 0.0,
            trim: 0.0,
            help: [0.0; 2],
            params,
        }
    }

    /// Other parts on the same bike; speed, fuel and gear stay.
    pub fn refit(&mut self, params: BikeParams) {
        self.params = params;
    }

    pub fn params(&self) -> &BikeParams {
        &self.params
    }

    /// Front, then rear.
    pub fn wheels(&self) -> &[WheelState; BIKE_WHEELS] {
        &self.wheels
    }

    /// Angle from upright in radians, positive to the right.
    pub fn lean(&self) -> f32 {
        self.lean
    }

    /// 1 while the rider stands with a foot on the ground, 0 while riding.
    pub fn foot_down(&self) -> f32 {
        self.foot_down
    }

    pub fn telemetry(&self) -> Telemetry {
        Telemetry {
            speed: self.forward_speed,
            rpm: self.powertrain.rpm(),
            gear: self.powertrain.gear,
            mode: self.powertrain.mode,
            fuel_l: self.fuel_l as f32,
        }
    }

    pub fn set_mode(&mut self, mode: ShiftMode) {
        self.powertrain.mode = mode;
    }

    /// Fills up by at most this much and returns what went in.
    pub fn refuel(&mut self, litres: f32) -> f32 {
        let room = f64::from(self.params.fuel.tank_l) - self.fuel_l;
        let added = f64::from(litres).clamp(0.0, room.max(0.0));
        self.fuel_l += added;
        added as f32
    }

    /// So much is in the tank, as far as it goes in.
    pub fn set_fuel(&mut self, litres: f32) {
        self.fuel_l = f64::from(litres.clamp(0.0, self.params.fuel.tank_l));
    }

    /// Forgets all motion. Call after placing the bike somewhere else.
    pub fn reset(&mut self) {
        let (mode, fuel, ignition) = (self.powertrain.mode, self.fuel_l, self.ignition);
        *self = Self::new(self.params.clone());
        self.powertrain.mode = mode;
        self.fuel_l = fuel;
        self.ignition = ignition;
    }

    pub fn max_steer(&self) -> f32 {
        self.params.geometry.max_steer_deg.to_radians()
    }

    fn axle(&self, wheel: usize) -> Axle {
        [self.params.suspension.front, self.params.suspension.rear][wheel]
    }

    /// Load of each wheel on flat ground at rest.
    fn rest_loads(&self) -> [f32; BIKE_WHEELS] {
        let g = &self.params.geometry;
        let weight = self.params.body.mass_kg * GRAVITY / g.wheelbase();
        [weight * g.rear_axle_m, weight * g.front_axle_m]
    }

    /// Height of the centre of mass above flat ground at rest.
    pub fn ride_height(&self) -> f32 {
        let g = &self.params.geometry;
        let loads = self.rest_loads();
        let height = |i: usize| {
            let sag = loads[i] / self.axle(i).spring;
            g.wheel_radius_m[i] - g.hub_top_m[i] + self.params.suspension.travel_m[i] - sag
        };
        (height(FRONT) * g.rear_axle_m + height(REAR) * g.front_axle_m) / g.wheelbase()
    }

    /// Wheel centre at full compression, in body axes.
    fn hub_top(&self, wheel: usize) -> Vec3 {
        let g = &self.params.geometry;
        let z = [-g.front_axle_m, g.rear_axle_m][wheel];
        Vec3::new(0.0, g.hub_top_m[wheel], z)
    }

    /// Current wheel centre in body axes, for drawing.
    pub fn hub(&self, wheel: usize) -> Vec3 {
        let drop = self.params.suspension.travel_m[wheel] - self.wheels[wheel].compression;
        self.hub_top(wheel) - Vec3::Y * drop
    }

    fn reach(&self, wheel: usize) -> f32 {
        RAY_MARGIN
            + self.params.suspension.travel_m[wheel]
            + self.params.geometry.wheel_radius_m[wheel]
    }

    pub fn wheel_rays(&self, chassis: &ChassisState) -> [WheelRay; BIKE_WHEELS] {
        let down = chassis.orientation * Vec3::NEG_Y;
        std::array::from_fn(|i| WheelRay {
            from: chassis.position + chassis.orientation * self.hub_top(i) - down * RAY_MARGIN,
            direction: down,
            length: self.reach(i),
        })
    }

    /// Advances rider, wheels, engine and gearbox by one fixed step.
    pub fn step(
        &mut self,
        dt: f32,
        chassis: &ChassisState,
        contacts: &[Option<WheelContact>; BIKE_WHEELS],
        controls: &Controls,
    ) -> StepOutput {
        let controls = &within_range(controls);
        let q = chassis.orientation;
        let (right, up, forward) = (q * Vec3::X, q * Vec3::Y, q * Vec3::NEG_Z);
        let speed = chassis.velocity.dot(forward);
        let change = (speed - self.forward_speed) / dt;
        self.acceleration += (change.clamp(-15.0, 15.0) - self.acceleration) * (dt / 0.25);
        self.forward_speed = speed;
        self.lean = lean_of(right, up, forward);

        let point_velocity =
            |at: Vec3| chassis.velocity + chassis.angular_velocity.cross(at - chassis.position);
        self.update_suspension(contacts, up, point_velocity, dt);
        self.shift(controls, dt);
        let tail = chassis.position - forward * self.params.geometry.rear_axle_m;
        let sideways = forward.cross(Vec3::Y).normalize_or(right);
        let slide = point_velocity(tail).dot(sideways) / speed.abs().max(4.0);
        let turning = -chassis.angular_velocity.y * speed.signum();
        self.ride(controls, contacts, slide, turning, dt);

        let tracks: [Option<Track>; BIKE_WHEELS] = std::array::from_fn(|i| {
            let c = contacts[i].filter(|_| self.wheels[i].grounded)?;
            let (sin, cos) = self.wheels[i].steer.sin_cos();
            let heading = forward * cos + right * sin;
            let along = (heading - c.normal * heading.dot(c.normal)).normalize_or(forward);
            let across = along.cross(c.normal);
            let v = point_velocity(c.point);
            Some(Track {
                along,
                across,
                speed: [v.dot(along), v.dot(across)],
                camber: (up.dot(across) / up.dot(c.normal).max(0.35)).clamp(-2.0, 2.0),
                grip: c.grip,
            })
        });

        self.powertrain.running = self.ignition && self.fuel_l > 0.0;
        self.spin_wheels(dt, &tracks, controls);
        let work = std::mem::take(&mut self.powertrain.work);
        self.fuel_l = (self.fuel_l - self.params.fuel.litres_for(work)).max(0.0);

        let mut out = StepOutput::default();
        // Turning torque of drive and brakes, which push beside the centre of
        // mass while the bike leans.
        let mut aside = 0.0;
        for i in 0..BIKE_WHEELS {
            let (Some(c), Some(t)) = (contacts[i], tracks[i]) else {
                continue;
            };
            let w = &self.wheels[i];
            let force = c.normal * w.load + t.along * w.force[0] + t.across * w.force[1];
            out.force += force;
            out.torque += (c.point - chassis.position).cross(force);
            let offset = sideways * (c.point - chassis.position).dot(sideways);
            aside += offset.cross(t.along * w.force[0]).y;
            if i == REAR && self.powertrain.gear == Gear::Reverse {
                let push = ((WALK_SPEED + speed) / 0.4).clamp(0.0, 1.0);
                out.force -= t.along * WALK_FORCE * push * controls.throttle;
            }
        }
        let v = chassis.velocity;
        out.force -= v * v.length() * 0.5 * AIR_DENSITY * self.params.body.drag_area_m2;
        out.torque += self.balance(chassis, contacts, out.torque, aside);
        out
    }

    fn update_suspension(
        &mut self,
        contacts: &[Option<WheelContact>; BIKE_WHEELS],
        up: Vec3,
        point_velocity: impl Fn(Vec3) -> Vec3,
        dt: f32,
    ) {
        let rest = self.rest_loads();
        for i in 0..BIKE_WHEELS {
            let (axle, travel) = (self.axle(i), self.params.suspension.travel_m[i]);
            let reach = self.reach(i);
            let w = &mut self.wheels[i];
            // A slope steeper than about 70 degrees is a wall, not a road.
            let contact = contacts[i].filter(|c| c.normal.dot(up) > 0.35);
            w.load = 0.0;
            if let Some(c) = contact {
                let raw = reach - c.distance;
                let upright = c.normal.dot(up);
                let closing = -point_velocity(c.point).dot(c.normal) / upright;
                w.grounded = raw > 0.0;
                w.compression = raw.clamp(0.0, travel);
                if w.grounded {
                    // A leaning strut presses on the ground with only a part.
                    w.load = axle.force(travel, raw, closing).max(0.0) * upright;
                }
            } else {
                w.grounded = false;
                w.compression = (w.compression - 0.6 * dt).max(0.0);
            }
            self.pressed[i] += (w.load / rest[i] - self.pressed[i]) * (dt / 0.08).min(1.0);
        }
    }

    fn shift(&mut self, controls: &Controls, dt: f32) {
        let p = &self.params;
        let radius = p.geometry.wheel_radius_m[REAR];
        let wheel_speed = self.forward_speed / radius;
        if controls.shift_up {
            self.powertrain.shift_up(&p.gearbox, &p.engine, wheel_speed);
        }
        let rolling = self.forward_speed.abs() > 1.0;
        let to_reverse = match (self.powertrain.mode, self.powertrain.gear) {
            (ShiftMode::Automatic, _) => true,
            (_, gear) => matches!(gear, Gear::Neutral | Gear::Reverse),
        };
        if controls.shift_down && !(rolling && to_reverse) {
            self.powertrain
                .shift_down(&p.gearbox, &p.engine, wheel_speed);
        }
        self.powertrain.update(
            &p.gearbox,
            &p.engine,
            Situation {
                throttle: controls.throttle,
                brake: controls.brake,
                speed: self.forward_speed,
                acceleration: self.acceleration,
                mass: p.body.mass_kg,
                wheel_radius: radius,
            },
            dt,
        );
    }

    /// Largest lean the rider dares on this ground.
    fn lean_limit(&self) -> f32 {
        let grip = self.params.tires.grip * self.surface;
        let limit = self.params.rider.max_lean_deg.to_radians();
        limit.min((TRUST * grip).atan())
    }

    /// Turns the wish for a curve into a lean, and the lean into steering.
    fn ride(
        &mut self,
        controls: &Controls,
        contacts: &[Option<WheelContact>; BIKE_WHEELS],
        slide: f32,
        turning: f32,
        dt: f32,
    ) {
        let grounded = self.wheels.map(|w| w.grounded);
        for (c, _) in contacts.iter().zip(grounded).filter(|(_, g)| *g) {
            let grip = c.map_or(1.0, |c| c.grip);
            self.surface += (grip - self.surface) * (dt / 0.3).min(1.0);
        }
        let wheelbase = self.params.geometry.wheelbase();
        let square = self.forward_speed * self.forward_speed;
        let limit = self.lean_limit();
        let steer = controls.steer * self.max_steer();
        // The tightest curve that still balances at this speed.
        let tightest = GRAVITY * limit.tan() / square.max(0.01);
        let wish = (steer.tan() / wheelbase).clamp(-tightest, tightest);
        self.curvature += (wish - self.curvature) * (dt / 0.12).min(1.0);
        let goal = if grounded == [false; 2] {
            0.0
        } else {
            (square * self.curvature / GRAVITY)
                .atan()
                .clamp(-limit, limit)
        };

        // Move the aim like a damped spring with a top speed.
        let rider = self.params.rider;
        let [aim, rate] = &mut self.aim;
        let k = rider.eagerness;
        let top = rider.lean_rate_deg.to_radians();
        *rate = (*rate + k * k * (goal - *aim) * dt) / (1.0 + 2.0 * k * dt);
        *rate = rate.clamp(-top, top);
        *aim += *rate * dt;

        let [slow, fast] = LEAN_STEERS;
        let blend = ((self.forward_speed.abs() - slow) / (fast - slow)).clamp(0.0, 1.0);
        let balanced = GRAVITY * self.lean.clamp(-1.0, 1.0).tan() / square.max(slow * slow);
        let curvature = self.curvature + (balanced - self.curvature) * blend;
        self.path = curvature;
        if grounded == [true; 2] && blend > 0.0 {
            let real = turning / self.forward_speed.abs().max(slow);
            self.trim += (curvature - real) * (dt / 0.5) * blend;
        }
        let most = 0.25 * curvature.abs();
        self.trim = self.trim.clamp(-most, most);
        let curvature = curvature + self.trim;
        let most = self.max_steer();
        // A tilted steering axis turns the contact patch by a little less.
        let steer = (wheelbase * curvature / self.lean.cos().max(0.5)).atan();
        // Steer into a slide of the rear wheel.
        self.slide = (slide - slide.clamp(-CALM_SLIDE, CALM_SLIDE)) * blend;
        let haste = (self.path * self.forward_speed.abs() - turning) * blend;
        let steer = steer
            + COUNTERSTEER * self.slide * self.forward_speed.signum()
            + STEADY * haste.clamp(-1.0, 1.0);
        self.wheels[FRONT].steer = steer.clamp(-most, most);

        let standing = 1.0 - (self.forward_speed.abs() - 0.8) / 1.2;
        let step = dt / 0.3;
        self.foot_down += (standing.clamp(0.0, 1.0) - self.foot_down).clamp(-step, step);
    }

    fn spin_wheels(&mut self, dt: f32, tracks: &[Option<Track>; BIKE_WHEELS], controls: &Controls) {
        let p = &self.params;
        let inertia = p.tires.wheel_inertia;
        let nominal = p.body.mass_kg * GRAVITY / BIKE_WHEELS as f32;
        let h = dt / SUBSTEPS as f32;

        // While leaning, less of the grip is left for the brakes.
        let used = self.lean.tan() / (p.tires.grip * self.surface).max(0.05);
        let room = (1.0 - used * used).max(0.04).sqrt();
        let total = controls.brake * p.brakes.total_torque_nm;
        let parking = controls.handbrake * p.brakes.handbrake_torque_nm;
        // Ease off before a wheel leaves the ground for long.
        let stoppie = (self.pressed[REAR] / 0.2).clamp(0.25, 1.0);
        let wheelie = (self.pressed[FRONT] / 0.25).clamp(0.05, 1.0);
        // Without ABS the rider may lock a wheel, but not while leaning.
        let edge = if p.assists.abs {
            0.95
        } else {
            1.3 - 0.45 * (self.lean.abs() / 0.15).min(1.0)
        };
        let wanted = [
            total * p.brakes.front_share * stoppie,
            total * (1.0 - p.brakes.front_share) + parking,
        ];
        let grip = p.tires.grip * self.surface;
        let brakes: [f32; BIKE_WHEELS] = std::array::from_fn(|i| {
            if self.forward_speed.abs() < 2.0 {
                return wanted[i];
            }
            let load = self.wheels[i].load.max(0.1 * nominal);
            wanted[i].min(edge * room * room * grip * load * p.geometry.wheel_radius_m[i])
        });
        // The rider opens the throttle only as far as the rear tyre can take it.
        let radius = p.geometry.wheel_radius_m[REAR];
        let grip = grip * self.wheels[REAR].load.max(0.2 * nominal);
        let ratio = self.powertrain.ratio(&p.gearbox) * p.gearbox.efficiency;
        let strongest = p.engine.torque_at(self.powertrain.rpm()) * ratio / radius;
        let bearable = (TRUST * grip * room / strongest.max(1.0)).min(1.0);
        let mut push = (controls.throttle * wheelie).min(bearable);
        if self.powertrain.gear == Gear::Reverse {
            push = 0.0;
        }
        for w in &mut self.wheels {
            w.force = [0.0; 2];
        }

        for _ in 0..SUBSTEPS {
            let rear = self.wheels[REAR].speed;
            let mut throttle = push;
            if let (true, Some(t)) = (p.assists.traction_control, tracks[REAR]) {
                let spin = (rear * p.geometry.wheel_radius_m[REAR] - t.speed[0]).abs();
                let allowed = 0.6 + 0.08 * self.forward_speed.abs();
                throttle *= (1.0 - (spin - allowed) / allowed).clamp(0.1, 1.0);
            }
            let drive = self
                .powertrain
                .step(&p.gearbox, &p.engine, throttle, rear, inertia, h);
            for i in 0..BIKE_WHEELS {
                let radius = p.geometry.wheel_radius_m[i];
                let w = &mut self.wheels[i];
                let mut force = [0.0; 2];
                let mut brake = brakes[i];
                if let Some(t) = tracks[i] {
                    let tread = w.speed * radius;
                    let [along, across] = t.speed;
                    // A tilted tyre pulls to its side without any slip.
                    let thrust = CAMBER_SHARE * t.camber / p.tires.cornering_stiffness;
                    force = self.tires[i].step(
                        &p.tires,
                        nominal,
                        w.load,
                        t.grip,
                        Slip {
                            along: tread - along,
                            across: along.abs() * thrust - across,
                            rolling: along,
                        },
                        h,
                    );
                    if along.abs() > 2.0 {
                        let lock = 1.0 - tread / along;
                        // Without ABS the rider lets go a little, and later.
                        if p.assists.abs && lock > 0.12 {
                            brake *= 0.2;
                        } else if lock > 0.35 {
                            brake *= 0.45;
                        }
                    }
                    brake += p.tires.rolling_resistance * w.load * radius;
                } else {
                    self.tires[i].reset();
                }
                let torque = if i == REAR { drive } else { 0.0 };
                w.spin(torque - force[0] * radius, brake, inertia, h);
                w.force[0] += force[0] / SUBSTEPS as f32;
                w.force[1] += force[1] / SUBSTEPS as f32;
            }
        }
    }

    /// Torque of the rider, on top of what the tyres do.
    fn balance(
        &mut self,
        chassis: &ChassisState,
        contacts: &[Option<WheelContact>; BIKE_WHEELS],
        tires: Vec3,
        aside: f32,
    ) -> Vec3 {
        let q = chassis.orientation;
        let (right, forward) = (q * Vec3::X, q * Vec3::NEG_Z);
        let body = &self.params.body;
        let spin = chassis.angular_velocity;
        let grounded = self.wheels.map(|w| w.grounded);

        // Roll. On a slope a part of the turn itself shows up as roll.
        let rolling = spin.dot(forward) - spin.y * forward.y;
        let stiffness = BALANCE[usize::from(grounded == [false; 2])];
        let [aim, rate] = self.aim;
        let wanted = stiffness * stiffness * (aim - self.lean) + 2.0 * stiffness * (rate - rolling);
        let most = 2.5 * body.mass_kg * GRAVITY * self.ride_height();
        let roll = (body.inertia.roll * wanted - tires.dot(forward)).clamp(-most, most);

        // Yaw: hold the line through the handlebar.
        let mut yaw = 0.0;
        if grounded != [false; 2] {
            let moving = (self.forward_speed.abs() / 2.0).min(1.0);
            let back = REALIGN * self.slide * self.forward_speed.signum();
            let drift = -self.path * self.forward_speed - back - spin.y;
            let most = 0.4 * body.mass_kg * GRAVITY;
            yaw = moving * (body.inertia.yaw * HOLD * drift - aside).clamp(-most, most);
        }
        self.help = [roll, yaw];

        // Pitch, only with a wheel in the air: come down softly.
        let nose = |along: Vec3| (forward - along).dot(q * Vec3::Y);
        let (error, soft) = match (grounded, contacts) {
            ([true, true], _) => (0.0, 0.0),
            ([false, false], _) => {
                let v = chassis.velocity;
                let flying = if v.length() > 5.0 {
                    v.normalize()
                } else {
                    forward
                };
                (nose(flying), 3.0)
            }
            ([true, false], [Some(c), _]) | ([false, true], [_, Some(c)]) => {
                (forward.dot(c.normal), 4.0)
            }
            _ => (0.0, 0.0),
        };
        let nod = -soft * soft * error.clamp(-0.5, 0.5) - 2.0 * soft * spin.dot(right);
        forward * roll + Vec3::Y * yaw + right * body.inertia.pitch * nod
    }
}

/// Lean of a body from upright, positive to the right.
fn lean_of(right: Vec3, up: Vec3, forward: Vec3) -> f32 {
    let level = forward.cross(Vec3::Y).normalize_or(right);
    up.dot(level).atan2(up.dot(level.cross(forward)))
}

/// A broken controller must not break the ride.
fn within_range(c: &Controls) -> Controls {
    let fix = |value: f32, low: f32| {
        if value.is_finite() {
            value.clamp(low, 1.0)
        } else {
            0.0
        }
    };
    Controls {
        steer: fix(c.steer, -1.0),
        throttle: fix(c.throttle, 0.0),
        brake: fix(c.brake, 0.0),
        handbrake: fix(c.handbrake, 0.0),
        ..*c
    }
}
