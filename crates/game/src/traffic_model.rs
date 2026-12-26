//! How the vehicles of others are drawn. Each kind takes the model that the
//! player can drive, without the cabin, and joins its parts into one mesh.

use crate::car::Model;
use crate::car_model::{
    CAR_PART, LAMPS, coat_look, ground_shade, material, rim_look, tailgates, textured,
};
use crate::convert::{to_glam, to_godot};
use crate::custom::{Look, Slot};
use crate::machine::Params;
use crate::vehicles::{self, BikeFit, Fit, Sticker};
use glam::Vec3;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, Decal, ImporterMesh, Label3D, Material, Mesh, MeshInstance3D, ShaderMaterial,
    Texture2D,
};
use godot::prelude::*;

/// Shared by all vehicles. Behind the film nobody sees that the cabin is empty.
const FILM: f32 = 0.9;
/// Not drawn: hidden behind the film, or too small to be missed.
const LEFT_OUT: [&str; 4] = ["Lining", "Cabin", "Dials", "SteeringWheel"];
/// Words on the rear window can be read up to here.
const STICKER_M: f32 = 45.0;
const SHADE_M: f32 = 90.0;
/// Numbers on `plates.webp`: columns, rows, and the first row for hire.
const PLATES: [u64; 3] = [4, 8, 6];
/// What riders wear, in sRGB. `car_part.gdshader` tells the cloth by `CLOTH`.
const JACKETS: [[f32; 3]; 8] = [
    [0.19, 0.19, 0.20],
    [0.12, 0.16, 0.27],
    [0.38, 0.39, 0.40],
    [0.36, 0.10, 0.11],
    [0.30, 0.31, 0.19],
    [0.14, 0.33, 0.21],
    [0.55, 0.47, 0.36],
    [0.24, 0.34, 0.47],
];
const TROUSERS: [[f32; 3]; 5] = [
    [0.22, 0.27, 0.34],
    [0.13, 0.13, 0.14],
    [0.46, 0.40, 0.31],
    [0.31, 0.31, 0.32],
    [0.33, 0.42, 0.53],
];
/// Roughness of the cloth in `bikekit.py`, and what then stands for its metal.
const CLOTH: [(f32, f32); 2] = [(0.70, -1.0), (0.88, -2.0)];
/// Parts of a rider with cloth on them.
const DRESSED: [&str; 5] = ["Torso", "UpperArm", "Forearm", "Thigh", "Shin"];

/// What a vehicle shows, as the lamp shaders take it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signals {
    /// Main beam, left turn, right turn, and how much they outshine the day.
    pub front: [f32; 4],
    /// Tail, brake, reverse.
    pub back: [f32; 3],
}

struct Wheel {
    mesh: Gd<Mesh>,
    /// The bright side of a rim is modelled for the right.
    turned: Basis,
    hub: Vec3,
    radius: f32,
}

/// Everything that vehicles of one kind have in common.
pub struct Design {
    mesh: Gd<ArrayMesh>,
    /// Materials by surface, and whether each vehicle has its own paint there.
    skins: Vec<(Gd<Material>, bool)>,
    rims: Gd<ShaderMaterial>,
    wheels: Vec<Wheel>,
    shade: Gd<Decal>,
    sticker: Option<Sticker>,
    /// Width, height and length, with the rider.
    pub size: [f32; 3],
    /// The road under the vehicle.
    pub ground: f32,
    /// Behind the centre of mass, front and rear.
    pub axles: [f32; 2],
    pub track: f32,
    pub beam: Vec3,
    pub is_bike: bool,
    pub params: Params,
    /// Shells of vehicles that have left.
    unused: Vec<Shell>,
}

/// One vehicle as it is drawn.
pub struct Shell {
    pub root: Gd<Node3D>,
    body: Gd<MeshInstance3D>,
    coats: Vec<Gd<ShaderMaterial>>,
    rims: Gd<ShaderMaterial>,
    wheels: Vec<Gd<MeshInstance3D>>,
    sticker: Option<Gd<Label3D>>,
    signals: Option<Signals>,
}

/// Triangles that share a material.
#[derive(Default)]
struct Bundle {
    positions: PackedVector3Array,
    normals: PackedVector3Array,
    colors: PackedColorArray,
    uvs: PackedVector2Array,
    uv2s: PackedVector2Array,
    indices: PackedInt32Array,
}

