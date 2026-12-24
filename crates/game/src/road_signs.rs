//! Traffic signs of the loaded chunks. Everything is drawn here from simple
//! shapes: plates, arrows, posts and letters. The words are those of the
//! country the game plays in, whatever language the player reads.

use crate::convert::to_godot;
use crate::scenery::{flat_position, load_material, yaw_angle};
use crate::streamer::{OBSTACLE_LAYER, Streamer};
use geo::ChunkId;
use glam::{DVec2, Quat, Vec2, Vec3};
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::physics_server_3d::{BodyMode, BodyState};
use godot::classes::{
    ArrayMesh, Font, FontVariation, Material, MeshInstance3D, PhysicsServer3D, TextMesh, ThemeDb,
};
use godot::global::HorizontalAlignment;
use godot::prelude::*;
use map_format::{RoadSign, SignKind};
use std::f32::consts::{PI, TAU};

const DRAWN: f32 = 650.0;
/// Posts go on this far below the edge of the road.
const BURIED: f32 = 5.4;
/// Signs made per frame.
const PER_FRAME: usize = 2;
/// Lower edge of a board that hangs over the shoulder, and of one on the ground.
const OVERHEAD: f32 = 5.6;
const GROUND: f32 = 2.1;

const WHITE: Color = Color::from_rgb(0.92, 0.92, 0.90);
const GREEN: Color = Color::from_rgb(0.012, 0.19, 0.075);
const RED: Color = Color::from_rgb(0.62, 0.020, 0.024);
const BLUE: Color = Color::from_rgb(0.020, 0.095, 0.40);
const YELLOW: Color = Color::from_rgb(0.90, 0.56, 0.015);
const BLACK: Color = Color::from_rgb(0.012, 0.012, 0.012);
const ZINC: Color = Color::from_rgb(0.36, 0.37, 0.38);
/// Capital letters of the font as a share of its size.
const CAPITAL: f32 = 0.714;

/// A mesh with one colour per corner. Its face looks along +Z, back to the
/// drivers who come along -Z.
#[derive(Default)]
pub struct Plate {
    positions: Vec<Vector3>,
    normals: Vec<Vector3>,
    colors: Vec<Color>,
    indices: Vec<i32>,
}

/// Letters for boards: the font of the engine, half bold. Made bolder still, the
/// outlines of M, N, and W cross themselves and the letters go missing.
pub fn letter_font() -> Gd<Font> {
    let mut font = FontVariation::new_gd();
    if let Some(base) = ThemeDb::singleton().get_fallback_font() {
        font.set_base_font(&base);
    }
    font.upcast()
}

impl Plate {
    /// A convex shape. `turned` shows its back instead.
    fn face(&mut self, shape: &[Vec2], z: f32, color: Color, turned: bool) {
        let first = self.positions.len() as i32;
        let look = if turned { -1.0 } else { 1.0 };
        for p in shape {
            self.positions.push(Vector3::new(p.x, p.y, z));
            self.normals.push(Vector3::new(0.0, 0.0, look));
            self.colors.push(color);
        }
        let area: f32 = (0..shape.len())
            .map(|i| shape[i].perp_dot(shape[(i + 1) % shape.len()]))
            .sum();
        // Clockwise is the front.
        let swap = (area > 0.0) != turned;
        for i in 1..shape.len() as i32 - 1 {
            let (b, c) = if swap { (i + 1, i) } else { (i, i + 1) };
            self.indices.extend([first, first + b, first + c]);
        }
    }

