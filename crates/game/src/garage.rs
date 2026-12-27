//! Choosing a vehicle and changing its looks: the list of choices, the turning camera and
//! the file that remembers them.

use crate::custom::{Look, OWN_HORN, PRESETS, SLOTS, Slot};
use crate::drive_world::Drive;
use crate::driver::{self, PEOPLE};
use crate::interlude::Shot;
use crate::lang::tr;
use crate::machine::Params;
use crate::own_horn::{self, OwnHorn};
use crate::plate::{self, Editor};
use crate::vehicles::{self, VEHICLES};
use geo::WorldPos;
use godot::classes::FileAccess;
use godot::classes::file_access::ModeFlags;
use godot::prelude::*;
use std::f32::consts::{PI, TAU};

/// Rows before the first slot.
const VEHICLE: usize = 0;
const DRIVER: usize = 1;
const PRESET: usize = 2;
const FIRST_SLOT: usize = 3;
const PLATE: usize = FIRST_SLOT + SLOTS.len();
const RANDOM: usize = PLATE + 1;
const DONE: usize = RANDOM + 1;
const ROWS: usize = DONE + 1;

/// Camera above the car at first, and above the eyes of the driver, metres.
const HEIGHT: f32 = 1.1;
const OVER_FACE: f32 = 0.10;
/// From the driver to the camera that looks at them, metres.
const FACE: f32 = 1.9;
/// Where that camera starts: at the window, a little ahead, radians.
const BESIDE_FACE: f32 = 1.32;

/// Whether a row can change anything on this vehicle.
fn fits(row: usize, params: &Params, id: &str) -> bool {
    let slot = row.checked_sub(FIRST_SLOT).and_then(|i| SLOTS.get(i));
    if slot.is_some_and(|s| s.0 == Slot::Tailgate) {
        return vehicles::has_pictures(id);
    }
    if row == DRIVER {
        // A motorcycle has its own rider.
        return !params.is_bike();
    }
    !params.is_bike()
        || slot.is_none_or(|(slot, ..)| {
            matches!(
                slot,
                Slot::Paint
                    | Slot::Accent
                    | Slot::Finish
                    | Slot::Pattern
                    | Slot::Rims
                    | Slot::Pipes
                    | Slot::Glow
                    | Slot::Horn
            )
        })
}

pub struct Garage {
    row: usize,
    /// Place of the driver in `PEOPLE`.
    driver: usize,
    /// How far the camera went to the driver, from 0 to 1.
    near: f32,
    preset: usize,
    dice: u64,
    turn: f32,
    height: f32,
    /// The number plate while it is written.
    writing: Option<Editor>,
    /// Seconds the horn may still sound, to try it.
    pub honk: f32,
}

/// The ready-made look that this one is.
fn preset_of(look: &Look, air_horns: bool) -> Option<usize> {
    PRESETS
        .iter()
        .position(|p| Look::preset(p.0).map(|l| l.with_air_horns(air_horns)) == Some(*look))
}

impl Garage {
    pub fn new(look: &Look, air_horns: bool) -> Self {
        Self {
            row: VEHICLE,
            driver: driver::saved_choice(),
            near: 0.0,
            preset: preset_of(look, air_horns).unwrap_or(0),
            dice: 1,
            turn: 0.6,
            height: HEIGHT,
            writing: None,
            honk: 0.0,
        }
    }

    /// Starts at the row of the driver.
    pub fn show_driver(&mut self) {
        (self.row, self.near, self.turn) = (DRIVER, 1.0, BESIDE_FACE);
    }

    fn preset_look(&self, air_horns: bool) -> Look {
        Look::preset(PRESETS[self.preset].0)
            .unwrap_or_else(Look::stock)
            .with_air_horns(air_horns)
    }

