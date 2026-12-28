# Roadmap

Status: Milestone 0 dan 1 selesai. Yang asli dan sudah bisa dikendarai: Bakauheni sampai Bandar Lampung, Merak sampai Jakarta, Sitinjau Lauik, dan semua jalan tol serta jalan nasional di Jawa dan Sumatera. Merak dan Bakauheni dihubungkan feri. Isi Milestone 3 dan 4 dikerjakan di area contoh dan dipakai juga di ruas asli. Rasa menyetir, jalan kaki, suara, lalu lintas, penyeberangan, dan fps di RTX 2060 belum dicek manusia.

| Milestone | Isi | Status |
|---|---|---|
| 0. Fondasi | Workspace Rust, proyek Godot, dokumen | Selesai |
| 1. Mobil di jalan contoh | Map buatan 5 x 5 km, streaming chunk, SUV, kamera, HUD, loading | Selesai, menunggu cek manusia |
| 2. Bakauheni-Kalianda | Ruas asli pertama dari OSM dan Copernicus (D38), divalidasi terhadap sumber | Jadi dan lolos tes otomatis. Rasa menyetir dan fps belum dicek manusia |
| 3. Suasana | Vegetasi, bangunan, siang dan malam, hujan, suara, jalan kaki, tempat singgah, tidur di mobil, garasi, peta, mode foto, Menara Siger | Sebagian besar selesai. Menara Siger berdiri di Bakauheni, dan rumah khas Lampung, Banten, dan Sumatera Barat ada di antara rumah biasa |
| 3b. Kendaraan lain | MPV, SUV, sedan, jip, mobil jadul, minibus, bus, motor. Daftar dan angka di `VEHICLES.md` | Sepuluh mobil, tiga truk, dan tiga motor bisa dikendarai. Rasa menyetir belum dicek manusia |
| 3c. Sitinjau Lauik | Tanjakan Padang-Solok, jalan lama sebelum jalan layang | Jadi dan lolos tes otomatis. Rasa menyetir, lebar jalan, dan fps belum dicek manusia |
| 4. Lalu lintas | Mobil, truk, bus, motor, menyalip, lampu merah | Jalan di area contoh dan lolos tes otomatis. Rasa berkendara di antara mereka, suara, dan fps belum dicek manusia |
| 5. Feri dan dua pulau | Merak dan Bakauheni, tiga pilihan penyeberangan | Jalan di antara Merak dan Bakauheni asli dan di antara dua pulau contoh. Lolos tes otomatis: antre, parkir di dek, tiga pilihan, fast travel. Belum dicek manusia |
| 6. Perluasan | Lintas Sumatera, Trans Jawa, Pantura, jalur selatan, kota besar | Jadi dan lolos tes otomatis: Bakauheni sampai Bandar Lampung dan Merak sampai Jakarta dengan jalan sampai kelas tertier, dan semua jalan tol serta jalan nasional di Jawa dan Sumatera (D69). Di persimpangan rapat dalam kota masih ada tempat yang salah, lihat batasan. Belum dicek manusia |
| 7. Rilis | Workflow yang membangun game dan menghasilkan installer. Pemain tinggal mengunduh, memasang, dan bermain | Installer dan workflow jadi dan lolos uji otomatis di Windows. Peta rilis `maps-3` sudah terbit dan lolos uji (D106). Game `v0.1.1` dengan peta itu masih draf, dan belum dicoba manusia |

## Milestone 7: rilis

Diminta pemilik proyek 25 Desember 2026: hasil rilis berupa installer, tanpa pemain perlu membangun apa pun. Bentuknya di D79, cara merilis di `RELEASE.md`.

Diukur 25 Desember 2026.

| Yang diperiksa | Hasil | Cara |
|---|---|---|
| Installer uji dibangun dari kode, dipasang, dimainkan, dipasang ulang, dan dilepas di Windows | Lolos, seluruhnya sekitar 7 menit. Autopilot dengan game yang terpasang menempuh 1,7 km dari layar awal, juga di peta yang tadi diunduh installer | Workflow **Installer** di mesin `windows-latest` GitHub, tanpa GPU, isinya peta Sitinjau Lauik saja |
| Ukuran game tanpa peta | 457 MB terpasang, 288 MB installer uji | Sama |
| Peta Sitinjau Lauik yang dibangun di Windows dan di Linux | Sama persis | SHA-256 kelima file kemasan |
| Gagal mengunduh | Pemasangan dibatalkan dan folder dihapus bersih | Wine 9, server lokal dimatikan |
| Mulai, kembali ke layar awal, pindah peta, dan keluar | Lolos | `start_test.tscn`, headless di Linux |
| Perjalanan tersimpan sendiri dan dilanjutkan di tempat, arah, bensin, jam, dan cuaca yang sama | Lolos | `start_test.tscn`, headless di Linux |

Rilis peta `maps-1` dibuat 27 Desember 2026: lima peta, 9,65 GB, dibangun GitHub dari commit afcd966. Yang diuji adalah file yang diunduh dari rilis itu, bukan hasil bangun sendiri.

| Peta | Tes peta di GitHub | Rute autopilot | Melenceng paling jauh |
|---|---|---|---|
| Sitinjau Lauik | 4 dari 4 | 2 dari 2, 34 km | 1,13 m |
| Bakauheni | 4 dari 4 | 9 dari 9, 284 km | 1,87 m |
| Merak-Jakarta | 4 dari 4 | 18 dari 18, 394 km | 1,78 m |
| Jawa | 4 dari 4 | 26 dari 26, 2.092 km | 1,75 m |
| Sumatera | 4 dari 4 | 20 dari 20, 1.204 km | 1,71 m |

