//! The player on foot, seen through their own eyes.
//!
//! The body floats a step above the ground: rays find the floor below it, so
//! stairs, kerbs and slopes need no special care.

use crate::car::CAR_LAYER;
use crate::convert::*;
use crate::streamer::{GROUND_LAYER, OBSTACLE_LAYER};
use crate::traffic::TRAFFIC_LAYER;
use geo::WorldPos;
use glam::{DVec2, Quat, Vec2, Vec3};
use godot::classes::character_body_3d::MotionMode;
use godot::classes::{
    CapsuleShape3D, CharacterBody3D, CollisionShape3D, PhysicsRayQueryParameters3D,
};
use godot::prelude::*;

const RADIUS: f32 = 0.24;
const EYES: f32 = 1.62;
const HEIGHT: f32 = 1.70;
/// Highest step a person takes without climbing.
const STEP: f32 = 0.42;
const WALK: f32 = 1.7;
const RUN: f32 = 4.4;
/// Metres per footstep when walking.
const STRIDE: f32 = 0.74;
/// Steeper ground than this cannot be walked up.
const STEEPEST: f32 = 0.64;

pub struct Walker {
    body: Gd<CharacterBody3D>,
    ray: Gd<PhysicsRayQueryParameters3D>,
    velocity: Vec3,
    before: WorldPos,
    now: WorldPos,
    /// Clockwise from north.
    pub yaw: f32,
    pub pitch: f32,
    walked: f32,
    /// Counts footsteps, for their sound.
    pub steps: u32,
    grounded: bool,
}

impl Walker {
    pub fn new(parent: &mut Gd<Node3D>) -> Self {
        let mut capsule = CapsuleShape3D::new_gd();
        capsule.set_radius(RADIUS);
        capsule.set_height(HEIGHT - STEP);
        let mut shape = CollisionShape3D::new_alloc();
        shape.set_shape(&capsule);
        shape.set_position(Vector3::new(0.0, (HEIGHT + STEP) / 2.0, 0.0));
        let mut body = CharacterBody3D::new_alloc();
        body.set_name("Walker");
        body.add_child(&shape);
        body.set_motion_mode(MotionMode::FLOATING);
        body.set_collision_layer(0);
        body.set_collision_mask(GROUND_LAYER | OBSTACLE_LAYER | CAR_LAYER | TRAFFIC_LAYER);
        parent.add_child(&body);
        let mut ray = PhysicsRayQueryParameters3D::new_gd();
        ray.set_collision_mask(GROUND_LAYER | OBSTACLE_LAYER | CAR_LAYER);
        Self {
            body,
            ray,
            velocity: Vec3::ZERO,
            before: WorldPos::default(),
            now: WorldPos::default(),
            yaw: 0.0,
            pitch: 0.0,
            walked: 0.0,
            steps: 0,
            grounded: true,
        }
    }

    /// Feet on this point, looking along `yaw`.
    pub fn place(&mut self, at: WorldPos, yaw: f32, origin: DVec2) {
        self.now = at;
        self.before = at;
        self.yaw = yaw;
        self.pitch = 0.0;
        self.velocity = Vec3::ZERO;
        self.body.set_position(to_godot(at.to_local(origin)));
    }

