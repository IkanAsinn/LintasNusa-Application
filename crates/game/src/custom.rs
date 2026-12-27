//! What can be changed about the car in the garage. No Godot here.

use vehicle_core::{Axle, GRAVITY, VehicleParams};

/// Name and sRGB colour.
pub const COLORS: [(&str, [f32; 3]); 20] = [
    ("Merah marun", [0.52, 0.055, 0.045]),
    ("Merah cabai", [0.80, 0.03, 0.03]),
    ("Putih mutiara", [0.90, 0.90, 0.88]),
    ("Hitam", [0.03, 0.03, 0.035]),
    ("Perak", [0.70, 0.71, 0.72]),
    ("Abu semen", [0.42, 0.44, 0.46]),
    ("Biru malam", [0.03, 0.07, 0.26]),
    ("Biru balap", [0.02, 0.24, 0.78]),
    ("Biru langit", [0.35, 0.72, 0.92]),
    ("Hijau hutan", [0.05, 0.22, 0.12]),
    ("Hijau stabilo", [0.55, 1.00, 0.05]),
    ("Tosca", [0.05, 0.66, 0.62]),
    ("Kuning kunyit", [0.95, 0.62, 0.02]),
    ("Kuning stabilo", [0.95, 1.00, 0.10]),
    ("Oranye", [0.95, 0.30, 0.02]),
    ("Cokelat kopi", [0.24, 0.13, 0.07]),
    ("Emas sultan", [0.86, 0.60, 0.16]),
    ("Ungu terong", [0.40, 0.07, 0.62]),
    ("Merah muda", [1.00, 0.36, 0.62]),
    ("Merah muda menyala", [1.00, 0.05, 0.50]),
];

const COLOR_NAMES: [&str; COLORS.len()] = {
    let mut names = [""; COLORS.len()];
    let mut i = 0;
    while i < names.len() {
        names[i] = COLORS[i].0;
        i += 1;
    }
    names
};

/// Something to choose. The order of the options is known to the shaders and to
/// `car_model.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Paint,
    Accent,
    Finish,
    Pattern,
    Rims,
    Stance,
    Camber,
    Wing,
    Pipes,
    Roof,
    Bumper,
    Ornament,
    Glow,
    Sticker,
    Horn,
    Tailgate,
}

/// Read from a file of the player, see `own_horn`.
pub const OWN_HORN: &str = "Klakson sendiri";

