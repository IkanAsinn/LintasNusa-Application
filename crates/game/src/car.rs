//! The player's car: a Jolt rigid body driven by `vehicle-core`.

use crate::bike_model::{self, BikeModel};
use crate::car_model::{CarModel, Lights, Wipers};
use crate::convert::*;
use crate::convoy::Mount;
use crate::custom::Look;
use crate::driver::{self, Driver};
use crate::machine::{Machine, Params};
use crate::plate;
use crate::streamer::{GROUND_LAYER, OBSTACLE_LAYER, Streamer};
use crate::synth::Motor;
use crate::traffic::TRAFFIC_LAYER;
use crate::vehicles::{self, BikeFit, Fit, Shape};
use geo::WorldPos;
use glam::{DVec2, Mat3, Quat, Vec3};
use godot::classes::physics_server_3d::{BodyMode, BodyParameter, BodyState};
use godot::classes::{PhysicsRayQueryParameters3D, PhysicsServer3D, World3D};
use godot::prelude::*;
use map_format::{Station, station_flags};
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
    pub brake: f32,
    pub handbrake: bool,
}

/// The model of either kind.
pub enum Model {
    Car(Box<CarModel>),
    Bike(Box<BikeModel>),
}

impl Model {
    pub fn load(id: &str, params: &Params) -> Result<(Self, Shape), String> {
        let max_rpm = params.engine().max_rpm;
        if params.is_bike() {
            let fit: BikeFit = vehicles::fit(id)?;
            let eyes = bike_model::eyes(&fit);
            let [width, _, length] = fit.size;
            let shape = Shape {
                // With the rider.
                size: [width, eyes.y - fit.ground + 0.17, length],
                ground: fit.ground,
                eyes,
            };
            Ok((
                Self::Bike(Box::new(BikeModel::new(id, &fit, max_rpm))),
                shape,
            ))
        } else {
            let fit: Fit = vehicles::fit(id)?;
            let shape = Shape {
                size: fit.size,
                ground: fit.ground,
                eyes: fit.eyes,
            };
            Ok((Self::Car(Box::new(CarModel::new(id, &fit, max_rpm))), shape))
        }
    }

    pub fn root(&mut self) -> &mut Gd<Node3D> {
        match self {
            Self::Car(m) => &mut m.root,
            Self::Bike(m) => &mut m.root,
        }
    }

    pub fn set_plate(&mut self, number: &str) {
        match self {
            Self::Car(m) => m.set_plate(number),
            Self::Bike(m) => m.set_plate(number),
        }
    }

    pub fn set_look(&mut self, look: &Look) {
        match self {
            Self::Car(m) => m.set_look(look),
            Self::Bike(m) => m.set_look(look),
        }
    }

    pub fn set_lights(&mut self, lights: Lights, daylight: bool) {
        match self {
            Self::Car(m) => m.set_lights(lights, daylight),
            Self::Bike(m) => m.set_lights(lights, daylight),
        }
    }

    /// Lamps and toys that move by themselves.
    pub fn animate(&mut self, dt: f32, head: bool, night: f32) {
        match self {
            Self::Car(m) => m.animate(dt, head, night),
            Self::Bike(m) => m.animate(dt, night),
        }
    }

    pub fn pose_wheel(&mut self, params: &Params, i: usize, hub: Vec3, steer: f32, angle: f32) {
        match (self, params) {
            (Self::Car(m), _) => m.pose_wheel(i, hub, steer, angle),
            (Self::Bike(m), Params::Bike(p)) => {
                m.pose_wheel(i, hub, steer, angle, p.geometry.rake_deg.to_radians());
            }
            _ => {}
        }
    }
}

pub struct Car {
    pub id: &'static str,
    pub shape: Shape,
    pub vehicle: Machine,
    body: Rid,
    hull: Rid,
    ray: Gd<PhysicsRayQueryParameters3D>,
    model: Model,
    /// The person at the wheel; a motorcycle has its own rider.
    driver: Option<Driver>,
    /// Seconds since the last picture.
    drawn: f32,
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
    pub params: Params,
    pub look: Look,
    /// The number on it.
    pub plate: String,
}

fn sit(who: usize, id: &str, gears: usize, car: &mut Gd<Node3D>) -> Option<Driver> {
    Driver::sit(driver::PEOPLE[who].0, id, gears, car)
        .inspect_err(|e| godot_error!("{e}"))
        .ok()
}

