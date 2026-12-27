//! The number plate that the player writes in the garage: typing it, and its
//! picture.

use godot::classes::image::{Format, Interpolation};
use godot::classes::{Image, ImageTexture, Texture2D};
use godot::prelude::*;

/// As on `plate.webp`. LN is no Indonesian registration area.
pub const FACTORY: &str = "LN 2026 NUS";
/// Two letters, four digits, three letters and the gaps.
const LONGEST: usize = 11;

/// What a key or button does to the number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    Letter(char),
    Erase,
    Left,
    Right,
    Up,
    Down,
    Done,
    Cancel,
}

/// Letters and digits that a plate can have, in the order of `plate_letters.webp`.
const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

fn printable(c: char) -> Option<char> {
    let c = c.to_ascii_uppercase();
    (c == ' ' || LETTERS.contains(c)).then_some(c)
}

/// Only what a plate can show, with single gaps; the one of the factory if
/// nothing is left.
pub fn clean(text: &str) -> String {
    let text: String = text.chars().filter_map(printable).collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = text.chars().take(LONGEST).collect();
    if text.is_empty() {
        FACTORY.into()
    } else {
        text.trim_end().into()
    }
}

/// A number while it is being written.
pub struct Editor {
    text: Vec<char>,
    /// Letters before the mark.
    at: usize,
    /// The first letter replaces the old number.
    fresh: bool,
}

impl Editor {
    pub fn new(text: &str) -> Self {
        let text: Vec<char> = text.chars().collect();
        Self {
            at: text.len(),
            text,
            fresh: true,
        }
    }

    /// The number, once it is done; `None` inside if it stays as it was.
    pub fn stroke(&mut self, stroke: Stroke) -> Option<Option<String>> {
        let fresh = std::mem::replace(&mut self.fresh, false);
        match stroke {
            Stroke::Letter(c) => {
                if let Some(c) = printable(c) {
                    if fresh {
                        self.text.clear();
                        self.at = 0;
                    }
                    if self.text.len() < LONGEST {
                        self.text.insert(self.at, c);
                        self.at += 1;
                    }
                } else {
                    self.fresh = fresh;
                }
            }
            Stroke::Erase if self.at > 0 => {
                self.at -= 1;
                self.text.remove(self.at);
            }
            Stroke::Left => self.at = self.at.saturating_sub(1),
            Stroke::Right if self.at < self.text.len() => self.at += 1,
            // A pad has no letters to type: it goes on with a new one.
            Stroke::Right if self.text.len() < LONGEST => {
                self.text.push('A');
                self.at += 1;
            }
            Stroke::Up => self.turn(1),
            Stroke::Down => self.turn(-1),
            Stroke::Done => return Some(Some(clean(&self.text.iter().collect::<String>()))),
            Stroke::Cancel => return Some(None),
            Stroke::Erase | Stroke::Right => {}
        }
        None
    }

    /// Another letter before the mark; the gap comes after the last digit.
    fn turn(&mut self, by: isize) {
        let Some(c) = self.at.checked_sub(1).map(|i| &mut self.text[i]) else {
            return;
        };
        let count = LETTERS.len() + 1;
        let now = LETTERS.find(*c).unwrap_or(count - 1);
        let next = (now as isize + by).rem_euclid(count as isize) as usize;
        *c = LETTERS.chars().nth(next).unwrap_or(' ');
    }

    /// With a mark where the next letter goes.
    pub fn shown(&self) -> String {
        let (before, after) = self.text.split_at(self.at);
        before.iter().chain(&['|']).chain(after).collect()
    }
}

/// Painted by `tools/assets/make_car.py plate`: an empty plate, and below it
/// the letters in cells of [`CELL`] pixels, [`IN_A_ROW`] in a row.
const SHEET: &[u8] = include_bytes!("../assets/plate_letters.webp");
const SIZE: Vector2i = Vector2i::new(860, 270);
const CELL: i32 = 112;
const IN_A_ROW: i32 = 7;
/// Middle of the number, its largest width, and the gaps in it.
const MIDDLE: i32 = 112;
const WIDEST: i32 = 752;
const BETWEEN: i32 = 13;
const GAP: i32 = 38;

