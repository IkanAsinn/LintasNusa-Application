//! Key and gamepad bindings, and reading them.
//!
//! Godot names buttons by place, so one set of bindings fits every pad: "A" is
//! the lowest of the four, which is a cross on a PlayStation controller.

use crate::lang::tr;
use crate::plate::Stroke;
use godot::classes::input::MouseMode;
use godot::classes::{
    Input, InputEvent, InputEventJoypadButton, InputEventJoypadMotion, InputEventKey,
    InputEventMouseButton, InputEventMouseMotion, InputMap, ProjectSettings,
};
use godot::global::{JoyAxis, JoyButton, Key};
use godot::prelude::*;
use vehicle_core::{DriverInput, Steering};

/// Bindings listen to every connected controller.
const ANY_PAD: i32 = -1;
const STICK_DEADZONE: f32 = 0.10;

/// What the driver touched last. Decides which buttons the help shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Keyboard,
    Xbox,
    PlayStation,
}

impl Device {
    /// From the name a controller reports and its USB vendor, if known.
    fn of_pad(name: &str, vendor: Option<&str>) -> Self {
        const SONY: [&str; 7] = [
            "sony",
            "playstation",
            "dualsense",
            "dualshock",
            "ps3",
            "ps4",
            "ps5",
        ];
        let name = name.to_lowercase();
        let number = vendor.map(|v| v.trim_start_matches("0x").to_lowercase());
        let sony = SONY.iter().any(|word| name.contains(word))
            || number.is_some_and(|v| v == "054c" || v == "1356");
        if sony { Self::PlayStation } else { Self::Xbox }
    }

    fn button(self, button: JoyButton) -> &'static str {
        let names = match button {
            JoyButton::A => ["A", "✕"],
            JoyButton::B => ["B", "○"],
            JoyButton::X => ["X", "□"],
            JoyButton::Y => ["Y", "△"],
            JoyButton::LEFT_SHOULDER => ["LB", "L1"],
            JoyButton::RIGHT_SHOULDER => ["RB", "R1"],
            JoyButton::BACK => ["View", "Create / Share"],
            JoyButton::START => ["Menu", "Options"],
            JoyButton::LEFT_STICK => ["Tekan stik kiri", "L3"],
            JoyButton::RIGHT_STICK => ["Tekan stik kanan", "R3"],
            JoyButton::DPAD_UP => ["D-pad atas", "Arah atas"],
            JoyButton::DPAD_DOWN => ["D-pad bawah", "Arah bawah"],
            JoyButton::DPAD_LEFT => ["D-pad kiri", "Arah kiri"],
            JoyButton::DPAD_RIGHT => ["D-pad kanan", "Arah kanan"],
            _ => ["?", "?"],
        };
        tr(names[usize::from(self == Self::PlayStation)])
    }
}

/// When a binding is listened to. The same button may do another thing on foot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum When {
    Car,
    Foot,
    Menu,
    Photo,
    /// In the car and on foot.
    World,
}

struct Binding {
    /// Only the test needs it: a button may repeat in another situation.
    #[cfg_attr(not(test), expect(dead_code))]
    when: When,
    action: &'static str,
    keys: &'static [Key],
    button: Option<JoyButton>,
}

const fn bind(
    when: When,
    action: &'static str,
    keys: &'static [Key],
    button: Option<JoyButton>,
) -> Binding {
    Binding {
        when,
        action,
        keys,
        button,
    }
}