pub const SLOTS: [(Slot, &str, &[&str]); 16] = [
    (Slot::Paint, "Warna cat", &COLOR_NAMES),
    (Slot::Accent, "Warna kedua", &COLOR_NAMES),
    (
        Slot::Finish,
        "Lapisan",
        &["Metalik", "Kilap", "Doff", "Mutiara", "Bunglon", "Krom"],
    ),
    (
        Slot::Pattern,
        "Motif",
        &[
            "Polos",
            "Atap dua warna",
            "Garis balap",
            "Garis samping",
            "Cakaran drift",
            "Kotak finis",
            "Loreng",
            "Api",
            "Pelangi truk pantura",
        ],
    ),
    (Slot::Rims, "Warna velg", &COLOR_NAMES),
    (
        Slot::Stance,
        "Kaki-kaki",
        &["Standar", "Ceper", "Ceper habis", "Angkat"],
    ),
    (
        Slot::Camber,
        "Roda miring",
        &["Lurus", "Sedikit", "Miring", "Miring kebangetan"],
    ),
    (
        Slot::Wing,
        "Sayap",
        &["Tanpa", "Bibir atap", "GT", "Tiga tingkat"],
    ),
    (
        Slot::Pipes,
        "Knalpot",
        &["Standar", "Racing ganda", "Menjulang ke langit"],
    ),
    (
        Slot::Roof,
        "Atap",
        &["Kosong", "Boks mudik", "Lampu tembak", "Toa keliling"],
    ),
    (
        Slot::Bumper,
        "Bemper",
        &["Standar", "Bibir depan", "Tanduk besi"],
    ),
    (
        Slot::Ornament,
        "Hiasan",
        &["Kosong", "Telinga kucing", "Tanduk kerbau", "Kunci putar"],
    ),
    (
        Slot::Glow,
        "Lampu kolong",
        &[
            "Mati",
            "Putih",
            "Biru",
            "Ungu",
            "Merah muda",
            "Hijau",
            "Disko",
        ],
    ),
    (
        Slot::Sticker,
        "Stiker kaca",
        &[
            "Kosong",
            "RAIZAN SPORT",
            "TOUGE SPIRIT",
            "DRIFT TAXI",
            "DOA IBU",
            "UTAMAKAN SELAMAT",
            "PULANG MALU, TAK PULANG RINDU",
            "CICILAN KE-3",
            "JANGAN DIIKUTI, SAYA JUGA TERSESAT",
            "PELAN-PELAN, ADA MANTAN",
        ],
    ),
    (
        Slot::Horn,
        "Klakson",
        // In the order `synth` knows them.
        &[
            "Standar",
            "Telolet",
            "Kapal feri",
            "Bebek",
            "Telolet tiga nada",
            "Telolet putus-putus",
            "Telolet cepat",
            "Telolet panjang",
            "Telolet joget",
            OWN_HORN,
        ],
    ),
    (
        Slot::Tailgate,
        "Lukisan bak",
        // In the order of [`TAILGATES`], after the one the truck came with.
        &[
            "Bawaan",
            "Kucing bos",
            "Jago subuh",
            "Astronot mudik",
            "Lele terbang",
            "Kerbau naik motor",
            "Mantan terindah",
        ],
    ),
];

/// Files in `assets/cars/tailgates`, each in two shapes.
pub const TAILGATES: [&str; 6] = ["kucing", "jago", "astronot", "lele", "kerbau", "mantan"];

/// Chosen option of every slot, in the order of [`SLOTS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look([u8; SLOTS.len()]);

