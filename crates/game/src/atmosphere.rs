//! Time of day and weather: sun, moon, sky, fog, clouds and wet surfaces.

use crate::convert::to_godot;
use crate::lang::tr;
use crate::stops::PrayerTimes;
use crate::storm::Flash;
use geo::WorldPos;
use glam::Vec3;
use godot::classes::{
    DirectionalLight3D, Environment, RenderingServer, ShaderMaterial, WorldEnvironment,
};
use godot::prelude::*;

/// Tilt of the earth's axis towards the sun; about right for mid October, when
/// the sun passes almost overhead in Java.
const DECLINATION: f64 = -9.0;
const RAYLEIGH: [f64; 3] = [5.8e-6, 13.5e-6, 33.1e-6];
const OZONE: [f64; 3] = [0.65e-6, 1.88e-6, 0.085e-6];
const MIE: f64 = 6.0e-6;
/// Strength of the sun at noon, chosen by eye against the light of the sky.
const SUN: f32 = 4.7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weather {
    Clear,
    Cloudy,
    Overcast,
    Drizzle,
    Rain,
    Storm,
    Mist,
}

impl Weather {
    pub const ALL: [Self; 7] = [
        Self::Clear,
        Self::Cloudy,
        Self::Overcast,
        Self::Drizzle,
        Self::Rain,
        Self::Storm,
        Self::Mist,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Clear => tr("Cerah"),
            Self::Cloudy => tr("Berawan"),
            Self::Overcast => tr("Mendung"),
            Self::Drizzle => tr("Hujan ringan"),
            Self::Rain => tr("Hujan deras"),
            Self::Storm => tr("Badai petir"),
            Self::Mist => tr("Berkabut"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Cloudy => "cloudy",
            Self::Overcast => "overcast",
            Self::Drizzle => "drizzle",
            Self::Rain => "rain",
            Self::Storm => "storm",
            Self::Mist => "mist",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.key() == key)
    }

    fn target(self) -> Sky {
        let [cover, dark, fog, rain] = match self {
            Self::Clear => [0.47, 0.0, 0.000_07, 0.0],
            Self::Cloudy => [0.56, 0.12, 0.000_10, 0.0],
            Self::Overcast => [0.80, 0.62, 0.000_25, 0.0],
            Self::Drizzle => [0.86, 0.60, 0.000_45, 0.35],
            Self::Rain => [0.98, 0.78, 0.001_1, 1.0],
            Self::Storm => [1.0, 0.90, 0.001_9, crate::effects::HEAVIEST],
            Self::Mist => [0.62, 0.25, 0.006_0, 0.0],
        };
        Sky {
            cover,
            dark,
            fog,
            rain,
        }
    }
}

#[derive(Clone, Copy)]
struct Sky {
    cover: f32,
    dark: f32,
    /// Extinction per metre near the ground.
    fog: f32,
    rain: f32,
}

pub struct Atmosphere {
    sun: Gd<DirectionalLight3D>,
    environment: Gd<Environment>,
    material: Option<Gd<ShaderMaterial>>,
    /// Local solar time in hours.
    pub hour: f64,
    /// Game seconds per real second.
    pub speed: f64,
    pub weather: Weather,
    now: Sky,
    pub wetness: f32,
    /// Lightning at this moment.
    pub flash: Flash,
    clock: f64,
    pub latitude: f64,
    /// Counts midnights, from 1.
    pub day: u32,
    /// Clouds race while a night passes; 1 is their usual pace.
    pub rush: f64,
}

impl Atmosphere {
    pub fn new(
        sun: Gd<DirectionalLight3D>,
        world: &Gd<WorldEnvironment>,
        hour: f64,
        weather: Weather,
        latitude: f64,
    ) -> Option<Self> {
        let environment = world.get_environment()?;
        let material = environment
            .get_sky()
            .and_then(|s| s.get_material())
            .and_then(|m| m.try_cast::<ShaderMaterial>().ok());
        let now = weather.target();
        Some(Self {
            sun,
            environment,
            material,
            hour,
            speed: 10.0,
            weather,
            now,
            wetness: now.rain.min(1.0).sqrt(),
            flash: Flash::default(),
            clock: 0.0,
            latitude,
            day: 1,
            rush: 1.0,
        })
    }

    pub fn next_weather(&mut self) {
        let i = Weather::ALL
            .iter()
            .position(|&w| w == self.weather)
            .unwrap_or(0);
        self.weather = Weather::ALL[(i + 1) % Weather::ALL.len()];
    }

    pub fn prayer_times(&self) -> PrayerTimes {
        PrayerTimes::new(self.latitude, DECLINATION)
    }

