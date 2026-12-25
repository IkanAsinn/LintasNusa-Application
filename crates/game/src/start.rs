//! What the first screen needs to know: which maps are there, and where the
//! next drive begins.

use crate::journey::Journey;
use crate::stops::clock;
use crate::{lang, vehicles};
use godot::classes::file_access::ModeFlags;
use godot::classes::{FileAccess, Os, ProjectSettings};
use godot::prelude::*;
use map_format::MANIFEST_FILE;
use std::path::{Path, PathBuf};

/// A folder with a map, and "LAT,LON" or nothing for the place in the map.
const MAP_SETTING: &str = "lintas_nusa/map_folder";
const START_SETTING: &str = "lintas_nusa/start";
/// Whether the next drive goes on with the journey that was saved.
const RESUME_SETTING: &str = "lintas_nusa/resume";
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

/// Drives that begin on the first screen are journeys to keep. Those with a
/// map or place on the command line are for trying things out.
pub fn is_journey() -> bool {
    ProjectSettings::singleton().has_setting(RESUME_SETTING)
}

/// The journey to go on with, if the player wants that.
pub fn resumed() -> Option<Journey> {
    let settings = ProjectSettings::singleton();
    let wanted = is_journey() && settings.get_setting(RESUME_SETTING).booleanize();
    wanted.then(Journey::load).flatten()
}

/// What the first screen calls a map, if it is one of those listed there.
pub fn name_of(map: &Path) -> Option<String> {
    let [here, listed] = [map.parent()?, &maps_folder()].map(|p| p.canonicalize().ok());
    (here? == listed?).then_some(())?;
    Some(map.file_name()?.to_str()?.to_owned())
}

fn has_map(name: &str) -> bool {
    maps_folder().join(name).join(MANIFEST_FILE).is_file()
}

fn drive_on(map: &str, place: &str, resume: bool) {
    let mut settings = ProjectSettings::singleton();
    let folder = maps_folder().join(map);
    let folder = GString::from(&*folder.to_string_lossy());
    settings.set_setting(MAP_SETTING, &folder.to_variant());
    settings.set_setting(START_SETTING, &GString::from(place).to_variant());
    settings.set_setting(RESUME_SETTING, &resume.to_variant());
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
        has_map(&map.to_string())
    }

    /// The next drive scene begins there. `place` is "LAT,LON" or empty.
    #[func]
    fn choose(map: GString, place: GString) {
        drive_on(&map.to_string(), &place.to_string(), false);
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

    /// The saved journey in a few words, or nothing.
    #[func]
    fn journey() -> VarDictionary {
        let Some(j) = Journey::load().filter(|j| has_map(&j.map)) else {
            return VarDictionary::new();
        };
        let vehicle = vehicles::params(&j.vehicle).map(|p| p.name().to_owned());
        vdict! {
            "map" => &GString::from(&j.map),
            "road" => &GString::from(&j.road),
            "clock" => &GString::from(&clock(j.hour)),
            "day" => j.day,
            "vehicle" => &GString::from(&vehicle.unwrap_or_default()),
            "litres" => j.fuel_l.round() as i64,
        }
    }

    /// The next drive scene goes on with it.
    #[func]
    fn resume() {
        if let Some(j) = Journey::load() {
            drive_on(&j.map, "", true);
        }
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