Caranya: headless `--fixed-fps 60` di mesin cloud 4 inti. Batasnya 1,5 m, atau 2,5 m di bawah 20 km/jam. Dua titik mulai di Jawa dan dua di Sumatera ternyata menempuh jalur yang sama. Feri antara Merak dan Bakauheni di peta rilis lulus 4 dari 4, bagian `real` dan `travel` dari kedua pelabuhan.

Rilis peta `maps-3` dibuat 28 Desember 2026 dari commit e50ba0c: 49 file, 9,26 GB. Diuji dengan cara yang sama, ditambah mobil uji di semua lajur yang menuju tiap tempat bercacat (D106).

| Peta | Tes peta di GitHub | Rute autopilot | Melenceng paling jauh | Lintasan di tempat bercacat |
|---|---|---|---|---|
| Sitinjau Lauik | 4 dari 4 | 2 dari 2, 34 km | 1,13 m | tidak ada cacat |
| Bakauheni | 4 dari 4 | 9 dari 9, 283 km | 1,87 m | 14 dari 14 |
| Merak-Jakarta | 4 dari 4 | 17 dari 17, 392 km | 1,69 m | 343 dari 343 |
| Jawa | 4 dari 4 | 24 dari 24, 1.275 km | 1,76 m | 217 dari 217 |
| Sumatera | 4 dari 4 | 24 dari 24, 1.112 km | 1,72 m | 129 dari 132 |

Tiga lintasan yang tidak lolos di Sumatera sampai ke ujung, tetapi melewati batas penyimpangan: dua di putaran balik Jambi dan satu dekat Pagar Alam (lihat batasan).

Draf `v0.1.0` dibuat 27 Desember 2026 dari commit 75bbef3. Installernya 1,12 GB dengan tiga peta di dalamnya. Di Windows milik GitHub, pilihan **Ringkas** dipasang, game menempuh 1,7 km di Sitinjau Lauik, lalu dipasang ulang dan dilepas dengan bersih. Pilihan **Lengkap** belum dicoba dengan peta Jawa dan Sumatera yang asli: alamat semua filenya diperiksa, dan pengunduhannya diuji dengan peta kecil.

Draf `v0.1.1` dibuat 28 Desember 2026 dari commit c6c03eb, 1,08 GB, dengan peta `maps-3`. Uji yang sama di Windows milik GitHub lolos. Installer dari draf itu juga dipasang di Wine 9 di mesin cloud dengan pilihan **Lengkap**: 8,49 GB peta Jawa dan Sumatera terunduh dari rilis dan lolos pemeriksaan SHA-256, lama seluruhnya 161 detik di jaringan mesin itu. Dari peta yang terpasang, autopilot (game versi Linux) menempuh 20,3 km di Jawa dan 6 km di Sumatera. Pemasangan ulang tidak mengunduh apa pun lagi, dan pelepasan menghapus foldernya sampai bersih.

**Yang masih perlu:**

- Rilis pertama: draf `v0.1.1` menggantikan draf `v0.1.0`, dan diterbitkan pemilik proyek setelah mencobanya. Isinya yang baru: gedung tinggi di kota besar, dua belas tengara, sungai dan danau, sopir, nomor pelat sendiri, dan nama daerah.
- Coba installer di Windows sungguhan dengan GPU: jendela installer, ukuran unduhan, gambar, dan suara. Mesin GitHub tidak punya GPU, jadi di sana game hanya dijalankan tanpa layar.
- Sebelum rilis umum: tinjau nama mobil asli di teks "real life".
- Tanda tangan digital installer, kalau peringatan Windows SmartScreen mau dihilangkan. Sertifikatnya berbayar.

## Rencana Milestone 0 dan 1

1. Sambungkan Rust dan Godot, kunci versi.
2. `geo`: proyeksi, chunk, floating origin. Buktikan galat skala dengan tes.
3. `map-format`: format chunk, pembangun mesh bersama untuk game dan GLB.
4. `map-builder`: data contoh ditulis sebagai OSM XML dan GeoTIFF, lalu melewati jalur yang sama dengan data asli nanti.
5. `vehicle-core`: suspensi, ban, mesin, gearbox, input. Dites dengan benda tegar kecil khusus tes.
6. `game`: streaming, mobil Jolt, kamera, HUD, reset, loading.
7. Autopilot headless menempuh seluruh jalan contoh di Godot asli, lalu melaporkan angkanya.

## Sitinjau Lauik

Diminta pemilik proyek. Dibuat dari OSM dan Copernicus, dengan keputusan di D42 sampai D44.

