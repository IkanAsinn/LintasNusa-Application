# Lintas Nusa

Game menyetir santai di Jawa dan Sumatera dengan skala 1:1. Saat ini baru ada satu area contoh **buatan** (bukan tempat asli) untuk menguji fondasinya.

Game ini bukan alat latihan keselamatan dan bukan sumber kondisi jalan terkini.

## Yang dibutuhkan

- Godot 4.7.2 stable (edisi standar, bukan .NET)
- Rust lewat rustup. Versinya terpasang otomatis dari `rust-toolchain.toml`.
- Windows: Visual Studio Build Tools dengan workload "Desktop development with C++"

Perintah di bawah menganggap `godot` ada di PATH. Kalau tidak, ganti dengan path lengkap ke file Godot.

## Menjalankan game

Bangun ekstensi Rust:

```bash
cargo build
```

Bangun map contoh:

```bash
cargo run --release -p map-builder -- build
```

Impor proyek Godot, sekali setelah clone:

```bash
godot --headless --path godot --import
```

Main:

```bash
godot --path godot
```

| Tombol | Gamepad | Fungsi |
|---|---|---|
| W, S | RT, LT | Gas, rem |
| A, D | Stik kiri | Setir |
| Spasi | A | Rem tangan |
| Q, E | LB, RB | Gigi turun, naik. Di mode otomatis: berhenti dulu, lalu Q untuk mundur dan E untuk maju |
| M | X | Otomatis atau manual |
| C | Y | Kamera belakang atau kabin |
| R | Back | Kembali ke jalan terdekat |
| F1 | | Bantuan |

Stik kanan untuk menoleh. Setir USB: ubah `lintas_nusa/input/steering_device` menjadi `wheel` di Project Settings. Ini belum pernah dicoba dengan setir asli.

## Tes

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

Autopilot menempuh seluruh jalan contoh di dalam Godot dan memeriksa jatuh, celah, pergeseran origin, dan berhenti di tanjakan. Tanpa layar, sekitar 20 detik:

```bash
godot --headless --path godot --fixed-fps 60 -- --drive-test
```

Arah sebaliknya:

```bash
godot --headless --path godot --fixed-fps 60 -- --drive-test --other-way
```

Tombol reset dan tombol kemudi:

```bash
godot --headless --path godot --fixed-fps 60 -- --reset-test
```

```bash
godot --headless --path godot --fixed-fps 60 res://scenes/input_test.tscn
```

Ukur fps dan hentakan di komputermu. Mobil jalan sendiri sekitar 3 menit dan menulis `frame_ms` ke `hasil.json`:

```bash
godot --path godot -- --drive-test --from=0.55 --to=0.75 --report=hasil.json
```

Opsi lain: `--map=FOLDER`, `--from=0..1`, `--to=0..1`, `--origin-distance=METER`, `--trace=FILE.csv`, `--screenshot=FILE.png`, `--camera=cabin|high`.
