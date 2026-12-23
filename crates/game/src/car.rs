//! The player's car: a Jolt rigid body driven by `vehicle-core`.

use crate::car_model::{CarModel, Lights};
use crate::convert::*;
use crate::custom::Look;
use crate::streamer::{GROUND_LAYER, OBSTACLE_LAYER, Streamer};
use geo::WorldPos;
use glam::{DVec2, Mat3, Quat, Vec3};
use godot::classes::physics_server_3d::{BodyMode, BodyParameter, BodyState};
use godot::classes::{PhysicsRayQueryParameters3D, PhysicsServer3D, World3D};
use godot::prelude::*;
use map_format::station_flags;
use vehicle_core::*;

pub const CAR_LAYER: u32 = 2;

/// Pose at one physics step, in world coordinates. Drawing blends two of them,
/// so a shift of the origin between the two cannot be seen.
#[derive(Clone, Copy)]
pub struct Pose {
    pub position: WorldPos,
    pub orientation: Quat,
    hubs: [Vec3; WHEELS],
    steer: [f32; WHEELS],
    angle: [f32; WHEELS],
    steering_wheel: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Senses {
    /// Share of the grip in use; the tyres squeal from about 0.8.
    pub sliding: f32,
    /// Mean speed of the suspension in m/s.
    pub shaking: f32,
    pub throttle: f32,
}

pub struct Car {
    pub vehicle: Vehicle,
    body: Rid,
    shape: Rid,
    ray: Gd<PhysicsRayQueryParameters3D>,
    model: CarModel,
    brake: f32,
    compression: [f32; WHEELS],
    senses: Senses,
    before: Pose,
    now: Pose,
    pub grounded_wheels: usize,
    /// While nobody drives, the car stands still like a building.
    left: Option<ChassisState>,
    /// Motion to go on with after a photo.
    frozen: Option<ChassisState>,
    /// As it leaves the factory.
    stock: VehicleParams,
    pub look: Look,
}

impl Car {
    pub fn new(params: VehicleParams, parent: &mut Gd<Node3D>) -> Self {
        let model = CarModel::new();
        parent.add_child(&model.root);

        let mut server = PhysicsServer3D::singleton();
        let shape = server.box_shape_create();
        let [w, h, l] = params.body.box_size_m;
        server.shape_set_data(shape, &(Vector3::new(w, h, l) / 2.0).to_variant());
        let body = server.body_create();
        server.body_set_mode(body, BodyMode::RIGID);
        let [x, y, z] = params.body.box_center_m;
        let offset = Transform3D::new(Basis::IDENTITY, Vector3::new(x, y, z));
        server
            .body_add_shape_ex(body, shape)
            .transform(offset)
            .done();
        server.body_set_collision_layer(body, CAR_LAYER);
        server.body_set_collision_mask(body, GROUND_LAYER | OBSTACLE_LAYER);
        let inertia = to_godot(params.body.inertia.diagonal());
        for (param, value) in [
            (BodyParameter::MASS, params.body.mass_kg.to_variant()),
            (BodyParameter::INERTIA, inertia.to_variant()),
            (BodyParameter::CENTER_OF_MASS, Vector3::ZERO.to_variant()),
            (BodyParameter::FRICTION, 0.3.to_variant()),
            (BodyParameter::BOUNCE, 0.0.to_variant()),
        ] {
            server.body_set_param(body, param, &value);
        }
        server.body_set_state(body, BodyState::CAN_SLEEP, &false.to_variant());
        server.body_set_omit_force_integration(body, false);

        let mut ray = PhysicsRayQueryParameters3D::new_gd();
        ray.set_collision_mask(GROUND_LAYER | OBSTACLE_LAYER);
        let pose = Pose {
            position: WorldPos::default(),
            orientation: Quat::IDENTITY,
            hubs: Default::default(),
            steer: [0.0; WHEELS],
            angle: [0.0; WHEELS],
            steering_wheel: 0.0,
        };
        Self {
            frozen: None,
            stock: params.clone(),
            look: Look::stock(),
            vehicle: Vehicle::new(params),
            body,
            shape,
            ray,
            model,
            brake: 0.0,
            compression: [0.0; WHEELS],
            senses: Senses::default(),
            before: pose,
            now: pose,
            grounded_wheels: 0,
            left: None,
        }
    }