    pub fn turn(&mut self, right: f32, up: f32) {
        self.yaw = (self.yaw + right).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + up).clamp(-1.45, 1.45);
    }

    /// Height and slope of the floor under a point, seen from `reach` above it.
    fn floor(&mut self, feet: Vec3, reach: f32) -> Option<(f32, Vec3)> {
        let world = self.body.get_world_3d()?;
        let mut space = world.get_direct_space_state()?;
        let r = RADIUS * 0.6;
        [(0.0, 0.0), (r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)]
            .into_iter()
            .filter_map(|(x, z)| {
                let from = feet + Vec3::new(x, reach, z);
                self.ray.set_from(to_godot(from));
                self.ray.set_to(to_godot(feet + Vec3::new(x, -0.6, z)));
                let hit = space.intersect_ray(&self.ray);
                let point: Vector3 = hit.get("position")?.try_to().ok()?;
                let normal: Vector3 = hit.get("normal")?.try_to().ok()?;
                Some((point.y, to_glam(normal)))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// One physics step. `wish` is right and forward, up to length 1.
    pub fn step(
        &mut self,
        wish: Vec2,
        run: bool,
        origin: DVec2,
        ground: impl Fn(DVec2) -> Option<f64>,
        dt: f32,
    ) {
        let wish = wish.clamp_length_max(1.0);
        let heading = Quat::from_rotation_y(-self.yaw);
        let pace = if run { RUN } else { WALK };
        let mut goal = heading * Vec3::new(wish.x, 0.0, -wish.y) * pace;
        let feet = self.now.to_local(origin);

        // Nobody walks into deep water or off the edge of the loaded map.
        let ahead = WorldPos::from_local(feet + goal * 0.3, origin).plane();
        if ground(ahead).is_none_or(|h| h < -0.7 && h < self.now.up) {
            goal = Vec3::ZERO;
        }
        let floor = self.floor(feet, STEP + 0.25);
        if let Some((_, normal)) = floor
            && normal.y < STEEPEST
        {
            let uphill = -Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero();
            goal -= uphill * goal.dot(uphill).max(0.0);
        }
        let flat = Vec3::new(self.velocity.x, 0.0, self.velocity.z);
        let grip = if self.grounded { 9.0 } else { 1.0 };
        let flat = flat + (goal - flat) * (1.0 - (-grip * dt).exp());
        self.grounded = floor.is_some_and(|(y, _)| feet.y - y < 0.32);
        let fall = if self.grounded {
            0.0
        } else {
            (self.velocity.y - 9.81 * dt).max(-30.0)
        };

        self.body.set_position(to_godot(feet));
        self.body
            .set_velocity(to_godot(Vec3::new(flat.x, fall, flat.z)));
        self.body.move_and_slide();
        let mut at = to_glam(self.body.get_position());
        self.velocity = to_glam(self.body.get_velocity());
        if self.grounded {
            // Walls push sideways only.
            at.y = feet.y;
            if let Some((y, _)) = self.floor(at, STEP + 0.25) {
                at.y += (y - at.y) * (1.0 - (-16.0 * dt).exp());
            }
        }
        let moved = Vec2::new(at.x - feet.x, at.z - feet.z).length();
        if self.grounded {
            let stride = STRIDE * if run { 1.5 } else { 1.0 };
            let before = (self.walked).floor();
            self.walked += moved / stride;
            if self.walked.floor() != before {
                self.steps = self.steps.wrapping_add(1);
            }
        }
        self.before = self.now;
        self.now = WorldPos::from_local(at, origin);
    }

    /// Follows a move of the floating origin.
    pub fn shift(&mut self, origin: DVec2) {
        self.body.set_position(to_godot(self.now.to_local(origin)));
    }

    pub fn position(&self) -> WorldPos {
        self.now
    }

    pub fn speed(&self) -> f32 {
        Vec2::new(self.velocity.x, self.velocity.z).length()
    }

    /// Eyes between the last two steps, with the sway of walking.
    pub fn eyes(&self, t: f32) -> WorldPos {
        let mix = |a: f64, b: f64| a + (b - a) * f64::from(t);
        let (a, b) = (&self.before, &self.now);
        let share = (self.speed() / WALK).min(1.3);
        let phase = self.walked * std::f32::consts::TAU;
        let bob = -0.018 * share * phase.cos();
        let sway = 0.012 * share * (phase / 2.0).sin();
        let right = Quat::from_rotation_y(-self.yaw) * Vec3::X * sway;
        WorldPos::new(
            mix(a.east, b.east) + f64::from(right.x),
            mix(a.north, b.north) - f64::from(right.z),
            mix(a.up, b.up) + f64::from(EYES + bob),
        )
    }
}

impl Drop for Walker {
    fn drop(&mut self) {
        if self.body.is_instance_valid() {
            self.body.queue_free();
        }
    }
}
