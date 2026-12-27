//! Which city or regency the player is in, and when to put its name on the
//! screen. `tools/assets/make_areas.py` writes the file, and tells its format.

use geo::LatLon;
use glam::DVec2;

const FILE: &[u8] = include_bytes!("../assets/areas.bin");
const SOUTH: f64 = -9.0;
const WEST: f64 = 95.0;
/// Rows and columns in a degree.
const PER_DEGREE: f64 = 1000.0;
/// So far into an area it counts, because a road can run along a border.
const DEEP: f64 = 150.0;
/// Further than this in one step is no driving but a new place.
const JUMP: f64 = 400.0;
/// An area that was named so many seconds ago is not named again.
const REST: f64 = 240.0;
/// The view settles first.
const AT_FIRST: f64 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub is_city: bool,
    pub name: &'static str,
    pub province: &'static str,
}

struct Reader(&'static [u8]);

impl Reader {
    fn take(&mut self, count: usize) -> &'static [u8] {
        let (head, rest) = self.0.split_at(count);
        self.0 = rest;
        head
    }

    fn u16(&mut self) -> u16 {
        let b = self.take(2);
        u16::from_le_bytes([b[0], b[1]])
    }

    fn text(&mut self) -> &'static str {
        let count = usize::from(self.take(1)[0]);
        std::str::from_utf8(self.take(count)).expect("areas.bin is UTF-8")
    }
}

struct Areas {
    areas: Vec<Area>,
    /// The runs of each row, from south to north.
    rows: Vec<&'static [u8]>,
}

impl Areas {
    fn new() -> Self {
        let mut file = Reader(FILE);
        assert_eq!(file.take(4), b"LNA1");
        let areas = (0..file.u16())
            .map(|_| Area {
                is_city: file.take(1)[0] == 0,
                name: file.text(),
                province: file.text(),
            })
            .collect();
        let mut rows = Vec::new();
        while !file.0.is_empty() {
            let runs = usize::from(file.u16());
            rows.push(file.take(runs * 4));
        }
        Self { areas, rows }
    }

    fn at(&self, place: LatLon) -> Option<usize> {
        let row = (place.lat - SOUTH) * PER_DEGREE;
        let column = (place.lon - WEST) * PER_DEGREE;
        if row < 0.0 || column < 0.0 {
            return None;
        }
        let (runs, _) = self.rows.get(row as usize)?.as_chunks::<4>();
        let after = runs.partition_point(|r| f64::from(u16::from_le_bytes([r[0], r[1]])) <= column);
        let run = runs[after.checked_sub(1)?];
        usize::from(u16::from_le_bytes([run[2], run[3]])).checked_sub(1)
    }
}

pub struct Announcer {
    areas: Areas,
    here: Option<usize>,
    /// The area that the player has just come into, and how far in.
    entering: Option<(usize, f64)>,
    last: Option<DVec2>,
    /// When each area was named last.
    named: Vec<(usize, f64)>,
    clock: f64,
    /// Goes up with every name to show.
    pub count: i64,
}

impl Default for Announcer {
    fn default() -> Self {
        Self {
            areas: Areas::new(),
            here: None,
            entering: None,
            last: None,
            named: Vec::new(),
            clock: 0.0,
            count: 0,
        }
    }
}

impl Announcer {
    /// The area to show, once `count` is above 0.
    pub fn area(&self) -> Option<Area> {
        self.here.map(|i| self.areas.areas[i])
    }

