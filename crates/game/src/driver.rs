//! A person at the wheel. So far a sample for the showroom, `--driver`.
//! The model and `NAME.toml` are written by `tools/assets/make_people.py`.

use crate::car_model::load;
use crate::convert::to_godot;
use glam::Vec3;
use godot::classes::base_material_3d::{
    AlphaAntiAliasing, CullMode, Feature, Flags, TextureChannel, TextureParam, Transparency,
};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{ArrayMesh, Material, MeshInstance3D, PackedScene, StandardMaterial3D};
use godot::prelude::*;
use serde::Deserialize;

const FOLDER: &str = "res://assets/people";

/// How a person sits in the vehicle they were posed for.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Seat {
    vehicle: String,
    /// The model starts at the hips; where they are in the vehicle.
    hips: Vec3,
    /// How far the seat slides towards the wheel, metres.
    slide: f32,
    /// Low and high corners of the boxes that hold the seat, pair after pair.
    seat: Vec<Vec3>,
}

pub struct Driver {
    root: Gd<Node3D>,
}

impl Driver {
    /// Puts the person in the seat. Only the vehicle they were posed for fits.
    pub fn sit(name: &str, id: &str, car: &mut Gd<Node3D>) -> Result<Self, String> {
        let file = format!("{FOLDER}/{name}.toml");
        let text = godot::classes::FileAccess::get_file_as_string(&file).to_string();
        let seat: Seat = toml::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        if seat.vehicle != id {
            return Err(format!("{name} only fits {}", seat.vehicle));
        }
        let scene = load::<PackedScene>(&format!("{FOLDER}/{name}.glb"));
        let mut root = scene
            .and_then(|s| s.instantiate())
            .and_then(|n| n.try_cast::<Node3D>().ok())
            .ok_or_else(|| format!("{name} has no model"))?;
        root.set_name("Driver");
        root.set_position(to_godot(seat.hips));
        car.add_child(&root);
        for node in meshes(&root) {
            dress(node);
        }
        slide_seat(car, &seat);
        let mut driver = Self { root };
        driver.first_person(false);
        Ok(driver)
    }

    /// Shows only the hands and a little of the arms, as the driver sees them.
    /// The shadow of the whole person stays.
    pub fn first_person(&mut self, on: bool) {
        for mut node in meshes(&self.root) {
            if node.get_name() == "Hands" {
                node.set_visible(on);
            } else {
                node.set_cast_shadows_setting(if on {
                    ShadowCastingSetting::SHADOWS_ONLY
                } else {
                    ShadowCastingSetting::ON
                });
            }
        }
    }
}

fn meshes(root: &Gd<Node3D>) -> Vec<Gd<MeshInstance3D>> {
    root.find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done()
        .iter_shared()
        .map(|n| n.cast())
        .collect()
}

fn dress(mut node: Gd<MeshInstance3D>) {
    let Some(mesh) = node.get_mesh() else { return };
    for i in 0..mesh.get_surface_count() {
        let name = mesh
            .surface_get_material(i)
            .map(|m| m.get_name().to_string())
            .unwrap_or_default();
        node.set_surface_override_material(i, &material(&name));
    }
}

fn material(name: &str) -> Gd<Material> {
    let mut m = StandardMaterial3D::new_gd();
    let mut picture = |slot: TextureParam, file: &str| {
        let texture = load::<godot::classes::Texture2D>(&format!("{FOLDER}/{file}.webp"));
        m.set_texture(slot, texture.as_ref());
    };
    let (roughness, specular) = match name {
        "skin" | "hands" | "wrists" => {
            picture(TextureParam::ALBEDO, "skin_color");
            picture(TextureParam::NORMAL, "skin_normal");
            picture(TextureParam::ROUGHNESS, "skin_rough");
            m.set_feature(Feature::NORMAL_MAPPING, true);
            m.set_roughness_texture_channel(TextureChannel::GREEN);
            if name == "wrists" {
                // The arm fades out behind the wrist. Never write its depth:
                // clear skin in the depth pass hung the software renderer.
                m.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
                m.set_transparency(Transparency::ALPHA);
                // After the glass of the car.
                m.set_render_priority(1);
            } else if name == "skin" {
                m.set_feature(Feature::SUBSURFACE_SCATTERING, true);
                m.set_subsurface_scattering_strength(0.12);
                m.set_flag(Flags::SUBSURFACE_MODE_SKIN, true);
            }
            (1.0, 0.35)
        }
        "clothes" => {
            picture(TextureParam::ALBEDO, "clothes_color");
            picture(TextureParam::NORMAL, "clothes_normal");
            m.set_feature(Feature::NORMAL_MAPPING, true);
            m.set_cull_mode(CullMode::DISABLED);
            (0.92, 0.25)
        }
        "shoes" => {
            picture(TextureParam::ALBEDO, "shoes");
            (0.55, 0.4)
        }
        "eye" => {
            picture(TextureParam::ALBEDO, "eye");
            (0.14, 0.3)
        }
        "lashes" => {
            picture(TextureParam::ALBEDO, name);
            m.set_transparency(Transparency::ALPHA);
            m.set_cull_mode(CullMode::DISABLED);
            (0.8, 0.2)
        }
        _ => {
            picture(TextureParam::ALBEDO, name);
            m.set_transparency(Transparency::ALPHA_SCISSOR);
            m.set_alpha_scissor_threshold(0.30);
            m.set_alpha_antialiasing(AlphaAntiAliasing::ALPHA_TO_COVERAGE);
            m.set_cull_mode(CullMode::DISABLED);
            (0.75, 0.25)
        }
    };
    m.set_roughness(roughness);
    m.set_specular(specular);
    m.upcast()
}

/// Moves the driver's seat in a copy of the cabin.
fn slide_seat(car: &Gd<Node3D>, seat: &Seat) {
    let Some(mut cabin) = car.try_get_node_as::<MeshInstance3D>("Cabin") else {
        return;
    };
    let Some(mesh) = cabin.get_mesh() else { return };
    let held = |at: Vec3| {
        let inside = |b: &[Vec3]| at.cmpge(b[0]).all() && at.cmple(b[1]).all();
        seat.seat.chunks_exact(2).any(inside)
    };
    let mut moved = ArrayMesh::new_gd();
    for i in 0..mesh.get_surface_count() {
        let mut arrays = mesh.surface_get_arrays(i);
        let slot = ArrayType::VERTEX.ord() as usize;
        let mut points: PackedVector3Array = arrays.at(slot).to();
        for p in points.as_mut_slice() {
            if held(Vec3::new(p.x, p.y, p.z)) {
                p.z -= seat.slide;
            }
        }
        arrays.set(slot, &points.to_variant());
        moved.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    }
    cabin.set_mesh(&moved);
}
