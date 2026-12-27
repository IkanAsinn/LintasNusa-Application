//! What the player drives: a car or a motorcycle, behind one face.

use crate::custom::Look;
use crate::synth::Motor;
use glam::Vec3;
use vehicle_core::*;

/// Data of one vehicle, as read from `data/vehicles`.
#[derive(Clone, Debug)]
pub enum Params {
    Car(Box<VehicleParams>),
    Bike(Box<BikeParams>),
}

/// The same field of either kind.
macro_rules! of {
    ($params:expr, $($field:tt)+) => {
        match $params {
            Params::Car(p) => &p.$($field)+,
            Params::Bike(p) => &p.$($field)+,
        }
    };
}

impl Params {
    /// Only motorcycles have a rider in their data.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        if text.lines().any(|line| line.trim() == "[rider]") {
            BikeParams::from_toml(text).map(|p| Self::Bike(Box::new(p)))
        } else {
            VehicleParams::from_toml(text).map(|p| Self::Car(Box::new(p)))
        }
    }

    pub fn name(&self) -> &str {
        of!(self, name)
    }

    /// "Raizan (real life: Pajero Sport, Fortuner)"
    pub fn title(&self) -> String {
        let (name, real) = (of!(self, name), of!(self, real_life));
        format!("{name} (real life: {})", real.join(", "))
    }

    /// How many there are forward.
    pub fn gears(&self) -> usize {
        of!(self, gearbox).forward.len()
    }

    pub fn air_horns(&self) -> bool {
        matches!(self, Self::Car(p) if p.air_horns)
    }

    pub fn air_brakes(&self) -> bool {
        matches!(self, Self::Car(p) if p.air_brakes)
    }

    pub fn body(&self) -> &Body {
        of!(self, body)
    }

    pub fn engine(&self) -> &Engine {
        of!(self, engine)
    }

    pub fn fuel(&self) -> &Fuel {
        of!(self, fuel)
    }

    /// The engine as the ear knows it.
    pub fn motor(&self) -> Motor {
        let engine = self.engine();
        Motor {
            cylinders: engine.cylinders,
            diesel: self.fuel().name == FuelKind::Diesel,
            turbo: engine.turbo,
            air_brakes: self.air_brakes(),
            litres: engine.litres,
            max_rpm: engine.max_rpm,
        }
    }

    pub fn is_bike(&self) -> bool {
        matches!(self, Self::Bike(_))
    }

    /// Starts with this share of the tank.
    pub fn fill(&mut self, share: f32) {
        let fuel = match self {
            Self::Car(p) => &mut p.fuel,
            Self::Bike(p) => &mut p.fuel,
        };
        fuel.start_l = fuel.tank_l * share;
    }

    pub fn wheelbase(&self) -> f32 {
        match self {
            Self::Car(p) => p.geometry.wheelbase(),
            Self::Bike(p) => p.geometry.wheelbase(),
        }
    }

    /// Wheels at rest: right, back, and radius. In the order of the physics.
    pub fn wheels(&self) -> Vec<[f32; 3]> {
        match self {
            Self::Car(p) => {
                let g = &p.geometry;
                let (x, r) = (g.track_m / 2.0, g.wheel_radius_m);
                let (front, rear) = (-g.front_axle_m, g.rear_axle_m);
                vec![[-x, front, r], [x, front, r], [-x, rear, r], [x, rear, r]]
            }
            Self::Bike(p) => {
                let g = &p.geometry;
                let [front, rear] = g.wheel_radius_m;
                vec![[0.0, -g.front_axle_m, front], [0.0, g.rear_axle_m, rear]]
            }
        }
    }
}

pub enum Machine {
    Car(Vehicle),
    Bike(Bike),
}

/// The same call on either kind.
macro_rules! on {
    ($machine:expr, $v:ident => $what:expr) => {
        match $machine {
            Machine::Car($v) => $what,
            Machine::Bike($v) => $what,
        }
    };
}

impl Machine {
    pub fn new(params: &Params) -> Self {
        match params {
            Params::Car(p) => Self::Car(Vehicle::new((**p).clone())),
            Params::Bike(p) => Self::Bike(Bike::new((**p).clone())),
        }
    }

    /// Fits what the garage changes about the way it drives.
    pub fn refit(&mut self, stock: &Params, look: &Look) {
        match (self, stock) {
            (Self::Car(v), Params::Car(p)) => v.refit(look.tuned(p)),
            (Self::Bike(v), Params::Bike(p)) => v.refit((**p).clone()),
            _ => {}
        }
    }

    pub fn telemetry(&self) -> Telemetry {
        on!(self, v => v.telemetry())
    }

    pub fn wheels(&self) -> &[WheelState] {
        on!(self, v => v.wheels())
    }

    pub fn hub(&self, wheel: usize) -> Vec3 {
        on!(self, v => v.hub(wheel))
    }

    pub fn ride_height(&self) -> f32 {
        on!(self, v => v.ride_height())
    }

    pub fn max_steer(&self) -> f32 {
        on!(self, v => v.max_steer())
    }

    pub fn set_mode(&mut self, mode: ShiftMode) {
        on!(self, v => v.set_mode(mode));
    }

    pub fn refuel(&mut self, litres: f32) -> f32 {
        on!(self, v => v.refuel(litres))
    }

    pub fn set_fuel(&mut self, litres: f32) {
        on!(self, v => v.set_fuel(litres));
    }

    pub fn reset(&mut self) {
        on!(self, v => v.reset());
    }

    pub fn ignition(&self) -> bool {
        on!(self, v => v.ignition)
    }

    pub fn switch(&mut self, on: bool) {
        on!(self, v => v.ignition = on);
    }

    /// Lean to the right in radians; a car does not lean by itself.
    pub fn lean(&self) -> f32 {
        match self {
            Self::Car(_) => 0.0,
            Self::Bike(b) => b.lean(),
        }
    }

    /// 1 while the rider stands with a foot on the ground.
    pub fn foot_down(&self) -> f32 {
        match self {
            Self::Car(_) => 0.0,
            Self::Bike(b) => b.foot_down(),
        }
    }

    /// One step. `touch` finds the ground below a wheel.
    pub fn step(
        &mut self,
        dt: f32,
        chassis: &ChassisState,
        controls: &Controls,
        mut touch: impl FnMut(&WheelRay) -> Option<WheelContact>,
    ) -> StepOutput {
        on!(self, v => {
            let contacts = v.wheel_rays(chassis).map(|ray| touch(&ray));
            v.step(dt, chassis, &contacts, controls)
        })
    }
}
