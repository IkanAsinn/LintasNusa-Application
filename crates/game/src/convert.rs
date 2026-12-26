use godot::classes::ArrayMesh;
use godot::classes::mesh::{ArrayCustomFormat, ArrayFormat, ArrayType, PrimitiveType};
use godot::prelude::*;
use map_format::MeshData;

pub fn to_godot(v: glam::Vec3) -> Vector3 {
    Vector3::new(v.x, v.y, v.z)
}

pub fn to_glam(v: Vector3) -> glam::Vec3 {
    glam::Vec3::new(v.x, v.y, v.z)
}

pub fn quat_to_godot(q: glam::Quat) -> Quaternion {
    Quaternion::new(q.x, q.y, q.z, q.w)
}

pub fn quat_to_glam(q: Quaternion) -> glam::Quat {
    glam::Quat::from_xyzw(q.x, q.y, q.z, q.w).normalize()
}

/// Mesh data in Godot's types, ready to hand over. Building this is the slow
/// part and needs no engine call, so it runs on a worker thread.
#[derive(Default)]
pub struct Surface {
    positions: Vec<Vector3>,
    normals: Vec<Vector3>,
    colors: Vec<Color>,
    uvs: Vec<Vector2>,
    uv2s: Vec<Vector2>,
    /// Four numbers per vertex for the road shader, or nothing.
    rules: Vec<f32>,
    /// Metres to the end of the pavement, with the rules.
    margins: Vec<f32>,
    indices: Vec<i32>,
}

impl From<&MeshData> for Surface {
    fn from(m: &MeshData) -> Self {
        let pair = |v: &[f32; 2]| Vector2::new(v[0], v[1]);
        let is_road = m.rules.iter().any(|r| *r != [0.0; 4]) || m.margins.iter().any(|&d| d > 0.0);
        Self {
            positions: m.positions.iter().map(|&p| to_godot(p)).collect(),
            normals: m.normals.iter().map(|&n| to_godot(n)).collect(),
            // The shaders read texture weights where a mesh has them.
            colors: if m.blend.len() == m.positions.len() {
                m.blend
                    .iter()
                    .map(|c| Color::from_rgba(c[0], c[1], c[2], c[3]))
                    .collect()
            } else {
                m.colors
                    .iter()
                    .map(|c| Color::from_rgb(c[0], c[1], c[2]))
                    .collect()
            },
            uvs: m.uvs.iter().map(pair).collect(),
            uv2s: m.uv2s.iter().map(pair).collect(),
            rules: if is_road {
                m.rules.as_flattened().to_vec()
            } else {
                Vec::new()
            },
            margins: if is_road {
                m.margins.clone()
            } else {
                Vec::new()
            },
            // Godot's front faces are clockwise.
            indices: m
                .indices
                .chunks_exact(3)
                .flat_map(|t| [t[0] as i32, t[2] as i32, t[1] as i32])
                .collect(),
        }
    }
}

impl Surface {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn to_mesh(&self) -> Gd<ArrayMesh> {
        let mut arrays = VarArray::new();
        arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
        let mut set = |kind: ArrayType, data: Variant| arrays.set(kind.ord() as usize, &data);
        set(
            ArrayType::VERTEX,
            PackedVector3Array::from(self.positions.as_slice()).to_variant(),
        );
        set(
            ArrayType::NORMAL,
            PackedVector3Array::from(self.normals.as_slice()).to_variant(),
        );
        set(
            ArrayType::COLOR,
            PackedColorArray::from(self.colors.as_slice()).to_variant(),
        );
        set(
            ArrayType::TEX_UV,
            PackedVector2Array::from(self.uvs.as_slice()).to_variant(),
        );
        set(
            ArrayType::TEX_UV2,
            PackedVector2Array::from(self.uv2s.as_slice()).to_variant(),
        );
        set(
            ArrayType::INDEX,
            PackedInt32Array::from(self.indices.as_slice()).to_variant(),
        );
        let mut flags = ArrayFormat::default();
        if !self.rules.is_empty() {
            let data = PackedFloat32Array::from(self.rules.as_slice());
            arrays.set(ArrayType::CUSTOM0.ord() as usize, &data.to_variant());
            let data = PackedFloat32Array::from(self.margins.as_slice());
            arrays.set(ArrayType::CUSTOM1.ord() as usize, &data.to_variant());
            let four = ArrayCustomFormat::RGBA_FLOAT.ord() as u64;
            let one = ArrayCustomFormat::R_FLOAT.ord() as u64;
            flags = ArrayFormat::from_ord(
                four << ArrayFormat::CUSTOM0_SHIFT.ord() | one << ArrayFormat::CUSTOM1_SHIFT.ord(),
            );
        }
        let mut mesh = ArrayMesh::new_gd();
        mesh.add_surface_from_arrays_ex(PrimitiveType::TRIANGLES, &arrays)
            .flags(flags)
            .done();
        mesh
    }
}