    /// Camera on a circle around the car, which stands beside the list, or
    /// around the `face` of the driver while that is chosen.
    pub fn shot(&self, car: WorldPos, face: WorldPos, heading: f32, size: [f32; 3]) -> Shot {
        let share = self.near * self.near * (3.0 - 2.0 * self.near);
        let mix = |a: f32, b: f32| a + (b - a) * share;
        let middle = |a: f64, b: f64| a + (b - a) * f64::from(share);
        let away = heading + self.turn;
        let distance =
            (4.1 + size[2] / 2.0).min(1.7 + size[2] * 1.1) + (size[1] - 1.9).max(0.0) * 1.2;
        let over = mix(self.height, OVER_FACE + (self.height - HEIGHT) * 0.4);
        let pitch = mix(
            -((self.height - 0.25) / distance).atan(),
            -((over + 0.10) / FACE).atan(),
        );
        let distance = mix(distance, FACE);
        let eye = WorldPos::new(
            middle(car.east, face.east) + f64::from(away.sin() * distance),
            middle(car.north, face.north) + f64::from(away.cos() * distance),
            middle(car.up, face.up) + f64::from(over),
        );
        Shot {
            eye,
            yaw: away + TAU / 2.0 - 0.27,
            pitch,
            fov: mix(52.0, 40.0),
        }
    }

    /// Lines for the HUD and the chosen one.
    pub fn rows(
        &self,
        id: &str,
        params: &Params,
        look: &Look,
        plate: &str,
        own_horn: OwnHorn,
    ) -> (Vec<String>, usize) {
        let pair = |title, value| format!("{}:  ‹ {} ›", tr(title), tr(value));
        let car = format!("{}:  ‹ {} ›", tr("Kendaraan"), params.title());
        let mut rows = vec![
            car,
            pair("Sopir", PEOPLE[self.driver].1),
            pair(
                "Paket jadi",
                preset_of(look, params.air_horns()).map_or("Racikan sendiri", |i| PRESETS[i].0),
            ),
        ];
        rows.extend(
            SLOTS
                .iter()
                .map(|(slot, title, _)| match look.option(*slot) {
                    OWN_HORN => format!("{}:  ‹ {} ›", tr(title), own_horn.describe()),
                    option => pair(title, option),
                }),
        );
        let number = self.writing.as_ref().map(Editor::shown);
        let number = number.as_deref().unwrap_or(plate);
        rows.push(format!("{}:  ‹ {number} ›", tr("Nomor plat")));
        rows.push(tr("Acak semuanya").into());
        rows.push(tr("Selesai, siap jalan").into());
        let shown = |row: &usize| fits(*row, params, id);
        let selected = (0..self.row).filter(shown).count();
        let rows = rows.into_iter().enumerate();
        (
            rows.filter(|(i, _)| shown(i)).map(|(_, r)| r).collect(),
            selected,
        )
    }

    /// Colour beside each line; transparent where the choice is no colour.
    pub fn swatches(&self, id: &str, params: &Params, look: &Look) -> PackedColorArray {
        let none = Color::from_rgba(0.0, 0.0, 0.0, 0.0);
        let mut colors = vec![none; ROWS];
        for (i, (slot, ..)) in SLOTS.iter().enumerate() {
            if matches!(slot, Slot::Paint | Slot::Accent | Slot::Rims) {
                let [r, g, b] = look.color(*slot);
                colors[FIRST_SLOT + i] = Color::from_rgb(r, g, b).linear_to_srgb();
            }
        }
        let colors = colors.into_iter().enumerate();
        colors
            .filter(|(i, _)| fits(*i, params, id))
            .map(|(_, c)| c)
            .collect()
    }
}

/// Before the number in the file of a look.
const PLATE_LINE: &str = "Nomor plat = ";

fn look_file(id: &str) -> String {
    format!("user://{id}.txt")
}

/// The look this vehicle got last time.
pub fn saved_look(id: &str) -> Option<Look> {
    let path = look_file(id);
    if !FileAccess::file_exists(&path) {
        return None;
    }
    Some(Look::from_text(
        &FileAccess::get_file_as_string(&path).to_string(),
    ))
}

/// The number this vehicle got last time.
pub fn saved_plate(id: &str) -> Option<String> {
    let path = look_file(id);
    if !FileAccess::file_exists(&path) {
        return None;
    }
    let text = FileAccess::get_file_as_string(&path).to_string();
    let number = text.lines().find_map(|l| l.strip_prefix(PLATE_LINE))?;
    Some(plate::clean(number))
}

fn save_look(id: &str, look: Look, number: &str) {
    if let Some(mut file) = FileAccess::open(&look_file(id), ModeFlags::WRITE) {
        file.store_string(&format!("{}{PLATE_LINE}{number}\n", look.to_text()));
    }
}

