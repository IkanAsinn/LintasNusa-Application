use geo::{ChunkId, Island};
use serde::{Deserialize, Serialize};

pub const MANIFEST_FILE: &str = "region.toml";

/// Human-readable index of one built region.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegionManifest {
    pub format_version: u16,
    pub name: String,
    /// Invented data, not a real place.
    pub synthetic: bool,
    pub island: Island,
    /// Text the game must show, for example the OpenStreetMap credit.
    pub attribution: String,
    pub facts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub english: Option<RegionText>,
    pub spawn: Spawn,
    pub far_terrain: String,
    /// File with the towers, if there are any. Older maps have no such file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skyline: Option<String>,
    /// `[x, y]` of every chunk in the region, sorted.
    pub chunks: Vec<[i32; 2]>,
    /// Ferry ports. Last, because TOML wants tables after plain values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<Port>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub landmarks: Vec<Landmark>,
}

/// A building everybody knows, drawn from kilometres away.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Landmark {
    pub kind: LandmarkKind,
    pub name: String,
    pub east: f64,
    pub north: f64,
    /// Height of the paving around it.
    pub up: f64,
    /// Where its front looks, clockwise from north.
    pub heading_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandmarkKind {
    /// Menara Siger, the crown of Lampung above the port of Bakauheni.
    SigerTower,
    /// Monumen Nasional, Jakarta.
    NationalMonument,
    /// Patung Dirgantara at Pancoran, Jakarta.
    AirmanStatue,
    JakartaStadium,
    AlJabbar,
    GedungSate,
    /// Monumen Jogja Kembali.
    MonumenJogja,
    Prambanan,
    AlAkbar,
    SuramaduBridge,
    AmperaBridge,
    /// Jam Gadang, Bukittinggi.
    ClockTower,
    Baiturrahman,
}

impl LandmarkKind {
    /// Half the length and half the depth of its paving, in metres. A bridge
    /// has none; it stands around a road of the map.
    pub fn yard(self) -> Option<[f64; 2]> {
        Some(match self {
            Self::SigerTower => [29.5, 17.0],
            Self::NationalMonument => [47.0, 47.0],
            Self::AirmanStatue => [3.5, 3.5],
            Self::JakartaStadium => [142.0, 152.0],
            Self::AlJabbar => [94.0, 94.0],
            Self::GedungSate => [58.0, 58.0],
            Self::MonumenJogja => [41.0, 41.0],
            Self::Prambanan => [55.0, 55.0],
            Self::AlAkbar => [108.0, 88.0],
            Self::ClockTower => [7.0, 7.0],
            Self::Baiturrahman => [50.0, 58.0],
            Self::SuramaduBridge | Self::AmperaBridge => return None,
        })
    }

    /// Half the width and half the length of a bridge whose model brings its own
    /// piers.
    pub fn span(self) -> Option<[f64; 2]> {
        match self {
            Self::SuramaduBridge => Some([15.0, 409.0]),
            Self::AmperaBridge => Some([12.0, 108.0]),
            _ => None,
        }
    }
}

/// Where a ferry lands. The point is the middle of the quay edge at sea level,
/// on the island plane.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Port {
    pub name: String,
    pub east: f64,
    pub north: f64,
    /// Out to sea, clockwise from north.
    pub heading_deg: f64,
    /// Folder of the region the ferry sails to, next to this one.
    pub to: String,
    /// Index in the ports of that region.
    pub to_port: usize,
    /// East and north of points that lead the ship around land to open water.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel: Vec<[f64; 2]>,
}

/// What the player reads, in another language than Indonesian.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionText {
    pub attribution: String,
    pub facts: Vec<String>,
}

/// Where a new drive starts, on the island plane.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spawn {
    pub east: f64,
    pub north: f64,
    /// Clockwise from north.
    pub heading_deg: f64,
}

/// Path of a chunk file relative to the manifest.
pub fn chunk_file_name(id: ChunkId) -> String {
    format!("chunks/{id}.lnc")
}
