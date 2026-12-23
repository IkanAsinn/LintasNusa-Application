//! Godot bridge for Lintas Nusa. Game rules live in the engine-free crates;
//! this one moves data between them and the engine.

use godot::prelude::*;

mod atmosphere;
mod bike_model;
mod build_info;
mod camera;
mod car;
mod car_model;
mod controls;
mod convert;
mod custom;
mod drive_test;
mod drive_world;
mod effects;
mod garage;
mod graphics;
mod interlude;
mod lang;
mod machine;
mod minimap;
mod outing;
mod photo;
mod route;
mod scenery;
mod shape;
mod showroom;
mod signals;
mod sound;
mod stops;
mod streamer;
mod synth;
mod traffic;
mod traffic_model;
mod vehicles;
mod walker;

struct LintasNusaExtension;

#[gdextension]
unsafe impl ExtensionLibrary for LintasNusaExtension {}
