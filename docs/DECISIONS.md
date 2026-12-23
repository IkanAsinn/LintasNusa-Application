# Catatan Keputusan

Format: keputusan, alasan, akibat. Yang terbaru di bawah.

## D1. Versi yang dikunci (23 Desember 2026)

| Bagian | Versi | Sumber yang dicek |
|---|---|---|
| Godot | 4.7.2 stable | godotengine.org/versions.json |
| crate `godot` | 0.5.6, fitur `api-4-7` | crates.io, butuh Rust 1.94 ke atas |
| Rust | 1.97.0 | `rust-toolchain.toml` |

Godot 4.8 sudah stabil sejak 10 Desember 2026, tetapi tidak dipilih: crate `godot` 0.5.6 baru punya flag API sampai 4.7, dan 4.8 belum punya rilis perbaikan. Menurut dokumentasi godot-rust, ekstensi berjalan di versi Godot yang sama atau lebih baru dari API-nya, jadi naik ke 4.8 nanti seharusnya mudah. Itu belum dites.

## D2. Presisi

Godot dipakai dalam build resmi presisi tunggal. Posisi dunia disimpan sebagai `f64` di Rust, dan hanya posisi relatif terhadap titik asal lokal yang masuk ke Godot. Dengan begitu kita tidak perlu mengompilasi Godot sendiri.
