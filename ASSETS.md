# Aset

Setiap aset yang bukan kode wajib dicatat di sini sebelum masuk repo. Utamakan CC0.

| Nama | Lokasi | Sumber | Pembuat | Lisensi |
|---|---|---|---|---|
| Gambar layar loading, dua lapisan per adegan | `godot/assets/loading/` | Diambil dari game ini sendiri dengan `--layers`, dipotong dengan `tools/assets/loading_layers.py` | Proyek Lintas Nusa | CC0 |
| Ikon game | `godot/icon.svg`, `godot/icon.ico`, `tools/release/wizard.png` | Digambar untuk proyek ini. `icon.ico` dan `wizard.png` dirender dari `icon.svg`; garis putus-putusnya dihilangkan di ukuran 16 dan 24 | Proyek Lintas Nusa | CC0 |
| Tulisan "LINTAS NUSA" | `godot/assets/logo/title.svg` | Digambar untuk proyek ini. Hurufnya Barlow Condensed ExtraBold Italic dari [Google Fonts](https://github.com/google/fonts/tree/main/ofl/barlowcondensed), sebagai garis luar. File font tidak ikut di repo | Proyek Lintas Nusa; font: The Barlow Project Authors | CC0; font: SIL OFL 1.1 |
| Terjemahan Indonesia untuk jendela installer | `tools/release/Indonesian.isl` | [Inno Setup 6.7.4, terjemahan tidak resmi](https://github.com/jrsoftware/issrc/blob/is-6_7_4/Files/Languages/Unofficial/Indonesian.isl) | MozaikTM | [Lisensi Inno Setup](https://jrsoftware.org/files/is/license.txt) |
| Data contoh "Pulau Contoh" | `data/sample/` | Dibuat oleh `map-builder sample`, bukan tempat asli | Proyek Lintas Nusa | CC0 |
| Data contoh "Pulau Contoh Barat" | `data/sample_west/` | Dibuat oleh `map-builder sample`, bukan tempat asli | Proyek Lintas Nusa | CC0 |
| Mobil "Raizan" | `godot/assets/cars/raizan/` | Dibuat untuk proyek ini dengan `tools/assets/make_car.py` | Proyek Lintas Nusa | CC0 |
| Mobil Kazeno, Emperion, Akari 7, Akatsuki RS, Ryusei GT, Yamaneko Trail, Tanuki 1500, Hakobi, dan bus Tenryu Liner | `godot/assets/cars/` | Dibuat untuk proyek ini dengan `tools/assets/make_cars.py`, `carkit.py`, dan `cars/` | Proyek Lintas Nusa | CC0 |
| Truk Goriki 6, Goriki 16, dan Daitetsu 26 | `godot/assets/cars/goriki_6/`, `godot/assets/cars/goriki_16/`, `godot/assets/cars/daitetsu_26/` | Dibuat untuk proyek ini dengan `tools/assets/make_cars.py`, `carkit.py`, `truckkit.py`, dan `cars/` | Proyek Lintas Nusa | CC0 |
| Enam lukisan bak truk | `godot/assets/cars/tailgates/` | Dilukis untuk proyek ini dengan `tools/assets/tailgates.py`. Gambar dan kata-katanya buatan sendiri | Proyek Lintas Nusa | CC0 |
| Lukisan dan tulisan di bak truk | `art.webp` di kedua folder itu | Digambar kode, `tools/assets/truckart.py`. Hurufnya DejaVu Serif Bold dan DejaVu Sans Bold | Proyek Lintas Nusa; font: lisensi Bitstream Vera/DejaVu | CC0 untuk gambarnya |
| Motor Suzume 125, Raiko 250RR, Ryujin 1000RR, dan pengendaranya | `godot/assets/cars/` | Dibuat untuk proyek ini dengan `tools/assets/make_bikes.py`, `bikekit.py`, dan `bikes/` | Proyek Lintas Nusa | CC0 |
| Kabin semua mobil, bus, dan truk; layar, radio, tombol, dan tulisan di dalamnya | `godot/assets/cars/`, `godot/assets/car/cabin.webp` | Dibuat untuk proyek ini dengan `tools/assets/cabinkit.py` dan `cabin_print.py` | Proyek Lintas Nusa | CC0 |
| Instrumen, jarum, sorot lampu, plat nomor (nomor karangan, kode LN) | `godot/assets/car/` | Dibuat untuk proyek ini dengan `tools/assets/make_car.py` | Proyek Lintas Nusa | CC0 |
| Sayap, knalpot, isi atap, bemper, dan hiasan garasi | `godot/assets/car/parts.glb` | Dibuat untuk proyek ini dengan `tools/assets/make_parts.py` | Proyek Lintas Nusa | CC0 |
| Plat kosong dan huruf untuk nomor plat pemain | `crates/game/assets/plate_letters.webp` | Digambar kode, `tools/assets/make_car.py plate`. Hurufnya DejaVu Sans Bold | Proyek Lintas Nusa; font: lisensi Bitstream Vera/DejaVu | CC0 untuk gambarnya |
| Font stiker garasi: Lobster | `godot/assets/fonts/Lobster-Regular.ttf` | [Google Fonts](https://github.com/google/fonts/tree/main/ofl/lobster), tidak diubah | The Lobster Project Authors (Impallari Type) | SIL OFL 1.1, teksnya di `Lobster-OFL.txt` |
| Font stiker garasi: Racing Sans One | `godot/assets/fonts/RacingSansOne-Regular.ttf` | [Google Fonts](https://github.com/google/fonts/tree/main/ofl/racingsansone), tidak diubah | Pablo Impallari, Rodrigo Fuenzalida | SIL OFL 1.1, teksnya di `RacingSansOne-OFL.txt` |
| Rumah, ruko, aula, bengkel, kios, warung, pos ronda, pagar, bangku, lampu jalan, tiang listrik, papan nama dan spanduk fiktif | `godot/assets/buildings/buildings.glb`, `prints.webp` | Dibuat untuk proyek ini dengan `tools/assets/make_buildings.py` | Proyek Lintas Nusa | CC0 |
| Rumah khas Lampung (nuwo), Sunda (julang ngapak), dan Minangkabau (bergonjong), musholla bergonjong | `godot/assets/buildings/regional.glb` | Dibuat untuk proyek ini dengan `tools/assets/make_regional.py`. Tipe umum, bukan tiruan rumah tertentu | Proyek Lintas Nusa | CC0 |
| Menara Siger, dengan tiga tingkat kerincian | `godot/assets/landmarks/siger_tower.glb` | Dibuat untuk proyek ini dengan `tools/assets/make_siger.py` dari ukuran yang dipublikasikan, tanpa model atau foto orang lain. Sumbernya di `docs/DECISIONS.md` D63 | Proyek Lintas Nusa | CC0 |
| Dua belas tengara kota (Monas, Patung Dirgantara, JIS, Al Jabbar, Gedung Sate, Monjali, Prambanan, Al-Akbar, Suramadu, Ampera, Jam Gadang, Baiturrahman), masing-masing dengan tiga tingkat kerincian | `godot/assets/landmarks/*.glb` | Dibuat untuk proyek ini dengan `tools/assets/make_landmarks.py` dari ukuran yang dipublikasikan, tanpa model atau foto orang lain. Sumbernya di `docs/DECISIONS.md` D104 | Proyek Lintas Nusa | CC0 |
| SPBU, toilet, musholla, dan papan nama fiktif | `godot/assets/buildings/places.glb`, `signs.webp` | Dibuat untuk proyek ini dengan `tools/assets/make_places.py` | Proyek Lintas Nusa | CC0 |
| Kapal feri "Selat Mayang" (nama, pelabuhan asal Tanjung Contoh, dan operator Lintas Nusa karangan; bukan tiruan kapal yang ada) | `godot/assets/ferry/ferry.glb` | Dibuat untuk proyek ini dengan `tools/assets/make_ferry.py` dan `shipkit.py` | Proyek Lintas Nusa | CC0 |
| Pelabuhan penyeberangan: loket, palang, antrean, ruang tunggu, jembatan gerak, dan dolphin | `godot/assets/ferry/terminal.glb` | Dibuat untuk proyek ini dengan `tools/assets/make_port.py` dan `shipkit.py`. Aspal dan betonnya memakai `road_*.webp` | Proyek Lintas Nusa | CC0 |
| Papan petunjuk kapal dan pelabuhan. Jam berangkat di papannya karangan | `godot/assets/ferry/signs.webp` | Digambar kode, `tools/assets/make_ferry.py`. Hurufnya DejaVu Sans Bold, begitu juga huruf timbul di kedua model | Proyek Lintas Nusa; font: lisensi Bitstream Vera/DejaVu | CC0 untuk gambarnya |
| Lampu lalu lintas: tiang biasa dan tiang lengan dengan hitung mundur | `godot/assets/street/signals.glb` | Dibuat untuk proyek ini dengan `tools/assets/make_signals.py` | Proyek Lintas Nusa | CC0 |
| Gerbang tol: pulau dengan gardu, atap per bentang, palang, dan lampu lajur | `godot/assets/toll/toll.glb` | Dibuat untuk proyek ini dengan `tools/assets/make_toll.py` dan `shipkit.py`. Rancangan sendiri, tanpa warna, nama, atau lambang operator asli | Proyek Lintas Nusa | CC0 |
| Gedung tinggi (kaca, kantor, rumah susun, hotel) dengan lampu merahnya | tidak ada file | Dibuat kode: `crates/game/src/skyline.rs` dan `godot/shaders/tower*`. Bentuk karangan, tidak meniru gedung tertentu | Proyek Lintas Nusa | CC0 |
| Tiang lampu jalan besar dan cahayanya | tidak ada file | Dibuat kode: `crates/game/src/street_lamp.rs`, `godot/shaders/street_lamp.gdshader`, dan `lamp_glow.gdshader` | Proyek Lintas Nusa | CC0 |
| Rambu lalu lintas: petunjuk, batas kecepatan, tikungan, dan patok kilometer | tidak ada file | Digambar oleh `crates/game/src/road_signs.rs`. Nama tempat, nomor keluar, dan batas kecepatannya dari OSM | Proyek Lintas Nusa | CC0 |
| Bentuk pohon, kelapa, pisang, perdu, rumput, dan gambar jauhnya | `godot/assets/plants/` | Dibuat untuk proyek ini dengan `tools/assets/make_plants.py` dan `bake_foliage.py` | Proyek Lintas Nusa | CC0 |
| Noise permukaan | `godot/assets/textures/noise.png` | Dibuat untuk proyek ini dengan `tools/assets/make_noise.py` | Proyek Lintas Nusa | CC0 |
| Asap knalpot | `godot/shaders/smoke.gdshader`, `godot/shaders/smoke_drift.gdshader` | Dibuat untuk proyek ini di shader, dari noise permukaan di atas. Tidak ada tekstur baru | Proyek Lintas Nusa | CC0 |
| Noise awan 3D, 64 x 64 x 64 | `godot/assets/textures/cloud_noise.png` | Dibuat untuk proyek ini dengan `tools/assets/make_cloud_noise.py` | Proyek Lintas Nusa | CC0 |
| Suara telolet, "Klakson Telolet (Indonesian Big Bus Custom Horn)" | `crates/game/assets/telolet.wav` | [Freesound 371450](https://freesound.org/people/redafs/sounds/371450/). Diambil dari file pratinjaunya, lalu dijadikan mono 32 kHz dengan ffmpeg | redafs | CC0 |
| Rem parkir truk, "air_brakes_loud_fade_out" | `crates/game/assets/air_turbo.wav` | [Freesound 504865](https://freesound.org/s/504865/). Dipotong dari file pratinjaunya, suara mesin di bawahnya disaring, mono 32 kHz | rabbydaw | CC0 |
| Rem angin bus, "bus coach ext pull up brake air release idle" | `crates/game/assets/air_turbo.wav` | [Freesound 454420](https://freesound.org/s/454420/). Dipotong dari file pratinjaunya, suara mesin di bawahnya disaring, mono 32 kHz | kyles | CC0 |
| Katup angin truk, "Truck Brakes" | `crates/game/assets/air_turbo.wav` | [Freesound 192170](https://freesound.org/s/192170/). Dipotong dari file pratinjaunya, suara mesin di bawahnya disaring, mono 32 kHz | KnapfordMaster98 | CC0 |
| Siulan turbo, "Import car revs on Chassis Dyno with Turbo" | `crates/game/assets/air_turbo.wav` | [Freesound 496171](https://freesound.org/s/496171/). Dipotong dari file pratinjaunya, suara mesin di bawahnya disaring, mono 32 kHz | editboy23 | CC0 |
| Letupan turbo "stututu", "Turbo Spooling and Blow Off" | `crates/game/assets/air_turbo.wav` | [Freesound 659544](https://freesound.org/s/659544/). Dipotong dari file pratinjaunya, suara mesin di bawahnya disaring, jeda antarletupan dipertegas, mono 32 kHz | EwanPenman11 | CC0 |
| Mesin diesel kecil, "vw diesel engine" | `crates/game/assets/engines.wav` | [Freesound 448217](https://freesound.org/s/448217/). Dipotong dari file pratinjaunya, kerasnya diratakan, mono 24 kHz | Evilmikie | CC0 |
| Mesin diesel besar saat langsam, "FORD LTL 9000_engine start and idle" | `crates/game/assets/engines.wav` | [Freesound 435656](https://freesound.org/s/435656/). Dipotong dari file pratinjaunya, kerasnya diratakan, mono 24 kHz | YellowJacketStudios | CC0 |
| Mesin diesel besar saat digas, "truck large diesel or military tank APC …" | `crates/game/assets/engines.wav` | [Freesound 405086](https://freesound.org/s/405086/). Dipotong dari file pratinjaunya, kerasnya diratakan, mono 24 kHz | kyles | CC0 |
| Mesin bensin empat silinder, "DynoJet Scion FR-S" | `crates/game/assets/engines.wav` | [Freesound 183654](https://freesound.org/s/183654/). Dipotong dari file pratinjaunya, kerasnya diratakan, mono 24 kHz | dezoris | CC0 |
| Mesin bensin empat silinder di putaran rendah, "CivicSI.Accelerating.Garage" | `crates/game/assets/engines.wav` | [Freesound 55385](https://freesound.org/s/55385/). Dipotong dari file pratinjaunya, kerasnya diratakan, warna suaranya didekatkan ke FR-S, mono 24 kHz | rfhache | CC BY 4.0, https://creativecommons.org/licenses/by/4.0/ |
| Mesin bensin empat silinder saat langsam, "Engine Idle" | `crates/game/assets/engines.wav` | [Freesound 818291](https://freesound.org/s/818291/). Dipotong dari file pratinjaunya, kerasnya diratakan, warna suaranya didekatkan ke FR-S, mono 24 kHz | microman502 | CC0 |
| Mesin bensin enam silinder turbo, "Import car revs on Chassis Dyno with Turbo" | `crates/game/assets/engines.wav` | [Freesound 496171](https://freesound.org/s/496171/). Dipotong dari file pratinjaunya, kerasnya diratakan, mono 24 kHz | editboy23 | CC0 |
| Mesin bensin enam silinder di putaran rendah, "Ford Ranger (2000) RPM variations outside 4 mics" | `crates/game/assets/engines.wav` | [Freesound 779214](https://freesound.org/s/779214/). Dipotong dari file pratinjaunya, kerasnya diratakan, warna suaranya didekatkan ke mobil dyno di atas, mono 24 kHz | YannSauvin | CC0 |
| Petir dekat, "Closeup Thunder Strike 01" | `crates/game/assets/thunder.wav` | [Freesound 840628](https://freesound.org/s/840628/). Dipotong dari file pratinjaunya, mono 22,05 kHz | loganzsound | CC0 |
| Guruh jauh, "Thunder (close up)" | `crates/game/assets/thunder.wav` | [Freesound 264826](https://freesound.org/s/264826/). Dipotong dari file pratinjaunya, mono 22,05 kHz | Martineerok | CC0 |
| Bentuk tubuh dan target bentuk, bobot tulang | `godot/assets/people/*/model.glb` | [MPFB](https://codeload.github.com/makehumancommunity/mpfb2/zip/refs/heads/master), hanya folder `src/mpfb/data` (`base.obj`, `targets`, `rigs/standard`, `mesh_metadata`). Kode MPFB (GPL) tidak dipakai dan tidak disalin | Data Collection AB, Joel Palmius, Jonas Hauquier (MakeHuman); bobot tulang: kontributor MPFB | CC0, tertulis di `LICENSE.ASSETS.md`, `base.obj`, dan `weights.default.json` |
| Kulit `middleage_asian_male`, `young_asian_male`, `old_asian_male`, dan `middleage_asian_female`, dengan garis rambut dari `middleage_african_male` | `godot/assets/people/*/skin_*.webp` | [MakeHuman system assets](https://files2.makehumancommunity.org/asset_packs/makehuman_system_assets/makehuman_system_assets_cc0.zip). Warnanya diubah, alis dan garis rambut dicetak ke kulit, cap pembuat di luar kulit dihapus | Data Collection AB, Joel Palmius, Jonas Hauquier (MakeHuman) | CC0, tertulis di berkas tiap aset |
| Baju dan celana `male_casualsuit06` dan `female_casualsuit01`, sepatu `shoes02`, `shoes03`, dan `shoes04` | `godot/assets/people/*/model.glb`, `clothes_*.webp`, `shoes.webp` | [MakeHuman system assets](https://files2.makehumancommunity.org/asset_packs/makehuman_system_assets/makehuman_system_assets_cc0.zip). Warna diganti polos, tulisan di dada tidak dipakai. Motif kawung digambar sendiri oleh `make_people.py` | Data Collection AB, Joel Palmius, Jonas Hauquier (MakeHuman) | CC0, tertulis di berkas tiap aset |
| Rambut `short01`, `short04`, dan `ponytail01`, alis `eyebrow001`, `002`, `003`, dan `006`, bulu mata `eyelashes01` dan `02`, mata `high-poly` dan `brown` | `godot/assets/people/*/model.glb`, `hair.webp`, `lashes.webp`, `eye.webp` | [MakeHuman system assets](https://files2.makehumancommunity.org/asset_packs/makehuman_system_assets/makehuman_system_assets_cc0.zip) | Data Collection AB, Joel Palmius, Jonas Hauquier (MakeHuman) | CC0, tertulis di berkas tiap aset |
| Musik video promosi: "Soliloquy" | `tools/promo/music.ogg` | [OpenGameArt](https://opengameart.org/content/soliloquy). Dipotong 14 detik. Bukan bagian dari game | Matthew Pablo (matthewpablo.com) | CC BY 3.0, wajib disebut |
| Musik video promosi: "The Hope" | `tools/promo/music.ogg` | [OpenGameArt](https://opengameart.org/content/the-hope). Dipotong 45 detik, ditambah dentuman buatan sendiri. Bukan bagian dari game | TAD | CC0 |
| Huruf video promosi: Barlow Condensed ExtraBold Italic | `tools/promo/barlow.ttf` | [Google Fonts](https://github.com/google/fonts/tree/main/ofl/barlowcondensed), tidak diubah | The Barlow Project Authors | SIL OFL 1.1 |
| Huruf video promosi: Inter SemiBold | `tools/promo/inter.otf` | [Inter](https://github.com/rsms/inter), tidak diubah | The Inter Project Authors | SIL OFL 1.1 |

## Data peta

Data mentahnya tidak masuk Git. Cara mendapatkannya ada di `README.md`. Pernyataan lisensi lengkap ada di `region.toml` tiap ruas asli dan tampil di layar loading.

| Data | Dipakai untuk | Sumber | Lisensi |
|---|---|---|---|
| Jalan, bangunan, penggunaan lahan, garis pantai, tempat singgah, pagar pengaman | `data/bakauheni`, `data/merak`, `data/sitinjau`, `data/java`, `data/sumatra` | [OpenStreetMap](https://www.openstreetmap.org/copyright), lewat [OpenStreetMap France](https://download.openstreetmap.fr/extracts/), satu berkas per provinsi | ODbL 1.0, © kontributor OpenStreetMap. Hasil build adalah turunannya dan ikut ODbL |
| Batas kota dan kabupaten | `crates/game/assets/areas.bin`, dibuat `tools/assets/make_areas.py` | [OpenStreetMap](https://www.openstreetmap.org/copyright), dari berkas yang sama | ODbL 1.0, © kontributor OpenStreetMap |
| Copernicus DEM GLO-30 | `data/bakauheni`, `data/merak`, `data/sitinjau`, `data/java`, `data/sumatra` | [Copernicus DEM di AWS](https://registry.opendata.aws/copernicus-dem/) | Lisensi Copernicus DEM: bebas dipakai dengan pernyataan sumber. © DLR e.V. 2010-2014 dan © Airbus Defence and Space GmbH 2014-2018, disediakan di bawah COPERNICUS oleh Uni Eropa dan ESA |

## Bahan dari luar

Semua CC0. Nama pembuat dicek di situs sumbernya pada 23 Desember 2026, bahan kabin pada 25 Desember 2026. File di repo sudah diolah: diperkecil, disatukan ke texture array, dan warnanya disesuaikan. Bahan mentahnya ada di `data/raw/assets` (tidak masuk Git) dan bisa diunduh lagi dengan `tools/assets/fetch.py`.

| Nama | Dipakai di | Sumber | Pembuat | Lisensi |
|---|---|---|---|---|
| Grass004 | `godot/assets/textures/terrain_*.webp` | [ambientcg.com/a/Grass004](https://ambientcg.com/a/Grass004) | ambientCG (Lennart Demes) | CC0 |
| leafy_grass | `godot/assets/textures/terrain_*.webp` | [polyhaven.com/a/leafy_grass](https://polyhaven.com/a/leafy_grass) | Charlotte Baglioni | CC0 |
| mud_forest | `godot/assets/textures/terrain_*.webp` | [polyhaven.com/a/mud_forest](https://polyhaven.com/a/mud_forest) | eye-candy.xyz | CC0 |
| coast_sand_01 | `godot/assets/textures/terrain_*.webp` | [polyhaven.com/a/coast_sand_01](https://polyhaven.com/a/coast_sand_01) | Rob Tuytel | CC0 |
| aerial_rocks_02 | `godot/assets/textures/terrain_*.webp` | [polyhaven.com/a/aerial_rocks_02](https://polyhaven.com/a/aerial_rocks_02) | Rob Tuytel | CC0 |
| gravelly_sand | `godot/assets/textures/terrain_*.webp` | [polyhaven.com/a/gravelly_sand](https://polyhaven.com/a/gravelly_sand) | Dario Barresi | CC0 |
| clean_asphalt | `godot/assets/textures/road_*.webp` | [polyhaven.com/a/clean_asphalt](https://polyhaven.com/a/clean_asphalt) | Dimitrios Savva | CC0 |
| asphalt_02 | `godot/assets/textures/road_*.webp` | [polyhaven.com/a/asphalt_02](https://polyhaven.com/a/asphalt_02) | Rob Tuytel | CC0 |
| tarred_gravel | `godot/assets/textures/road_*.webp` | [polyhaven.com/a/tarred_gravel](https://polyhaven.com/a/tarred_gravel) | Dimitrios Savva | CC0 |
| brushed_concrete | `godot/assets/textures/road_*.webp` | [polyhaven.com/a/brushed_concrete](https://polyhaven.com/a/brushed_concrete) | Dario Barresi, Dimitrios Savva | CC0 |
| clay_roof_tiles_02 | `godot/assets/textures/building_*.webp` | [polyhaven.com/a/clay_roof_tiles_02](https://polyhaven.com/a/clay_roof_tiles_02) | Amal Kumar | CC0 |
| roof_tiles | `godot/assets/textures/building_*.webp` | [polyhaven.com/a/roof_tiles](https://polyhaven.com/a/roof_tiles) | Stephan Seeliger | CC0 |
| worn_corrugated_iron | `godot/assets/textures/building_*.webp` | [polyhaven.com/a/worn_corrugated_iron](https://polyhaven.com/a/worn_corrugated_iron) | Jenelle van Heerden, Dimitrios Savva | CC0 |
| white_plaster_rough_01 | `godot/assets/textures/building_*.webp` | [polyhaven.com/a/white_plaster_rough_01](https://polyhaven.com/a/white_plaster_rough_01) | Rob Tuytel | CC0 |
| worn_plaster_wall | `godot/assets/textures/building_*.webp` | [polyhaven.com/a/worn_plaster_wall](https://polyhaven.com/a/worn_plaster_wall) | Dimitrios Savva | CC0 |
| wood_planks_dirt | `godot/assets/textures/building_*.webp` | [polyhaven.com/a/wood_planks_dirt](https://polyhaven.com/a/wood_planks_dirt) | Rob Tuytel | CC0 |
| bamboo_wall_02 | `godot/assets/textures/building_*.webp` | [polyhaven.com/a/bamboo_wall_02](https://polyhaven.com/a/bamboo_wall_02) | Amal Kumar | CC0 |
| palm_tree_bark | `godot/assets/textures/bark_*.webp` | [polyhaven.com/a/palm_tree_bark](https://polyhaven.com/a/palm_tree_bark) | Dimitrios Savva, Rico Cilliers | CC0 |
| bark_brown_02 | `godot/assets/textures/bark_*.webp` | [polyhaven.com/a/bark_brown_02](https://polyhaven.com/a/bark_brown_02) | Rob Tuytel | CC0 |
| shrub_04 | `godot/assets/plants/foliage_*.webp` | [polyhaven.com/a/shrub_04](https://polyhaven.com/a/shrub_04) | Rico Cilliers | CC0 |
| pachira_aquatica_01 | `godot/assets/plants/foliage_*.webp` | [polyhaven.com/a/pachira_aquatica_01](https://polyhaven.com/a/pachira_aquatica_01) | Rob Tuytel, Rico Cilliers | CC0 |
| Leather037 | `godot/assets/textures/cabin_*.webp` | [ambientcg.com/a/Leather037](https://ambientcg.com/a/Leather037) | ambientCG (Lennart Demes) | CC0 |
| Fabric061 | `godot/assets/textures/cabin_*.webp` | [ambientcg.com/a/Fabric061](https://ambientcg.com/a/Fabric061) | ambientCG (Lennart Demes) | CC0 |
| Fabric030 | `godot/assets/textures/cabin_*.webp` | [ambientcg.com/a/Fabric030](https://ambientcg.com/a/Fabric030) | ambientCG (Lennart Demes) | CC0 |
| Carpet016 | `godot/assets/textures/cabin_*.webp` | [ambientcg.com/a/Carpet016](https://ambientcg.com/a/Carpet016) | ambientCG (Lennart Demes) | CC0 |
| Wood048 | `godot/assets/textures/cabin_*.webp` | [ambientcg.com/a/Wood048](https://ambientcg.com/a/Wood048) | ambientCG (Lennart Demes) | CC0 |
| Metal009 | `godot/assets/textures/cabin_*.webp` | [ambientcg.com/a/Metal009](https://ambientcg.com/a/Metal009) | ambientCG (Lennart Demes) | CC0 |

## Catatan

- Tulisan pada papan nama dirender dengan font DejaVu Sans Bold (lisensi bebas Bitstream Vera/DejaVu). File font tidak ikut di repo.
- Suara lain (mesin motor, ban, angin, hujan, klakson, burung, jangkrik, ombak, langkah kaki, keran, mesin dan klakson kapal) disintesis langsung oleh `crates/game/src/synth.rs`. Rekamannya hanya telolet, rem angin, turbo, mesin mobil, dan guntur di tabel di atas. `engines.txt` berisi tanda awal setiap siklus mesin di `engines.wav`, dihitung dari rekaman itu.
- Lagu klakson "Telolet" dan tulisan stiker garasi dibuat untuk proyek ini. Stiker digambar dengan dua font di tabel di atas. Tulisan di rambu dan gerbang tol digambar dengan font bawaan Godot (Open Sans, lisensi SIL OFL 1.1).
- "SPBU Lintas Nusa", "Toko Singgah", operator feri "Lintas Nusa", dan "KMP Selat Mayang" adalah nama fiktif. Bentuk semua kendaraan tidak meniru kendaraan tertentu. Nama model asli hanya muncul sebagai teks pembanding "real life".
