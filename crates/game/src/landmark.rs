//! Landmarks of the map, seen from kilometres away: always there, with ever
//! simpler models further off.

use crate::convert::to_godot;
use crate::ferry::Solid;
use crate::scenery::{find_mesh, load_material};
use geo::WorldPos;
use glam::DVec2;
use godot::classes::geometry_instance_3d::{GiMode, ShadowCastingSetting, VisibilityRangeFadeMode};
use godot::classes::{
    Material, Mesh, MeshInstance3D, Node3D, PackedScene, ResourceLoader, Shape3D,
};
use godot::prelude::*;
use map_format::{Landmark, LandmarkKind};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// End of each model's name and the distance up to which it is drawn.
const VIEWS: [(&str, f32); 3] = [("", 380.0), ("_mid", 1600.0), ("_far", 0.0)];
/// Models overlap this far while the view moves, so they do not flicker.
const MARGIN: f32 = 15.0;

struct LandmarkModel {
    views: Vec<Gd<Mesh>>,
    solid: Gd<Shape3D>,
}

/// Loaded when an island first needs them.
pub struct LandmarkModels {
    material: Option<Gd<Material>>,
    loaded: RefCell<HashMap<LandmarkKind, Rc<LandmarkModel>>>,
}

impl LandmarkModels {
    pub fn new() -> Self {
        Self {
            material: load_material("res://materials/landmark.tres"),
            loaded: RefCell::default(),
        }
    }

    fn get(&self, kind: LandmarkKind) -> Result<Rc<LandmarkModel>, String> {
        if let Some(model) = self.loaded.borrow().get(&kind) {
            return Ok(model.clone());
        }
        let model = Rc::new(self.load(kind)?);
        self.loaded.borrow_mut().insert(kind, model.clone());
        Ok(model)
    }

    fn load(&self, kind: LandmarkKind) -> Result<LandmarkModel, String> {
        let (file, name) = match kind {
            LandmarkKind::SigerTower => ("siger_tower", "SigerTower"),
            LandmarkKind::NationalMonument => ("monas", "NationalMonument"),
            LandmarkKind::AirmanStatue => ("dirgantara", "AirmanStatue"),
            LandmarkKind::JakartaStadium => ("stadium", "JakartaStadium"),
            LandmarkKind::AlJabbar => ("al_jabbar", "AlJabbar"),
            LandmarkKind::GedungSate => ("gedung_sate", "GedungSate"),
            LandmarkKind::MonumenJogja => ("monjali", "MonumenJogja"),
            LandmarkKind::Prambanan => ("prambanan", "Prambanan"),
            LandmarkKind::AlAkbar => ("al_akbar", "AlAkbar"),
            LandmarkKind::SuramaduBridge => ("suramadu", "SuramaduBridge"),
            LandmarkKind::AmperaBridge => ("ampera", "AmperaBridge"),
            LandmarkKind::ClockTower => ("jam_gadang", "ClockTower"),
            LandmarkKind::Baiturrahman => ("baiturrahman", "Baiturrahman"),
        };
        let path = format!("res://assets/landmarks/{file}.glb");
        let scene = ResourceLoader::singleton()
            .load(&path)
            .and_then(|r| r.try_cast::<PackedScene>().ok())
            .and_then(|s| s.instantiate())
            .ok_or_else(|| format!("{path}: cannot be loaded; import the project first"))?;
        let views: Vec<_> = VIEWS
            .iter()
            .filter_map(|(end, _)| find_mesh(&scene, &format!("{name}{end}")))
            .collect();
        let solid = find_mesh(&scene, &format!("{name}_solid"))
            .and_then(|m| m.create_trimesh_shape())
            .map(|s| s.upcast());
        scene.free();
        let (Some(solid), true) = (solid, views.len() == VIEWS.len()) else {
            return Err(format!("{path}: a model is missing"));
        };
        for mesh in &views {
            for i in 0..mesh.get_surface_count() {
                mesh.clone().surface_set_material(i, self.material.as_ref());
            }
        }
        Ok(LandmarkModel { views, solid })
    }
}

pub struct Monument {
    model: Rc<LandmarkModel>,
    root: Gd<Node3D>,
    at: WorldPos,
    solid: Option<Solid>,
}

impl Monument {
    /// `to_here` leads from the plane of its island to the one of the world.
    pub fn new(
        landmark: &Landmark,
        models: &LandmarkModels,
        parent: &mut Gd<Node3D>,
        to_here: &dyn Fn(DVec2) -> DVec2,
    ) -> Result<Self, String> {
        let model = models.get(landmark.kind)?;
        let place = DVec2::new(landmark.east, landmark.north);
        let at = to_here(place);
        // Models look north at first. The planes of two islands differ in scale
        // only.
        let turn = -landmark.heading_deg.to_radians();
        let scale = (to_here(place + DVec2::X * 100.0).distance(at) / 100.0) as f32;
        let mut root = Node3D::new_alloc();
        root.set_rotation(Vector3::new(0.0, turn as f32, 0.0));
        root.set_scale(Vector3::new(scale, 1.0, scale));
        let mut begin = 0.0;
        for (mesh, (_, end)) in model.views.iter().zip(VIEWS) {
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(mesh);
            node.set_visibility_range_begin(begin);
            node.set_visibility_range_end(end);
            node.set_visibility_range_begin_margin(if begin > 0.0 { MARGIN } else { 0.0 });
            node.set_visibility_range_end_margin(if end > 0.0 { MARGIN } else { 0.0 });
            node.set_visibility_range_fade_mode(VisibilityRangeFadeMode::DISABLED);
            if begin > 0.0 {
                node.set_gi_mode(GiMode::DISABLED);
                node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            }
            root.add_child(&node);
            begin = end;
        }
        parent.add_child(&root);
        Ok(Self {
            model,
            root,
            at: WorldPos::new(at.x, at.y, landmark.up),
            solid: None,
        })
    }

    /// People and cars can touch it. Call before the first `move_to_origin`.
    pub fn make_solid(&mut self, space: Rid) {
        self.solid = Some(Solid::with(self.model.solid.clone(), space));
    }

    pub fn move_to_origin(&mut self, origin: DVec2) {
        self.root.set_position(to_godot(self.at.to_local(origin)));
        if let Some(solid) = &self.solid {
            solid.place(self.root.get_transform());
        }
    }

    /// Takes it out of the world.
    pub fn close(mut self) {
        // With the whole game closing the node may be gone already.
        if self.root.is_instance_valid() {
            self.root.queue_free();
        }
    }
}
