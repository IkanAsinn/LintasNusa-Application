//! Godot bridge for Lintas Nusa. Game rules live in the engine-free crates;
//! this one moves data between them and the engine.

use godot::prelude::*;

mod areas;
mod atmosphere;
mod bike_model;
mod build_info;
mod camera;
mod car;
mod car_model;
mod controls;
mod convert;
mod convoy;
mod crossing;
mod custom;
mod drive_test;
mod drive_world;
mod driver;
mod effects;
mod far_ground;
mod ferry;
mod garage;
mod graphics;
mod grip;
mod interlude;
mod island;
mod journey;
mod landmark;
mod lang;
mod machine;
mod minimap;
mod motion_blur;
mod outing;
mod own_horn;
mod photo;
mod plate;
mod port_hooks;
mod road_signs;
mod route;
mod scenery;
mod seats;
mod shape;
mod showroom;
mod signals;
mod skyline;
mod smoke;
mod sound;
mod start;
mod stops;
mod storm;
mod streamer;
mod street_lamp;
mod synth;
mod tolls;
mod traffic;
mod traffic_model;
mod vehicles;
mod voyage;
mod walker;

struct LintasNusaExtension;

#[gdextension]
unsafe impl ExtensionLibrary for LintasNusaExtension {}
