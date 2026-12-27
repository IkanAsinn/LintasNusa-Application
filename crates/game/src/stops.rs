//! What can be done at which place, and how long it takes.

use crate::lang::{fill, tr};
use map_format::ObjectKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pump {
    Diesel,
    Petrol,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Pump(Pump),
    Toilet,
    Sink,
    /// Taps for the washing before prayer.
    Wudu,
    Prayer,
    /// Roadside stall with warm food.
    Stall,
    Shop,
    Air,
}

/// Metres right of the middle of a building and towards its front, as in the
/// modelling scripts; how near one has to be; what can be done.
pub type SpotRow = ([f32; 2], f32, Spot);

pub fn spots(kind: ObjectKind) -> &'static [SpotRow] {
    match kind {
        ObjectKind::FuelStation => &[
            ([-3.0, 5.6], 1.7, Spot::Pump(Pump::Diesel)),
            ([-3.0, 0.0], 1.7, Spot::Pump(Pump::Diesel)),
            ([3.0, 5.6], 1.7, Spot::Pump(Pump::Petrol)),
            ([3.0, 0.0], 1.7, Spot::Pump(Pump::Petrol)),
            ([0.0, -10.0], 1.8, Spot::Shop),
            ([-13.9, -13.6], 1.6, Spot::Air),
        ],
        ObjectKind::Restroom => &[
            ([-3.0, -1.4], 1.1, Spot::Toilet),
            ([-1.0, -1.4], 1.1, Spot::Toilet),
            ([1.0, -1.4], 1.1, Spot::Toilet),
            ([3.0, -1.4], 1.1, Spot::Toilet),
            ([3.3, 1.45], 0.95, Spot::Sink),
        ],
        ObjectKind::PrayerRoom | ObjectKind::Surau => &[
            ([0.0, -0.6], 2.2, Spot::Prayer),
            ([4.2, -2.0], 1.0, Spot::Wudu),
            ([4.2, -0.5], 1.0, Spot::Wudu),
            ([4.2, 1.0], 1.0, Spot::Wudu),
        ],
        ObjectKind::Warung => &[([0.0, 1.9], 1.9, Spot::Stall)],
        _ => &[],
    }
}

/// Something that takes a while.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    UseToilet,
    WashHands,
    Wudu,
    Pray(Prayer),
    Eat(Meal),
    CheckTyres,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meal {
    FriedRice,
    Noodles,
    FriedBanana,
    Coffee,
    IcedTea,
    Snack,
}

impl Meal {
    pub const STALL: [Self; 5] = [
        Self::FriedRice,
        Self::Noodles,
        Self::FriedBanana,
        Self::Coffee,
        Self::IcedTea,
    ];
    pub const SHOP: [Self; 3] = [Self::Snack, Self::Coffee, Self::IcedTea];

    pub fn name(self) -> &'static str {
        match self {
            Self::FriedRice => tr("Nasi goreng"),
            Self::Noodles => tr("Mi rebus telur"),
            Self::FriedBanana => tr("Pisang goreng"),
            Self::Coffee => tr("Kopi hitam"),
            Self::IcedTea => tr("Es teh manis"),
            Self::Snack => tr("Roti dan air minum"),
        }
    }
}

impl Activity {
    /// Seconds for the player and minutes for the clock.
    pub fn duration(self) -> (f32, f64) {
        match self {
            Self::UseToilet => (4.0, 5.0),
            Self::WashHands => (3.0, 1.0),
            Self::Wudu => (6.0, 3.0),
            Self::Pray(_) => (12.0, 10.0),
            Self::Eat(Meal::Coffee | Meal::IcedTea) => (6.0, 12.0),
            Self::Eat(Meal::Snack) => (3.5, 5.0),
            Self::Eat(_) => (7.0, 25.0),
            Self::CheckTyres => (4.0, 6.0),
        }
    }

    pub fn doing(self) -> String {
        match self {
            Self::UseToilet => tr("Di kamar mandi").into(),
            Self::WashHands => tr("Mencuci tangan").into(),
            Self::Wudu => tr("Berwudu").into(),
            Self::Pray(p) => fill("Sholat {}", &[&p.name()]),
            Self::Eat(m) => m.name().into(),
            Self::CheckTyres => tr("Memeriksa angin ban").into(),
        }
    }

    pub fn has_water(self) -> bool {
        matches!(self, Self::UseToilet | Self::WashHands | Self::Wudu)
    }

    /// Privacy first: nothing to see here.
    pub fn is_hidden(self) -> bool {
        self == Self::UseToilet
    }

