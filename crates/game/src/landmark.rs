//! Landmarks of the map, seen from kilometres away: always there, with ever
//! simpler models further off.

use crate::convert::to_godot;
use crate::ferry::Solid;
use crate::scenery::{find_mesh, load_material};
use geo::WorldPos;
use glam::DVec2;
use godot::classes::geometry_instance_3d::{GiMode, ShadowCastingSetting, VisibilityRangeFadeMode};
use godot::classes::{Mesh, MeshInstance3D, Node3D, PackedScene, ResourceLoader, Shape3D};
use godot::prelude::*;
use map_format::{Landmark, LandmarkKind};
use std::collections::HashMap;

/// End of each model's name and the distance up to which it is drawn.
const VIEWS: [(&str, f32); 3] = [("", 380.0), ("_mid", 1600.0), ("_far", 0.0)];
/// Models overlap this far while the view moves, so they do not flicker.
const MARGIN: f32 = 15.0;

struct LandmarkModel {
    views: Vec<Gd<Mesh>>,
    solid: Gd<Shape3D>,
}

pub struct LandmarkModels(HashMap<LandmarkKind, LandmarkModel>);

impl LandmarkModels {
    pub fn load() -> Result<Self, String> {
        let material = load_material("res://materials/landmark.tres");
        let mut models = HashMap::new();
        for kind in LandmarkKind::ALL {
            let (path, name) = match kind {
                LandmarkKind::SigerTower => {
                    ("res://assets/landmarks/siger_tower.glb", "SigerTower")
                }
            };
            let scene = ResourceLoader::singleton()
                .load(path)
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
                    mesh.clone().surface_set_material(i, material.as_ref());
                }
            }
            models.insert(kind, LandmarkModel { views, solid });
        }
        Ok(Self(models))
    }
}

pub struct Monument {
    kind: LandmarkKind,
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
    ) -> Self {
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
        for (mesh, (_, end)) in models.0[&landmark.kind].views.iter().zip(VIEWS) {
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
        Self {
            kind: landmark.kind,
            root,
            at: WorldPos::new(at.x, at.y, landmark.up),
            solid: None,
        }
    }

    /// People and cars can touch it. Call before the first `move_to_origin`.
    pub fn make_solid(&mut self, models: &LandmarkModels, space: Rid) {
        self.solid = Some(Solid::with(models.0[&self.kind].solid.clone(), space));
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
