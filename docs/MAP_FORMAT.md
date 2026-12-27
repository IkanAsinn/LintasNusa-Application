# Format Map

Versi format: **8**. Kode acuannya ada di `crates/map-format`. Kalau dokumen dan kode berbeda, kode yang benar, dan dokumen ini harus diperbaiki.

## Isi folder hasil build

```text
data/build/<region>/
├── region.toml        # indeks: nama, pulau, titik mulai, fakta, daftar chunk, pelabuhan, tengara
├── atlas.toml        # garis tengah dan nama semua jalan, tempat singgah, pelabuhan
├── far.lnf            # medan jauh untuk seluruh region
├── skyline.lns        # semua gedung tinggi dan bangunan besar yang rendah, hanya ada kalau region punya
├── report.txt         # ringkasan jalan dan tanjakan, untuk manusia
└── chunks/<pulau>_<x>_<y>.lnc
```

`atlas.toml` hanya untuk peta yang dilihat pemain. Posisinya meter bulat di bidang pulau (timur, utara), dan garisnya disederhanakan dengan simpangan paling besar 1 m.

Tanpa pilihan, `map-builder build` membangun kedua region contoh sekaligus: `data/build/sample` dan `data/build/sample_west`. Dengan `--source` atau `--out`, hanya satu region yang dibangun.

`region.toml` ditulis paling akhir, jadi build yang terputus tidak terlihat seperti build yang lengkap.

### Peta yang dikemas

`map-builder pack` menyatukan semua chunk ke beberapa file besar, supaya cepat dipasang di komputer pemain (D79). Folder `chunks/` diganti dengan:

| File | Isi |
|---|---|
| `chunks-000.lnp`, `chunks-001.lnp`, … | File chunk apa adanya, berurutan tanpa jarak. Paling besar 512 MB per file (`--volume`) |
| `chunks.lni` | Daftar isi. Kepala 16 byte: `LNIX`, versi format, jumlah chunk, CRC-32 isi. Lalu 20 byte per chunk: `x`, `y` (i32), nomor file, letak, dan ukuran (u32) |

Game membaca kedua bentuk lewat `ChunkStore`. File lainnya sama.

## Koordinat

- Proyeksi Mercator ellipsoidal WGS84 per pulau. Lintang skala-benar -7,3 (Jawa) dan 3,5 (Sumatera). Titik asal 7,3 LS 110 BT (Jawa) dan 0 LS 102 BT (Sumatera). Mengubah angka ini membuat semua chunk lama tidak berlaku.
- Kode pulau: 0 = Jawa, 1 = Sumatera.
- Chunk `(x, y)` menutupi 512 x 512 m mulai dari `(x * 512, y * 512)`. `x` ke timur, `y` ke utara.
- Posisi disimpan sebagai `i32` relatif terhadap sudut barat daya chunk, dalam satuan **1/1024 m**. Pembulatan dilakukan di grid seluruh pulau, sehingga titik dunia yang sama menghasilkan verteks yang sama persis di chunk mana pun.
- Saat menjadi mesh: `+X` timur, `+Y` atas, `-Z` utara.

## Pelabuhan

`region.toml` hasil build memuat satu `[[ports]]` per pelabuhan feri. Bagian ini boleh tidak ada, jadi versi format tidak naik.

| Kolom | Isi |
|---|---|
| `name` | Nama pelabuhan |
| `east`, `north` | Tengah tepi dermaga, meter di bidang pulau. Tingginya muka laut |
| `heading_deg` | Arah ke laut, searah jarum jam dari utara bidang pulau |
| `to` | Nama folder region tujuan, di sebelah folder region ini |
| `to_port` | Nomor pelabuhan di region tujuan, mulai dari 0 |
| `channel` | Titik (`east`, `north`) yang dilalui kapal sampai ke laut terbuka, urut dari dermaga. Boleh tidak ada |

`region.toml` **sumber** memakai kolom yang sama, tetapi titiknya ditulis sebagai `at = { lat, lon }`, begitu juga titik-titik `channel`.

