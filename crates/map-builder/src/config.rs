use crate::{Result, in_file};
use geo::{Island, LatLon};
use map_format::{RegionText, RoadClass, RoadSurface};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

const BUILT_IN_DEFAULTS: &str = include_str!("../config/road_defaults.toml");

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadDefaults {
    pub max_shift_m: f64,
    pub earthwork_reach_m: f64,
    pub corner_radius_m: f64,
    /// Ramps and slip roads (`highway=*_link`) differ from the road they serve.
    pub link: LinkDefaults,
    class: BTreeMap<String, ClassDefaults>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassDefaults {
    pub lanes: u8,
    pub lane_width_m: f64,
    pub shoulder_m: f64,
    pub speed_kmh: u8,
    pub max_grade: f64,
    /// Standard deviation of the plan smoothing.
    pub curve_smoothing_m: f64,
    /// Standard deviation of the height smoothing.
    pub profile_smoothing_m: f64,
    pub surface: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkDefaults {
    /// Of a one-way ramp with one lane.
    pub lane_width_m: f64,
    pub shoulder_m: f64,
    pub speed_kmh: u8,
}

pub fn class_name(class: RoadClass) -> &'static str {
    match class {
        RoadClass::Motorway => "motorway",
        RoadClass::Trunk => "trunk",
        RoadClass::Primary => "primary",
        RoadClass::Secondary => "secondary",
        RoadClass::Tertiary => "tertiary",
        RoadClass::Residential => "residential",
        RoadClass::Service => "service",
        RoadClass::Track => "track",
    }
}

pub fn parse_surface(value: &str) -> Option<RoadSurface> {
    Some(match value {
        "asphalt" | "paved" | "chipseal" => RoadSurface::Asphalt,
        "concrete" | "concrete:plates" | "concrete:lanes" | "paving_stones" => {
            RoadSurface::Concrete
        }
        "gravel" | "fine_gravel" | "compacted" | "pebblestone" => RoadSurface::Gravel,
        "dirt" | "earth" | "ground" | "unpaved" | "sand" | "mud" | "grass" => RoadSurface::Dirt,
        _ => return None,
    })
}

impl RoadDefaults {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let config: Self = match path {
            Some(p) => in_file(toml::from_str(&in_file(std::fs::read_to_string(p), p)?), p)?,
            None => toml::from_str(BUILT_IN_DEFAULTS).map_err(|e| e.to_string())?,
        };
        for class in RoadClass::ALL {
            let name = class_name(class);
            let c = config
                .class
                .get(name)
                .ok_or(format!("road defaults: missing [class.{name}]"))?;
            if parse_surface(&c.surface).is_none() {
                return Err(format!("road defaults: unknown surface in [class.{name}]"));
            }
        }
        Ok(config)
    }

    pub fn class(&self, class: RoadClass) -> &ClassDefaults {
        &self.class[class_name(class)]
    }
}

/// Manual corrections, keyed by OSM way id.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Overrides {
    #[serde(default)]
    pub ways: BTreeMap<String, WayOverride>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WayOverride {
    /// Steepest allowed grade, for climbs that really are extreme.
    pub max_grade: Option<f64>,
    /// Pavement between the outer edges, without shoulders.
    pub width_m: Option<f64>,
    pub lanes: Option<u8>,
    pub shoulder_m: Option<f64>,
    pub max_shift_m: Option<f64>,
    /// How far bumps of the elevation data are averaged along the road. Less
    /// keeps short steep pieces.
    pub profile_smoothing_m: Option<f64>,
    #[serde(default)]
    pub note: String,
}

/// The input description of one region, next to its source files.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionSource {
    pub name: String,
    pub synthetic: bool,
    pub island: Island,
    pub attribution: String,
    pub facts: Vec<String>,
    /// The same texts for players who chose English.
    pub english: Option<RegionText>,
    /// Chunks whose centre lies inside are built.
    pub bounds: Bounds,
    pub osm: String,
    pub dem: Vec<String>,
    pub overrides: Option<String>,
    /// Closed areas without data up to this many 8 m cells are filled in from
    /// their edges. Larger ones are treated as sea.
    pub max_hole_cells: usize,
    /// Seed for scattered objects.
    pub seed: u64,
    pub spawn: SpawnSource,
    /// Road classes to build, by their OSM name without `_link`. Every class
    /// if left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roads: Option<Vec<String>>,
    /// Only chunks this near to a road are built. The whole area if left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corridor_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<PortSource>,
}

impl RegionSource {
    pub fn road_classes(&self) -> Result<Option<Vec<RoadClass>>> {
        let Some(names) = &self.roads else {
            return Ok(None);
        };
        let class = |name: &String| {
            let found = RoadClass::ALL.into_iter().find(|&c| class_name(c) == name);
            found.ok_or(format!("unknown road class '{name}'"))
        };
        names.iter().map(class).collect::<Result<_>>().map(Some)
    }
}

/// A ferry port as people write it down. See [`map_format::Port`].
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortSource {
    pub name: String,
    /// Middle of the quay edge.
    pub at: LatLon,
    pub heading_deg: f64,
    pub to: String,
    pub to_port: usize,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnSource {
    pub at: LatLon,
    pub heading_deg: f64,
}

pub fn read_toml<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    in_file(
        toml::from_str(&in_file(std::fs::read_to_string(path), path)?),
        path,
    )
}
