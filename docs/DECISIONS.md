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

## D3. Data contoh memakai jalur data asli

`map-builder sample` menulis OSM XML dan GeoTIFF buatan, lalu `build` membacanya seperti data asli. Alasannya: Milestone 2 tinggal mengganti sumber, dan pembaca berkasnya sudah teruji. Lokasinya sengaja di laut lepas dan ditandai `synthetic = true`. HUD dan layar loading menampilkan tandanya. Pembaca `.osm.pbf` belum ada, dibuat di Milestone 2.

## D4. Koordinat di chunk disimpan sebagai bilangan bulat 1/1024 m

Setiap titik menempel ke grid global yang sama dan tetap tepat saat menjadi `f32`. Karena itu tepi dua chunk bisa dibandingkan persis, bukan dengan toleransi. Rinciannya di `MAP_FORMAT.md`.

## D5. Terrain 8 m, dipecah menjadi 2 m di dekat jalan

DEM tidak punya detail di bawah 8 m, tetapi badan jalan butuh terrain yang lebih halus agar tidak menembus aspal. Memecah hanya sel di dekat jalan menjaga chunk tetap kecil. Terrain jauh memakai grid 64 m dengan rok di tepinya.

## D6. Dependensi

| Crate | Alasan |
|---|---|
| `flate2` | Kompresi zlib, versi murni Rust |
| `tiff` | Membaca dan menulis GeoTIFF tanpa GDAL |
| `roxmltree` | Membaca OSM XML |
| `libm` | Fungsi trigonometri yang sama di semua sistem, supaya build deterministik |
| `glam`, `serde`, `serde_json`, `toml` | Vektor, laporan, file data |

## D7. Collision lewat PhysicsServer3D, 16 petak per chunk

Badan statis dan mobil dibuat langsung di server fisika, bukan sebagai node. Dengan begitu pergeseran origin langsung terlihat oleh raycast roda di langkah fisika yang sama. Trimesh dipecah 4 x 4 agar satu panggilan tidak lama. Collision hanya ada sampai 350 m dari mobil.

## D8. Floating origin bergeser kelipatan 512 m

Pose halus untuk gambar dan kamera disimpan dalam koordinat dunia, jadi tidak perlu dikoreksi saat origin pindah. Pola air dan rumput berulang tiap 512 m supaya tidak bergeser.

## D9. Ban dengan defleksi

Gaya ban dihitung dari pegas kecil yang tertarik lalu tergelincir, bukan dari sudut slip saja. Alasannya: mobil bisa diam penuh di tanjakan tanpa trik mengunci posisi.

## D10. Transmisi otomatis

Mobil otomatis merayap pelan saat rem dilepas, seperti aslinya. Setelah mulai atau reset, rem ditahan sampai pemain memberi gas. Mundur dipilih dengan Q saat berhenti, bukan dengan menahan rem, supaya berhenti di tanjakan tidak berubah menjadi mundur.

## D11. Warna sementara

Semua model, warna, dan pohon dibuat dari kode sebagai pengganti sementara. Warna vertex disimpan sebagai sRGB dan diubah menjadi linear di shader dan saat ekspor GLB.

## D12. `godot/.godot/extension_list.cfg` ikut di Git

Di clone baru, `godot --headless --path godot --import` mengimpor semua aset lalu crash saat menutup (kode keluar 134). Ini terjadi juga dengan proyek kosong dari Milestone 0, dan hilang bila daftar ekstensi sudah ada atau ekstensi tidak dipakai. Kode Rust tidak muncul di jejak crash. Menyimpan satu file daftar itu menghindarinya. Isi folder `.godot` yang lain tetap diabaikan.
