//! The two languages of the game. The Indonesian text in the code is the key;
//! the table below has the English for it.

use godot::classes::FileAccess;
use godot::classes::file_access::ModeFlags;
use std::fmt::Display;
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);
const FILE: &str = "user://language.txt";

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// "id" or "en"; anything else changes nothing.
pub fn use_language(code: &str) {
    match code.trim() {
        "en" => ENGLISH.store(true, Ordering::Relaxed),
        "id" => ENGLISH.store(false, Ordering::Relaxed),
        _ => {}
    }
}

/// The language chosen last time.
pub fn load() {
    if FileAccess::file_exists(FILE) {
        use_language(&FileAccess::get_file_as_string(FILE).to_string());
    }
}

/// Switches to the other language and remembers it.
pub fn switch() {
    let code = if is_english() { "id" } else { "en" };
    use_language(code);
    if let Some(mut file) = FileAccess::open(FILE, ModeFlags::WRITE) {
        file.store_string(code);
    }
}

fn english(id: &str) -> Option<&'static str> {
    WORDS.iter().find(|w| w.0 == id).map(|w| w.1)
}

/// The text in the chosen language.
pub fn tr(id: &'static str) -> &'static str {
    if is_english() {
        english(id).unwrap_or(id)
    } else {
        id
    }
}

/// The same for text that comes from a script.
pub fn tr_any(id: &str) -> String {
    match english(id) {
        Some(word) if is_english() => word.to_owned(),
        _ => id.to_owned(),
    }
}

/// A sentence with values in place of its `{}`, in order.
pub fn fill(id: &'static str, values: &[&dyn Display]) -> String {
    let mut parts = tr(id).split("{}");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for (part, value) in parts.zip(values) {
        out += &value.to_string();
        out += part;
    }
    out
}

const WORDS: &[(&str, &str)] = &[
    // Weather, lights, graphics.
    ("Cerah", "Clear"),
    ("Berawan", "Cloudy"),
    ("Mendung", "Overcast"),
    ("Hujan ringan", "Light rain"),
    ("Hujan deras", "Heavy rain"),
    ("Badai petir", "Thunderstorm"),
    ("Wiper mati", "Wipers off"),
    ("Wiper pelan", "Wipers slow"),
    ("Wiper cepat", "Wipers fast"),
    (
        "Hujan. Tekan {} untuk menyalakan wiper.",
        "Rain. Press {} to switch the wipers on.",
    ),
    (
        "Mesin mati, wiper tidak bergerak.",
        "The engine is off, so the wipers do not move.",
    ),
    ("Berkabut", "Misty"),
    ("Kota di {}", "City in {}"),
    ("Kabupaten di {}", "Regency in {}"),
    ("otomatis", "automatic"),
    ("nyala", "on"),
    ("mati", "off"),
    ("Rendah", "Low"),
    ("Sedang", "Medium"),
    ("Tinggi", "High"),
    ("Ultra", "Ultra"),
    // The screen.
    ("Hari ke-%d", "Day %d"),
    (
        "%s %d dari %d liter   Lampu %s",
        "%s %d of %d litres   Lights %s",
    ),
    (
        "%.5f, %.5f   %.0f m dpl",
        "%.5f, %.5f   %.0f m above sea level",
    ),
    (
        "%d fps   Grafis %s   %d chunk",
        "%d fps   Graphics %s   %d chunks",
    ),
    (
        "Peta buatan, bukan tempat asli",
        "Made-up map, not a real place",
    ),
    ("Tombol", "Controls"),
    ("km/j", "km/h"),
    ("U", "N"),
    ("SPBU", "Fuel"),
    ("Musholla", "Prayer room"),
    ("Pelabuhan", "Port"),
    ("Toilet", "Toilet"),
    (
        "Map belum bisa dibuka.\n{}\n\nBangun dulu dengan:\ncargo run --release -p map-builder -- build",
        "The map cannot be opened yet.\n{}\n\nBuild it first with:\ncargo run --release -p map-builder -- build",
    ),
    // While loading.
    (
        "Jawa dan Sumatera, satu banding satu",
        "Java and Sumatra, one to one",
    ),
    (
        "Mobil bisa dikustom sebelum jalan. Norak boleh, malah dianjurkan.",
        "You can customise the car before you go. Tacky is fine, even encouraged.",
    ),
    (
        "Mengantuk? Berhenti, lalu tidur di mobil sampai pagi.",
        "Sleepy? Stop, then sleep in the car until morning.",
    ),
    (
        "Isi bahan bakar sesuai mobilnya: solar atau bensin 92.",
        "Fill up with what the car takes: diesel or petrol 92.",
    ),
    (
        "Pemandangan bagus? Buka mode foto dan waktu akan berhenti.",
        "Nice view? Open photo mode and time stands still.",
    ),
    // Menus.
    ("Batal", "Cancel"),
    (
        "Tidur sampai pagi, bangun {}",
        "Sleep until morning, wake at {}",
    ),
    ("Keluar dari mobil", "Get out of the car"),
    ("Istirahat dua jam", "Rest for two hours"),
    ("Turun dari motor", "Get off the motorcycle"),
    (
        "Ganti dan kustom kendaraan",
        "Change and customise the vehicle",
    ),
    ("Mode foto", "Photo mode"),
    ("Peta besar", "Big map"),
    ("Menu awal", "Start screen"),
    ("Lanjutkan perjalanan", "Continue the journey"),
    (
        "{0}{1}  ·  hari ke-{2}, {3}  ·  {4}, {5} L di tangki",
        "{0}{1}  ·  day {2}, {3}  ·  {4}, {5} L in the tank",
    ),
    (
        "Perjalanan baru menggantikan yang tersimpan setelah berjalan 500 m.",
        "A new journey replaces the saved one once it has gone 500 m.",
    ),
    (
        "Perjalanan dilanjutkan. Hari ke-{}, pukul {}.",
        "On with the journey. Day {}, {}.",
    ),
    ("Peta", "Map"),
    ("Mulai dari", "Start at"),
    // The button names the language it switches to.
    ("Language: English", "Bahasa: Indonesia"),
    ("belum terpasang", "not installed"),
    (
        "Belum ada peta. Jalankan installer lagi, lalu pilih petanya.",
        "There is no map yet. Run the installer again and choose one.",
    ),
    (
        "Peta lain bisa ditambah dengan menjalankan installer lagi.",
        "Run the installer again to add more maps.",
    ),
    (
        "Semua tol dan jalan nasional, dari Merak sampai Banyuwangi",
        "All toll roads and national roads, from Merak to Banyuwangi",
    ),
    (
        "Semua tol dan jalan nasional, dari Bakauheni sampai Aceh",
        "All toll roads and national roads, from Bakauheni to Aceh",
    ),
    (
        "Lebih rinci: jalan kota dan jalan kecil juga ada",
        "More detail: city streets and small roads as well",
    ),
    (
        "Tanjakan Padang–Solok yang terkenal curam",
        "The famously steep climb between Padang and Solok",
    ),
    ("Kaki tanjakan", "Foot of the climb"),
    ("Pelabuhan Merak", "Port of Merak"),
    ("Pelabuhan Bakauheni", "Port of Bakauheni"),
    ("Tol Cisumdawu", "Cisumdawu toll road"),
    ("Kutoarjo, jalur selatan", "Kutoarjo, southern route"),
    (
        "Parangtritis, pesisir selatan",
        "Parangtritis, southern coast",
    ),
    ("Tegal, Pantura", "Tegal, north coast road"),
    ("Keluar dari game", "Quit the game"),
    ("Lalu lintas: {}", "Traffic: {}"),
    ("Blur gerak: {}", "Motion blur: {}"),
    ("blur gerak", "motion blur"),
    ("Asap knalpot: {}", "Exhaust smoke: {}"),
    ("asap knalpot", "exhaust smoke"),
    ("Sepi", "Quiet"),
    ("Ramai", "Busy"),
    (
        "Telepon bantuan: minta diantar 10 liter",
        "Call for help: have 10 litres brought",
    ),
    ("Langsung jalan", "Start driving"),
    ("Pilih kendaraan dulu", "Choose a vehicle first"),
    ("Isi penuh, {} liter", "Fill up, {} litres"),
    ("Isi 20 liter", "20 litres"),
    ("Pompa solar", "Diesel pump"),
    ("Pompa bensin 92", "Petrol 92 pump"),
    (
        "Pompa bensin 92 (real life: Pertamax)",
        "Petrol 92 pump (real life: Pertamax)",
    ),
    ("Warung", "Food stall"),
    ("Toko", "Shop"),
    ("Garasi", "Garage"),
    ("Kendaraan", "Vehicle"),
    ("pilih dan ubah", "choose and change"),
    ("simpan, siap jalan", "save, ready to go"),
    ("Nomor plat", "Number plate"),
    ("Ketik", "Type"),
    ("nomor plat", "the number"),
    ("ganti huruf, geser, hapus", "change letter, move, erase"),
    ("pasang", "put it on"),
    ("batal", "cancel"),
    ("pilih", "choose"),
    ("lanjut", "confirm"),
    ("tutup", "close"),
    // What the game says.
    ("Berhenti dulu.", "Stop first."),
    (
        "Bantuan datang setelah 45 menit membawa 10 liter.",
        "Help came after 45 minutes with 10 litres.",
    ),
    (
        "Tidak ada ruang untuk keluar di sini.",
        "There is no room to get out here.",
    ),
    ("Pengisian dihentikan.", "Filling stopped."),
    (
        "Kendaraan ini memakai {}. Pakai pompa {}.",
        "This vehicle takes {}. Use the {} pump.",
    ),
    (
        "Selang tidak sampai. Dekatkan kendaraan ke pompa.",
        "The hose does not reach. Park closer to the pump.",
    ),
    ("Tangki sudah penuh.", "The tank is full."),
    ("{} pukul {}", "{} at {}"),
    ("Belum masuk waktu. {}.", "It is not time yet. {}."),
    (
        "Sudah sholat {}. Berikutnya {}.",
        "{} is already done. Next: {}.",
    ),
    (
        "Belum berwudu. Tempat wudu ada di samping musholla.",
        "Wudu comes first. The taps are beside the prayer room.",
    ),
    ("Selamat pagi", "Good morning"),
    ("Selamat siang", "Good afternoon"),
    ("Selamat sore", "Good afternoon"),
    ("Selamat malam", "Good evening"),
    ("{}. Hari ke-{}, pukul {}. {}.", "{}. Day {}, {}. {}."),
    (
        "Lega. Wastafel ada di ujung.",
        "Much better. The sink is at the end.",
    ),
    ("Tangan bersih.", "Clean hands."),
    ("Wudu selesai.", "Wudu done."),
    ("Sholat {} selesai.", "{} prayer done."),
    (
        "{} habis. Siap jalan lagi.",
        "{} finished. Ready for the road.",
    ),
    (
        "Angin keempat ban sudah pas.",
        "All four tyres have the right pressure.",
    ),
    ("Mengisi {}: {} liter", "Filling {}: {} litres"),
    ("Selesai: {} liter {}.", "Done: {} litres of {}."),
    ("solar", "diesel"),
    ("bensin 92", "petrol 92"),
    ("Masuk mobil", "Get in the car"),
    ("Naik motor", "Get on the motorcycle"),
    ("Hentikan pengisian", "Stop filling"),
    ("Pakai toilet", "Use the toilet"),
    ("Cuci tangan", "Wash your hands"),
    ("Berwudu", "Perform wudu"),
    ("Sholat", "Pray"),
    ("Pesan makan atau minum", "Order food or a drink"),
    ("Beli minum dan camilan", "Buy a drink and snacks"),
    ("Periksa angin ban", "Check the tyre pressure"),
    ("lewati", "skip"),
    ("Nasi goreng", "Nasi goreng (fried rice)"),
    ("Mi rebus telur", "Noodle soup with egg"),
    ("Pisang goreng", "Fried banana"),
    ("Kopi hitam", "Black coffee"),
    ("Es teh manis", "Sweet iced tea"),
    ("Roti dan air minum", "Bread and water"),
    ("Di kamar mandi", "In the restroom"),
    ("Mencuci tangan", "Washing your hands"),
    ("Sholat {}", "{} prayer"),
    ("Memeriksa angin ban", "Checking the tyre pressure"),
    ("Subuh", "Fajr"),
    ("Dzuhur", "Dhuhr"),
    ("Ashar", "Asr"),
    ("Maghrib", "Maghrib"),
    ("Isya", "Isha"),
    // Ports and the ferry.
    ("{} menit", "{} minutes"),
    ("{} jam", "{} h"),
    ("{} jam {} menit", "{} h {} min"),
    (
        "Kamu sudah di antrean. Kapal mulai memuat sebentar lagi.",
        "You are in the queue. The ferry starts loading in a moment.",
    ),
    ("Silakan naik ke kapal.", "Please drive aboard."),
    (
        "Giliranmu. Naik ke kapal, lalu berhenti di lajur kosong.",
        "Your turn. Drive aboard and stop in an empty lane.",
    ),
    (
        "Tunggu sampai semua kendaraan parkir.",
        "Wait until every vehicle is parked.",
    ),
    (
        "Kapal ini tidak berlayar. Peta pulau seberang belum ada.",
        "This ferry does not sail. There is no map of the other island yet.",
    ),
    ("{} ke {}", "{} to {}"),
    (
        "Versi singkat, sekitar {} menit",
        "Short version, about {} minutes",
    ),
    ("Waktu nyata, sekitar {}", "Real time, about {}"),
    ("Lewati, langsung sampai", "Skip, arrive at once"),
    (
        "Terguling. Kembali ke jalan terdekat.",
        "Rolled over. Back on the nearest road.",
    ),
    (
        "Tersangkut? Tekan {} untuk kembali ke jalan.",
        "Stuck? Press {} to get back on the road.",
    ),
    (
        "Peta berakhir di sini. Mobil diputar balik.",
        "The map ends here. The car was turned around.",
    ),
    (
        "Berangkat ke {}. Kamu boleh turun dan naik ke dek atas.",
        "Bound for {}. You may get out and go up to the upper deck.",
    ),
    (
        "Sampai di {}. Selamat jalan!",
        "Welcome to {}. Drive safely!",
    ),
    ("{}, {} km", "{}, {} km"),
    ("Naik feri ke {}", "By ferry to {}"),
    ("Perjalanan cepat", "Fast travel"),
    ("Tiba di {} dalam {}", "Arriving at {} in {}"),
    ("Lewati sisa penyeberangan", "Skip the rest of the crossing"),
    ("Berlayar", "Set sail"),
    ("Perjalanan tidak bisa dimulai.", "The trip cannot start."),
    // Photos.
    ("Asli", "Natural"),
    ("Cerah ceria", "Vivid"),
    ("Pudar", "Faded"),
    ("Dramatis", "Dramatic"),
    ("Hitam putih", "Black and white"),
    ("Norak", "Loud"),
    ("buram", "blurred"),
    ("tajam", "sharp"),
    (
        "{}  |  lensa {} mm  |  latar {}",
        "{}  |  {} mm lens  |  background {}",
    ),
    ("tidak ada gambar", "there is no picture"),
    (
        "folder tidak bisa ditulis",
        "the folder cannot be written to",
    ),
    ("Foto disimpan: {}", "Photo saved: {}"),
    ("Foto tidak tersimpan, {}.", "Photo not saved, {}."),
    ("Foto tidak tersimpan.", "Photo not saved."),
    // Buttons.
    ("Spasi", "Space"),
    ("Panah", "Arrows"),
    ("Mouse", "Mouse"),
    ("B: ke belakang", "B: backwards"),
    ("Stik kiri", "Left stick"),
    ("Stik kanan", "Right stick"),
    ("Tekan stik kiri", "Press left stick"),
    ("Tekan stik kanan", "Press right stick"),
    ("D-pad atas", "D-pad up"),
    ("D-pad bawah", "D-pad down"),
    ("D-pad kiri", "D-pad left"),
    ("D-pad kanan", "D-pad right"),
    ("Arah atas", "D-pad up"),
    ("Arah bawah", "D-pad down"),
    ("Arah kiri", "D-pad left"),
    ("Arah kanan", "D-pad right"),
    ("gas, rem", "throttle, brake"),
    ("setir", "steering"),
    ("rem tangan", "handbrake"),
    ("gigi turun", "gear down"),
    ("gigi naik", "gear up"),
    ("otomatis atau manual", "automatic or manual"),
    (
        "keluar, tidur, kustom, foto, peta",
        "get out, sleep, customise, photo, map",
    ),
    ("peta besar", "big map"),
    ("mode foto", "photo mode"),
    ("kamera", "camera"),
    ("menoleh", "look around"),
    ("lampu: otomatis, nyala, mati", "lights: automatic, on, off"),
    ("klakson", "horn"),
    ("kembali ke jalan", "back to the road"),
    ("jalan", "walk"),
    ("melihat", "look"),
    ("lari", "run"),
    ("pakai, masuk mobil", "use, get in the car"),
    ("kembali ke mobil", "back to the car"),
    ("ambil foto", "take the photo"),
    ("arah kamera", "aim the camera"),
    ("geser kamera", "move the camera"),
    ("naik", "up"),
    ("turun", "down"),
    ("lebih cepat", "faster"),
    ("perbesar", "zoom in"),
    ("lebih lebar", "zoom out"),
    ("filter warna", "colour filter"),
    ("latar buram", "blur the background"),
    ("selesai", "done"),
    ("ganti cuaca", "change the weather"),
    ("wiper: mati, pelan, cepat", "wipers: off, slow, fast"),
    ("maju satu jam", "one hour later"),
    ("kualitas grafis", "graphics quality"),
    ("bantuan", "help"),
    (
        "Otomatis: berhenti dulu, lalu gigi turun\nuntuk mundur dan gigi naik untuk maju.",
        "Automatic: stop first, then gear down\nto reverse and gear up to go forward.",
    ),
    (
        "Esc melepas mouse, klik untuk memakainya lagi.",
        "Esc frees the mouse, click to use it again.",
    ),
    // The garage.
    ("Sopir", "Driver"),
    ("Abang berkaus biru", "Man in a blue shirt"),
    ("Pemuda berkaus merah", "Young man in a red shirt"),
    ("Mbak berkuncir", "Woman with a ponytail"),
    ("Kakek berbatik", "Grandfather in batik"),
    ("Sopir truk", "Trucker"),
    ("Paket jadi", "Ready-made"),
    ("Racikan sendiri", "Your own mix"),
    ("Acak semuanya", "Surprise me"),
    ("Selesai, siap jalan", "Done, ready to go"),
    ("Pabrikan", "Factory"),
    ("Touge malam", "Midnight touge"),
    ("Drift taxi", "Drift taxi"),
    ("Hitam doff", "Matte black"),
    ("Penjelajah", "Explorer"),
    ("Mudik Lebaran", "Homecoming trip"),
    ("Geng langit", "Sky gang"),
    ("Truk pantura", "Pantura truck"),
    ("Sultan", "Sultan"),
    ("Norak maksimal", "Maximum tacky"),
    ("Merah marun", "Maroon"),
    ("Merah cabai", "Chilli red"),
    ("Putih mutiara", "Pearl white"),
    ("Hitam", "Black"),
    ("Perak", "Silver"),
    ("Abu semen", "Cement grey"),
    ("Biru malam", "Midnight blue"),
    ("Biru balap", "Racing blue"),
    ("Biru langit", "Sky blue"),
    ("Hijau hutan", "Forest green"),
    ("Hijau stabilo", "Highlighter green"),
    ("Tosca", "Turquoise"),
    ("Kuning kunyit", "Turmeric yellow"),
    ("Kuning stabilo", "Highlighter yellow"),
    ("Oranye", "Orange"),
    ("Cokelat kopi", "Coffee brown"),
    ("Emas sultan", "Sultan gold"),
    ("Ungu terong", "Aubergine"),
    ("Merah muda", "Pink"),
    ("Merah muda menyala", "Hot pink"),
    ("Warna cat", "Paint"),
    ("Warna kedua", "Second colour"),
    ("Lapisan", "Finish"),
    ("Metalik", "Metallic"),
    ("Kilap", "Gloss"),
    ("Doff", "Matte"),
    ("Mutiara", "Pearl"),
    ("Bunglon", "Chameleon"),
    ("Krom", "Chrome"),
    ("Motif", "Pattern"),
    ("Polos", "Plain"),
    ("Atap dua warna", "Two-tone roof"),
    ("Garis balap", "Racing stripes"),
    ("Garis samping", "Side stripe"),
    ("Cakaran drift", "Drift claws"),
    ("Kotak finis", "Chequered flag"),
    ("Loreng", "Camouflage"),
    ("Api", "Flames"),
    ("Pelangi truk pantura", "Truck art rainbow"),
    ("Warna velg", "Rims"),
    ("Kaki-kaki", "Stance"),
    ("Standar", "Standard"),
    ("Ceper", "Low"),
    ("Ceper habis", "Slammed"),
    ("Angkat", "Lifted"),
    ("Roda miring", "Camber"),
    ("Lurus", "Straight"),
    ("Sedikit", "A little"),
    ("Miring", "Leaning"),
    ("Miring kebangetan", "Way too much"),
    ("Sayap", "Wing"),
    ("Tanpa", "None"),
    ("Bibir atap", "Roof lip"),
    ("GT", "GT"),
    ("Tiga tingkat", "Triple decker"),
    ("Knalpot", "Exhaust"),
    ("Racing ganda", "Twin racing"),
    ("Menjulang ke langit", "Sky-high pipes"),
    ("Atap", "Roof"),
    ("Kosong", "None"),
    ("Boks mudik", "Roof box"),
    ("Lampu tembak", "Spotlights"),
    ("Toa keliling", "Loudspeakers"),
    ("Bemper", "Bumper"),
    ("Bibir depan", "Front lip"),
    ("Tanduk besi", "Bull bar"),
    ("Hiasan", "Ornament"),
    ("Telinga kucing", "Cat ears"),
    ("Tanduk kerbau", "Buffalo horns"),
    ("Kunci putar", "Wind-up key"),
    ("Lampu kolong", "Underglow"),
    ("Mati", "Off"),
    ("Putih", "White"),
    ("Biru", "Blue"),
    ("Ungu", "Purple"),
    ("Hijau", "Green"),
    ("Disko", "Disco"),
    ("Stiker kaca", "Window sticker"),
    ("Lukisan bak", "Tailgate art"),
    ("Bawaan", "As it came"),
    ("Kucing bos", "Boss cat"),
    ("Jago subuh", "Dawn rooster"),
    ("Astronot mudik", "Homebound astronaut"),
    ("Lele terbang", "Flying catfish"),
    ("Kerbau naik motor", "Biker buffalo"),
    ("Mantan terindah", "Loveliest ex"),
    ("Klakson", "Horn"),
    ("Telolet", "Telolet"),
    ("Telolet tiga nada", "Three-note telolet"),
    ("Telolet putus-putus", "Staccato telolet"),
    ("Telolet cepat", "Fast telolet"),
    ("Telolet panjang", "Long telolet"),
    ("Telolet joget", "Dance telolet"),
    ("Klakson sendiri", "Your own horn"),
    (
        "Klakson sendiri (belum ada file)",
        "Your own horn (no file yet)",
    ),
    (
        "Klakson sendiri (file tidak terbaca)",
        "Your own horn (cannot read the file)",
    ),
    ("Klakson sendiri ({} detik)", "Your own horn ({} seconds)"),
    ("Kapal feri", "Ferry"),
    ("Bebek", "Duck"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::custom::{PRESETS, SLOTS, Slot};

    #[test]
    fn every_text_has_an_english_one() {
        const SOURCES: [&str; 12] = [
            include_str!("atmosphere.rs"),
            include_str!("controls.rs"),
            include_str!("crossing.rs"),
            include_str!("drive_world.rs"),
            include_str!("garage.rs"),
            include_str!("graphics.rs"),
            include_str!("outing.rs"),
            include_str!("photo.rs"),
            include_str!("stops.rs"),
            include_str!("../../../godot/scripts/hud.gd"),
            include_str!("../../../godot/scripts/loading.gd"),
            include_str!("../../../godot/scripts/start.gd"),
        ];
        let mut found = 0;
        for source in SOURCES {
            for call in ["tr(", "fill(", "words("] {
                for (at, _) in source.match_indices(call) {
                    let Some(text) = source[at + call.len()..].trim_start().strip_prefix('"')
                    else {
                        continue;
                    };
                    let text = text.split('"').next().unwrap_or_default();
                    let text = text.replace("\\n", "\n");
                    assert!(english(&text).is_some(), "no English for {text:?}");
                    found += 1;
                }
            }
        }
        assert!(found > 60, "only {found} texts found");
    }

    #[test]
    fn the_garage_and_the_help_have_english_names() {
        let titles = SLOTS.iter().map(|s| s.1);
        // Stickers are printed on the glass as they are.
        let options = SLOTS.iter().filter(|s| s.0 != Slot::Sticker);
        let options = options.flat_map(|s| s.2.iter().copied());
        let presets = PRESETS.iter().map(|p| p.0);
        let help = crate::controls::help_words();
        for text in titles.chain(options).chain(presets).chain(help) {
            assert!(english(text).is_some(), "no English for {text:?}");
        }
    }

    #[test]
    fn both_languages_take_the_same_values() {
        for (id, en) in WORDS {
            for mark in ["{}", "%d", "%s", "%.0f", "%.5f"] {
                assert_eq!(id.matches(mark).count(), en.matches(mark).count(), "{id}");
            }
            assert_eq!(WORDS.iter().filter(|w| w.0 == *id).count(), 1, "{id} twice");
        }
    }

    #[test]
    fn the_maps_to_start_on_are_described_in_english_too() {
        let maps = include_str!("../../../godot/data/places.json");
        let maps: serde_json::Value = serde_json::from_str(maps).unwrap();
        for map in maps.as_array().unwrap() {
            let about = map["about"].as_str().unwrap();
            assert!(english(about).is_some(), "no English for {about:?}");
            for place in map["places"].as_array().unwrap() {
                let parts = place[1].as_str().unwrap().split(',');
                let numbers = parts.filter(|p| p.parse::<f64>().is_ok()).count();
                assert!(numbers == 2 || place[1] == "", "{place}");
            }
        }
    }
}