    /// Call it often while the player can see the world.
    pub fn update(&mut self, at: DVec2, place: LatLon, dt: f64) {
        self.clock += dt;
        if self.clock < AT_FIRST {
            return;
        }
        let moved = self.last.replace(at).map(|last| last.distance(at));
        // The first step, and one from the ferry or a rescue, need no way in.
        let step = moved.filter(|&m| m < JUMP).unwrap_or(DEEP);
        let Some(now) = self.areas.at(place).filter(|&i| Some(i) != self.here) else {
            self.entering = None;
            return;
        };
        let deep = match self.entering {
            Some((area, deep)) if area == now => deep + step,
            _ if step >= DEEP => DEEP,
            _ => 0.0,
        };
        self.entering = Some((now, deep));
        if deep < DEEP {
            return;
        }
        self.here = Some(now);
        self.entering = None;
        let clock = self.clock;
        self.named.retain(|&(_, when)| clock - when < REST);
        if self.named.iter().all(|&(area, _)| area != now) {
            self.named.push((now, clock));
            self.count += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PALEMBANG: LatLon = LatLon::new(-2.9909, 104.7566);
    const BANYUASIN: LatLon = LatLon::new(-2.8860, 104.3830);

    #[test]
    fn known_places_have_their_names() {
        let areas = Areas::new();
        let name = |lat, lon| areas.at(LatLon::new(lat, lon)).map(|i| areas.areas[i]);
        for (lat, lon, is_city, name_, province) in [
            (-2.9909, 104.7566, true, "Palembang", "Sumatera Selatan"),
            (-6.1754, 106.8272, true, "Jakarta Pusat", "DKI Jakarta"),
            (-6.9147, 107.6098, true, "Bandung", "Jawa Barat"),
            (-7.0251, 107.5197, false, "Bandung", "Jawa Barat"),
            (-7.2575, 112.7521, true, "Surabaya", "Jawa Timur"),
            (-0.3055, 100.3692, true, "Bukittinggi", "Sumatera Barat"),
            (-0.9490, 100.4900, true, "Padang", "Sumatera Barat"),
            (3.5897, 98.6738, true, "Medan", "Sumatera Utara"),
            (-5.7500, 105.7000, false, "Lampung Selatan", "Lampung"),
            (-7.7926, 110.3658, true, "Yogyakarta", "DI Yogyakarta"),
            (5.5530, 95.3170, true, "Banda Aceh", "Aceh"),
        ] {
            let expected = Area {
                is_city,
                name: name_,
                province,
            };
            assert_eq!(name(lat, lon), Some(expected));
        }
        assert_eq!(name(-8.0, 100.0), None, "the ocean");
        assert_eq!(name(-20.0, 90.0), None, "off the map");
        assert_eq!(name(40.0, 150.0), None, "off the map");
    }

    #[test]
    fn every_city_and_regency_of_both_islands_is_there() {
        let areas = Areas::new().areas;
        assert_eq!(areas.len(), 119 + 140);
        for (i, a) in areas.iter().enumerate() {
            assert!(!a.name.starts_with("Kota ") && !a.name.starts_with("Kabupaten "));
            assert!(!areas[..i].contains(a), "{a:?} is there twice");
        }
    }

    /// Drives there in steps of ten metres, a tenth of a second each.
    fn drive(a: &mut Announcer, from: f64, metres: f64, place: LatLon) {
        for i in 0..(metres / 10.0) as i32 {
            a.update(DVec2::new(from + f64::from(i) * 10.0, 0.0), place, 0.1);
        }
    }

    #[test]
    fn a_name_comes_once_and_not_for_a_corner_of_an_area() {
        let mut a = Announcer::default();
        a.update(DVec2::ZERO, BANYUASIN, 0.5);
        assert_eq!(a.count, 0, "not before the view has settled");
        a.update(DVec2::ZERO, BANYUASIN, 2.0);
        assert_eq!((a.count, a.area().unwrap().name), (1, "Banyuasin"));
        drive(&mut a, 0.0, 100.0, PALEMBANG);
        drive(&mut a, 100.0, 100.0, BANYUASIN);
        assert_eq!(a.count, 1, "only touched it");
        drive(&mut a, 200.0, 200.0, PALEMBANG);
        assert_eq!((a.count, a.area().unwrap().name), (2, "Palembang"));
        drive(&mut a, 400.0, 200.0, BANYUASIN);
        assert_eq!(a.count, 2, "turned round at the border");
        a.update(DVec2::new(600.0, 0.0), BANYUASIN, REST);
        a.update(DVec2::new(90_000.0, 0.0), PALEMBANG, 0.1);
        assert_eq!(a.count, 3, "carried somewhere else, after a while");
    }
}
