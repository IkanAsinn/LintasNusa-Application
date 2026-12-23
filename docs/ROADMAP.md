# Roadmap

Status: Milestone 0 selesai, Milestone 1 dikerjakan. Milestone 2 ke atas **belum dimulai**.

| Milestone | Isi | Status |
|---|---|---|
| 0. Fondasi | Workspace Rust, proyek Godot, dokumen | Selesai |
| 1. Mobil di jalan contoh | Map buatan 5 x 5 km, streaming chunk, SUV, kamera, HUD, loading | Dikerjakan |
| 2. Bakauheni-Kalianda | Ruas asli pertama dari OSM dan DEMNAS, divalidasi terhadap sumber | Belum |
| 3. Suasana | Vegetasi, bangunan, siang dan malam, hujan, suara, Menara Siger | Belum |
| 4. Lalu lintas | Mobil, truk, bus, motor, menyalip, lampu merah | Belum |
| 5. Feri dan dua pulau | Merak dan Bakauheni, tiga pilihan penyeberangan | Belum |
| 6. Perluasan | Lintas Sumatera, Trans Jawa, Pantura, jalur selatan, kota besar | Belum |

## Rencana Milestone 0 dan 1

1. Sambungkan Rust dan Godot, kunci versi.
2. `geo`: proyeksi, chunk, floating origin. Buktikan galat skala dengan tes.
3. `map-format`: format chunk, pembangun mesh bersama untuk game dan GLB.
4. `map-builder`: data contoh ditulis sebagai OSM XML dan GeoTIFF, lalu melewati jalur yang sama dengan data asli nanti.
5. `vehicle-core`: suspensi, ban, mesin, gearbox, input. Dites dengan benda tegar kecil khusus tes.
6. `game`: streaming, mobil Jolt, kamera, HUD, reset, loading.
7. Autopilot headless menempuh seluruh jalan contoh di Godot asli, lalu melaporkan angkanya.

## Risiko terbesar

| Risiko | Akibat | Penanganan |
|---|---|---|
| Terrain menembus permukaan jalan, terutama di tikungan jepit | Mobil tersangkut, jalan hilang | Sel 2 m di dekat jalan, terrain dipaksa di bawah permukaan jalan, tes titik-per-titik |
| Celah di batas chunk | Mobil jatuh | Tinggi dihitung sebagai fungsi posisi global dan dikuantisasi di grid global, tes kesamaan persis |
| Hentakan saat chunk dimuat, terutama collision trimesh | Target 33 ms gagal | Collision dipecah menjadi petak kecil, ada batas waktu per frame, diukur |
| Floating origin mengganggu suspensi atau kamera | Mobil melompat | Pergeseran kelipatan 512 m, state halus disimpan dalam `f64`, dibandingkan di engine |
| Mobil merayap di tanjakan | Tidak bisa berhenti | Model ban dengan defleksi, sehingga gaya diam tidak butuh kecepatan |
| Rasa menyetir | Tidak nyaman | Tidak bisa dites otomatis. Parameter ada di file data, daftar cek untuk manusia |
| DEM asli berisi pohon dan bangunan | Jalan bergelombang | Profil jalan dihaluskan dan dibatasi. Perlu dievaluasi ulang di Milestone 2 |
