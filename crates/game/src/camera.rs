//! Chase and cabin cameras. All smoothed values are relative to the car, so a
//! move of the floating origin does not reach them.

use crate::car_model::CAR_ALONE;
use crate::convert::*;
use crate::interlude::Shot;
use crate::photo::Photo;
use crate::vehicles::Shape;
use geo::WorldPos;
use glam::{DVec2, Mat3, Quat, Vec3};
use godot::classes::environment::BgMode;
use godot::classes::{Camera3D, Environment};
use godot::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Chase,
    Cabin,
    /// From high up, for checking the map in screenshots.
    High,
    /// Around the car, for screenshots: degrees clockwise from behind, height
    /// of the eye and distance in metres.
    Around(f32, f32, f32),
}

pub struct CameraRig {
    node: Gd<Camera3D>,
    pub view: View,
    /// Horizontal direction the chase camera looks along.
    heading: Vec3,
    pitch: f32,
    distance: f32,
    /// Where the driver looks from, and how far back a whole car fits the view.
    eyes: Vec3,
    reach: f32,
    height: f32,
    /// Share of the roll that the driver's view leaves out.
    level: f32,
    /// How far that view points down, in radians.
    down: f32,
    /// Right and up, from -1 to 1.
    pub look: [f32; 2],
    pub look_back: bool,
}

impl CameraRig {
    pub fn new(parent: &mut Gd<Node3D>) -> Self {
        let mut node = Camera3D::new_alloc();
        node.set_name("Camera");
        // The other island is seen across the strait.
        node.set_far(32_000.0);
        parent.add_child(&node);
        node.make_current();
        Self {
            node,
            view: View::Chase,
            heading: Vec3::NEG_Z,
            pitch: 0.0,
            distance: 6.6,
            eyes: Vec3::ZERO,
            reach: 6.4,
            height: 2.0,
            level: 0.0,
            down: 0.05,
            look: [0.0; 2],
            look_back: false,
        }
    }

    /// Takes the measure of another vehicle.
    pub fn fit(&mut self, car: &Shape, bike: bool) {
        let [_, height, length] = car.size;
        self.eyes = car.eyes;
        self.reach = (4.1 + length / 2.0).min(1.7 + length * 1.3) + (height - 1.9).max(0.0) * 1.2;
        // A rider keeps the head closer to upright than the bike.
        (self.level, self.down) = if bike { (0.6, 0.26) } else { (0.0, 0.05) };
        self.height = 2.0 + (height - 1.9).max(0.0) * 1.1;
        self.distance = self.reach;
    }

    /// Everything but the bare shape of the car.
    pub fn see_past_the_car(&mut self) {
        self.node.set_cull_mask(!CAR_ALONE & 0xf_ffff);
    }

    /// Moves the car in the picture; positive puts it on the left.
    pub fn stand_aside(&mut self, meters: f32) {
        self.node.set_h_offset(meters);
    }

    /// From now on draws the bare shape of the car on black.
    pub fn see_only_the_car(&mut self) {
        let mut plain = Environment::new_gd();
        plain.set_background(BgMode::COLOR);
        plain.set_bg_color(Color::BLACK);
        self.node.set_environment(&plain);
        self.node.set_cull_mask(CAR_ALONE);
    }

    /// Jumps behind the car, after it was moved.
    pub fn snap(&mut self, orientation: Quat) {
        let f = orientation * Vec3::NEG_Z;
        self.heading = Vec3::new(f.x, 0.0, f.z).normalize_or(Vec3::NEG_Z);
        self.pitch = f.y.asin();
    }

    pub fn toggle(&mut self) {
        self.view = match self.view {
            View::Chase => View::Cabin,
            View::Cabin | View::High | View::Around(..) => View::Chase,
        };
    }