- Isi: 16,9 km jalan Padang-Solok di sekitar 0,952° LS 100,504° BT ([Wikipedia](https://id.wikipedia.org/wiki/Sitinjau_Lauik)), termasuk Panorama 1 dan 2. Jalannya versi sebelum jalan layang, data Desember 2026.
- Yang mengikuti sumber: letak jalan, jumlah lajur, tinggi tanah, letak bangunan, dan empat garis pagar.
- Yang perkiraan: lebar jalan, pelebaran di tikungan, sisa pagar, dan hutan yang belum dipetakan.
- Banyak media menulis 45 derajat. Itu sama dengan 100% dan tidak cocok dengan 26% yang disebut Antara.
- Yang belum ada: tempat pandang Panorama, pemandu lalu lintas di tikungan, dan truk mogok.
- Kalau DEMNAS bisa didapat, tinggi di tikungan sempit bisa diperiksa lagi (titiknya sekitar 8 m, Copernicus sekitar 30 m).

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

## Hasil ukur Milestone 1

Diukur 23 Desember 2026 di mesin cloud 4 inti, RAM 15 GB, **tanpa GPU**, build dev.

| Yang diukur | Hasil | Cara |
|---|---|---|
| Jalan ditempuh | 12,4 km per arah, dua arah, 0 langkah menembus jalan, roda tidak pernah lepas | `--drive-test` headless, 120 langkah fisika per detik |
| Pergeseran origin | 4 kali per arah. Perubahan suspensi di langkah itu paling besar 0,26 mm, tidak lebih besar dari 24 langkah sebelumnya | Sama |
| Dengan dan tanpa pergeseran | Jejak berbeda paling jauh 9 cm setelah 12,4 km | `--origin-distance=100000` |
| Berhenti di tanjakan 18,1% | Tidak bergerak dalam 12 detik | `--drive-test --other-way` |
| Kerja streaming di thread utama | Terlama 12,6 ms dalam satu frame, dengan tiga tes berjalan bersamaan | Headless, tanpa kerja kartu grafis |
| Beban gambar | 117 draw call, 0,81 juta segitiga, 202 MB memori video | 1080p, Vulkan perangkat lunak |
| RAM puncak | 193 MB headless, 964 MB dengan Vulkan perangkat lunak | Peak RSS |

**Belum bisa diukur di sini:** 60 fps di 1080p dan hentakan di bawah 33 ms pada laptop gaming.

## Hasil ukur Milestone 2

Diukur 24 Desember 2026 di mesin cloud yang sama, **tanpa GPU**, di ruas Bakauheni-Kalianda.

| Yang diukur | Hasil | Cara |
|---|---|---|
| Garis jalan jadi terhadap OSM | 298 km. Selisih mendatar: median 0,14 m, 95% di bawah 1,04 m, 99% di bawah 2,00 m, terbesar 6,36 m | Titik tiap 5 m, tes `roads_lie_where_the_map_has_them` |
| Jalan OSM yang tidak dibuat | 0,6%, satu jalan yang tidak tersambung | Sama |
| Persilangan tidak sebidang | 34, beda tinggi terkecil 6,5 m | `report.txt` |
| Bangunan | 21.141 berdiri. Dilewati: 1.379 terlalu kecil, 1.694 menutup jalan atau bangunan lain, 803 di tanah miring, 341 terlalu besar | `report.txt` |
| Tanah menembus jalan, celah antar-chunk, bangunan di jalan | 0 | `real_region.rs` |
| Autopilot | 65,5 km rute terpanjang, dan 9,4 km dengan cabang terakhir di setiap simpangan, tidak pernah jatuh. Suspensi mentok 19 langkah | `--drive-test` headless, dibagi empat |
| Lama build | 48 detik, RAM puncak 498 MB, 1.467 chunk, 72 MB | Build release, 4 inti. Dua build menghasilkan file yang sama persis |
| Beban gambar | 239 sampai 688 draw call, 0,60 sampai 1,77 juta segitiga | Kualitas rendah, sembilan sudut pandang, tanpa lalu lintas |

**Belum diukur:** fps dan hentakan pada GPU sungguhan.

## Hasil ukur Milestone 6, tahap Bakauheni-Panjang

Diukur 24 Desember 2026 di mesin cloud yang sama, **tanpa GPU**. Region ini menggantikan Bakauheni-Kalianda, jadi tabel Milestone 2 di atas menggambarkan peta yang lama.

| Yang diukur | Hasil | Cara |
|---|---|---|
| Garis jalan jadi terhadap OSM | 818 km. Selisih mendatar: median 0,10 m, 95% di bawah 0,81 m, 99% di bawah 1,85 m. Terbesar 25 m di samping penggal jalan yang tidak dibuat | Tes `roads_lie_where_the_map_has_them` |
| Jalan OSM yang tidak dibuat | 0,2% | Sama |
| Persilangan tidak sebidang | 62, beda tinggi terkecil 6,3 m | `report.txt` |
| Bangunan | 78.481 berdiri. Dilewati: 7.098 terlalu kecil, 4.015 menutup jalan atau bangunan lain, 2.108 di tanah miring, 1.312 terlalu besar | `report.txt` |
| Tanah menembus jalan, celah antar-chunk, bangunan atau pagar di jalan | 0 | `real_region.rs` |
| Tinggi lajur terhadap aspal | Selisih paling besar 0,15 m, kecuali di 593 dari 1,6 juta titik yang berada di bahu dalam belokan | Tes `there_is_road_under_every_lane` |
| Autopilot, rute terpanjang | 195 km, tidak pernah jatuh | `--drive-test --other-way` headless, dibagi empat bagian yang saling tumpang tindih |
| Autopilot, dari jalan tol | 38,8 km ke utara, dan 119,9 km dimulai dari jalur sebaliknya. Tidak pernah jatuh | `--drive-test --start`, yang kedua dibagi empat |
| Lama build | 142 detik, RAM puncak 1,3 GB, 4.754 chunk, 218 MB | Build release, 4 inti |
| Beban gambar | 342 sampai 386 draw call, 1,3 sampai 1,8 juta segitiga | Kualitas rendah, tiga tempat, tanpa lalu lintas |

**Belum diukur:** fps dan hentakan pada GPU sungguhan.

## Hasil ukur Milestone 6, tahap Merak-Jakarta

Dibangun ulang dan diukur 26 Desember 2026 setelah D91, di mesin cloud yang sama, **tanpa GPU**. Region ini menggantikan Merak-Balaraja.

| Yang diukur | Hasil | Cara |
|---|---|---|
| Garis jalan jadi terhadap OSM | 5.329 km. Selisih mendatar: median 0,06 m, 95% di bawah 1,09 m, 99% di bawah 4,97 m, terbesar 24,99 m. 0,1% tidak dibuat | Tes `roads_lie_where_the_map_has_them` |
| Persilangan dengan ruang di bawah 6 m | Tidak ada dari 2.265, yang terkecil 6,4 m. Sebelum D86 satu setinggi 5,9 m, dan sebelum D59 235 di antara jalan tol sampai primer | `report.txt` |
| Tempat yang masih salah | 82 setelah D94. 97 setelah D91. 104 setelah D87. 146 setelah D86. 194 setelah D85, sejak tes juga menghitung dinding samping jalan dan simpangan selebar mobil. Dengan cara hitung lama 172 setelah D85, 169 setelah D84, 171 setelah D83, dan 216 setelah D77. D85 membetulkan simpang susun Cilincing, tetapi menambah lima dinding rendah di jalan masuk dan keluar tol layang. Sebelumnya 458, hampir semuanya di simpang susun Jakarta: 167 undakan di aspal, 92 celah tipis di bawah lajur, 79 pagar melintang lajur, 67 tanah menembus aspal, 35 pagar atau benda di aspal, 18 di gerbang tol atau rambu | Tes `everything_fits_together` |
| Autopilot | Setelah D94: 18 dari 18 rute lulus, 394 km, melenceng paling jauh 1,78 m pada 11 km/jam. Setelah D93 semua 392 gardu tol dilewati, dan 1.472 dari 1.472 uji lulus. Setelah D91: 15 dari 15 rute lulus, 345 km, melenceng paling jauh 1,76 m. Rute dari Serang sejauh 86,1 km sampai di dekat pelataran Merak. Setelah D87: 17 dari 17 rute lulus, 311 km, melenceng paling jauh 1,68 m di tikungan 12 km/jam. Rute pendek 250 m di setiap lajur yang melewati tempat salah: 23 dari 136 macet dan 10 keluar lajur, di 9 tempat (lihat batasan). Sebelumnya: 35,2 km dari Balaraja ke arah barat dan 36,1 km dari Merak ke arah timur lulus. Setelah D77: dari Tanjung Priok 9,1 km lulus (melenceng paling jauh 1,17 m). Setelah D83: dari Kota 78,0 km lulus sampai batas timur peta, tempat game memutar balik mobil (1,54 m, di tikungan 12 km/jam). Setelah D86: 15 dari 15 rute di Jakarta lulus, 296 km, termasuk tol layang Cawang-Priok di kedua arah, simpang susun Cilincing, dan terowongan Matraman. Melenceng paling jauh 1,69 m, di tikungan 12 km/jam | `--drive-test --start` headless |
| Pindah pulau | 3,5 ms, frame terpanjang di sekitarnya 12,8 ms, sambil peta lain dibangun di mesin yang sama | `ferry_test --part=short` |
| Lama build | 407 detik. RAM puncak 3,3 GB | Build release, 4 inti |

Bakauheni-Panjang dan Sitinjau Lauik dibangun ulang dengan cara yang sama dan diperiksa dengan tes yang sama: 11 dan 0 tempat yang salah.

**Belum diukur:** fps dan hentakan pada GPU sungguhan.

## Hasil ukur Milestone 6, Bandar Lampung

Diukur 24 Desember 2026 di container 4 inti tanpa GPU. Region `bakauheni` kini mencakup kota Bandar Lampung.

| Yang diukur | Hasil | Cara |
|---|---|---|
| Isi | 6.874 chunk, 212.401 bangunan | `report.txt` |
| Garis jalan terhadap OSM | 1.446,2 km. Selisih mendatar: median 0,09 m, 95% di bawah 0,85 m, 99% di bawah 2,60 m, terbesar 24,75 m di samping jalan yang tidak dibuat. Tidak dibuat: 0,2% | Tes `real_region` |
| Tempat yang salah (undakan, tanah atau pagar di lajur, dan sejenisnya) | 39. Setelah D72, D74, dan D77: 16. Setelah D86: 14. Setelah D87: 12. Setelah D91: 11, diukur 26 Desember 2026 | Sama. Jumlah ini jadi batas atas tes |
| Autopilot di dalam kota | 9 dari 9 rute selesai di peta setelah D93, 284 km, melenceng paling jauh 1,87 m, dan 62 dari 62 uji ke semua gardu tol lulus. Setelah D91 10 dari 10, 385 km. Setelah D87 9 dari 9, 283 km: 2,7, 5,9, 10,9, 21,6, 30,2, 34,9, 41,4, 65,7, dan 70,2 km. Penyimpangan terbesar dari tengah lajur 1,86 m, di tikungan 11 km/jam. Sebelum D77 hanya 1 dari 5 rute selesai. Diukur 26 Desember 2026 | `--drive-test` headless |
| Lama build | 87 detik, RAM puncak 1.334 MB | Build release |

## Hasil ukur Milestone 6, seluruh Jawa

Region `java`: jalan tol dan jalan nasional dari Merak sampai Banyuwangi, lewat Trans Jawa, Pantura, tengah, dan selatan. Dibangun ulang dan diukur 26 dan 27 Desember 2026 di container 4 inti tanpa GPU, setelah D93.

| Yang diukur | Hasil | Cara |
|---|---|---|
| Isi | 68.466 chunk, 3,1 GB. 6.155.012 bangunan dari peta, 900 SPBU, 366 persimpangan berlampu, 16.836 rambu, 603 arah gerbang tol | `report.txt` |
| Garis jalan terhadap OSM | 13.208,3 km (tiap arah dihitung sendiri bila terpisah di OSM), termasuk pesisir selatan (D81). Selisih mendatar: median 0,07 m, 95% di bawah 0,79 m, 99% di bawah 3,28 m, terbesar 24,97 m. Tidak dibuat: 0,5%, terutama tol yang di OSM belum dibuka (Probolinggo-Banyuwangi dan Yogyakarta-Bawen) | Tes `real_region` |
| Tempat yang salah | 64 setelah D94. 110 setelah D91. 132 setelah D86. 157 setelah D85, sejak tes juga menghitung dinding samping jalan dan simpangan selebar mobil. Dengan cara hitung lama 145 setelah D83, 188 setelah D77, dan 390 sebelum D72, D74, dan D75. 5 di antaranya dihitung sebagai tanah di bawah lajur, karena aspal miring atau berundak di simpang | Sama. Jumlah ini jadi batas atas tes |
| Autopilot | 30 dari 30 rute selesai, 2.467 km, di peta setelah D93. 26 di antaranya, 2.072 km, diulang di peta setelah D94 dan semuanya lulus. Rutenya: Cawang 285,0 dan 38,3 km, Depok 278,6 dan 54,2 km, Tulungagung 94,7 dan 113,7 km, Malang selatan 114,2 dan 97,9 km, Tegal 112,7 km, Kulon Progo 96,0 dan 59,1 km, Bantul 90,4 km, Karawang 78,6 km, Semarang 76,5 km, Nganjuk 66,9 km, Cisumdawu 65,7 dan 23,8 km, Kebumen 133,7, 130,1, 76,8, dan 74,4 km, Gombong 117,6 dan 69,5 km, Probolinggo 45,9 km, Jakarta 15,4, 20,0, dan 34,2 km, dan Porong 3,3 km. Sebagian ruasnya tumpang tindih. Penyimpangan terbesar dari tengah lajur 1,68 m, di Kulon Progo pada 13 km/jam. Mobil miring paling jauh 27° di jembatan Jalan Raya Bogor di atas jalan tol. Semua 1.395 gardu tol dilewati mobil, 1.579 dari 1.579 uji lulus. Bus lulus 91 dari 91 uji di gerbang yang paling sempit. Uji pendek di setiap lajur menuju 49 tempat: 463 dari 478 lulus di peta setelah D93. Tiga tempat yang memacetkan mobil dibetulkan di D94, dan 34 dari 34 uji di sana lulus. Yang tersisa ada di batasan | `--drive-test` headless, `--start` di tiap tempat |
| Lama build | 45 menit 45 detik. RAM puncak 7,69 GB. Dua mesin menghasilkan file yang sama persis | Build release |
| RAM game saat memuat | Puncak 961 MB | Headless |

**Belum diukur:** fps pada GPU sungguhan. Kota lain dan simpang susun di dalam Jakarta tidak dicoba satu per satu.

## Hasil ukur Milestone 6, seluruh Sumatera

Region `sumatra`: jalan tol dan jalan nasional dari Bakauheni sampai Banda Aceh, lewat Lintas Timur, Tengah, dan Barat. Dibangun ulang dan diukur 27 Desember 2026 di container 4 inti tanpa GPU, setelah D93.

| Yang diukur | Hasil | Cara |
|---|---|---|
| Isi | 112.013 chunk, 5,6 GB. 2.047.020 bangunan dari peta, 591 SPBU, 59 persimpangan berlampu, 30.599 rambu, 154 arah gerbang tol. 12 titik gerbang tol tidak muat dan tidak dibuat | `report.txt` |
| Garis jalan terhadap OSM | 15.548,6 km (tiap arah dihitung sendiri bila terpisah di OSM). Selisih mendatar: median 0,10 m, 95% di bawah 0,88 m, 99% di bawah 2,15 m, terbesar 24,96 m di Palembang. Tidak dibuat: 0,1%. Delapan bagian jalan yang tidak tersambung ke jaringan utama (321,5 km) juga tidak dibuat dan tidak masuk hitungan ini | Tes `real_region` |
| Tempat yang salah | 40 setelah D93. 42 setelah D91. 46 setelah D86. 62 setelah D77, dan 144 sebelum D72, D74, dan D75. 35 di antaranya tepi aspal yang menggantung 3 m atau lebih di atas tanah | Sama. Jumlah ini jadi batas atas tes |
| Autopilot | 20 dari 20 rute selesai, 1.204 km, di peta setelah D93, dan 792 dari 792 uji ke semua 315 gardu tol lulus: Bengkulu 125,9 dan 121,5 km, Bukittinggi 86,1 km (tiga kali, dengan pilihan cabang atau lajur mulai berbeda), Aceh Barat 83,2 km, Pekanbaru 80,3 km, Langsa 77,1 dan 71,6 km, Bireuen 69,6 km, Idi 69,4 km, Jambi 62,1 dan 0,7 km, Mesuji 57,3 km (tol), Bandar Lampung 43,5 dan 5,8 km, Medan 37,9 dan 7,8 km, dan Palembang 25,2 dan 6,5 km. Sebagian ruasnya tumpang tindih. Penyimpangan terbesar dari tengah lajur 1,71 m, di Medan pada 12 km/jam. Uji 500 m di setiap lajur menuju 40 tempat rawan: 288 dari 292 lulus. Empat sisanya melebar 2,4 m di satu tikungan dekat Jambi dan tetap sampai. 31 titik mulai yang jaraknya kurang diulang lebih jauh: 58 dari 62 lulus, dua macet di tikungan jepit dekat Pagar Alam, dan dua melebar 2,3 m dekat Sibolga | `--drive-test` headless, `--start` di tiap kota |
| Lama build | 70 menit. RAM puncak 9.064 MB. Build paling cepat 53 menit | Build release |
| Feri antara region `java` dan `sumatra` | Pindah pulau 11,3 ms ke Sumatera dan 3,4 ms ke Jawa. Frame terpanjang di sekitarnya 15,8 dan 7,1 ms | `--part=short`, headless |

**Belum diukur:** fps pada GPU sungguhan.

## Hasil ukur Sitinjau Lauik

Diukur 24 Desember 2026 di mesin cloud yang sama, **tanpa GPU**.

| Yang diukur | Hasil | Cara |
|---|---|---|
| Garis jalan jadi terhadap OSM | 28,4 km. Selisih mendatar: median 0,11 m, 95% di bawah 0,68 m, 99% di bawah 1,08 m. Terbesar 23 m di samping penggal jalan yang tidak dibuat | Tes `roads_lie_where_the_map_has_them` |
| Jalan OSM yang tidak dibuat | 4,7%, semuanya penggal satu jalan kampung yang hanya tersambung lewat jalan kecil | Sama |
| Tanjakan jembatan Panorama 1 sampai Panorama 2 | 4,8 km, naik dari 393 ke 865 m. 2,2 km di atas 10%, 0,65 km di atas 15%, paling curam 21,8% di garis tengah (rata-rata 20 m) | `cargo run --example climb` |
| Berhenti di tanjakan 23,6% di lajur | Raizan dan bus tidak bergerak, truk tiga sumbu bergeser 4,5 mm dalam 12 detik | `--drive-test` headless |
| Autopilot | 16,9 km naik dan 13,6 km turun dengan mobil, dibagi beberapa bagian. Bus dan truk tiga sumbu naik dan turun lewat tikungan Panorama 1 dan 2. Penyimpangan dari lajur di tikungan jepit paling besar 1,58 m (bus) | Sama |
| Lalu lintas padat di tikungan | Lolos dari dua titik mulai | `traffic_test.tscn` |
| Tanah menembus jalan, celah antar-chunk, bangunan atau pagar di jalan | 0. Jarak terkecil tanah ke permukaan jalan 4,9 cm | `real_region.rs` |
| Bangunan dan pagar | 5.006 bangunan, 4,2 km pagar | `report.txt` |
| Lama build | 8,8 detik, RAM puncak 165 MB, 184 chunk, 13 MB | Build release. Dua build menghasilkan file yang sama persis |

**Belum diukur:** fps dan hentakan di hutan lebat pada GPU sungguhan.

## Hasil ukur Milestone 4

Diukur 23 Desember 2026 di mesin cloud yang sama, **tanpa GPU**, build dev, di map contoh.

| Yang diukur | Hasil | Cara |
|---|---|---|
| Kendaraan saling menyentuh | 0 di 24 seed, truk ikut serta, masing-masing 11,6 menit waktu game di seluruh jalan contoh | `cargo test -p traffic-core`, 48 kendaraan, `SEED=1..24` |
| Menyalip | 8 sampai 27 kali per seed. Yang paling lama berdiri: 39 sampai 53 detik, di lampu merah atau antrean | Sama |
| Kerja otak lalu lintas | 5,8 sampai 7,2 detik untuk 20.793 langkah, sekitar 0,3 ms per langkah termasuk pemeriksaan tes | Sama, empat tes bersamaan |
| Mobil pemain parkir di lajur, lalu menabrak kendaraan lain | Lolos di 10 seed | `traffic_test.tscn`, kepadatan Ramai |
| Selisih tinggi roda dan jalan | Sampai 2,5 cm | Sama |
| Beban gambar di kampung, Kosong lalu Ramai | 332 lalu 633 draw call, 1,04 lalu 2,07 juta segitiga | 720p, kualitas rendah, satu sudut pandang |
| Menyiapkan model kendaraan lain saat loading | 3,3 detik untuk 13 jenis | Mesin sedang sibuk; truk belum termasuk |

**Belum diukur:** fps dan hentakan dengan lalu lintas di GPU sungguhan.

## Hasil ukur Milestone 5

Diukur 24 Desember 2026 di mesin cloud yang sama, **tanpa GPU**, build dev, di dua pulau contoh.

| Yang diukur | Hasil | Cara |
|---|---|---|
| Jarak kedua pelabuhan | 28,07 km | Tes `map-builder` |
| Lama penyeberangan waktu nyata | 110 menit waktu game | `ferry_test.tscn`, `--part=real`, waktu dipercepat |
| Menunggu di antrean di belakang 7 kendaraan sampai jalur dipanggil | 56 detik | `--part=queue` |
| Hentakan saat pindah pulau | 0,2 ms sejak D48 (sebelumnya 6,5 sampai 17,5 ms), tanpa kerja kartu grafis | `--part=short`, headless |
| Beban gambar di pelabuhan, malam, 9 kendaraan antre | 568 draw call, 3,67 juta segitiga | Kualitas rendah, lalu lintas Ramai, satu sudut pandang |
| Beban gambar kapal dari luar di laut | 149 draw call, 0,94 juta segitiga | Kualitas rendah, satu sudut pandang |

**Belum diukur:** fps di pelabuhan dan di kapal pada GPU sungguhan. Pemandangan pelabuhan adalah yang terberat sejauh ini.

### Merak dan Bakauheni asli

Diukur 24 Desember 2026 di mesin yang sama, **tanpa GPU**.

| Yang diukur | Hasil | Cara |
|---|---|---|
| Garis jalan Merak terhadap OSM | 32,2 km. Selisih mendatar: median 0,10 m, 95% di bawah 0,54 m, 99% di bawah 0,81 m, terbesar 1,95 m. Tidak dibuat: 0,2% | Tes `roads_lie_where_the_map_has_them` |
| Dari pelataran ke jalan umum dan kembali | Bisa sampai 25,5 km dari Bakauheni dan 5,1 km dari Merak (jarak lurus) | Tes `lanes_lead_into_the_yards_and_out_of_them` |
| Autopilot Merak | 20,9 km dan 16,9 km (cabang terakhir di setiap simpangan), keluar pelataran 5,8 km, lewat gerbang 4,8 km, gerbang truk 0,26 km. Tidak pernah jatuh | `--drive-test` headless |
| Autopilot keluar pelataran Bakauheni | 1,6 km, tidak pernah jatuh. Jalan masuk pelabuhan 1,4 km | Sama |
| Rute kapal | 28,6 km ke Merak, 28,4 km ke Bakauheni. Belokan tersempit 254 m, paling dekat 115 m dari daratan | Tes `the_ferry_keeps_clear_of_land` |
| Lama penyeberangan waktu nyata | 107 menit waktu game | `ferry_test.tscn`, `--part=real`, waktu dipercepat |
| Pindah pulau | 0,7 sampai 0,8 ms. Frame terpanjang di sekitarnya 3,7 sampai 5,9 ms, dan sampai 8,7 ms dengan empat tes bersamaan. Sebelum D48: 53 sampai 79 ms, frame terpanjang 83 sampai 87 ms | `--part=short`, headless, jadi tanpa kerja kartu grafis |
| Lajur yang terletak di luar aspal | 694 dari 588.993 titik di Bakauheni, 62 dari 71.814 di Merak, 14 dari 67.452 di Sitinjau Lauik | Tes `there_is_road_under_every_lane` |
| Pagar yang memotong lajur | 0 | Sama |
| Bangunan Merak | 11.432 berdiri. Dilewati: 1.912 terlalu kecil, 921 menutup jalan atau bangunan lain, 864 di tanah miring, 278 terlalu besar | `report.txt` |
| Lama build Merak | 8,7 detik, RAM puncak 498 MB, 164 chunk, 7 MB | Build release. Dua build menghasilkan file yang sama persis |
| Beban gambar | 96 sampai 637 draw call, 0,87 sampai 2,42 juta segitiga. Sebelum D48 sampai 1.589 draw call | Kualitas rendah, empat sudut pandang |

**Belum diukur:** fps di kedua pelabuhan pada GPU sungguhan.

## Batasan yang sudah diketahui

- Merak dan Bakauheni: hanya satu dermaga per pelabuhan. Dermaga lain, gerbang tol, lapangan parkir, dan gedung terminal asli tidak ada. Jalan antara gerbang dan pelataran sebagian buatan (D45).
- Di pelabuhan, badan dua kendaraan yang mengantre kadang bersentuhan atau sedikit menembus saat berpindah lajur di dekat loket. Di tes feri itu terjadi pada 5 dari 75 benih acak (`--traffic-seed`). Jalan keluar pelabuhan juga masih bisa tertutup sementara kalau mobil yang berhenti di sana melintang, atau antreannya sudah penuh (D95).
- Tinggi gedung yang kosong di OSM ditebak dari luas tapaknya, hanya di pusat kota dan paling banyak 22 lantai. Tapak gedung selalu persegi panjang. Letak tiang lampu jalan kota tebakan (D100). Peta yang sudah terbit belum memilikinya.
- Mal, gudang, dan bangunan rendah lain yang sangat luas belum punya model, jadi tanahnya kosong (D100).
- Simpang susun bertingkat di Jakarta belum sempurna: ada celah tipis di antara jembatan, undakan kecil, dan beberapa pagar yang melintang (D58).
- Lebar bahu tol adalah nilai baku, bukan hasil ukur per ruas (D60).
- Banyak lebar jalan di Banten adalah perkiraan orang di OSM, bukan hasil ukur. Yang tidak masuk akal diganti nilai baku (D56).
- Di beberapa simpangan, lajur memotong sedikit bahu atau rumput di sisi dalam belokan. Beda tinggi tanahnya di sana di bawah 1,5 m.
- Lereng tanah di bawah ujung timbunan simpang susun Merak tampak bergerigi dari udara.

- Terowongan dibuat sebagai galian terbuka. Yang paling terlihat adalah terowongan tol Cisumdawu, yang di game berupa celah dalam di bukit (D72).
- Di simpangan yang rapat, letak jalan bisa bergeser sampai 3,6 m dari garis OSM supaya tidak saling menimpa (D72).
- Bakauheni-Panjang: jalan lokal dan gang tidak dibuat, jadi sebagian rumah berdiri tanpa jalan.
- Di batas area jalan berhenti begitu saja tanpa rambu. Mobil diputar balik di sana.
- Persimpangan yang sangat rapat di dalam kota belum rapi: ada undakan, pagar yang melintang, atau tanah di atas aspal. Tes peta jadi menemukan 3 tempat di peta Bakauheni, 80 di Merak-Jakarta, 56 di Jawa, dan 38 di Sumatera. Mobil uji sudah melewati semua tempat itu di setiap lajur dan tidak ada yang tersangkut (D106), tetapi undakannya terasa, dan ada badan jalan lain yang tampak menonjol. Tombol reset mengembalikan mobil ke jalan.
- Tempat yang masih membuat mobil autopilot oleng 15 sampai 22° tanpa keluar lajur: Pondok Indah (-6.264, 106.784), Tangerang (-6.124, 106.655), dekat Bintaro (-6.282, 106.727), Kebon Jeruk (-6.185, 106.783), Kota Tua (-6.138, 106.814), dan Jalan Pasar Minggu Raya (-6.286, 106.844).
- Putaran balik di Jalan Soekarno-Hatta, Jambi (-1.632, 103.641) sangat sempit. Mobil autopilot melewatinya, tetapi melebar 2,4 m dari tengah lajur pada 21 km/jam.
- Di tikungan jepit dekat Pagar Alam (-3.993, 103.412) mobil autopilot melebar 1,6 m dari tengah lajur.
- Di pedalaman Aceh (4.257, 97.175) mobil autopilot oleng 17° dan melebar 1,9 m, tetapi jalan terus.
- Beberapa jalan pendek dari OSM ditinggalkan karena menutup jalan yang lebih penting atau tidak bisa dilewati: tanjakan dari Jalan Yos Sudarso di Kelapa Gading, putaran balik di Jalan Daan Mogot, Tangerang, penyeberangan ke Jalan Gubernur Bastari, Palembang, potongan buntu dekat Yogyakarta, dua cabang di Pondok Indah, dan jalan penghubung di samping Jalan MT Haryono, Cawang (D90, D91), lalu potongan 60 m di simpangan Jalan Sisingamangaraja, Bandar Lampung (D106). Alasannya tertulis di `overrides.toml` tiap peta. Jalan penghubung yang terlalu curam juga tidak dibuat, dan tercatat di `report.txt`.
- Di peta seluruh pulau beberapa jalan nasional berakhir sebelum jalan nasional berikutnya, karena sambungannya jalan provinsi atau kota. Di sana mobil diputar balik. Contohnya jalan lintas selatan di Malang dan di Kebumen. Di Sumatera delapan bagian, 321,5 km, tidak tersambung sama sekali dan tidak dibuat.
- Larangan belok dari OSM belum dipakai, jadi kendaraan lain bisa berbelok di tempat yang aslinya dilarang (D74).
- Peta seluruh pulau hanya berisi jalan tol dan jalan nasional. Jalan provinsi dan jalan kota tidak ada, dan bangunan hanya dibuat di dekat jalan yang ada.
- Bakauheni-Panjang: tinggi tanah berasal dari titik berjarak 30 m, jadi galian dan timbunan tol bisa lebih dalam dari aslinya (sampai sekitar 30 m di perbukitan, dan 51 m di satu jalan desa yang curam). Tiga simpangan melewati batas tanjakan kelas jalannya, paling besar 1,27 kali.
- Lebar dan jumlah lajur di OSM sering kosong. Nilai pengganti ditandai "perkiraan" di `report.txt`.
- Di luar batas area Sitinjau Lauik tidak ada data, jadi kota Padang di kejauhan tampak sebagai laut.
- Gerbang tol: jumlah gardu mengikuti jumlah lajur di OSM, jadi biasanya lebih sedikit dari aslinya. Tidak ada pembayaran, dan lalu lintas hanya melambat tanpa berhenti (D61).
- Rambu: tidak ada rambu gantung di atas jalan, dan tidak ada rambu larangan atau prioritas. Letak rambu tikungan perkiraan, dan patok kilometer teliti sampai sekitar 1 km (D62).
- Menara Siger dan rumah khas daerah: arah menara, terasnya, dan lampu malamnya tebakan. Jalan naik ke menara (way OSM 381413131) belum dibangun, jadi ke sana hanya bisa jalan kaki. Tipe rumah tiap bangunan juga tebakan.
- Tengara kota: hanya dua belas, dan hiasan serta lampunya tebakan (D104). Sungai dan danau hanya digambar di atas tanah yang tetap padat (D105).
- Jenis lahan dari OSM hanya ada untuk sebagian kecil area, dan sisanya ditebak dari tinggi dan lereng.
- Pejalan belum punya tubuh yang terlihat, dan tidak ada animasi memegang selang, makan, atau gerakan sholat selain gerak kamera.
- Isi rumah tidak ada. Yang bisa dimasuki hanya toilet, musholla, dan warung.
- Orang lain hanya ada di dalam dan di atas kendaraan: SPBU dan warung kosong, dan tidak ada pejalan kaki.
- Lalu lintas: tidak ada pindah lajur di jalan yang punya beberapa lajur per arah, motor tidak menyelip ke depan di lampu merah, dan jumlahnya perkiraan.
- Jam game adalah waktu matahari setempat, bukan WIB.
- Feri: kapal menunggu pemain dan tidak punya jadwal, kendaraan lain di kapal tidak punya penumpang yang turun, dan ruang penumpang tidak punya kegiatan.
- Di malam hari, cahaya lampu di langit-langit dek atas kapal tampak putus di antara dua lampu, karena disimpan per sudut model.
- Controller Xbox dan PlayStation hanya dites dengan event tiruan.
- Peralihan di tepi override bisa sedikit melewati batas tanjakan kelas jalan (13,5% dari batas 12% di contoh).
- Kesamaan hasil build antara Windows dan Linux baru dites di peta Sitinjau Lauik. Di sana kelima file kemasannya sama persis.
- Jolt kadang menulis "job system exceeded the maximum number of jobs" saat tes berjalan jauh lebih cepat dari waktu nyata. Hasil tes tidak berubah. Peringatan itu tidak muncul pada satu kali jalan waktu nyata selama 74 detik.