impl Bundle {
    /// `lamp` replaces the colours.
    fn add(&mut self, mesh: &Gd<Mesh>, at: Transform3D, lamp: Option<Color>, dressed: bool) {
        for surface in 0..mesh.get_surface_count() {
            let arrays = mesh.surface_get_arrays(surface);
            let positions: PackedVector3Array = part(&arrays, ArrayType::VERTEX);
            let count = positions.len();
            let first = self.positions.len() as i32;
            let normals: PackedVector3Array = part(&arrays, ArrayType::NORMAL);
            for p in positions.as_slice() {
                self.positions.push(at * *p);
            }
            for i in 0..count {
                let n = normals.get(i).unwrap_or(Vector3::UP);
                self.normals.push((at.basis * n).normalized());
            }
            let colors: PackedColorArray = part(&arrays, ArrayType::COLOR);
            let uvs: PackedVector2Array = part(&arrays, ArrayType::TEX_UV);
            let uv2s: PackedVector2Array = part(&arrays, ArrayType::TEX_UV2);
            for i in 0..count {
                let color = lamp.or(colors.get(i)).unwrap_or(Color::WHITE);
                self.colors.push(color);
                self.uvs.push(uvs.get(i).unwrap_or_default());
                let mut finish = uv2s.get(i).unwrap_or_default();
                let cloth = CLOTH.iter().find(|c| (c.0 - finish.x).abs() < 0.01);
                if let (true, Some(cloth)) = (dressed && finish.y < 0.01, cloth) {
                    finish.y = cloth.1;
                }
                self.uv2s.push(finish);
            }
            let indices: PackedInt32Array = part(&arrays, ArrayType::INDEX);
            if indices.is_empty() {
                self.indices.extend((0..count as i32).map(|i| first + i));
            } else {
                self.indices
                    .extend(indices.as_slice().iter().map(|i| first + i));
            }
        }
    }

    fn arrays(&self) -> VarArray {
        let mut arrays = VarArray::new();
        arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
        for (kind, data) in [
            (ArrayType::VERTEX, self.positions.to_variant()),
            (ArrayType::NORMAL, self.normals.to_variant()),
            (ArrayType::COLOR, self.colors.to_variant()),
            (ArrayType::TEX_UV, self.uvs.to_variant()),
            (ArrayType::TEX_UV2, self.uv2s.to_variant()),
            (ArrayType::INDEX, self.indices.to_variant()),
        ] {
            arrays.set(kind.ord() as usize, &data);
        }
        arrays
    }
}

fn part<T: FromGodot + Default>(arrays: &VarArray, kind: ArrayType) -> T {
    let value = arrays.get(kind.ord() as usize);
    value.and_then(|v| v.try_to().ok()).unwrap_or_default()
}

/// Middle and half size of the lamps of one sort: one, or a pair.
fn lamp_places(mesh: &Gd<Mesh>, at: Transform3D) -> Vec<(Vec3, f32)> {
    let mut sides: [Vec<Vec3>; 3] = Default::default();
    for surface in 0..mesh.get_surface_count() {
        let positions: PackedVector3Array =
            part(&mesh.surface_get_arrays(surface), ArrayType::VERTEX);
        for p in positions.as_slice() {
            let p = to_glam(at * *p);
            let side = if p.x > 0.12 {
                2
            } else {
                usize::from(p.x > -0.12)
            };
            sides[side].push(p);
        }
    }
    // Whatever reaches across the middle belongs together.
    if !sides[1].is_empty() {
        sides = [Vec::new(), sides.concat(), Vec::new()];
    }
    sides
        .iter()
        .filter(|s| !s.is_empty())
        .map(|points| {
            let low = points.iter().copied().reduce(Vec3::min).unwrap_or_default();
            let high = points.iter().copied().reduce(Vec3::max).unwrap_or_default();
            let half = (high - low) / 2.0;
            ((low + high) / 2.0, half.y.max(half.x).clamp(0.04, 0.22))
        })
        .collect()
}

/// Squares without a size of their own; the shader gives them one.
fn flares(places: &[(Vec3, f32, bool)]) -> Bundle {
    let mut out = Bundle::default();
    for &(at, half, head) in places {
        let first = out.positions.len() as i32;
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            out.positions.push(to_godot(at));
            out.normals.push(Vector3::UP);
            let blue = if head { 1.0 } else { 0.0 };
            out.colors.push(Color::from_rgb(0.0, 0.0, blue));
            out.uvs.push(Vector2::new(u, v));
            out.uv2s.push(Vector2::new(half, 0.0));
        }
        out.indices
            .extend([0, 1, 2, 0, 2, 3].iter().map(|i| first + i));
    }
    out
}

