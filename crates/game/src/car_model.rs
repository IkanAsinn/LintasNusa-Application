//! The car as it is drawn. Models come from `tools/assets/make_car.py` and
//! `tools/assets/carkit.py`.

use crate::custom::{Look, Slot, TAILGATES};
use crate::plate;
use crate::seats::{is_stock_pipe, seat};
use crate::vehicles::{self, Fit, Screen};
use glam::{Vec2, Vec3};
use godot::classes::base_material_3d::{CullMode, ShadingMode};
use godot::classes::decal::DecalTexture;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::image::Format;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, BoxMesh, Decal, Font, GeometryInstance3D, Image, ImageTexture, Label3D, Material,
    Mesh, MeshInstance3D, OmniLight3D, PackedScene, ResourceLoader, Shader, ShaderMaterial,
    SpotLight3D, StandardMaterial3D, Texture2D, TextureLayered,
};
use godot::prelude::*;
use std::f32::consts::PI;
use vehicle_core::WHEELS;

/// One pass of the wipers, there and back.
const WIPE_SECONDS: f32 = 1.5;
const FAST_WIPE_SECONDS: f32 = 0.95;
/// Rest between two passes at the slow setting.
const WIPE_PAUSE: f32 = 2.4;

/// The switch of the wipers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wipers {
    #[default]
    Off,
    Slow,
    Fast,
}

impl Wipers {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Slow,
            Self::Slow => Self::Fast,
            Self::Fast => Self::Off,
        }
    }
}

/// Water on the windscreen of the player's car.
#[derive(Clone, Copy, Debug)]
struct Wetness {
    /// How much there would be if nobody wiped, from 0 to 1.
    water: f32,
    /// How far drops have run, in metres of glass.
    run: f32,
    /// Share of the drops that are back in the wiped sector.
    rest: f32,
    /// Seconds since the last pass.
    idle: f32,
}
/// How far they turn. The glass shader knows the same number.
pub const WIPE_ANGLE: f32 = 1.62;

/// What the driver and the weather switch on. Brightness from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lights {
    pub head: bool,
    pub brake: bool,
    pub reverse: bool,
}