fn sheet() -> Option<Gd<Image>> {
    let mut sheet = Image::new_gd();
    let read = sheet.load_webp_from_buffer(&PackedByteArray::from(SHEET));
    if read != godot::global::Error::OK {
        return None;
    }
    sheet.convert(Format::RGBA8);
    Some(sheet)
}

fn empty(wide: i32, high: i32) -> Option<Gd<Image>> {
    Image::create_empty(wide, high, false, Format::RGBA8)
}

/// The number in black on a transparent strip, as wide as it needs to be.
fn line(sheet: &Gd<Image>, text: &str) -> Option<Gd<Image>> {
    let mut strip = empty((CELL + BETWEEN) * text.len() as i32, CELL)?;
    let mut x = 0;
    for c in text.chars() {
        let Some(i) = LETTERS.find(c) else {
            x += GAP;
            continue;
        };
        let i = i as i32;
        let corner = Vector2i::new(i % IN_A_ROW, i / IN_A_ROW) * CELL + Vector2i::new(0, SIZE.y);
        let cell = sheet.get_region(Rect2i::new(corner, Vector2i::splat(CELL)))?;
        let ink = cell.get_used_rect();
        let part = Rect2i::new(
            Vector2i::new(ink.position.x, 0),
            Vector2i::new(ink.size.x, CELL),
        );
        strip.blit_rect(&cell, part, Vector2i::new(x, 0));
        x += ink.size.x + BETWEEN;
    }
    strip.get_region(Rect2i::new(
        Vector2i::ZERO,
        Vector2i::new((x - BETWEEN).max(1), CELL),
    ))
}

/// What is printed on the plate with this number.
pub fn picture(text: &str) -> Option<Gd<Texture2D>> {
    if text == FACTORY {
        return crate::car_model::plate_of_the_factory();
    }
    let sheet = sheet()?;
    let mut plate = sheet.get_region(Rect2i::new(Vector2i::ZERO, SIZE))?;
    let mut number = line(&sheet, text)?;
    if number.get_width() > WIDEST {
        number
            .resize_ex(WIDEST, CELL)
            .interpolation(Interpolation::LANCZOS)
            .done();
    }
    let size = number.get_size();
    let corner = Vector2i::new((SIZE.x - size.x) / 2, MIDDLE - CELL / 2);
    plate.blend_rect(&number, Rect2i::new(Vector2i::ZERO, size), corner);
    plate.generate_mipmaps();
    ImageTexture::create_from_image(&plate).map(Gd::upcast)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(from: &str, strokes: &[Stroke]) -> Editor {
        let mut e = Editor::new(from);
        for s in strokes {
            assert_eq!(e.stroke(*s), None);
        }
        e
    }

    #[test]
    fn typing_replaces_the_old_number() {
        let typed: Vec<Stroke> = "b 1234 xyz".chars().map(Stroke::Letter).collect();
        let mut e = write(FACTORY, &typed);
        assert_eq!(e.shown(), "B 1234 XYZ|");
        assert_eq!(e.stroke(Stroke::Done), Some(Some("B 1234 XYZ".into())));
    }

    #[test]
    fn a_mistake_in_the_middle_can_be_mended() {
        let e = write(
            "BK 12 AB",
            &[
                Stroke::Left,
                Stroke::Left,
                Stroke::Left,
                Stroke::Erase,
                Stroke::Letter('9'),
            ],
        );
        assert_eq!(e.shown(), "BK 19| AB");
    }

    #[test]
    fn a_pad_turns_letters_and_adds_new_ones() {
        let mut e = write(
            "B 9",
            &[Stroke::Up, Stroke::Up, Stroke::Right, Stroke::Down],
        );
        // After 9 comes the gap, then A; before A the gap again.
        assert_eq!(e.shown(), "B A |");
        assert_eq!(e.stroke(Stroke::Done), Some(Some("B A".into())));
    }

    #[test]
    fn only_what_fits_on_a_plate_is_kept() {
        assert_eq!(clean("  ad-1  2€ xy\n"), "AD1 2 XY");
        assert_eq!(clean("ABCDEFGHIJKLMN"), "ABCDEFGHIJK");
        assert_eq!(clean(" ?! "), FACTORY);
        let long = [Stroke::Letter('A'); 20];
        assert_eq!(write(FACTORY, &long).text.len(), LONGEST);
        assert_eq!(Editor::new("B 1").stroke(Stroke::Cancel), Some(None));
    }
}