    fn block(&mut self, low: Vec3, high: Vec3, color: Color) {
        let (c, h) = ((low + high) / 2.0, (high - low) / 2.0);
        for axis in 0..3 {
            for sign in [-1.0, 1.0] {
                let n =
                    Vec3::from_array(std::array::from_fn(|i| if i == axis { sign } else { 0.0 }));
                let u = Vec3::from_array([n.y, n.z, n.x]);
                let v = n.cross(u);
                let first = self.positions.len() as i32;
                for (a, b) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)] {
                    self.positions.push(to_godot(c + h * (n + u * a + v * b)));
                    self.normals.push(to_godot(n));
                    self.colors.push(color);
                }
                self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
            }
        }
    }

    /// A round tube standing up.
    fn post(&mut self, at: Vec2, from: f32, to: f32, radius: f32) {
        const SIDES: i32 = 10;
        let first = self.positions.len() as i32;
        for i in 0..=SIDES {
            let (sin, cos) = (i as f32 / SIDES as f32 * TAU).sin_cos();
            for y in [from, to] {
                self.positions
                    .push(Vector3::new(at.x + radius * cos, y, at.y + radius * sin));
                self.normals.push(Vector3::new(cos, 0.0, sin));
                self.colors.push(ZINC);
            }
        }
        for i in 0..SIDES {
            let k = first + 2 * i;
            self.indices.extend([k, k + 2, k + 1, k + 1, k + 2, k + 3]);
        }
    }

    /// A line of constant width through points, with square corners.
    fn stroke(&mut self, path: &[Vec2], wide: f32, z: f32, color: Color) {
        for w in path.windows(2) {
            let along = (w[1] - w[0]).normalize_or_zero();
            let side = along.perp() * wide / 2.0;
            self.face(
                &[w[0] - side, w[1] - side, w[1] + side, w[0] + side],
                z,
                color,
                false,
            );
        }
        for p in &path[1..path.len().max(2) - 1] {
            self.face(&circle(*p, wide / 2.0, 12), z, color, false);
        }
    }

    /// The same with a head at its end.
    fn arrow(&mut self, path: &[Vec2], wide: f32, z: f32, color: Color) {
        let n = path.len();
        let (tip, before) = (path[n - 1], path[n - 2]);
        let along = (tip - before).normalize_or_zero();
        let head = 2.4 * wide;
        let neck = tip - along * head * 0.9;
        let mut shaft = path.to_vec();
        shaft[n - 1] = neck;
        self.stroke(&shaft, wide, z, color);
        let side = along.perp() * head * 0.62;
        self.face(&[neck - side, tip, neck + side], z, color, false);
    }

    /// Writes one line around `at`; it gets smaller if it is too wide.
    /// Returns its width.
    pub fn write(
        &mut self,
        font: &Gd<Font>,
        text: &str,
        at: Vec3,
        capital: f32,
        most: f32,
        color: Color,
    ) -> f32 {
        const SIZE: i32 = 48;
        let mut mesh = TextMesh::new_gd();
        mesh.set_font(font);
        mesh.set_font_size(SIZE);
        mesh.set_pixel_size(capital / (CAPITAL * SIZE as f32));
        mesh.set_curve_step(2.0);
        mesh.set_depth(0.0);
        mesh.set_horizontal_alignment(HorizontalAlignment::CENTER);
        mesh.set_text(text);
        let arrays = mesh.surface_get_arrays(0);
        if arrays.is_empty() {
            return 0.0;
        }
        let list = |kind: ArrayType| arrays.at(kind.ord() as usize);
        let points = list(ArrayType::VERTEX).to::<PackedVector3Array>();
        let indices = list(ArrayType::INDEX).to::<PackedInt32Array>();
        let points = points.as_slice();
        let range = |pick: fn(&Vector3) -> f32| {
            let values = points.iter().map(pick);
            values.fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| {
                (a.min(v), b.max(v))
            })
        };
        let (left, right) = range(|p| p.x);
        if right <= left {
            return 0.0;
        }
        // Lines stand on the foot of their capitals, whatever hangs below.
        let size = (most / (right - left)).min(1.0);
        let middle = (left + right) / 2.0;
        let foot = self.foot(font, SIZE) * capital / (CAPITAL * SIZE as f32);
        let first = self.positions.len() as i32;
        for p in points {
            self.positions.push(Vector3::new(
                at.x + (p.x - middle) * size,
                at.y + (p.y - foot) * size - capital * size / 2.0,
                at.z,
            ));
            self.normals.push(Vector3::BACK);
            self.colors.push(color);
        }
        self.indices
            .extend(indices.as_slice().iter().map(|i| first + i));
        (right - left) * size
    }

    /// Where letters stand, in pixels from the middle of a line of text.
    fn foot(&self, font: &Gd<Font>, size: i32) -> f32 {
        let above = font.get_ascent_ex().font_size(size).done();
        let below = font.get_descent_ex().font_size(size).done();
        (below - above) / 2.0
    }

    pub fn to_mesh(&self) -> Option<Gd<ArrayMesh>> {
        if self.indices.is_empty() {
            return None;
        }
        let mut arrays = VarArray::new();
        arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
        let mut set = |kind: ArrayType, data: Variant| arrays.set(kind.ord() as usize, &data);
        let positions = PackedVector3Array::from(self.positions.as_slice());
        let normals = PackedVector3Array::from(self.normals.as_slice());
        set(ArrayType::VERTEX, positions.to_variant());
        set(ArrayType::NORMAL, normals.to_variant());
        let colors = PackedColorArray::from(self.colors.as_slice());
        set(ArrayType::COLOR, colors.to_variant());
        let indices = PackedInt32Array::from(self.indices.as_slice());
        set(ArrayType::INDEX, indices.to_variant());
        let mut mesh = ArrayMesh::new_gd();
        mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
        Some(mesh)
    }

    /// Rounded board with a white line near its edge, around (x, y).
    fn board(&mut self, at: Vec2, size: Vec2, color: Color, line: Color) {
        self.face(&rounded(at, size, 0.10), 0.0, line, false);
        self.face(&rounded(at, size, 0.10), -0.03, ZINC, true);
        let inner = size - 0.07;
        self.face(&rounded(at, inner, 0.08), 0.004, color, false);
    }
}

