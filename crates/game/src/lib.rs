//! Godot bridge for Lintas Nusa. Game rules live in the engine-free crates.

use godot::prelude::*;

mod build_info;

struct LintasNusaExtension;

#[gdextension]
unsafe impl ExtensionLibrary for LintasNusaExtension {}