/// Meshes below a node with their place in the vehicle.
fn collect(node: &Gd<Node>, at: Transform3D, out: &mut Vec<(Gd<MeshInstance3D>, Transform3D)>) {
    for child in node.get_children().iter_shared() {
        let Ok(place) = child.try_cast::<Node3D>() else {
            continue;
        };
        if !place.is_visible() {
            continue;
        }
        let here = at * place.get_transform();
        if let Ok(mesh) = place.clone().try_cast::<MeshInstance3D>() {
            out.push((mesh, here));
        }
        collect(&place.upcast(), here, out);
    }
}

/// Lamps, flares and plates, the same for everybody.
pub struct Shared {
    lamps: Gd<ShaderMaterial>,
    flares: Gd<ShaderMaterial>,
    plates: Gd<ShaderMaterial>,
    /// Kept so that a truck that turns up reads none from the disk.
    _tailgates: Vec<Gd<Texture2D>>,
}

impl Shared {
    pub fn new() -> Self {
        let mut lamps = material("traffic_lamp");
        let color = |[r, g, b]: [f32; 3]| Color::from_rgb(r, g, b);
        let lit: PackedColorArray = LAMPS.iter().map(|l| color(l.1)).collect();
        let unlit: PackedColorArray = LAMPS.iter().map(|l| color(l.2)).collect();
        lamps.set_shader_parameter("lit", &lit.to_variant());
        lamps.set_shader_parameter("unlit", &unlit.to_variant());
        Self {
            lamps,
            flares: material("traffic_flare"),
            plates: textured("car_plate", "print", "plates"),
            _tailgates: tailgates(),
        }
    }

    pub fn set_night(&mut self, night: f32) {
        self.flares
            .set_shader_parameter("night", &night.to_variant());
    }
}