    /// Moves the clock on, over midnight if need be.
    pub fn pass(&mut self, hours: f64) {
        let hour = self.hour + hours;
        self.day += (hour / 24.0).floor().max(0.0) as u32;
        self.hour = hour.rem_euclid(24.0);
    }

    /// Weather of a new day. The same for everyone on that day.
    pub fn new_day(&mut self) {
        let dice = (u64::from(self.day).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 57) as f32 / 128.0;
        self.weather = match dice {
            d if d < 0.48 => Weather::Clear,
            d if d < 0.72 => Weather::Cloudy,
            d if d < 0.82 => Weather::Overcast,
            d if d < 0.87 => Weather::Drizzle,
            d if d < 0.92 => Weather::Rain,
            d if d < 0.95 => Weather::Storm,
            _ => Weather::Mist,
        };
    }

    /// Lightning strikes while a storm is overhead.
    pub fn storms(&self) -> bool {
        self.weather == Weather::Storm && self.now.rain > 1.05
    }

    /// 1 in a usual downpour, more in a storm.
    pub fn rain(&self) -> f32 {
        self.now.rain
    }

    /// How dark it is, from 0 by day to 1 at night.
    pub fn night(&self) -> f32 {
        let up = sun_direction(self.hour, self.latitude).y;
        ((0.06 - up) / 0.18).clamp(0.0, 1.0)
    }

    /// Lamps go on at dusk and in bad weather.
    pub fn needs_lights(&self) -> bool {
        self.night() > 0.15 || self.now.rain > 0.25 || self.now.fog > 0.003
    }

