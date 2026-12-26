//! Plain flat-faced shapes for bridge piers and guide posts.

use glam::Vec3;
use map_format::MeshData;

type Rgb = [f32; 3];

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
            self.mesh.colors.push(color);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_point_outwards() {
        let mut block = Shape::default();
        block.block([1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [1.0; 3]);
        let p = &block.mesh.positions;
        // Signed volume: positive when the faces point outwards.
        let volume: f32 = block
            .mesh
            .indices
            .chunks_exact(3)
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| p[i as usize]);
                a.dot(b.cross(c)) / 6.0
            })
            .sum();
        assert!((volume - 6.0).abs() < 1e-4);
    }
}