const BINDINGS: &[Binding] = {
    use When::*;
    &[
        bind(Car, "drive_throttle", &[Key::W, Key::UP], None),
        bind(Car, "drive_brake", &[Key::S, Key::DOWN], None),
        bind(Car, "drive_left", &[Key::A, Key::LEFT], None),
        bind(Car, "drive_right", &[Key::D, Key::RIGHT], None),
        bind(Car, "drive_handbrake", &[Key::SPACE], Some(JoyButton::A)),
        bind(
            Car,
            "drive_shift_up",
            &[Key::E],
            Some(JoyButton::RIGHT_SHOULDER),
        ),
        bind(
            Car,
            "drive_shift_down",
            &[Key::Q],
            Some(JoyButton::LEFT_SHOULDER),
        ),
        bind(Car, "drive_shift_mode", &[Key::M], Some(JoyButton::X)),
        bind(Car, "drive_camera", &[Key::C], Some(JoyButton::Y)),
        bind(
            Car,
            "drive_look_back",
            &[Key::B],
            Some(JoyButton::RIGHT_STICK),
        ),
        bind(Car, "drive_lights", &[Key::L], Some(JoyButton::B)),
        bind(Car, "drive_wiper", &[Key::X], Some(JoyButton::DPAD_DOWN)),
        bind(Car, "drive_horn", &[Key::H], Some(JoyButton::LEFT_STICK)),
        bind(Car, "drive_reset", &[Key::R], Some(JoyButton::BACK)),
        bind(Car, "car_menu", &[Key::F], Some(JoyButton::DPAD_UP)),
        bind(Foot, "foot_forward", &[Key::W, Key::UP], None),
        bind(Foot, "foot_back", &[Key::S, Key::DOWN], None),
        bind(Foot, "foot_left", &[Key::A, Key::LEFT], None),
        bind(Foot, "foot_right", &[Key::D, Key::RIGHT], None),
        bind(Foot, "foot_run", &[Key::SHIFT], Some(JoyButton::LEFT_STICK)),
        bind(Foot, "foot_use", &[Key::F, Key::E], Some(JoyButton::A)),
        bind(Foot, "foot_to_car", &[Key::R], Some(JoyButton::BACK)),
        bind(
            Menu,
            "menu_up",
            &[Key::W, Key::UP],
            Some(JoyButton::DPAD_UP),
        ),
        bind(
            Menu,
            "menu_down",
            &[Key::S, Key::DOWN],
            Some(JoyButton::DPAD_DOWN),
        ),
        bind(
            Menu,
            "menu_left",
            &[Key::A, Key::LEFT],
            Some(JoyButton::DPAD_LEFT),
        ),
        bind(
            Menu,
            "menu_right",
            &[Key::D, Key::RIGHT],
            Some(JoyButton::DPAD_RIGHT),
        ),
        bind(
            Menu,
            "menu_ok",
            &[Key::F, Key::ENTER, Key::SPACE],
            Some(JoyButton::A),
        ),
        bind(
            Menu,
            "menu_back",
            &[Key::ESCAPE, Key::Q],
            Some(JoyButton::B),
        ),
        bind(Car, "map_big", &[Key::N], None),
        bind(Car, "car_photo", &[Key::P], None),
        bind(Foot, "foot_photo", &[Key::P], Some(JoyButton::Y)),
        bind(
            Photo,
            "photo_shoot",
            &[Key::SPACE, Key::ENTER],
            Some(JoyButton::A),
        ),
        bind(
            Photo,
            "photo_close",
            &[Key::P, Key::ESCAPE],
            Some(JoyButton::B),
        ),
        bind(Photo, "photo_filter", &[Key::F], Some(JoyButton::X)),
        bind(Photo, "photo_blur", &[Key::B], Some(JoyButton::Y)),
        bind(Photo, "photo_forward", &[Key::W, Key::UP], None),
        bind(Photo, "photo_back", &[Key::S, Key::DOWN], None),
        bind(Photo, "photo_left", &[Key::A, Key::LEFT], None),
        bind(Photo, "photo_right", &[Key::D, Key::RIGHT], None),
        bind(
            Photo,
            "photo_up",
            &[Key::E],
            Some(JoyButton::RIGHT_SHOULDER),
        ),
        bind(
            Photo,
            "photo_down",
            &[Key::Q],
            Some(JoyButton::LEFT_SHOULDER),
        ),
        bind(
            Photo,
            "photo_fast",
            &[Key::SHIFT],
            Some(JoyButton::LEFT_STICK),
        ),
        bind(Photo, "photo_closer", &[Key::Z], Some(JoyButton::DPAD_UP)),
        bind(Photo, "photo_wider", &[Key::X], Some(JoyButton::DPAD_DOWN)),
        bind(Foot, "foot_map", &[Key::N], Some(JoyButton::DPAD_UP)),
        bind(
            World,
            "world_weather",
            &[Key::V],
            Some(JoyButton::DPAD_LEFT),
        ),
        bind(World, "world_later", &[Key::T], Some(JoyButton::DPAD_RIGHT)),
        bind(World, "graphics_quality", &[Key::F4], None),
        bind(World, "motion_blur", &[Key::F5], None),
        bind(World, "exhaust_smoke", &[Key::F6], None),
        // In the car this button is taken by the wipers.
        bind(Foot, "foot_quality", &[], Some(JoyButton::DPAD_DOWN)),
        bind(World, "show_help", &[Key::F1], Some(JoyButton::START)),
    ]
};
const PEDAL_AXES: &[(&str, JoyAxis)] = &[
    ("drive_throttle", JoyAxis::TRIGGER_RIGHT),
    ("drive_brake", JoyAxis::TRIGGER_LEFT),
];