pub struct CarModel {
    pub root: Gd<Node3D>,
    pub wheels: [Gd<Node3D>; WHEELS],
    /// Second rear axle of a tandem, and the metres between the two.
    pub followers: Vec<Gd<Node3D>>,
    pub tandem: f32,
    steering_rim: Gd<Node3D>,
    dials: Gd<MeshInstance3D>,
    /// Symbols on the switches light up with the lamps.
    inside: Gd<ShaderMaterial>,
    glass: Gd<MeshInstance3D>,
    wipers: [Gd<Node3D>; 2],
    /// Where the wipers sit, how long they are, and what they wipe.
    wiper_at: [f32; 2],
    wiper_length: f32,
    screen: Screen,
    wipe: f32,
    wet: Wetness,
    /// The glass with and without drops that bend the light.
    glasses: [Gd<Shader>; 2],
    glass_paint: Gd<ShaderMaterial>,
    near: bool,
    lamps: Vec<(&'static str, Gd<MeshInstance3D>)>,
    beams: Vec<Gd<SpotLight3D>>,
    /// Everything that takes the paint, and the wheels with their own colour.
    pub coats: Vec<Gd<ShaderMaterial>>,
    pub rims: Gd<ShaderMaterial>,
    /// Slot, option and what it adds to the car.
    extras: Vec<(Slot, usize, Gd<MeshInstance3D>)>,
    outside: Gd<MeshInstance3D>,
    /// `outside` with the car's own pipes, and without them for others.
    pipes: Option<[Gd<Mesh>; 2]>,
    roof_lamps: Gd<MeshInstance3D>,
    roof_beam: Gd<SpotLight3D>,
    key: Gd<MeshInstance3D>,
    sticker: Gd<Label3D>,
    plate: Gd<ShaderMaterial>,
    strips: [Gd<MeshInstance3D>; 2],
    strip_paint: Gd<ShaderMaterial>,
    under_lights: Vec<Gd<OmniLight3D>>,
    ground_shade: Gd<Decal>,
    look: Look,
    clock: f32,
}

/// Extras of the garage: slot, option and part of `parts.glb`.
const EXTRAS: [(Slot, usize, &str); 13] = [
    (Slot::Wing, 1, "WingLip"),
    (Slot::Wing, 2, "WingGt"),
    (Slot::Wing, 3, "WingHuge"),
    (Slot::Pipes, 1, "PipesTwin"),
    (Slot::Pipes, 2, "PipesTall"),
    (Slot::Roof, 1, "RoofBox"),
    (Slot::Roof, 2, "RoofBar"),
    (Slot::Roof, 3, "RoofToa"),
    (Slot::Bumper, 1, "BumperLip"),
    (Slot::Bumper, 2, "BumperBull"),
    (Slot::Ornament, 1, "OrnamentEars"),
    (Slot::Ornament, 2, "OrnamentHorns"),
    (Slot::Ornament, 3, "OrnamentKey"),
];

/// Render layer of what the tubes under the car must not light through the floor.
const SEALED: u32 = 2;
/// Render layer of the rest of the car, which the shade on the ground leaves out.
pub const CAR_PART: u32 = 4;

/// Layer only a camera that looks for nothing but the car sees.
pub const CAR_ALONE: u32 = 1 << 10;

/// A copy of a mesh with every point moved.
fn reshaped(mesh: &Gd<Mesh>, place: impl Fn(Vec3) -> Vec3) -> Gd<ArrayMesh> {
    let mut new = ArrayMesh::new_gd();
    for i in 0..mesh.get_surface_count() {
        let mut arrays = mesh.surface_get_arrays(i);
        let mut points: PackedVector3Array = arrays.at(0).to();
        for p in points.as_mut_slice() {
            *p = crate::convert::to_godot(place(Vec3::new(p.x, p.y, p.z)));
        }
        arrays.set(0, &points.to_variant());
        new.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    }
    new
}

/// A copy of a mesh without the triangles that lie wholly in `gone`.
fn without(mesh: &Gd<Mesh>, gone: impl Fn(Vec3) -> bool) -> Gd<ArrayMesh> {
    let mut new = ArrayMesh::new_gd();
    for i in 0..mesh.get_surface_count() {
        let mut arrays = mesh.surface_get_arrays(i);
        let points: PackedVector3Array = arrays.at(ArrayType::VERTEX.ord() as usize).to();
        let index = ArrayType::INDEX.ord() as usize;
        let corners: PackedInt32Array = arrays.at(index).to();
        let gone: Vec<bool> = points
            .as_slice()
            .iter()
            .map(|p| gone(Vec3::new(p.x, p.y, p.z)))
            .collect();
        let kept: PackedInt32Array = corners
            .as_slice()
            .chunks_exact(3)
            .filter(|t| !t.iter().all(|&c| gone[c as usize]))
            .flatten()
            .copied()
            .collect();
        arrays.set(index, &kept.to_variant());
        new.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    }
    new
}

pub fn load<T: Inherits<godot::classes::Resource>>(path: &str) -> Option<Gd<T>> {
    ResourceLoader::singleton().load(path)?.try_cast().ok()
}

fn shader(name: &str) -> Gd<Shader> {
    load(&format!("res://shaders/{name}.gdshader")).unwrap_or_else(Shader::new_gd)
}

pub fn material(shader: &str) -> Gd<ShaderMaterial> {
    let mut m = ShaderMaterial::new_gd();
    if let Some(shader) = load::<Shader>(&format!("res://shaders/{shader}.gdshader")) {
        m.set_shader(&shader);
    }
    m
}

pub fn textured(shader: &str, parameter: &str, texture: &str) -> Gd<ShaderMaterial> {
    let mut m = material(shader);
    let texture = load::<Texture2D>(&format!("res://assets/car/{texture}.webp"));
    m.set_shader_parameter(parameter, &texture.to_variant());
    m
}

pub fn plate_of_the_factory() -> Option<Gd<Texture2D>> {
    load("res://assets/car/plate.webp")
}

/// Everything of the car that is drawn.
pub fn parts_of(root: &Gd<Node3D>) -> Vec<Gd<GeometryInstance3D>> {
    root.find_children_ex("*")
        .type_("GeometryInstance3D")
        .owned(false)
        .done()
        .iter_shared()
        .map(|n| n.cast())
        .collect()
}

/// The shape of a vehicle in plain white, for a camera of [`CAR_ALONE`].
pub fn show_shape(root: &Gd<Node3D>) {
    let mut white = StandardMaterial3D::new_gd();
    white.set_shading_mode(ShadingMode::UNSHADED);
    white.set_cull_mode(CullMode::DISABLED);
    for mut node in parts_of(root) {
        node.set_material_override(&white);
        node.set_layer_mask(CAR_ALONE);
        node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
    }
}

/// Colour when lit and when not.
pub const LAMPS: [(&str, [f32; 3], [f32; 3]); 7] = [
    ("LampMain", [1.0, 0.95, 0.86], [0.75, 0.77, 0.80]),
    ("LampDay", [0.93, 0.97, 1.0], [0.70, 0.71, 0.73]),
    ("LampTurn", [1.0, 0.45, 0.05], [0.60, 0.40, 0.22]),
    ("LampTail", [1.0, 0.03, 0.01], [0.42, 0.02, 0.02]),
    ("LampBrake", [1.0, 0.03, 0.01], [0.42, 0.02, 0.02]),
    ("LampReverse", [1.0, 0.98, 0.93], [0.72, 0.70, 0.70]),
    ("LampTurnRear", [1.0, 0.45, 0.05], [0.60, 0.30, 0.15]),
];

pub fn lamp_material(color: [f32; 3], unlit: [f32; 3]) -> Gd<ShaderMaterial> {
    let mut m = material("car_lamp");
    let rgb = |c: [f32; 3]| Color::from_rgb(c[0], c[1], c[2]).to_variant();
    m.set_shader_parameter("color", &rgb(color));
    m.set_shader_parameter("unlit", &rgb(unlit));
    m
}

/// Dipped light with a sharp edge.
pub fn head_beam() -> Gd<SpotLight3D> {
    let mut beam = SpotLight3D::new_alloc();
    beam.set_rotation(Vector3::new(-0.035, 0.0, 0.0));
    beam.set_color(Color::from_rgb(1.0, 0.93, 0.82));
    beam.set("spot_range", &95.0.to_variant());
    beam.set("spot_angle", &36.0.to_variant());
    beam.set("spot_attenuation", &0.9.to_variant());
    beam.set("spot_angle_attenuation", &1.6.to_variant());
    beam.set("light_energy", &26.0.to_variant());
    beam.set("shadow_enabled", &true.to_variant());
    beam.set("shadow_bias", &0.05.to_variant());
    if let Some(cut) = load::<Texture2D>("res://assets/car/beam.webp") {
        beam.set_projector(&cut);
    }
    beam.set_visible(false);
    beam
}

/// Stickers that look like the name of a team.
const RACING: [&str; 3] = ["RAIZAN SPORT", "TOUGE SPIRIT", "DRIFT TAXI"];

/// "TAK PULANG" as "Tak Pulang": a brush does not write whole words in capitals.
fn capitals_only_first(words: &str) -> String {
    let mut inside = false;
    let change = |c: char| {
        let c = if inside { c.to_ascii_lowercase() } else { c };
        inside = c.is_alphanumeric();
        c
    };
    words.chars().map(change).collect()
}

/// A tailgate wider than this many times its height gets the low picture.
const LOW_GATE: f32 = 2.5;

fn tailgate(name: &str, shape: &str) -> Option<Gd<Texture2D>> {
    load::<Texture2D>(&format!("res://assets/cars/tailgates/{name}_{shape}.webp"))
}

/// All pictures of the garage. Who keeps them spares others the reading.
pub fn tailgates() -> Vec<Gd<Texture2D>> {
    let shapes = |name: &'static str| ["high", "low"].map(|shape| tailgate(name, shape));
    TAILGATES.into_iter().flat_map(shapes).flatten().collect()
}

/// The paint of the garage on one material.
pub fn coat_look(m: &mut Gd<ShaderMaterial>, look: &Look) {
    let number = |slot: Slot| (look.get(slot) as i64).to_variant();
    m.set_shader_parameter("paint", &rgb(look, Slot::Paint));
    m.set_shader_parameter("accent", &rgb(look, Slot::Accent));
    m.set_shader_parameter("finish", &number(Slot::Finish));
    m.set_shader_parameter("pattern", &number(Slot::Pattern));
    // Only the body behind the cab of a truck has a tailgate.
    if let Ok(part) = m.get_shader_parameter("gate").try_to::<Vector2>() {
        let shape = if part.x > part.y * LOW_GATE {
            "low"
        } else {
            "high"
        };
        let name = look.get(Slot::Tailgate).checked_sub(1);
        let picture = name.and_then(|i| tailgate(TAILGATES[i], shape));
        m.set_shader_parameter("repainted", &picture.is_some().to_variant());
        m.set_shader_parameter("tailgate", &picture.to_variant());
    }
}

pub fn rim_look(m: &mut Gd<ShaderMaterial>, look: &Look) {
    m.set_shader_parameter("rims", &rgb(look, Slot::Rims));
}

fn rgb(look: &Look, slot: Slot) -> Variant {
    let [r, g, b] = look.color(slot);
    Color::from_rgb(r, g, b).to_variant()
}

/// Colour of the lights under the car.
pub fn glow_color(glow: usize, clock: f32) -> Color {
    match glow {
        1 => Color::from_rgb(0.85, 0.92, 1.0),
        2 => Color::from_rgb(0.05, 0.25, 1.0),
        3 => Color::from_rgb(0.50, 0.05, 1.0),
        4 => Color::from_rgb(1.0, 0.08, 0.50),
        5 => Color::from_rgb(0.10, 1.0, 0.15),
        _ => Color::from_hsv(f64::from(clock * 0.35).fract(), 0.95, 1.0),
    }
}

pub fn show_dials(dials: &mut Gd<MeshInstance3D>, speed_kmh: f32, rpm: f32, lit: bool) {
    for (name, value) in [
        ("speed", speed_kmh),
        ("rpm", rpm),
        ("lit", f32::from(u8::from(lit))),
    ] {
        dials.set_instance_shader_parameter(name, &value.to_variant());
    }
}

pub fn light_lamps(
    lamps: &mut [(&'static str, Gd<MeshInstance3D>)],
    lights: Lights,
    daylight: bool,
) {
    let on = |on: bool, glow: f32| if on { glow } else { 0.0 };
    // By day a lamp has to outshine the sun to be seen.
    let day = if daylight { 1.8 } else { 1.0 };
    for (name, node) in lamps {
        let glow = match *name {
            "LampMain" => on(lights.head, 16.0),
            "LampDay" => 3.0 * day,
            "LampTail" => on(lights.head, 2.2),
            "LampBrake" => on(lights.brake, 7.0 * day),
            "LampReverse" => on(lights.reverse, 4.0 * day),
            _ => 0.0,
        };
        node.set_instance_shader_parameter("glow", &glow.to_variant());
    }
}

/// The dark place under a car, where the light of the sky does not reach.
/// Shadow maps only know the sun, so in the shade the car would seem to float.
/// Width and length, height of the road, middle along the car, and how round the
/// corners are.
pub fn ground_shade(size: [f32; 2], ground: f32, middle: f32, round: f32) -> Gd<Decal> {
    const SIDE: i32 = 96;
    // Half the car, and how far the shade reaches past it, in metres.
    let (half, reach) = (Vec2::from(size) / 2.0, 0.55);
    let whole = half + Vec2::splat(reach);
    let mut image = Image::create_empty(SIDE, SIDE, false, Format::RGBA8).expect("a small image");
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = (Vec2::new(x as f32, y as f32) + Vec2::splat(0.5)) / SIDE as f32;
            let at = ((at * 2.0 - Vec2::ONE) * whole).abs();
            // Distance to the outline, positive outside.
            let past = (at - half + Vec2::splat(round)).max(Vec2::ZERO).length() - round;
            let inside = ((reach - past) / (reach + 0.25)).clamp(0.0, 1.0);
            let dark = inside * inside * (3.0 - 2.0 * inside);
            image.set_pixel(x, y, Color::from_rgba(0.0, 0.0, 0.0, 0.9 * dark));
        }
    }
    let mut decal = Decal::new_alloc();
    decal.set_name("GroundShade");
    let texture = ImageTexture::create_from_image(&image);
    decal.set_texture(DecalTexture::ALBEDO, texture.as_ref());
    // Most of what the ground shows in the shade is the sky it reflects. No
    // ambient light in red, half rough in green, no metal in blue.
    let mut covered = Image::create_empty(4, 4, false, Format::RGBA8).expect("a small image");
    covered.fill(Color::from_rgb(0.0, 0.5, 0.0));
    let covered = ImageTexture::create_from_image(&covered);
    decal.set_texture(DecalTexture::ORM, covered.as_ref());
    decal.set_size(Vector3::new(whole.x * 2.0, 1.1, whole.y * 2.0));
    // From the sills down to a little below the tyres.
    decal.set_position(Vector3::new(0.0, ground - 0.02, middle));
    decal.set_upper_fade(0.6);
    decal.set_lower_fade(0.4);
    decal.set_cull_mask(1);
    decal
}

impl CarModel {
    /// Takes the car out of the picture but leaves its lamps on. A camera for
    /// `CAR_ALONE` sees it as a plain white shape.
    pub fn become_shape(&self) {
        self.ground_shade.clone().set_visible(false);
        show_shape(&self.root);
    }

