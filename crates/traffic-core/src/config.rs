//! What the data file `traffic.toml` holds.

use serde::Deserialize;

/// Vehicles longer than this need wide roads and cut corners noticeably.
pub const LONG: f64 = 7.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Bike,
    Car,
    Truck,
    Bus,
}

impl Class {
    pub fn is_heavy(self) -> bool {
        matches!(self, Self::Truck | Self::Bus)
    }
}

/// How the drivers of one class behave. Pairs are the lowest and highest value
/// of a driver's character.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manners {
    /// Speed on an empty straight road, as a part of the limit.
    pub pace: [f64; 2],
    pub top_speed_kmh: f64,
    /// Seconds to the vehicle in front.
    pub headway_s: [f64; 2],
    /// Metres left free to the vehicle in front when standing.
    pub standing_gap_m: f64,
    pub acceleration: f64,
    pub braking: f64,
    /// Sideways acceleration accepted in curves, m/s2.
    pub cornering: f64,
    /// Usual place in the lane, metres to the right of its middle.
    pub place_m: [f64; 2],
    /// Overtakes when the one in front takes at least this much off the pace,
    /// km/h. Very large values mean never.
    pub impatience_kmh: [f64; 2],
}

impl Manners {
    /// Speed that the engine can hold on a slope.
    pub fn power_speed(&self, kind: &Kind, grade: f64) -> f64 {
        let force = kind.mass_kg * 9.81 * (grade + 0.012).max(0.012);
        0.8 * kind.power_kw * 1000.0 / force
    }
}

/// One model that may appear.
#[derive(Clone, Debug)]
pub struct Kind {
    /// Id of the vehicle in the game.
    pub id: String,
    pub class: Class,
    /// How common it is.
    pub share: f64,
    pub length_m: f64,
    pub width_m: f64,
    /// From the front of the vehicle to its front axle.
    pub front_overhang_m: f64,
    pub wheelbase_m: f64,
    /// With a usual load.
    pub mass_kg: f64,
    pub power_kw: f64,
}

/// What `traffic.toml` says about a model. The rest comes from its own file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct KindEntry {
    id: String,
    class: Class,
    share: f64,
    #[serde(default)]
    load_kg: f64,
}

/// The few values of a vehicle's own file that matter here.
#[derive(Deserialize)]
struct Sheet {
    size: Option<SheetSize>,
    body: SheetBody,
    geometry: SheetGeometry,
    engine: SheetEngine,
}

#[derive(Deserialize)]
struct SheetSize {
    length_m: f64,
    width_m: f64,
}

#[derive(Deserialize)]
struct SheetBody {
    mass_kg: f64,
    box_size_m: [f64; 3],
    box_center_m: [f64; 3],
}

#[derive(Deserialize)]
struct SheetGeometry {
    front_axle_m: f64,
    rear_axle_m: f64,
}

#[derive(Deserialize)]
struct SheetEngine {
    torque_curve: Vec<[f64; 2]>,
}

impl KindEntry {
    fn with(self, sheet: Sheet) -> Kind {
        let [width, _, length] = sheet.body.box_size_m;
        let (length, width) = sheet
            .size
            .map_or((length, width), |s| (s.length_m, s.width_m));
        let power = sheet.engine.torque_curve.iter();
        let power = power.map(|[rpm, nm]| rpm * nm * std::f64::consts::TAU / 60_000.0);
        Kind {
            id: self.id,
            class: self.class,
            share: self.share,
            length_m: length,
            width_m: width,
            front_overhang_m: length / 2.0
                - sheet.body.box_center_m[2]
                - sheet.geometry.front_axle_m,
            wheelbase_m: sheet.geometry.front_axle_m + sheet.geometry.rear_axle_m,
            mass_kg: sheet.body.mass_kg + self.load_kg,
            power_kw: power.fold(0.0, f64::max),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    counts: Vec<usize>,
    hours: Vec<f64>,
    appear_m: [f64; 2],
    appear_in_view_m: f64,
    vanish_m: f64,
    long_min_width_m: f64,
    bike: Manners,
    car: Manners,
    truck: Manners,
    bus: Manners,
    kinds: Vec<KindEntry>,
}

#[derive(Clone, Debug)]
pub struct Config {
    /// Vehicles around the player for each setting, from none to busy.
    pub counts: Vec<usize>,
    /// Part of the vehicles on the road for each hour of the day.
    pub hours: Vec<f64>,
    /// New vehicles appear between these distances from the player, in metres.
    pub appear_m: [f64; 2],
    /// In view they must be at least this far away.
    pub appear_in_view_m: f64,
    /// Beyond this distance they are taken away.
    pub vanish_m: f64,
    /// Long vehicles stay off roads that are narrower in total.
    pub long_min_width_m: f64,
    pub bike: Manners,
    pub car: Manners,
    pub truck: Manners,
    pub bus: Manners,
    pub kinds: Vec<Kind>,
}

impl Config {
    /// `sheet` gives the text of a vehicle's own data file.
    pub fn read(text: &str, sheet: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let file: ConfigFile = toml::from_str(text).map_err(|e| e.to_string())?;
        let kinds = file.kinds.into_iter().map(|k| {
            let text = sheet(&k.id).ok_or_else(|| format!("{}: no such vehicle", k.id))?;
            let sheet = toml::from_str(&text).map_err(|e| format!("{}: {e}", k.id))?;
            Ok(k.with(sheet))
        });
        let config = Self {
            kinds: kinds.collect::<Result<_, String>>()?,
            counts: file.counts,
            hours: file.hours,
            appear_m: file.appear_m,
            appear_in_view_m: file.appear_in_view_m,
            vanish_m: file.vanish_m,
            long_min_width_m: file.long_min_width_m,
            bike: file.bike,
            car: file.car,
            truck: file.truck,
            bus: file.bus,
        };
        if config.hours.len() != 24 {
            return Err("hours: one value for each of the 24 hours is needed".into());
        }
        if config.counts.is_empty() || config.kinds.iter().all(|k| k.share <= 0.0) {
            return Err("counts and kinds must not be empty".into());
        }
        for k in &config.kinds {
            let axles = k.front_overhang_m + k.wheelbase_m;
            if k.wheelbase_m <= 0.0
                || k.front_overhang_m < 0.0
                || axles >= k.length_m
                || k.mass_kg <= 0.0
                || k.power_kw <= 0.0
            {
                return Err(format!("{}: impossible size, mass or power", k.id));
            }
        }
        Ok(config)
    }

    pub fn manners(&self, class: Class) -> &Manners {
        match class {
            Class::Bike => &self.bike,
            Class::Car => &self.car,
            Class::Truck => &self.truck,
            Class::Bus => &self.bus,
        }
    }

    /// Narrowest road that a kind uses.
    pub fn min_width(&self, kind: usize) -> f64 {
        if self.kinds[kind].length_m > LONG {
            self.long_min_width_m
        } else {
            0.0
        }
    }

    /// Number of vehicles wanted for a setting at an hour from 0 to 24.
    pub fn wanted(&self, level: usize, hour: f64) -> usize {
        let count = self.counts[level.min(self.counts.len() - 1)];
        let hour = hour.rem_euclid(24.0);
        let (a, b) = (hour as usize % 24, (hour as usize + 1) % 24);
        let part = self.hours[a] + (self.hours[b] - self.hours[a]) * hour.fract();
        (count as f64 * part).round() as usize
    }
}
