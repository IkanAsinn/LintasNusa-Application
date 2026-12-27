# Lintas Nusa

Game simulator mengemudi santai, Jawa dan Sumatera skala 1:1. Godot 4.7.2 dan Rust (crate `godot` 0.5.6). Baca `docs/ROADMAP.md` untuk cakupan milestone, `docs/RELEASE.md` untuk installer, dan `docs/DECISIONS.md` sebelum mengubah arsitektur.

## Perintah

```bash
cargo build                                   # ekstensi Rust untuk Godot
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
godot --headless --path godot --import        # sekali setelah clone atau aset baru
godot --headless --path godot res://scenes/empty.tscn -- --smoke
cargo run --release -p map-builder -- build   # kedua pulau contoh ke data/build
godot --path godot                            # main
godot --path godot res://scenes/showroom.tscn -- --vehicle=akari_7 --driver --out=/abs/prefix   # sopir. --turn=0.3 membelokkan setir, --sweep=240 merekam gambar berurutan. --driver=old_man memilih orang lain, --shift merekam ganti gigi
# Ruas asli. `fetch --source data/X` mengunduh bahannya ke data/raw. --start=LAT,LON memilih titik mulai.
cargo run --release -p map-builder -- build --source data/bakauheni --out data/build/bakauheni
cargo run --release -p map-builder -- build --source data/merak --out data/build/merak   # Merak sampai Jakarta, ujung feri di Jawa
cargo run --release -p map-builder -- build --source data/java --out data/build/java   # semua tol dan jalan nasional, 30 menit, RAM 9 GB. Sama untuk data/sumatra, 55 menit
cargo run --release -p map-builder -- pack --map data/build/sitinjau --out FOLDER   # chunk jadi beberapa file besar, untuk installer
cargo test --release -p map-builder --test real_region -- --ignored   # memeriksa peta jadi di data/build, jadi bangun ulang dulu
LINTAS_CITY=data/build/city cargo test -p map-builder --test city   # kota karangan dengan gedung tinggi dan jalan layang
godot --path godot -- --map=../data/build/bakauheni
godot --headless --path godot --fixed-fps 60 -- --pick=sitinjau --drive-test   # lewat layar awal, seperti pemain
# Tes di engine, masing-masing sekitar 20 detik. Boleh dijalankan bersamaan.
godot --headless --path godot --fixed-fps 60 -- --drive-test
godot --headless --path godot --fixed-fps 60 -- --drive-test --other-way
godot --headless --path godot --fixed-fps 60 -- --reset-test
godot --headless --path godot --fixed-fps 60 -- --edge-test --map=../data/build/bakauheni --start=-5.290315,105.681712
godot --headless --path godot --fixed-fps 60 res://scenes/input_test.tscn
godot --headless --path godot --fixed-fps 60 res://scenes/garage_test.tscn
godot --headless --path godot --fixed-fps 60 res://scenes/start_test.tscn   # layar awal, butuh data/build/sitinjau dan bakauheni
godot --headless --path godot --fixed-fps 60 res://scenes/walk_test.tscn -- --hour=12.5 --park=FuelStation:-3:7.7
godot --headless --path godot --fixed-fps 60 res://scenes/traffic_test.tscn -- --traffic=3
# --part: queue, short, real, skip, atau travel
godot --headless --path godot --fixed-fps 60 res://scenes/ferry_test.tscn -- --traffic=2 --hour=9 --part=short
```

## Konvensi

- Dokumentasi dan jawaban dalam Bahasa Indonesia. Nama, file, dan komentar kode dalam Bahasa Inggris.
- Teks untuk pemain ditulis dalam Bahasa Indonesia lewat `tr` atau `fill`, dengan padanan Inggris di `crates/game/src/lang.rs`.
- Commit kecil. Jangan push tanpa izin.
- Keputusan baru dicatat di `docs/DECISIONS.md`. Aset baru dicatat di `ASSETS.md`.
- GDScript hanya untuk UI dan animasi sederhana.

## Aturan yang tidak boleh dilanggar

- `geo`, `map-format`, `map-builder`, `vehicle-core`, dan `traffic-core` tidak boleh bergantung pada Godot.
- Posisi dunia `f64`. `f32` hanya setelah dikurangi titik asal lokal. 1 unit = 1 m, utara = -Z, timur = +X.
- Kendaraan di sisi **kiri**, setir di **kanan**.
- Build map deterministik. Tepi chunk harus sama persis.
- Jembatan dan terowongan tidak mengikuti terrain. Persilangan tanpa node bersama bukan persimpangan.
- Parameter mobil dan nilai baku jalan ada di file data.
- Jangan mengambil data Google Maps, Earth, atau Street View. Jangan memakai merek atau logo asli.
- Jangan menaruh data mentah besar di Git, dan jangan mengunduhnya sendiri. Minta ke pemilik proyek.
- Data buatan harus ditandai buatan. Laporkan hanya angka yang diukur, beserta perangkat dan caranya.
- Jangan membuat renderer atau engine fisika sendiri. Benda tegar di `vehicle-core::testkit` hanya untuk tes.
