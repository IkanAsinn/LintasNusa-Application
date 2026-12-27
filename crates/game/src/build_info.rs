use godot::classes::Engine;
use godot::prelude::*;

/// Proves the Rust library is loaded and callable from Godot.
#[derive(GodotClass)]
#[class(init, base=RefCounted)]
pub struct BuildInfo {}

#[godot_api]
impl BuildInfo {
    /// One line with the game and engine versions, for logs and smoke tests.
    #[func]
    fn summary() -> GString {
        let engine = Engine::singleton().get_version_info();
        let version = engine.get("string").unwrap_or_default();
        GString::from(&format!(
            "Lintas Nusa {} (Rust) on Godot {}",
            env!("CARGO_PKG_VERSION"),
            version
        ))
    }
}
