# Lintas Nusa

Game menyetir santai di Jawa dan Sumatera dengan skala 1:1. Saat ini proyek berada di tahap fondasi.

Game ini bukan alat latihan keselamatan dan bukan sumber kondisi jalan terkini.

## Yang dibutuhkan

- Godot 4.7.2 stable (edisi standar, bukan .NET)
- Rust lewat rustup. Versinya terpasang otomatis dari `rust-toolchain.toml`.
- Windows: Visual Studio Build Tools dengan workload "Desktop development with C++"

Perintah di bawah menganggap `godot` ada di PATH. Kalau tidak, ganti dengan path lengkap ke file Godot.

## Build, tes, jalankan

```bash
cargo build
```

```bash
cargo test --workspace
```

Impor proyek satu kali setelah clone:

```bash
godot --headless --path godot --import
```

Jalankan scene kosong untuk memastikan Rust terhubung:

```bash
godot --headless --path godot res://scenes/empty.tscn -- --smoke
```