/// Name and choices; what is not named stays as built.
type Preset = (&'static str, &'static [(Slot, &'static str)]);

pub const PRESETS: [Preset; 10] = [
    ("Pabrikan", &[]),
    (
        "Touge malam",
        &[
            (Slot::Paint, "Biru malam"),
            (Slot::Finish, "Mutiara"),
            (Slot::Accent, "Biru balap"),
            (Slot::Rims, "Emas sultan"),
            (Slot::Stance, "Ceper"),
            (Slot::Camber, "Sedikit"),
            (Slot::Wing, "GT"),
            (Slot::Pipes, "Racing ganda"),
            (Slot::Bumper, "Bibir depan"),
            (Slot::Sticker, "TOUGE SPIRIT"),
        ],
    ),
    (
        "Drift taxi",
        &[
            (Slot::Paint, "Putih mutiara"),
            (Slot::Finish, "Kilap"),
            (Slot::Accent, "Merah muda menyala"),
            (Slot::Pattern, "Cakaran drift"),
            (Slot::Rims, "Merah muda"),
            (Slot::Stance, "Ceper"),
            (Slot::Camber, "Miring"),
            (Slot::Wing, "GT"),
            (Slot::Pipes, "Racing ganda"),
            (Slot::Bumper, "Bibir depan"),
            (Slot::Glow, "Ungu"),
            (Slot::Sticker, "DRIFT TAXI"),
        ],
    ),
    (
        "Hitam doff",
        &[
            (Slot::Paint, "Hitam"),
            (Slot::Finish, "Doff"),
            (Slot::Accent, "Abu semen"),
            (Slot::Pattern, "Garis balap"),
            (Slot::Rims, "Hitam"),
            (Slot::Wing, "Bibir atap"),
            (Slot::Pipes, "Racing ganda"),
        ],
    ),
    (
        "Penjelajah",
        &[
            (Slot::Paint, "Hijau hutan"),
            (Slot::Finish, "Doff"),
            (Slot::Accent, "Cokelat kopi"),
            (Slot::Pattern, "Loreng"),
            (Slot::Rims, "Hitam"),
            (Slot::Stance, "Angkat"),
            (Slot::Roof, "Lampu tembak"),
            (Slot::Bumper, "Tanduk besi"),
        ],
    ),
    (
        "Mudik Lebaran",
        &[
            (Slot::Paint, "Perak"),
            (Slot::Rims, "Perak"),
            (Slot::Roof, "Boks mudik"),
            (Slot::Sticker, "DOA IBU"),
            (Slot::Horn, "Telolet"),
        ],
    ),
    (
        "Geng langit",
        &[
            (Slot::Paint, "Ungu terong"),
            (Slot::Finish, "Kilap"),
            (Slot::Accent, "Kuning kunyit"),
            (Slot::Pattern, "Api"),
            (Slot::Rims, "Emas sultan"),
            (Slot::Stance, "Ceper habis"),
            (Slot::Camber, "Miring kebangetan"),
            (Slot::Wing, "Tiga tingkat"),
            (Slot::Pipes, "Menjulang ke langit"),
            (Slot::Bumper, "Bibir depan"),
            (Slot::Glow, "Ungu"),
        ],
    ),
    (
        "Truk pantura",
        &[
            (Slot::Paint, "Biru langit"),
            (Slot::Finish, "Kilap"),
            (Slot::Accent, "Kuning kunyit"),
            (Slot::Pattern, "Pelangi truk pantura"),
            (Slot::Rims, "Merah cabai"),
            (Slot::Roof, "Toa keliling"),
            (Slot::Bumper, "Tanduk besi"),
            (Slot::Ornament, "Tanduk kerbau"),
            (Slot::Glow, "Disko"),
            (Slot::Sticker, "PULANG MALU, TAK PULANG RINDU"),
            (Slot::Horn, "Telolet"),
            (Slot::Tailgate, "Kerbau naik motor"),
        ],
    ),
    (
        "Sultan",
        &[
            (Slot::Paint, "Emas sultan"),
            (Slot::Finish, "Krom"),
            (Slot::Rims, "Emas sultan"),
            (Slot::Stance, "Ceper"),
            (Slot::Wing, "Bibir atap"),
            (Slot::Glow, "Putih"),
            (Slot::Sticker, "CICILAN KE-3"),
            (Slot::Horn, "Kapal feri"),
        ],
    ),
    (
        "Norak maksimal",
        &[
            (Slot::Paint, "Hijau stabilo"),
            (Slot::Finish, "Bunglon"),
            (Slot::Accent, "Merah muda menyala"),
            (Slot::Pattern, "Cakaran drift"),
            (Slot::Rims, "Oranye"),
            (Slot::Stance, "Ceper habis"),
            (Slot::Camber, "Miring kebangetan"),
            (Slot::Wing, "Tiga tingkat"),
            (Slot::Pipes, "Menjulang ke langit"),
            (Slot::Roof, "Toa keliling"),
            (Slot::Bumper, "Bibir depan"),
            (Slot::Ornament, "Kunci putar"),
            (Slot::Glow, "Disko"),
            (Slot::Sticker, "JANGAN DIIKUTI, SAYA JUGA TERSESAT"),
            (Slot::Horn, "Bebek"),
        ],
    ),
];

impl Look {
    /// As it leaves the factory.
    pub fn stock() -> Self {
        let mut look = Self::default();
        look.choose(Slot::Rims, "Perak");
        look.choose(Slot::Accent, "Hitam");
        look
    }

    /// Where there are air horns, they play a tune unless somebody asks for the
    /// plain sound.
    pub fn with_air_horns(mut self, air_horns: bool) -> Self {
        if air_horns && self.get(Slot::Horn) == 0 {
            self.choose(Slot::Horn, "Telolet tiga nada");
        }
        self
    }

    pub fn preset(name: &str) -> Option<Self> {
        let (_, choices) = PRESETS.iter().find(|p| p.0 == name)?;
        let mut look = Self::stock();
        for (slot, option) in *choices {
            look.choose(*slot, option);
        }
        Some(look)
    }

    /// For `--look=PRESET` or `--look=PRESET,Warna_cat=Hitam,Knalpot=Standar`,
    /// with _ for spaces.
    pub fn asked(text: &str) -> Option<Self> {
        let text = text.replace('_', " ");
        let mut parts = text.split(',');
        let mut look = Self::preset(parts.next()?)?;
        for (title, option) in parts.filter_map(|p| p.split_once('=')) {
            let slot = SLOTS.iter().find(|s| s.1 == title)?.0;
            look.choose(slot, option).then_some(())?;
        }
        Some(look)
    }

    pub fn get(&self, slot: Slot) -> usize {
        usize::from(self.0[slot as usize])
    }

    pub fn option(&self, slot: Slot) -> &'static str {
        SLOTS[slot as usize].2[self.get(slot)]
    }

    pub fn color(&self, slot: Slot) -> [f32; 3] {
        COLORS[self.get(slot) % COLORS.len()].1
    }

    /// Steps through the options, around the ends.
    pub fn step(&mut self, slot: usize, by: isize) {
        let count = SLOTS[slot].2.len() as isize;
        self.0[slot] = (isize::from(self.0[slot]) + by).rem_euclid(count) as u8;
    }

    /// False if there is no such option.
    pub fn choose(&mut self, slot: Slot, option: &str) -> bool {
        let found = SLOTS[slot as usize].2.iter().position(|o| *o == option);
        if let Some(i) = found {
            self.0[slot as usize] = i as u8;
        }
        found.is_some()
    }

    /// Anything goes.
    pub fn random(mut seed: u64) -> Self {
        let mut look = Self::default();
        for (value, (_, _, options)) in look.0.iter_mut().zip(SLOTS) {
            seed = seed
                .wrapping_mul(0x5851_F42D_4C95_7F2D)
                .wrapping_add(0x1405_7B7E_F767_814F);
            *value = ((seed >> 40) % options.len() as u64) as u8;
        }
        look
    }

    /// One line per slot, by name, so that new options do not shift old ones.
    pub fn to_text(self) -> String {
        SLOTS
            .iter()
            .map(|(slot, title, _)| format!("{title} = {}\n", self.option(*slot)))
            .collect()
    }

    /// What is unknown stays as built.
    pub fn from_text(text: &str) -> Self {
        let mut look = Self::stock();
        for line in text.lines() {
            if let Some((title, option)) = line.split_once(" = ")
                && let Some((slot, ..)) = SLOTS.iter().find(|s| s.1 == title)
            {
                look.choose(*slot, option.trim());
            }
        }
        look
    }

    /// Lean of the wheels in radians, tops inwards.
    pub fn camber(&self) -> f32 {
        [0.0f32, 2.0, 6.0, 13.0][self.get(Slot::Camber)].to_radians()
    }

    /// The car with these springs. A lower car is a stiffer one, or it would
    /// touch down all the time.
    pub fn tuned(&self, stock: &VehicleParams) -> VehicleParams {
        let (lower, stiffer) =
            [(0.0, 1.0), (0.04, 1.25), (0.09, 2.0), (-0.06, 1.0)][self.get(Slot::Stance)];
        let mut p = stock.clone();
        let g = &stock.geometry;
        let load = stock.body.mass_kg * GRAVITY / 2.0 / g.wheelbase();
        // How far a softer spring sinks under the weight, on average.
        let sink = |axle: &Axle, arm: f32| load * arm / axle.spring;
        let sunk = (sink(&stock.suspension.front, g.rear_axle_m)
            + sink(&stock.suspension.rear, g.front_axle_m))
            / 2.0;
        p.suspension.travel_m -= lower + sunk * (1.0 - 1.0 / stiffer);
        for axle in [&mut p.suspension.front, &mut p.suspension.rear] {
            axle.spring *= stiffer;
            axle.bump *= stiffer.sqrt();
            axle.rebound *= stiffer.sqrt();
        }
        // Leaning tyres stand on their edges.
        p.tires.grip *= [1.0, 1.0, 0.97, 0.88][self.get(Slot::Camber)];
        p
    }

    /// Louder and deeper than from the factory, from 0 to 1.
    pub fn loudness(&self) -> f32 {
        [0.0, 0.5, 1.0][self.get(Slot::Pipes)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_can_be_asked_for_by_its_parts() {
        let look = Look::asked("Hitam_doff,Motif=Polos,Warna_velg=Emas_sultan").unwrap();
        assert_eq!(look.option(Slot::Paint), "Hitam");
        assert_eq!(look.option(Slot::Pattern), "Polos");
        assert_eq!(look.option(Slot::Rims), "Emas sultan");
        assert!(Look::asked("Pabrikan,Motif=Apa").is_none());
        assert!(Look::asked("Tidak ada").is_none());
    }

    #[test]
    fn slots_stand_in_the_order_of_the_enum() {
        for (i, (slot, _, options)) in SLOTS.iter().enumerate() {
            assert_eq!(*slot as usize, i);
            assert!(!options.is_empty());
        }
    }

    #[test]
    fn every_tailgate_has_its_two_pictures() {
        let (_, _, options) = SLOTS.iter().find(|s| s.0 == Slot::Tailgate).unwrap();
        assert_eq!(options.len(), TAILGATES.len() + 1);
        let folder = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../godot/assets/cars/tailgates"
        );
        for name in TAILGATES {
            for shape in ["high", "low"] {
                let file = format!("{folder}/{name}_{shape}.webp");
                assert!(std::path::Path::new(&file).exists(), "{file}");
            }
        }
    }

    #[test]
    fn the_horn_of_the_player_is_where_the_synthesizer_expects_it() {
        let (_, _, options) = SLOTS.iter().find(|s| s.0 == Slot::Horn).unwrap();
        assert_eq!(options[crate::synth::OWN as usize], OWN_HORN);
    }

    #[test]
    fn every_preset_names_real_options() {
        for (name, choices) in PRESETS {
            for (slot, option) in choices {
                assert!(Look::default().choose(*slot, option), "{name}: {option}");
            }
            let look = Look::preset(name).unwrap();
            assert_eq!(Look::from_text(&look.to_text()), look);
        }
    }

    #[test]
    fn nonsense_in_the_file_does_no_harm() {
        let look = Look::from_text("Warna cat = Tidak ada\n???\nSayap = GT\n");
        assert_eq!(look.option(Slot::Wing), "GT");
        assert_eq!(look.option(Slot::Paint), "Merah marun");
    }

    #[test]
    fn lowered_cars_keep_some_travel() {
        let text = include_str!("../../../godot/data/vehicles/raizan.toml");
        let stock = VehicleParams::from_toml(text).unwrap();
        let height = |look: &Look| {
            let p = look.tuned(&stock);
            let load = p.body.mass_kg * GRAVITY / 4.0;
            let sunk = load / ((p.suspension.front.spring + p.suspension.rear.spring) / 2.0);
            assert!(p.suspension.travel_m - sunk > 0.05 || sunk < p.suspension.travel_m * 0.7);
            // Bump travel left.
            assert!(
                p.suspension.travel_m > sunk + 0.035,
                "{}",
                p.suspension.travel_m
            );
            p.suspension.travel_m - sunk
        };
        let mut look = Look::stock();
        let normal = height(&look);
        for (option, lower) in [("Ceper", 0.04), ("Ceper habis", 0.09), ("Angkat", -0.06)] {
            look.choose(Slot::Stance, option);
            assert!((normal - height(&look) - lower).abs() < 0.006, "{option}");
        }
    }
}
