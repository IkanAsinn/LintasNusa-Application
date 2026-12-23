//! Simple fictional SUV built from flat faces. No real design is copied.
//!
//! Faces are drawn from outside only, so the cabin camera looks through the
//! body and sees just the bonnet, dashboard and pillars.

use crate::convert::Surface;
use glam::Vec3;
use godot::classes::{Material, MeshInstance3D};
use godot::prelude::*;
use map_format::MeshData;
use vehicle_core::{VehicleParams, WHEELS};

type Rgb = [f32; 3];

const PAINT: Rgb = [0.66, 0.20, 0.14];
const TRIM: Rgb = [0.16, 0.16, 0.17];
const GLASS: Rgb = [0.12, 0.17, 0.20];
const LAMP: Rgb = [0.92, 0.92, 0.85];
const TAIL: Rgb = [0.55, 0.03, 0.03];
const RIM: Rgb = [0.55, 0.56, 0.58];

/// Builder for flat-shaded, vertex-coloured shapes. Counter-clockwise fronts.
#[derive(Default)]
pub struct Shape {
    pub mesh: MeshData,
}

impl Shape {
    pub fn face(&mut self, corners: &[Vec3], color: Rgb) {
        let n = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or(Vec3::Y);
        let first = self.mesh.positions.len() as u32;
        for &p in corners {
            self.mesh.positions.push(p);
            self.mesh.normals.push(n);
            self.mesh.colors.push([color[0], color[1], color[2], 1.0]);
            self.mesh.uvs.push([0.0; 2]);
            self.mesh.uv2s.push([0.0; 2]);
        }
        for i in 1..corners.len() as u32 - 1 {
            self.mesh.indices.extend([first, first + i, first + i + 1]);
        }
    }

    pub fn block(&mut self, low: [f32; 3], high: [f32; 3], color: Rgb) {
        let p = |x: usize, y: usize, z: usize| {
            let pick = |i: usize, k: usize| if k == 0 { low[i] } else { high[i] };
            Vec3::new(pick(0, x), pick(1, y), pick(2, z))
        };
        for corners in [
            [p(0, 1, 1), p(1, 1, 1), p(1, 1, 0), p(0, 1, 0)],
            [p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)],
            [p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)],
            [p(1, 0, 0), p(0, 0, 0), p(0, 1, 0), p(1, 1, 0)],
            [p(1, 0, 1), p(1, 0, 0), p(1, 1, 0), p(1, 1, 1)],
            [p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0)],
        ] {
            self.face(&corners, color);
        }
    }

    /// Upright cone or cylinder around the Y axis, open at the bottom.
    pub fn cone(&mut self, r0: f32, r1: f32, y0: f32, y1: f32, sides: usize, color: Rgb) {
        let at = |i: usize, r: f32, y: f32| {
            let a = i as f32 / sides as f32 * std::f32::consts::TAU;
            Vec3::new(r * a.cos(), y, -r * a.sin())
        };
        for i in 0..sides {
            let (a, b) = (at(i, r0, y0), at(i + 1, r0, y0));
            if r1 > 0.0 {
                self.face(&[a, b, at(i + 1, r1, y1), at(i, r1, y1)], color);
            } else {
                self.face(&[a, b, Vec3::Y * y1], color);
            }
        }
        if r1 > 0.0 {
            let top: Vec<Vec3> = (0..sides).map(|i| at(i, r1, y1)).collect();
            self.face(&top, color);
        }
    }

    /// Side outline (z forward-negative, y) pulled across the car's width, with
    /// a half width per corner. The outline runs counter-clockwise seen from the right.
    fn hull(&mut self, outline: &[(f32, f32, f32)], colors: &[Rgb], side: Rgb) {
        let n = outline.len();
        let point = |i: usize, sign: f32| {
            let (z, y, half) = outline[i % n];
            Vec3::new(sign * half, y, z)
        };
        for i in 0..n {
            self.face(
                &[
                    point(i, 1.0),
                    point(i, -1.0),
                    point(i + 1, -1.0),
                    point(i + 1, 1.0),
                ],
                colors[i],
            );
        }
        let right: Vec<Vec3> = (0..n).map(|i| point(i, 1.0)).collect();
        let left: Vec<Vec3> = (0..n).rev().map(|i| point(i, -1.0)).collect();
        self.face(&right, side);
        self.face(&left, side);
    }
}

pub struct CarModel {
    pub root: Gd<Node3D>,
    wheels: [Gd<Node3D>; WHEELS],
    steering_wheel: Gd<Node3D>,
}

/// Driver's eyes relative to the centre of mass. The driver sits on the right.
pub const DRIVER_EYES: Vec3 = Vec3::new(0.37, 0.80, 0.18);