type HelpLine = (&'static str, &'static str, &'static str);

/// Lines of the help: what it does, the keys, and the button's action.
const HELP_CAR: &[HelpLine] = &[
    ("gas, rem", "W, S", "pedals"),
    ("setir", "A, D", "stick"),
    ("rem tangan", "Spasi", "drive_handbrake"),
    ("gigi turun", "Q", "drive_shift_down"),
    ("gigi naik", "E", "drive_shift_up"),
    ("otomatis atau manual", "M", "drive_shift_mode"),
    ("keluar, tidur, kustom, foto, peta", "F", "car_menu"),
    ("peta besar", "N", "map_big"),
    ("mode foto", "P", "car_photo"),
    ("kamera", "C", "drive_camera"),
    ("menoleh", "B: ke belakang", "look"),
    ("lampu: otomatis, nyala, mati", "L", "drive_lights"),
    ("wiper: mati, pelan, cepat", "X", "drive_wiper"),
    ("klakson", "H", "drive_horn"),
    ("kembali ke jalan", "R", "drive_reset"),
    ("kualitas grafis", "F4", "graphics_quality"),
];
const HELP_FOOT: &[HelpLine] = &[
    ("jalan", "W, A, S, D", "stick"),
    ("melihat", "Mouse", "look"),
    ("lari", "Shift", "foot_run"),
    ("pakai, masuk mobil", "F", "foot_use"),
    ("kembali ke mobil", "R", "foot_to_car"),
    ("peta besar", "N", "foot_map"),
    ("mode foto", "P", "foot_photo"),
    ("kualitas grafis", "F4", "foot_quality"),
];
const HELP_PHOTO: &[HelpLine] = &[
    ("ambil foto", "Spasi", "photo_shoot"),
    ("arah kamera", "Mouse", "look"),
    ("geser kamera", "W, A, S, D", "stick"),
    ("naik", "E", "photo_up"),
    ("turun", "Q", "photo_down"),
    ("lebih cepat", "Shift", "photo_fast"),
    ("perbesar", "Z", "photo_closer"),
    ("lebih lebar", "X", "photo_wider"),
    ("filter warna", "F", "photo_filter"),
    ("latar buram", "B", "photo_blur"),
    ("selesai", "P", "photo_close"),
];
const HELP_WORLD: &[HelpLine] = &[
    ("ganti cuaca", "V", "world_weather"),
    ("maju satu jam", "T", "world_later"),
    ("blur gerak", "F5", "motion_blur"),
    ("asap knalpot", "F6", "exhaust_smoke"),
    ("bantuan", "F1", "show_help"),
];

pub fn help_photo(device: Device) -> String {
    help_lines(device, HELP_PHOTO.iter()).trim_end().to_owned()
}

/// The same while a number plate is written.
pub fn typing_hints(device: Device) -> String {
    let keys = device == Device::Keyboard;
    let (write, ok, back) = if keys {
        (tr("Ketik").to_owned(), "Enter", "Esc")
    } else {
        let write = format!("D-pad, {}", device.button(JoyButton::X));
        (
            write,
            button_of(device, "menu_ok"),
            button_of(device, "menu_back"),
        )
    };
    let what = if keys {
        "nomor plat"
    } else {
        "ganti huruf, geser, hapus"
    };
    format!(
        "{write}  {}\n{ok}  {}\n{back}  {}",
        tr(what),
        tr("pasang"),
        tr("batal")
    )
}

/// What the buttons do in a menu, or in the garage.
pub fn menu_hints(device: Device, garage: bool) -> String {
    let keys = device == Device::Keyboard;
    let ok = if keys {
        "Enter"
    } else {
        button_of(device, "menu_ok")
    };
    let back = if keys {
        "Esc"
    } else {
        button_of(device, "menu_back")
    };
    let arrows = if keys { tr("Panah") } else { "D-pad" };
    if garage {
        format!(
            "{arrows}  {}\n{back}  {}",
            tr("pilih dan ubah"),
            tr("simpan, siap jalan")
        )
    } else {
        format!(
            "{arrows}  {}\n{ok}  {}\n{back}  {}",
            tr("pilih"),
            tr("lanjut"),
            tr("tutup")
        )
    }
}

fn help_lines<'a>(device: Device, lines: impl Iterator<Item = &'a HelpLine>) -> String {
    let pedals = ["RT, LT", "R2, L2"][usize::from(device == Device::PlayStation)];
    let mut out = String::new();
    for &(what, keys, action) in lines {
        let touch = match action {
            _ if device == Device::Keyboard => tr(keys),
            "pedals" => pedals,
            "stick" => tr("Stik kiri"),
            "look" => tr("Stik kanan"),
            _ => button_of(device, action),
        };
        // Through the menu instead.
        if touch.is_empty() {
            continue;
        }
        out += &format!("{touch}  {}\n", tr(what));
    }
    out
}

