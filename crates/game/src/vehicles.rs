//! The vehicles to choose from. Each has a data file for driving in
//! `data/vehicles/ID.toml`, and a model with `fit.toml` in `assets/cars/ID`.

use crate::machine::Params;
use crate::seats::Seats;
use glam::Vec3;
use godot::classes::file_access::ModeFlags;
use godot::classes::{FileAccess, ResourceLoader};
use godot::obj::Singleton;
use serde::Deserialize;

/// In the order of the garage.
pub const VEHICLES: [&str; 16] = [
    "raizan",
    "kazeno",
    "emperion",
    "akari_7",
    "akatsuki_rs",
    "ryusei_gt",
    "yamaneko_trail",
    "tanuki_1500",
    "hakobi",
    "goriki_6",
    "goriki_16",
    "daitetsu_26",
    "tenryu_liner",
    "suzume_125",
    "raiko_250rr",
    "ryujin_1000rr",
];

const CHOICE: &str = "user://vehicle.txt";

/// What the rest of the game has to know about a model.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    /// Width, height and length.
    pub size: [f32; 3],
    /// The road under the parked vehicle.
    pub ground: f32,
    pub eyes: Vec3,
}

/// Where things are on a motorcycle, in metres from the centre of mass: right,
/// up, back.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BikeFit {
    pub size: [f32; 3],
    pub ground: f32,
    /// Joints of the bars, the rear fork and the side stand.
    pub head: Vec3,
    pub swing: Vec3,
    pub stand: Vec3,
    /// Wheel centres at rest, front and rear.
    pub hubs: [Vec3; 2],
    pub beam: Vec3,
    /// The headlamp sits on the bars.
    pub lamp_turns: bool,
    pub rider: Seat,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seat {
    /// Middle between the hip joints.
    pub hip: Vec3,
    /// Forward lean of the back, and nod of the head, in radians.
    pub lean: f32,
    pub head: f32,
    /// Right hand with the bars straight, and right ankle.
    pub grip: Vec3,
    pub peg: Vec3,
    /// Part of the rider's model.
    pub helmet: String,
}

/// Where things are on a model, in metres from the centre of mass: right, up,
/// back.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    /// Width, height and length.
    pub size: [f32; 3],
    /// The road under the parked vehicle.
    pub ground: f32,
    /// Lower edge of the windows.
    pub belt: f32,
    pub eyes: Vec3,
    pub steering_wheel: Vec3,
    /// Start along z, top, and size of what the mask shows.
    pub sheet: [f32; 3],
    pub wipers: [f32; 2],
    pub wiper_length: f32,
    /// The right one of the two headlamps.
    pub beams: Vec3,
    /// Glass before and behind these is a lamp, below these heights.
    pub lamps: [f32; 4],
    /// Windows behind this are dark.
    pub tint_from: f32,
    /// Metres between the two rear axles of a tandem.
    #[serde(default)]
    pub tandem: f32,
    /// Width and height, as shares of `art.webp`, of the picture on the tailgate.
    /// It lies in the corner of the sheet.
    #[serde(default)]
    pub gate: [f32; 2],
    pub screen: Screen,
    pub sticker: Sticker,
    pub tubes: Tubes,
    pub extras: Extras,
    pub seats: Seats,
}

/// The windscreen.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub foot: Vec3,
    /// Up and back per metre of glass.
    pub up: [f32; 2],
    /// How far its sides bend back, per square metre from the middle.
    pub bow: f32,
}

impl Screen {
    /// Point on the glass: metres to the right, and metres up along it.
    pub fn at(&self, x: f32, up: f32) -> Vec3 {
        let [rise, back] = self.up;
        self.foot + Vec3::new(x, rise * up, self.bow * x * x + back * up)
    }

    pub fn inward(&self) -> Vec3 {
        Vec3::new(0.0, -self.up[1], self.up[0])
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sticker {
    pub at: Vec3,
    /// Forward lean of the rear window in radians.
    pub lean: f32,
}

/// The coloured tubes under the sills.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tubes {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub length: f32,
}

/// Where the extras of the garage are mounted.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Extras {
    pub wing: Vec3,
    pub roof: Vec3,
    pub nose: Vec3,
    pub tail: Vec3,
    pub bonnet: Vec3,
    pub key: Vec3,
    /// Width compared with the Raizan.
    pub wide: f32,
}

pub fn folder(id: &str) -> String {
    format!("res://assets/cars/{id}")
}

/// Whether it has a cargo body with pictures.
pub fn has_pictures(id: &str) -> bool {
    ResourceLoader::singleton().exists(&format!("{}/art.webp", folder(id)))
}

fn read<T>(path: &str, parse: impl Fn(&str) -> Result<T, String>) -> Result<T, String> {
    let text = FileAccess::get_file_as_string(path).to_string();
    parse(&text).map_err(|e| format!("{path}: {e}"))
}

/// The data file of a vehicle as text.
pub fn sheet(id: &str) -> Option<String> {
    let text = FileAccess::get_file_as_string(&format!("res://data/vehicles/{id}.toml"));
    (!text.is_empty()).then(|| text.to_string())
}

pub fn params(id: &str) -> Result<Params, String> {
    read(&format!("res://data/vehicles/{id}.toml"), Params::from_toml)
}

/// Reads `fit.toml` of a car as [`Fit`], of a motorcycle as [`BikeFit`].
pub fn fit<T: serde::de::DeserializeOwned>(id: &str) -> Result<T, String> {
    read(&format!("{}/fit.toml", folder(id)), |text| {
        toml::from_str(text).map_err(|e| e.to_string())
    })
}