impl Drive {
    pub fn use_garage(&mut self, dt: f32) {
        let Some(mut g) = self.outing.garage.take() else {
            return;
        };
        g.honk -= dt;
        let [right, up] = self.inputs.look_around_car(dt);
        let (near, slow) = if g.row == DRIVER {
            (1.0, 0.0)
        } else {
            (0.0, 0.10)
        };
        g.near += (near - g.near).clamp(-dt / 0.6, dt / 0.6);
        if g.row == DRIVER && g.near < 1.0 {
            // Around to the driver's side on the way there.
            let share = (dt * 6.0).min(1.0);
            let left = (BESIDE_FACE - g.turn + PI).rem_euclid(TAU) - PI;
            g.turn += left * share;
            g.height += (HEIGHT - g.height) * share;
        }
        g.turn = (g.turn - right + slow * dt).rem_euclid(TAU);
        g.height = (g.height + up).clamp(0.0, 3.2);

        if self.inputs.is_typing() {
            let strokes = self.inputs.strokes();
            if let Some(editor) = &mut g.writing {
                if let Some(done) = strokes.into_iter().find_map(|s| editor.stroke(s)) {
                    g.writing = None;
                    if let Some(number) = done {
                        self.car.set_plate(number);
                    }
                }
            } else {
                self.inputs.stop_typing();
            }
            self.outing.garage = Some(g);
            return;
        }
        let pressed = |action: &str| self.inputs.pressed(action);
        for (action, step) in [("menu_up", ROWS - 1), ("menu_down", 1)] {
            if pressed(action) {
                g.row = (g.row + step) % ROWS;
                while !fits(g.row, &self.car.params, self.car.id) {
                    g.row = (g.row + step) % ROWS;
                }
            }
        }
        let by = isize::from(pressed("menu_right")) - isize::from(pressed("menu_left"));
        let ok = pressed("menu_ok");
        let mut leave = pressed("menu_back");
        if g.row == VEHICLE && (by != 0 || ok) {
            let at = VEHICLES.iter().position(|id| *id == self.car.id);
            let next = at.unwrap_or(0) as isize + if ok { 1 } else { by };
            save_look(self.car.id, self.car.look, &self.car.plate);
            self.change_car(VEHICLES[next.rem_euclid(VEHICLES.len() as isize) as usize]);
            g.preset = preset_of(&self.car.look, self.car.params.air_horns()).unwrap_or(0);
        }
        if g.row == DRIVER && (by != 0 || ok) {
            let next = g.driver as isize + if ok { 1 } else { by };
            g.driver = next.rem_euclid(PEOPLE.len() as isize) as usize;
            driver::save_choice(g.driver);
            self.car.set_driver(g.driver);
        }
        let mut look = self.car.look;
        let air_horns = self.car.params.air_horns();
        match g.row {
            PRESET if by != 0 => {
                let count = PRESETS.len() as isize;
                g.preset = (g.preset as isize + by).rem_euclid(count) as usize;
                look = g.preset_look(air_horns);
            }
            PRESET if ok => look = g.preset_look(air_horns),
            RANDOM if ok || by != 0 => {
                g.dice = g
                    .dice
                    .wrapping_add(1 + (self.atmosphere.hour * 3.6e6) as u64);
                look = Look::random(g.dice);
            }
            PLATE if ok || by != 0 => {
                g.writing = Some(Editor::new(&self.car.plate));
                self.inputs.start_typing();
            }
            DONE => leave |= ok,
            row if ok
                && SLOTS
                    .get(row.wrapping_sub(FIRST_SLOT))
                    .is_some_and(|s| s.0 == Slot::Horn)
                && look.option(Slot::Horn) == OWN_HORN =>
            {
                own_horn::show_folder();
            }
            row if (FIRST_SLOT..PLATE).contains(&row) => {
                let by = if ok { 1 } else { by };
                look.step(row - FIRST_SLOT, by);
                if by != 0 && SLOTS[row - FIRST_SLOT].0 == Slot::Horn {
                    g.honk = 0.8;
                }
            }
            _ => {}
        }
        if look != self.car.look {
            self.car.set_look(look);
        }
        if leave {
            save_look(self.car.id, look, &self.car.plate);
            vehicles::save_choice(self.car.id);
            self.inputs.walk(false);
            self.camera.snap(self.car.pose().orientation);
        } else {
            self.outing.garage = Some(g);
        }
    }
}
