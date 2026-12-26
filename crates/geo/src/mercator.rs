use glam::DVec2;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

/// WGS84 semi-major axis in metres.
const WGS84_A: f64 = 6_378_137.0;
/// WGS84 first eccentricity squared.
const WGS84_E2: f64 = 0.006_694_379_990_141_316;

/// Geographic coordinate in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

impl LatLon {
    pub const fn new(lat: f64, lon: f64) -> Self {
        Self { lat, lon }
    }
}

/// Each island is a separate map with its own projection and origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Island {
    Java,
    Sumatra,
}

impl Island {
    pub const fn code(self) -> u8 {
        match self {
            Self::Java => 0,
            Self::Sumatra => 1,
        }
    }

    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Java),
            1 => Some(Self::Sumatra),
            _ => None,
        }
    }

    /// Changing any of these numbers invalidates every built chunk.
    pub fn projection(self) -> Mercator {
        match self {
            Self::Java => Mercator::new(-7.3, LatLon::new(-7.3, 110.0)),
            Self::Sumatra => Mercator::new(3.5, LatLon::new(0.0, 102.0)),
        }
    }
}

/// Ellipsoidal Mercator that is true to scale at `+-true_scale_lat`.
#[derive(Clone, Copy, Debug)]
pub struct Mercator {
    /// Semi-major axis times the scale at the equator.
    ak0: f64,
    lon0: f64,
    north0: f64,
}

impl Mercator {
    pub fn new(true_scale_lat: f64, origin: LatLon) -> Self {
        let phi = true_scale_lat.to_radians();
        let sin = libm::sin(phi);
        let k0 = libm::cos(phi) / (1.0 - WGS84_E2 * sin * sin).sqrt();
        let ak0 = WGS84_A * k0;
        Self {
            ak0,
            lon0: origin.lon,
            north0: ak0 * isometric_latitude(origin.lat.to_radians()),
        }
    }

    /// Metres east and north of the island origin.
    pub fn forward(&self, p: LatLon) -> DVec2 {
        DVec2::new(
            self.ak0 * (p.lon - self.lon0).to_radians(),
            self.ak0 * isometric_latitude(p.lat.to_radians()) - self.north0,
        )
    }

    pub fn inverse(&self, p: DVec2) -> LatLon {
        LatLon::new(self.latitude(p.y), self.longitude(p.x))
    }

    /// Longitude in degrees, which depends on the way east alone.
    pub fn longitude(&self, east: f64) -> f64 {
        self.lon0 + (east / self.ak0).to_degrees()
    }

    /// Latitude in degrees, which depends on the way north alone. Slow: for a
    /// grid, ask once per row.
    pub fn latitude(&self, north: f64) -> f64 {
        let psi = (north + self.north0) / self.ak0;
        let e = WGS84_E2.sqrt();
        // Fixed-point iteration; converges by a factor of about e^2 per step.
        let mut phi = 2.0 * libm::atan(libm::exp(psi)) - FRAC_PI_2;
        for _ in 0..8 {
            let es = e * libm::sin(phi);
            let corrected = psi + e * libm::atanh(es);
            phi = 2.0 * libm::atan(libm::exp(corrected)) - FRAC_PI_2;
        }
        phi.to_degrees()
    }

    /// Projected metres per true ground metre at a latitude. 1.0 means no error.
    pub fn scale_at(&self, lat: f64) -> f64 {
        let phi = lat.to_radians();
        let sin = libm::sin(phi);
        self.ak0 / WGS84_A * (1.0 - WGS84_E2 * sin * sin).sqrt() / libm::cos(phi)
    }
}

fn isometric_latitude(phi: f64) -> f64 {
    let e = WGS84_E2.sqrt();
    libm::log(libm::tan(FRAC_PI_4 + phi / 2.0)) - e * libm::atanh(e * libm::sin(phi))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Extreme land points, rounded outward, plus mid-island cities.
    const JAVA: [(&str, LatLon); 5] = [
        ("north-west", LatLon::new(-5.86, 106.0)),
        ("Merak", LatLon::new(-5.93, 106.0)),
        ("Jakarta", LatLon::new(-6.2, 106.8)),
        ("Banyuwangi", LatLon::new(-8.2, 114.4)),
        ("south-east cape", LatLon::new(-8.79, 114.5)),
    ];
    const SUMATRA: [(&str, LatLon); 5] = [
        ("Weh island", LatLon::new(5.91, 95.2)),
        ("Banda Aceh", LatLon::new(5.55, 95.3)),
        ("equator", LatLon::new(0.0, 100.3)),
        ("Bakauheni", LatLon::new(-5.87, 105.75)),
        ("south tip", LatLon::new(-5.96, 104.6)),
    ];

    /// True ground length of a small step, from the ellipsoid's radii of curvature.
    /// Independent of the projection formulas.
    fn ground_step(p: LatLon, dlat: f64, dlon: f64) -> f64 {
        let phi = p.lat.to_radians();
        let w2 = 1.0 - WGS84_E2 * phi.sin().powi(2);
        let meridian = WGS84_A * (1.0 - WGS84_E2) / w2.powf(1.5);
        let normal = WGS84_A / w2.sqrt();
        let north = meridian * dlat.to_radians();
        let east = normal * phi.cos() * dlon.to_radians();
        north.hypot(east)
    }

    #[test]
    fn scale_error_stays_below_half_percent() {
        for (island, points) in [(Island::Java, JAVA), (Island::Sumatra, SUMATRA)] {
            let proj = island.projection();
            for (name, p) in points {
                for (dlat, dlon) in [(1e-4, 0.0), (0.0, 1e-4), (1e-4, 1e-4)] {
                    let a = proj.forward(LatLon::new(p.lat - dlat / 2.0, p.lon - dlon / 2.0));
                    let b = proj.forward(LatLon::new(p.lat + dlat / 2.0, p.lon + dlon / 2.0));
                    let scale = a.distance(b) / ground_step(p, dlat, dlon);
                    let error = scale - 1.0;
                    println!("{island:?} {name}: {:+.3}%", error * 100.0);
                    assert!(error.abs() < 0.005, "{island:?} {name}: {error}");
                    assert!((scale - proj.scale_at(p.lat)).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn round_trip_is_sub_millimetre() {
        for (island, points) in [(Island::Java, JAVA), (Island::Sumatra, SUMATRA)] {
            let proj = island.projection();
            for (_, p) in points {
                let q = proj.inverse(proj.forward(p));
                assert!((p.lat - q.lat).abs() < 1e-9 && (p.lon - q.lon).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn matches_published_mercator_value() {
        // EPSG:3395 (WGS84, k0 = 1) puts 45 degrees north at 5 591 295.9186 m.
        let proj = Mercator::new(0.0, LatLon::new(0.0, 0.0));
        let p = proj.forward(LatLon::new(45.0, 180.0));
        assert!((p.y - 5_591_295.918_6).abs() < 1e-3, "{}", p.y);
        assert!((p.x - 20_037_508.342_8).abs() < 1e-3, "{}", p.x);
    }

    #[test]
    fn axes_point_east_and_north() {
        let proj = Island::Java.projection();
        let base = proj.forward(LatLon::new(-7.0, 110.0));
        assert!(proj.forward(LatLon::new(-7.0, 110.1)).x > base.x);
        assert!(proj.forward(LatLon::new(-6.9, 110.0)).y > base.y);
    }
}