    pub fn set_look(&mut self, look: Look) {
        self.look = look;
        self.vehicle.refit(look.tuned(&self.stock));
        self.model.set_look(&look);
    }

    /// Lamps and toys that move by themselves.
    pub fn animate(&mut self, dt: f32, head: bool, night: f32) {
        self.model.animate(dt, head && self.vehicle.ignition, night);
    }

    /// Adds the car to the simulation. Until then it only exists as a model.
    pub fn enter(&mut self, world: &Gd<World3D>) {
        PhysicsServer3D::singleton().body_set_space(self.body, world.get_space());
    }

    /// Puts the car on a road point, at rest and in line with the slope.
    pub fn place(&mut self, road: WorldPos, forward: Vec3, normal: Vec3, origin: DVec2) {
        let forward = (forward - normal * forward.dot(normal)).normalize();
        let right = forward.cross(normal);
        let orientation = Quat::from_mat3(&Mat3::from_cols(right, normal, -forward));
        let lift = normal * (self.vehicle.ride_height() + 0.03);
        let position = WorldPos::new(
            road.east + f64::from(lift.x),
            road.north - f64::from(lift.z),
            road.up + f64::from(lift.y),
        );
        self.vehicle.reset();
        let state = ChassisState {
            position: position.to_local(origin),
            orientation,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
        };
        self.write(&state);
        self.record(&state, origin, 0.0);
        self.before = self.now;
    }

    fn write(&mut self, s: &ChassisState) {
        let mut server = PhysicsServer3D::singleton();
        let at = Transform3D::new(
            Basis::from_quaternion(quat_to_godot(s.orientation)),
            to_godot(s.position),
        );
        server.body_set_state(self.body, BodyState::TRANSFORM, &at.to_variant());
        server.body_set_state(
            self.body,
            BodyState::LINEAR_VELOCITY,
            &to_godot(s.velocity).to_variant(),
        );
        server.body_set_state(
            self.body,
            BodyState::ANGULAR_VELOCITY,
            &to_godot(s.angular_velocity).to_variant(),
        );
    }

    /// The driver gets out, or in again.
    pub fn leave(&mut self, out: bool) {
        let state = ChassisState {
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            ..self.state()
        };
        let mode = if out {
            BodyMode::STATIC
        } else {
            BodyMode::RIGID
        };
        PhysicsServer3D::singleton().body_set_mode(self.body, mode);
        self.left = out.then_some(state);
        self.write(&state);
        self.vehicle.ignition = !out;
        self.brake = 0.0;
        self.before = self.now;
    }

    /// Holds the car in the middle of its motion, and lets it go on.
    pub fn become_shape(&self) {
        self.model.become_shape();
    }

    pub fn freeze(&mut self, still: bool) {
        if self.left.is_some() {
            return;
        }
        if still {
            let state = self.state();
            self.frozen = Some(state);
            self.before = self.now;
            PhysicsServer3D::singleton().body_set_mode(self.body, BodyMode::STATIC);
        } else if let Some(state) = self.frozen.take() {
            PhysicsServer3D::singleton().body_set_mode(self.body, BodyMode::RIGID);
            self.write(&state);
        }
    }

    /// Point beside the car in world coordinates; right, up, back.
    pub fn beside(&self, offset: Vec3) -> WorldPos {
        let p = self.now.orientation * offset;
        let at = self.now.position;
        WorldPos::new(
            at.east + f64::from(p.x),
            at.north - f64::from(p.z),
            at.up + f64::from(p.y),
        )
    }

