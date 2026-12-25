//! The journey under way, kept so that it can go on another day. It is written
//! by itself: now and then, before a ferry leaves, after a rest, and when the
//! player ends the game. There is one journey, and a new one takes its place
//! once it has left its start behind.

use crate::atmosphere::Weather;
use crate::drive_world::Drive;
use crate::{start, vehicles};
use geo::LatLon;
use glam::DVec2;
use godot::classes::ProjectSettings;
use godot::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use vehicle_core::ShiftMode;

const FILE: &str = "user://journey.toml";
const VERSION: u32 = 1;
/// Seconds of driving that a power cut can cost.
const EVERY: f64 = 60.0;
/// A look around somewhere else does not cost the old journey.
const UNDER_WAY: f64 = 500.0;
/// Roads farther away do not name the place, in metres.
const NEARBY: f64 = 2_000.0;

/// Where the car stands is told as on any map of the world, so a new build of
/// the island does not matter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Journey {
    version: u32,
    pub map: String,
    pub latitude: f64,
    pub longitude: f64,
    /// Metres above the sea: roads cross over each other.
    pub height: f64,
    /// Clockwise from north.
    pub heading_deg: f64,
    pub vehicle: String,
    pub fuel_l: f32,
    pub manual: bool,
    pub day: u32,
    pub hour: f64,
    pub weather: String,
    /// The road, for the first screen.
    pub road: String,
}

impl Journey {
    fn from_text(text: &str) -> Option<Self> {
        let read: Self = toml::from_str(text).ok()?;
        let numbers = [
            read.latitude,
            read.longitude,
            read.height,
            read.heading_deg,
            f64::from(read.fuel_l),
        ];
        let sound = read.version == VERSION
            && numbers.iter().all(|n| n.is_finite())
            && read.latitude.abs() < 85.0
            && (0.0..24.0).contains(&read.hour)
            && vehicles::known(&read.vehicle).is_some();
        sound.then_some(read)
    }

    pub fn load() -> Option<Self> {
        Self::from_text(&std::fs::read_to_string(file()).ok()?)
    }

    /// The old one stays whole until the new one is.
    fn save(&self) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        let (file, part) = (file(), file().with_extension("part"));
        std::fs::write(&part, text)
            .and_then(|()| std::fs::rename(&part, &file))
            .map_err(|e| format!("{}: {e}", file.display()))
    }

    pub fn place(&self) -> LatLon {
        LatLon::new(self.latitude, self.longitude)
    }

    /// East and north.
    pub fn direction(&self) -> DVec2 {
        let (sin, cos) = self.heading_deg.to_radians().sin_cos();
        DVec2::new(sin, cos)
    }

    pub fn weather(&self) -> Weather {
        Weather::from_key(&self.weather).unwrap_or(Weather::Clear)
    }

    pub fn shift_mode(&self) -> ShiftMode {
        if self.manual {
            ShiftMode::Manual
        } else {
            ShiftMode::Automatic
        }
    }
}

fn file() -> PathBuf {
    let path = ProjectSettings::singleton().globalize_path(FILE);
    PathBuf::from(path.to_string())
}

/// Decides when to write.
pub struct Keeper {
    since: f64,
    /// Map and place where a new journey began, until it is under way.
    began: Option<(String, DVec2)>,
    under_way: bool,
}

impl Keeper {
    pub fn new(resumed: bool) -> Self {
        Self {
            since: 0.0,
            began: None,
            under_way: resumed,
        }
    }

    fn is_under_way(&mut self, map: &str, at: DVec2) -> bool {
        let (from, start) = self.began.get_or_insert_with(|| (map.to_owned(), at));
        self.under_way |= from != map || start.distance(at) > UNDER_WAY;
        self.under_way
    }
}

/// Distance of a point from a line on the map.
fn distance_to(points: &[[i32; 2]], p: DVec2) -> f64 {
    let metres = |p: [i32; 2]| DVec2::new(f64::from(p[0]), f64::from(p[1]));
    let to_piece = |w: &[[i32; 2]]| {
        let (a, b) = (metres(w[0]), metres(w[1]));
        let along = (p - a).dot(b - a) / (b - a).length_squared().max(1e-9);
        p.distance(a.lerp(b, along.clamp(0.0, 1.0)))
    };
    points.windows(2).map(to_piece).fold(f64::MAX, f64::min)
}

