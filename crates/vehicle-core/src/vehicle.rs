use crate::params::{Axle, VehicleParams};
use crate::powertrain::{Gear, Powertrain, ShiftMode, Situation};
use crate::tire::{Slip, Tire};
use crate::{GRAVITY, WHEELS};
use glam::{Quat, Vec3};

const AIR_DENSITY: f32 = 1.2;
/// Wheel spin needs much smaller steps than the body.
const SUBSTEPS: usize = 8;
/// Rays start this far above the highest wheel position, so ground that is a
/// little too high is still found.
const RAY_MARGIN: f32 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChassisState {
    /// Centre of mass.
    pub position: Vec3,
    pub orientation: Quat,
    pub velocity: Vec3,
    pub angular_velocity: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct WheelRay {
    pub from: Vec3,
    /// Unit vector.
    pub direction: Vec3,
    pub length: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct WheelContact {
    pub point: Vec3,
    pub normal: Vec3,
    /// Distance from the start of the ray.
    pub distance: f32,
    /// 1.0 is dry asphalt.
    pub grip: f32,
}

/// Smooth controls. Steering runs from -1 (left) to 1 (right).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    pub steer: f32,
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: f32,
    pub shift_up: bool,
    pub shift_down: bool,
}

/// To be applied at the centre of mass for one step. Gravity is not included.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepOutput {
    pub force: Vec3,
    pub torque: Vec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelState {
    /// 0 is fully extended, in metres.
    pub compression: f32,
    pub load: f32,
    /// Rolling speed in rad/s, positive forward.
    pub speed: f32,
    /// Rolled angle, for drawing.
    pub angle: f32,
    /// Steering angle in radians, positive to the right.
    pub steer: f32,
    pub grounded: bool,
    /// Force along the wheel and to its right.
    pub force: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct Telemetry {
    /// Forward speed in m/s, negative when reversing.
    pub speed: f32,
    pub rpm: f32,
    pub gear: Gear,
    pub mode: ShiftMode,
    pub fuel_l: f32,
}

pub struct Vehicle {
    params: VehicleParams,
    powertrain: Powertrain,
    wheels: [WheelState; WHEELS],
    tires: [Tire; WHEELS],
    forward_speed: f32,
    acceleration: f32,
    pub(crate) fuel_l: f64,
    /// The key: off while nobody drives.
    pub ignition: bool,
}

impl Vehicle {
    pub fn new(params: VehicleParams) -> Self {
        Self {
            powertrain: Powertrain::new(&params.engine),
            wheels: Default::default(),
            tires: Default::default(),
            forward_speed: 0.0,
            acceleration: 0.0,
            fuel_l: f64::from(params.fuel.start_l),
            ignition: true,
            params,
        }
    }

    /// Other parts on the same car; speed, fuel and gear stay.
    pub fn refit(&mut self, params: VehicleParams) {
        self.params = params;
    }

    pub fn params(&self) -> &VehicleParams {
        &self.params
    }

    pub fn wheels(&self) -> &[WheelState; WHEELS] {
        &self.wheels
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

    /// Forgets all motion. Call after placing the car somewhere else.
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

    /// Height of the centre of mass above flat ground at rest.
    pub fn ride_height(&self) -> f32 {
        let g = &self.params.geometry;
        let s = &self.params.suspension;
        let rear_share = g.front_axle_m / g.wheelbase();
        let weight = self.params.body.mass_kg * GRAVITY / 2.0;
        let front = weight * (1.0 - rear_share) / s.front.spring;
        let rear = weight * rear_share / s.rear.spring;
        g.wheel_radius_m - g.hub_top_m + s.travel_m - (front + rear) / 2.0
    }

    /// Wheel centre at full compression, in body axes.
    fn hub_top(&self, wheel: usize) -> Vec3 {
        let g = &self.params.geometry;
        let x = if wheel.is_multiple_of(2) { -0.5 } else { 0.5 } * g.track_m;
        let z = if wheel < 2 {
            -g.front_axle_m
        } else {
            g.rear_axle_m
        };
        Vec3::new(x, g.hub_top_m, z)
    }

    /// Current wheel centre in body axes, for drawing.
    pub fn hub(&self, wheel: usize) -> Vec3 {
        let drop = self.params.suspension.travel_m - self.wheels[wheel].compression;
        self.hub_top(wheel) - Vec3::Y * drop
    }

    pub fn wheel_rays(&self, chassis: &ChassisState) -> [WheelRay; WHEELS] {
        let down = chassis.orientation * Vec3::NEG_Y;
        std::array::from_fn(|i| WheelRay {
            from: chassis.position + chassis.orientation * self.hub_top(i) - down * RAY_MARGIN,
            direction: down,
            length: RAY_MARGIN
                + self.params.suspension.travel_m
                + self.params.geometry.wheel_radius_m,
        })
    }

    fn axle(&self, wheel: usize) -> Axle {
        if wheel < 2 {
            self.params.suspension.front
        } else {
            self.params.suspension.rear
        }
    }

    /// Inner wheel turns more than the outer one, so both roll around one centre.
    fn steer_angles(&self, steer: f32) -> [f32; 2] {
        let angle = steer.clamp(-1.0, 1.0) * self.max_steer();
        if angle.abs() < 1e-4 {
            return [angle; 2];
        }
        let g = &self.params.geometry;
        let radius = g.wheelbase() / angle.tan();
        let half = g.track_m / 2.0;
        [radius + half, radius - half].map(|r| (g.wheelbase() / r).atan())
    }

    /// Advances wheels, engine and gearbox by one fixed step.
    pub fn step(
        &mut self,
        dt: f32,
        chassis: &ChassisState,
        contacts: &[Option<WheelContact>; WHEELS],
        controls: &Controls,
    ) -> StepOutput {
        let q = chassis.orientation;
        let (right, up, forward) = (q * Vec3::X, q * Vec3::Y, q * Vec3::NEG_Z);
        let p = &self.params;
        let radius = p.geometry.wheel_radius_m;

        let speed = chassis.velocity.dot(forward);
        let change = (speed - self.forward_speed) / dt;
        self.acceleration += (change.clamp(-15.0, 15.0) - self.acceleration) * (dt / 0.25);
        self.forward_speed = speed;

        let wheel_speed = speed / radius;
        if controls.shift_up {
            self.powertrain.shift_up(&p.gearbox, &p.engine, wheel_speed);
        }
        if controls.shift_down {
            self.powertrain
                .shift_down(&p.gearbox, &p.engine, wheel_speed);
        }
        self.powertrain.update(
            &p.gearbox,
            &p.engine,
            Situation {
                throttle: controls.throttle,
                brake: controls.brake,
                speed,
                acceleration: self.acceleration,
                mass: p.body.mass_kg,
                wheel_radius: radius,
            },
            dt,
        );

        let point_velocity =
            |at: Vec3| chassis.velocity + chassis.angular_velocity.cross(at - chassis.position);
        self.update_suspension(contacts, up, point_velocity);

        let [steer_left, steer_right] = self.steer_angles(controls.steer);
        for (i, w) in self.wheels.iter_mut().enumerate() {
            w.steer = [steer_left, steer_right, 0.0, 0.0][i];
            w.force = [0.0; 2];
        }

        // Rolling axes of each wheel on its ground plane.
        let axes: [Option<(Vec3, Vec3, f32, f32)>; WHEELS] = std::array::from_fn(|i| {
            let c = contacts[i].filter(|_| self.wheels[i].grounded)?;
            let (sin, cos) = self.wheels[i].steer.sin_cos();
            let heading = forward * cos + right * sin;
            let along = (heading - c.normal * heading.dot(c.normal)).normalize();
            let across = along.cross(c.normal);
            let v = point_velocity(c.point);
            Some((along, across, v.dot(along), v.dot(across)))
        });

        self.powertrain.running = self.ignition && self.fuel_l > 0.0;
        self.spin_wheels(dt, contacts, &axes, controls);
        let fuel = &self.params.fuel;
        let kwh = std::mem::take(&mut self.powertrain.work) / 3.6e6;
        let litres = kwh * f64::from(fuel.grams_per_kwh / 1000.0 / fuel.density_kg_per_l);
        self.fuel_l = (self.fuel_l - litres).max(0.0);

        let mut out = StepOutput::default();
        for i in 0..WHEELS {
            let (Some(c), Some((along, across, ..))) = (contacts[i], axes[i]) else {
                continue;
            };
            let w = &self.wheels[i];
            let force = c.normal * w.load + along * w.force[0] + across * w.force[1];
            out.force += force;
            out.torque += (c.point - chassis.position).cross(force);
        }
        let v = chassis.velocity;
        out.force -= v * v.length() * 0.5 * AIR_DENSITY * self.params.body.drag_area_m2;
        out
    }

    fn update_suspension(
        &mut self,
        contacts: &[Option<WheelContact>; WHEELS],
        up: Vec3,
        point_velocity: impl Fn(Vec3) -> Vec3,
    ) {
        let travel = self.params.suspension.travel_m;
        let reach = RAY_MARGIN + travel + self.params.geometry.wheel_radius_m;
        for i in 0..WHEELS {
            let axle = self.axle(i);
            let w = &mut self.wheels[i];
            // A slope steeper than about 70 degrees is a wall, not a road.
            let contact = contacts[i].filter(|c| c.normal.dot(up) > 0.35);
            let Some(c) = contact else {
                w.grounded = false;
                w.load = 0.0;
                w.compression = (w.compression - 0.01).max(0.0);
                continue;
            };
            let raw = reach - c.distance;
            w.grounded = raw > 0.0;
            w.compression = raw.clamp(0.0, travel);
            let closing = -point_velocity(c.point).dot(c.normal) / c.normal.dot(up);
            let damping = if closing > 0.0 {
                axle.bump
            } else {
                axle.rebound
            };
            // Rubber stop over the last fifth of the travel.
            let squash = (raw - 0.8 * travel).max(0.0);
            let stop = 6.0 * axle.spring * squash + 40.0 * axle.spring * squash * squash;
            w.load = axle.spring * raw.max(0.0) + stop + damping * closing;
        }
        for (left, right) in [(0, 1), (2, 3)] {
            let roll = self.wheels[left].compression - self.wheels[right].compression;
            let transfer = self.axle(left).anti_roll * roll;
            self.wheels[left].load += transfer;
            self.wheels[right].load -= transfer;
        }
        for w in &mut self.wheels {
            w.load = if w.grounded { w.load.max(0.0) } else { 0.0 };
        }
    }

    fn spin_wheels(
        &mut self,
        dt: f32,
        contacts: &[Option<WheelContact>; WHEELS],
        axes: &[Option<(Vec3, Vec3, f32, f32)>; WHEELS],
        controls: &Controls,
    ) {
        let p = &self.params;
        let radius = p.geometry.wheel_radius_m;
        let inertia = p.tires.wheel_inertia;
        let nominal = p.body.mass_kg * GRAVITY / WHEELS as f32;
        let h = dt / SUBSTEPS as f32;
        let share = [
            p.gearbox.front_share / 2.0,
            p.gearbox.front_share / 2.0,
            (1.0 - p.gearbox.front_share) / 2.0,
            (1.0 - p.gearbox.front_share) / 2.0,
        ];
        let front_brake = controls.brake * p.brakes.total_torque_nm * p.brakes.front_share / 2.0;
        let rear_brake =
            controls.brake * p.brakes.total_torque_nm * (1.0 - p.brakes.front_share) / 2.0;
        let parking = controls.handbrake * p.brakes.handbrake_torque_nm / 2.0;

        for _ in 0..SUBSTEPS {
            let mean: f32 = (0..WHEELS).map(|i| self.wheels[i].speed * share[i]).sum();
            let mut throttle = controls.throttle;
            if p.assists.traction_control {
                let spin = (0..WHEELS)
                    .filter(|&i| share[i] > 0.0)
                    .filter_map(|i| axes[i].map(|a| (self.wheels[i].speed * radius - a.2).abs()))
                    .fold(0.0, f32::max);
                let allowed = 0.8 + 0.12 * self.forward_speed.abs();
                throttle *= (1.0 - (spin - allowed) / allowed).clamp(0.1, 1.0);
            }
            let drive = self.powertrain.step(
                &p.gearbox,
                &p.engine,
                throttle,
                mean,
                inertia * WHEELS as f32,
                h,
            );
            for i in 0..WHEELS {
                let w = &mut self.wheels[i];
                let mut force = [0.0; 2];
                let mut brake = if i < 2 { front_brake } else { rear_brake };
                if let (Some(c), Some((_, _, along, across))) = (contacts[i], axes[i]) {
                    let tread = w.speed * radius;
                    force = self.tires[i].step(
                        &p.tires,
                        nominal,
                        w.load,
                        c.grip,
                        Slip {
                            along: tread - along,
                            across: -across,
                            rolling: along,
                        },
                        h,
                    );
                    if p.assists.abs && along.abs() > 2.0 {
                        let lock = 1.0 - tread / along;
                        if lock > 0.12 {
                            brake *= 0.2;
                        }
                    }
                    brake += p.tires.rolling_resistance * w.load * radius;
                } else {
                    self.tires[i].reset();
                }
                if i >= 2 {
                    brake += parking;
                }
                let free = w.speed + (drive * share[i] - force[0] * radius) / inertia * h;
                // Brakes only ever slow the wheel down; they never turn it back.
                let slowdown = brake / inertia * h;
                w.speed = if free.abs() <= slowdown {
                    0.0
                } else {
                    free - slowdown.copysign(free)
                };
                w.angle = (w.angle + w.speed * h) % std::f32::consts::TAU;
                w.force[0] += force[0] / SUBSTEPS as f32;
                w.force[1] += force[1] / SUBSTEPS as f32;
            }
        }
    }
}