fn circle(at: Vec2, radius: f32, sides: usize) -> Vec<Vec2> {
    let corner = |i: usize| Vec2::from_angle(i as f32 / sides as f32 * TAU);
    (0..sides).map(|i| at + corner(i) * radius).collect()
}

fn rounded(at: Vec2, size: Vec2, radius: f32) -> Vec<Vec2> {
    let inner = size / 2.0 - radius;
    let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    corners
        .iter()
        .enumerate()
        .flat_map(|(k, &(x, y))| {
            (0..=4).map(move |i| {
                let angle = (k as f32 + i as f32 / 4.0) * PI / 2.0;
                at + inner * Vec2::new(x, y) + Vec2::from_angle(angle) * radius
            })
        })
        .collect()
}

fn kilometres(metres: u16) -> String {
    if metres >= 1000 && metres.is_multiple_of(1000) {
        format!("{} km", metres / 1000)
    } else {
        format!("{metres} m")
    }
}

/// One row of a board.
struct Row<'a> {
    text: &'a str,
    capital: f32,
}

/// Rows below each other in the middle of a green board of the given width.
/// Returns the height of the board, whose lower edge is at `low`.
fn list(plate: &mut Plate, font: &Gd<Font>, rows: &[Row], x: f32, low: f32, wide: f32) -> f32 {
    const GAP: f32 = 0.62;
    let height: f32 = rows.iter().map(|r| r.capital * (1.0 + GAP)).sum::<f32>() + 0.30;
    plate.board(
        Vec2::new(x, low + height / 2.0),
        Vec2::new(wide, height),
        GREEN,
        WHITE,
    );
    let mut y = low + height - 0.15;
    for r in rows {
        y -= r.capital * (0.5 + GAP / 2.0);
        let at = Vec3::new(x, y, 0.010);
        plate.write(font, r.text, at, r.capital, wide - 0.40, WHITE);
        y -= r.capital * (0.5 + GAP / 2.0);
    }
    height
}

/// A mast on the left with an arm that carries a board over the shoulder.
fn mast(plate: &mut Plate, wide: f32, height: f32) {
    let top = OVERHEAD + height;
    plate.post(Vec2::new(0.0, -0.16), -BURIED, top - 0.2, 0.135);
    for y in [OVERHEAD + 0.25 * height, OVERHEAD + 0.75 * height] {
        plate.block(
            Vec3::new(-0.05, y - 0.06, -0.20),
            Vec3::new(wide - 0.1, y + 0.06, -0.08),
            ZINC,
        );
    }
    for x in [0.25 * wide, 0.75 * wide] {
        plate.block(
            Vec3::new(x - 0.04, OVERHEAD + 0.1, -0.08),
            Vec3::new(x + 0.04, top - 0.1, -0.03),
            ZINC,
        );
    }
}