Ukuran di bawah memakai kerangka pelabuhan: `f` meter ke arah laut dan `r` meter ke kanan, dihitung dari titik itu.

- **Pelataran**: r -52 sampai 28, f -150 sampai 0, permukaan 3,0 m di atas laut. Bangunan terminal, dinding dermaga, dan aspalnya adalah model di game, bukan bagian map.
- **Tanah**: di bawah pelataran paling tinggi 2,68 m. Di tepi darat (f di bawah -57) tepat 2,68 m, lalu menyambung ke tanah asli dengan lereng. Di dekat dermaga tanah turun sampai -7,6 m, di atas kaki dinding model (-8 m).
- **Kolam**: dasar laut -7,6 m atau lebih dalam untuk r -45 sampai 45 dan f 0 sampai 200.
- **Jalan**: harus ada jalan yang berakhir paling jauh 4 m dari f -150, r 0. Ujungnya digeser tepat ke titik itu. Tingginya 3,0 m, 30 m terakhir harus lurus searah pelabuhan, dan di ujungnya aspal rata tanpa punggung. Kalau tidak ada, build berhenti dengan pesan yang menyebut koordinat yang seharusnya.
- **Objek**: tidak ada tanaman, rumah, tiang, atau patok di pelataran. Pembangun map menaruh musholla, toilet, tiga warung, satu kios, dan tiga bangku di bagian yang kosong (r -50 sampai -26, f -52 sampai -12), sebagai objek `OBJS` biasa setinggi 3,0 m.

Di `atlas.toml` pelabuhan adalah tempat berjenis `port`, di tengah pelataran.

## Tengara

`region.toml` hasil build memuat satu `[[landmarks]]` per bangunan yang dicari orang dari jauh. Bagian ini juga boleh tidak ada.

| Kolom | Isi |
|---|---|
| `kind` | Model. Baru ada `siger_tower` |
| `name` | Nama |
| `east`, `north` | Tengah bangunan, meter di bidang pulau |
| `up` | Tinggi pelatarannya di atas laut |
| `heading_deg` | Arah sisi depannya, searah jarum jam dari utara bidang pulau |

Pembangun map sudah meratakan tanah di bawah pelataran, 0,12 m di bawahnya.

## Pembungkus file

Semua angka little-endian. Header 28 byte, lalu isi yang dikompresi zlib.

| Offset | Tipe | Isi |
|---|---|---|
| 0 | 4 byte | `LNCK` untuk chunk, `LNFT` untuk medan jauh |
| 4 | u16 | Versi format |
| 6 | u8 | Kode pulau |
| 7 | u8 | Bit 0: **data buatan** |
| 8 | i32, i32 | `x`, `y` chunk (atau chunk pojok barat daya region) |
| 16 | u32 | Ukuran isi sebelum kompresi |
| 20 | u32 | CRC-32 isi sebelum kompresi |
| 24 | u32 | Cadangan, 0 |

Pembaca menolak versi yang berbeda dan meminta map dibangun ulang. Tidak ada migrasi, karena chunk selalu bisa dibuat ulang dari sumbernya.

## Bagian chunk

Isi chunk adalah deretan bagian: tag 4 byte, panjang `u32`, lalu data. Tag yang tidak dikenal dilewati. Semua bagian di bawah wajib ada. Daftar selalu diawali jumlah `u32`.

### `TERR`: tanah

| Data | Isi |
|---|---|
| 65 x 65 tinggi | Selisih antar-titik sebagai varint zigzag, baris dari selatan ke utara |
| 65 x 65 normal | 2 x i8: komponen timur dan utara, dikali 127 |
| 65 x 65 kelas lahan | u8: 0 dasar laut, 1 pasir, 2 rumput, 3 hutan, 4 pertanian, 5 batu, 6 tepi jalan, 7 beton atau paving di kota |
| Mask 66 x 66 bit | Sel 8 m mana yang dirinci, termasuk cincin satu sel di luar chunk |
| Daftar petak rinci | Sel (2 x u8), 5 x 5 tinggi, 5 x 5 normal. Jarak titik 2 m |

