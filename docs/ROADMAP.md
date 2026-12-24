# Roadmap

Status: Milestone 0 dan 1 selesai. Isi Milestone 3, 4, dan 5 dikerjakan lebih dulu di area contoh, karena Milestone 2 menunggu file OSM dan DEMNAS dari pemilik proyek. Rasa menyetir, jalan kaki, suara, lalu lintas, penyeberangan, dan fps di RTX 2060 belum dicek manusia.

| Milestone | Isi | Status |
|---|---|---|
| 0. Fondasi | Workspace Rust, proyek Godot, dokumen | Selesai |
| 1. Mobil di jalan contoh | Map buatan 5 x 5 km, streaming chunk, SUV, kamera, HUD, loading | Selesai, menunggu cek manusia |
| 2. Bakauheni-Kalianda | Ruas asli pertama dari OSM dan DEMNAS, divalidasi terhadap sumber | Menunggu file sumber |
| 3. Suasana | Vegetasi, bangunan, siang dan malam, hujan, suara, jalan kaki, tempat singgah, tidur di mobil, garasi, peta, mode foto, Menara Siger | Sebagian besar selesai di area contoh. Menara Siger dan rumah khas daerah menunggu map asli |
| 3b. Kendaraan lain | MPV, SUV, sedan, jip, mobil jadul, minibus, bus, motor. Daftar dan angka di `VEHICLES.md` | Sepuluh mobil, dua truk, dan tiga motor bisa dikendarai. Rasa menyetir belum dicek manusia |
| 3c. Sitinjau Lauik | Tanjakan Padang-Solok sebagai area pilihan pertama setelah ruas asli pertama jadi | Menunggu file sumber |
| 4. Lalu lintas | Mobil, truk, bus, motor, menyalip, lampu merah | Jalan di area contoh dan lolos tes otomatis. Rasa berkendara di antara mereka, suara, dan fps belum dicek manusia |
| 5. Feri dan dua pulau | Merak dan Bakauheni, tiga pilihan penyeberangan | Jalan di antara dua pulau contoh dan lolos tes otomatis: antre, parkir di dek, tiga pilihan, fast travel. Merak dan Bakauheni asli menunggu file sumber |
| 6. Perluasan | Lintas Sumatera, Trans Jawa, Pantura, jalur selatan, kota besar | Belum |

## Rencana Milestone 0 dan 1

1. Sambungkan Rust dan Godot, kunci versi.
2. `geo`: proyeksi, chunk, floating origin. Buktikan galat skala dengan tes.
3. `map-format`: format chunk, pembangun mesh bersama untuk game dan GLB.
4. `map-builder`: data contoh ditulis sebagai OSM XML dan GeoTIFF, lalu melewati jalur yang sama dengan data asli nanti.
5. `vehicle-core`: suspensi, ban, mesin, gearbox, input. Dites dengan benda tegar kecil khusus tes.
6. `game`: streaming, mobil Jolt, kamera, HUD, reset, loading.
7. Autopilot headless menempuh seluruh jalan contoh di Godot asli, lalu melaporkan angkanya.

## Sitinjau Lauik

Diminta pemilik proyek. **Belum ada di game.** Peta contoh hanya punya tikungan jepit buatan dengan tanjakan 18,1%, dan itu bukan Sitinjau Lauik.

- Letak: jalan Padang-Solok, Sumatera Barat, sekitar 0,952° LS 100,504° BT ([Wikipedia](https://id.wikipedia.org/wiki/Sitinjau_Lauik)). Area DEMNAS yang disarankan: 0,90° sampai 1,00° LS dan 100,42° sampai 100,60° BT.
- Acuan: tanjakan sampai sekitar 26% dan radius tikungan 15 sampai 16 m menurut [Antara](https://sumbar.antaranews.com/berita/725921/fly-over-sitinjau-lauik-akan-atasi-masalah-gradien-dan-radius-tikungan). Banyak media menulis 45 derajat, tetapi itu sama dengan 100% dan tidak cocok dengan angka tadi.
- Sudah siap: batas tanjakan bisa dinaikkan per ruas lewat `max_grade` di override. Raizan bisa berhenti dan jalan lagi di tanjakan 26% (tes `vehicle-core`, jalan kering).
- Dibutuhkan: OSM Sumatera (file yang sama dengan Milestone 2) dan lembar DEMNAS untuk ruas itu. Jarak titik DEMNAS sekitar 8 m, jadi tinggi di tikungan sempit perlu dicocokkan dengan sumber kedua.
- Risiko: jalan sedang direncanakan berubah (flyover atau pelebaran). Versi yang dibuat harus menyebut tahun datanya.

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
| Hentakan saat pindah pulau | 6,5 sampai 17,5 ms dalam 5 kali jalan, tanpa kerja kartu grafis | `--part=short`, headless |
| Beban gambar di pelabuhan, malam, 9 kendaraan antre | 568 draw call, 3,67 juta segitiga | Kualitas rendah, lalu lintas Ramai, satu sudut pandang |
| Beban gambar kapal dari luar di laut | 149 draw call, 0,94 juta segitiga | Kualitas rendah, satu sudut pandang |

**Belum diukur:** fps di pelabuhan dan di kapal pada GPU sungguhan. Pemandangan pelabuhan adalah yang terberat sejauh ini.

## Batasan yang sudah diketahui

- `.osm.pbf` belum bisa dibaca. Dikerjakan di Milestone 2.
- Terowongan belum memotong lereng di mulutnya.
- Jarak tinggi antara jalan yang bersilangan tanpa simpangan belum diperiksa.
- Semua sel di bawah 0 m dianggap laut. Tanah rendah di belakang tanggul akan salah.
- Jenis lahan ditebak dari tinggi dan lereng, belum dari OSM.
- Pejalan belum punya tubuh yang terlihat, dan tidak ada animasi memegang selang, makan, atau gerakan sholat selain gerak kamera.
- Isi rumah tidak ada. Yang bisa dimasuki hanya toilet, musholla, dan warung.
- Orang lain hanya ada di dalam dan di atas kendaraan: SPBU dan warung kosong, dan tidak ada pejalan kaki.
- Lalu lintas: tidak ada pindah lajur di jalan yang punya beberapa lajur per arah, motor tidak menyelip ke depan di lampu merah, dan jumlahnya perkiraan.
- Jam game adalah waktu matahari setempat, bukan WIB.
- Feri: kapal menunggu pemain dan tidak punya jadwal, kendaraan lain di kapal tidak punya penumpang yang turun, dan ruang penumpang tidak punya kegiatan.
- Di malam hari, cahaya lampu di langit-langit dek atas kapal tampak putus di antara dua lampu, karena disimpan per sudut model.
- Controller Xbox dan PlayStation hanya dites dengan event tiruan.
- Peralihan di tepi override bisa sedikit melewati batas tanjakan kelas jalan (13,5% dari batas 12% di contoh).
- Kesamaan hasil build antara Windows dan Linux belum dites.
- Jolt kadang menulis "job system exceeded the maximum number of jobs" saat tes berjalan jauh lebih cepat dari waktu nyata. Hasil tes tidak berubah. Peringatan itu tidak muncul pada satu kali jalan waktu nyata selama 74 detik.
