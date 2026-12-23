//! The car as it is drawn: a fictional SUV from `tools/assets/make_car.py`.

use crate::custom::{Look, Slot};
use glam::{Vec2, Vec3};
use godot::classes::base_material_3d::{CullMode, ShadingMode};
use godot::classes::decal::DecalTexture;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::image::Format;
use godot::classes::{
    BoxMesh, Decal, GeometryInstance3D, Image, ImageTexture, Label3D, Material, MeshInstance3D,
    OmniLight3D, PackedScene, ResourceLoader, Shader, ShaderMaterial, SpotLight3D,
    StandardMaterial3D, Texture2D,
};
use godot::prelude::*;
use std::f32::consts::PI;
use vehicle_core::WHEELS;

/// Driver's eyes relative to the centre of mass. The driver sits on the right.
pub const DRIVER_EYES: Vec3 = Vec3::new(0.37, 0.79, 0.16);

/// One pass of the wipers, there and back.
const WIPE_SECONDS: f32 = 1.5;
/// How far they turn. The glass shader knows the same number.
const WIPE_ANGLE: f32 = 1.62;
const WIPERS: [f32; 2] = [0.58, 0.02];

/// What the driver and the weather switch on. Brightness from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lights {
    pub head: bool,
    pub brake: bool,
    pub reverse: bool,
}