impl CarModel {
    pub fn new(params: &VehicleParams, material: Option<Gd<Material>>) -> Self {
        let node = |shape: &Shape| {
            let mut n = MeshInstance3D::new_alloc();
            n.set_mesh(&Surface::from(&shape.mesh).to_mesh());
            n.set_material_override(material.as_ref());
            n
        };
        let mut root = Node3D::new_alloc();
        root.set_name("Car");
        root.add_child(&node(&body()));
        root.add_child(&node(&cabin()));

        let mut steering_wheel = Node3D::new_alloc();
        steering_wheel.set_position(Vector3::new(0.37, 0.47, -0.36));
        steering_wheel.set_rotation(Vector3::new(-0.42, 0.0, 0.0));
        steering_wheel.add_child(&node(&steering_wheel_shape()));
        root.add_child(&steering_wheel);

        let wheel_shape = wheel(
            params.geometry.wheel_radius_m,
            params.geometry.wheel_width_m,
        );
        let wheels = std::array::from_fn(|_| {
            let mut w = Node3D::new_alloc();
            w.add_child(&node(&wheel_shape));
            root.add_child(&w);
            w
        });
        Self {
            root,
            wheels,
            steering_wheel,
        }
    }

    pub fn pose_wheel(&mut self, i: usize, hub: Vec3, steer: f32, angle: f32) {
        // Steering is clockwise from above, rolling forward is about -X.
        let basis = Basis::from_axis_angle(Vector3::UP, -steer)
            * Basis::from_axis_angle(Vector3::RIGHT, -angle);
        self.wheels[i].set_transform(Transform3D::new(basis, crate::convert::to_godot(hub)));
    }

    /// `turn` from -1 (left) to 1 (right).
    pub fn pose_steering_wheel(&mut self, turn: f32) {
        if let Some(mut rim) = self.steering_wheel.get_child(0) {
            let angle = -turn * 7.5;
            rim.set("rotation", &Vector3::new(0.0, 0.0, angle).to_variant());
        }
    }
}

fn body() -> Shape {
    let mut s = Shape::default();
    // Lower body, from the front bumper up, back and down.
    s.hull(
        &[
            (-2.24, -0.36, 0.84),
            (-2.28, 0.02, 0.88),
            (-2.18, 0.30, 0.88),
            (-1.02, 0.42, 0.90),
            (2.20, 0.42, 0.90),
            (2.26, 0.05, 0.90),
            (2.20, -0.32, 0.86),
        ],
        &[TRIM, PAINT, PAINT, TRIM, PAINT, TRIM, TRIM],
        PAINT,
    );
    // Glasshouse with painted roof.
    s.hull(
        &[
            (-1.02, 0.42, 0.86),
            (-0.30, 0.97, 0.68),
            (1.85, 0.97, 0.68),
            (2.16, 0.42, 0.86),
        ],
        &[GLASS, PAINT, GLASS, TRIM],
        GLASS,
    );
    for side in [-1.0f32, 1.0] {
        let x = |inner: f32, outer: f32| {
            let (a, b) = (inner * side, outer * side);
            (a.min(b), a.max(b))
        };
        // Pillars.
        for z in [0.42, 1.42] {
            let (a, b) = x(0.70, 0.78);
            s.block([a, 0.42, z], [b, 0.95, z + 0.10], PAINT);
        }
        let (a, b) = x(0.52, 0.84);
        s.block([a, 0.05, -2.31], [b, 0.21, -2.20], LAMP);
        let (a, b) = x(0.66, 0.86);
        s.block([a, 0.05, 2.20], [b, 0.32, 2.29], TAIL);
        let (a, b) = x(0.88, 1.06);
        s.block([a, 0.44, -0.72], [b, 0.57, -0.64], TRIM);
        // Wheel arches.
        for z in [-1.32, 1.43] {
            let (a, b) = x(0.89, 0.93);
            s.block([a, -0.12, z - 0.50], [b, 0.12, z + 0.50], TRIM);
        }
        let (a, b) = x(0.80, 0.96);
        s.block([a, -0.40, -0.75], [b, -0.32, 0.85], TRIM);
    }
    s.block([-0.50, -0.05, -2.32], [0.50, 0.24, -2.20], TRIM);
    s.block(
        [-0.26, -0.28, -2.33],
        [0.26, -0.16, -2.22],
        [0.80, 0.80, 0.78],
    );
    s.block([-0.26, 0.10, 2.22], [0.26, 0.22, 2.29], [0.80, 0.80, 0.78]);
    s
}