Aturan menggambar supaya tidak ada celah:

1. Sel rinci digambar dari petak 5 x 5.
2. Pada sisi yang berbatasan dengan sel kasar, titik tengah petak **diganti** hasil interpolasi dari dua sudut sel.
3. Sel kasar yang menyentuh sel rinci digambar sebagai kipas segitiga dari tengah sel, dengan titik yang sama di sisi itu.
4. Sel lain digambar sebagai dua segitiga dengan diagonal barat daya ke timur laut.

Cincin pada mask membuat dua chunk bertetangga mengambil keputusan yang sama di batasnya.

### `ROAD`: pita jalan

Per pita: `road` u32, kelas u8, permukaan u8, jumlah lajur u8, bit perkiraan u8, nomor stasiun pertama u32, lalu daftar stasiun. Stasiun adalah satu penampang jalan:

| Tipe | Isi |
|---|---|
| 3 x i32 | Titik tengah |
| 2 x i16 | Vektor satuan ke kanan (timur, utara), dikali 32767 |
| u16 | Setengah lebar lajur, satuan 1/1024 m |
| 2 x u16 | Lebar seluruh bahu kiri dan kanan, satuan yang sama |
| 2 x u16 | Bagian bahu kiri dan kanan yang diaspal, dihitung dari tepi lajur. Sisanya tanah yang turun 0,22 m |
| 2 x i16 | Tinggi tepi kiri dan kanan relatif terhadap tengah |
| u8 | Bit: 1 jembatan, 2 terowongan, 4 di dalam simpangan, 8 satu arah, 16 garis tengah utuh (dilarang menyalip), 32 pengemudi searah stasiun tetap boleh menyalip, 64 pengemudi berlawanan arah stasiun tetap boleh menyalip, 128 garis berhenti lampu lalu lintas |
| f32 | Jarak dari awal jalan, meter |

Potongan jalan tidak dibelah tepat di batas chunk. Setiap ruas antar-stasiun dimiliki chunk yang berisi titik tengahnya, jadi mesh jalan boleh menjorok beberapa meter ke chunk tetangga. Dua potongan yang bersambung menyimpan stasiun yang sama.

Di jalan satu arah, bit 32 dan 64 berarti lain: ada jalan yang menyatu dari kiri (32) atau dari kanan (64), atau yang berbagi jembatan di sisi itu. Garis tepi dan pagar jembatan di sisi itu tidak digambar. Di jalan dua arah keduanya hanya muncul bersama bit 16. Tanpa keduanya garisnya satu garis utuh; dengan salah satunya garisnya ganda, putus-putus di sisi yang boleh. Bit 16 tidak dipakai di jalan satu arah. Bit 128 berlaku untuk lajur yang datang dari luar simpangan.

Bit perkiraan: 1 lajur, 2 lebar, 4 permukaan, 8 batas kecepatan. Bit menyala berarti tag OSM kosong dan nilainya diambil dari `road_defaults.toml`.

### `JUNC`: mulut simpangan

`road` u32, permukaan u8, daftar verteks (3 x i32, bagian u8: 0 perkerasan, 1 bahu, 2 dinding), daftar indeks u16. Segitiga berlawanan arah jarum jam dilihat dari atas.

### `LANE`: graf lajur

Per potongan: lajur u32, potongan u16, jenis u8 (0 lajur, 1 penghubung di simpangan), `road` u32, batas km/jam u8, lebar cm u16, simpangan u32 (0xFFFFFFFF kalau tidak ada), aturan u8 di ujung potongan (0 bebas, 1 beri jalan, 2 + n lampu kelompok n), daftar titik, satu bit per langkah antar-titik (1 = boleh keluar ke kanan untuk menyalip), lalu daftar lanjutan. Lanjutan menunjuk potongan lain dengan chunk (2 x i32), lajur u32, dan potongan u16. Titik diurutkan **searah lalu lintas**, dan titik pertama lanjutan sama persis dengan titik terakhir potongan ini.

