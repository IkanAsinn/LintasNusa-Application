use crate::UNIT;
use glam::Vec3;

/// Base cells along one chunk edge.
pub const BASE_CELLS: usize = 64;
/// Base vertices along one chunk edge.
pub const BASE_VERTS: usize = BASE_CELLS + 1;
/// Metres between base heights.
pub const BASE_SPACING: f64 = 8.0;
/// Subdivision of a refined cell.
pub const FINE_PER_CELL: usize = 4;
pub const FINE_VERTS: usize = FINE_PER_CELL + 1;
/// Metres between heights inside a refined cell.
pub const FINE_SPACING: f64 = BASE_SPACING / FINE_PER_CELL as f64;

/// Which base cells are refined, including a one-cell ring around the chunk so
/// both sides of a chunk edge make the same choice. Indices run from -1 to 64.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefinedMask {
    bits: Vec<u8>,
}

const MASK_SIDE: usize = BASE_CELLS + 2;
const MASK_BYTES: usize = (MASK_SIDE * MASK_SIDE).div_ceil(8);

impl Default for RefinedMask {
    fn default() -> Self {
        Self {
            bits: vec![0; MASK_BYTES],
        }
    }
}

impl RefinedMask {
    pub const BYTES: usize = MASK_BYTES;

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        (bytes.len() == MASK_BYTES).then(|| Self {
            bits: bytes.to_vec(),
        })
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bits
    }

    fn index(x: i32, y: i32) -> usize {
        debug_assert!((-1..=64).contains(&x) && (-1..=64).contains(&y));
        (y + 1) as usize * MASK_SIDE + (x + 1) as usize
    }

    pub fn get(&self, x: i32, y: i32) -> bool {
        let i = Self::index(x, y);
        self.bits[i / 8] >> (i % 8) & 1 == 1
    }

    pub fn set(&mut self, x: i32, y: i32) {
        let i = Self::index(x, y);
        self.bits[i / 8] |= 1 << (i % 8);
    }
}

/// 2 m heights replacing one 8 m cell near a road.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainPatch {
    pub cell: [u8; 2],
    /// Row-major from the south-west, in [`UNIT`]s.
    pub heights: [i32; FINE_VERTS * FINE_VERTS],
    pub normals: [[i8; 2]; FINE_VERTS * FINE_VERTS],
}

/// Ground of one chunk. Arrays are row-major from the south-west corner.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainTile {
    pub heights: Vec<i32>,
    pub normals: Vec<[i8; 2]>,
    /// Land class per base vertex, see [`crate::land`].
    pub classes: Vec<u8>,
    pub refined: RefinedMask,
    /// Sorted by cell (north, then east). One entry per refined cell in the chunk.
    pub patches: Vec<TerrainPatch>,
}

/// Packs an upward unit normal as its east and north components.
pub fn pack_normal(east: f64, north: f64) -> [i8; 2] {
    [
        (east * 127.0).round().clamp(-127.0, 127.0) as i8,
        (north * 127.0).round().clamp(-127.0, 127.0) as i8,
    ]
}

/// Engine-space normal (`+X` east, `+Y` up, `-Z` north).
pub fn unpack_normal(n: [i8; 2]) -> Vec3 {
    let e = f32::from(n[0]) / 127.0;
    let north = f32::from(n[1]) / 127.0;
    Vec3::new(e, (1.0 - e * e - north * north).max(0.0025).sqrt(), -north).normalize()
}

impl TerrainTile {
    pub fn base(&self, x: usize, y: usize) -> i32 {
        self.heights[y * BASE_VERTS + x]
    }

    pub fn patch(&self, x: usize, y: usize) -> Option<&TerrainPatch> {
        let key = (y as u8, x as u8);
        self.patches
            .binary_search_by_key(&key, |p| (p.cell[1], p.cell[0]))
            .ok()
            .map(|i| &self.patches[i])
    }

