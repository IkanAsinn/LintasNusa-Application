# Lintas Nusa

Game menyetir santai di Jawa dan Sumatera dengan skala 1:1. Yang sudah ada: ruas asli **Bakauheni-Bandar Lampung** di Lampung (jalan tol, Trans Sumatera lama, dan Kalianda) dan **Merak-Jakarta** (tol dan jalan sampai kelas tertier di Banten utara, Tangerang, dan Jakarta) yang dihubungkan feri, **semua jalan tol dan jalan nasional di Jawa dan Sumatera** sebagai dua peta sepulau penuh, ruas asli **Sitinjau Lauik** di Sumatera Barat, dan dua pulau contoh **buatan** (bukan tempat asli) yang dihubungkan feri.

Game ini bukan alat latihan keselamatan dan bukan sumber kondisi jalan terkini.

## Untuk pemain

Unduh `LintasNusa-Setup-….exe` dari halaman [Releases](https://github.com/IkanAsinn/LintasNusa-Application/releases), lalu jalankan. Butuh Windows 10 atau 11 64-bit. Tidak perlu memasang program lain. Perjalanan tersimpan sendiri, dan bisa diteruskan lewat **Lanjutkan perjalanan** di layar awal. Cara rilis dibuat ada di [docs/RELEASE.md](docs/RELEASE.md).

Bagian di bawah ini untuk yang ingin membangun game dari kodenya.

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

Bangun map kedua pulau contoh:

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

### Ruas asli Bakauheni-Bandar Lampung dan Merak-Jakarta

Bahannya tidak ada di Git. Unduh sekali dengan dua perintah ini, sekitar 300 MB. File yang sudah ada dilewati:

```bash
cargo run --release -p map-builder -- fetch --source data/bakauheni
```

```bash
cargo run --release -p map-builder -- fetch --source data/merak
```

Sumbernya [OpenStreetMap France](https://download.openstreetmap.fr/extracts/asia/indonesia/) untuk jalan dan bangunan, dan [Copernicus DEM](https://registry.opendata.aws/copernicus-dem/) untuk tinggi tanah. Isi OpenStreetMap berubah tiap hari, jadi petamu bisa sedikit berbeda dari yang diuji di sini.

Bangun Bakauheni, sekitar satu menit di 4 inti:

```bash
cargo run --release -p map-builder -- build --source data/bakauheni --out data/build/bakauheni
```

Bangun Merak-Jakarta, sekitar enam menit dan 3,2 GB RAM di 4 inti. Feri butuh kedua folder ini berdampingan:

```bash
cargo run --release -p map-builder -- build --source data/merak --out data/build/merak
```

Main, mulai di dekat pelabuhan Bakauheni:

```bash
godot --path godot -- --map=../data/build/bakauheni
```

Main, mulai di kota Kalianda. `--start` menerima lintang dan bujur mana pun, dan memilih lajur terdekat:

```bash
godot --path godot -- --map=../data/build/bakauheni --start=-5.735,105.593
```

Main, mulai di jalan tol ke arah Bandar Lampung:

```bash
godot --path godot -- --map=../data/build/bakauheni --start=-5.60125,105.55361
```

Main, mulai di pelataran pelabuhan Bakauheni, siap naik feri ke Merak. `--port` berisi meter ke kanan, meter ke arah laut, dan arah hadap:

```bash
godot --path godot -- --map=../data/build/bakauheni --port=-12:-75:0
```

Main, mulai di Merak:

```bash
godot --path godot -- --map=../data/build/merak
```

Main, mulai di jalan tol ke arah Jakarta:

```bash
godot --path godot -- --map=../data/build/merak --start=-5.983657,106.032825
```

Main, mulai di jalan tol di Balaraja:

```bash
godot --path godot -- --map=../data/build/merak --start=-6.201728,106.499775
```

### Seluruh Jawa dan Sumatera

Dua peta ini berisi semua jalan tol dan jalan nasional di masing-masing pulau: Trans Jawa, Pantura, jalur selatan, Lintas Sumatera, dan tol Trans Sumatera yang sudah ada di OpenStreetMap. Jalan yang lebih kecil hanya ada di peta di atas. Keduanya terhubung lewat feri Merak-Bakauheni. Kamu bisa membangun salah satu saja, tetapi feri butuh dua-duanya.

Siapkan RAM 16 GB dan ruang disk kira-kira 10 GB. Jawa butuh sekitar 30 menit di 4 inti, Sumatera sekitar 55 menit. Tutup program besar lain dulu. Unduh dan bangun Jawa:

```bash
cargo run --release -p map-builder -- fetch --source data/java
```

```bash
cargo run --release -p map-builder -- build --source data/java --out data/build/java
```

Lalu Sumatera:

```bash
cargo run --release -p map-builder -- fetch --source data/sumatra
```

```bash
cargo run --release -p map-builder -- build --source data/sumatra --out data/build/sumatra
```

Main, mulai di tol Trans Jawa dekat Nganjuk. Koordinat lain di dekat jalan nasional juga bisa:

```bash
godot --path godot -- --map=../data/build/java --start=-7.5570,111.9000
```

### Ruas asli Sitinjau Lauik

Butuh OSM Sumatera Barat (39 MB) dan satu petak Copernicus (42 MB). Unduh ke `data/raw`:

```bash
cargo run --release -p map-builder -- fetch --source data/sitinjau
```

Bangun:

```bash
cargo run --release -p map-builder -- build --source data/sitinjau --out data/build/sitinjau
```

Main, mulai sekitar 3 km sebelum tikungan Panorama 1:

```bash
godot --path godot -- --map=../data/build/sitinjau
```

Main, langsung di tikungan Panorama 1:

```bash
godot --path godot -- --map=../data/build/sitinjau --start=-0.9515,100.5047
```

### Tombol

Di mobil:

| Keyboard | Xbox | PlayStation | Fungsi |
|---|---|---|---|
| W, S | RT, LT | R2, L2 | Gas, rem |
| A, D | Stik kiri | Stik kiri | Setir |
| Spasi | A | ✕ | Rem tangan |
| Q, E | LB, RB | L1, R1 | Gigi turun, naik. Di mode otomatis: berhenti dulu, lalu Q untuk mundur dan E untuk maju |
| M | X | □ | Otomatis atau manual |
| C | Y | △ | Kamera belakang atau kabin |
| B | Stik kanan | Stik kanan | Menoleh |
| L | B | ○ | Lampu |
| X | D-pad bawah | D-pad bawah | Wiper: mati, pelan, cepat. Tidak menyala sendiri |
| H | Tekan stik kiri | L3 | Klakson. Bus memakai telolet, dan bus lain di dekatmu menjawab |
| R | View | Create/Share | Kembali ke jalan terdekat. Mobil yang terguling, tenggelam, atau keluar peta kembali sendiri |
| **F** | **D-pad atas** | **D-pad atas** | **Menu kendaraan: keluar, tidur sampai pagi dan istirahat dua jam (tidak di motor), ganti dan kustom kendaraan, mode foto, peta besar** |
| N | lewat menu mobil | lewat menu mobil | Peta besar |
| P | lewat menu mobil | lewat menu mobil | Mode foto |

Jalan kaki:

| Keyboard | Xbox | PlayStation | Fungsi |
|---|---|---|---|
| W, A, S, D dan mouse | Stik kiri dan kanan | Stik kiri dan kanan | Jalan dan melihat |
| Shift | Tekan stik kiri | L3 | Lari |
| F | A | ✕ | Pakai pompa, toilet, tempat wudu, warung, atau masuk mobil |
| R | View | Create/Share | Kembali ke samping mobil |
| N | D-pad atas | D-pad atas | Peta besar |
| P | Y | △ | Mode foto |

Di mana saja: V atau D-pad kiri mengganti cuaca, T atau D-pad kanan memajukan satu jam, F4 mengganti kualitas grafis (di stik: D-pad bawah saat jalan kaki), F5 menyalakan atau mematikan blur gerak, F6 asap knalpot, F1 atau Start menampilkan bantuan.

**Blur gerak.** Jalan, pinggir jalan, roda, dan kendaraan lain mengabur sesuai gerakannya saat mobil melaju atau kamera digerakkan. Mobil sendiri tetap tajam. Nyala dari awal, dimatikan dengan F5 atau lewat menu mobil, dan pilihannya tersimpan.

**Asap knalpot.** Truk, bus, dan mobil diesel berasap hitam saat mulai jalan, saat gas diinjak dalam, dan di tanjakan, juga kendaraan lain di dekat pemain. Mobil bensin tidak. Nyala dari awal, dimatikan dengan F6 atau lewat menu mobil, dan pilihannya tersimpan.

**Bahasa.** Indonesia dan Inggris. Gantinya di menu awal atau menu mobil, dan pilihannya tersimpan.

SPBU contoh ada sekitar 200 m di depan titik mulai, di sisi kiri. Tiap mobil hanya menerima bahan bakarnya sendiri: solar, atau bensin 92 (real life: Pertamax). Raizan, Emperion, Hakobi, bus Tenryu Liner, dan ketiga truk memakai solar, sisanya bensin.

**Garasi.** Baris pertama mengganti kendaraan: Raizan, Kazeno, Emperion, Akari 7, Akatsuki RS, Ryusei GT, Yamaneko Trail, Tanuki 1500, minibus Hakobi, bus Tenryu Liner, truk Goriki 6, Goriki 16, dan Daitetsu 26, dan motor Suzume 125, Raiko 250RR, Ryujin 1000RR. Sebelum jalan, game bertanya apakah mau memilih dulu. Atas dan bawah memilih baris, kiri dan kanan mengganti isinya, mouse atau stik kanan memutar kamera. Ada sepuluh paket jadi, dari "Touge malam" yang rapi sampai "Norak maksimal", dan 15 bagian yang bisa diatur sendiri. Truk punya satu lagi: lukisan di belakang bak, dari kucing bos sampai astronot yang mudik. Ceper benar-benar menurunkan mobil dan mengeraskan suspensi, roda yang miring berlebihan mengurangi cengkeraman. Pilihan tersimpan untuk permainan berikutnya.

**Sopir.** Baris kedua garasi memilih siapa yang menyetir mobil, truk, dan bus: abang berkaus biru, pemuda berkaus merah, mbak berkuncir, kakek berbatik, atau sopir truk. Kamera mendekat ke jendelanya. Motor punya pengendara sendiri.

**Klakson.** Bus memakai telolet, dan garasi punya enam polanya untuk kendaraan apa pun. Untuk memakai suaramu sendiri, pilih "Klakson sendiri" di garasi lalu tekan Enter: folder data game terbuka. Taruh di sana file bernama `klakson.mp3`, `klakson.ogg`, atau `klakson.wav`, paling lama 30 detik. Tekan klakson sekali untuk memutar, sekali lagi untuk berhenti. File itu hanya ada di komputermu.

**Lalu lintas.** Mobil, motor, truk, dan bus lain ikut di jalan. Kepadatannya diganti di menu kendaraan: Kosong, Sepi, Sedang, atau Ramai. Mereka menyalip, memberi jalan di simpangan, dan berhenti di lampu merah. Jumlah dan perilakunya perkiraan, bukan data lalu lintas asli.

**Peta.** Peta kecil berbentuk petak di pojok kiri bawah berputar mengikuti arahmu, huruf U menunjuk utara, dan garis di bawahnya menunjukkan sisa bahan bakar. Peta besar menampilkan jalan, namanya, SPBU, musholla, toilet, dan pelabuhan.

**Feri.** Pelabuhan ditandai huruf F di peta. Masuk lewat loket, berhenti di salah satu jalur antrean, dan tunggu sampai lampu jalurnya hijau. Naik ke geladak, parkir, lalu tekan F untuk memilih: lewati dengan layar loading, versi singkat beberapa menit, atau waktu nyata sekitar 1 jam 50 menit. Di waktu nyata kamu boleh turun dari mobil dan naik ke dek atas, dan sisanya bisa dilewati kapan saja. Jam di game maju sama jauh di ketiga pilihan.

**Fast travel.** Pilih tujuan dari menu kendaraan. Jam di game maju sesuai perkiraan waktu tempuhnya.

**Mode foto.** Waktu berhenti dan kamera bisa terbang sampai 45 m dari pemain. Ada zoom, enam filter warna, dan latar buram. Foto disimpan ke folder "Lintas Nusa" di Pictures. Tempatnya ditulis di layar setelah foto diambil.

Controller dan setir USB belum pernah dicoba dengan alat asli, hanya dengan event tiruan. Untuk setir, ubah `lintas_nusa/input/steering_device` menjadi `wheel` di Project Settings.

## Tes

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

Peta asli diperiksa terhadap sumbernya, kalau filenya ada:

```bash
cargo test --release -p map-builder --test real_region -- --ignored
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

Ujung peta, mulai dekat batasnya. Mobil harus diputar balik ke jalan:

```bash
godot --headless --path godot --fixed-fps 60 -- --edge-test --map=../data/build/bakauheni --start=-5.290315,105.681712
```

Jalan kaki, isi solar, toilet, wudu, sholat, dan tidur:

```bash
godot --headless --path godot --fixed-fps 60 res://scenes/walk_test.tscn -- --hour=12.5 --park=FuelStation:-3:7.7
```

Garasi, peta, dan mode foto:

```bash
godot --headless --path godot --fixed-fps 60 res://scenes/garage_test.tscn
```

Kendaraan lain: mengikuti lajur, memutari mobil yang parkir, dan tabrakan:

```bash
godot --headless --path godot --fixed-fps 60 res://scenes/traffic_test.tscn -- --traffic=3
```

Pelabuhan dan feri. `--part` diisi `queue`, `short`, `real`, `skip`, atau `travel`:

```bash
godot --headless --path godot --fixed-fps 60 res://scenes/ferry_test.tscn -- --traffic=2 --hour=9 --part=short
```

Ukur fps dan hentakan di komputermu. Mobil jalan sendiri sekitar 3 menit dan menulis `frame_ms` ke `hasil.json`:

```bash
godot --path godot -- --drive-test --from=0.55 --to=0.75 --report=hasil.json
```

Opsi lain: `--quality=low|medium|high|ultra`, `--blur=on|off` (hanya untuk sekali jalan), `--hour=0..24`, `--weather=clear|cloudy|overcast|drizzle|rain|storm|mist`, `--wiper=slow|fast`, `--strike=DERAJAT,METER` (satu petir untuk gambar, dihitung dari arah pandang), `--time-speed=KALI`, `--clock=DETIK` (saat awal lampu lalu lintas), `--traffic=0..3` (kosong sampai ramai; tes tanpa opsi ini memakai 0), `--traffic-seed=ANGKA`, `--traffic-warm=DETIK` (lalu lintas berjalan dulu sebelum terlihat), `--no-hud`, `--map=FOLDER`, `--from=0..1`, `--to=0..1`, `--distance=METER` (uji autopilot berhenti setelah jarak ini), `--origin-distance=METER`, `--trace=FILE.csv`, `--screenshot=FILE.png`, `--frames=N` (gambar diambil setelah N frame), `--drawn=N` (hanya N frame terakhir yang digambar, supaya cepat), `--camera=cabin|high`, `--language=id|en`, `--look=NAMA_PAKET` (spasi ditulis `_`), `--menu`, `--garage`, `--big-map`, `--photo`. Untuk gambar di pelabuhan dan kapal, lihat penjelasan di awal fungsi `begin_in_port` di `crates/game/src/port_hooks.rs`.