    pub fn update(
        &mut self,
        car: WorldPos,
        orientation: Quat,
        speed: f32,
        origin: DVec2,
        ground: impl Fn(DVec2) -> Option<f64>,
        dt: f32,
    ) {
        let forward = orientation * Vec3::NEG_Z;
        let flat = Vec3::new(forward.x, 0.0, forward.z).normalize_or(self.heading);
        let follow = |rate: f32| 1.0 - (-rate * dt).exp();
        self.heading = self.heading.lerp(flat, follow(4.5)).normalize_or(flat);
        self.pitch += (forward.y.asin() - self.pitch) * follow(3.0);
        let wanted = self.reach + (speed.abs() * 0.045).min(1.6);
        self.distance += (wanted - self.distance) * follow(2.0);
        let at = car.to_local(origin);

        let (position, basis, fov) = match self.view {
            View::Cabin => {
                let side = if self.look_back {
                    2.4
                } else {
                    self.look[0] * 1.5
                };
                let roll = (orientation * Vec3::X).y.clamp(-1.0, 1.0).asin();
                let turn = Quat::from_rotation_z(-roll * self.level)
                    * Quat::from_rotation_y(-side)
                    * Quat::from_rotation_x(self.look[1] * 0.45 - self.down);
                (
                    at + orientation * self.eyes,
                    Mat3::from_quat(orientation * turn),
                    68.0,
                )
            }
            View::Around(turn, height, distance) => {
                let away = Quat::from_rotation_y(-turn.to_radians()) * -flat;
                let p = at + away * distance + Vec3::Y * height;
                let look = (at + Vec3::Y * 0.2 - p).normalize();
                let right = look.cross(Vec3::Y).normalize();
                (p, Mat3::from_cols(right, right.cross(look), -look), 40.0)
            }
            View::High => {
                let p = at - self.heading * 130.0 + Vec3::Y * 90.0;
                let look = (at + self.heading * 60.0 - p).normalize();
                let right = look.cross(Vec3::Y).normalize();
                (p, Mat3::from_cols(right, right.cross(look), -look), 62.0)
            }
            View::Chase => {
                let side = if self.look_back {
                    std::f32::consts::PI
                } else {
                    self.look[0] * 2.8
                };
                let turned = Quat::from_rotation_y(-side) * self.heading;
                let slope = Vec3::Y * (self.pitch.tan() * 0.8 + self.look[1] * 0.35);
                let mut p = at - (turned + slope) * self.distance + Vec3::Y * self.height;
                let world = WorldPos::from_local(p, origin);
                if let Some(h) = ground(world.plane()) {
                    p.y = p.y.max(h as f32 + 0.8);
                }
                let target = at + (turned + slope) * 4.0 + Vec3::Y * 0.7;
                let look = (target - p).normalize();
                let right = look.cross(Vec3::Y).normalize();
                (p, Mat3::from_cols(right, right.cross(look), -look), 62.0)
            }
        };
        self.node.set_fov(fov);
        self.node
            .set_near(if self.view == View::Cabin { 0.08 } else { 0.3 });
        self.node.set_transform(Transform3D::new(
            Basis::from_cols(
                to_godot(basis.x_axis),
                to_godot(basis.y_axis),
                to_godot(basis.z_axis),
            ),
            to_godot(position),
        ));
    }

    /// Free view for walking and interludes. Angles as in [`Shot`].
    pub fn show(&mut self, shot: &Shot, origin: DVec2) {
        let q = Quat::from_rotation_y(-shot.yaw) * Quat::from_rotation_x(shot.pitch);
        self.node.set_fov(shot.fov);
        self.node.set_near(0.06);
        self.node.set_transform(Transform3D::new(
            Basis::from_quaternion(quat_to_godot(q)),
            to_godot(shot.eye.to_local(origin)),
        ));
    }

    /// The present view, to start photo mode from.
    pub fn shot(&self, origin: DVec2) -> Shot {
        let at = self.node.get_transform();
        let forward = -at.basis.col_c();
        Shot {
            eye: WorldPos::from_local(to_glam(at.origin), origin),
            yaw: forward.x.atan2(-forward.z),
            pitch: forward.y.clamp(-1.0, 1.0).asin(),
            fov: self.node.get_fov(),
        }
    }

    pub fn focus(&mut self, photo: &Photo) {
        photo.focus(&mut self.node);
    }

    pub fn clear_lens(&mut self) {
        self.node.set_attributes(Gd::null_arg());
    }

    pub fn position(&self) -> Vector3 {
        self.node.get_position()
    }
}
