//! Key and gamepad bindings, and reading them.

use godot::classes::{
    Input, InputEvent, InputEventJoypadButton, InputEventJoypadMotion, InputEventKey, InputMap,
    ProjectSettings,
};
use godot::global::{JoyAxis, JoyButton, Key};
use godot::prelude::*;
use vehicle_core::{DriverInput, Steering};

const PAD: i32 = 0;

struct Binding {
    action: &'static str,
    keys: &'static [Key],
    button: Option<JoyButton>,
}

const BINDINGS: &[Binding] = &[
    Binding {
        action: "drive_throttle",
        keys: &[Key::W, Key::UP],
        button: None,
    },
    Binding {
        action: "drive_brake",
        keys: &[Key::S, Key::DOWN],
        button: None,
    },
    Binding {
        action: "drive_left",
        keys: &[Key::A, Key::LEFT],
        button: None,
    },
    Binding {
        action: "drive_right",
        keys: &[Key::D, Key::RIGHT],
        button: None,
    },
    Binding {
        action: "drive_handbrake",
        keys: &[Key::SPACE],
        button: Some(JoyButton::A),
    },
    Binding {
        action: "drive_shift_up",
        keys: &[Key::E],
        button: Some(JoyButton::RIGHT_SHOULDER),
    },
    Binding {
        action: "drive_shift_down",
        keys: &[Key::Q],
        button: Some(JoyButton::LEFT_SHOULDER),
    },
    Binding {
        action: "drive_shift_mode",
        keys: &[Key::M],
        button: Some(JoyButton::X),
    },
    Binding {
        action: "drive_camera",
        keys: &[Key::C],
        button: Some(JoyButton::Y),
    },
    Binding {
        action: "drive_reset",
        keys: &[Key::R],
        button: Some(JoyButton::BACK),
    },
    Binding {
        action: "world_weather",
        keys: &[Key::V],
        button: None,
    },
    Binding {
        action: "world_later",
        keys: &[Key::T],
        button: None,
    },
    Binding {
        action: "graphics_quality",
        keys: &[Key::F4],
        button: None,
    },
];
const PEDAL_AXES: &[(&str, JoyAxis)] = &[
    ("drive_throttle", JoyAxis::TRIGGER_RIGHT),
    ("drive_brake", JoyAxis::TRIGGER_LEFT),
];

pub struct Inputs {
    input: Gd<Input>,
    /// Use the steering axis directly, for a wheel. Off until tested on one.
    wheel: bool,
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
                event.set_button_index(button);
                map.action_add_event(b.action, &event.upcast::<InputEvent>());
            }
        }
        for &(action, axis) in PEDAL_AXES {
            map.action_set_deadzone(action, 0.05);
            let mut event = InputEventJoypadMotion::new_gd();
            event.set_axis(axis);
            event.set_axis_value(1.0);
            map.action_add_event(action, &event.upcast::<InputEvent>());
        }
        let device = ProjectSettings::singleton()
            .get_setting_ex("lintas_nusa/input/steering_device")
            .default_value(&"auto".to_variant())
            .done();
        Self {
            input: Input::singleton(),
            wheel: device.to_string() == "wheel",
            shift_up: false,
            shift_down: false,
        }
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
        let stick = self.input.get_joy_axis(PAD, JoyAxis::LEFT_X);
        let steering = if self.wheel {
            Steering::Wheel(stick)
        } else if keys != 0.0 || stick.abs() < 0.08 {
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

    pub fn look(&self) -> f32 {
        let v = self.input.get_joy_axis(PAD, JoyAxis::RIGHT_X);
        if v.abs() < 0.12 { 0.0 } else { v }
    }
}
