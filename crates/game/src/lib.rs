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
mod drive_test;
mod drive_world;
mod graphics;
mod route;
mod scenery;
mod streamer;

struct LintasNusaExtension;

#[gdextension]
unsafe impl ExtensionLibrary for LintasNusaExtension {}