    pub fn state(&self) -> ChassisState {
        if let Some(state) = self.left {
            return state;
        }
        let direct = PhysicsServer3D::singleton()
            .body_get_direct_state(self.body)
            .expect("car body is in the world");
        let at = direct.get_transform();
        ChassisState {
            position: to_glam(at.origin),
            orientation: quat_to_glam(at.basis.get_quaternion()),
            velocity: to_glam(direct.get_linear_velocity()),
            angular_velocity: to_glam(direct.get_angular_velocity()),
        }
    }

    /// Follows a move of the floating origin. Velocity, spin and suspension are
    /// not touched.
    pub fn shift(&mut self, by: Vec3) {
        let mut state = self.state();
        state.position += by;
        if let Some(left) = &mut self.left {
            left.position += by;
        }
        let at = Transform3D::new(
            Basis::from_quaternion(quat_to_godot(state.orientation)),
            to_godot(state.position),
        );
        PhysicsServer3D::singleton().body_set_state(
            self.body,
            BodyState::TRANSFORM,
            &at.to_variant(),
        );
    }

    /// One physics step: cast the wheel rays, run the car, push the body.
    /// `grip` is 1 on dry asphalt.
    pub fn step(
        &mut self,
        world: &Gd<World3D>,
        controls: &Controls,
        origin: DVec2,
        grip: f32,
        dt: f32,
    ) {
        let state = self.state();
        let mut space = world.get_direct_space_state().expect("world has a space");
        let rays = self.vehicle.wheel_rays(&state);
        let contacts: [Option<WheelContact>; WHEELS] = std::array::from_fn(|i| {
            let ray = &rays[i];
            self.ray.set_from(to_godot(ray.from));
            self.ray
                .set_to(to_godot(ray.from + ray.direction * ray.length));
            let hit = space.intersect_ray(&self.ray);
            let point: Vector3 = hit.get("position")?.try_to().ok()?;
            let normal: Vector3 = hit.get("normal")?.try_to().ok()?;
            Some(WheelContact {
                point: to_glam(point),
                normal: to_glam(normal),
                distance: (to_glam(point) - ray.from).dot(ray.direction),
                grip,
            })
        });
        self.grounded_wheels = contacts.iter().flatten().count();
        let out = self.vehicle.step(dt, &state, &contacts, controls);
        let mut server = PhysicsServer3D::singleton();
        server.body_apply_central_force(self.body, to_godot(out.force));
        server.body_apply_torque(self.body, to_godot(out.torque));
        self.brake = controls.brake;
        self.feel(controls.throttle, grip, dt);
        self.before = self.now;
        self.record(&state, origin, controls.steer);
    }

    fn record(&mut self, state: &ChassisState, origin: DVec2, steering_wheel: f32) {
        let wheels = self.vehicle.wheels();
        self.now = Pose {
            position: WorldPos::from_local(state.position, origin),
            orientation: state.orientation,
            hubs: std::array::from_fn(|i| self.vehicle.hub(i)),
            steer: wheels.map(|w| w.steer),
            angle: wheels.map(|w| w.angle),
            steering_wheel,
        };
    }

    pub fn pose(&self) -> &Pose {
        &self.now
    }

    /// Pose between the last two steps, for the frame being drawn.
    pub fn blended(&self, t: f32) -> (WorldPos, Quat) {
        let (a, b) = (&self.before, &self.now);
        let mix = |x: f64, y: f64| x + (y - x) * f64::from(t);
        (
            WorldPos::new(
                mix(a.position.east, b.position.east),
                mix(a.position.north, b.position.north),
                mix(a.position.up, b.position.up),
            ),
            a.orientation.slerp(b.orientation, t),
        )
    }