pub fn help(device: Device, on_foot: bool) -> String {
    let own = if on_foot { HELP_FOOT } else { HELP_CAR };
    help_lines(device, own.iter().chain(HELP_WORLD))
        + if !on_foot {
            tr("Otomatis: berhenti dulu, lalu gigi turun\nuntuk mundur dan gigi naik untuk maju.")
        } else if device == Device::Keyboard {
            tr("Esc melepas mouse, klik untuk memakainya lagi.")
        } else {
            ""
        }
}

/// Everything the help says about the buttons, for the test of the languages.
#[cfg(test)]
pub fn help_words() -> impl Iterator<Item = &'static str> {
    let lines = [HELP_CAR, HELP_FOOT, HELP_PHOTO, HELP_WORLD];
    let is_key = |k: &str| k.split(", ").all(|k| k.len() == 1 || k.starts_with('F'));
    let words = lines.into_iter().flatten().flat_map(|l| [l.0, l.1]);
    words.filter(move |w| !is_key(w) && !matches!(*w, "Shift"))
}

/// The key or the button, whichever the player uses.
pub fn key_of(device: Device, action: &str, key: &'static str) -> &'static str {
    match device {
        Device::Keyboard => key,
        pad => button_of(pad, action),
    }
}

fn button_of(device: Device, action: &str) -> &'static str {
    BINDINGS
        .iter()
        .find(|b| b.action == action)
        .and_then(|b| b.button)
        .map_or("", |b| device.button(b))
}

/// Moves the stick's dead zone out of the way without a jump at its edge.
fn past_deadzone(v: f32) -> f32 {
    let beyond = (v.abs() - STICK_DEADZONE).max(0.0) / (1.0 - STICK_DEADZONE);
    beyond.min(1.0) * v.signum()
}

pub struct Inputs {
    input: Gd<Input>,
    /// Use the steering axis directly, for a wheel. Off until tested on one.
    wheel: bool,
    vibration: f32,
    device: Device,
    /// The controller used last.
    pad: i32,
    shift_up: bool,
    shift_down: bool,
    /// Esc closes a menu then, and keeps the mouse.
    pub in_menu: bool,
    /// Strokes since the last frame, while a number plate is written.
    typed: Option<Vec<Stroke>>,
    /// Movement of the mouse since the last frame, in pixels.
    mouse: Vector2,
    on_foot: bool,
    mouse_speed: f32,
}

/// What an event does to a number plate.
fn stroke_of(event: &Gd<InputEvent>) -> Option<Stroke> {
    if !event.is_pressed() {
        return None;
    }
    if let Ok(key) = event.clone().try_cast::<InputEventKey>() {
        return Some(match key.get_keycode() {
            Key::ENTER | Key::KP_ENTER => Stroke::Done,
            Key::ESCAPE => Stroke::Cancel,
            Key::BACKSPACE => Stroke::Erase,
            Key::LEFT => Stroke::Left,
            Key::RIGHT => Stroke::Right,
            Key::UP => Stroke::Up,
            Key::DOWN => Stroke::Down,
            _ => Stroke::Letter(char::from_u32(key.get_unicode()).filter(|c| *c >= ' ')?),
        });
    }
    let button = event.clone().try_cast::<InputEventJoypadButton>().ok()?;
    Some(match button.get_button_index() {
        JoyButton::A => Stroke::Done,
        JoyButton::B => Stroke::Cancel,
        JoyButton::X => Stroke::Erase,
        JoyButton::DPAD_LEFT => Stroke::Left,
        JoyButton::DPAD_RIGHT => Stroke::Right,
        JoyButton::DPAD_UP => Stroke::Up,
        JoyButton::DPAD_DOWN => Stroke::Down,
        _ => return None,
    })
}