    /// Fine heights as drawn: vertices on an edge shared with a coarse cell are
    /// interpolated from the cell corners, so the edge stays closed.
    /// Values are in quarter units to stay exact.
    pub fn patch_heights_drawn(&self, patch: &TerrainPatch) -> [i32; FINE_VERTS * FINE_VERTS] {
        const N: usize = FINE_PER_CELL;
        let [cx, cy] = patch.cell.map(i32::from);
        let mut h = patch.heights.map(|v| v * N as i32);
        let at = |x: usize, y: usize| y * FINE_VERTS + x;
        let mut lerp_edge = |a: usize, b: usize, step: usize| {
            for i in 1..N {
                h[a + step * i] = patch.heights[a] * (N - i) as i32 + patch.heights[b] * i as i32;
            }
        };
        if !self.refined.get(cx, cy - 1) {
            lerp_edge(at(0, 0), at(N, 0), 1);
        }
        if !self.refined.get(cx, cy + 1) {
            lerp_edge(at(0, N), at(N, N), 1);
        }
        if !self.refined.get(cx - 1, cy) {
            lerp_edge(at(0, 0), at(0, N), FINE_VERTS);
        }
        if !self.refined.get(cx + 1, cy) {
            lerp_edge(at(N, 0), at(N, N), FINE_VERTS);
        }
        h
    }

    /// Does a coarse cell touch a refined one, and so need a fan of triangles?
    pub fn is_transition(&self, x: usize, y: usize) -> bool {
        let (x, y) = (x as i32, y as i32);
        !self.refined.get(x, y)
            && [(0, -1), (0, 1), (-1, 0), (1, 0)]
                .iter()
                .any(|(dx, dy)| self.refined.get(x + dx, y + dy))
    }

    /// Height of the drawn triangle surface, in metres. `east` and `north` are
    /// metres from the chunk's south-west corner and are clamped to it.
    pub fn height_at(&self, east: f64, north: f64) -> f64 {
        let max = BASE_CELLS as f64;
        let gx = (east / BASE_SPACING).clamp(0.0, max);
        let gy = (north / BASE_SPACING).clamp(0.0, max);
        let cx = (gx as usize).min(BASE_CELLS - 1);
        let cy = (gy as usize).min(BASE_CELLS - 1);
        let (fx, fy) = (gx - cx as f64, gy - cy as f64);

        if let Some(patch) = self.patch(cx, cy) {
            let n = FINE_PER_CELL as f64;
            let h = self.patch_heights_drawn(patch);
            let sx = ((fx * n) as usize).min(FINE_PER_CELL - 1);
            let sy = ((fy * n) as usize).min(FINE_PER_CELL - 1);
            let at = |x: usize, y: usize| f64::from(h[y * FINE_VERTS + x]) * UNIT / n;
            return split_quad(
                [
                    at(sx, sy),
                    at(sx + 1, sy),
                    at(sx, sy + 1),
                    at(sx + 1, sy + 1),
                ],
                fx * n - sx as f64,
                fy * n - sy as f64,
            );
        }
        let at = |x: usize, y: usize| f64::from(self.base(x, y)) * UNIT;
        let quad = [
            at(cx, cy),
            at(cx + 1, cy),
            at(cx, cy + 1),
            at(cx + 1, cy + 1),
        ];
        if self.is_transition(cx, cy) {
            return fan_height(quad, fx, fy);
        }
        split_quad(quad, fx, fy)
    }
}

/// Quad split along the south-west to north-east diagonal. Heights are SW, SE, NW, NE.
fn split_quad([sw, se, nw, ne]: [f64; 4], fx: f64, fy: f64) -> f64 {
    if fx >= fy {
        sw + (se - sw) * fx + (ne - se) * fy
    } else {
        sw + (nw - sw) * fy + (ne - nw) * fx
    }
}

/// Quad split into four triangles around its centre.
fn fan_height([sw, se, nw, ne]: [f64; 4], fx: f64, fy: f64) -> f64 {
    let c = (sw + se + nw + ne) / 4.0;
    let (dx, dy) = (fx - 0.5, fy - 0.5);
    // Edge the point lies towards, as heights at the low and high end of that edge.
    let (low, high, out, side) = if dx.abs() >= dy.abs() {
        let (l, h) = if dx > 0.0 { (se, ne) } else { (sw, nw) };
        (l, h, dx.abs(), dy)
    } else {
        let (l, h) = if dy > 0.0 { (nw, ne) } else { (sw, se) };
        (l, h, dy.abs(), dx)
    };
    let edge_middle = (low + high) / 2.0;
    c + (edge_middle - c) * out * 2.0 + (high - low) * side
}
