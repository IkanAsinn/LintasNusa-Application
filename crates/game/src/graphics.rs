//! Quality presets. High is meant for an RTX 2060 at 1080p, but no preset has
//! been timed on a real graphics card yet.

use crate::lang::tr;
use godot::classes::rendering_server::ShadowQuality;
use godot::classes::viewport::{AnisotropicFiltering, Msaa, ScreenSpaceAa};
use godot::classes::{Environment, RenderingServer, Viewport};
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
        environment.set_ssil_enabled(high);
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
}