Nomor simpangan adalah urutan node OSM simpangan itu di dalam region, dari id terkecil. Semua potongan penghubung membawanya. Di lajur biasa hanya potongan terakhir sebelum simpangan yang membawanya, dan hanya potongan itu yang punya aturan. Perubahan jumlah lajur bukan simpangan. Satu langkah boleh dipakai menyalip kalau kedua stasiun di ujungnya boleh, jadi langkah dan garis di aspal selalu cocok.

### `SIGL`: lampu lalu lintas

Per simpangan, di chunk yang berisi titik tengahnya: simpangan u32, titik tengah, geseran waktu u8, lama kuning u8, lama semua merah u8, daftar fase (bit kelompok yang hijau u8, detik hijau u8), daftar tiang (titik kaki, arah u16 yaitu arah jalan pengemudi yang melihatnya, kelompok u8, lengan di atas jalan u8).

Tiap fase: hijau, lalu kuning, lalu semua merah, kemudian fase berikutnya, berulang terus. Waktunya **detik simulasi yang terus berjalan**, bukan jam di dalam game, karena jam itu melompat saat pemain tidur. Pada detik 0 rencana sudah berjalan sejauh geseran waktunya. Warna lampu hanya dihitung di satu tempat, `SignalPlan::light`, yang dipakai gambar dan lalu lintas. `SignalPlan::seconds_left` memberi sisa waktunya. Titik tiang boleh berada di luar chunk.

### `WATR`: air

Jenis u8 (0 laut, 1 sungai, 2 danau), tinggi muka air i32, lalu 64 x u64: satu bit per sel 8 m.

### `OBJS`: penempatan objek

Jenis u16, titik dasar 3 x i32, arah u16 (1/65536 putaran, searah jarum jam dari utara), ukuran 3 x u16.

| Nomor | Jenis |
|---|---|
| 0, 1 | pilar jembatan, patok jalan |
| 2 | tiang listrik |
| 3, 4, 5 | rumah atap pelana, rumah atap limasan, warung |
| 6, 7 | rumah modern, rumah panggung kayu |
| 8, 9, 10 | rumah khas daerah: Lampung (nuwo), Sunda, Minangkabau (bergonjong) |
| 11 | ruko dua lantai |
| 12, 13, 14 | bengkel, kios, pos ronda |
| 15, 16 | pagar tembok, pagar kayu |
| 17, 18, 19 | lampu jalan, spanduk, bangku |
| 20 | lantai semen atau paving |
| 21, 22, 23, 24 | bangunan SPBU, musholla, musholla bergonjong (surau), toilet umum |
| 25 | aula, gudang, atau pasar |
| 26 sampai 32 | kelapa, kelapa muda, pisang, pohon rindang, pohon lebar, pohon hutan, perdu |
| 33, 34, 35, 36 | gedung tinggi: kaca, kantor beton, rumah susun, hotel |
| 37 | tiang lampu jalan besar |
| 38, 39 | bangunan besar yang rendah: pertokoan, pabrik atau gudang |
| 40, 41 | potongan trotoar, potongan jalur tanaman |

Untuk nomor 0, 1, 17, 33 sampai 36, 38, dan 39 ukuran berarti lebar, tinggi, dan dalam dalam cm. Untuk yang lain ukuran berarti skala model dalam persen (100 = ukuran asli model). Bangunan dari peta punya skala berbeda di tiap sumbu.

Untuk gedung tinggi dan bangunan besar yang rendah, tinggi itu termasuk fondasi 5 m di bawah tanah.

Untuk nomor 40 dan 41 ukuran berarti lebar, beda tinggi dari ujung belakang ke ujung depan ditambah 32.768, dan panjang mendatar, dalam cm. Titiknya di tengah permukaan atas. Baca lewat `ObjectPlacement::strip_m`.