impl Design {
    pub fn new(id: &str, shared: &Shared) -> Result<Self, String> {
        let params = vehicles::params(id)?;
        let (mut model, shape) = Model::load(id, &params)?;
        let at_rest = params.wheels();
        let hub = |[x, z, radius]: [f32; 3]| Vec3::new(x, shape.ground + radius, z);
        for (i, wheel) in at_rest.iter().enumerate() {
            model.pose_wheel(&params, i, hub(*wheel), 0.0, 0.0);
        }
        let resting = |nodes: &[Gd<Node3D>]| -> Vec<(Gd<Node3D>, Vec3, f32)> {
            let nodes = nodes.iter().cloned().zip(&at_rest);
            nodes.map(|(n, w)| (n, hub(*w), w[2])).collect()
        };
        let (hubs, sticker, beam) = match &mut model {
            Model::Car(m) => {
                let fit: Fit = vehicles::fit(id)?;
                let mut hubs = resting(&m.wheels);
                let half = Vec3::Z * m.tandem / 2.0;
                let second = m.followers.iter().zip(&hubs[2..]);
                let second: Vec<_> = second
                    .map(|(n, (_, hub, radius))| (n.clone(), *hub + half, *radius))
                    .collect();
                hubs[2..].iter_mut().for_each(|h| h.1 -= half);
                hubs.extend(second);
                (hubs, Some(fit.sticker), fit.beams)
            }
            Model::Bike(m) => {
                m.pose_rider(0.0, 0.0);
                let fit: BikeFit = vehicles::fit(id)?;
                (resting(&m.wheels), None, fit.beam)
            }
        };
        let wheels = hubs
            .into_iter()
            .filter_map(|(mut node, hub, radius)| {
                let mut mesh = node.get_child(0)?.cast::<MeshInstance3D>();
                let turned = mesh.get_transform().basis;
                node.set_visible(false);
                mesh.set_visible(false);
                Some(Wheel {
                    mesh: mesh.get_mesh()?,
                    turned,
                    hub,
                    radius,
                })
            })
            .collect();

        let mut parts = Vec::new();
        collect(
            &model.root().clone().upcast(),
            Transform3D::IDENTITY,
            &mut parts,
        );
        let mut bundles: Vec<(Gd<Material>, bool, Bundle)> = Vec::new();
        let mut places = Vec::new();
        for (node, at) in parts {
            let name = node.get_name().to_string();
            let (Some(mesh), Some(own)) = (node.get_mesh(), node.get_material_override()) else {
                continue;
            };
            if LEFT_OUT.contains(&name.as_str()) {
                continue;
            }
            let lamp = LAMPS.iter().position(|l| l.0 == name);
            if matches!(name.as_str(), "LampMain" | "LampTail") {
                let head = name == "LampMain";
                let found = lamp_places(&mesh, at);
                places.extend(found.iter().map(|&(at, half)| (at, half, head)));
            }
            let (own, painted) = if name == "Plates" {
                (shared.plates.clone().upcast(), false)
            } else if lamp.is_some() {
                (shared.lamps.clone().upcast(), false)
            } else {
                let shader = own.clone().try_cast::<ShaderMaterial>().ok();
                let path = shader.and_then(|m| m.get_shader()).map(|s| s.get_path());
                let path = path.unwrap_or_default().to_string();
                let painted = ["car_body", "car_part", "car_cargo"]
                    .iter()
                    .any(|s| path.ends_with(&format!("{s}.gdshader")));
                (own, painted)
            };
            // Red tells the lamp shader which one it is.
            let code = lamp.map(|i| Color::from_rgb((i as f32 + 0.5) / 8.0, 0.0, 0.0));
            let found = bundles
                .iter()
                .position(|b| b.0.instance_id() == own.instance_id());
            let i = found.unwrap_or_else(|| {
                bundles.push((own, painted, Bundle::default()));
                bundles.len() - 1
            });
            let dressed = params.is_bike() && DRESSED.iter().any(|d| name.starts_with(d));
            bundles[i].2.add(&mesh, at, code, dressed);
        }
        let mut importer = ImporterMesh::new_gd();
        let mut skins = Vec::new();
        for (material, painted, bundle) in bundles {
            importer.add_surface(PrimitiveType::TRIANGLES, &bundle.arrays());
            if let Ok(mut m) = material.clone().try_cast::<ShaderMaterial>() {
                m.set_shader_parameter("film", &FILM.to_variant());
            }
            skins.push((material, painted));
        }
        importer.generate_lods(60.0, 25.0, &VarArray::new());
        let mut mesh = importer
            .get_mesh()
            .ok_or_else(|| format!("{id} has no mesh"))?;
        if !places.is_empty() {
            mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &flares(&places).arrays());
            skins.push((shared.flares.clone().upcast(), false));
        }
        let rims = match &model {
            Model::Car(m) => m.rims.clone(),
            Model::Bike(m) => m.rims.clone(),
        };
        let [front, rear] = [at_rest[0][1], at_rest[at_rest.len() - 1][1]];
        let [width, _, length] = shape.size;
        let shade = if params.is_bike() {
            ground_shade([width * 0.55, length * 0.86], shape.ground, 0.0, 0.34)
        } else {
            let middle = params.body().box_center_m[2];
            ground_shade([width, length], shape.ground, middle, 0.45)
        };
        model.root().clone().free();
        Ok(Self {
            mesh,
            skins,
            rims,
            wheels,
            shade,
            sticker,
            size: shape.size,
            ground: shape.ground,
            axles: [front, rear],
            track: at_rest[0][0].abs() * 2.0,
            beam,
            is_bike: params.is_bike(),
            params,
            unused: Vec::new(),
        })
    }

    /// `seed` picks the number and the clothes.
    pub fn shell(
        &mut self,
        look: &Look,
        seed: u64,
        for_hire: bool,
        parent: &mut Gd<Node3D>,
    ) -> Shell {
        let mut shell = self.unused.pop().unwrap_or_else(|| {
            let shell = self.build();
            parent.add_child(&shell.root);
            shell
        });
        for m in &mut shell.coats {
            coat_look(m, look);
            if self.is_bike {
                let mut dye = |name: &str, [r, g, b]: [f32; 3]| {
                    m.set_shader_parameter(name, &Color::from_rgb(r, g, b).to_variant());
                };
                dye("jacket", JACKETS[(seed >> 9) as usize % JACKETS.len()]);
                dye("trousers", TROUSERS[(seed >> 17) as usize % TROUSERS.len()]);
            }
        }
        let [columns, rows, hire] = PLATES;
        let (first, count) = if for_hire {
            (hire, rows - hire)
        } else {
            (0, hire)
        };
        let cell = first * columns + (seed >> 25) % (count * columns);
        let plate = Vector4::new(
            (cell % columns) as f32 / columns as f32,
            (cell / columns) as f32 / rows as f32,
            1.0 / columns as f32,
            1.0 / rows as f32,
        );
        shell
            .body
            .set_instance_shader_parameter("plate", &plate.to_variant());
        rim_look(&mut shell.rims, look);
        if let Some(label) = &mut shell.sticker {
            let words = match look.get(Slot::Sticker) {
                0 => "",
                _ => look.option(Slot::Sticker),
            };
            label.set_text(words);
            label.set_visible(!words.is_empty());
        }
        shell.root.set_visible(true);
        shell
    }

    /// Kept for the next vehicle of this kind.
    pub fn put_away(&mut self, mut shell: Shell) {
        shell.root.set_visible(false);
        self.unused.push(shell);
    }

    fn build(&self) -> Shell {
        let mut root = Node3D::new_alloc();
        let mut body = MeshInstance3D::new_alloc();
        body.set_mesh(&self.mesh);
        body.set_layer_mask(CAR_PART);
        let mut coats = Vec::new();
        for (i, (skin, painted)) in self.skins.iter().enumerate() {
            let own = if *painted {
                let copy: Gd<ShaderMaterial> = skin.duplicate_resource().cast();
                coats.push(copy.clone());
                copy.upcast::<Material>()
            } else {
                skin.clone()
            };
            body.set_surface_override_material(i as i32, &own);
        }
        root.add_child(&body);
        let rims = self.rims.duplicate_resource();
        let wheels = self
            .wheels
            .iter()
            .map(|w| {
                let mut node = MeshInstance3D::new_alloc();
                node.set_mesh(&w.mesh);
                node.set_material_override(&rims.clone().upcast::<Material>());
                node.set_layer_mask(CAR_PART);
                node.set_visibility_range_end(320.0);
                root.add_child(&node);
                node
            })
            .collect();
        let mut shade = self.shade.duplicate_node();
        shade.set_enable_distance_fade(true);
        shade.set_distance_fade_begin(SHADE_M * 0.7);
        shade.set_distance_fade_length(SHADE_M * 0.3);
        root.add_child(&shade);
        let sticker = self.sticker.as_ref().map(|fit| {
            let mut label = Label3D::new_alloc();
            label.set_position(to_godot(fit.at));
            label.set_rotation(Vector3::new(-fit.lean, 0.0, 0.0));
            label.set_pixel_size(0.0015);
            label.set_font_size(64);
            label.set_outline_size(14);
            label.set_width(700.0);
            label.set("vertical_alignment", &2.to_variant());
            label.set("autowrap_mode", &2.to_variant());
            label.set("shaded", &true.to_variant());
            label.set("double_sided", &false.to_variant());
            label.set_render_priority(2);
            label.set_outline_render_priority(1);
            label.set_visibility_range_end(STICKER_M);
            root.add_child(&label);
            label
        });
        Shell {
            root,
            body,
            coats,
            rims,
            wheels,
            sticker,
            signals: None,
        }
    }

    /// `body` tilts on the springs, `driven` turns the wheels.
    pub fn pose(&self, shell: &mut Shell, body: Transform3D, steer: f32, driven: f64) {
        shell.body.set_transform(body);
        for (node, w) in shell.wheels.iter_mut().zip(&self.wheels) {
            let round = f64::from(w.radius) * std::f64::consts::TAU;
            let angle = (driven.rem_euclid(round) / f64::from(w.radius)) as f32;
            let steer = if w.hub.z < 0.0 { steer } else { 0.0 };
            let basis = Basis::from_axis_angle(Vector3::UP, -steer)
                * Basis::from_axis_angle(Vector3::RIGHT, -angle)
                * w.turned;
            node.set_transform(Transform3D::new(basis, to_godot(w.hub)));
        }
    }
}

impl Drop for Design {
    fn drop(&mut self) {
        // Only a pattern for others, in no scene.
        self.shade.clone().free();
    }
}

impl Shell {
    pub fn show(&mut self, signals: Signals) {
        if self.signals == Some(signals) {
            return;
        }
        self.signals = Some(signals);
        let [x, y, z, w] = signals.front;
        let front = Vector4::new(x, y, z, w);
        let [x, y, z] = signals.back;
        let back = Vector4::new(x, y, z, 0.0);
        for (name, value) in [("front", front), ("back", back)] {
            self.body
                .set_instance_shader_parameter(name, &value.to_variant());
        }
    }
}
