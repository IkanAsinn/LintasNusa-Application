//! What the first screen needs to know: which maps are there, and where the
//! next drive begins.

use crate::lang;
use godot::classes::file_access::ModeFlags;
use godot::classes::{FileAccess, Os, ProjectSettings};
use godot::prelude::*;
use map_format::MANIFEST_FILE;
use std::path::PathBuf;

/// A folder with a map, and "LAT,LON" or nothing for the place in the map.
const MAP_SETTING: &str = "lintas_nusa/map_folder";
const START_SETTING: &str = "lintas_nusa/start";
const LAST_CHOICE: &str = "user://start.txt";
/// Beside the installed game.
const INSTALLED_MAPS: &str = "maps";
const BUILT_MAPS: &str = "res://../data/build";

/// The map builder puts maps into the project, the installer beside the game.
fn maps_folder() -> PathBuf {
    let os = Os::singleton();
    if os.has_feature("template") {
        let game = PathBuf::from(os.get_executable_path().to_string());
        return game.with_file_name(INSTALLED_MAPS);
    }
    let settings = ProjectSettings::singleton();
    PathBuf::from(settings.globalize_path(BUILT_MAPS).to_string())
}

/// As the first screen or the project settings have it.
pub fn chosen_folder() -> PathBuf {
    let settings = ProjectSettings::singleton();
    folder_at(&settings.get_setting(MAP_SETTING).to_string())
}

/// Takes the paths of Godot as well.
pub fn folder_at(path: &str) -> PathBuf {
    let settings = ProjectSettings::singleton();
    if path.starts_with("res://") || path.starts_with("user://") {
        PathBuf::from(settings.globalize_path(path).to_string())
    } else {
        PathBuf::from(path)
    }
}

/// "LAT,LON" of the place chosen on the first screen.
pub fn chosen_place() -> Option<String> {
    let settings = ProjectSettings::singleton();
    settings
        .has_setting(START_SETTING)
        .then(|| settings.get_setting(START_SETTING).to_string())
        .filter(|place| !place.is_empty())
}

/// For the script of the first screen.
#[derive(GodotClass)]
#[class(init, base = RefCounted)]
struct StartChoice {
    base: Base<RefCounted>,
}

#[godot_api]
impl StartChoice {
    #[func]
    fn is_installed(map: GString) -> bool {
        maps_folder()
            .join(map.to_string())
            .join(MANIFEST_FILE)
            .is_file()
    }

    /// The next drive scene begins there. `place` is "LAT,LON" or empty.
    #[func]
    fn choose(map: GString, place: GString) {
        let mut settings = ProjectSettings::singleton();
        let folder = maps_folder().join(map.to_string());
        let folder = GString::from(&*folder.to_string_lossy());
        settings.set_setting(MAP_SETTING, &folder.to_variant());
        settings.set_setting(START_SETTING, &place.to_variant());
        if let Some(mut file) = FileAccess::open(LAST_CHOICE, ModeFlags::WRITE) {
            file.store_string(&format!("{map}\n{place}"));
        }
    }

    /// Map and place of last time, or nothing.
    #[func]
    fn last() -> PackedStringArray {
        let mut last = PackedStringArray::new();
        if FileAccess::file_exists(LAST_CHOICE) {
            let text = FileAccess::get_file_as_string(LAST_CHOICE).to_string();
            for line in text.lines() {
                last.push(line);
            }
        }
        last
    }

    #[func]
    fn load_language() {
        lang::load();
    }

    #[func]
    fn switch_language() {
        lang::switch();
    }

    /// A text of the screen in the chosen language.
    #[func]
    fn words(id: GString) -> GString {
        GString::from(&lang::tr_any(&id.to_string()))
    }
}
