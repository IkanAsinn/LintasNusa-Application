//! Godot bridge for Lintas Nusa. Game rules live in the engine-free crates;
//! this one moves data between them and the engine.

use godot::prelude::*;

mod atmosphere;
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
mod minimap;
mod outing;
mod photo;
mod route;
mod scenery;
mod shape;
mod sound;
mod stops;
mod streamer;
mod synth;
mod walker;

struct LintasNusaExtension;

#[gdextension]
unsafe impl ExtensionLibrary for LintasNusaExtension {}