impl Inputs {
    pub fn new() -> Self {
        let mut map = InputMap::singleton();
        for b in BINDINGS {
            // They are still there from the last drive.
            if map.has_action(b.action) {
                map.erase_action(b.action);
            }
            map.add_action(b.action);
            for &key in b.keys {
                let mut event = InputEventKey::new_gd();
                event.set_physical_keycode(key);
                map.action_add_event(b.action, &event.upcast::<InputEvent>());
            }
            if let Some(button) = b.button {
                let mut event = InputEventJoypadButton::new_gd();
                event.set_device(ANY_PAD);
                event.set_button_index(button);
                map.action_add_event(b.action, &event.upcast::<InputEvent>());
            }
        }
        for &(action, axis) in PEDAL_AXES {
            map.action_set_deadzone(action, 0.05);
            let mut event = InputEventJoypadMotion::new_gd();
            event.set_device(ANY_PAD);
            event.set_axis(axis);
            event.set_axis_value(1.0);
            map.action_add_event(action, &event.upcast::<InputEvent>());
        }
        let setting = |name: &str, default: Variant| {
            ProjectSettings::singleton()
                .get_setting_ex(name)
                .default_value(&default)
                .done()
        };
        let input = Input::singleton();
        let pads = input.get_connected_joypads();
        let mut inputs = Self {
            input,
            wheel: setting("lintas_nusa/input/steering_device", "auto".to_variant()).to_string()
                == "wheel",
            vibration: setting("lintas_nusa/input/vibration", 1.0.to_variant())
                .try_to()
                .unwrap_or(1.0),
            device: Device::Keyboard,
            pad: 0,
            shift_up: false,
            shift_down: false,
            in_menu: false,
            typed: None,
            mouse: Vector2::ZERO,
            on_foot: false,
            mouse_speed: setting("lintas_nusa/input/mouse_speed", 1.0.to_variant())
                .try_to()
                .unwrap_or(1.0),
        };
        if let Some(pad) = pads.iter_shared().next() {
            inputs.use_pad(pad as i32);
        }
        inputs
    }

    fn use_pad(&mut self, pad: i32) {
        self.pad = pad;
        let name = self.input.get_joy_name(pad).to_string();
        let info = self.input.get_joy_info(pad);
        let vendor = info.get("vendor_id").map(|v| v.to_string());
        self.device = Device::of_pad(&name, vendor.as_deref());
    }

    /// Call for every event, to follow the driver from keyboard to pad and
    /// between pads. Pads may come and go while driving.
    pub fn notice(&mut self, event: &Gd<InputEvent>) {
        if let Some(typed) = &mut self.typed {
            typed.extend(stroke_of(event));
        }
        if let Ok(key) = event.clone().try_cast::<InputEventKey>() {
            self.device = Device::Keyboard;
            let free = self.on_foot && !self.in_menu;
            if free && key.is_pressed() && key.get_physical_keycode() == Key::ESCAPE {
                self.input.set_mouse_mode(MouseMode::VISIBLE);
            }
            return;
        }
        if let Ok(motion) = event.clone().try_cast::<InputEventMouseMotion>() {
            if self.input.get_mouse_mode() == MouseMode::CAPTURED {
                self.mouse += motion.get_relative();
            }
            return;
        }
        if event.clone().try_cast::<InputEventMouseButton>().is_ok() {
            if self.on_foot {
                self.input.set_mouse_mode(MouseMode::CAPTURED);
            }
            return;
        }
        let on_pad = if let Ok(motion) = event.clone().try_cast::<InputEventJoypadMotion>() {
            // Worn sticks never rest at exactly zero.
            motion.get_axis_value().abs() > 0.3
        } else {
            event.clone().try_cast::<InputEventJoypadButton>().is_ok()
        };
        if on_pad && (self.device == Device::Keyboard || self.pad != event.get_device()) {
            self.use_pad(event.get_device());
        }
    }

    /// On foot the mouse turns the head and has no pointer.
    pub fn walk(&mut self, on_foot: bool) {
        self.on_foot = on_foot;
        self.mouse = Vector2::ZERO;
        self.input.set_mouse_mode(if on_foot {
            MouseMode::CAPTURED
        } else {
            MouseMode::VISIBLE
        });
    }

