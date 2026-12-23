//! Binary glTF export, for checking chunks in Blender or moving to another engine.

use crate::Result;
use glam::Vec3;
use map_format::{
    BASE_CELLS, BASE_SPACING, Chunk, MeshData, UNIT, bridge_sides_mesh, junction_mesh, road_mesh,
    terrain_mesh,
};
use serde_json::{Value, json};

/// All chunks in one file. The first chunk's south-west corner is the origin.
pub fn export(chunks: &[Chunk]) -> Result<Vec<u8>> {
    let Some(first) = chunks.first() else {
        return Err("no chunks to export".into());
    };
    let mut g = Glb::default();
    for chunk in chunks {
        let d = chunk.id.origin() - first.id.origin();
        let at = [d.x as f32, 0.0, -d.y as f32];
        let mut road = MeshData::default();
        for strip in &chunk.roads {
            road.append(&road_mesh(strip));
            road.append(&bridge_sides_mesh(strip));
        }
        for patch in &chunk.junctions {
            road.append(&junction_mesh(patch));
        }
        g.add(
            &format!("terrain_{}", chunk.id),
            &terrain_mesh(&chunk.terrain),
            at,
        );
        g.add(&format!("road_{}", chunk.id), &road, at);
        g.add(&format!("water_{}", chunk.id), &water_mesh(chunk), at);
    }
    Ok(g.finish(chunks.iter().any(|c| c.synthetic)))
}

fn water_mesh(chunk: &Chunk) -> MeshData {
    let mut m = MeshData::default();
    for w in &chunk.water {
        let up = (f64::from(w.level) * UNIT) as f32;
        for (y, row) in w.cells.iter().enumerate() {
            for x in (0..BASE_CELLS).filter(|x| row >> x & 1 == 1) {
                let base = m.positions.len() as u32;
                for (dx, dy) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                    let s = BASE_SPACING as f32;
                    m.positions
                        .push(Vec3::new((x + dx) as f32 * s, up, -((y + dy) as f32) * s));
                    m.normals.push(Vec3::Y);
                    m.colors.push([0.10, 0.32, 0.42, 1.0]);
                }
                m.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
            }
        }
    }
    m
}

#[derive(Default)]
struct Glb {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    meshes: Vec<Value>,
    nodes: Vec<Value>,
}

impl Glb {
    /// `target` is the glTF buffer kind: 34962 for vertices, 34963 for indices.
    fn accessor(&mut self, bytes: &[u8], count: usize, kind: Value, target: u32) -> usize {
        self.views.push(json!({
            "buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len(), "target": target
        }));
        self.bin.extend(bytes);
        let mut accessor = kind;
        accessor["bufferView"] = json!(self.views.len() - 1);
        accessor["count"] = json!(count);
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn add(&mut self, name: &str, m: &MeshData, translation: [f32; 3]) {
        if m.is_empty() {
            return;
        }
        let bytes3 = |v: &[Vec3]| -> Vec<u8> {
            v.iter()
                .flat_map(|p| p.to_array())
                .flat_map(f32::to_le_bytes)
                .collect()
        };
        let low = m.positions.iter().copied().fold(Vec3::INFINITY, Vec3::min);
        let high = m
            .positions
            .iter()
            .copied()
            .fold(Vec3::NEG_INFINITY, Vec3::max);
        let n = m.positions.len();
        let position = self.accessor(
            &bytes3(&m.positions),
            n,
            json!({"componentType": 5126, "type": "VEC3", "min": low.to_array(), "max": high.to_array()}),
            34962,
        );
        let vec3 = json!({"componentType": 5126, "type": "VEC3"});
        let normal = self.accessor(&bytes3(&m.normals), n, vec3.clone(), 34962);
        let color: Vec<u8> = m
            .colors
            .iter()
            .flat_map(|c| [c[0], c[1], c[2]].map(srgb_to_linear))
            .flat_map(f32::to_le_bytes)
            .collect();
        let color = self.accessor(&color, n, vec3, 34962);
        let index: Vec<u8> = m.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let index = self.accessor(
            &index,
            m.indices.len(),
            json!({"componentType": 5125, "type": "SCALAR"}),
            34963,
        );
        self.meshes.push(json!({"name": name, "primitives": [{
            "attributes": {"POSITION": position, "NORMAL": normal, "COLOR_0": color},
            "indices": index, "material": 0
        }]}));
        self.nodes.push(json!({
            "name": name, "mesh": self.meshes.len() - 1, "translation": translation
        }));
    }

    fn finish(mut self, synthetic: bool) -> Vec<u8> {
        let doc = json!({
            "asset": {"version": "2.0", "generator": "Lintas Nusa map-builder",
                      "extras": {"synthetic": synthetic}},
            "scene": 0,
            "scenes": [{"nodes": (0..self.nodes.len()).collect::<Vec<_>>()}],
            "nodes": self.nodes, "meshes": self.meshes,
            "materials": [{"name": "vertex_color", "pbrMetallicRoughness":
                {"metallicFactor": 0.0, "roughnessFactor": 0.95}}],
            "accessors": self.accessors, "bufferViews": self.views,
            "buffers": [{"byteLength": self.bin.len()}],
        });
        let mut text = doc.to_string().into_bytes();
        text.resize(text.len().next_multiple_of(4), b' ');
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        let total = 12 + 8 + text.len() + 8 + self.bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend(b"glTF");
        out.extend(2u32.to_le_bytes());
        out.extend((total as u32).to_le_bytes());
        for (tag, data) in [(b"JSON", &text), (b"BIN\0", &self.bin)] {
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(tag);
            out.extend(data);
        }
        out
    }
}

/// glTF wants linear vertex colours.
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        libm::powf((c + 0.055) / 1.055, 2.4)
    }
}
