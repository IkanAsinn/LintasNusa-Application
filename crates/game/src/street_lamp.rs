//! The lamp on a mast along the large roads of a city. The arm reaches to the
//! right (+X), 10 m above the foot.

use crate::convert::Surface;
use crate::scenery::load_material;
use crate::shape::Shape;
use glam::Vec3;
use godot::classes::mesh::PrimitiveType;
use godot::classes::{ArrayMesh, Mesh};
use godot::prelude::*;

/// Where the light comes from: right, up and front of the foot.
pub const LAMP_POST_LENS: [f32; 3] = [2.55, 9.86, 0.0];
/// How far the light on the ground reaches.
const POOL: f32 = 12.0;
/// The road is a little higher than the foot.
const POOL_HEIGHT: f32 = 0.45;

const STEEL: [f32; 3] = [0.52, 0.54, 0.55];
const SIDES: usize = 8;

/// A pipe through rings of `(middle, radius)`.
fn pipe(shape: &mut Shape, rings: &[(Vec3, f32)]) {
    for pair in rings.windows(2) {
        let along = (pair[1].0 - pair[0].0).normalize();
        let across = along.cross(Vec3::Z).normalize_or(Vec3::X);
        let other = along.cross(across);
        let point = |(middle, radius): (Vec3, f32), i: usize| {
            let turn = i as f32 / SIDES as f32 * std::f32::consts::TAU;
            middle + (across * turn.cos() + other * turn.sin()) * radius
        };
        for i in 0..SIDES {
            let corners = [
                point(pair[0], i),
                point(pair[0], i + 1),
                point(pair[1], i + 1),
                point(pair[1], i),
            ];
            shape.face(&corners, STEEL);
        }
    }
}

fn mast() -> Shape {
    let mut shape = Shape::default();
    shape.block([-0.2, 0.0, -0.2], [0.2, 0.12, 0.2], [0.5, 0.49, 0.47]);
    let at = |x: f32, y: f32| Vec3::new(x, y, 0.0);
    pipe(
        &mut shape,
        &[
            (at(0.0, 0.0), 0.11),
            (at(0.0, 5.0), 0.085),
            (at(0.0, 8.9), 0.06),
        ],
    );
    pipe(
        &mut shape,
        &[
            (at(0.0, 8.8), 0.055),
            (at(0.25, 9.5), 0.05),
            (at(0.9, 9.85), 0.045),
            (at(2.2, 9.95), 0.04),
        ],
    );
    let [x, y, _] = LAMP_POST_LENS;
    shape.block(
        [x - 0.42, y + 0.03, -0.16],
        [x + 0.38, y + 0.13, 0.16],
        STEEL,
    );
    let before = shape.mesh.positions.len();
    shape.block([x - 0.33, y, -0.12], [x + 0.30, y + 0.03, 0.12], [1.0; 3]);
    for lens in &mut shape.mesh.uv2s[before..] {
        *lens = [1.0, 0.0];
    }
    shape
}

/// Glare around the lens, spread on the screen, and light on the road.
fn glow() -> Shape {
    let mut shape = Shape::default();
    let [x, y, _] = LAMP_POST_LENS;
    for pool in [false, true] {
        let first = shape.mesh.positions.len() as u32;
        for uv in [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]] {
            let p = if pool {
                Vec3::new(x + uv[0] * POOL, POOL_HEIGHT, -uv[1] * POOL)
            } else {
                Vec3::new(x, y - 0.04, 0.0)
            };
            shape.mesh.positions.push(p);
            shape.mesh.normals.push(Vec3::Y);
            shape.mesh.colors.push([1.0; 3]);
            shape.mesh.uvs.push(uv);
            shape.mesh.uv2s.push([f32::from(u8::from(pool)), 0.0]);
        }
        let square = [0, 1, 2, 0, 2, 3].map(|k| first + k);
        shape.mesh.indices.extend(square);
    }
    shape
}

pub fn mesh() -> Gd<Mesh> {
    let mut whole = ArrayMesh::new_gd();
    for (i, (shape, name)) in [(mast(), "street_lamp"), (glow(), "lamp_glow")]
        .into_iter()
        .enumerate()
    {
        let part = Surface::from(&shape.mesh).to_mesh();
        whole.add_surface_from_arrays(PrimitiveType::TRIANGLES, &part.surface_get_arrays(0));
        if let Some(m) = load_material(&format!("res://materials/{name}.tres")) {
            whole.surface_set_material(i as i32, &m);
        }
    }
    whole.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lens_hangs_at_the_end_of_the_arm() {
        let mesh = mast().mesh;
        let lens: Vec<Vec3> = mesh
            .positions
            .iter()
            .zip(&mesh.uv2s)
            .filter(|(_, uv)| uv[0] > 0.5)
            .map(|(p, _)| *p)
            .collect();
        let middle = lens.iter().sum::<Vec3>() / lens.len() as f32;
        assert!(middle.distance(Vec3::from(LAMP_POST_LENS)) < 0.05);
        let high = mesh.positions.iter().map(|p| p.y).fold(0.0, f32::max);
        assert!((9.8..10.2).contains(&high));
        assert!(mesh.indices.len() / 3 < 160);
    }
}
