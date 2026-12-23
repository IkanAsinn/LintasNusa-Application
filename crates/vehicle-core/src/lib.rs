//! Car and motorcycle simulation without any engine types.
//!
//! The host owns the rigid body and casts the wheel rays. Each fixed step it
//! hands both to [`Vehicle::step`] or [`Bike::step`] and applies the returned force and torque.
//!
//! Axes follow the engine: `+X` right, `+Y` up, `-Z` forward. The body origin
//! is the centre of mass.

mod bike;
#[cfg(test)]
mod bike_bench;
#[cfg(test)]
mod fleet;
mod input;
mod params;
mod powertrain;
#[cfg(test)]
mod testkit;
mod tire;
mod vehicle;

pub use bike::{BIKE_WHEELS, Bike};
pub use input::{ControlFilter, DriverInput, Steering};
pub use params::{Axle, BikeParams, Body, Engine, Fuel, Kind as FuelKind, Size, VehicleParams};
pub use powertrain::{Gear, ShiftMode};
pub use vehicle::{
    ChassisState, Controls, StepOutput, Telemetry, Vehicle, WheelContact, WheelRay, WheelState,
};

pub const GRAVITY: f32 = 9.81;
/// Front left, front right, rear left, rear right.
pub const WHEELS: usize = 4;