pub fn known(id: &str) -> Option<&'static str> {
    VEHICLES.into_iter().find(|v| *v == id)
}

/// The vehicle driven last time.
pub fn saved_choice() -> Option<&'static str> {
    if !FileAccess::file_exists(CHOICE) {
        return None;
    }
    known(FileAccess::get_file_as_string(CHOICE).to_string().trim())
}

pub fn save_choice(id: &str) {
    if let Some(mut file) = FileAccess::open(CHOICE, ModeFlags::WRITE) {
        file.store_string(id);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::machine::Machine;

    fn godot(path: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../godot")
            .join(path)
    }

    fn data(id: &str) -> Params {
        let file = godot(&format!("data/vehicles/{id}.toml"));
        Params::from_toml(&std::fs::read_to_string(file).expect(id)).expect(id)
    }

    fn place<T: serde::de::DeserializeOwned>(id: &str) -> T {
        let file = godot(&format!("assets/cars/{id}/fit.toml"));
        toml::from_str(&std::fs::read_to_string(file).expect(id)).expect(id)
    }

    pub fn cars() -> impl Iterator<Item = (&'static str, Params, Fit)> {
        let cars = VEHICLES.into_iter().filter(|id| !data(id).is_bike());
        cars.map(|id| (id, data(id), place(id)))
    }

    fn bikes() -> impl Iterator<Item = (&'static str, Params, BikeFit)> {
        let bikes = VEHICLES.into_iter().filter(|id| data(id).is_bike());
        bikes.map(|id| (id, data(id), place(id)))
    }

    #[test]
    fn every_vehicle_is_complete() {
        assert_eq!(cars().count(), 13);
        assert_eq!(bikes().count(), 3);
        for id in VEHICLES {
            let file = |name: &str| godot(&format!("assets/cars/{id}/{name}")).is_file();
            let params = data(id);
            assert!(file("model.glb"), "{id}");
            assert!(params.is_bike() || file("mask.webp"), "{id}");
            assert!(params.title().contains("real life: "), "{id}");
        }
    }

    /// A changed data file needs a new model.
    #[test]
    fn models_stand_on_the_road() {
        let grounds = cars()
            .map(|(id, params, fit)| (id, params, fit.ground))
            .chain(bikes().map(|(id, params, fit)| (id, params, fit.ground)));
        for (id, params, ground) in grounds {
            let height = Machine::new(&params).ride_height();
            assert!((height + ground).abs() < 0.03, "{id}: {height}");
        }
        for (id, params, fit) in bikes() {
            for (hub, [_, back, radius]) in fit.hubs.iter().zip(params.wheels()) {
                assert!((hub.z - back).abs() < 0.001, "{id}");
                assert!((hub.y - radius - fit.ground).abs() < 0.02, "{id}");
            }
        }
    }

    /// Hands on the grips at every turn of the bars, feet on the pegs, and one
    /// foot on the road at a stop.
    #[test]
    fn riders_reach_everything() {
        use crate::bike_model::{Posture, steering};
        for (id, params, fit) in bikes() {
            let Params::Bike(p) = params else { continue };
            let (most, rake) = (p.geometry.max_steer_deg, p.geometry.rake_deg.to_radians());
            for steer in [-most, 0.0, most] {
                let turn = steering(steer.to_radians(), rake);
                let ride = Posture::new(&fit, turn, 0.0);
                for (hand, side) in ride.hands.iter().zip([-1.0, 1.0]) {
                    let grip = fit.rider.grip * Vec3::new(side, 1.0, 1.0);
                    let grip = fit.head + turn * (grip - fit.head);
                    assert!(hand.distance(grip) < 0.03, "{id} at {steer}: {hand} {grip}");
                }
                assert!(ride.ankles[1].distance(fit.rider.peg) < 0.001, "{id}");
            }
            let stop = Posture::new(&fit, glam::Quat::IDENTITY, 1.0);
            let above = stop.ankles[0].y - fit.ground;
            assert!(
                above > 0.07 && above < 0.16,
                "{id}: foot {above} m above the road"
            );
        }
    }

    #[test]
    fn drivers_sit_on_the_right_behind_the_glass() {
        for (id, _, fit) in cars() {
            assert!(fit.eyes.x > 0.2 && fit.eyes.x < fit.size[0] / 2.0, "{id}");
            assert!((fit.steering_wheel.x - fit.eyes.x).abs() < 0.05, "{id}");
            let eye_up = (fit.eyes.y - fit.screen.foot.y) / fit.screen.up[0];
            assert!(eye_up > 0.05, "{id}: the eyes are below the windscreen");
            let glass = fit.screen.at(fit.eyes.x, eye_up);
            assert!(fit.eyes.z - glass.z > 0.25, "{id}: {glass}");
        }
    }

    #[test]
    fn wipers_stay_on_the_windscreen() {
        for (id, _, fit) in cars() {
            for x in fit.wipers {
                for step in 0..=10 {
                    let angle = crate::car_model::WIPE_ANGLE * step as f32 / 10.0;
                    let l = fit.wiper_length;
                    let tip = fit.screen.at(x - l * angle.cos(), 0.02 + l * angle.sin());
                    assert!(tip.x.abs() < fit.size[0] * 0.42, "{id}: {tip}");
                    let top = fit.ground + fit.size[1];
                    assert!(tip.y < top - 0.12, "{id}: {tip}");
                }
            }
        }
        const { assert!(crate::car_model::WIPE_ANGLE < 1.7) };
    }
}