fn draw(sign: &RoadSign, font: &Gd<Font>) -> Plate {
    let mut plate = Plate::default();
    let empty = String::new();
    let line = |i: usize| sign.lines.get(i).unwrap_or(&empty).as_str();
    let post = Vec2::new(0.0, -0.075);
    match sign.kind {
        SignKind::SpeedLimit | SignKind::LeastSpeed => {
            let (at, r) = (Vec2::new(0.0, 2.55), 0.45);
            plate.post(post, -BURIED, 2.95, 0.04);
            let limit = sign.kind == SignKind::SpeedLimit;
            let (rim, middle, ink) = if limit {
                (RED, WHITE, BLACK)
            } else {
                (WHITE, BLUE, WHITE)
            };
            plate.face(&circle(at, r, 40), 0.0, rim, false);
            plate.face(&circle(at, r, 40), -0.03, ZINC, true);
            let inner = if limit { 0.80 } else { 0.94 };
            plate.face(&circle(at, r * inner, 40), 0.004, middle, false);
            let text = sign.value.to_string();
            plate.write(font, &text, at.extend(0.010), 0.34, 1.25 * r, ink);
        }
        SignKind::BendLeft | SignKind::BendRight | SignKind::BendsLeft | SignKind::BendsRight => {
            let at = Vec2::new(0.0, 2.60);
            let side = 0.90 * std::f32::consts::SQRT_2 / 2.0;
            let diamond = |s: f32| {
                [(s, 0.0), (0.0, s), (-s, 0.0), (0.0, -s)].map(|(x, y)| at + Vec2::new(x, y))
            };
            plate.post(post, -BURIED, 2.95, 0.04);
            plate.face(&diamond(side), 0.0, YELLOW, false);
            plate.face(&diamond(side), -0.03, ZINC, true);
            plate.face(&diamond(side * 0.955), 0.003, BLACK, false);
            plate.face(&diamond(side * 0.915), 0.006, YELLOW, false);
            let left = matches!(sign.kind, SignKind::BendLeft | SignKind::BendsLeft);
            let single: &[(f32, f32)] =
                &[(0.10, -0.32), (0.10, -0.02), (0.04, 0.10), (-0.26, 0.24)];
            let double: &[(f32, f32)] = &[
                (0.02, -0.36),
                (0.02, -0.20),
                (-0.13, -0.04),
                (-0.13, 0.04),
                (0.02, 0.17),
                (0.02, 0.38),
            ];
            let both = matches!(sign.kind, SignKind::BendsLeft | SignKind::BendsRight);
            let turn = if left { 1.0 } else { -1.0 };
            let path: Vec<Vec2> = if both { double } else { single }
                .iter()
                .map(|&(x, y)| at + Vec2::new(x * turn, y))
                .collect();
            plate.arrow(&path, 0.095, 0.010, BLACK);
        }
        SignKind::ExitAhead | SignKind::Distances | SignKind::TollAhead => {
            let wide = 4.5;
            let away = kilometres(sign.value);
            let number = format!("KELUAR {}", line(0));
            let mut rows: Vec<Row> = Vec::new();
            let mut row = |text, capital| rows.push(Row { text, capital });
            match sign.kind {
                SignKind::ExitAhead => {
                    row(number.trim(), 0.28);
                    if !line(1).is_empty() {
                        row(line(1), 0.40);
                    }
                    for i in 2..sign.lines.len() {
                        row(line(i), 0.30);
                    }
                    row(&away, 0.34);
                }
                SignKind::TollAhead => {
                    row("GERBANG TOL", 0.34);
                    if !line(0).is_empty() {
                        row(line(0), 0.42);
                    }
                    row(&away, 0.34);
                }
                _ => {}
            }
            if sign.kind == SignKind::Distances {
                table(&mut plate, font, &sign.lines, wide);
            } else {
                let height = list(&mut plate, font, &rows, wide / 2.0, OVERHEAD, wide);
                mast(&mut plate, wide, height);
            }
        }
        SignKind::Exit | SignKind::GuideLeft | SignKind::GuideRight => {
            let gore = sign.kind == SignKind::Exit;
            let number = format!("KELUAR {}", line(0));
            let mut rows: Vec<Row> = Vec::new();
            if gore {
                rows.push(Row {
                    text: number.trim(),
                    capital: 0.26,
                });
            }
            let from = usize::from(gore);
            for i in from..sign.lines.len().min(from + if gore { 2 } else { 3 }) {
                if !line(i).is_empty() {
                    rows.push(Row {
                        text: line(i),
                        capital: if gore { 0.28 } else { 0.22 },
                    });
                }
            }
            // The arrow stands above the words.
            let wide = 2.5;
            let height = list(&mut plate, font, &rows, 0.0, GROUND, wide);
            let top = GROUND + height + 0.42;
            plate.board(Vec2::new(0.0, top), Vec2::new(1.1, 0.84), GREEN, WHITE);
            let turn = if sign.kind == SignKind::GuideRight {
                1.0
            } else {
                -1.0
            };
            let ends = [(-0.20, -0.24), (0.20, 0.24)];
            let path = ends.map(|(x, y)| Vec2::new(x * turn, top + y));
            plate.arrow(&path, 0.11, 0.010, WHITE);
            for x in [-0.8, 0.8] {
                plate.post(Vec2::new(x, -0.09), -BURIED, GROUND + height - 0.1, 0.045);
            }
        }
        SignKind::KmPost => {
            let at = Vec2::new(0.0, 1.35);
            plate.post(post, -BURIED, 1.6, 0.035);
            plate.board(at, Vec2::new(0.58, 0.72), GREEN, WHITE);
            let up = Vec3::new(0.0, at.y + 0.17, 0.010);
            plate.write(font, "KM", up, 0.14, 0.44, WHITE);
            let up = Vec3::new(0.0, at.y - 0.12, 0.010);
            plate.write(font, &sign.value.to_string(), up, 0.25, 0.46, WHITE);
        }
    }
    plate
}