    /// Turn of the head in this frame, right and up, in radians.
    pub fn look_on_foot(&mut self, dt: f32) -> [f32; 2] {
        let mouse = std::mem::take(&mut self.mouse) * 0.0022 * self.mouse_speed;
        // Fine near the middle, quick at the edge.
        let curve = |v: f32| v * (0.35 + 0.65 * v.abs());
        let [right, up] = self.look().map(curve);
        [mouse.x + right * 2.9 * dt, -mouse.y + up * 2.0 * dt]
    }

    /// Drag of the mouse or the right stick, in the garage.
    pub fn look_around_car(&mut self, dt: f32) -> [f32; 2] {
        let mouse = std::mem::take(&mut self.mouse) * 0.004 * self.mouse_speed;
        let [right, up] = self.look();
        [mouse.x + right * 2.2 * dt, mouse.y + up * 1.6 * dt]
    }

    /// Where to walk: right and forward.
    pub fn walk_direction(&self) -> glam::Vec2 {
        let strength = |action: &str| self.input.get_action_strength(action);
        let keys = glam::Vec2::new(
            strength("foot_right") - strength("foot_left"),
            strength("foot_forward") - strength("foot_back"),
        );
        let axis = |a: JoyAxis| past_deadzone(self.input.get_joy_axis(self.pad, a));
        let stick = glam::Vec2::new(axis(JoyAxis::LEFT_X), -axis(JoyAxis::LEFT_Y));
        (keys + stick).clamp_length_max(1.0)
    }

    /// Where the photo camera goes: right, forward and up.
    pub fn fly(&self) -> [f32; 3] {
        let strength = |action: &str| self.input.get_action_strength(action);
        let axis = |a: JoyAxis| past_deadzone(self.input.get_joy_axis(self.pad, a));
        [
            strength("photo_right") - strength("photo_left") + axis(JoyAxis::LEFT_X),
            strength("photo_forward") - strength("photo_back") - axis(JoyAxis::LEFT_Y),
            strength("photo_up") - strength("photo_down"),
        ]
    }

    /// Share to zoom in by.
    pub fn zoom(&self, dt: f32) -> f32 {
        let strength = |action: &str| self.input.get_action_strength(action);
        (strength("photo_closer") - strength("photo_wider")) * dt
    }