pub struct CarModel {
    pub root: Gd<Node3D>,
    wheels: [Gd<Node3D>; WHEELS],
    steering_rim: Gd<Node3D>,
    dials: Gd<MeshInstance3D>,
    glass: Gd<MeshInstance3D>,
    wipers: [Gd<Node3D>; 2],
    wipe: f32,
    lamps: Vec<(&'static str, Gd<MeshInstance3D>)>,
    beams: Vec<Gd<SpotLight3D>>,
    /// Everything that takes the paint, and the wheels with their own colour.
    coats: Vec<Gd<ShaderMaterial>>,
    rims: Gd<ShaderMaterial>,
    /// Slot, option and what it adds to the car.
    extras: Vec<(Slot, usize, Gd<MeshInstance3D>)>,
    roof_lamps: Gd<MeshInstance3D>,
    roof_beam: Gd<SpotLight3D>,
    key: Gd<MeshInstance3D>,
    sticker: Gd<Label3D>,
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
const CAR_PART: u32 = 4;

/// Layer only a camera that looks for nothing but the car sees.
pub const CAR_ALONE: u32 = 1 << 10;

/// Where the clockwork key is stuck into the tailgate.
const KEYHOLE: Vec3 = Vec3::new(0.0, 0.37, 2.15);

fn load<T: Inherits<godot::classes::Resource>>(path: &str) -> Option<Gd<T>> {
    ResourceLoader::singleton().load(path)?.try_cast().ok()
}

fn material(shader: &str) -> Gd<ShaderMaterial> {
    let mut m = ShaderMaterial::new_gd();
    if let Some(shader) = load::<Shader>(&format!("res://shaders/{shader}.gdshader")) {
        m.set_shader(&shader);
    }
    m
}

fn textured(shader: &str, parameter: &str, texture: &str) -> Gd<ShaderMaterial> {
    let mut m = material(shader);
    let texture = load::<Texture2D>(&format!("res://assets/car/{texture}.webp"));
    m.set_shader_parameter(parameter, &texture.to_variant());
    m
}

/// Everything of the car that is drawn.
fn parts_of(root: &Gd<Node3D>) -> Vec<Gd<GeometryInstance3D>> {
    root.find_children_ex("*")
        .type_("GeometryInstance3D")
        .owned(false)
        .done()
        .iter_shared()
        .map(|n| n.cast())
        .collect()
}

/// The dark place under a car, where the light of the sky does not reach.
/// Shadow maps only know the sun, so in the shade the car would seem to float.
fn ground_shade() -> Gd<Decal> {
    const SIDE: i32 = 96;
    // Half the car, and how far the shade reaches past it, in metres.
    let (half, reach) = (Vec2::new(0.92, 2.3), 0.55);
    let whole = half + Vec2::splat(reach);
    let mut image = Image::create_empty(SIDE, SIDE, false, Format::RGBA8).expect("a small image");
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = (Vec2::new(x as f32, y as f32) + Vec2::splat(0.5)) / SIDE as f32;
            let at = ((at * 2.0 - Vec2::ONE) * whole).abs();
            // Distance to the outline, positive outside.
            let past = (at - half + Vec2::splat(0.45)).max(Vec2::ZERO).length() - 0.45;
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
    decal.set_position(Vector3::new(0.0, -0.70, 0.05));
    decal.set_upper_fade(0.6);
    decal.set_lower_fade(0.4);
    decal.set_cull_mask(1);
    decal
}

impl CarModel {
    /// Takes the car out of the picture but leaves its lamps on. A camera for
    /// `CAR_ALONE` sees it as a plain white shape.
    pub fn become_shape(&self) {
        let mut white = StandardMaterial3D::new_gd();
        white.set_shading_mode(ShadingMode::UNSHADED);
        white.set_cull_mode(CullMode::DISABLED);
        self.ground_shade.clone().set_visible(false);
        for mut node in parts_of(&self.root) {
            node.set_material_override(&white);
            node.set_layer_mask(CAR_ALONE);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        }
    }

    pub fn new() -> Self {
        let mut root = Node3D::new_alloc();
        root.set_name("Car");
        let scene = load::<PackedScene>("res://assets/car/raizan.glb")
            .and_then(|s| s.instantiate())
            .expect("the car model is part of the project");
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

        let paint = textured("car_body", "mask", "mask");
        place("Body", &paint);
        let mut plain_paint = textured("car_body", "mask", "mask");
        plain_paint.set_shader_parameter("masked", &false.to_variant());
        place("Mirrors", &plain_paint);
        let mut lining = textured("car_body", "mask", "mask");
        lining.set_shader_parameter("lining", &true.to_variant());
        place("Lining", &lining);
        let parts = material("car_part");
        for name in ["Outside", "Housings", "Cabin"] {
            place(name, &parts);
        }
        place("Plates", &textured("car_plate", "print", "plate"));
        let dials = place("Dials", &textured("car_dials", "face", "dials"));

        const LAMPS: [(&str, [f32; 3], [f32; 3]); 7] = [
            ("LampMain", [1.0, 0.95, 0.86], [0.75, 0.77, 0.80]),
            ("LampDay", [0.93, 0.97, 1.0], [0.70, 0.71, 0.73]),
            ("LampTurn", [1.0, 0.45, 0.05], [0.60, 0.40, 0.22]),
            ("LampTail", [1.0, 0.03, 0.01], [0.42, 0.02, 0.02]),
            ("LampBrake", [1.0, 0.03, 0.01], [0.42, 0.02, 0.02]),
            ("LampReverse", [1.0, 0.98, 0.93], [0.72, 0.70, 0.70]),
            ("LampTurnRear", [1.0, 0.45, 0.05], [0.60, 0.30, 0.15]),
        ];
        let lamps = LAMPS
            .iter()
            .map(|&(name, color, unlit)| {
                let mut m = material("car_lamp");
                let rgb = |c: [f32; 3]| Color::from_rgb(c[0], c[1], c[2]).to_variant();
                m.set_shader_parameter("color", &rgb(color));
                m.set_shader_parameter("unlit", &rgb(unlit));
                (name, place(name, &m))
            })
            .collect();

        // The glass is the body once more, drawn where the mask has windows.
        let mut glass = MeshInstance3D::new_alloc();
        glass.set_name("Glass");
        glass.set_layer_mask(SEALED);
        glass.set_mesh(&part("Body").get_mesh().expect("the body has a mesh"));
        let glass_material = textured("car_glass", "mask", "mask");
        glass.set_material_override(&glass_material.upcast::<Material>());
        root.add_child(&glass);

        let under = |parent: &mut Gd<Node3D>, name: &str| {
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(&part(name).get_mesh().expect("car parts have a mesh"));
            node.set_material_override(&parts.clone().upcast::<Material>());
            parent.add_child(&node);
            node
        };
        let mut steering_wheel = Node3D::new_alloc();
        steering_wheel.set_position(Vector3::new(0.37, 0.435, -0.395));
        steering_wheel.set_rotation(Vector3::new(-0.42, 0.0, 0.0));
        let steering_rim = under(&mut steering_wheel, "SteeringWheel").upcast();
        root.add_child(&steering_wheel);

        let rims = material("car_part");
        let wheels = std::array::from_fn(|i| {
            let mut hub = Node3D::new_alloc();
            let mut wheel = under(&mut hub, "Wheel");
            wheel.set_material_override(&rims.clone().upcast::<Material>());
            if i % 2 == 0 {
                // The bright side of the rim is modelled for the right.
                wheel.set_rotation(Vector3::new(0.0, PI, 0.0));
            }
            root.add_child(&hub);
            hub
        });
        let wipers = std::array::from_fn(|_| {
            let mut pivot = Node3D::new_alloc();
            under(&mut pivot, "Wiper");
            root.add_child(&pivot);
            pivot
        });
        let beams = [-0.67f32, 0.67]
            .map(|x| {
                let mut beam = SpotLight3D::new_alloc();
                beam.set_position(Vector3::new(x, 0.17, -2.32));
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
                root.add_child(&beam);
                beam
            })
            .to_vec();
        scene.free();

        let extra = load::<PackedScene>("res://assets/car/parts.glb")
            .and_then(|s| s.instantiate())
            .expect("the extras are part of the project");
        let mut fit = |name: &str, material: &Gd<ShaderMaterial>| {
            let mut node = MeshInstance3D::new_alloc();
            let mesh = extra.get_node_as::<MeshInstance3D>(name).get_mesh();
            node.set_mesh(&mesh.expect("extras have a mesh"));
            node.set_material_override(&material.clone().upcast::<Material>());
            node.set_visible(false);
            root.add_child(&node);
            node
        };
        let dress = material("car_part");
        let mut extras: Vec<_> = EXTRAS
            .iter()
            .map(|&(slot, option, name)| (slot, option, fit(name, &dress)))
            .collect();
        let mut key = extras[EXTRAS.len() - 1].2.clone();
        key.set_position(crate::convert::to_godot(KEYHOLE));
        let mut white = material("car_lamp");
        white.set_shader_parameter("color", &Color::from_rgb(1.0, 0.95, 0.86).to_variant());
        white.set_shader_parameter("unlit", &Color::from_rgb(0.75, 0.77, 0.80).to_variant());
        let roof_lamps = fit("RoofLamps", &white);
        extras.push((Slot::Roof, 2, roof_lamps.clone()));
        extra.free();
        let mut roof_beam = SpotLight3D::new_alloc();
        roof_beam.set_position(Vector3::new(0.0, 1.17, -0.25));
        roof_beam.set_rotation(Vector3::new(-0.09, 0.0, 0.0));
        roof_beam.set("spot_range", &120.0.to_variant());
        roof_beam.set("spot_angle", &42.0.to_variant());
        roof_beam.set("light_energy", &16.0.to_variant());
        roof_beam.set_visible(false);
        root.add_child(&roof_beam);

        // Letters on the rear window, which leans forward.
        let mut sticker = Label3D::new_alloc();
        sticker.set_position(Vector3::new(0.0, 0.515, 2.086));
        sticker.set_rotation(Vector3::new(-0.27, 0.0, 0.0));
        sticker.set_pixel_size(0.0015);
        sticker.set_font_size(64);
        sticker.set_outline_size(14);
        sticker.set_width(700.0);
        sticker.set("vertical_alignment", &2.to_variant());
        sticker.set("autowrap_mode", &2.to_variant());
        sticker.set("shaded", &true.to_variant());
        sticker.set("double_sided", &false.to_variant());
        sticker.set_render_priority(2);
        sticker.set_outline_render_priority(1);
        root.add_child(&sticker);

        // Tubes under the sills, and what they throw on the road.
        let strip_paint = material("car_lamp");
        let strips = [-0.78f32, 0.78].map(|x| {
            let mut tube = BoxMesh::new_gd();
            tube.set_size(Vector3::new(0.018, 0.018, 1.75));
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(&tube);
            node.set_material_override(&strip_paint.clone().upcast::<Material>());
            node.set_position(Vector3::new(x, -0.375, 0.05));
            node.set_visible(false);
            root.add_child(&node);
            node
        });
        let under_lights = [(-0.55f32, -0.9f32), (0.55, -0.9), (-0.55, 1.0), (0.55, 1.0)]
            .map(|(x, z)| {
                let mut light = OmniLight3D::new_alloc();
                light.set_position(Vector3::new(x, -0.28, z));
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
        let ground_shade = ground_shade();
        root.add_child(&ground_shade);
        let mut model = Self {
            root,
            ground_shade,
            wheels,
            steering_rim,
            dials,
            glass,
            wipers,
            wipe: 0.0,
            lamps,
            beams,
            coats: vec![paint, plain_paint, dress],
            rims,
            extras,
            roof_lamps,
            roof_beam,
            key,
            sticker,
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
        self.wheels[i].set_transform(Transform3D::new(basis, crate::convert::to_godot(hub)));
    }

    pub fn set_look(&mut self, look: &Look) {
        self.look = *look;
        let rgb = |slot: Slot| {
            let [r, g, b] = look.color(slot);
            Color::from_rgb(r, g, b).to_variant()
        };
        let number = |slot: Slot| (look.get(slot) as i64).to_variant();
        for m in &mut self.coats {
            m.set_shader_parameter("paint", &rgb(Slot::Paint));
            m.set_shader_parameter("accent", &rgb(Slot::Accent));
            m.set_shader_parameter("finish", &number(Slot::Finish));
            m.set_shader_parameter("pattern", &number(Slot::Pattern));
        }
        self.rims.set_shader_parameter("rims", &rgb(Slot::Rims));
        for (slot, option, node) in &mut self.extras {
            node.set_visible(look.get(*slot) == *option);
        }
        let words = match look.get(Slot::Sticker) {
            0 => "",
            _ => look.option(Slot::Sticker),
        };
        self.sticker.set_text(words);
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
        let color = match glow {
            1 => Color::from_rgb(0.85, 0.92, 1.0),
            2 => Color::from_rgb(0.05, 0.25, 1.0),
            3 => Color::from_rgb(0.50, 0.05, 1.0),
            4 => Color::from_rgb(1.0, 0.08, 0.50),
            5 => Color::from_rgb(0.10, 1.0, 0.15),
            _ => Color::from_hsv(f64::from(self.clock * 0.35).fract(), 0.95, 1.0),
        };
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
        for (name, value) in [
            ("speed", speed_kmh),
            ("rpm", rpm),
            ("lit", f32::from(u8::from(lit))),
        ] {
            self.dials
                .set_instance_shader_parameter(name, &value.to_variant());
        }
    }

    pub fn set_lights(&mut self, lights: Lights, daylight: bool) {
        let on = |on: bool, glow: f32| if on { glow } else { 0.0 };
        // By day a lamp has to outshine the sun to be seen.
        let day = if daylight { 1.8 } else { 1.0 };
        for (name, node) in &mut self.lamps {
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
        for beam in &mut self.beams {
            beam.set_visible(lights.head);
        }
    }

    /// The wipers finish their pass after the rain has stopped.
    pub fn wipe(&mut self, raining: bool, dt: f32) {
        if raining || self.wipe > 0.0 {
            self.wipe += dt / WIPE_SECONDS;
            if self.wipe >= 1.0 {
                self.wipe = if raining { self.wipe - 1.0 } else { 0.0 };
            }
            let angle = WIPE_ANGLE * 0.5 * (1.0 - (self.wipe * 2.0 * PI).cos());
            self.pose_wipers(angle);
        }
    }

    pub fn wiper(&self) -> f32 {
        self.wipe
    }

    fn pose_wipers(&mut self, angle: f32) {
        const LENGTH: f32 = 0.55;
        let at = |p: Vec3| crate::convert::to_godot(p);
        for (pivot, x) in self.wipers.iter_mut().zip(WIPERS) {
            // The ends of the blade follow the curve of the glass.
            let foot = windscreen(x, 0.02);
            let (sin, cos) = angle.sin_cos();
            let tip = windscreen(x - LENGTH * cos, 0.02 + LENGTH * sin);
            let along = (tip - foot).normalize();
            let inward = Vec3::new(0.0, -0.78, 0.625);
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

/// Point on the windscreen: metres to the right, and metres up along the glass.
/// Same curve as in `make_car.py`.
fn windscreen(x: f32, up: f32) -> Vec3 {
    let bend = 0.115 * (x / 0.7).powi(2);
    Vec3::new(x, 0.405 + 0.625 * up, -1.015 + bend + 0.78 * up)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wipers_stay_on_the_windscreen() {
        for x in WIPERS {
            for step in 0..=10 {
                let angle = WIPE_ANGLE * step as f32 / 10.0;
                let tip = windscreen(x - 0.55 * angle.cos(), 0.02 + 0.55 * angle.sin());
                assert!(tip.x.abs() < 0.70, "{tip}");
                assert!((0.40..0.86).contains(&tip.y), "{tip}");
            }
        }
        const { assert!(WIPE_ANGLE < 1.7) };
    }
}