    pub fn new(id: &str, fit: &Fit, max_rpm: f32) -> Self {
        let mut root = Node3D::new_alloc();
        root.set_name("Car");
        let scene = load::<PackedScene>(&format!("{}/model.glb", vehicles::folder(id)))
            .and_then(|s| s.instantiate())
            .expect("every car has a model");
        let home: Fit = vehicles::fit("raizan").expect("the extras are made for it");
        let part = |name: &str| -> Gd<MeshInstance3D> { scene.get_node_as(name) };
        let mut place = |name: &str, material: &Gd<ShaderMaterial>| {
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(&part(name).get_mesh().expect("car parts have a mesh"));
            node.set_material_override(&material.clone().upcast::<Material>());
            node.set_name(name);
            if ["Body", "Lining", "Housings", "Cabin", "Plates", "Dials"].contains(&name) {
                node.set_layer_mask(SEALED);
            }
            root.add_child(&node);
            node
        };

        let mask = load::<Texture2D>(&format!("{}/mask.webp", vehicles::folder(id)));
        let masked = |shader: &str| {
            let mut m = material(shader);
            m.set_shader_parameter("mask", &mask.to_variant());
            let [z, top, size] = fit.sheet;
            m.set_shader_parameter("sheet", &Vector3::new(z, top, size).to_variant());
            m.set_shader_parameter("belt", &fit.belt.to_variant());
            m.set_shader_parameter("ground", &fit.ground.to_variant());
            m
        };
        let paint = masked("car_body");
        place("Body", &paint);
        let mut plain_paint = masked("car_body");
        plain_paint.set_shader_parameter("masked", &false.to_variant());
        place("Mirrors", &plain_paint);
        let mut lining = masked("car_body");
        lining.set_shader_parameter("lining", &true.to_variant());
        place("Lining", &lining);
        let parts = material("car_part");
        place("Housings", &parts);
        let outside = place("Outside", &parts);
        let inside = textured("car_cabin", "print", "cabin");
        for (name, file) in [
            ("cloth_color", "cabin_color"),
            ("cloth_detail", "cabin_detail"),
        ] {
            let cloths = load::<TextureLayered>(&format!("res://assets/textures/{file}.webp"));
            inside
                .clone()
                .set_shader_parameter(name, &cloths.to_variant());
        }
        // Its own shadow would be mostly dots: the map is too coarse for it.
        place("Cabin", &inside).set_cast_shadows_setting(ShadowCastingSetting::OFF);
        // The body behind the cab of a truck.
        let cargo = scene.has_node("Cargo").then(|| {
            let mut m = material("car_cargo");
            let art = load::<Texture2D>(&format!("{}/art.webp", vehicles::folder(id)));
            m.set_shader_parameter("art", &art.to_variant());
            for (name, file) in [
                ("wood_color", "building_color"),
                ("wood_detail", "building_detail"),
            ] {
                let boards = load::<TextureLayered>(&format!("res://assets/textures/{file}.webp"));
                m.set_shader_parameter(name, &boards.to_variant());
            }
            m.set_shader_parameter("ground", &fit.ground.to_variant());
            let [wide, high] = fit.gate;
            m.set_shader_parameter("gate", &Vector2::new(wide, high).to_variant());
            place("Cargo", &m);
            m
        });
        let plate = textured("car_plate", "print", "plate");
        place("Plates", &plate);
        // Petrol engines turn faster, and so do their cars.
        let (face, speed, rpm) = if max_rpm < 4900.0 {
            ("dials", 180.0f32, 5000.0f32)
        } else {
            ("dials_petrol", 240.0, 8000.0)
        };
        let mut faces = textured("car_dials", "face", face);
        faces.set_shader_parameter("top_speed", &speed.to_variant());
        faces.set_shader_parameter("top_rpm", &rpm.to_variant());
        let dials = place("Dials", &faces);

        let lamps = LAMPS
            .iter()
            .map(|&(name, color, unlit)| (name, place(name, &lamp_material(color, unlit))))
            .collect();

        // The glass is the body once more, drawn where the mask has windows.
        let mut glass = MeshInstance3D::new_alloc();
        glass.set_name("Glass");
        glass.set_layer_mask(SEALED);
        glass.set_mesh(&part("Body").get_mesh().expect("the body has a mesh"));
        let mut glass_material = masked("car_glass");
        let [front, rear, front_top, rear_top] = fit.lamps;
        for (name, value) in [
            (
                "lamps",
                Vector4::new(front, rear, front_top, rear_top).to_variant(),
            ),
            ("tint_from", fit.tint_from.to_variant()),
            ("screen_foot", fit.screen.foot.y.to_variant()),
            ("screen_rise", fit.screen.up[0].to_variant()),
            (
                "pivots",
                Vector2::new(fit.wipers[0], fit.wipers[1]).to_variant(),
            ),
            ("blade", fit.wiper_length.to_variant()),
        ] {
            glass_material.set_shader_parameter(name, &value);
        }
        glass.set_material_override(&glass_material.clone().upcast::<Material>());
        root.add_child(&glass);

        let under = |parent: &mut Gd<Node3D>, name: &str| {
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(&part(name).get_mesh().expect("car parts have a mesh"));
            node.set_material_override(&parts.clone().upcast::<Material>());
            node.set_name(name);
            parent.add_child(&node);
            node
        };
        let mut steering_wheel = Node3D::new_alloc();
        steering_wheel.set_position(crate::convert::to_godot(fit.steering_wheel));
        steering_wheel.set_rotation(Vector3::new(-0.42, 0.0, 0.0));
        let mut steering_rim = under(&mut steering_wheel, "SteeringWheel");
        steering_rim.set_material_override(&inside.clone().upcast::<Material>());
        let steering_rim = steering_rim.upcast();
        root.add_child(&steering_wheel);

        let rims = material("car_part");
        let mut hub_of = |i: usize| {
            let mut hub = Node3D::new_alloc();
            let rear = i >= 2 && scene.has_node("WheelRear");
            let mut wheel = under(&mut hub, if rear { "WheelRear" } else { "Wheel" });
            wheel.set_material_override(&rims.clone().upcast::<Material>());
            if i.is_multiple_of(2) {
                // The bright side of the rim is modelled for the right.
                wheel.set_rotation(Vector3::new(0.0, PI, 0.0));
            }
            root.add_child(&hub);
            hub
        };
        let wheels = std::array::from_fn(&mut hub_of);
        let followers = if fit.tandem > 0.0 {
            vec![hub_of(2), hub_of(3)]
        } else {
            Vec::new()
        };
        let wipers = std::array::from_fn(|_| {
            let mut pivot = Node3D::new_alloc();
            under(&mut pivot, "Wiper");
            root.add_child(&pivot);
            pivot
        });
        let beams = [-1.0f32, 1.0]
            .map(|side| {
                let mut beam = head_beam();
                beam.set_position(Vector3::new(side * fit.beams.x, fit.beams.y, fit.beams.z));
                root.add_child(&beam);
                beam
            })
            .to_vec();
        scene.free();

        let extra = load::<PackedScene>("res://assets/car/parts.glb")
            .and_then(|s| s.instantiate())
            .expect("the extras are part of the project");
        let mut add = |name: &str, material: &Gd<ShaderMaterial>| {
            let mut node = MeshInstance3D::new_alloc();
            let mesh = extra.get_node_as::<MeshInstance3D>(name).get_mesh();
            let mesh = mesh.expect("extras have a mesh");
            node.set_mesh(&reshaped(&mesh, |p| seat(name, p, &home, fit)));
            node.set_material_override(&material.clone().upcast::<Material>());
            node.set_visible(false);
            root.add_child(&node);
            node
        };
        let dress = material("car_part");
        let mut extras: Vec<_> = EXTRAS
            .iter()
            .map(|&(slot, option, name)| (slot, option, add(name, &dress)))
            .collect();
        let mut key = extras[EXTRAS.len() - 1].2.clone();
        key.set_position(crate::convert::to_godot(fit.extras.key));
        let mut white = material("car_lamp");
        white.set_shader_parameter("color", &Color::from_rgb(1.0, 0.95, 0.86).to_variant());
        white.set_shader_parameter("unlit", &Color::from_rgb(0.75, 0.77, 0.80).to_variant());
        let roof_lamps = add("RoofLamps", &white);
        extras.push((Slot::Roof, 2, roof_lamps.clone()));
        extra.free();
        let mut roof_beam = SpotLight3D::new_alloc();
        let beam = seat("RoofLamps", Vec3::new(0.0, 1.17, -0.25), &home, fit);
        roof_beam.set_position(crate::convert::to_godot(beam));
        roof_beam.set_rotation(Vector3::new(-0.09, 0.0, 0.0));
        roof_beam.set("spot_range", &120.0.to_variant());
        roof_beam.set("spot_angle", &42.0.to_variant());
        roof_beam.set("light_energy", &16.0.to_variant());
        roof_beam.set_visible(false);
        root.add_child(&roof_beam);

        // Letters on the rear window, which leans forward.
        let mut sticker = Label3D::new_alloc();
        sticker.set_position(crate::convert::to_godot(fit.sticker.at));
        sticker.set_rotation(Vector3::new(-fit.sticker.lean, 0.0, 0.0));
        // One line on the board above the picture of a truck, else up to three.
        let truck = fit.gate != [0.0; 2];
        sticker.set_pixel_size(if truck { 0.0013 } else { 0.0015 });
        sticker.set_font_size(if truck { 92 } else { 72 });
        sticker.set_outline_size(if truck { 20 } else { 14 });
        if truck {
            // The colours of the titles in `tailgates.py`.
            sticker.set_modulate(Color::from_rgb(0.98, 0.80, 0.25));
            sticker.set_outline_modulate(Color::from_rgb(0.55, 0.05, 0.03));
        }
        sticker.set_width(if truck { 1420.0 } else { 700.0 });
        sticker.set("vertical_alignment", &2.to_variant());
        sticker.set("autowrap_mode", &2.to_variant());
        sticker.set("shaded", &true.to_variant());
        sticker.set("double_sided", &false.to_variant());
        sticker.set_render_priority(2);
        sticker.set_outline_render_priority(1);
        root.add_child(&sticker);

        // Tubes under the sills, and what they throw on the road.
        let strip_paint = material("car_lamp");
        let tubes = &fit.tubes;
        let strips = [-tubes.x, tubes.x].map(|x| {
            let mut tube = BoxMesh::new_gd();
            tube.set_size(Vector3::new(0.018, 0.018, tubes.length));
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(&tube);
            node.set_material_override(&strip_paint.clone().upcast::<Material>());
            node.set_position(Vector3::new(x, tubes.y, tubes.z));
            node.set_visible(false);
            root.add_child(&node);
            node
        });
        let under_lights = [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .map(|(right, back)| {
                let mut light = OmniLight3D::new_alloc();
                light.set_position(Vector3::new(
                    right * (tubes.x - 0.23),
                    tubes.y + 0.095,
                    tubes.z + back * tubes.length * 0.54,
                ));
                light.set("omni_range", &2.1.to_variant());
                light.set("omni_attenuation", &0.9.to_variant());
                light.set("light_specular", &0.2.to_variant());
                light.set("light_cull_mask", &i64::from(!SEALED).to_variant());
                light.set_visible(false);
                root.add_child(&light);
                light
            })
            .to_vec();
        for mut part in parts_of(&root) {
            if part.get_layer_mask() == 1 {
                part.set_layer_mask(CAR_PART);
            }
        }
        let ground_shade = ground_shade([fit.size[0], fit.size[2]], fit.ground, tubes.z, 0.45);
        root.add_child(&ground_shade);
        // Patterns are drawn for the Raizan.
        let scale = |i: usize| home.size[i] / fit.size[i];
        let low = home.belt - home.ground;
        let up = low / (fit.belt - fit.ground);
        let mut coats = vec![paint, plain_paint, dress];
        coats.extend(cargo);
        for m in &coats {
            let mut m = m.clone();
            let by = Vector3::new(scale(0), up, scale(2));
            let to = Vector3::new(
                0.0,
                home.belt - fit.belt * up,
                home.tubes.z - tubes.z * scale(2),
            );
            m.set_shader_parameter("pattern_scale", &by.to_variant());
            m.set_shader_parameter("pattern_move", &to.to_variant());
        }
        let mut model = Self {
            root,
            ground_shade,
            wheels,
            followers,
            tandem: fit.tandem,
            steering_rim,
            dials,
            inside,
            glass,
            wipers,
            wiper_at: fit.wipers,
            wiper_length: fit.wiper_length,
            screen: fit.screen.clone(),
            wipe: 0.0,
            wet: Wetness {
                water: 0.0,
                run: 0.0,
                rest: 1.0,
                idle: 0.0,
            },
            glasses: ["car_glass", "car_glass_near"].map(shader),
            glass_paint: glass_material,
            near: false,
            lamps,
            beams,
            coats,
            rims,
            extras,
            pipes: (!fit.seats.stock.is_empty()).then(|| {
                let own = outside.get_mesh().expect("car parts have a mesh");
                let bare = without(&own, |p| is_stock_pipe(p, fit));
                [own, bare.upcast()]
            }),
            outside,
            roof_lamps,
            roof_beam,
            key,
            sticker,
            plate,
            strips,
            strip_paint,
            under_lights,
            look: Look::stock(),
            clock: 0.0,
        };
        model.pose_wipers(0.0);
        model
    }

    pub fn pose_wheel(&mut self, i: usize, hub: Vec3, steer: f32, angle: f32) {
        // Steering is clockwise from above, rolling forward is about -X.
        let lean = self.look.camber() * if i.is_multiple_of(2) { -1.0 } else { 1.0 };
        let basis = Basis::from_axis_angle(Vector3::UP, -steer)
            * Basis::from_axis_angle(Vector3::BACK, lean)
            * Basis::from_axis_angle(Vector3::RIGHT, -angle);
        // The physics has one rear axle, in the middle of a tandem.
        let half = Vec3::Z * if i >= 2 { self.tandem / 2.0 } else { 0.0 };
        let at = |hub: Vec3| Transform3D::new(basis, crate::convert::to_godot(hub));
        self.wheels[i].set_transform(at(hub - half));
        if let Some(wheel) = i.checked_sub(2).and_then(|i| self.followers.get_mut(i)) {
            wheel.set_transform(at(hub + half));
        }
    }

    pub fn set_plate(&mut self, number: &str) {
        self.plate
            .set_shader_parameter("print", &plate::picture(number).to_variant());
    }

    pub fn set_look(&mut self, look: &Look) {
        self.look = *look;
        for m in &mut self.coats {
            coat_look(m, look);
        }
        rim_look(&mut self.rims, look);
        for (slot, option, node) in &mut self.extras {
            node.set_visible(look.get(*slot) == *option);
        }
        if let Some(own) = &self.pipes {
            let mesh = &own[usize::from(look.get(Slot::Pipes) != 0)];
            self.outside.set_mesh(mesh);
        }
        let words = match look.get(Slot::Sticker) {
            0 => "",
            _ => look.option(Slot::Sticker),
        };
        // Racing teams in slanted capitals, wisdom of the road by brush.
        let racing = RACING.contains(&words);
        let font = if racing { "RacingSansOne" } else { "Lobster" };
        self.sticker.set(
            "font",
            &load::<Font>(&format!("res://assets/fonts/{font}-Regular.ttf")).to_variant(),
        );
        if racing {
            self.sticker.set_text(words);
        } else {
            self.sticker.set_text(&capitals_only_first(words));
        }
        for strip in &mut self.strips {
            strip.set_visible(look.get(Slot::Glow) > 0);
        }
    }

    /// Lamps and toys that move by themselves. `night` from 0 to 1.
    pub fn animate(&mut self, dt: f32, head: bool, night: f32) {
        self.clock = (self.clock + dt) % 600.0;
        if self.key.is_visible() {
            self.key
                .set_rotation(Vector3::new(0.0, 0.0, self.clock * 1.6 % (2.0 * PI)));
        }
        let bar = head && self.look.get(Slot::Roof) == 2;
        let glow = if bar { 12.0f32 } else { 0.0 };
        self.roof_lamps
            .set_instance_shader_parameter("glow", &glow.to_variant());
        self.roof_beam.set_visible(bar);

        let glow = self.look.get(Slot::Glow);
        let color = glow_color(glow, self.clock);
        if glow > 0 {
            self.strip_paint
                .set_shader_parameter("color", &color.to_variant());
            self.strip_paint
                .set_shader_parameter("unlit", &color.to_variant());
            for strip in &mut self.strips {
                strip.set_instance_shader_parameter("glow", &(2.0 + 3.0 * night).to_variant());
            }
        }
        for light in &mut self.under_lights {
            // By day nobody would see them on the road.
            light.set_visible(glow > 0 && night > 0.02);
            light.set_color(color);
            light.set("light_energy", &(2.0 * night).to_variant());
        }
    }

    /// `turn` from -1 (left) to 1 (right).
    pub fn pose_steering_wheel(&mut self, turn: f32) {
        self.steering_rim
            .set_rotation(Vector3::new(0.0, 0.0, -turn * 7.5));
    }

    pub fn set_dials(&mut self, speed_kmh: f32, rpm: f32, lit: bool) {
        show_dials(&mut self.dials, speed_kmh, rpm, lit);
        self.inside
            .set_shader_parameter("lit", &f32::from(u8::from(lit)).to_variant());
    }

    pub fn set_lights(&mut self, lights: Lights, daylight: bool) {
        light_lamps(&mut self.lamps, lights, daylight);
        for beam in &mut self.beams {
            beam.set_visible(lights.head);
        }
    }

    /// The wipers finish their pass after they are switched off. `rain` falls
    /// on the windscreen, `speed` in metres per second blows the drops up.
    pub fn wipe(&mut self, wipers: Wipers, rain: f32, speed: f32, dt: f32) {
        let wet = &mut self.wet;
        let goal = rain.clamp(0.0, 1.0).powf(0.6);
        // A wet screen dries slowly, faster in the wind of the drive.
        let seconds = if goal > wet.water {
            7.0 / (0.5 + rain)
        } else {
            45.0 / (1.0 + speed * 0.15)
        };
        wet.water += (goal - wet.water) * (1.0 - (-dt / seconds).exp());
        wet.run = (wet.run + dt * (0.035 - 0.12 * ((speed - 12.0) / 18.0).clamp(0.0, 1.0))) % 500.0;
        wet.rest += (1.0 - wet.rest) * (1.0 - (-dt * (0.04 + 0.30 * rain)).exp());
        wet.idle += dt;

        let moving = self.wipe > 0.0;
        let due = match wipers {
            Wipers::Off => false,
            Wipers::Slow => wet.idle > WIPE_PAUSE,
            Wipers::Fast => true,
        };
        if moving || due {
            let pass = if wipers == Wipers::Fast {
                FAST_WIPE_SECONDS
            } else {
                WIPE_SECONDS
            };
            self.wipe += dt / pass;
            if self.wipe >= 1.0 {
                self.wet.rest = 0.12;
                self.wet.idle = 0.0;
                self.wipe = if wipers == Wipers::Fast {
                    self.wipe - 1.0
                } else {
                    0.0
                };
            }
            let angle = WIPE_ANGLE * 0.5 * (1.0 - (self.wipe * 2.0 * PI).cos());
            self.pose_wipers(angle);
        }
        let Wetness {
            water, run, rest, ..
        } = self.wet;
        for (name, value) in [
            ("screen_water", water),
            ("screen_run", run),
            ("wiper_rest", rest),
        ] {
            self.glass
                .set_instance_shader_parameter(name, &value.to_variant());
        }
    }

    /// Whether the camera is behind this glass. Drops then bend the light,
    /// which costs a copy of the picture.
    pub fn look_through(&mut self, inside: bool) {
        let near = inside && self.wet.water > 0.02;
        if near != self.near {
            self.near = near;
            let shader = &self.glasses[usize::from(near)];
            self.glass_paint.set_shader(shader);
        }
    }

    /// How much water is on the windscreen, from 0 to 1.
    pub fn screen_water(&self) -> f32 {
        self.wet.water
    }

    pub fn wiper(&self) -> f32 {
        self.wipe
    }

    fn pose_wipers(&mut self, angle: f32) {
        let length = self.wiper_length;
        let screen = &self.screen;
        let at = |p: Vec3| crate::convert::to_godot(p);
        for (pivot, x) in self.wipers.iter_mut().zip(self.wiper_at) {
            // The ends of the blade follow the curve of the glass.
            let foot = screen.at(x, 0.02);
            let (sin, cos) = angle.sin_cos();
            let tip = screen.at(x - length * cos, 0.02 + length * sin);
            let along = (tip - foot).normalize();
            let inward = screen.inward();
            let across = along.cross(inward).normalize();
            let inward = across.cross(along);
            let basis = Basis::from_cols(at(across), at(along), at(inward));
            pivot.set_transform(Transform3D::new(basis, at(foot - inward * 0.022)));
        }
        let back = if self.wipe > 0.5 { 1.0 } else { 0.0 };
        for (name, value) in [("wiper_angle", angle), ("wiper_back", back)] {
            self.glass
                .set_instance_shader_parameter(name, &value.to_variant());
        }
    }
}