    /// Height of the eyes above the floor, now and at the end.
    pub fn eyes(self) -> [f32; 2] {
        match self {
            Self::Pray(_) => [1.55, 0.85],
            Self::Eat(Meal::Snack) => [1.55, 1.55],
            Self::Eat(_) => [1.15, 1.15],
            Self::Wudu => [1.10, 1.10],
            Self::CheckTyres => [0.8, 0.8],
            Self::UseToilet | Self::WashHands => [1.5, 1.5],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prayer {
    Subuh,
    Dzuhur,
    Ashar,
    Maghrib,
    Isya,
}

impl Prayer {
    pub fn name(self) -> &'static str {
        match self {
            Self::Subuh => tr("Subuh"),
            Self::Dzuhur => tr("Dzuhur"),
            Self::Ashar => tr("Ashar"),
            Self::Maghrib => tr("Maghrib"),
            Self::Isya => tr("Isya"),
        }
    }
}

/// Start of each prayer in hours of local solar time, and the sunrise.
#[derive(Clone, Copy, Debug)]
pub struct PrayerTimes {
    starts: [(Prayer, f64); 5],
    sunrise: f64,
}

impl PrayerTimes {
    /// By the angles Indonesia uses: dawn at 20 and night at 18 degrees below
    /// the horizon, with two minutes to spare. Angles in degrees.
    pub fn new(latitude: f64, declination: f64) -> Self {
        let (lat, dec) = (latitude.to_radians(), declination.to_radians());
        // Hours between noon and the moment the sun stands this high.
        let from_noon = |altitude: f64| {
            let cos = (altitude.sin() - lat.sin() * dec.sin()) / (lat.cos() * dec.cos());
            cos.clamp(-1.0, 1.0).acos().to_degrees() / 15.0
        };
        let below = |degrees: f64| from_noon(-degrees.to_radians());
        // Shadow as long as the object, plus its shadow at noon.
        let afternoon = (1.0 + (lat - dec).abs().tan()).recip().atan();
        let spare = 2.0 / 60.0;
        let noon = 12.0;
        Self {
            starts: [
                (Prayer::Subuh, noon - below(20.0) + spare),
                (Prayer::Dzuhur, noon + spare),
                (Prayer::Ashar, noon + from_noon(afternoon) + spare),
                (Prayer::Maghrib, noon + below(0.833) + spare),
                (Prayer::Isya, noon + below(18.0) + spare),
            ],
            sunrise: noon - below(0.833),
        }
    }

    pub fn start(&self, prayer: Prayer) -> f64 {
        self.starts
            .iter()
            .find(|s| s.0 == prayer)
            .map_or(0.0, |s| s.1)
    }

    /// The prayer whose time it is, if any.
    pub fn current(&self, hour: f64) -> Option<Prayer> {
        if (self.sunrise..self.start(Prayer::Dzuhur)).contains(&hour) {
            return None;
        }
        let last = self.starts.iter().rev().find(|s| s.1 <= hour);
        // After midnight it is still the time of Isya.
        Some(last.map_or(Prayer::Isya, |s| s.0))
    }

    pub fn next(&self, hour: f64) -> (Prayer, f64) {
        let next = self.starts.iter().find(|s| s.1 > hour);
        *next.unwrap_or(&self.starts[0])
    }
}

/// "05.30"
pub fn clock(hour: f64) -> String {
    let minutes = (hour.rem_euclid(24.0) * 60.0).floor() as u32 % 1440;
    format!("{:02}.{:02}", minutes / 60, minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prayer_times_follow_the_sun() {
        let t = PrayerTimes::new(-6.2, -9.0);
        let hours = t.starts.map(|s| s.1);
        assert!(hours.is_sorted());
        // On the equator at equinox the sun sets at 18 and falls 15 degrees per hour.
        let e = PrayerTimes::new(0.0, 0.0);
        let near = |p, expected: f64| {
            let got = e.start(p) - 2.0 / 60.0;
            assert!((got - expected).abs() < 0.002, "{p:?} {got}");
        };
        near(Prayer::Subuh, 6.0 - 20.0 / 15.0);
        near(Prayer::Ashar, 15.0);
        near(Prayer::Maghrib, 18.0 + 0.833 / 15.0);
        near(Prayer::Isya, 18.0 + 18.0 / 15.0);
    }

    #[test]
    fn every_hour_has_the_right_prayer() {
        let t = PrayerTimes::new(-6.2, -9.0);
        for (hour, expected) in [
            (2.0, Some(Prayer::Isya)),
            (5.0, Some(Prayer::Subuh)),
            (8.0, None),
            (13.0, Some(Prayer::Dzuhur)),
            (16.0, Some(Prayer::Ashar)),
            (18.4, Some(Prayer::Maghrib)),
            (23.0, Some(Prayer::Isya)),
        ] {
            assert_eq!(t.current(hour), expected, "at {hour}");
        }
        assert_eq!(t.next(20.0).0, Prayer::Subuh);
        assert_eq!(clock(29.5), "05.30");
    }
}