/// Names on the left and kilometres on the right.
fn table(plate: &mut Plate, font: &Gd<Font>, lines: &[String], wide: f32) {
    let rows = lines.len() / 2;
    let step = 0.58;
    let height = step * rows as f32 + 0.30;
    let at = Vec2::new(wide / 2.0, OVERHEAD + height / 2.0);
    plate.board(at, Vec2::new(wide, height), GREEN, WHITE);
    for (i, pair) in lines.chunks_exact(2).enumerate() {
        let y = OVERHEAD + height - 0.15 - step * (i as f32 + 0.5);
        let name = Vec3::new(1.85, y, 0.010);
        plate.write(font, &pair[0], name, 0.32, 3.0, WHITE);
        let away = Vec3::new(3.95, y, 0.010);
        plate.write(font, &pair[1], away, 0.32, 0.8, WHITE);
    }
    mast(plate, wide, height);
}

struct Group {
    chunk: ChunkId,
    root: Gd<Node3D>,
    body: Rid,
}

pub struct RoadSigns {
    parent: Gd<Node3D>,
    paint: Option<Gd<Material>>,
    font: Gd<Font>,
    post: Rid,
    space: Rid,
    chunks: Vec<ChunkId>,
    groups: Vec<Group>,
    /// Signs that still have to be made, nearest first.
    waiting: Vec<(ChunkId, RoadSign)>,
}

impl RoadSigns {
    pub fn new(parent: Gd<Node3D>, space: Rid) -> Self {
        let mut server = PhysicsServer3D::singleton();
        let post = server.cylinder_shape_create();
        let size = vdict! { "radius" => 0.08, "height" => 4.0 };
        server.shape_set_data(post, &size.to_variant());
        Self {
            parent,
            paint: load_material("res://materials/road_sign.tres"),
            font: letter_font(),
            post,
            space,
            chunks: Vec::new(),
            groups: Vec::new(),
            waiting: Vec::new(),
        }
    }

