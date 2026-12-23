//! Quality presets. High is meant for an RTX 2060 at 1080p, but no preset has
//! been timed on a real graphics card yet.

use crate::lang::tr;
use godot::classes::environment::SdfgiYScale;
use godot::classes::geometry_instance_3d::GiMode;
use godot::classes::rendering_server::{
    EnvironmentSdfgiFramesToConverge, EnvironmentSdfgiFramesToUpdateLight,
    EnvironmentSdfgiRayCount, ShadowQuality,
};
use godot::classes::viewport::{AnisotropicFiltering, Msaa, ScreenSpaceAa};
use godot::classes::{Environment, GeometryInstance3D, Node, RenderingServer, Viewport};
use godot::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quality {
    Low,
    Medium,
    High,
    Ultra,
}

impl Quality {
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "low" => Self::Low,
            "medium" => Self::Medium,
            "high" => Self::High,
            "ultra" => Self::Ultra,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Low => tr("Rendah"),
            Self::Medium => tr("Sedang"),
            Self::High => tr("Tinggi"),
            Self::Ultra => tr("Ultra"),
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High => Self::Ultra,
            Self::Ultra => Self::Low,
        }
    }

    /// Trees closer than this are drawn as full models.
    pub fn tree_distance(self) -> f32 {
        [45.0, 75.0, 110.0, 170.0][self as usize]
    }

    /// Bars, pots and chairs of buildings closer than this are drawn.
    pub fn detail_distance(self) -> f32 {
        [45.0, 75.0, 110.0, 160.0][self as usize]
    }

    /// Fences, benches, banners and street lamps.
    pub fn prop_distance(self) -> f32 {
        [140.0, 200.0, 300.0, 420.0][self as usize]
    }

    pub fn grass_distance(self) -> f32 {
        [22.0, 40.0, 60.0, 80.0][self as usize]
    }

    /// Grass tufts per square metre next to the car.
    pub fn grass_density(self) -> f32 {
        [1.5, 3.5, 6.0, 9.0][self as usize]
    }

    pub fn apply(self, viewport: &mut Gd<Viewport>, environment: &mut Gd<Environment>) {
        let high = self >= Self::High;
        let low = self == Self::Low;
        viewport.set_msaa_3d(if low { Msaa::MSAA_2X } else { Msaa::MSAA_4X });
        viewport.set_screen_space_aa(ScreenSpaceAa::FXAA);
        viewport.set_scaling_3d_scale(if low { 0.8 } else { 1.0 });
        viewport.set_anisotropic_filtering_level(match self {
            Self::Low => AnisotropicFiltering::ANISOTROPY_2X,
            Self::Medium => AnisotropicFiltering::ANISOTROPY_4X,
            Self::High | Self::Ultra => AnisotropicFiltering::ANISOTROPY_16X,
        });
        environment.set_ssao_enabled(!low);
        // Bounced light: sky and sun reach under roofs and trees only as far as
        // they really could. Ultra adds the small-scale bounce of the picture.
        self.bounce_light(high, environment);
        environment.set_ssil_enabled(self == Self::Ultra);
        environment.set_ssr_enabled(high);
        let mut server = RenderingServer::singleton();
        server.directional_shadow_atlas_set_size([2048, 4096, 4096, 8192][self as usize], true);
        server.directional_soft_shadow_filter_set_quality(match self {
            Self::Low => ShadowQuality::SOFT_LOW,
            Self::Medium => ShadowQuality::SOFT_MEDIUM,
            Self::High => ShadowQuality::SOFT_HIGH,
            Self::Ultra => ShadowQuality::SOFT_ULTRA,
        });
    }

    /// The finest cells are half a metre and reach 32 m; four levels reach 256 m.
    pub fn bounce_light(self, on: bool, environment: &mut Gd<Environment>) {
        environment.set_sdfgi_enabled(on);
        environment.set_sdfgi_cascades(4);
        environment.set_sdfgi_min_cell_size(0.5);
        environment.set_sdfgi_y_scale(SdfgiYScale::SCALE_75_PERCENT);
        environment.set_sdfgi_use_occlusion(true);
        environment.set_sdfgi_read_sky_light(true);
        environment.set_sdfgi_bounce_feedback(0.45);
        environment.set_sdfgi_energy(1.0);
        let mut server = RenderingServer::singleton();
        server.gi_set_use_half_resolution(self != Self::Ultra);
        server.environment_set_sdfgi_ray_count(EnvironmentSdfgiRayCount::COUNT_16);
        server.environment_set_sdfgi_frames_to_converge(
            EnvironmentSdfgiFramesToConverge::IN_30_FRAMES,
        );
        server.environment_set_sdfgi_frames_to_update_light(
            EnvironmentSdfgiFramesToUpdateLight::IN_4_FRAMES,
        );
    }
}

/// Moving things take bounced light but must not leave their shape in it.
pub fn keep_out_of_bounce(node: &Gd<Node>) {
    if let Ok(mut shape) = node.clone().try_cast::<GeometryInstance3D>()
        && shape.get_gi_mode() == GiMode::STATIC
    {
        shape.set_gi_mode(GiMode::DYNAMIC);
    }
    for child in node.get_children().iter_shared() {
        keep_out_of_bounce(&child);
    }
}