    /// The key or button to show in a prompt.
    pub fn name_of(&self, action: &str) -> &'static str {
        match self.device {
            Device::Keyboard => "F",
            pad => button_of(pad, action),
        }
    }

    pub fn device(&self) -> Device {
        self.device
    }

    /// Rumble of the light and the heavy motor, from 0 to 1.
    pub fn vibrate(&mut self, weak: f32, strong: f32) {
        if self.device == Device::Keyboard || self.vibration <= 0.0 {
            return;
        }
        let limit = |v: f32| (v * self.vibration).clamp(0.0, 1.0);
        if limit(weak.max(strong)) < 0.02 {
            self.input.stop_joy_vibration(self.pad);
        } else {
            // Short, so it ends by itself when the game pauses or closes.
            self.input
                .start_joy_vibration_ex(self.pad, limit(weak), limit(strong))
                .duration(0.2)
                .done();
        }
    }

    pub fn held(&self, action: &str) -> bool {
        self.typed.is_none() && self.input.is_action_pressed(action)
    }

    /// From now on keys are letters and nothing else.
    pub fn start_typing(&mut self) {
        self.typed = Some(Vec::new());
    }

    /// Call one frame after the last stroke, so that its key does nothing more.
    pub fn stop_typing(&mut self) {
        self.typed = None;
    }

    pub fn is_typing(&self) -> bool {
        self.typed.is_some()
    }

    /// What was typed since the last time.
    pub fn strokes(&mut self) -> Vec<Stroke> {
        self.typed.as_mut().map(std::mem::take).unwrap_or_default()
    }

    pub fn pressed(&self, action: &str) -> bool {
        self.typed.is_none() && self.input.is_action_just_pressed(action)
    }

    /// Call once per drawn frame: a press is seen in one frame, but that frame
    /// may hold no physics step, or several.
    /// Whoever cannot look around now does not do so later either.
    pub fn forget_mouse(&mut self) {
        self.mouse = Vector2::ZERO;
    }

    pub fn collect(&mut self) {
        self.shift_up |= self.pressed("drive_shift_up");
        self.shift_down |= self.pressed("drive_shift_down");
    }

    /// For one physics step. Gear changes are handed out once.
    pub fn read(&mut self) -> DriverInput {
        let strength = |action: &str| self.input.get_action_strength(action);
        let keys = strength("drive_right") - strength("drive_left");
        let axis = self.input.get_joy_axis(self.pad, JoyAxis::LEFT_X);
        let steering = if self.wheel {
            Steering::Wheel(axis)
        } else if keys != 0.0 || axis.abs() < STICK_DEADZONE {
            Steering::Keys(keys)
        } else {
            Steering::Stick(axis)
        };
        let throttle = strength("drive_throttle");
        let brake = strength("drive_brake");
        let halfway = |v: f32| v > 0.0 && v < 1.0;
        DriverInput {
            steering,
            throttle,
            brake,
            digital_pedals: !(halfway(throttle) || halfway(brake)),
            handbrake: self.input.is_action_pressed("drive_handbrake"),
            shift_up: std::mem::take(&mut self.shift_up),
            shift_down: std::mem::take(&mut self.shift_down),
        }
    }

    /// Where the driver looks: right and up, from -1 to 1.
    pub fn look(&self) -> [f32; 2] {
        let axis = |a: JoyAxis| past_deadzone(self.input.get_joy_axis(self.pad, a));
        [axis(JoyAxis::RIGHT_X), -axis(JoyAxis::RIGHT_Y)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controllers_are_told_apart() {
        for name in [
            "DualSense Wireless Controller",
            "PS4 Controller",
            "Sony PLAYSTATION(R)3",
        ] {
            assert_eq!(Device::of_pad(name, None), Device::PlayStation, "{name}");
        }
        for name in [
            "Xbox Series Controller",
            "Xbox 360 Controller",
            "USB Gamepad",
        ] {
            assert_eq!(Device::of_pad(name, None), Device::Xbox, "{name}");
        }
        let by_number = Device::of_pad("Wireless Controller", Some("0x054c"));
        assert_eq!(by_number, Device::PlayStation);
    }

    #[test]
    fn every_action_is_on_a_pad_and_no_button_does_two_things() {
        const BY_STICK: [&str; 10] = [
            "photo_forward",
            "photo_back",
            "photo_left",
            "photo_right",
            "drive_left",
            "drive_right",
            "foot_forward",
            "foot_back",
            "foot_left",
            "foot_right",
        ];
        for b in BINDINGS {
            let pedal = PEDAL_AXES.iter().any(|p| p.0 == b.action);
            assert!(
                // The map, photo mode, the blur and the smoke are in the menu of
                // the car, and the quality has a button on foot.
                b.button.is_some()
                    || pedal
                    || [
                        "map_big",
                        "car_photo",
                        "graphics_quality",
                        "motion_blur",
                        "exhaust_smoke"
                    ]
                    .contains(&b.action)
                    || BY_STICK.contains(&b.action),
                "{}",
                b.action
            );
        }
        for listening in [
            &[When::Car, When::World][..],
            &[When::Foot, When::World],
            &[When::Menu],
            &[When::Photo],
        ] {
            let (mut buttons, mut keys) = (Vec::new(), Vec::new());
            for b in BINDINGS.iter().filter(|b| listening.contains(&b.when)) {
                if let Some(button) = b.button {
                    assert!(!buttons.contains(&button), "{button:?} is used twice");
                    assert_ne!(Device::Xbox.button(button), "?");
                    buttons.push(button);
                }
                for key in b.keys {
                    assert!(!keys.contains(key), "{key:?} is used twice");
                    keys.push(*key);
                }
            }
        }
    }

    #[test]
    fn help_names_the_right_buttons() {
        assert!(help(Device::Keyboard, false).contains("Spasi  rem tangan"));
        assert!(!help(Device::Xbox, false).contains("peta besar"));
        assert!(help(Device::Xbox, true).contains("D-pad atas  peta besar"));
        assert!(help(Device::Xbox, false).contains("RB  gigi naik"));
        assert!(help(Device::PlayStation, false).contains("✕  rem tangan"));
        assert!(help(Device::PlayStation, false).contains("R2, L2  gas, rem"));
        assert!(help(Device::PlayStation, true).contains("✕  pakai, masuk mobil"));
    }

    #[test]
    fn stick_starts_gently_and_reaches_the_end() {
        assert_eq!(past_deadzone(0.09), 0.0);
        assert!(past_deadzone(0.11) < 0.02);
        assert_eq!(past_deadzone(-1.0), -1.0);
    }
}