impl Drive {
    fn journey(&self) -> Option<Journey> {
        let map = start::name_of(&self.streamer.island.folder)?;
        let at = self.car.pose().position;
        let place = self.projection.inverse(at.plane());
        let forward = self.car.forward();
        let t = self.car.vehicle.telemetry();
        let roads = self.streamer.island.atlas.roads.iter();
        let road = roads
            .filter(|r| !r.name.is_empty())
            .map(|r| (distance_to(&r.points, at.plane()), &r.name))
            .filter(|(distance, _)| *distance < NEARBY)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        Some(Journey {
            version: VERSION,
            map,
            latitude: place.lat,
            longitude: place.lon,
            height: at.up,
            heading_deg: f64::from(forward.x.atan2(-forward.z)).to_degrees(),
            vehicle: self.car.id.to_owned(),
            fuel_l: t.fuel_l,
            manual: t.mode == ShiftMode::Manual,
            day: self.atmosphere.day,
            hour: self.atmosphere.hour,
            weather: self.atmosphere.weather.key().to_owned(),
            road: road.map(|r| r.1.clone()).unwrap_or_default(),
        })
    }

    /// Writes the journey down, when there is one. On a ship under way the one
    /// from before it left stays, so the next time begins in that port.
    pub fn save_journey(&mut self) {
        if !self.started || self.is_sailing() || self.crossing.resumes.is_some() {
            return;
        }
        let Some(mut keeper) = self.keeper.take() else {
            return;
        };
        if let Some(journey) = self.journey() {
            keeper.since = 0.0;
            let at = self.car.pose().position.plane();
            if keeper.is_under_way(&journey.map, at)
                && let Err(e) = journey.save()
            {
                godot_error!("{e}");
            }
        }
        self.keeper = Some(keeper);
    }

    /// A crossing is a journey, however near the start its port lies.
    pub fn save_before_crossing(&mut self) {
        if let Some(keeper) = &mut self.keeper {
            keeper.under_way = true;
        }
        self.save_journey();
    }

    /// Once per drawn frame.
    pub fn keep_journey(&mut self, dt: f64) {
        let Some(keeper) = &mut self.keeper else {
            return;
        };
        keeper.since += dt;
        // The first time only notes where it began.
        if keeper.since > EVERY || keeper.began.is_none() {
            self.save_journey();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn journey() -> Journey {
        Journey {
            version: VERSION,
            map: "java".into(),
            latitude: -6.87,
            longitude: 109.05,
            height: 7.25,
            heading_deg: -92.5,
            vehicle: "raizan".into(),
            fuel_l: 31.4,
            manual: true,
            day: 3,
            hour: 16.67,
            weather: "drizzle".into(),
            road: "Jalan \"Pantura\"".into(),
        }
    }

    #[test]
    fn a_journey_comes_back_as_it_was() {
        let text = toml::to_string(&journey()).unwrap();
        let read = Journey::from_text(&text).unwrap();
        assert_eq!(read, journey());
        assert_eq!(read.weather(), Weather::Drizzle);
        assert_eq!(read.shift_mode(), ShiftMode::Manual);
        assert!((read.direction() - DVec2::new(-0.999, -0.044)).length() < 1e-3);
    }

    #[test]
    fn a_damaged_or_strange_file_is_no_journey() {
        let text = toml::to_string(&journey()).unwrap();
        for (from, to) in [
            ("version = 1", "version = 2"),
            ("raizan", "bajaj"),
            ("hour = 16.67", "hour = 31.0"),
            ("-6.87", "nan"),
            ("day = 3\n", ""),
        ] {
            assert!(text.contains(from), "{text}");
            assert_eq!(Journey::from_text(&text.replace(from, to)), None, "{to}");
        }
        assert_eq!(Journey::from_text(&text[..text.len() / 2]), None);
    }

    #[test]
    fn a_new_journey_counts_once_it_has_left() {
        let mut new = Keeper::new(false);
        assert!(!new.is_under_way("java", DVec2::ZERO));
        assert!(!new.is_under_way("java", DVec2::new(450.0, 0.0)));
        assert!(new.is_under_way("java", DVec2::new(550.0, 0.0)));
        // And stays one, even back where it began.
        assert!(new.is_under_way("java", DVec2::ZERO));
        assert!(Keeper::new(true).is_under_way("java", DVec2::ZERO));

        let mut over_the_sea = Keeper::new(false);
        assert!(!over_the_sea.is_under_way("java", DVec2::ZERO));
        assert!(over_the_sea.is_under_way("sumatra", DVec2::ZERO));
    }

    #[test]
    fn a_road_is_near_between_its_points_too() {
        let road = [[0, 0], [1000, 0], [1000, 500]];
        assert!((distance_to(&road, DVec2::new(500.0, 30.0)) - 30.0).abs() < 1e-9);
        assert!((distance_to(&road, DVec2::new(1003.0, 504.0)) - 5.0).abs() < 1e-9);
    }
}
