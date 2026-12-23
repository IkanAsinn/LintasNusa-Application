//! Chase and cabin cameras. All smoothed values are relative to the car, so a
//! move of the floating origin does not reach them.

use crate::car_model::DRIVER_EYES;
use crate::convert::*;
use geo::WorldPos;
use glam::{DVec2, Mat3, Quat, Vec3};
use godot::classes::Camera3D;
use godot::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Chase,
    Cabin,
    /// From high up, for checking the map in screenshots.
    High,
}

pub struct CameraRig {
    node: Gd<Camera3D>,
    pub view: View,
    /// Horizontal direction the chase camera looks along.
    heading: Vec3,
    pitch: f32,
    distance: f32,
    pub look: f32,
}

impl CameraRig {
    pub fn new(parent: &mut Gd<Node3D>) -> Self {
        let mut node = Camera3D::new_alloc();
        node.set_name("Camera");
        node.set_far(20_000.0);
        parent.add_child(&node);
        node.make_current();
        Self {
            node,
            view: View::Chase,
            heading: Vec3::NEG_Z,
            pitch: 0.0,
            distance: 6.6,
            look: 0.0,
        }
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
            View::Cabin | View::High => View::Chase,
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
        let wanted = 6.4 + (speed.abs() * 0.045).min(1.6);
        self.distance += (wanted - self.distance) * follow(2.0);
        let at = car.to_local(origin);

        let (position, basis, fov) = match self.view {
            View::Cabin => {
                let turn = Quat::from_rotation_y(-self.look * 1.2) * Quat::from_rotation_x(-0.05);
                (
                    at + orientation * DRIVER_EYES,
                    Mat3::from_quat(orientation * turn),
                    68.0,
                )
            }
            View::High => {
                let p = at - self.heading * 130.0 + Vec3::Y * 90.0;
                let look = (at + self.heading * 60.0 - p).normalize();
                let right = look.cross(Vec3::Y).normalize();
                (p, Mat3::from_cols(right, right.cross(look), -look), 62.0)
            }
            View::Chase => {
                let turned = Quat::from_rotation_y(-self.look * 2.6) * self.heading;
                let slope = Vec3::Y * self.pitch.tan() * 0.8;
                let mut p = at - (turned + slope) * self.distance + Vec3::Y * 2.0;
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

    pub fn position(&self) -> Vector3 {
        self.node.get_position()
    }
}
