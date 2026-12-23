//! Changing the looks of the car: the list of choices, the turning camera and
//! the file that remembers them.

use crate::custom::{Look, PRESETS, SLOTS, Slot};
use crate::drive_world::Drive;
use crate::interlude::Shot;
use crate::lang::tr;
use geo::WorldPos;
use godot::classes::FileAccess;
use godot::classes::file_access::ModeFlags;
use godot::prelude::*;
use std::f32::consts::TAU;

const FILE: &str = "user://raizan.txt";
/// Rows before the first slot.
const PRESET: usize = 0;
const FIRST_SLOT: usize = 1;
const RANDOM: usize = FIRST_SLOT + SLOTS.len();
const DONE: usize = RANDOM + 1;
const ROWS: usize = DONE + 1;

pub struct Garage {
    row: usize,
    preset: usize,
    dice: u64,
    turn: f32,
    height: f32,
    /// Seconds the horn may still sound, to try it.
    pub honk: f32,
}

/// The ready-made look that this one is.
fn preset_of(look: &Look) -> Option<usize> {
    PRESETS
        .iter()
        .position(|p| Look::preset(p.0).as_ref() == Some(look))
}

impl Garage {
    pub fn new(look: &Look) -> Self {
        Self {
            row: PRESET,
            preset: preset_of(look).unwrap_or(0),
            dice: 1,
            turn: 0.6,
            height: 1.1,
            honk: 0.0,
        }
    }

    fn preset_look(&self) -> Look {
        Look::preset(PRESETS[self.preset].0).unwrap_or_else(Look::stock)
    }

    /// Camera on a circle around the car, which stands beside the list.
    pub fn shot(&self, car: WorldPos, heading: f32) -> Shot {
        let away = heading + self.turn;
        let distance = 6.4;
        let eye = WorldPos::new(
            car.east + f64::from(away.sin() * distance),
            car.north + f64::from(away.cos() * distance),
            car.up + f64::from(self.height),
        );
        Shot {
            eye,
            yaw: away + TAU / 2.0 - 0.27,
            pitch: -((self.height - 0.25) / distance).atan(),
            fov: 52.0,
        }
    }

    /// Lines for the HUD and the chosen one.
    pub fn rows(&self, look: &Look) -> (Vec<String>, usize) {
        let pair = |title, value| format!("{}:  ‹ {} ›", tr(title), tr(value));
        let mut rows = vec![pair(
            "Paket jadi",
            preset_of(look).map_or("Racikan sendiri", |i| PRESETS[i].0),
        )];
        rows.extend(
            SLOTS
                .iter()
                .map(|(slot, title, _)| pair(title, look.option(*slot))),
        );
        rows.push(tr("Acak semuanya").into());
        rows.push(tr("Selesai, siap jalan").into());
        (rows, self.row)
    }

    /// Colour beside each line; transparent where the choice is no colour.
    pub fn swatches(&self, look: &Look) -> PackedColorArray {
        let none = Color::from_rgba(0.0, 0.0, 0.0, 0.0);
        let mut colors = vec![none; ROWS];
        for (i, (slot, ..)) in SLOTS.iter().enumerate() {
            if matches!(slot, Slot::Paint | Slot::Accent | Slot::Rims) {
                let [r, g, b] = look.color(*slot);
                colors[FIRST_SLOT + i] = Color::from_rgb(r, g, b).linear_to_srgb();
            }
        }
        colors.into_iter().collect()
    }
}

/// The look chosen last time.
pub fn saved_look() -> Option<Look> {
    if !FileAccess::file_exists(FILE) {
        return None;
    }
    Some(Look::from_text(
        &FileAccess::get_file_as_string(FILE).to_string(),
    ))
}

fn save(look: Look) {
    if let Some(mut file) = FileAccess::open(FILE, ModeFlags::WRITE) {
        file.store_string(&look.to_text());
    }
}

impl Drive {
    pub fn use_garage(&mut self, dt: f32) {
        let Some(mut g) = self.outing.garage.take() else {
            return;
        };
        g.honk -= dt;
        let [right, up] = self.inputs.look_around_car(dt);
        g.turn = (g.turn - right + 0.10 * dt).rem_euclid(TAU);
        g.height = (g.height + up).clamp(0.0, 3.2);

        let mut look = self.car.look;
        let pressed = |action: &str| self.inputs.pressed(action);
        if pressed("menu_up") {
            g.row = (g.row + ROWS - 1) % ROWS;
        }
        if pressed("menu_down") {
            g.row = (g.row + 1) % ROWS;
        }
        let by = isize::from(pressed("menu_right")) - isize::from(pressed("menu_left"));
        let ok = pressed("menu_ok");
        let mut leave = pressed("menu_back");
        match g.row {
            PRESET if by != 0 => {
                let count = PRESETS.len() as isize;
                g.preset = (g.preset as isize + by).rem_euclid(count) as usize;
                look = g.preset_look();
            }
            PRESET if ok => look = g.preset_look(),
            RANDOM if ok || by != 0 => {
                g.dice = g
                    .dice
                    .wrapping_add(1 + (self.atmosphere.hour * 3.6e6) as u64);
                look = Look::random(g.dice);
            }
            DONE => leave |= ok,
            row if (FIRST_SLOT..RANDOM).contains(&row) => {
                let by = if ok { 1 } else { by };
                look.step(row - FIRST_SLOT, by);
                if by != 0 && SLOTS[row - FIRST_SLOT].0 == Slot::Horn {
                    g.honk = 2.2;
                }
            }
            _ => {}
        }
        if look != self.car.look {
            self.car.set_look(look);
        }
        if leave {
            save(look);
            self.inputs.walk(false);
            self.camera.snap(self.car.pose().orientation);
        } else {
            self.outing.garage = Some(g);
        }
    }
}