/// Parts seen from the driver's seat.
fn cabin() -> Shape {
    let mut s = Shape::default();
    let dark = [0.26, 0.26, 0.27];
    s.block([-0.80, 0.18, -0.92], [0.80, 0.47, -0.52], dark);
    s.block([0.18, 0.46, -0.80], [0.56, 0.55, -0.58], [0.18, 0.18, 0.19]);
    s.block(
        [-0.13, 0.20, -0.56],
        [0.13, 0.44, -0.49],
        [0.04, 0.05, 0.06],
    );
    // Windscreen frame.
    for side in [-1.0f32, 1.0] {
        let p = |x: f32, y: f32, z: f32| Vec3::new(x * side, y, z);
        let mut strip = [
            p(0.80, 0.42, -0.96),
            p(0.74, 0.42, -0.96),
            p(0.60, 0.95, -0.28),
            p(0.66, 0.95, -0.28),
        ];
        if side < 0.0 {
            strip.reverse();
        }
        s.face(&strip, dark);
        strip.reverse();
        s.face(&strip, dark);
    }
    s.block([-0.10, 0.86, -0.42], [0.10, 0.92, -0.40], TRIM);
    s
}

fn steering_wheel_shape() -> Shape {
    let mut s = Shape::default();
    let (radius, thick) = (0.19, 0.016);
    let color = [0.15, 0.15, 0.16];
    let sides = 20;
    let at = |i: usize, r: f32, z: f32| {
        let a = i as f32 / sides as f32 * std::f32::consts::TAU;
        Vec3::new(r * a.cos(), r * a.sin(), z)
    };
    for i in 0..sides {
        let (o, n) = (radius + thick, radius - thick);
        let j = i + 1;
        s.face(
            &[
                at(i, n, thick),
                at(i, o, thick),
                at(j, o, thick),
                at(j, n, thick),
            ],
            color,
        );
        s.face(
            &[
                at(i, o, thick),
                at(i, o, -thick),
                at(j, o, -thick),
                at(j, o, thick),
            ],
            color,
        );
        s.face(
            &[
                at(i, n, -thick),
                at(i, n, thick),
                at(j, n, thick),
                at(j, n, -thick),
            ],
            color,
        );
    }
    s.block([-0.18, -0.018, -0.01], [0.18, 0.018, 0.008], color);
    s.block([-0.018, -0.18, -0.01], [0.018, 0.0, 0.008], color);
    s.block(
        [-0.05, -0.045, -0.02],
        [0.05, 0.045, 0.014],
        [0.09, 0.09, 0.10],
    );
    s
}

/// Wheel around the X axis.
fn wheel(radius: f32, width: f32) -> Shape {
    let mut s = Shape::default();
    let sides = 24;
    let half = width / 2.0;
    let at = |i: usize, r: f32, x: f32| {
        let a = i as f32 / sides as f32 * std::f32::consts::TAU;
        Vec3::new(x, r * a.cos(), r * a.sin())
    };
    let rubber = [0.13, 0.13, 0.13];
    for i in 0..sides {
        let j = i + 1;
        s.face(
            &[
                at(i, radius, half),
                at(i, radius, -half),
                at(j, radius, -half),
                at(j, radius, half),
            ],
            rubber,
        );
        for (x, flip) in [(half, false), (-half, true)] {
            let spoke = if i % 4 < 2 { RIM } else { [0.12, 0.12, 0.13] };
            let mut wall = vec![
                at(i, radius * 0.62, x),
                at(i, radius, x),
                at(j, radius, x),
                at(j, radius * 0.62, x),
            ];
            let mut hub = vec![
                Vec3::new(x, 0.0, 0.0),
                at(i, radius * 0.62, x),
                at(j, radius * 0.62, x),
            ];
            if flip {
                wall.reverse();
                hub.reverse();
            }
            s.face(&wall, rubber);
            s.face(&hub, spoke);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Signed volume: positive when the faces point outwards.
    fn volume(s: &Shape) -> f32 {
        let p = &s.mesh.positions;
        s.mesh
            .indices
            .chunks_exact(3)
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| p[i as usize]);
                a.dot(b.cross(c)) / 6.0
            })
            .sum()
    }

    #[test]
    fn shapes_face_outwards() {
        let mut block = Shape::default();
        block.block([1.0, 2.0, 3.0], [2.0, 4.0, 6.0], PAINT);
        assert!((volume(&block) - 6.0).abs() < 1e-4);

        let mut hull = Shape::default();
        let outline = [
            (-1.0, 0.0, 0.5),
            (-1.0, 1.0, 0.5),
            (1.0, 1.0, 0.5),
            (1.0, 0.0, 0.5),
        ];
        hull.hull(&outline, &[PAINT; 4], PAINT);
        assert!((volume(&hull) - 2.0).abs() < 1e-4);

        let mut cone = Shape::default();
        cone.cone(1.0, 0.0, 0.0, 3.0, 64, PAINT);
        assert!((volume(&cone) - std::f32::consts::PI).abs() < 0.02);

        assert!(volume(&wheel(0.38, 0.25)) > 0.1);
        // Lower body and glasshouse of a car this size.
        assert!((4.0..9.0).contains(&volume(&body())));
    }
}
