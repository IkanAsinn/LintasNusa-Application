//! Key and gamepad bindings, and reading them.
//!
//! Godot names buttons by place, so one set of bindings fits every pad: "A" is
//! the lowest of the four, which is a cross on a PlayStation controller.

use godot::classes::{
    Input, InputEvent, InputEventJoypadButton, InputEventJoypadMotion, InputEventKey, InputMap,
    ProjectSettings,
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
        names[usize::from(self == Self::PlayStation)]
    }
}

struct Binding {
    action: &'static str,
    keys: &'static [Key],
    button: Option<JoyButton>,
}

const fn bind(action: &'static str, keys: &'static [Key], button: Option<JoyButton>) -> Binding {
    Binding {
        action,
        keys,
        button,
    }
}

const BINDINGS: &[Binding] = &[
    bind("drive_throttle", &[Key::W, Key::UP], None),
    bind("drive_brake", &[Key::S, Key::DOWN], None),
    bind("drive_left", &[Key::A, Key::LEFT], None),
    bind("drive_right", &[Key::D, Key::RIGHT], None),
    bind("drive_handbrake", &[Key::SPACE], Some(JoyButton::A)),
    bind("drive_shift_up", &[Key::E], Some(JoyButton::RIGHT_SHOULDER)),
    bind(
        "drive_shift_down",
        &[Key::Q],
        Some(JoyButton::LEFT_SHOULDER),
    ),
    bind("drive_shift_mode", &[Key::M], Some(JoyButton::X)),
    bind("drive_camera", &[Key::C], Some(JoyButton::Y)),
    bind("drive_look_back", &[Key::B], Some(JoyButton::RIGHT_STICK)),
    bind("drive_lights", &[Key::L], Some(JoyButton::B)),
    bind("drive_horn", &[Key::H], Some(JoyButton::LEFT_STICK)),
    bind("drive_reset", &[Key::R], Some(JoyButton::BACK)),
    bind("world_weather", &[Key::V], Some(JoyButton::DPAD_LEFT)),
    bind("world_later", &[Key::T], Some(JoyButton::DPAD_RIGHT)),
    bind("graphics_quality", &[Key::F4], Some(JoyButton::DPAD_DOWN)),
    bind("show_help", &[Key::F1], Some(JoyButton::START)),
];
const PEDAL_AXES: &[(&str, JoyAxis)] = &[
    ("drive_throttle", JoyAxis::TRIGGER_RIGHT),
    ("drive_brake", JoyAxis::TRIGGER_LEFT),
];

/// Lines of the help: what it does, the keys, and the button's action.
const HELP: &[(&str, &str, &str)] = &[
    ("gas, rem", "W, S", "pedals"),
    ("setir", "A, D", "stick"),
    ("rem tangan", "Spasi", "drive_handbrake"),
    ("gigi turun", "Q", "drive_shift_down"),
    ("gigi naik", "E", "drive_shift_up"),
    ("otomatis atau manual", "M", "drive_shift_mode"),
    ("kamera", "C", "drive_camera"),
    ("menoleh", "B: ke belakang", "look"),
    ("lampu: otomatis, nyala, mati", "L", "drive_lights"),
    ("klakson", "H", "drive_horn"),
    ("kembali ke jalan", "R", "drive_reset"),
    ("ganti cuaca", "V", "world_weather"),
    ("maju satu jam", "T", "world_later"),
    ("kualitas grafis", "F4", "graphics_quality"),
    ("bantuan", "F1", "show_help"),
];

pub fn help(device: Device) -> String {
    let pedals = ["RT, LT", "R2, L2"][usize::from(device == Device::PlayStation)];
    let mut out = String::new();
    for &(what, keys, action) in HELP {
        let touch = match action {
            _ if device == Device::Keyboard => keys,
            "pedals" => pedals,
            "stick" => "Stik kiri",
            "look" => "Stik kanan",
            _ => BINDINGS
                .iter()
                .find(|b| b.action == action)
                .and_then(|b| b.button)
                .map_or("", |b| device.button(b)),
        };
        out += &format!("{touch}  {what}\n");
    }
    out + "Otomatis: berhenti dulu, lalu gigi turun untuk mundur dan gigi naik untuk maju."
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
}

impl Inputs {
    pub fn new() -> Self {
        let mut map = InputMap::singleton();
        for b in BINDINGS {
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
        if event.clone().try_cast::<InputEventKey>().is_ok() {
            self.device = Device::Keyboard;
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
        self.input.is_action_pressed(action)
    }

    pub fn pressed(&self, action: &str) -> bool {
        self.input.is_action_just_pressed(action)
    }

    /// Call once per drawn frame: a press is seen in one frame, but that frame
    /// may hold no physics step, or several.
    pub fn collect(&mut self) {
        self.shift_up |= self.pressed("drive_shift_up");
        self.shift_down |= self.pressed("drive_shift_down");
    }

    /// For one physics step. Gear changes are handed out once.
    pub fn read(&mut self) -> DriverInput {
        let strength = |action: &str| self.input.get_action_strength(action);
        let keys = strength("drive_right") - strength("drive_left");
        let axis = self.input.get_joy_axis(self.pad, JoyAxis::LEFT_X);
        let stick = past_deadzone(axis);
        let steering = if self.wheel {
            Steering::Wheel(axis)
        } else if keys != 0.0 || stick == 0.0 {
            Steering::Keys(keys)
        } else {
            Steering::Stick(stick)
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
        let mut used = Vec::new();
        for b in BINDINGS {
            let pedal = PEDAL_AXES.iter().any(|p| p.0 == b.action);
            let steering = matches!(b.action, "drive_left" | "drive_right");
            assert!(b.button.is_some() || pedal || steering, "{}", b.action);
            if let Some(button) = b.button {
                assert!(!used.contains(&button), "{button:?} is used twice");
                assert_ne!(Device::Xbox.button(button), "?");
                used.push(button);
            }
        }
    }

    #[test]
    fn help_names_the_right_buttons() {
        assert!(help(Device::Keyboard).contains("Spasi  rem tangan"));
        assert!(help(Device::Xbox).contains("RB  gigi naik"));
        assert!(help(Device::PlayStation).contains("✕  rem tangan"));
        assert!(help(Device::PlayStation).contains("R2, L2  gas, rem"));
    }

    #[test]
    fn stick_starts_gently_and_reaches_the_end() {
        assert_eq!(past_deadzone(0.09), 0.0);
        assert!(past_deadzone(0.11) < 0.02);
        assert_eq!(past_deadzone(-1.0), -1.0);
    }
}