    pub fn update(&mut self, camera: WorldPos, dt: f64) {
        // The rush of a night sets the hour itself.
        if self.rush == 1.0 {
            self.pass(dt * self.speed / 3600.0);
        }
        self.clock += dt * (self.speed.min(10.0) / 5.0) * self.rush;
        let dt = dt * self.rush.min(6.0);
        let to = self.weather.target();
        let ease = (1.0 - (-dt / 6.0).exp()) as f32;
        let follow = |a: &mut f32, b: f32| *a += (b - *a) * ease;
        follow(&mut self.now.cover, to.cover);
        follow(&mut self.now.dark, to.dark);
        follow(&mut self.now.fog, to.fog);
        follow(&mut self.now.rain, to.rain);
        // Roads get wet in half a minute and take minutes to dry.
        let (goal, seconds) = if self.now.rain > 0.1 {
            // Even a drizzle wets a road, only not as deep.
            (self.now.rain.min(1.0).sqrt(), 25.0)
        } else {
            (0.0, 150.0)
        };
        self.wetness += (goal - self.wetness) * (1.0 - (-dt / seconds).exp()) as f32;

        let sun = sun_direction(self.hour, self.latitude);
        // Nearly full moon, opposite the sun and a little to the side.
        let moon = Vec3::new(-sun.x, -sun.y, -sun.z + 0.35).normalize();
        let night = self.night();
        let light = sunlight(sun.y);
        let cloud_shade = 1.0 - 0.97 * smooth(0.58, 0.85, self.now.cover);

        let day = sun.y > -0.02;
        let from = if day { sun } else { moon };
        // The light shines along its -Z axis.
        let side = if from.y.abs() > 0.99 {
            Vec3::X
        } else {
            Vec3::Y.cross(from).normalize()
        };
        let up = from.cross(side).normalize();
        let side = up.cross(from);
        self.sun.set_basis(Basis::from_cols(
            to_godot(side),
            to_godot(up),
            to_godot(from),
        ));
        let strength = light.max_element().max(1e-4);
        let (color, energy) = if day {
            (light / strength, strength * SUN * cloud_shade)
        } else {
            let above = smooth(0.0, 0.15, moon.y);
            (Vec3::new(0.62, 0.72, 1.0), 0.035 * above * cloud_shade)
        };
        self.sun
            .set_color(Color::from_rgb(color.x, color.y, color.z));
        self.sun
            .set_param(godot::classes::light_3d::Param::ENERGY, energy);

        let tint = light * 0.35 + Vec3::new(0.40, 0.46, 0.52) * smooth(-0.12, 0.25, sun.y);
        let fog = tint * (1.0 - 0.55 * self.now.dark) + Vec3::new(0.004, 0.005, 0.008);
        // Rain in the air lights up with the clouds.
        let flash = self.flash.strength * (1.1 - 0.85 * night);
        let fog = fog + Vec3::new(0.72, 0.80, 1.0) * 0.30 * flash;
        if let Some(m) = &mut self.material {
            let v3 = |v: Vec3| Vector3::new(v.x, v.y, v.z).to_variant();
            let sun_on_clouds = if day {
                light * 3.7
            } else {
                Vec3::new(0.62, 0.72, 1.0) * 0.02
            };
            m.set_shader_parameter("sun_direction", &v3(sun));
            m.set_shader_parameter("moon_direction", &v3(moon));
            m.set_shader_parameter("sun_color", &v3(sun_on_clouds));
            m.set_shader_parameter("cloud_cover", &self.now.cover.to_variant());
            m.set_shader_parameter("cloud_dark", &self.now.dark.to_variant());
            m.set_shader_parameter("night", &night.to_variant());
            m.set_shader_parameter("cloud_time", &(self.clock as f32).to_variant());
            m.set_shader_parameter("fog_color", &v3(fog));
            m.set_shader_parameter("flash", &flash.to_variant());
            m.set_shader_parameter("flash_direction", &v3(self.flash.from));
            m.set_shader_parameter("fog_density", &self.now.fog.to_variant());
            // 32 bits are enough for the soft shapes of the clouds.
            let offset = Vector2::new(camera.east as f32, -camera.north as f32);
            m.set_shader_parameter("offset", &offset.to_variant());
        }

        let e = &mut self.environment;
        e.set_fog_density(self.now.fog);
        e.set_fog_sky_affect(0.0);
        e.set_fog_aerial_perspective(0.45 * (1.0 - smooth(0.000_2, 0.001, self.now.fog)));
        let grey = 1.0 - night;
        // The engine takes colours for the eye and turns them into light itself.
        e.set_fog_light_color(Color::from_rgb(fog.x, fog.y, fog.z).linear_to_srgb());
        e.set_fog_sun_scatter(0.15 * grey * cloud_shade);
        // Eyes adapt to the dark, up to a point.
        // The clouds of a storm are so thick that the day turns to dusk.
        let storm = ((self.now.rain - 1.0) / 0.4).clamp(0.0, 1.0);
        let exposure = (0.82 + 2.73 * night + 0.35 * self.now.dark) * (1.0 - 0.45 * storm);
        // A racing night is shown as a long exposure.
        let long = ((self.rush - 1.0) / 34.0).clamp(0.0, 1.0) as f32;
        e.set_tonemap_exposure(exposure * (1.0 + 1.9 * night * long));

        let mut server = RenderingServer::singleton();
        server.global_shader_parameter_set("wetness", &self.wetness.to_variant());
        server.global_shader_parameter_set("day_hour", &(self.hour as f32).to_variant());
        server.global_shader_parameter_set("night", &night.to_variant());
        let wind = 0.3 + 0.35 * self.now.dark + 0.4 * self.now.rain;
        server.global_shader_parameter_set("wind", &wind.to_variant());
        // Surfaces cannot get wetter than in a downpour.
        server.global_shader_parameter_set("rain", &self.now.rain.min(1.0).to_variant());
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Towards the sun, in engine axes.
fn sun_direction(hour: f64, latitude: f64) -> Vec3 {
    let (lat, dec) = (latitude.to_radians(), DECLINATION.to_radians());
    let angle = (hour - 12.0) * 15f64.to_radians();
    let up = lat.sin() * dec.sin() + lat.cos() * dec.cos() * angle.cos();
    let east = -dec.cos() * angle.sin();
    let north = lat.cos() * dec.sin() - lat.sin() * dec.cos() * angle.cos();
    Vec3::new(east as f32, up as f32, -north as f32).normalize()
}

/// Sunlight at the ground after the air has taken its share. Same air as in
/// sky.gdshader.
fn sunlight(up: f32) -> Vec3 {
    let mu = f64::from(up);
    let mass = |scale: f64| {
        let c = (std::f64::consts::FRAC_PI_2 * 6_371_000.0 / scale).sqrt();
        scale * c / ((c - 1.0) * mu.max(0.0) + 1.0)
    };
    let set = f64::from(smooth(-0.03, 0.03, up));
    let channel = |i: usize| {
        let depth =
            RAYLEIGH[i] * mass(8000.0) + MIE * 1.1 * mass(1200.0) + OZONE[i] * mass(15000.0);
        ((-depth).exp() * set) as f32
    };
    Vec3::new(channel(0), channel(1), channel(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sun_rises_in_the_east_and_sets_in_the_west() {
        let at = |h| sun_direction(h, -8.6);
        assert!(at(7.0).x > 0.9 && at(7.0).y > 0.2);
        assert!(at(17.0).x < -0.9 && at(17.0).y > 0.2);
        assert!(at(12.0).y > 0.999);
        assert!(at(0.0).y < -0.9);
        assert!(at(6.0).y.abs() < 0.05);
    }

    #[test]
    fn low_sun_is_dimmer_and_redder() {
        let (noon, evening) = (sunlight(1.0), sunlight(0.05));
        assert!(evening.x < noon.x);
        assert!(evening.x / evening.z > 3.0 * noon.x / noon.z);
        assert_eq!(sunlight(-0.1), Vec3::ZERO);
    }
}