Jenis baru cukup menambah nomor di akhir. Versi format naik kalau pembaca lama akan salah membacanya. Game yang lebih lama menolak chunk dengan nomor yang tidak dikenalnya, jadi peta baru butuh game yang sama barunya. Peta lama tetap terbuka di game baru.

### `RAIL`: pagar pengaman

Satu catatan per potongan di antara dua penampang jalan: dua titik kaki di tepi bahu, arah ke jalan di kedua titik (u16, seperti arah benda), dan satu byte yang bernilai 1 kalau tidak ada potongan sesudahnya. Potongan disimpan di chunk yang memuat titik tengahnya.

### `TOLL`: gerbang tol

Per gerbang: titik tengah atap setinggi perkerasan tertinggi di bawahnya, arah u16, setengah panjang atap u16 (cm), jarak antarpulau u16 (cm), nama tempat (panjang u32 lalu UTF-8, boleh kosong), dan daftar pulau: titik tengah, arah laju u16, tanjakan i8 (per seribu), dan gardu u8. Gardu dan palang di sebuah pulau melayani lajur di **sebelah kirinya**. Pulau tanpa gardu hanya menutup sisi kiri lajur terakhir. Satu gerbang bisa memuat kedua arah, jadi arah pulaunya berbeda-beda.

### `SIGN`: rambu

Per rambu: jenis u8, titik tiang setinggi tepi perkerasan (tanahnya boleh lebih rendah), arah laju pengemudi yang membacanya u16, nilai u16, dan daftar tulisan.

| Nomor | Jenis | Nilai | Tulisan |
|---|---|---|---|
| 0, 1 | batas kecepatan, kecepatan terendah | km/jam | |
| 2, 3 | tikungan ke kiri, ke kanan | | |
| 4, 5 | tikungan ganda, pertama ke kiri, ke kanan | | |
| 6 | sebelum jalan keluar | jarak, m | nomor, nama, lalu tujuan |
| 7 | di jalan keluar | | nomor, nama, lalu tujuan |
| 8, 9 | percabangan, arah kiri dan kanan | | tujuan |
| 10 | jarak ke jalan keluar berikutnya | | nama dan km bergantian |
| 11 | sebelum gerbang tol | jarak, m | nama gerbang |
| 12 | patok kilometer | km | |

### `WIRE`: bentangan kabel listrik

Kaki tiang awal dan kaki tiang akhir, masing-masing 3 x i32, lalu arah kedua tiang 2 x u16. Bentangan disimpan di chunk tiang awal, dan tiang akhir boleh berada di chunk sebelah.

## Medan jauh (`far.lnf`)

Isi: jumlah chunk u16 x u16, grid tinggi berjarak 64 m (varint seperti di atas), lalu grid kelas lahan. Game menggambar medan jauh sebuah chunk selama chunk rincinya belum tampil, digabung per 8 x 8 chunk. Tepi petak punya dinding ke bawah supaya sambungannya tidak bolong.

## Gedung tinggi (`skyline.lns`)

Kepala filenya sama dengan chunk, dengan tanda `LNSK`. Isinya jumlah gedung, lalu per gedung nomor chunk (2 x i32) dan objeknya, persis seperti di `OBJS` chunk itu. Game menggambar gedung dari file ini, karena terlihat jauh di luar chunk yang dimuat. Tumbukan dan jarak ke rumput memakai objek di chunk.

`region.toml` menyebut file ini di kolom `skyline`. Kolom itu boleh tidak ada, jadi peta lama tetap terbuka.

## Determinisme

Input dan seed yang sama menghasilkan byte yang sama. Ini dites dengan membangun dua kali di mesin yang sama. Fungsi matematika memakai crate `libm`, bukan pustaka sistem, supaya hasilnya juga sama antar-platform, tetapi kesamaan antar-platform **belum dites**.

## Ekspor GLB

```bash
cargo run --release -p map-builder -- export-glb --out petak.glb --chunk -966,-277 --radius 1
```

Mesh berasal dari kode yang sama dengan yang dipakai game.