impl Car {
    /// One of [`vehicles::VEHICLES`].
    /// `full` is the share of the tank to start with.
    pub fn new(
        id: &'static str,
        full: Option<f32>,
        parent: &mut Gd<Node3D>,
    ) -> Result<Self, String> {
        let mut params = vehicles::params(id)?;
        if let Some(share) = full {
            params.fill(share);
        }
        let (mut model, shape) = Model::load(id, &params)?;
        parent.add_child(&*model.root());
        let driver = match &mut model {
            Model::Car(m) => sit(driver::saved_choice(), id, params.gears(), &mut m.root),
            Model::Bike(_) => None,
        };

        let mut server = PhysicsServer3D::singleton();
        let hull = server.box_shape_create();
        let [w, h, l] = params.body().box_size_m;
        server.shape_set_data(hull, &(Vector3::new(w, h, l) / 2.0).to_variant());
        let body = server.body_create();
        server.body_set_mode(body, BodyMode::RIGID);
        let [x, y, z] = params.body().box_center_m;
        let offset = Transform3D::new(Basis::IDENTITY, Vector3::new(x, y, z));
        server
            .body_add_shape_ex(body, hull)
            .transform(offset)
            .done();
        server.body_set_collision_layer(body, CAR_LAYER);
        server.body_set_collision_mask(body, GROUND_LAYER | OBSTACLE_LAYER | TRAFFIC_LAYER);
        let inertia = to_godot(params.body().inertia.diagonal());
        for (param, value) in [
            (BodyParameter::MASS, params.body().mass_kg.to_variant()),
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
        Ok(Self {
            id,
            shape,
            frozen: None,
            look: Look::stock(),
            plate: plate::FACTORY.into(),
            vehicle: Machine::new(&params),
            params,
            body,
            hull,
            ray,
            model,
            driver,
            drawn: 0.0,
            brake: 0.0,
            compression: [0.0; WHEELS],
            senses: Senses::default(),
            before: pose,
            now: pose,
            grounded_wheels: 0,
            left: None,
        })
    }

    pub fn set_plate(&mut self, number: String) {
        self.model.set_plate(&number);
        self.plate = number;
    }

    pub fn set_look(&mut self, look: Look) {
        self.look = look;
        self.vehicle.refit(&self.params, &look);
        self.model.set_look(&look);
    }

    /// Lamps and toys that move by themselves.
    pub fn animate(&mut self, dt: f32, head: bool, night: f32) {
        self.drawn += dt;
        self.model
            .animate(dt, head && self.vehicle.ignition(), night);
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

    /// Rolls with this velocity. For tests.
    pub fn push(&mut self, velocity: Vec3) {
        let state = ChassisState {
            velocity,
            ..self.state()
        };
        self.write(&state);
    }

    /// Another person takes the wheel, by their place in `driver::PEOPLE`.
    pub fn set_driver(&mut self, who: usize) {
        let Model::Car(m) = &mut self.model else {
            return;
        };
        if let Some(old) = self.driver.take() {
            old.get_out();
        }
        self.driver = sit(who, self.id, self.params.gears(), &mut m.root);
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
        self.vehicle.switch(!out);
        if let Model::Bike(m) = &mut self.model {
            m.leave(out);
        }
        if let Some(driver) = &mut self.driver {
            driver.leave(out);
        }
        self.brake = 0.0;
        self.before = self.now;
    }

    /// Holds the car in the middle of its motion, and lets it go on.
    pub fn become_shape(&self) {
        match &self.model {
            Model::Car(m) => m.become_shape(),
            Model::Bike(m) => m.become_shape(),
        }
    }

    /// Carried by a ship, with nobody at the wheel. `solid` is where bodies
    /// aboard are.
    pub fn ride(&mut self, shown: &Mount, solid: &Mount, at: Vec3, turn: Quat) {
        self.before = self.now;
        self.now.position = shown.to_world(at);
        self.now.orientation = shown.turn * turn;
        let state = ChassisState {
            position: solid.to_world(at).to_local(solid.origin),
            orientation: solid.turn * turn,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
        };
        self.left = Some(state);
        self.write(&state);
    }

    /// The camera sits where the driver's head is.
    pub fn first_person(&mut self, on: bool) {
        match &mut self.model {
            Model::Bike(m) => m.first_person(on),
            Model::Car(m) => m.look_through(on),
        }
        if let Some(driver) = &mut self.driver {
            driver.first_person(on);
        }
    }

    pub fn is_bike(&self) -> bool {
        self.params.is_bike()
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

    /// Where people stand to get in or out: right, left and behind.
    pub fn doors(&self) -> [Vec3; 3] {
        let [width, _, length] = self.params.body().box_size_m;
        let aside = width / 2.0 + 0.53;
        let along = self.shape.eyes.z - 0.11;
        let behind = self.params.body().box_center_m[2] + length / 2.0 + 0.75;
        [
            Vec3::new(aside, 0.0, along),
            Vec3::new(-aside, 0.0, along),
            Vec3::new(0.0, 0.0, behind),
        ]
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
        let mut grounded = 0;
        let probe = &mut self.ray;
        let touch = |ray: &WheelRay| {
            probe.set_from(to_godot(ray.from));
            probe.set_to(to_godot(ray.from + ray.direction * ray.length));
            let hit = space.intersect_ray(&*probe);
            let point: Vector3 = hit.get("position")?.try_to().ok()?;
            let normal: Vector3 = hit.get("normal")?.try_to().ok()?;
            grounded += 1;
            Some(WheelContact {
                point: to_glam(point),
                normal: to_glam(normal),
                distance: (to_glam(point) - ray.from).dot(ray.direction),
                grip,
            })
        };
        let out = self.vehicle.step(dt, &state, controls, touch);
        self.grounded_wheels = grounded;
        let mut server = PhysicsServer3D::singleton();
        server.body_apply_central_force(self.body, to_godot(out.force));
        server.body_apply_torque(self.body, to_godot(out.torque));
        self.brake = controls.brake;
        self.senses.brake = controls.brake;
        self.senses.handbrake = controls.handbrake > 0.5;
        self.feel(controls.throttle, grip, dt);
        self.before = self.now;
        self.record(&state, origin, controls.steer);
    }

    fn record(&mut self, state: &ChassisState, origin: DVec2, steering_wheel: f32) {
        let wheels = self.vehicle.wheels();
        let of = |i: usize| wheels.get(i).copied().unwrap_or_default();
        self.now = Pose {
            position: WorldPos::from_local(state.position, origin),
            orientation: state.orientation,
            hubs: std::array::from_fn(|i| match wheels.get(i) {
                Some(_) => self.vehicle.hub(i),
                None => Vec3::ZERO,
            }),
            steer: std::array::from_fn(|i| of(i).steer),
            angle: std::array::from_fn(|i| of(i).angle),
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
        self.model.root().set_transform(Transform3D::new(
            Basis::from_quaternion(quat_to_godot(orientation)),
            to_godot(position.to_local(origin)),
        ));
        let (a, b) = (&self.before, &self.now);
        for i in 0..self.vehicle.wheels().len() {
            // The angle wraps around once per turn.
            let turn = (b.angle[i] - a.angle[i] + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            self.model.pose_wheel(
                &self.params,
                i,
                a.hubs[i].lerp(b.hubs[i], t),
                a.steer[i] + (b.steer[i] - a.steer[i]) * t,
                a.angle[i] + turn * t,
            );
        }
        match &mut self.model {
            Model::Car(m) => {
                m.pose_steering_wheel(a.steering_wheel + (b.steering_wheel - a.steering_wheel) * t);
            }
            Model::Bike(m) => m.pose_rider(self.vehicle.foot_down(), self.vehicle.lean()),
        }
        let dt = std::mem::take(&mut self.drawn);
        if let Some(driver) = &mut self.driver {
            driver.gear(self.vehicle.telemetry().gear);
            driver.animate(dt);
        }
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
            shaking += (w.compression - *before).abs() / dt / wheels.len() as f32;
            *before = w.compression;
        }
        let ease = |a: &mut f32, b: f32, seconds: f32| *a += (b - *a) * (dt / seconds).min(1.0);
        ease(&mut self.senses.sliding, used, 0.08);
        ease(&mut self.senses.shaking, shaking, 0.05);
        self.senses.throttle = throttle;
    }

    /// The engine as the ear knows it.
    pub fn motor(&self) -> Motor {
        self.params.motor()
    }

    /// The body in the physics.
    pub fn rid(&self) -> Rid {
        self.body
    }

    pub fn senses(&self) -> Senses {
        self.senses
    }

    /// Instruments, lamps and wipers. `rain` is what falls on the car.
    pub fn show(&mut self, head: bool, daylight: bool, wipers: Wipers, rain: f32, dt: f32) {
        let t = self.vehicle.telemetry();
        let wipers = if self.vehicle.ignition() {
            wipers
        } else {
            Wipers::Off
        };
        let head = head && self.vehicle.ignition();
        // Not stepped while a ship carries the car.
        let rpm = if self.vehicle.ignition() { t.rpm } else { 0.0 };
        let lights = Lights {
            head,
            brake: self.brake > 0.02,
            reverse: t.gear == Gear::Reverse && self.vehicle.ignition(),
        };
        self.model.set_lights(lights, daylight);
        let speed = t.speed.abs() * 3.6;
        match &mut self.model {
            Model::Car(m) => {
                m.set_dials(speed, rpm, head);
                m.wipe(wipers, rain, t.speed.abs(), dt);
            }
            Model::Bike(m) => m.set_dials(speed, rpm, head),
        }
    }

    pub fn node(&mut self) -> &mut Gd<Node3D> {
        self.model.root()
    }

    /// Water on the windscreen from 0 to 1; a motorcycle has none.
    pub fn screen_water(&self) -> f32 {
        match &self.model {
            Model::Car(m) => m.screen_water(),
            Model::Bike(_) => 0.0,
        }
    }

    /// 0 to 1 over one pass of the wipers.
    pub fn wiper(&self) -> f32 {
        match &self.model {
            Model::Car(m) => m.wiper(),
            Model::Bike(_) => 0.0,
        }
    }

    pub fn forward(&self) -> Vec3 {
        self.now.orientation * Vec3::NEG_Z
    }
}

impl Drop for Car {
    fn drop(&mut self) {
        let mut server = PhysicsServer3D::singleton();
        let root = self.model.root();
        // At the end of the game the scene is gone already.
        if root.is_instance_valid() {
            root.queue_free();
        }
        server.free_rid(self.body);
        server.free_rid(self.hull);
    }
}

/// Which road to look for when a car needs one.
#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    /// The nearest, even when it only leads the other way.
    Nearest,
    /// One that leads where the car points, so maybe the other carriageway.
    Facing,
    /// The one at this height that leads where the car points: the road where
    /// it stood another day, and not the one above or below.
    At(f64),
}

/// Room on every side of a car put on the road where the map ends.
const ROOM_AT_THE_EDGE: f64 = 12.0;
/// How much farther a metre too high or low is than one to the side.
const HEIGHT_COUNTS: f64 = 10.0;

/// Spot in the left lane of the nearest loaded road, facing the way the car
/// already points: position, forward and surface normal.
pub fn nearest_road_spot(
    streamer: &Streamer,
    near: DVec2,
    facing: Vec3,
    way: Way,
) -> Option<(WorldPos, Vec3, Vec3)> {
    let facing = DVec2::new(f64::from(facing.x), -f64::from(facing.z));
    // Not where the map ends, with a wheel over nothing.
    let has_room = |at: &WorldPos, s: &Station| {
        let p = at.plane();
        let ways = [s.forward_vec(), s.right_vec()].map(|d| d * ROOM_AT_THE_EDGE);
        let around = ways.iter().flat_map(|&d| [p + d, p - d]);
        around.into_iter().all(|p| streamer.has_map(p))
    };
    let leads_there = |at: &WorldPos, s: &Station| {
        let along = s.forward_vec().dot(facing);
        has_room(at, s) && (!s.has(station_flags::ONEWAY) || along > 0.0)
    };
    let (center, station, lanes) = match way {
        Way::Nearest => None,
        Way::Facing => streamer.nearest_station_where(near, leads_there),
        Way::At(height) => streamer.best_station(|at, s| {
            let high = (at.up - height) * HEIGHT_COUNTS;
            leads_there(at, s).then(|| at.plane().distance_squared(near) + high * high)
        }),
    }
    .or_else(|| streamer.nearest_station_where(near, has_room))?;
    let along = station.forward_vec();
    let sign = if station.has(station_flags::ONEWAY) || along.dot(facing) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let half = station.half_width_m();
    // Left of the driving direction, on that side's slope.
    let rise = f64::from(station.edge_rise[if sign > 0.0 { 0 } else { 1 }]) * map_format::UNIT;
    let left = -station.right_vec() * sign;
    // In the middle of the outermost lane.
    let lane = if station.has(station_flags::ONEWAY) {
        1.0 / f64::from(lanes.max(1))
    } else {
        0.5 / f64::from((lanes / 2).max(1))
    };
    let out = 1.0 - lane;
    let p = center.plane() + left * (half * out);
    let spot = WorldPos::new(p.x, p.y, center.up + rise * out);

    // The road ahead gives the grade.
    let ahead_point = center.plane() + along * sign * 6.0;
    let (ahead, ..) = streamer.nearest_station(ahead_point)?;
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
