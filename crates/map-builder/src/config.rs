use crate::osm::{OsmData, Way};
use crate::{Result, in_file};
use geo::{Island, LatLon, Mercator};
use glam::DVec2;
use map_format::{LandmarkKind, RegionText, RoadClass, RoadSurface};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const BUILT_IN_DEFAULTS: &str = include_str!("../config/road_defaults.toml");

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadDefaults {
    pub max_shift_m: f64,
    pub earthwork_reach_m: f64,
    pub corner_radius_m: f64,
    pub roundabout_kmh: u8,
    /// Ramps and slip roads (`highway=*_link`) differ from the road they serve.
    pub link: LinkDefaults,
    pub toll: TollDefaults,
    class: BTreeMap<String, ClassDefaults>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassDefaults {
    pub lanes: u8,
    pub lane_width_m: f64,
    pub shoulder_m: f64,
    #[serde(default)]
    pub carriageway: Option<CarriagewayDefaults>,
    pub speed_kmh: u8,
    pub max_grade: f64,
    /// Standard deviation of the plan smoothing.
    pub curve_smoothing_m: f64,
    /// Standard deviation of the height smoothing.
    pub profile_smoothing_m: f64,
    pub surface: String,
}

/// One-way roads with hard shoulders. Outer is the side of the slow lane, inner
/// the side of the median.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarriagewayDefaults {
    /// Whole width of the inner shoulder; `shoulder_m` is that of the outer one.
    pub inner_shoulder_m: f64,
    /// How much of each shoulder is asphalt, from the edge of the lanes.
    pub paved_outer_m: f64,
    pub paved_inner_m: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkDefaults {
    /// Of a one-way ramp with one lane.
    pub lane_width_m: f64,
    pub shoulder_m: f64,
    pub speed_kmh: u8,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TollDefaults {
    pub least_lanes: u8,
    pub pitch_m: f64,
    pub island_m: f64,
    pub speed_kmh: u8,
    pub max_grade: f64,
    pub surface: String,
    pub reach_m: f64,
    pub flare: f64,
    pub max_shift_m: f64,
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
        if parse_surface(&config.toll.surface).is_none() {
            return Err("road defaults: unknown surface in [toll]".into());
        }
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
    /// Roads that the map does not have.
    #[serde(default)]
    pub links: Vec<Link>,
}

/// A made-up road between places on the map.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub name: String,
    pub class: String,
    #[serde(default)]
    pub oneway: bool,
    pub lanes: Option<u8>,
    pub width_m: Option<f64>,
    pub points: Vec<LinkPoint>,
    /// Why it is there, for the report.
    pub note: String,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
pub enum LinkPoint {
    /// A node of the map. Where a road passes, the link joins it.
    Node(i64),
    At(LatLon),
}

/// Ways and nodes that were added to the map have ids below zero.
const FIRST_ADDED: i64 = -1;

impl Overrides {
    /// The link that became this way.
    pub fn link(&self, way: i64) -> Option<&Link> {
        let k = usize::try_from(FIRST_ADDED - way).ok()?;
        self.links.get(k)
    }

    /// Nodes of the map that links refer to.
    pub fn linked_nodes(&self) -> Vec<i64> {
        let points = self.links.iter().flat_map(|l| &l.points);
        let nodes = points.filter_map(|p| match *p {
            LinkPoint::Node(node) => Some(node),
            LinkPoint::At(_) => None,
        });
        nodes.collect()
    }

    /// Puts the links into the map, as if somebody had drawn them there.
    pub fn add_links(&self, osm: &mut OsmData) -> Result<()> {
        let mut id = FIRST_ADDED;
        let mut added = BTreeMap::new();
        for (k, link) in self.links.iter().enumerate() {
            let mut nodes = Vec::new();
            for point in &link.points {
                nodes.push(match *point {
                    LinkPoint::Node(node) if osm.nodes.contains_key(&node) => node,
                    LinkPoint::Node(node) => {
                        return Err(format!("link \"{}\": no node {node}", link.name));
                    }
                    // Links meet where they name the same place.
                    LinkPoint::At(at) => *added
                        .entry([at.lat.to_bits(), at.lon.to_bits()])
                        .or_insert_with(|| {
                            osm.nodes.insert(id, at);
                            id -= 1;
                            id + 1
                        }),
                });
            }
            let mut tags = crate::osm::Tags::from([
                ("highway".to_owned(), link.class.clone()),
                ("name".to_owned(), link.name.clone()),
            ]);
            if link.oneway {
                tags.insert("oneway".into(), "yes".into());
            }
            if let Some(lanes) = link.lanes {
                tags.insert("lanes".into(), lanes.to_string());
            }
            if let Some(width) = link.width_m {
                tags.insert("width".into(), width.to_string());
            }
            osm.ways.push(Way {
                id: FIRST_ADDED - k as i64,
                nodes,
                tags,
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WayOverride {
    /// Builds the way as this class, also if its own is left out. An OSM name.
    /// With `_link` the road it leaves goes straight on into the other one.
    pub class: Option<String>,
    /// For a way that OSM draws inside another one, so that only one of them
    /// can be driven.
    #[serde(default)]
    pub leave_out: bool,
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
    /// For a bridge that rises above the straight line between its banks.
    pub deck: Option<Deck>,
    /// Where the line in OSM lies too close to another leg of the same road.
    #[serde(default)]
    pub moved: Vec<Moved>,
    #[serde(default)]
    pub note: String,
}

/// The node nearest to `from` goes to `to`, and those up to `over_m` along the
/// way before and after it follow, less and less. Must not reach nodes shared
/// with another way.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Moved {
    pub from: LatLon,
    pub to: LatLon,
    pub over_m: f64,
}

/// The high middle of a long bridge.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deck {
    pub at: LatLon,
    pub up_m: f64,
    /// How much of it lies at that height, along the road.
    pub level_m: f64,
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
    /// One `.osm` or `.osm.gz`, or any number of `.osm.pbf` that lie side by side.
    pub osm: Vec<String>,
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
    /// Built as well, whatever their class.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub streets: Vec<Streets>,
    /// Only chunks this near to a road are built. The whole area if left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corridor_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<PortSource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub landmarks: Vec<LandmarkSource>,
    #[serde(default, skip_serializing_if = "Buildings::is_usual")]
    pub buildings: Buildings,
}

/// How buildings look in this region, as far as it differs from elsewhere.
/// OpenStreetMap has their outlines only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Buildings {
    /// Share of the prayer rooms with the horned roof of West Sumatra.
    #[serde(default)]
    pub horned_prayer_rooms: f64,
    /// How often a model is chosen among those that fit an outline, by its
    /// name: see `SHAPES` in `scenery.rs`.
    #[serde(default)]
    pub share: BTreeMap<String, f64>,
    /// Where some of these models are at home, on a map of a whole island. The
    /// horned prayer rooms go by `horned_prayer_rooms`.
    #[serde(default)]
    pub only_in: BTreeMap<String, Bounds>,
}

impl Buildings {
    fn is_usual(&self) -> bool {
        *self == Self::default()
    }
}

/// A landmark as people write it down. See [`map_format::Landmark`].
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandmarkSource {
    pub kind: LandmarkKind,
    pub name: String,
    pub at: LatLon,
    pub heading_deg: f64,
    /// Height of its paving above the sea.
    pub level_m: f64,
    /// Where all this comes from, for the report.
    pub note: String,
}

impl RegionSource {
    /// All of [`Self::streets`].
    pub fn also(&self) -> BTreeSet<i64> {
        self.streets.iter().flat_map(|s| &s.ways).copied().collect()
    }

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

/// Streets that lead somewhere worth seeing, off the big roads.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Streets {
    pub name: String,
    /// Their numbers in OSM.
    pub ways: Vec<i64>,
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
    /// Leads the ship around land to open water.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel: Vec<LatLon>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

impl Bounds {
    /// Its south-west and north-east corner on the ground.
    pub fn corners(&self, projection: &Mercator) -> [DVec2; 2] {
        let corners = [(self.south, self.west), (self.north, self.east)];
        corners.map(|(lat, lon)| projection.forward(LatLon::new(lat, lon)))
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn overrides(links: &str) -> Overrides {
        toml::from_str(links).unwrap()
    }

    #[test]
    fn links_are_drawn_into_the_map_and_meet_where_they_name_one_place() {
        let mut osm = OsmData::default();
        osm.nodes.insert(5, LatLon::new(-6.0, 106.0));
        let links = overrides(
            r#"
            [[links]]
            name = "A"
            class = "secondary"
            oneway = true
            points = [5, { lat = -6.001, lon = 106.0 }]
            note = "first"

            [[links]]
            name = "B"
            class = "tertiary"
            width_m = 7.0
            points = [{ lat = -6.001, lon = 106.0 }, { lat = -6.002, lon = 106.0 }]
            note = "second"
            "#,
        );
        links.add_links(&mut osm).unwrap();
        let [a, b] = &osm.ways[..] else {
            panic!("{} ways", osm.ways.len())
        };
        assert_eq!(osm.nodes.len(), 3);
        assert_eq!(a.nodes[0], 5);
        assert_eq!(a.nodes[1], b.nodes[0]);
        assert_eq!((a.tag("oneway"), b.tag("oneway")), (Some("yes"), None));
        assert_eq!((a.tag("width"), b.tag("width")), (None, Some("7")));
        // The report has to say which roads are not on the map.
        assert_eq!(links.link(a.id).unwrap().note, "first");
        assert_eq!(links.link(b.id).unwrap().note, "second");
        assert!(links.link(5).is_none());
    }

    #[test]
    fn a_link_to_a_missing_node_is_an_error() {
        let links = overrides(
            r#"
            [[links]]
            name = "A"
            class = "secondary"
            points = [5, 6]
            note = ""
            "#,
        );
        assert!(links.add_links(&mut OsmData::default()).is_err());
    }
}