    pub fn update(&mut self, streamer: &Streamer, eye: DVec2, origin: DVec2) {
        let mut chunks: Vec<ChunkId> = streamer.signs().map(|(id, _)| id).collect();
        chunks.sort_unstable_by_key(|id| (id.x, id.y));
        chunks.dedup();
        if chunks != self.chunks {
            self.follow(streamer, &chunks, origin);
            let away = |s: &(ChunkId, RoadSign)| {
                let at = s.1.position.to_world(s.0.origin());
                at.plane().distance_squared(eye)
            };
            self.waiting.sort_by(|a, b| away(b).total_cmp(&away(a)));
            self.chunks = chunks;
        }
        for _ in 0..PER_FRAME {
            let Some((chunk, sign)) = self.waiting.pop() else {
                break;
            };
            self.stand(chunk, &sign);
        }
    }

    fn follow(&mut self, streamer: &Streamer, chunks: &[ChunkId], origin: DVec2) {
        let mut server = PhysicsServer3D::singleton();
        self.waiting.retain(|(id, _)| chunks.contains(id));
        self.groups.retain_mut(|g| {
            let keep = chunks.contains(&g.chunk);
            if !keep {
                g.root.queue_free();
                server.free_rid(g.body);
            }
            keep
        });
        for &chunk in chunks.iter().filter(|c| !self.chunks.contains(c)) {
            let root = Node3D::new_alloc();
            self.parent.add_child(&root);
            let body = server.body_create();
            server.body_set_mode(body, BodyMode::STATIC);
            server.body_set_collision_layer(body, OBSTACLE_LAYER);
            server.body_set_collision_mask(body, 0);
            for (_, sign) in streamer.signs().filter(|s| s.0 == chunk) {
                let foot = to_godot(sign.position.to_local());
                server
                    .body_add_shape_ex(body, self.post)
                    .transform(Transform3D::new(Basis::IDENTITY, foot))
                    .done();
                self.waiting.push((chunk, sign.clone()));
            }
            server.body_set_space(body, self.space);
            let mut group = Group { chunk, root, body };
            group.place(origin);
            self.groups.push(group);
        }
    }

    fn stand(&mut self, chunk: ChunkId, sign: &RoadSign) {
        let Some(group) = self.groups.iter_mut().find(|g| g.chunk == chunk) else {
            return;
        };
        let Some(mut mesh) = draw(sign, &self.font).to_mesh() else {
            return;
        };
        if let Some(paint) = &self.paint {
            mesh.surface_set_material(0, paint);
        }
        let mut node = MeshInstance3D::new_alloc();
        node.set_mesh(&mesh);
        node.set_position(to_godot(sign.position.to_local()));
        let turn = Quat::from_rotation_y(-yaw_angle(sign.yaw));
        node.set_quaternion(crate::convert::quat_to_godot(turn));
        node.set_visibility_range_end(DRAWN);
        group.root.add_child(&node);
    }

    pub fn move_to_origin(&mut self, origin: DVec2) {
        self.groups.iter_mut().for_each(|g| g.place(origin));
    }
}

impl Group {
    fn place(&mut self, origin: DVec2) {
        let position = flat_position(self.chunk.origin(), origin);
        self.root.set_position(position);
        PhysicsServer3D::singleton().body_set_state(
            self.body,
            BodyState::TRANSFORM,
            &Transform3D::new(Basis::IDENTITY, position).to_variant(),
        );
    }
}

impl Drop for RoadSigns {
    fn drop(&mut self) {
        let mut server = PhysicsServer3D::singleton();
        for group in &self.groups {
            server.free_rid(group.body);
        }
        server.free_rid(self.post);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_kilometres_are_written_as_such() {
        assert_eq!(kilometres(1000), "1 km");
        assert_eq!(kilometres(500), "500 m");
        assert_eq!(kilometres(1500), "1500 m");
    }

    #[test]
    fn rounded_boards_are_convex_and_as_large_as_asked() {
        let shape = rounded(Vec2::new(1.0, 2.0), Vec2::new(4.0, 2.0), 0.1);
        let n = shape.len();
        for i in 0..n {
            let (a, b, c) = (shape[i], shape[(i + 1) % n], shape[(i + 2) % n]);
            assert!((b - a).perp_dot(c - b) >= -1e-6);
        }
        let high = shape.iter().fold(Vec2::MIN, |m, p| m.max(*p));
        assert!((high - Vec2::new(3.0, 3.0)).length() < 1e-5);
    }
}