    pub fn draw(&mut self, t: f32, origin: DVec2) {
        let (position, orientation) = self.blended(t);
        self.model.root.set_transform(Transform3D::new(
            Basis::from_quaternion(quat_to_godot(orientation)),
            to_godot(position.to_local(origin)),
        ));
        let (a, b) = (&self.before, &self.now);
        for i in 0..WHEELS {
            // The angle wraps around once per turn.
            let turn = (b.angle[i] - a.angle[i] + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            self.model.pose_wheel(
                i,
                a.hubs[i].lerp(b.hubs[i], t),
                a.steer[i] + (b.steer[i] - a.steer[i]) * t,
                a.angle[i] + turn * t,
            );
        }
        self.model
            .pose_steering_wheel(a.steering_wheel + (b.steering_wheel - a.steering_wheel) * t);
    }

    /// What the driver hears and feels of this step.
    fn feel(&mut self, throttle: f32, grip: f32, dt: f32) {
        let wheels = self.vehicle.wheels();
        let mut used = 0.0f32;
        let mut shaking = 0.0;
        for (w, before) in wheels.iter().zip(&mut self.compression) {
            if w.grounded && w.load > 500.0 {
                used = used.max(w.force[0].hypot(w.force[1]) / (w.load * grip));
            }
            shaking += (w.compression - *before).abs() / dt / WHEELS as f32;
            *before = w.compression;
        }
        let ease = |a: &mut f32, b: f32, seconds: f32| *a += (b - *a) * (dt / seconds).min(1.0);
        ease(&mut self.senses.sliding, used, 0.08);
        ease(&mut self.senses.shaking, shaking, 0.05);
        self.senses.throttle = throttle;
    }

    pub fn senses(&self) -> Senses {
        self.senses
    }

    /// Instruments, lamps and wipers.
    pub fn show(&mut self, head: bool, daylight: bool, raining: bool, dt: f32) {
        let t = self.vehicle.telemetry();
        let raining = raining && self.vehicle.ignition;
        let head = head && self.vehicle.ignition;
        let lights = Lights {
            head,
            brake: self.brake > 0.02,
            reverse: t.gear == Gear::Reverse && self.vehicle.ignition,
        };
        self.model.set_lights(lights, daylight);
        self.model.set_dials(t.speed.abs() * 3.6, t.rpm, head);
        self.model.wipe(raining, dt);
    }

    pub fn node(&mut self) -> &mut Gd<Node3D> {
        &mut self.model.root
    }

    /// 0 to 1 over one pass of the wipers.
    pub fn wiper(&self) -> f32 {
        self.model.wiper()
    }

    pub fn forward(&self) -> Vec3 {
        self.now.orientation * Vec3::NEG_Z
    }
}

impl Drop for Car {
    fn drop(&mut self) {
        let mut server = PhysicsServer3D::singleton();
        server.free_rid(self.body);
        server.free_rid(self.shape);
    }
}

/// Spot in the left lane of the nearest loaded road, facing the way the car
/// already points: position, forward and surface normal.
pub fn nearest_road_spot(
    streamer: &Streamer,
    near: DVec2,
    facing: Vec3,
) -> Option<(WorldPos, Vec3, Vec3)> {
    let (center, station) = streamer.nearest_station(near)?;
    let along = station.forward_vec();
    let facing = DVec2::new(f64::from(facing.x), -f64::from(facing.z));
    let sign = if station.has(station_flags::ONEWAY) || along.dot(facing) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let half = station.half_width_m();
    // Left of the driving direction, on that side's slope.
    let rise = f64::from(station.edge_rise[if sign > 0.0 { 0 } else { 1 }]) * map_format::UNIT;
    let left = -station.right_vec() * sign;
    let p = center.plane() + left * (half / 2.0);
    let spot = WorldPos::new(p.x, p.y, center.up + rise / 2.0);

    // The road ahead gives the grade.
    let ahead_point = center.plane() + along * sign * 6.0;
    let (ahead, _) = streamer.nearest_station(ahead_point)?;
    let run = ahead.plane().distance(center.plane());
    let grade = if run > 1.0 {
        (ahead.up - center.up) / run
    } else {
        0.0
    };
    let d = along * sign;
    let forward = Vec3::new(d.x as f32, grade as f32, -d.y as f32).normalize();
    let across = Vec3::new(left.x as f32, (rise / half) as f32, -left.y as f32).normalize();
    Some((spot, forward, forward.cross(across).normalize()))
}
