use glam::Vec3;
use serde::Deserialize;

/// Everything that makes one car different from another. Loaded from TOML.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleParams {
    pub name: String,
    /// Real vehicles of the same class, told to the player as a comparison.
    pub real_life: Vec<String>,
    /// Horns that play a tune, as on a coach. The physics does not use it.
    #[serde(default)]
    pub air_horns: bool,
    /// Brakes worked by compressed air, which hisses out. Only heard.
    #[serde(default)]
    pub air_brakes: bool,
    /// Outer size for the model and the garage. The physics does not use it.
    #[serde(default)]
    pub size: Option<Size>,
    pub body: Body,
    pub geometry: Geometry,
    pub suspension: Suspension,
    pub tires: Tires,
    pub engine: Engine,
    pub fuel: Fuel,
    pub gearbox: Gearbox,
    pub brakes: Brakes,
    pub assists: Assists,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Size {
    pub length_m: f32,
    pub width_m: f32,
    pub height_m: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    pub mass_kg: f32,
    pub inertia: Inertia,
    pub drag_area_m2: f32,
    pub box_size_m: [f32; 3],
    pub box_center_m: [f32; 3],
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inertia {
    pub roll: f32,
    pub yaw: f32,
    pub pitch: f32,
}

impl Inertia {
    /// Diagonal in body axes: pitch about X, yaw about Y, roll about Z.
    pub fn diagonal(self) -> Vec3 {
        Vec3::new(self.pitch, self.yaw, self.roll)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Geometry {
    pub front_axle_m: f32,
    pub rear_axle_m: f32,
    pub track_m: f32,
    pub wheel_radius_m: f32,
    pub wheel_width_m: f32,
    pub hub_top_m: f32,
    pub max_steer_deg: f32,
}

impl Geometry {
    pub fn wheelbase(&self) -> f32 {
        self.front_axle_m + self.rear_axle_m
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suspension {
    pub travel_m: f32,
    pub front: Axle,
    pub rear: Axle,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Axle {
    pub spring: f32,
    pub bump: f32,
    pub rebound: f32,
    #[serde(default)]
    pub anti_roll: f32,
}

impl Axle {
    /// Force of spring, rubber stop and damper. `raw` is the compression before
    /// it is limited to the travel, `closing` its speed.
    pub(crate) fn force(&self, travel: f32, raw: f32, closing: f32) -> f32 {
        let damping = if closing > 0.0 {
            self.bump
        } else {
            self.rebound
        };
        // Rubber stop over the last fifth of the travel.
        let squash = (raw - 0.8 * travel).max(0.0);
        let stop = 6.0 * self.spring * squash + 40.0 * self.spring * squash * squash;
        self.spring * raw.max(0.0) + stop + damping * closing
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tires {
    pub grip: f32,
    pub load_sensitivity: f32,
    pub cornering_stiffness: f32,
    pub longitudinal_stiffness: f32,
    pub relaxation_m: f32,
    pub wheel_inertia: f32,
    pub rolling_resistance: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Engine {
    /// Cylinders, displacement and turbo only shape the sound.
    pub cylinders: u8,
    pub litres: f32,
    pub turbo: bool,
    pub torque_curve: Vec<[f32; 2]>,
    pub idle_rpm: f32,
    pub max_rpm: f32,
    pub inertia: f32,
    pub drag_nm: f32,
    pub drag_per_krpm_nm: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fuel {
    /// Shown to the player, for example at the pump.
    pub name: Kind,
    pub tank_l: f32,
    pub start_l: f32,
    pub density_kg_per_l: f32,
    /// Fuel per work done in the cylinders, before friction.
    pub grams_per_kwh: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Diesel,
    Petrol,
}

impl Fuel {
    /// Litres burnt for this much work in the cylinders, in joules.
    pub(crate) fn litres_for(&self, work: f64) -> f64 {
        work / 3.6e6 * f64::from(self.grams_per_kwh / 1000.0 / self.density_kg_per_l)
    }
}

impl Engine {
    /// Full-throttle torque.
    pub fn torque_at(&self, rpm: f32) -> f32 {
        let c = &self.torque_curve;
        let i = c.partition_point(|p| p[0] <= rpm);
        if i == 0 {
            return c[0][1];
        }
        if i == c.len() {
            return c[i - 1][1];
        }
        let (a, b) = (c[i - 1], c[i]);
        a[1] + (b[1] - a[1]) * (rpm - a[0]) / (b[0] - a[0])
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gearbox {
    pub forward: Vec<f32>,
    pub reverse: f32,
    pub final_drive: f32,
    pub efficiency: f32,
    pub front_share: f32,
    pub shift_time_s: f32,
    /// Below this engine speed the clutch is open, so the engine idles at a
    /// stop. 0 is a torque converter, which always creeps a little.
    #[serde(default)]
    pub clutch_rpm: f32,
    pub converter_torque_nm: f32,
    pub converter_rpm: f32,
    pub converter_multiplication: f32,
    pub upshift_rpm: [f32; 2],
    pub downshift_rpm: [f32; 2],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brakes {
    pub total_torque_nm: f32,
    pub front_share: f32,
    pub handbrake_torque_nm: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assists {
    pub abs: bool,
    pub traction_control: bool,
}

/// A motorcycle or moped together with its rider.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BikeParams {
    pub name: String,
    pub real_life: Vec<String>,
    #[serde(default)]
    pub size: Option<Size>,
    /// Mass and inertia include the rider.
    pub body: Body,
    pub rider: Rider,
    pub geometry: BikeGeometry,
    pub suspension: BikeSuspension,
    pub tires: Tires,
    pub engine: Engine,
    pub fuel: Fuel,
    pub gearbox: Gearbox,
    pub brakes: Brakes,
    pub assists: Assists,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rider {
    /// Already part of `body.mass_kg`.
    pub mass_kg: f32,
    pub max_lean_deg: f32,
    /// Fastest change of lean, in degrees per second.
    pub lean_rate_deg: f32,
    /// How eagerly the rider goes for a new lean, in 1/s.
    pub eagerness: f32,
}

/// Pairs are front, rear.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BikeGeometry {
    pub front_axle_m: f32,
    pub rear_axle_m: f32,
    pub wheel_radius_m: [f32; 2],
    pub wheel_width_m: [f32; 2],
    pub hub_top_m: [f32; 2],
    pub max_steer_deg: f32,
    /// Tilt of the steering axis, for drawing the fork.
    pub rake_deg: f32,
}

impl BikeGeometry {
    pub fn wheelbase(&self) -> f32 {
        self.front_axle_m + self.rear_axle_m
    }
}

/// `anti_roll` has no meaning on one track.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BikeSuspension {
    pub travel_m: [f32; 2],
    pub front: Axle,
    pub rear: Axle,
}

impl VehicleParams {
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let p: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        let positive = [
            ("body.mass_kg", p.body.mass_kg),
            ("body.inertia.roll", p.body.inertia.roll),
            ("body.inertia.yaw", p.body.inertia.yaw),
            ("body.inertia.pitch", p.body.inertia.pitch),
            ("geometry.front_axle_m", p.geometry.front_axle_m),
            ("geometry.rear_axle_m", p.geometry.rear_axle_m),
            ("geometry.track_m", p.geometry.track_m),
            ("geometry.wheel_radius_m", p.geometry.wheel_radius_m),
            ("suspension.travel_m", p.suspension.travel_m),
            ("tires.grip", p.tires.grip),
            ("tires.relaxation_m", p.tires.relaxation_m),
            ("tires.wheel_inertia", p.tires.wheel_inertia),
            ("engine.cylinders", p.engine.cylinders.into()),
            ("engine.litres", p.engine.litres),
            ("engine.idle_rpm", p.engine.idle_rpm),
            ("engine.inertia", p.engine.inertia),
            ("gearbox.converter_rpm", p.gearbox.converter_rpm),
        ];
        check(&positive, &p.engine, &p.gearbox)?;
        Ok(p)
    }
}

impl BikeParams {
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let p: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        let (g, s) = (&p.geometry, &p.suspension);
        let positive = [
            ("body.mass_kg", p.body.mass_kg),
            ("body.inertia.roll", p.body.inertia.roll),
            ("body.inertia.yaw", p.body.inertia.yaw),
            ("body.inertia.pitch", p.body.inertia.pitch),
            ("rider.max_lean_deg", p.rider.max_lean_deg),
            ("rider.lean_rate_deg", p.rider.lean_rate_deg),
            ("rider.eagerness", p.rider.eagerness),
            ("geometry.front_axle_m", g.front_axle_m),
            ("geometry.rear_axle_m", g.rear_axle_m),
            ("geometry.wheel_radius_m", g.wheel_radius_m[0]),
            ("geometry.wheel_radius_m", g.wheel_radius_m[1]),
            ("suspension.travel_m", s.travel_m[0]),
            ("suspension.travel_m", s.travel_m[1]),
            ("suspension.front.spring", s.front.spring),
            ("suspension.rear.spring", s.rear.spring),
            ("tires.grip", p.tires.grip),
            ("tires.cornering_stiffness", p.tires.cornering_stiffness),
            ("tires.relaxation_m", p.tires.relaxation_m),
            ("tires.wheel_inertia", p.tires.wheel_inertia),
            ("engine.cylinders", p.engine.cylinders.into()),
            ("engine.litres", p.engine.litres),
            ("engine.idle_rpm", p.engine.idle_rpm),
            ("engine.inertia", p.engine.inertia),
            ("gearbox.converter_rpm", p.gearbox.converter_rpm),
        ];
        check(&positive, &p.engine, &p.gearbox)?;
        if p.rider.max_lean_deg > 60.0 {
            return Err("rider.max_lean_deg must be 60 or less".into());
        }
        Ok(p)
    }
}

fn check(positive: &[(&str, f32)], engine: &Engine, gearbox: &Gearbox) -> Result<(), String> {
    if let Some((name, _)) = positive.iter().find(|(_, v)| !(*v > 0.0 && v.is_finite())) {
        return Err(format!("{name} must be a positive number"));
    }
    if engine.torque_curve.is_empty() || engine.torque_curve.windows(2).any(|w| w[0][0] >= w[1][0])
    {
        return Err("engine.torque_curve must have rising rpm values".into());
    }
    if gearbox.forward.is_empty() {
        return Err("gearbox.forward needs at least one gear".into());
    }
    if !(0.0..gearbox.converter_rpm).contains(&gearbox.clutch_rpm) {
        return Err("gearbox.clutch_rpm must be below converter_rpm".into());
    }
    Ok(())
}
