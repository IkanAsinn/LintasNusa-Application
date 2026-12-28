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

## D13. Realisme dari bahan CC0 dan model buatan sendiri

Tekstur memakai foto permukaan CC0 (Poly Haven, ambientCG), sedangkan bangunan, tanaman, dan mobil dibuat dengan skrip Blender di `tools/assets`. Alasannya: tidak ada model gratis rumah Lampung, warung, atau SUV fiktif dengan lisensi jelas. Tekstur sejenis digabung menjadi texture array supaya satu material cukup untuk semua chunk. Pohon jauh digambar sebagai gambar datar dari beberapa sudut. D11 dengan ini tidak berlaku lagi untuk mobil, pohon, dan permukaan.

Skrip aset memakai `bpy`, NumPy, Pillow, SciPy, dan scikit-image. Itu hanya untuk membuat aset, bukan untuk membangun atau menjalankan game.

## D14. Kualitas grafis dan acuan RTX 2060

Ada empat tingkat: rendah, sedang, tinggi, ultra (F4). Acuan rancangannya 1080p 60 fps di RTX 2060 milik pemilik proyek. **Belum pernah diukur di kartu itu**, jadi pembagian tingkatnya masih tebakan sampai ada hasil dari komputernya.

## D15. Lebar jalan mengikuti sumber

Urutannya: `width_m` di override, lalu tag OSM `width`, lalu jumlah lajur dikali lebar lajur kelasnya, lalu nilai baku kelas jalan. Dua yang terakhir dicatat sebagai perkiraan di file map dan di `report.txt`. Marka, bahu, dan jumlah lajur ikut menyesuaikan: jalan 4,5 m tidak punya garis tengah. Banyak jalan di OSM tidak punya tag `width`, jadi hasil untuk jalan asli hanya sebaik datanya.

## D16. Suara disintesis

Suara dihitung dari putaran mesin, slip ban, angin, dan cuaca, lalu dikirim lewat `AudioStreamGenerator`. Tidak perlu berkas rekaman dan lisensinya jelas. Kelemahannya: tidak sekaya rekaman asli. Mesin mobil, telolet, rem angin, dan turbo kemudian diganti rekaman (D66, D67).

## D17. Tempat singgah dari tag OSM

`amenity=fuel`, `amenity=toilets`, dan tempat ibadah muslim dibaca dari OSM. SPBU mendapat pelataran beton datar yang tersambung ke jalan, dengan toilet dan musholla. Bangunannya model umum, bukan tiruan tempat aslinya. Musholla menghadap kiblat yang dihitung dari posisinya. Nama SPBU selalu fiktif.

## D18. Jalan kaki dari sudut pandang orang pertama

Pemain di luar mobil adalah kapsul fisika tanpa tubuh yang terlihat, karena belum ada model manusia berlisensi jelas yang cukup bagus. Kakinya dipandu raycast sehingga tangga dan trotoar tidak menghalangi. Mobil yang ditinggal menjadi benda diam. Collision bangunan memakai mesh aslinya supaya bisa dimasuki.

## D19. Kegiatan singgah tanpa uang dan tanpa hukuman

Mode karier di luar cakupan versi 1, jadi solar, makanan, dan toilet gratis dan tidak ada rasa lapar. Kegiatan hanya memajukan jam. Bahan bakar nyata: konsumsi dihitung dari kerja mesin, dan mobil mati kalau habis. Supaya pemain tidak terjebak, ada pilihan minta diantar 10 liter.

Waktu sholat dihitung dari matahari di lokasi map (Subuh 20 derajat, Isya 18 derajat, Ashar bayangan satu kali, tambah 2 menit). Jam game adalah waktu matahari setempat, bukan WIB, jadi **bukan jadwal sholat resmi**. Sholat butuh wudu dulu, tampil tenang, dan tidak memberi poin.

## D20. Tidur di mobil

Kamera naik sekitar 50 m dan memilih arah terbuka di dekat matahari terbit atau terbenam. Jam, matahari, dan awan dipercepat dengan awal dan akhir yang halus, bisa dilewati. Eksposur malam dinaikkan seperti foto pencahayaan lama. Hari berikutnya mendapat cuaca baru yang ditentukan oleh nomor hari.

## D21. Tombol per situasi

Satu tombol boleh berbeda arti di mobil, saat jalan kaki, dan di menu, tetapi tidak pernah dua arti dalam satu situasi. Ini dijaga oleh tes. Nama tombol di layar mengikuti alat yang terakhir dipakai: keyboard, Xbox, atau PlayStation.

## D22. Pembanding "real life" pada kendaraan

Atas permintaan pemilik proyek, nama model asli boleh tampil sebagai teks pembanding, supaya pemain tahu kelas mobilnya. Logo, bentuk, dan nama kendaraan di game tetap fiktif. Kalau game dirilis ke publik, pemakaian nama ini perlu ditinjau lagi.

## D23. Garasi dari pilihan, bukan editor bebas

Kustomisasi adalah 15 daftar pilihan ditambah sepuluh paket jadi. Alasannya: mudah dipakai dengan controller, dan setiap kombinasi pasti jalan. Motif cat dihitung di shader, jadi tidak perlu tekstur per motif. Bagian tambahan ada di satu file model dan hanya ditampilkan atau disembunyikan. Ceper, angkat, dan roda miring mengubah parameter fisika di memori, bukan `raizan.toml`. Bagian tambahan belum punya collision sendiri. Pilihan disimpan sebagai teks di `user://raizan.txt` dengan nama, bukan nomor, supaya tetap terbaca kalau pilihannya bertambah.

## D24. Peta pemain dari file sendiri

Peta besar harus melihat lebih jauh dari chunk yang sedang dimuat, jadi `map-builder` menulis `atlas.toml` berisi seluruh jalan region. Format chunk tidak berubah. Untuk pulau penuh, file teks ini mungkin terlalu besar dan perlu dibagi. Belum ada penunjuk rute.

## D25. Mode foto

Waktu dan mobil berhenti, lalu melanjutkan gerakannya setelah foto. Hujan yang sedang jatuh tetap bergerak. Foto diambil langsung dari layar, jadi resolusinya sama dengan resolusi game.

## D26. Bahan bakar

Dua jenis: solar dan bensin 92. "Pertamax" hanya muncul sebagai teks "real life", sama seperti D22.

## D27. Gaya tampilan

Semua kartu, menu, pesan, dan tombol memakai satu gaya di `godot/scripts/ui_kit.gd`: biru tua, emas, merah bata, dan motif batik kawung di kepala menu. Motifnya dihitung di shader, jadi tidak ada gambar yang perlu lisensi. Isi menu tetap datang dari Rust sebagai teks. GDScript hanya menggambarnya.

## D28. Dua bahasa

Teks Indonesia di kode menjadi kunci, dan padanan Inggrisnya ada di satu tabel di `crates/game/src/lang.rs`. Tes menolak teks baru yang belum punya padanan. Teks tiap region ada di bagian `[english]` pada `region.toml`. Nama jalan, papan nama, dan stiker kaca tidak diterjemahkan. Bahasa awal adalah Indonesia.

## D29. Layar loading dari game sendiri

Gambarnya diambil dari game, bukan ilustrasi, jadi lisensinya jelas dan pemain melihat isi yang sebenarnya. Setiap adegan terdiri dari dua lapisan: pemandangan tanpa mobil, dan mobil bersama bayangannya. Keduanya digeser berlawanan arah di satu shader supaya terasa punya kedalaman. `--layers` membuat game memotret adegan yang sama tiga kali saat waktu berhenti (lengkap, tanpa mobil, dan bentuk mobil saja), lalu skrip Python memotongnya. Urutan gambarnya diacak setiap kali.

Adegannya memakai kendaraan yang berbeda-beda, dan nama kendaraan beserta padanan "real life" tampil di layar supaya pemain mengenal isi garasi. Gambar dimuat bergantian di thread lain: hanya yang tampil, yang baru lewat, dan yang berikutnya yang ada di memori.

## D30. Tetap di Godot

Unreal Engine punya cahaya pantul dan geometri rapat yang lebih matang, tetapi pindah sekarang berarti menulis ulang streaming, posisi `f64`, fisika, dan semua UI sebelum ada satu ruas jalan asli. Yang paling membatasi kesan nyata saat ini adalah data tanah dan jalan asli serta detail model, bukan mesinnya. `geo`, `map-format`, `map-builder`, dan `vehicle-core` tidak bergantung pada Godot, jadi pilihan ini masih bisa dibalik. Dinilai lagi setelah ruas Bakauheni-Kalianda asli bisa dikendarai dan fps di RTX 2060 sudah diukur.

## D31. Cahaya tidak langsung dan kampung di tepi jalan

**SDFGI dicoba dan tidak dipakai.** Dinding dan atap bangunan tipis, sedangkan sel SDFGI 0,2 sampai 0,5 m. Di enam pengaturan yang dicoba (oklusi hidup dan mati, dua ukuran sel, energi sampai 1,8), isi bengkel dan musholla menjadi hampir hitam, dan game tidak punya adaptasi mata untuk mengimbanginya. Kodenya tersisa hanya untuk percobaan lewat `--bounce=on`. High dan Ultra tetap memakai SSIL seperti sebelumnya.

Gantinya, `make_buildings.py` dan `make_places.py` menghitung berapa banyak cahaya langit yang sampai ke tiap sudut bangunan dan menyimpannya di alpha warna vertex. Ini tidak menambah kerja saat game berjalan. Batasnya: hanya bangunan yang punya, bangunan tidak menggelapkan tanah atau bangunan di sebelahnya, dan pantulan warnanya cuma perkiraan.

**Memeriksa gambar tanpa GPU.** Di Vulkan perangkat lunak (lavapipe), SSAO, SSIL, dan SDFGI hilang tanpa pesan kesalahan selama MSAA menyala. Gambar untuk menilai ketiganya harus diambil dengan `--msaa=off`. Apakah GPU sungguhan juga begitu belum diperiksa.

**Awan.** Bentuk awan diambil dari noise 3D kecil (64 x 64 x 64). Sebelumnya noise 2D ditarik ke atas, sehingga awan tampak bergaris tegak seperti tirai. Noise 2D sekarang hanya menentukan di mana awan berada.

**Kampung.** Ada 12 jenis objek baru, jadi versi format naik ke 4 dan map lama harus dibangun ulang. Tiap bangunan terdiri dari badan yang terlihat dari jauh dan barang kecil (teralis, pot, kursi, jemuran) yang hanya digambar di dekat kamera. Pagar, bangku, spanduk, dan lampu jalan juga hanya digambar di sekitar kamera. Semua nama di papan dan spanduk karangan.

## D32. Motor yang benar-benar miring

`Bike` di `vehicle-core` memakai benda tegar yang sungguh miring, bukan mobil sempit yang gambarnya saja dimiringkan. Input setir dianggap sebagai lengkungan jalur yang diinginkan. Pengendara buatan memiringkan motor ke sudut yang seimbang untuk lengkungan dan kecepatan itu, lalu roda depan mengikuti dari sudut miringnya. Ban yang miring ikut mendorong ke samping (camber). Akibatnya, di tikungan tetap ban menahan motor hampir sendirian, dan tes menjaganya.

Kemiringan dibatasi oleh `rider.max_lean_deg` dan oleh grip jalan, jadi di jalan basah motor melebar, bukan jatuh. Torsi penyeimbang tetap ada saat ban tergelincir. Itu sengaja tidak realistis: game ini santai, dan jatuh dari motor bukan bagian darinya. Pengendara juga menahan gas, rem, dan setir supaya roda tidak lama terangkat dan motor tidak berputar.

Alternatifnya, countersteer murni tanpa bantuan, ditolak karena sulit dikendalikan dengan keyboard dan peka pada 60 langkah per detik.

Motor memakai ulang ban, mesin, girboks, dan filter input milik mobil. Girboks mendapat `clutch_rpm`, yaitu kopling yang terbuka saat langsam; nilai 0 tetap konverter seperti sebelumnya. Lintasan Raizan di bangku uji sama persis sampai bit terakhir sebelum dan sesudah perubahan ini. Gigi mundur pada motor berarti pengendara mendorongnya mundur dengan kaki.

Setelah diuji di `testkit`, ketiga motor juga menempuh rute uji 12,4 km di Jolt (`--drive-test --vehicle=ID`). Sopir otomatisnya membidik dari tempat motor akan berada 0,55 detik kemudian, dan melaju 80 persen dari kecepatan mobil.

## D33. Banyak kendaraan dari satu cetakan

Setiap kendaraan punya tiga hal dengan nama yang sama: parameter di `godot/data/vehicles/ID.toml`, model di `godot/assets/cars/ID/model.glb`, dan `fit.toml` berisi letak mata, setir, lampu, dan bagian lain. Model dibuat skrip: `carkit.py` untuk mobil dan bus, `bikekit.py` untuk motor. Satu file pendek per kendaraan berisi garis samping, garis depan, jendela, dan lampunya. Ukuran dan jarak roda dibaca dari file data yang sama dengan fisika, dan tes menolak model yang tidak pas lagi. Raizan tetap memakai skrip lamanya.

Bentuknya sengaja tidak meniru satu mobil tertentu. Contohnya, jip tidak memakai tujuh celah tegak di grilnya, karena itu ciri merek asli.

Pilihan kendaraan ada di baris pertama garasi, disimpan di `user://vehicle.txt`. Kustomisasi berlaku untuk semua kendaraan. Baris yang tidak berarti untuk motor disembunyikan.

Pengendara motor adalah satu model yang dipotong per anggota badan. Lengan dan kaki dihitung setiap frame (dua tulang, tanpa animasi tersimpan): tangan ikut setang, satu kaki turun saat berhenti. Alternatifnya, model manusia jadi dari luar, ditolak untuk sekarang karena lisensi dan gaya harus dicek satu per satu.

## D34. Hak jalan, garis menyalip, dan lampu lalu lintas dihitung saat map dibangun

Semua aturan ini hasil hitungan dari geometri dan tag OSM. Yang tidak ada di OSM adalah tebakan rancangan, bukan data ukur.

**Hak jalan.** Jalan yang terus lurus di simpangan adalah jalan utama, dan jalan yang berakhir di sana memberi jalan. Kalau tepat dua lengan punya kelas tertinggi, dua lengan itulah jalan utamanya, walaupun jalannya berbelok. Lalu lintas di dalam bundaran selalu lebih dulu. Tag `give_way` dan `stop` paling jauh 50 m sebelum simpangan mengalahkan aturan ini untuk arah itu.

**Menyalip.** Hanya di jalan dua arah dengan satu lajur per arah, lebar minimal 5,5 m, di luar jembatan dan terowongan, dan minimal 60 m dari simpangan. Pengemudi di lajur kiri harus bisa melihat lajur lawan sejauh 14 detik pada batas kecepatan: 233 m pada 60 km/jam, 194 m pada 50 km/jam. Itu cukup untuk sekitar tujuh detik di sebelah kendaraan yang lebih lambat, sementara kendaraan dari depan menempuh jarak yang sama. Garis pandang dihitung setinggi 1,05 m, harus tetap di atas permukaan jalan dan tidak lebih dari 2,5 m di luar bahu. Bagian yang lebih pendek dari 100 m dihapus. Bangunan dan pohon tidak dihitung satu per satu.

Garis tengah mengikuti hasil yang sama: putus-putus berarti boleh, utuh berarti tidak, dan garis ganda utuh dan putus-putus berarti hanya sisi yang putus-putus yang boleh. Jalan yang lebih sempit dari 5 m tidak punya garis.

**Lampu.** Hanya di simpangan dengan `highway=traffic_signals` di node simpangan atau paling jauh 50 m sebelumnya. Tiap lengan satu kelompok. Dua lengan hanya hijau bersamaan kalau tidak ada lintasannya yang bersilangan, bersatu, atau berjarak kurang dari 2,4 m. Dalam praktik itu berarti satu fase per lengan, yang juga umum di Indonesia, dan tidak ada yang harus menunggu celah saat hijau. Hijau 15 sampai 25 detik menurut kelas jalan, kuning 3 detik, semua merah 2 detik. Simpangan dengan lebih dari delapan lengan tidak mendapat lampu dan ditulis di laporan build.

**Waktu dan gambar.** Warna lampu adalah fungsi murni `SignalPlan::light(kelompok, detik)`. Detiknya datang dari `Drive::clock`, yang maju bersama fisika dan berhenti di mode foto, jadi tidur atau waktu yang dipercepat tidak mengacaukan fase. Lalu lintas harus bertanya dengan jam yang sama. `crates/game/src/signals.rs` hanya menggambar jawabannya: satu multimesh per jenis tiang di tiap simpangan, dengan nomor lampu dan angka hitung mundur sebagai data per tiang. Silau malam adalah bidang tambahan di shader. Lampu sungguhan hanya dipasang di empat kepala terdekat. Tiangnya padat untuk mobil dan pejalan.

Yang disederhanakan: zebra cross hanya di jalan utama, jalan yang berakhir di simpangan hanya mendapat garis henti, dan di dalam simpangan tidak ada garis. Tidak ada belok kiri langsung, tidak ada fase pejalan kaki, dan simpangan jalan terbelah yang terdiri dari beberapa node diatur sebagai beberapa simpangan terpisah.

Map contoh mendapat lampu di simpangan Jalan Contoh Pesisir dan Jalan Contoh Desa, dan jalan kecil baru ke pantai tanpa lampu. Keduanya buatan. Nomor way contoh bergeser satu supaya jalan lama tetap berada di urutan yang sama.

## D35. Pengemudi lain adalah aturan sederhana, dan baru menjadi benda fisika di dekat pemain

**Otak.** `traffic-core` tidak mengenal Godot. Tiap pengemudi punya jalur di atas graf lajur, menjaga jarak dengan model IDM (Intelligent Driver Model), melambat untuk tikungan, memberi jalan sesuai D34, dan mematuhi lampu. Menyalip hanya di bagian yang diizinkan dan kalau celah di lajur lawan cukup sampai kembali ke kiri. Mobil pemain dan kendaraan yang lepas kendali adalah penghalang biasa bagi mereka. Yang berhenti di jalan akan diputari setelah ditunggu. Seed yang sama menghasilkan lalu lintas yang sama.

Semua angka perilaku ada di `godot/data/traffic.toml` dan merupakan **perkiraan rancangan**: jumlah kendaraan, porsi tiap jenis, dan kepadatan per jam tidak berasal dari data survei lalu lintas.

Alternatifnya, SUMO atau addon lalu lintas Godot, ditolak: yang pertama menambah program besar di luar game, yang kedua bergantung pada node dan `f32`.

**Benda.** Yang jauh hanya gambar. Dalam jarak 70 m tiap kendaraan punya badan Jolt yang digerakkan mengikuti pengemudinya. Begitu tersentuh pemain, pengemudinya dilepas (`Traffic::take`) dan Jolt mengambil alih. Setelah diam enam detik, kendaraan itu kembali ke lajurnya (`put_back`). Yang berdiri melintang meluruskan diri dulu pelan-pelan, dan yang tertinggal jauh menghilang. Motor yang tertabrak tidak roboh dan mobil tidak terguling, dengan alasan yang sama seperti D32. Tidak ada kerusakan.

**Gambar.** Modelnya sama dengan yang bisa dikendarai. Bagian badan digabung menjadi satu mesh per jenis dengan LOD otomatis, tanpa kabin, dan kacanya dibuat gelap supaya kabin kosong tidak terlihat. Lampu adalah satu permukaan yang membaca keadaannya dari instance uniform. Hanya beberapa kendaraan terdekat yang lampunya benar-benar menerangi jalan; yang lain menyala dan silau saja. Plat nomor diambil dari 32 nomor karangan berkode LN, kode yang tidak dipakai di Indonesia. Truk dan bus berplat kuning.

Yang disederhanakan: tidak ada pindah lajur di jalan yang punya beberapa lajur per arah, motor tidak menyelip ke depan di lampu merah, setang motor lain tidak ikut berbelok, dan tidak ada pejalan kaki.

## D36. Truk: kabin dari cetakan mobil, bak dari papan

Kabin truk dibuat dengan `carkit.py` seperti mobil lain, jadi cat, kaca, lampu, wiper, dan dasbor memakai kode yang sama. Semua yang ada di belakangnya adalah satu mesh tambahan bernama `Cargo`, dibuat dengan `truckkit.py` dari papan, pelat, terpal, dan tali. Bidang datar tidak lagi lewat SDF: satu papan cukup 44 segitiga dengan tepi yang tumpul. Kendaraan tanpa bak tidak punya mesh itu, dan model lama tidak perlu dibangun ulang.

`car_cargo.gdshader` membaca jenis permukaan (polos, gambar, kayu, kayu bercat, kain) dari UV. Rangka bak ikut warna dan motif garasi; papan dan lukisannya tidak. Seberapa banyak langit yang terlihat dari tiap sudut dihitung saat model dibuat, sama seperti bangunan di D31, supaya bagian dalam bak tidak terlalu terang.

Lukisan bak dan tulisannya digambar kode (`truckart.py`). Pemandangan dan kalimatnya karangan sendiri, bukan salinan lukisan truk yang ada.

Truk tiga sumbu tetap memakai fisika empat roda, dan sumbu belakang kedua hanya digambar. Alternatifnya, enam titik roda di `vehicle-core`, ditolak untuk sekarang: setiap bagian yang memakai `[_; 4]` ikut berubah, sedangkan bedanya di jalan santai hampir tidak terasa. Yang hilang ditulis di `docs/VEHICLES.md`.

## D37. Penyeberangan di area contoh lebih dulu

Milestone 5 memakai dua pulau buatan, karena ruas Bakauheni belum bisa dibangun tanpa file sumber. Pulau kedua (`data/sample_west`) dibuat lewat jalur data yang sama dan ditandai buatan. Letaknya di bidang proyeksi Sumatera, jauh dari lintang skala-benarnya, jadi galat skalanya 0,94%. Di pulau contoh pertama 0,32%. Setelah Merak dan Bakauheni asli dibangun, yang diganti hanya `region.toml` dan modelnya kalau perlu.

**Pelabuhan ada di `region.toml`, bukan di chunk.** Jumlahnya sedikit dan game harus mengenalnya sebelum chunk dimuat, jadi versi format tidak naik. Tanah pelataran adalah fungsi murni dari posisi, sama seperti jalan, sehingga tepi chunk tetap sama persis. Ujung jalan dipasang tepat ke pelataran, dan build berhenti kalau tidak ada jalan yang sampai ke sana. Ukurannya ditulis di `MAP_FORMAT.md`.

**Kapalnya simetris.** KMP Selat Mayang punya ramp dan anjungan di kedua ujung. Kendaraan masuk dari satu ujung dan keluar dari ujung lain tanpa mundur, dan kapal tidak perlu berputar di pelabuhan. Setelah tiba, nama kedua ujungnya ditukar, dan pelabuhan berikutnya melihat keadaan yang sama lagi. Separuh modelnya dipakai dua kali.

**Geladak yang diam untuk fisika.** Selama berlayar, mobil dan pejalan sebenarnya berada di salinan kapal yang tidak bergerak, 600 m di bawah dunia. Gambarnya dipindahkan ke kapal yang bergerak dan sedikit oleng. Alternatifnya, menggerakkan badan fisika kapal dengan mobil di atasnya, ditolak karena mobil akan merayap di geladak dan setiap pergeseran origin ikut mengguncangnya.

**Pindah pulau di tengah laut.** Tiap pulau punya bidang proyeksi sendiri. Di setengah perjalanan, saat tidak ada daratan di dekat kapal, seluruh posisi dipindahkan ke bidang pulau tujuan lewat lintang dan bujur, lalu map lama ditutup dan map baru dibuka. Bukit pulau seberang digambar dari `far.lnf` miliknya sebelum perpindahan itu.

**Kendaraan lain mengikuti garis.** Di pelataran dan di kapal mereka bukan lalu lintas dari D35, melainkan rombongan yang menempuh jalur tetap dan menjaga jarak. Setelah turun dari kapal, mereka diserahkan ke `traffic-core` begitu ada tempat di jalan. Lalu lintas yang tiba di ujung jalan pelabuhan berhenti di loket, ikut antre, atau berbalik kalau antreannya sudah penuh.

**Tiga pilihan dengan waktu game yang sama.** Skip, versi singkat, dan waktu nyata memajukan jam game sama jauh. Jam berangkat dan lamanya berasal dari jarak dan kecepatan 9 knot, bukan jadwal asli. Versi singkat menampilkan keberangkatan dan kedatangan dalam waktu nyata, dengan tiga adegan di antaranya. Perjalanan nyata boleh dilanjutkan dengan skip kapan saja.

**Fast travel** memakai layar loading yang sama. Waktu tempuhnya perkiraan: jarak lurus kali 1,35 dengan 38 km/jam, ditambah penyeberangan kalau beda pulau.

**Lampu kapal dan terminal dilukis di model.** Puluhan lampu sungguhan terlalu berat, jadi terang malamnya disimpan di vertex. Lampu sungguhan yang sedikit jumlahnya hanya menerangi kendaraan, dan mengabaikan kapal serta terminal supaya tidak terang dua kali.

Dua perbaikan cahaya ikut masuk. Warna kabut sebelumnya terlalu gelap karena Godot menganggapnya sRGB. `specular_occlusion` dimatikan karena memadamkan pantulan langit di laut dan jalan basah saat malam.

Yang belum bisa: jalan melingkar tertutup dalam satu way OSM, dan jam berangkat di papan terminal hanya gambar.

## D38. Tinggi tanah dari Copernicus, bukan DEMNAS

Pendaftaran DEMNAS gagal karena kode OTP dari situsnya tidak terkirim. Penggantinya Copernicus DEM GLO-30, yang bebas dipakai asalkan pernyataan lisensinya ditampilkan utuh. Teksnya ada di `region.toml` dan di bawah bilah layar loading. Atas pilihan pemilik proyek, tiga petaknya diunduh oleh agen, dan itu pengecualian dari aturan "jangan mengunduh data sendiri".

Jarak titiknya sekitar 30 m (DEMNAS sekitar 8 m), dan datanya memuat pucuk pohon dan atap. Cukup untuk Bakauheni-Kalianda. Untuk tikungan rapat Sitinjau Lauik, DEMNAS tetap lebih baik kalau situsnya pulih. Tool membaca keduanya, jadi yang diganti hanya daftar `dem`.

## D39. Dari peta mentah ke jalan yang bisa dilewati

Data contoh dibuat rapi, sedangkan data asli tidak. Aturan yang ditambahkan:

- **Yang diambil** hanya tol sampai jalan tersier beserta penghubungnya, sesuai cakupan v1. Chunk dibuat sejauh 900 m dari jalan (`corridor_m`), dan sisanya hanya medan jauh. Bagian jalan yang tidak tersambung ke jaringan utama tidak dibuat dan disebut di laporan.
- **Garis pantai** dari `natural=coastline`, bukan dari tinggi 0 m.
- **Lengan yang masuk miring** (ramp tol) menyatu lewat baji, bukan simpangan siku. Garis tepi terbuka di sepanjang baji itu.
- **Persilangan tidak sebidang** dijaga paling sedikit 6,5 m. Kalau data hanya menandai jalan di bawah, misalnya terowongan pendek, yang di atas menjadi jembatan. Terowongan lain menjadi galian terbuka (D72).
- **Jalan yang sejajar** saling menarik tingginya, supaya ramp dan jalan utama tidak saling menimbun. Jalan yang tetap lebih tinggi dari 2,5 m di atas perkerasan sebelahnya, tanpa ruang untuk lereng, dilanjutkan sebagai jembatan.
- **Sisi jalan** turun 3,5 m, sehingga berfungsi sebagai dinding penahan di tempat sempit.
- **Jalan satu arah** kelas tersier ke atas dianggap punya dua lajur kalau OSM tidak menyebut jumlahnya, karena jalan sekelas itu dibelah supaya kendaraan bisa saling mendahului. Lebar tetap ditandai perkiraan.

Alternatif membetulkan data OSM dengan tangan ditolak: hasilnya hilang tiap kali data diperbarui.

## D40. Bangunan asli, model sendiri

OSM memberi denah bangunan, hampir selalu tanpa jenis dan tinggi. Tiap denah diganti persegi panjang terkecil yang memuatnya, lalu diisi model yang bentuknya paling cocok, diregangkan 0,55 sampai 1,45 kali. Denah besar diisi beberapa model berderet, atau aula dan gudang (`Hall`). Jadi **letak, arah, dan ukurannya mengikuti peta, sedangkan rupanya karangan**.

Yang dilewati dihitung di laporan: terlalu kecil, menutup jalan, di tanah miring, atau terlalu besar. Kalau region punya bangunan dari peta, rumah karangan tidak ditambahkan. Warung, bengkel, pagar, dan tempat singgah tambahan di tepi jalan utama masih karangan.

Penggunaan lahan dari OSM dipakai kalau ada. Sebagian besar area belum dipetakan, dan di sana jenis lahan tetap ditebak dari tinggi dan lereng. Relasi multipolygon dibaca sejak D44.

## D41. Medan jauh per petak besar

Region asli punya ribuan chunk medan jauh. Satu mesh per chunk terlalu banyak untuk digambar satu per satu, jadi medan jauh digabung per 8 x 8 chunk dan dibentuk ulang saat chunk rinci di dalamnya muncul atau hilang.

## D42. Sitinjau Lauik: jalan lama, curam seperti sumbernya

Yang dibangun adalah **jalan sebelum jalan layang selesai**. Di data OSM yang dipakai (suntingan sampai Desember 2026), jalan layang masih bertanda sedang dibangun dan direncanakan, dan tool tidak membuat jalan seperti itu. Tahun datanya disebut di layar loading.

Batas biasa jalan nasional (10%) meratakan tanjakannya, jadi `data/sitinjau/overrides.toml` menaikkannya:

- Dari jembatan sebelum Panorama 1 sampai Panorama 2, garis tengah dibatasi 22%. Acuannya [Antara](https://sumbar.antaranews.com/berita/725921/fly-over-sitinjau-lauik-akan-atasi-masalah-gradien-dan-radius-tikungan): tanjakan paling besar 26%, radius tikungan sekitar 15 m. Di sisi dalam tikungan jepit jalurnya lebih pendek, sehingga lebih curam dari garis tengahnya.
- Tinggi tanah dirata-ratakan sejauh 25 m (`profile_smoothing_m`, setelan baru per ruas). Data Copernicus naik turun kecil di sepanjang tanjakan, kemungkinan karena pucuk pohon. Dengan perataan 15 m, 6,0% titik jalan malah menurun. Dengan 25 m tinggal 2,7%.
- Ruas di bawah dan di atasnya dibatasi 14%. Angka ini pertimbangan sendiri, tanpa sumber.

Satu pembanding tinggi: dokumen desain jalan layang ([JICE](https://riset.unisma.ac.id/index.php/JICE/article/view/25099/17687)) menyebut titik awalnya 379,2 m, dan Copernicus memberi 382,9 m di sekitar tempat itu. Satu titik belum membuktikan seluruh tanjakan.

Lebar 7 m dan bahu 1,4 m adalah nilai baku, karena tidak ada sumber yang menyebut lebar aslinya. Jumlah lajur mengikuti OSM: dua lajur di tanjakan, empat lajur di atas Panorama 2.

## D43. Jalan utama melebar di tikungan tajam

Roda belakang truk memotong tikungan, jadi jalan nasional, primer, dan sekunder dilebarkan di sana. (Sekunder ditambahkan 25 Desember 2026: di tikungan jepit dekat Bukittinggi, lajur dalamnya lebih sempit dari radius putar mobil.) Tambahannya per lajur `8² / 2R` meter, dari 0,4 sampai 2,5 m, untuk paling banyak dua lajur. Tepi dalam tetap di tempatnya dan garis tengah bergeser ke luar, sehingga radiusnya ikut membesar. Di tikungan Panorama 1, lebarnya menjadi 11,4 m dan radius garis tengahnya 11 m. Ini **perkiraan** dari ukuran truk umum, bukan pengukuran di tempat. Di dekat simpangan dan jembatan tidak ada pelebaran.

Perkerasan yang lebar di tikungan menanjak terpuntir, dan segitiga tanah tidak mengikutinya dengan tepat. Tanah di bawahnya diturunkan sedikit lebih dalam sesuai besarnya puntiran.

## D44. Pagar pengaman dan hutan

**Pagar** disimpan per potongan jalan di bagian `RAIL` chunk (format 7) dan mengikuti kemiringan jalan. Letaknya dari `barrier=guard_rail` di OSM kalau ada. Itu baru empat garis di Sitinjau Lauik dan tidak ada di Bakauheni, jadi sisanya **perkiraan**: di jalan utama yang tanahnya, 12 m di belakang pagar, turun lebih dari 6 m, atau lebih dari 3 m di sisi luar tikungan. Pagarnya menahan mobil dari kedua sisi. Alternatifnya, model pagar yang dipasang satu per satu, ditolak karena sambungannya bertangga di tanjakan 20%.

**Hutan.** Relasi multipolygon dibaca, dan yang garis luarnya tidak lengkap di file dilewati dan disebut di laporan. Di region dengan bangunan asli, lahan kosong yang belum dipetakan di atas 250 m dianggap hutan. Lereng berhutan baru gundul di atas kemiringan yang lebih besar, kecuali dekat jalan yang memotong bukit. Kelapa tidak tumbuh di atas 600 m.

## D45. Merak dan Bakauheni: satu dermaga, terminal karangan

Kapal bersandar di tempat **Dermaga 5 Merak** dan **Dermaga 6 Bakauheni** menurut OSM. Keduanya dipilih karena garis pantai dan ruang di belakangnya cocok dengan model terminal yang sudah ada. Letak dermaga dan arahnya mengikuti peta. Pelataran, loket, ruang tunggu, kapal, dan nama operatornya karangan. Dermaga lain tidak dibuat.

Jalan di dalam pelabuhan bertanda `service` di OSM, dan kelas itu biasanya tidak dibangun. `overrides.toml` sekarang bisa:

- **menaikkan kelas satu jalan** (`class`), supaya hanya jalan yang dibutuhkan ikut dibangun;
- **menambah jalan yang tidak ada di peta** (`[[links]]`), dari node OSM atau titik lintang-bujur. Tiap jalan seperti ini ditulis di `report.txt` sebagai "BUATAN, tidak ada di peta". Ada satu di Bakauheni dan empat di Merak, semuanya di antara gerbang dan pelataran.

Jalan masuk Bakauheni dibuat satu lajur. Dengan dua lajur, kendaraan dari Jalan Trans Sumatera masuk di lajur kiri dan tidak bisa berbelok kanan ke pelataran. Jumlah lajur dan lebarnya perkiraan.

Merak dibangun sebagai region sendiri, 16,9 sampai 20,9 km sekali jalan. Batas selatannya 5,985 LS karena data tinggi di selatan 6 LS belum ada.

## D46. Alur kapal

Garis lurus antara dua dermaga asli memotong garis pantai. Tiap pelabuhan punya `channel`: titik yang dilalui kapal sampai ke laut terbuka. Rutenya disusun dari kedua pelabuhan dengan belokan melengkung. Di Bakauheni alurnya lewat selatan pulau-pulau kecil di depan pelabuhan, bukan mengikuti garis feri di OSM. Garis itu berputar tajam tepat di depan Dermaga 6, 35 m dari garis pantai, sedangkan kapal di game keluar lurus dan berbelok dengan radius paling kecil 254 m. Rutenya karangan dan bukan petunjuk pelayaran.

## D47. Jalan yang bertemu di atas jembatan

Di simpang susun Merak, dua jalan bertemu di atas jembatan. Tool belum menangani itu.

- **Tidak ada pagar jembatan di sisi yang terbuka.** Bit 32 dan 64 di jalan satu arah sekarang juga berlaku untuk dua jalan yang berbagi satu jembatan. Tepi luar pertemuannya diberi pagar pengaman.
- **Timbunan yang menyentuh ujung jembatan tinggi** ikut dijadikan jembatan. Sebelumnya tanahnya menembus lantai jembatan.
- **Lajur pindah hanya di dekat ujung jalannya sendiri**, dan selesai pindah sebelum aspalnya habis.
- Tiga tes baru menjaganya di semua region: ada jalan di bawah tiap lajur, tidak ada pagar yang memotong lajur, dan dari jalan umum ada rute ke pelataran dan kembali.

## D48. Kedua pulau dibaca sekali

Di tengah selat, peta pulau asal diganti peta pulau tujuan. Dulu file peta dibaca dan semua perbukitan jauh disusun di frame itu juga, sehingga gambar tersendat.

Sekarang indeks, atlas, dan medan jauh kedua pulau dibaca saat loading dan disimpan bersama (`Island`). Medan jauh pulau di seberang memakai mesh yang sama dengan medan jauh saat pulau itu dimasuki, jadi di tengah selat hanya letaknya yang berubah. Mesh itu per petak 8 x 8 chunk (D41), sehingga pulau seberang juga jauh lebih ringan digambar.

Alternatif menyusunnya di thread lain selama pelayaran ditolak: hasilnya tetap harus diserahkan ke Godot di thread utama, dan bentuk yang sama akan disusun dua kali.

## D49. Pembaca `.osm.pbf` sendiri

File satu provinsi atau pulau hanya ada dalam format `.osm.pbf`. Pembacanya ditulis sendiri di `map-builder/src/pbf.rs`. Formatnya kecil dan `flate2` sudah dipakai, jadi tidak perlu dependensi baru untuk protobuf atau OSM.

**Yang disimpan hanya yang dibutuhkan region.** File dibaca beberapa kali, blob demi blob, di semua core:

- Pertama dicari jalan yang akan dibangun, lalu ditandai jalur di sekitarnya selebar `corridor_m` ditambah 2 km.
- Di dalam jalur itu semuanya disimpan. Jalan dan garis luar yang keluar dari jalur tetap utuh.
- Garis pantai dan penggunaan lahan disimpan di seluruh batas region, karena perbukitan jauh dan laut membutuhkannya.

`osm` di `region.toml` sekarang berupa daftar. Beberapa file `.osm.pbf` yang bersebelahan digabung, dan yang tercatat di dua file dipakai sekali. Jalan yang sebagian node-nya tidak ada di file dipotong menjadi bagian terpanjang yang utuh.

Tes mengubah data Merak dan Sitinjau Lauik ke PBF lalu membangunnya lagi. Semua file peta keluar sama persis. Hanya `report.txt` yang berbeda, karena menghitung juga tempat di luar region.

**Tebakan rupa bangunan memakai ID bangunan di OSM.** Sebelumnya dipakai nomor urutnya di file, sehingga satu bangunan yang ditambah atau tidak dibaca mengubah rupa semua bangunan sesudahnya. Akibatnya, rumah di peta yang sudah ada berganti rupa satu kali.

## D50. Jembatan layang di kota

Peta sampai Bandar Lampung berhasil dibangun, tetapi jembatan layangnya salah. Ada jembatan 9 m yang naik 100 m. Penyebabnya, jembatan dan jalan yang lewat di bawahnya sering bertemu di simpang yang sama, sehingga keduanya saling mengangkat tanpa batas. Sekarang:

- **Jalan bawah tidak ikut naik.** Aturan "jalan berdampingan disamakan tingginya" tidak berlaku di sekitar persilangan tak sebidang. Dua jalan yang menyatu dianggap berpisah begitu salah satunya masuk jembatan, walaupun di peta aspalnya bertumpuk.
- **Angkatannya terbatas**, paling tinggi 14 m. Kalau masih kurang, berturut-turut: jembatan diberi tumpuan di titik lintasnya sehingga bentuknya naik lalu turun, opritnya boleh 1,4 kali lebih curam dari batas kelasnya, dan simpang di ujungnya dinaikkan paling tinggi 5 m.

Di antara 121 persilangan pada peta percobaan itu, ruang terendah naik dari -28 m menjadi 6,36 m. Bentuk jembatannya hasil hitungan dari letak di peta, bukan data tinggi asli.

## D51. Tahap pertama perluasan berhenti di tepi Bandar Lampung

Region `bakauheni` diperluas ke utara dan barat sampai Panjang dan gerbang tol Kota Baru, dari provinsi Lampung di OpenStreetMap France. Nama foldernya tetap, karena feri dan perintah yang sudah ada memakainya.

Pusat kota sengaja belum masuk. Peta percobaan yang memuatnya gagal di empat pemeriksaan data asli: persimpangannya lebih rapat daripada bentuk mulut simpang yang dibuat sekarang. Semua contoh kegagalannya ada di dalam atau di pinggir kota, jadi bagian luarnya bisa dipakai lebih dulu.

Tiga hal dibenahi untuk ruas ini, dan berlaku juga di peta lain:

- **Jalan lurus tetap lurus.** Di OSM, ruas lurus 1,7 km hanya punya dua titik, sedangkan tikungannya rapat. Kurva yang melewati titik-titik itu melebar sampai 5 m di ruas lurus dan 12 m di sudut jalan. Sekarang ruas panjang diberi titik bantu di dekat ujungnya. Selisih 99% titik turun dari 3,40 m menjadi 1,85 m.
- **Lajur di persimpangan mengikuti aspal.** Sebelumnya tingginya lurus dari ujung ke ujung, sampai 0,34 m di atas aspal. Batas di tes diperketat dari 0,35 m menjadi 0,15 m.
- **Pagar jembatan kembar** tidak lagi berdiri di jalur sebelahnya, di tempat salah satu jembatan mulai lebih dulu.

## D52. Mobil diputar balik di ujung peta

Peta berakhir di batas chunk, dan mobil yang lewat jatuh ke laut. Sekarang mobil ditaruh lagi di jalan yang mengarah kembali, dengan pesan. Di jalan satu arah dipakai jalur sebaliknya. Tombol reset juga tidak menaruh mobil lebih dekat dari 12 m ke batas.

Dinding atau portal di jalan ditolak untuk sekarang: di jalan tol 100 km/jam itu berarti tabrakan, dan letaknya berubah setiap kali peta diperluas.

## D53. Mobil yang tidak bisa jalan sendiri ditolong

Tombol kembali ke jalan sudah ada, dan mobil yang tenggelam atau berada di bawah tanah sudah dipindahkan otomatis. Tiga keadaan belum ditangani:

- **Mobil pemain terguling.** Kalau miring lebih dari 60 derajat dan diam 2,5 detik, mobil ditaruh di jalan terdekat, dengan pesan. Mobil yang jatuh dari jembatan tetapi tetap berdiri di atas rodanya dibiarkan, karena tanah di luar jalan memang boleh dijelajahi.
- **Tersangkut.** Gas diinjak empat detik tanpa bergerak memunculkan petunjuk tombolnya. Mobil tidak dipindah sendiri, supaya pemain yang sedang menahan gas di belakang truk tidak tiba-tiba hilang dari antrean.
- **Kendaraan lain yang terlempar jauh dari lajurnya.** Sebelumnya terus berdiri dengan lampu hazard sampai pemain pergi. Sekarang, 25 detik setelah tertabrak, kendaraan itu ditaruh lagi di lajurnya begitu tempatnya kosong (`Traffic::put_home`).

## D54. Telolet

Bus membawa klakson angin, ditandai `air_horns` di file kendaraannya. Bawaannya telolet tiga nada, dan di garasi ada enam pola. Sekali tekan, polanya dimainkan sampai selesai.

Suaranya **rekaman asli** dari Freesound berlisensi CC0 (`ASSETS.md`), bukan nada buatan seperti klakson lain. Isinya hanya tiga nada klakson dalam beberapa pola, tanpa potongan lagu. Rekaman telolet lain yang ditemukan memainkan lagu orang atau tidak punya lisensi yang jelas, jadi tidak dipakai. File WAV-nya ditanam di program (0,9 MB), karena seluruh suara dicampur di `synth.rs` tanpa Godot. Letak tiap pola di rekaman itu ditulis di kode.

Pola keenam, "Telolet joget", melodinya buatan sendiri. Bunyinya tetap dari rekaman itu: tiga klakson yang terdengar sendiri-sendiri, dan dua nada tinggi dari klakson yang diputar lebih cepat. Telolet "Magic in the Air" yang diminta tidak dipakai, karena itu lagu Magic System yang masih berhak cipta.

**Klakson sendiri.** Pemain boleh memakai file suaranya sendiri: `klakson.mp3`, `.ogg`, atau `.wav` di folder data game (`own_horn.rs`). File itu tetap di komputernya, tidak masuk repo, dan hanya dipakai kendaraan pemain. Paling lama 30 detik. Tekan sekali untuk memutar, tekan lagi untuk berhenti.

Bus lain menjawab klakson pemain dalam jarak 70 m, dan menyapa pemain yang berdiri di dekat jalan. Satu bus paling cepat menjawab lagi setelah 12 detik. Di antrean bus tetap memakai klakson biasa.

## D55. Persimpangan rapat, bundaran, dan bahu yang berdempetan

Jalan di Cilegon dan Serang membuka kesalahan yang tidak muncul di Bakauheni. Semuanya dibenahi di `map-builder`, jadi berlaku di semua peta:

- **Persimpangan yang berdempetan bekerja sebagai satu.** Lajur menyambung lewat semua mulut simpang di dalamnya, dan jalan keluar yang melawan arah atau memutar tajam hanya dipakai kalau tidak ada yang lain. Belokan paling sempit berjari-jari 7 m.
- **Bundaran tidak putus di titik awalnya.** Garis jalan yang tertutup punya titik awal di peta. Kalau mulut simpang jatuh di situ, bundarannya kehilangan lajur.
- **Bahu dibagi dua.** Dua jalan yang berdampingan dengan beda tinggi 0,2 sampai 2,5 m tidak lagi menaruh bahunya di atas aspal sebelahnya. Bahu tersempit 0,15 m.
- **Mulut simpang yang terlipat** dibalik supaya permukaannya menghadap ke atas.
- **Pagar** dilepas di tempat jalan lain masuk, dan di tanah berdiri paling dekat 0,32 m dari aspal.

Tes baru memeriksa undakan di bawah roda: paling tinggi 0,30 m di tengah lajur dan 0,45 m di bawah roda, 0,8 m di kiri dan kanannya. Batas kedua lebih longgar karena roda bagian dalam boleh memotong bahu di belokan.

## D56. Merak-Balaraja, tahap kedua perluasan

Region `merak` diperluas ke selatan dan timur, dari provinsi Banten di OpenStreetMap France: tol Merak-Jakarta sampai Balaraja (106,50 BT), jalan lama lewat Cilegon dan Serang, dan pangkal tol Serang-Panimbang. Nama foldernya tetap karena feri memakainya.

**Berhenti di Balaraja, belum di Jakarta.** Peta percobaan sampai tepi Jakarta (106,72 BT) berhasil dibangun, tetapi butuh 505 detik dan 3.089 MB untuk 605.721 bangunan, dan belum diperiksa. Tangerang dan Jakarta menjadi tahap berikutnya.

**Lebar tol di peta tidak selalu dipercaya.** Sekitar separuh panjang tol ini punya `est_width` atau `width` di OSM yang menyisakan 2 sampai 3,3 m per lajur, misalnya tiga lajur di jalan selebar 6 m. Untuk jalan tol, lebar di bawah 3,3 m per lajur diabaikan. Yang dipakai adalah jumlah lajurnya dikali 3,6 m, dan ditandai perkiraan. Di jalan nasional dan provinsi, `est_width` di bawah 2,75 m per lajur juga diabaikan, sedangkan `width` hasil ukur dipakai. Di jalan yang lebih kecil lebar dari peta selalu dipakai, karena jalan sempit di sana memang ada. Lebar di `overrides.toml` selalu menang.

## D57. Region sepanjang satu pulau

Membangun semua isi region di memori tidak cukup untuk ratusan kilometer jalan. Sekarang:

- Tinggi tanah dihitung per blok saat diminta, dan hanya blok yang terakhir dipakai yang disimpan.
- Chunk ditulis ke disk begitu selesai.
- Dari bangunan di OSM hanya garis luarnya yang disimpan.
- Tinggi jalan dihitung paralel per tingkat: jalan yang menempel pada jalan lain menunggu jalan itu. Hasilnya sama dengan cara lama, dan kelima peta lama identik byte demi byte saat perubahan ini masuk.

Tes `real_region` juga tidak lagi membangun peta di memori. Ia membaca peta jadi di `data/build`, sepotong demi sepotong. Peta harus dibangun ulang dulu setelah `map-builder` berubah.

## D58. Merak-Jakarta

Region `merak` sekarang sampai 106,97 BT: Tangerang, seluruh Jakarta, dan tepi Bekasi, dari tol sampai jalan tertier. Nama foldernya tetap, seperti D56.

Simpang susun Jakarta belum sempurna. Tes menghitung tempat yang masih salah menurut jenisnya, dan gagal kalau jumlahnya naik (`JAKARTA` di `real_region.rs`). Peta lain harus nol. Pilihan lain, yaitu membuang jalan kecil di Jakarta, sudah dicoba dan hampir tidak mengurangi kesalahannya, karena sebagian besar ada di jalan tol dan jalan utama yang bertumpuk.

## D59. Ruang di simpang susun

Tinggi tiap jalan dihitung sendiri-sendiri, jembatan demi jembatan. Di simpang susun besar cara itu menyisakan ruang yang terlalu rendah: 235 persilangan di Jakarta kurang dari 6 m, sebagian bahkan bersentuhan. Sekarang ada langkah kedua (`stack.rs`): semua jalan dalam 900 m dari tempat yang salah digeser naik atau turun bersama-sama, sesedikit mungkin, sampai semuanya muat.

- Yang dijaga: ruang 6,5 m di persilangan, tanjakan paling besar 1,3 kali batas kelas jalan, lengkung puncak dan lembah, dan tinggi yang sama di persimpangan dan jalan yang bergabung.
- Jembatan bergeser lima kali lebih mudah daripada jalan di atas tanah.
- Dua jalan yang aspalnya bertumpuk dengan beda tinggi di bawah 1,7 m disamakan tingginya, kalau tidak ada yang lebih penting.
- Timbunan yang kakinya akan menutup jalan di sebelahnya menjadi jalan layang, begitu juga celah pendek di antara dua jembatan.

Peta tanpa tempat yang salah tidak berubah.

## D60. Bahu tol diaspal, lajur tidak berubah

Setiap penampang jalan sekarang menyimpan bahu kiri dan kanan sendiri-sendiri, dan berapa bagiannya yang diaspal. Di tol, bahu luar (kiri) diaspal 2,75 m dan bahu dalam (kanan) 1,0 m. Di luar itu tetap ada tepi tanah sempit yang turun 0,22 m. Nilainya ada di `road_defaults.toml`, dan merupakan **perkiraan** untuk tol Indonesia, karena OSM di ruas ini tidak mencatat lebar bahu.

Lebar perkerasan di map tetap berarti lebar lajur. Jadi letak lajur, garis tepi, dan lalu lintas tidak berubah, dan garis tepi yang utuh otomatis berada di antara lajur dan bahu. Cara lain, yaitu melebarkan perkerasan lalu menggeser lajurnya, ditolak karena menyentuh semua yang menghitung dari tepi aspal.

- Bahu aspal menyempit dengan landai (1:12) di mulut jalan keluar, di sebelah jalan lain, dan di pelataran. Ia tidak pernah lebih lebar dari bahu yang sudah direncanakan.
- Jalan penghubung simpang susun (`motorway_link`) tidak diberi bahu aspal.
- Berjalan di bahu aspal tidak dianggap keluar jalan.
- Versi format map naik menjadi 8. Bagian `TOLL` dan `SIGN` (D61, D62) masuk di versi yang sama.

## D61. Gerbang tol

Letaknya dari titik `barrier=toll_booth` di OSM. Yang digambar adalah rancangan sendiri: atap, pulau dengan gardu, palang, dan lampu lajur. Tidak ada nama, warna, atau lambang operator asli. Nama di atap adalah nama tempat gerbang itu di OSM, tanpa kata "GT" atau "Toll Plaza".

- **Jumlah gardu** mengikuti jumlah lajur di OSM, paling sedikit dua. Bentuk pelataran asli jarang ada di peta, jadi jumlah ini **perkiraan** dan biasanya lebih sedikit dari aslinya.
- **Jalannya ikut melebar.** 48 m sebelum dan sesudah gerbang jalan memakai lajur gerbang yang berjarak 5,1 m, dan melebar sebelum itu. Kalau dua arah berdekatan, keduanya digeser paling jauh 3 m supaya muat. Lajur pada peta sudah lewat di antara pulau, jadi lalu lintas dan autopilot tidak butuh aturan khusus.
- **Kalau tidak muat**, jumlah lajurnya dikurangi. Kalau satu pun tidak muat, gerbangnya tidak dibuat dan dicatat di `report.txt`.
- **Palang membuka sendiri** untuk pemain dan kendaraan lain. Tidak ada uang, kartu, atau antrean bayar. Batas kecepatannya 20 km/jam. Pulau dan gardu padat, palang tidak.

Gerbang di pintu pelabuhan tidak dibuat dengan cara ini, karena pelabuhan punya loketnya sendiri (D45).

## D62. Rambu dari data, tanpa angka karangan

Semua rambu disusun saat build dari OSM dan dari bentuk jalan, lalu digambar di game sebagai pelat dan huruf. Aturannya ada di `crates/map-builder/config/signs.toml`.

- **Petunjuk hijau** memakai nama dan nomor jalan keluar serta tag `destination`. Jarak 1 km dan 500 m diukur di sepanjang jalan yang dibangun. Tiangnya boleh bergeser paling jauh 3% dari jarak itu. Kalau tetap tidak ada tempat, rambunya tidak dibuat.
- **Daftar jarak** hanya menyebut jalan keluar yang memang ada di map, dengan jarak dari jaringan jalan. Kota di luar map tidak disebut.
- **Batas kecepatan** hanya dipasang di jalan yang punya tag `maxspeed` atau `minspeed`. Nilai baku dari `road_defaults.toml` tidak pernah tampil di rambu.
- **Tikungan** diberi rambu kalau gaya ke sampingnya pada batas kecepatan melewati 2,4 m/s². Letaknya **perkiraan**, bukan rambu yang tercatat.
- **Patok kilometer** dihitung dari nomor jalan keluar, karena di tol nomor itu adalah kilometernya. Dibuat hanya kalau sedikitnya dua nomor berbeda cocok satu sama lain dalam 1,1 km, jadi ketelitiannya juga sekitar itu.
- Nama perusahaan di tag tujuan dilewati (`drop`), dan salah ketik yang jelas dibetulkan (`[rename]`).

Rambu berdiri di kiri jalan. Rambu gantung di atas jalan belum ada. Tiangnya padat, papannya tidak.

## D63. Menara Siger sebagai tengara

**Tempat dari OSM, bentuk dari angka yang dipublikasikan.** Menara ada di OSM sebagai node 11007638844 di 5,865348 LS 105,749798 BT, tanpa garis luar bangunan. Pelatarannya ada sebagai way 381413132. Tinggi 32 m, tapak 50 x 11 m, enam lantai, sembilan kerucut, warna kuning dan merah, serta payung putih, kuning, dan merah di puncak berasal dari [Wikipedia Indonesia](https://id.wikipedia.org/wiki/Menara_Siger) dan [Wikipedia Inggris](https://en.wikipedia.org/wiki/Siger_Tower). Panjangnya juga disebut di [jurnal ISI Yogyakarta](https://journal.isi.ac.id/index.php/PRO/article/view/2427/918).

**Yang tebakan:** arah 110 derajat (dari bentuk pelataran di OSM), susunan teras, jendela, tangga, bentuk tiap kerucut, dan lampu sorot malam. Tidak ada sumber untuk itu. Pelataran ditaruh 60 m di atas laut. Wikipedia menyebut bukit sekitar 110 m, tetapi model elevasi memberi paling tinggi 67 m dalam jarak 240 m dari menara, dan jalan di sekitarnya memakai model elevasi yang sama.

**Bukan objek chunk.** Objek chunk hanya terlihat di sekitar pemain, sedangkan menara harus terlihat dari feri. Karena itu ada `[[landmarks]]` di `region.toml`, dan game menggambar tengara selama peta terbuka, juga dari pulau seberang. Tiga model berganti menurut jarak: 40.284 segitiga sampai 380 m, 2.042 sampai 1.600 m, dan 514 sesudahnya. Satu tengara selalu satu panggilan gambar, ditambah bayangannya di dekat. Cahaya lampu sorot dihitung sekali oleh `make_siger.py` dan disimpan di UV2, jadi malam hari tidak ada lampu tambahan yang dihitung.

Pembangun map meratakan tanah di bawah pelataran dan tidak menaruh pohon dalam jarak 14 m.

## D64. Rumah khas daerah dipilih dari data region

OSM hanya punya garis luar bangunan, jadi rupa setiap rumah adalah tebakan. `[buildings.share]` di `region.toml` sumber menentukan peluang tiap model di antara yang muat. Nilai baku ada di `SHAPES` (`scenery.rs`), dan tipe daerah bernilai 0 kalau region tidak menyebutnya.

| Region | Tipe | Hasil build |
|---|---|---|
| `bakauheni` | rumah panggung Lampung (nuwo) | 2.030 dari 78.492 bangunan (2,6%) |
| `merak` | rumah bilik bambu Sunda, atap julang ngapak | 6.785 bangunan (2,9%) |
| `sitinjau` | rumah gadang bergonjong | 210 bangunan (4,2%) |

Rumah khas berdiri sendiri, tidak berderet, dan direntangkan paling jauh 0,72 sampai 1,35 kali supaya bentuknya tetap. Tapaknya mengikuti OSM seperti rumah lain. Di `sitinjau` separuh musholla beratap gonjong (`horned_prayer_rooms`). Denahnya sama dengan musholla biasa, jadi tempat sholat dan wudu tidak berubah. Musholla beratap tumpang yang sudah ada tetap dipakai di Banten dan Lampung.

Ciri rumah diambil dari tulisan umum tentang [rumah adat Lampung](https://www.goodnewsfromindonesia.id/2023/01/16/macam-macam-rumah-adat-lampung-tak-hanya-nuwou-sesat), [rumah tradisional Sunda](https://en.wikipedia.org/wiki/Sundanese_traditional_house), dan [rumah gadang](https://en.wikipedia.org/wiki/Rumah_gadang). Tidak ada rumah tertentu yang ditiru.

Jenis objek bertambah empat dan nomornya bergeser, jadi versi format map naik ke 8. Map harus dibangun ulang.

## D66. Rem angin dan turbo

Suaranya potongan **rekaman CC0** dari lima unggahan di Freesound (`ASSETS.md`), digabung dalam satu WAV 0,4 MB yang ditanam di program. Rekaman lain yang keterangannya menyebut sumber dari orang lain tidak dipakai.

**Rem angin** dinyalakan dengan `air_brakes` di file kendaraan, sekarang bus Tenryu Liner dan truk Daitetsu 26. Goriki 6 tidak, karena truk seukuran itu biasanya memakai rem hidraulis. Udara mendesis saat pedal dilepas (makin keras kalau tadi diinjak dalam), saat ganti gigi, saat rem parkir ditarik, dan saat tangki penuh lagi setelah kompresor bekerja. Bus dan truk lain di jalan juga, misalnya saat berangkat dari lampu merah.

**Turbo** terdengar di semua mesin bertenaga turbo, paling jelas di diesel. Siulannya rekaman yang diputar lebih cepat saat tekanannya naik. Nada tertingginya 4,3 kHz untuk mesin besar dan 5,6 kHz untuk diesel kecil, dipilih di sekitar 5 sampai 5,5 kHz yang terukur di rekaman pikap diesel. Saat gas dilepas terdengar "stututu": delapan letupan udara sungguhan dari mobil turbo yang lewat, sekitar 20 kali per detik di rekamannya, dan diputar 0,88 kali untuk mesin kecil atau 0,7 kali untuk mesin besar. Keras-lemahnya perkiraan dan perlu dinilai telinga manusia.

## D67. Mesin mobil dari rekaman

Mesin yang dihitung terdengar seperti motor, jadi mobil, bus, dan truk memakai rekaman mobil asli (`ASSETS.md`). Hampir semuanya CC0, satu CC BY 4.0 yang pembuatnya disebut di sana. Motor tetap dihitung.

Rekamannya mesin yang putarannya naik dan turun, sebagian di dyno. Setiap siklus mesin (dua putaran) di dalamnya ditandai lebih dulu di `engines.txt`, dari nada ledakannya. Saat main, dicari tempat yang direkam pada putaran terdekat, lalu rekaman itu diputar menerus, sedikit lebih cepat atau lambat supaya pas. Kalau kecepatannya sudah harus ditekuk lebih dari 11%, tempat lain mengambil alih di titik siklus yang sama. Percobaan pertama menyambung potongan 0,3 detik secara acak, dan itu terdengar sintetis.

Ada empat kelompok: diesel kecil, diesel besar (di atas 4 liter), bensin empat silinder, dan bensin enam silinder. Diesel besar dan kedua mesin bensin memakai mobil lain untuk putaran rendah. Warna suara mesin bensin di putaran rendah didekatkan dengan filter ke rekaman utamanya. Semuanya 7 MB di dalam program.

## D68. Hujan ringan, badai petir, dan air di kaca

Ada tiga tingkat hujan: ringan, hujan, dan badai. Di badai, petir menyambar tiap 6 sampai 24 detik pada jarak 350 m sampai 6,9 km. Guntur menyusul dengan kecepatan suara (343 m/s), jadi jaraknya bisa dihitung dari jeda. Petir dekat memakai rekaman yang tajam, petir jauh rekaman yang bergemuruh. Letaknya acak dan tidak pernah mengenai apa pun: petir di sini cuma cuaca.

Dari kamera luar, tetes air menempel dan mengalir di layar (`lens_drops.gdshader`) dan membiaskan gambar di belakangnya. Dari kabin tidak ada air di layar, karena airnya di kaca mobil. Wiper harus dinyalakan pemain sendiri (X, atau D-pad bawah) dan tidak pernah menyala otomatis. Saat hujan mulai, game mengingatkannya sekali. Karena D-pad bawah dipakai wiper, kualitas grafis di stik hanya bisa diganti saat jalan kaki.

## D69. Dua pulau penuh

Region `java` dan `sumatra` berisi semua jalan tol dan jalan nasional (kelas `motorway` dan `trunk` di OSM) di kedua pulau: Trans Jawa, Pantura, jalur selatan, Lintas Sumatera, dan ruas tol Trans Sumatera yang sudah ada di peta. Tadinya rencananya ruas demi ruas, tetapi pembangun peta ternyata sanggup sekaligus, dan pemain tidak perlu berpindah peta di tengah jalan.

- **Jalan kecil tidak ada di sana.** Rinciannya ada di region kecil: `merak`, `bakauheni`, dan `sitinjau`. Semua kelas jalan di seluruh pulau akan terlalu besar.
- Jalan yang diberi kelas di `overrides.toml` selalu ikut, supaya pelabuhan tetap tersambung.
- Kedua peta besar saling terhubung lewat feri Merak-Bakauheni, sama seperti kedua peta kecil.
- Rumah khas daerah dibatasi kotak wilayah (`only_in`), supaya rumah gadang tidak berdiri di Aceh.
- `map-builder fetch` mengunduh bahan mentah sebuah region dengan `curl`. Dependensi baru untuk mengunduh tidak perlu, karena `curl` sudah ada di Windows, macOS, dan kebanyakan Linux.

## D70. Dataran jauh per blok, dan memori untuk satu pulau

Dataran jauh dulu satu grid untuk seluruh region, dan game membuat semua mesh-nya saat peta dibuka. Untuk Jawa itu 77 juta titik, untuk Sumatera hampir 400 juta. Sekarang:

- `far.lnf` berisi blok 4 x 4 km yang tetap terkompresi sampai dibutuhkan. Blok yang seluruhnya laut dalam, atau terlalu jauh dari jalan mana pun untuk bisa terlihat, tidak disimpan.
- Game hanya membuat blok dalam jarak pandang 32 km, paling banyak satu per frame setelah layar loading, dan melepas yang sudah jauh.
- Rute untuk `--start` dan `--drive-test` hanya dicari dalam 60 km dari titik mulai.

Di `map-builder`, jalan yang kelasnya tidak dipilih tidak lagi disimpan setelah dibaca, dan daftar titik serta bangunan tidak lagi ada dua. Alokator diganti dengan `mimalloc` (dependensi baru, lisensi MIT): alokator bawaan Linux menahan sekitar 3 GB yang sudah dilepas. Bakauheni dan Sitinjau tetap sama byte demi byte, kecuali format `far.lnf`.

## D71. Truk Goriki 16 dan lukisan bak

Diminta pemilik proyek: satu truk lagi sekelas Fuso atau Hino, dengan gambar nyeleneh di belakang bak yang bisa dipilih.

- Goriki 16 memakai kabin Daitetsu dengan muka lain dan bak kayu tinggi seperti Goriki 6. Dua truk itu sudah mewakili kelas ringan dan tiga sumbu, jadi yang baru truk besar dua sumbu.
- Lukisan bak adalah bagian garasi biasa dan berlaku untuk ketiga truk. Tiap lukisan dibuat dalam dua bentuk, untuk bak tinggi dan bak rendah, dan menimpa gambar bawaan di shader. Mobil dan motor tidak menampilkan baris ini.
- Truk lain di jalan memilih lukisannya acak.
- Enam gambar dan kata-katanya buatan sendiri. Hasil pencarian tentang lukisan truk hanya dipakai untuk mengenal gayanya, dan tidak ada gambar yang diambil.

## D72. Persimpangan rapat di dalam kota

Peta kota di OSM hanya berisi garis dan sebagian besar tanpa lebar. Di simpangan yang rapat, aspal dari beberapa jalan saling menimpa dengan tinggi yang berbeda, dan mobil bisa tersangkut. Setelah tinggi semua jalan dihitung, `map-builder` sekarang merapikannya:

- **Jalan yang bertumpuk mendapat ruang bersama** (`stack.rs`). Dulu tiap persilangan ditinggikan sendiri, lalu saling merusak.
- **Jalan di samping rampa bergeser** (`spread.rs`), paling jauh 3,6 m, sampai aspalnya bersebelahan. Lebar jalan tidak diubah. Jadi di tempat itu letak jalan bisa beberapa meter dari garis OSM.
- **Mulut simpangan yang saling menimpa** mendapat satu tinggi (`agree`), dan mengalah pada jalan lain yang lewat di sampingnya (`give_way`). Kalau jalan lain itu lebih tinggi, mulutnya naik perlahan ke sana.
- **Jalan yang sangat pendek**, misalnya bukaan median, diletakkan di atas aspal jalan yang ditujunya (`rest_on_main`), lalu kembali ke tingginya sendiri dalam 15 m.
- **Lajur bergeser perlahan** di tempat jumlah lajur berubah (`move_over`), 1,1 detik per meter geseran. Dulu geserannya terjadi sekaligus dalam beberapa meter.
- **Celah yang dilewati lajur** ditutup aspal selebar mobil (`fill_gaps`).
- **Jalur yang hanya ada di atas kertas**, yaitu yang berbalik di tempat di dalam gugus simpang, tidak dibuat kalau kedua ujungnya punya jalur lain (`drop_kinked`).
- **Bundaran** dipatok 30 km/jam (`roundabout_kmh`).
- **Terowongan menjadi galian terbuka.** Medan adalah satu tinggi per titik, jadi tidak bisa ada di atas jalan. Tanah malah menutup jalan di dalamnya. Hampir semua terowongan di data adalah underpass kota yang aslinya juga terbuka. Terowongan sampai 150 m dengan jalan di atasnya diperlakukan sebagai underpass, dan yang lebih panjang sebagai galian lurus di antara kedua mulutnya, hanya kalau tanah di atasnya memang lebih tinggi 4 m. Yang benar-benar menembus bukit hanya satu, di tol Cisumdawu (sekitar 500 m), dan di game ia berupa celah yang dalam.

Tes peta asli sekarang juga memeriksa tanah yang menutup lajur (`lane buried`). Batas atas tiap jenis kesalahan diturunkan ke angka yang baru.

## D73. Kabin mobil

Diminta pemilik proyek: interior mobil lebih realistis.

- Semua kabin dibuat ulang dengan `tools/assets/cabinkit.py`: dasbor dengan ventilasi dan laci, konsol tengah, tuas gigi, pedal, jok berjahit, sabuk, panel pintu, plafon, dan kaca spion dalam. Tiap mobil punya gaya sendiri (`modern`, `classic`, `sport`, `work`, `coach`), warna, bahan, dan jenis gigi di `tools/assets/cars/`.
- Bahannya texture array berisi kulit, dua kain, karpet, kayu, dan logam (CC0), lewat `car_cabin.gdshader`. Pola bahan dihitung dari posisi, jadi model tidak perlu UV.
- Layar, radio, dan tombol digambar sendiri di satu gambar (`cabin_print.py`), tanpa merek. Jam di layar mengikuti jam game. Peta di layar tengah hanya gambar. Peta yang sungguhan tetap minimap.
- Kabin tidak membuat bayangan sendiri, karena bodinya sudah.
- Array tekstur harus dimuat sebagai `TextureLayered`. Dengan `Texture2DArray` hasilnya kosong tanpa pesan, sehingga tekstur bak kayu truk dari D71 dulu tidak pernah tampil. Sekarang tampil.

## D74. Hasil tinjauan kode (25 Desember 2026)

Diminta pemilik proyek. Empat peninjau menemukan 36 hal. Yang mengubah perilaku:

- **Jalan yang tertutup untuk mobil tidak dibuat.** Yang dibaca adalah tag paling khusus lebih dulu: `motorcar`, `motor_vehicle`, `vehicle`, lalu `access`. Nilai yang menutup: `no`, `bus`, `psv`, `bicycle`, `foot`, `emergency`, dan `military`. Jadi jalur busway tidak ada di peta. `private` tetap dibuat. Nomor way yang dilewati ada di `report.txt`, dan override yang memberi kelas jalan menghidupkannya lagi.
- **Jalan dua arah dengan jumlah lajur ganjil** memakai jumlah genap di bawahnya, karena format peta membagi lajur sama rata per arah. Lebar aspalnya tetap.
- **Satu gerbang tol untuk satu titik.** Gerbang yang berdekatan di jalan yang sama tidak lagi menumpuk.
- **Bangunan dari relasi multipolygon** OSM ikut dibuat. Nomornya disimpan negatif supaya tidak tertukar dengan way.
- **Logaritma, eksponen, dan arctan** di `map-builder` memakai `libm`, supaya hasil build sama di semua sistem.
- **Titik jalan tanpa data ketinggian** dihitung dan dilaporkan sebagai peringatan. Dulu tingginya diam-diam 0.
- **Lalu lintas tetap berhenti setelah memutuskan berhenti.** Dulu truk dan bus menimbang ulang tiap langkah, dan sebagian menerobos lampu merah. Semua simpangan dalam 90 m ke depan diperiksa, bukan hanya yang terdekat.
- **Dua kendaraan yang bertemu di jalan sempit** saling melewati pelan dengan dua roda di bahu setelah 3 detik berhadapan. Dulu keduanya diam selamanya.
- **Dua lajur yang menyatu** dilalui bergantian. Jalan buntu yang lebih pendek dari 180 m tidak dipilih.
- **Mobil dianggap tenggelam** hanya kalau di bawah -1 m dan tidak ada jalan setinggi itu di dekatnya. Beberapa underpass di Jakarta memang di bawah muka laut.
- **Mode foto menghentikan server fisika**, jadi kendaraan lain juga diam.

Larangan belok (`type=restriction`) di OSM belum dibaca. Itu perlu cara baru untuk menghapus jalur di simpangan, dan dicatat sebagai keterbatasan.

## D75. Underpass digali

Dulu setiap persilangan mendapat ruang dengan menaikkan jalan di atas, juga di underpass. Di Pondok Indah jalan di atasnya jadi naik sekitar 8 m dan jalan sampingnya menanjak 24%.

- Sekarang jalan di bawah yang turun, kalau jalan di atas berada di lapisan 0 atau lebih rendah, atau kalau yang di bawah terowongan pendek dan yang di atas bukan jembatan. Paling dalam 9 m. Kalau masih kurang, misalnya karena ada simpangan di dekatnya, jalan di atas ikut naik seperti dulu.
- Tanah yang digali sampai di bawah muka laut tidak digenangi laut. Laut hanya ada di tempat yang ketinggian aslinya di bawah 0, atau di kolam pelabuhan.
- Kesalahan di peta Merak-Jakarta turun dari 255 ke 232 tempat, dan rute uji Pondok Indah yang dulu berhenti di 1,2 km sekarang selesai (6,5 km). Diukur 25 Desember 2026 di container tanpa GPU.

## D76. Blur gerak

Pemain meminta blur saat mobil melaju dan kamera digerakkan, yang bisa dimatikan.

- Dibuat sebagai `CompositorEffect` dengan compute shader (`godot/shaders/motion_blur.glsl`), bukan renderer sendiri. Godot 4.7 tidak punya blur gerak bawaan, tetapi menyediakan kecepatan tiap titik di layar.
- Kecepatan itu dihitung per benda. Karena itu mobil sendiri tetap tajam, roda yang berputar mengabur, dan kendaraan di depan yang sama cepatnya juga tetap tajam. Cara yang hanya memakai gerak kamera akan mengaburkan semuanya. Langit tidak punya kecepatan, jadi dihitung dari putaran kamera.
- Rana terbuka 1/48 detik seperti di film, berapa pun fps-nya, jadi panjang blur sama di 30 dan 144 fps. Paling panjang 5% tinggi layar.
- Benda dekat yang lari juga mengabur melewati tepinya sendiri. Untuk itu layar dibagi kotak 32 piksel, dan tiap kotak mencari gerakan terpanjang di sekitarnya.
- Ganti kamera dan pindah tempat (lebih dari 4 m atau 34 derajat dalam satu frame) tidak dianggap gerakan. Pergeseran titik asal dunia ikut dihitung.
- Mati di mode foto, karena dunia berhenti. Tulisan di layar dan air di lensa tidak ikut kabur.
- Kalau dimatikan, kecepatan tidak dihitung sama sekali, jadi tidak ada biayanya.
- Kartu yang tidak mendukung MSAA 2x, seperti lavapipe di container (hanya 1x dan 4x), membaca kedalaman nol di kualitas low. Semua titik lalu dianggap langit dan blurnya hilang saat jalan lurus. Gambar uji pertama salah karena ini. Gambar yang dipakai untuk menilai dibuat dengan MSAA 4x.
- Butuh fitur `experimental-godot-api` dari crate `godot`, karena kelas `CompositorEffect` masih ditandai eksperimental oleh Godot. Tidak ada dependensi baru.

## D77. Tempat mobil uji tersangkut di Jakarta, Lampung, Cisumdawu, dan Bukittinggi

Empat rute uji gagal karena bentuk simpang, bukan karena cara menyetir. Yang diubah di `map-builder`:

- **Tambalan celah mengikuti kemiringan aspal.** Pelat yang menutup celah di antara dua jalan kini punya lima titik melintang dan menempel di aspal yang sudah ada. Percobaan pertama dengan pelat datar menambah undakan di peta Merak-Jakarta dari 62 menjadi 142 tempat, jadi dibuang. Pelat juga melebar di sisi dalam tikungan, karena roda belakang memotong ke sana.
- **Belokan balik memilih lajur yang cukup jauh.** Lajur yang hampir berbalik arah masuk ke lajur pertama yang memberi ruang radius 4,5 m, bukan ke lajur terdekat.
- **Pagar jembatan dibuka hanya di tempat lajur melintasinya.** Dulu sebagian lajur sambungan menembus pagar yang menyatu dengan jembatan.
- **Pelataran SPBU tidak dipasang di atas jalannya sendiri.** Pemeriksaan lama hanya melihat jalan lain, padahal jalan bisa memutar balik di belakang SPBU, seperti di Bukittinggi.

Akibatnya di peta Merak-Jakarta: 232 tempat yang salah menjadi 216. Satu jenis naik dari 27 ke 35, yaitu lajur di atas aspal yang miring ke samping, dengan satu roda 15 sampai 40 cm lebih tinggi atau lebih rendah dari tengah lajur. Dulu di sana ada pelat datar dengan undakan di kedua sisinya.

## D78. Jembatan yang bertumpuk rapat di Jakarta dan Depok

Setelah peta Jawa dibangun ulang, dua dari tiga rute uji Jakarta masih gagal, dan di Depok ada lubang di jembatan. Yang diubah di `map-builder`:

- **Bahu jembatan tidak menjorok rendah di atas jalan lain.** Aturan yang membagi bahu di antara dua jalan yang berdampingan dulu hanya berlaku sampai beda tinggi 2,5 m. Sekarang sampai 5,5 m, karena di bawah itu mobil tidak muat di bawah jembatan. Di Jakarta Utara dulu ada bahu yang menjorok 2 sampai 3 m di atas lajur dengan celah hanya 1,5 m.
- **Lajur di simpang menjauh dari jembatan di sebelahnya** (`clear.rs`). Kalau tepi jembatan lain berada setinggi badan mobil, lajur sambungan bergeser paling jauh 1,2 m, pelan-pelan, sampai tengahnya 1,5 m dari tepi itu. Ujung lajur tidak bergeser, dan lajur hanya bergeser kalau di sana ada aspal.
- **Pagar juga dibuka kalau lajur terlalu dekat**, yaitu kurang dari 1,15 m dari tengah lajur. Dulu hanya kalau lajur melintasinya, jadi ujung pagar bisa berdiri di depan bemper.
- **Ujung aspal dihitung lurus, bukan setengah lingkaran.** Pencari celah dulu menganggap ada aspal sampai setengah lebar jalan di depan ujungnya. Karena itu lubang di Depok tidak ditambal.

## D79. Installer: Inno Setup, peta dikemas, seluruh pulau diunduh saat memasang

Pemain mengunduh satu file, memasangnya, lalu bermain. Cara kerjanya ada di `docs/RELEASE.md`.

- **Inno Setup 6.7.** Gratis juga untuk proyek komersial, bisa bahasa Indonesia, tidak butuh hak administrator, dan bisa mengunduh file dengan pemeriksaan SHA-256 tanpa program tambahan. NSIS dan WiX butuh plugin atau lebih banyak kode untuk itu.
- **Peta Jawa dan Sumatera tidak di dalam installer.** Keduanya sekitar 9 GB, dan GitHub membatasi satu file rilis 2 GB. Installer berisi game dan tiga peta kecil, jadi versi ringkas bisa dipakai tanpa unduhan lain. Dua peta besar diunduh installer dari GitHub Releases. File yang sudah ada dan utuh tidak diunduh lagi.
- **Chunk dikemas** menjadi file 512 MB. Jawa punya 66 ribu file kecil dan Sumatera 112 ribu, yang lambat dipasang dan dihapus. Tidak dikompres lagi, karena chunk sudah dikompres. Percobaan dengan xz pada 700 chunk hanya menghemat 20%.
- **Peta punya rilis sendiri** (`maps-1`), terpisah dari game (`v0.1.0`). Versi game baru tidak memaksa pemain mengunduh peta lagi.
- **Layar awal** untuk memilih peta dan tempat mulai, karena pemain tidak memakai baris perintah. Daftarnya di `godot/data/places.json`. Tempat yang jauh dari jalan digeser ke jalan terdekat sampai 3 km.
- **Peta di samping game.** Di game yang terpasang, peta dibaca dari folder `maps` di sebelah `LintasNusa.exe`. Dari kode, tetap dari `data/build`.
- **Sitinjau Lauik kini dari OSM Sumatera Barat**, bukan potongan BBBike, supaya semua bahan bisa diunduh `fetch`. Dua dari 184 chunk berubah.
- **Installer belum ditandatangani.** Sertifikatnya berbayar, jadi itu keputusan pemilik proyek. Tanpa itu Windows SmartScreen memberi peringatan saat installer dibuka.

## D80. Perjalanan tersimpan sendiri

Pemain bertanya apakah bisa keluar lalu melanjutkan lagi nanti. Sekarang bisa, tanpa tombol simpan.

- **Kapan disimpan:** tiap menit, setelah istirahat, sebelum kapal berangkat, saat keluar atau kembali ke layar awal, dan saat jendela ditutup. Kalau listrik padam, paling banyak satu menit yang hilang.
- **Yang disimpan:** peta, letak dan arah mobil, tinggi jalannya, kendaraan, bensin, mode transmisi, hari, jam, dan cuaca. Tampilan mobil, bahasa, dan setelan lain sudah punya file sendiri sejak dulu. Lalu lintas tidak disimpan.
- **Letaknya lintang dan bujur**, bukan koordinat peta. Jadi simpanan tetap berlaku setelah peta dibangun ulang. Mobil muncul diam di lajur terdekat yang searah. Beda tinggi 1 m dihitung sejauh 10 m, supaya mobil di jalan layang tidak muncul di jalan bawahnya.
- **Di atas kapal** simpanan dari sebelum berangkat tidak ditimpa. Kalau pemain keluar di tengah laut, perjalanan dilanjutkan dari pelabuhan asal.
- **Hanya satu simpanan.** Perjalanan baru menggantikannya setelah mobil berjarak 500 m dari tempat mulai, atau setelah menyeberang. Jadi mencoba tempat lain sebentar tidak menghapus perjalanan lama. Slot tambahan bisa menyusul kalau dibutuhkan.
- **File teks** `journey.toml` di folder data pemain. Ditulis ke file lain dulu lalu diganti namanya, supaya simpanan lama tetap utuh kalau game mati saat menulis. File yang rusak dianggap tidak ada.
- Autopilot dan game yang dibuka dengan `--map` atau `--start` tidak menyimpan apa pun.

## D81. Pesisir selatan Jawa disambung dengan jalan provinsi

Peta seluruh pulau hanya mengambil jalan tol dan jalan nasional (D69). Bagian yang tidak tersambung ke jaringan terbesar tidak dibuat. Di Jawa itu membuang 265 km, dan laporan build hanya menyebut jumlahnya.

- **Laporan kini menyebut letaknya.** Ternyata 262 km di antaranya adalah tiga penggal Jalan Lintas Selatan: Kebumen sampai Parangtritis, Tulungagung sampai Blitar, dan Malang selatan.
- **Penyambungnya didaftar di `data/java/overrides.toml`**, dengan `class = "secondary"`. Dipilih dari jalan terpendek di OSM antara tiap penggal dan jaringan utama. Mengambil semua jalan provinsi akan jauh memperbesar peta.
- **Di Sumatera** yang terlepas adalah jalan di Nias, Simeulue, dan Mentawai. Itu memang pulau lain, jadi tetap tidak dibuat.
- **Sisa lubang di jembatan Depok.** Aturan "ujung lurus" dari D78 hanya berlaku untuk potongan jalan paling ujung. Jalan yang lebih lebar daripada panjang potongannya masih dianggap ada di belakang ujungnya lewat potongan kedua, jadi lubang di situ dikira beraspal. Sekarang tiap potongan berakhir lurus.

## D82. Ujung lancip di antara dua jalur simpang susun dibulatkan

Di simpang susun, jalur keluar dan jalur masuk sering bertemu di jalan kecil yang tidak ada di peta seluruh pulau. Keduanya lalu menyambung menjadi satu jalan dengan belokan patah, misalnya 125° dalam 3 m di Yogyakarta. Mobil autopilot keluar lajur 3,2 m di sana. Di peta Jawa ada 57 tempat yang berbelok lebih dari 60° di satu titik.

- **Belokan patah diganti lengkung** dengan jari-jari sekitar 7 m, kalau jalannya cukup panjang. Puncaknya mundur beberapa meter dari titik di OSM, ke tempat kedua jalur sudah terpisah.
- **Tidak berlaku** di simpangan yang punya jalan lain, dan tidak mengubah tikungan jepit asli. Peta Sitinjau Lauik tetap sama persis.

## D83. Jalan miring perlahan sebelum tikungan

Aspal dimiringkan di tikungan sesuai batas kecepatan. Kemiringan itu dulu mulai dan berhenti dalam satu langkah 3 m. Di jembatan layang Jakarta, satu titik belok 2,5° di OSM membuat gundukan 27 cm di jalan 100 km/jam, dan mobil autopilot keluar lajur 1,54 m. Di Sitinjau Lauik tepi aspal naik sampai 94 cm dalam 3 m.

- **Kemiringan dirata-ratakan dua kali** di sepanjang jalan, masing-masing 12 m ke depan dan ke belakang. Di Sitinjau Lauik kenaikan terbesar kini 31 cm, dan tempat yang naik lebih dari 4% turun dari 263 ke 102.
- **Tikungan pendek jadi lebih datar.** Yang panjang tetap miring sepenuhnya.
- **Di simpangan, jalan selain tol hampir datar** (paling miring 2%) sampai 20 m sebelum dan sesudahnya. Dua jalur searah yang berdampingan dulu sama-sama miring, sehingga di celah mediannya beda tinggi 75 cm harus ditutup jalan penghubung sepanjang 11 m. Di Bandar Lampung tempat dengan undakan turun dari 8 ke 5.

## D84. Putaran di ujung jalan, lajur di tikungan, dan aspal di percabangan

Rute uji Depok yang lebih panjang (279 km) menemukan dua cacat lama di Ciputat, dan satu di Depok sendiri.

- **Jalan yang berbalik arah dibuatkan putaran.** Di ujung jalan nasional, dua jalur searah bertemu seperti huruf V dengan jari-jari sekitar 3 m, karena jalan kota yang meneruskannya tidak ada di peta. Aturan D82 tidak mengenalinya. Mobil autopilot melenceng 5,3 m di sana. Sekarang lengkungnya mundur ke tempat kedua jalur cukup terpisah, atau melebar di ujungnya kalau tidak ada tempat.
- **Semua lajur ikut terus** kalau jalan yang sama melewati simpangan di tikungan. Dulu hanya satu lajur yang diteruskan dan lajur di sebelahnya buntu.
- **Aspal di percabangan berakhir dengan kemiringan yang sama** dengan awal jalan cabangnya. Dulu tingginya diukur dari jalan utama yang membelok, dan sisi luarnya bisa berselisih 25 cm. Mobil yang lewat 88 km/jam miring sampai 25°. Di potongan peta Ciputat kemiringan terbesar turun dari 21° ke 12°.
- **Kedua sisi putaran setinggi satu sama lain.** Sebelum putaran, kedua jalur searah sering berbagi aspal. Di ujung timur peta Merak sampai Jakarta tingginya berselisih 50 cm, dan mobil autopilot melenceng 2,2 m dan miring 28°. Sekarang keduanya memakai tinggi rata-rata, lalu kembali ke tinggi masing-masing dalam 60 m. Hanya untuk jalan searah, jadi tikungan jepit di gunung tidak berubah.
- **Autopilot berhenti di batas peta**, di tempat game memutar balik mobil. Diputar balik di tempat lain tetap dinilai gagal.

## D85. Jalan layang panjang, jalur berdampingan yang tertahan, dan jalan yang melintasi dirinya

Uji peta Sumatera penuh membalikkan mobil di lintas bawah Rajabasa, Bandar Lampung. Laporan build juga memuat persilangan di Cilincing yang jalan atasnya 8 m di **bawah** jalan bawahnya. Potongan kecil dari peta yang sama tidak menunjukkan keduanya.

- **Tarikan antarjalur berhenti kalau jalannya tidak ikut.** Dua jalur searah yang berdampingan saling ditarik supaya setinggi. Di Rajabasa keduanya tertahan simpangan dan jembatan, tarikannya menumpuk sampai 15 m, dan profilnya bergelombang berlawanan arah, sampai berselisih 5,7 m. Sekarang tarikan paling jauh 3 m melebihi yang sudah diikuti jalan itu.
- **Jalan layang di atas 1 km ditopang tiap 200 m**, setinggi 7 m di atas tanah, dan lebih tinggi hanya 150 m di sekitar persilangan yang membutuhkannya. Tanahnya dirata-rata sepanjang 600 m, supaya dua jalur layang yang berdampingan sama tinggi. Dulu jembatan selalu garis lurus dari ujung ke ujung. Jalan layang 26 km di Jakarta Utara terangkat sampai sekitar 20 m karena satu persilangan, sehingga jalan simpang susun di atasnya tidak bisa lebih tinggi lagi. Jembatan panjang yang tidak melewati jalan lain, misalnya di atas laut, tetap lurus.
- Dicoba dan dibuang: batas angkat jembatan yang mengikuti tinggi jalan di bawahnya, atau 9 m lebih tinggi per lapisan. Yang pertama membuat dua jembatan saling mengangkat sampai 500 m, yang kedua merusak simpang susun di Cengkareng.
- **Jalan yang melintasi dirinya sendiri** dulu diukur di satu tempat yang sama untuk atas dan bawah, jadi selisihnya selalu nol dan dikira kurang tinggi.
- **Gerbang tol menjauh dari simpangan.** Kalau jalur di dalam simpangan berakhir di antara pulau gerbang, gerbangnya bergeser sampai 24 m di sepanjang jalan, atau tidak dibuat. Di jalan masuk tol Cempaka Putih pulau gerbang berdiri di ujung jalur penghubung yang panjangnya 80 m. Dulu mobil lewat dengan sisa beberapa sentimeter, dan setelah tinggi jalannya berubah mobil autopilot menabraknya.
- **Jalan layang panjang ikut naik ke jalan cabang yang menempel di sampingnya**, tetapi tidak turun. Di Cawang jalan cabang tertahan 3,4 m lebih tinggi oleh persilangannya sendiri, dan dinding sampingnya turun sampai ke lajur paling dalam tol di bawahnya. Mobil autopilot tertahan di sana. Tes `lane walls` di peta jadi sekarang juga memeriksa dinding samping jalan dan simpangan, selebar mobil, jadi jumlahnya tidak bisa dibandingkan dengan sebelumnya: di potongan Cawang-Priok yang sama, peta lama 4 menjadi 10.

## D86. Jalan cabang yang turun dari tol layang, dan persilangan semu

Autopilot ke arah utara di tol layang Cawang-Priok tertahan setelah 115 m: jalan arteri di bawahnya naik 9 m dan menembus lajur tol. Rute yang diuji sebelumnya hanya ke arah selatan. `--other-way` memilih cabang lain di persimpangan, bukan arah yang berlawanan.

- **Persilangan di bagian yang masih menempel pada jalan utama tidak mengangkat jalan cabang.** Tinggi bagian itu mengikuti jalan utama, jadi angkatannya tidak pernah cukup dan menumpuk sampai batas 14 m di sepanjang jembatannya. Jalan bawah tetap boleh digali.
- **Jalan di lapisan OSM yang berbeda tidak lagi ditarik supaya setinggi**, juga kalau berdampingan. Jalan keluar yang turun ke arteri dulu ditahan setinggi tol, dan titik gabungnya ikut naik.
- **Jembatan yang lebih tinggi dari perlunya turun lagi**, di putaran 12, 22, dan 32 dari perhitungan tinggi. Angkatannya ditambah di putaran awal, saat jalan di bawahnya masih tinggi, dan dulu tidak pernah dikurangi. Di selatan Cawang jalan cabang karena itu 4 m di atas tol di sebelahnya, lalu turun memotong lajur luar tol dengan tanjakan 24%. Putaran paling sedikit sekarang 45, dulu 25.
- **Persilangan semu dilewati.** Kalau dua jalan bertemu di satu simpangan kurang dari 30 m dari tempat garisnya bersilangan, tidak ada yang lewat di atas. Di Flyover Pulo Brayan, Medan, jalan samping terangkat 15 m karenanya, dan sisanya hanya 0,6 m.
- Dicoba dan dibuang: menghapus syarat jarak antartingkat di dekat titik gabung (`stack.rs`). Tingginya tidak berubah.
- **Dinding samping simpangan dipendekkan jadi 1,1 m**, bukan 3,5 m, kalau 2 sampai 5,5 m di bawahnya ada lajur jalan lain. Di tol hampir tidak terasa. Di dalam kota dindingnya berdiri di lajur, antara lain di ujung terowongan Matraman.
- **Jalan penghubung pendek melepas jalan yang lebih tinggi lebih awal.** Penghubung menyatu dengan dua jalan di kedua ujungnya. Kalau bagian yang menyatu memakan hampir seluruh panjangnya, sisa jaraknya harus dituruni dalam satu langkah (72% di bawah Cawang). Sekarang jarak yang tersisa cukup untuk 12%.
- **Celah median dan penghubung sangat pendek mulai menanjak di atas aspal jalan utama** kalau ruang di antara kedua jalan tidak cukup untuk 20%.

Jumlah cacat di potongan peta, dengan tes yang sama (26 Desember 2026): Cawang-Priok 47 menjadi 27, Tanjung Priok 21 menjadi 9, Kota 9 menjadi 5, Medan 3 menjadi 1, Rajabasa 4 menjadi 3. Delapan potongan lain tidak berubah.

Tiga aturan terakhir baru terasa di dalam kota. Di potongan Cawang-Matraman dengan semua kelas jalan, dinding di lajur turun dari 17 menjadi 12. Jumlah cacat enam potongan lain yang dihitung ulang tidak berubah.

## D87. Penghubung yang terlalu curam tidak dibuat, dan setiap cacat di lajur dilewati mobil

Semua rute panjang di Sumatera lulus, tetapi enam rute pendek lewat kaki jalan layang Jalan Gubernur Bastari, Palembang, semuanya gagal. OSM menyambung tanjakan jalan layang dengan jalan di sampingnya 80 m sebelum jembatan, saat tanjakan aslinya baru mulai. Tanjakan kita lebih panjang, jadi di titik itu sudah 3 m lebih tinggi. Penghubung 12 m itu menjadi tebing, dan dindingnya berdiri di lajur Jalan Lintas Timur.

- **Penghubung yang harus naik lebih dari 18% (dulu 25%, lihat D100) di antara tepi kedua jalan tidak dibuat.** Tinggi jalan dihitung, penghubung yang terlalu curam dibuang, lalu semuanya dihitung ulang sampai tidak ada lagi. Kedua jalan tetap menerus, jadi yang hilang hanya satu tempat berpindah. Setiap yang dibuang dicatat di `report.txt`.
- Dipertimbangkan: tanjakan yang lebih pendek dan curam, atau jembatan yang mulai rendah. Itu lebih mirip aslinya, tetapi mengubah semua jalan layang di semua peta.
- **Uji baru:** `cargo run --release -p map-builder --example approaches` mencetak titik mulai di setiap lajur menuju sebuah tempat, dan `--drive-test --distance=250` menyetir melewatinya. Rute panjang hanya memilih satu cabang di tiap simpang, jadi tidak pernah melewati sebagian besar lajur di simpang susun.
- Uji itu lalu menemukan sebab lain, yang juga dibetulkan:
  - Penghubung yang menempel dulu di jalan yang lebih rendah hanya punya sisa panjangnya untuk naik. Batasnya 15%, dihitung dari sisa itu.
  - Ruas yang lepas dari jalan induknya kembali ke tingginya sendiri dalam 45 m, walau bedanya 8 m. Sekarang paling curam rata-rata 6%, selama ruasnya cukup panjang.
  - Dua jalan yang aspalnya masih bertumpuk tetap setinggi, juga kalau hanya satu yang ditandai jembatan, selama tidak ada persilangan dalam 200 m sesudahnya.
  - Itu tidak berlaku untuk jalan samping yang di bawah jembatannya bertemu jalan lain, karena ia harus turun ke sana. Tanpa ini, jalan samping di Jalan Layang Untung Suropati, Bandar Lampung, ikut naik ke jembatannya. Syaratnya, jembatannya mulai kurang dari 45 m sesudah simpangnya. Di Sudirman dan Matraman, Jakarta, ia baru mulai 66 m sesudahnya, jadi kedua jalan berbagi satu tanjakan, dan tanpa syarat itu dinding tanjakannya menutup jalan samping.
  - Pagar jembatan dibuka di lajur kalau bagian mana pun setinggi mobil. Dulu hanya kalau bedanya kurang dari 1 m.
  - Dinding samping simpangan dipendekkan kalau ujung bawahnya kurang dari 4,5 m di atas jalan lain. Dulu ada batas atas 5,5 m, dan di Terowongan Karanglo, Malang, dindingnya menutup lajur terowongan.
  - Permukaan simpang yang serong menjulur sampai ke atas jalan cabangnya sendiri. Di sana sekarang ia turun ke aspal itu. Di jalan nasional di Banjar, Jawa Barat, undakannya 0,4 m dan menggulingkan mobil.
- Di Jakarta, dari 41 rute pendek yang macet atau keluar lajur tinggal 24. Yang tersisa ada di 8 tempat, dan di sana mobil bisa macet atau terguling. Sebagian besar jalan penghubung atau satu dari beberapa lajur.

## D88. Jalan keluar Pelabuhan Merak lewat bawah, dan pelabuhan diperiksa di setiap peta

Sejak jalan yang tertutup untuk mobil tidak dibuat, jalan keluar pelabuhan Merak putus 0,2 km dari pelataran. Dua ruas jembatan di ujungnya (way 809152639 dan 423536138) bertanda `motor_vehicle=no` di OSM. Tesnya ada dan gagal, tetapi tidak ikut dijalankan: namanya tidak berawalan nama wilayah, dan yang dijalankan hanya tes per wilayah, juga di `maps.yml`.

- **Mobil keluar lewat jalan di bawah jembatan itu**, seperti di OSM (way 809152640). Sambungan terakhirnya buatan: way 663160576 dan 663160575 bertemu jalan utama dengan belokan 120 derajat, dan autopilot melenceng 1,6 sampai 2,1 m di sana. Sambungan ini beberapa meter di sebelahnya, dan menyilang jalan masuk di satu simpangan. Jadi sekarang ada lima jalan buatan di Merak, bukan empat (D45).
- Dipertimbangkan: membuka lagi jembatannya dengan override. OSM jelas menutupnya untuk mobil.
- **Tes pelabuhan sekarang bagian dari pemeriksaan setiap peta** (`its_port_can_be_used`), jadi `java` dan `sumatra` ikut diperiksa, dan GitHub menjalankannya sebelum peta dirilis.

## D89. Lajur tetap tersambung kalau jalan berubah tepat setelah simpangan

Di peta Sumatera, lajur tidak pernah sampai ke Aceh bagian utara dari arah Medan. Di timur Idi jalan nasional terbelah dua di sebuah simpangan. Satu belahannya masih dua arah sepanjang 31 m, baru sesudah itu satu arah. Di tempat jumlah lajur atau arah berubah, lajur berakhir dan yang baru mulai. Di antara perubahan itu dan simpangannya tidak ada ruang untuk satu lajur pun, jadi lajur baru mulai tanpa ada yang menuju ke sana. Aspalnya utuh, jadi pemain bisa lewat, tetapi kendaraan lain dan autopilot tidak. Tidak ada tes yang melihatnya: semua rute panjang di Aceh mulai di sebelah utaranya.

- **Perubahan sedekat itu dengan ujung jalan tidak lagi menjadi tempat berhenti.** Lajur sesudahnya langsung sampai ke simpangan, dan arah di bagian pendek itu tetap dipatuhi.
- **Jalur di dalam simpangan yang memutar lewat jalan lain hanya dipakai kalau tidak ada yang lain.** Jalan yang cukup panjang punya lajur sendiri, jadi kendaraan sampai ke tujuan yang sama lewat sana. Dulu jalur seperti itu bisa sampai 1,8 km di Tangerang, dan satu yang baru di Kemayoran terletak 1 m di bawah aspalnya.
- **Tes baru `one_can_drive_there_and_back`** menghitung berapa bagian lajur yang bisa saling mencapai, kalau mobil boleh berputar di ujung jalan yang keluar dari peta.
- Jalan Kalimantan di Kota Bengkulu (way 662000034, 61 m) dibangun juga. Tanpa itu satu jalur jalan nasional berakhir 9 m sebelum sambungannya.

## D90. Override memilih jalan yang lurus terus, dan bisa menghilangkan satu way

Uji pendek di setiap lajur menemukan dua jalan nasional di Jawa yang tertutup di semua lajurnya.

- **Jalan Layang Wonokromo, Surabaya.** Di OSM jalan layang dan jalan di sampingnya sama-sama jalan nasional, dan jalan samping sedikit lebih lurus. Jadi jalan samping yang dianggap lurus terus. Jalan layangnya ikut turun dulu, lalu naik 33% dan menabrak pagarnya. `class = "trunk_link"` pada jalan samping membalik urutannya. Dulu akhiran `_link` di override diabaikan. Sekarang tanjakannya paling curam 6,3%.
- **Jalan Yos Sudarso, Kelapa Gading, Jakarta.** Tanjakan ke jalan layang digambar 2,3 m di samping jalur bawah, padahal lebarnya 6 m. Dindingnya berdiri di satu-satunya lajur jalur bawah. `leave_out = true` menghilangkan tanjakan itu (way 453477943, 230 m). Yang hilang satu tempat naik ke jalan layang, bukan jalan nasionalnya.
- Dipertimbangkan: aturan umum yang memindahkan atau membuang jalan yang bertumpuk. Itu mengubah semua peta, untuk dua tempat yang bisa ditulis di data.
- Peta tanpa kedua override ini tidak berubah.
- **Uji pendek memakai `--distance=500`.** Jaraknya dihitung dari awal potongan lajur, bukan dari titik mulai. Dengan 250 m mobil bisa berhenti sebelum tempat yang diuji, dan Wonokromo tidak pernah ketahuan.

## D91. Pelat simpangan mulai saat jalan di sampingnya masih sama tinggi

Rute 285 km di Jawa jatuh di Cawang, Jakarta. Lajur kiri menuju jalan layang Jalan D.I. Panjaitan lewat di tepi aspalnya, dengan satu roda di Jalan Cawang Underpass yang mulai turun. Pelat dari D89 baru mulai setelah jalan bawah itu 0,4 m lebih rendah, jadi roda kiri turun dulu lalu menabrak tepi pelat.

- Pelat sekarang mulai, dan berakhir, selama aspal di samping lebih dari 0,1 m di bawah lajur. Bagian yang dilewati roda tetap rata. Tepi luarnya melandai ke aspal di samping, untuk mobil yang lewat di sana. Tanpa bagian landai itu muncul empat undakan baru di Merak.
- **Jalan Cawang Underpass digambar satu lajur**, dengan lebar aspal tetap. Lajur keduanya lajur Transjakarta di OSM, dan mulut jalannya hanya punya tempat untuk satu lajur.
- Dengan keduanya, uji 500 m di semua lajur Cawang lulus 14 dari 14. Dengan aturan saja 12, dengan override saja juga 12.
- **Jalan D.I. Panjaitan di samping Tol Lingkar Dalam dipersempit** dari 9 m menjadi 7 m, hanya di peta Jawa. Di OSM kedua garisnya 8,7 m terpisah, jadi dengan lebar aslinya jalan itu menumpang di lajur kiri tol. Penyimpangan mobil di lajur itu turun dari 7,6 m ke 0,08 m.
- **Di peta Merak, dua cabang yang tidak bisa dilewati ditinggalkan** (Pondok Indah dan samping Jalan MT Haryono di Cawang), dan Jalan Palmerah Utara di Slipi dipersempit dari 8 m ke 6 m, karena dindingnya menutup satu lajur Jalan Gatot Subroto.
- **Jalan Pangeran Tubagus Angke, Jakarta Barat, satu lajur** di peta Merak. OSM menulis dua lajur di lebar 3 m, dan mobil di tepinya tertahan pagar jembatan layang di sebelahnya. Lebarnya tetap.
- **Uji pendek memakai jarak per titik.** `--drive-test` mulai dari pangkal potongan lajur, bukan dari `--start`, jadi sebagian uji 500 m berhenti sebelum tempat rawannya. Contoh `approaches` sekarang mencetak `--distance` yang cukup, sampai 150 m sesudah tempat itu.
- **Dua cabang di Pondok Indah ditinggalkan** di peta Jawa: putaran balik yang menutup satu lajur lintas bawah, dan cabang ke jalan kota yang tidak ada di peta itu, jadi hanya potongan buntu 74 m.
- **Tiga way pendek ditinggalkan** lewat `leave_out`: putaran balik di Jalan Daan Mogot, Tangerang (peta Merak), penyeberangan 20 m ke Jalan Gubernur Bastari, Palembang, yang jalannya juga bisa dicapai 60 m sebelumnya, dan potongan buntu 71 m di dekat Yogyakarta. Dua yang pertama menutup rute, yang ketiga tidak bersambung ke mana pun.

## D92. Installer menyertakan teks lisensi

Lisensi Godot (MIT) dan pustaka Rust (MIT, Apache-2.0, Zlib, MPL-2.0, dan sejenisnya) meminta teksnya ikut dibagikan. `tools/release/godot_notices.gd` mengambil teks milik Godot dari engine-nya sendiri, dan `tools/release/notices.py` menambahkan setiap pustaka yang benar-benar tertaut ke game. Hasilnya `LICENSES.txt` di folder game, di samping `ASSETS.md`. Workflow berhenti kalau ada pustaka tanpa lisensi. Lisensi semua aset di `ASSETS.md` juga ditinjau ulang 26 Desember 2026: semuanya CC0, kecuali satu rekaman CC BY 4.0 yang pembuatnya disebut, terjemahan installer, font, dan data peta dengan pernyataan sumbernya.

## D93. Jalan lurus di antara pulau gerbang tol

Pulau gardu lurus dan panjangnya 21,5 m, tetapi jalan tol masuk dan keluar sering menikung di gerbangnya. Ujung pulau jadi berdiri di dalam lajur. Di peta Jawa, kedua lajur ramp Cikupa tertutup karena itu, dan masing-masing satu lajur di gerbang Tangerang dan Cikarang Timur.

- Jalan diluruskan di antara pulau, lalu kembali ke tikungannya di ujung pelataran gerbang. Bergeser paling banyak 2,5 m.
- Kalau masih kurang ruang, gerbang bergeser di sepanjang jalan, sampai 24 m, dalam langkah 4 m.
- Pulau yang tetap menghalangi, kurang dari 1,95 m dari garis lajur ke tengah pulau, ditinggalkan. Lajurnya terbuka tanpa gardu. Kalau lebih dari sepertiga pulaunya begitu, gerbangnya tidak dibuat.
- **Cara menemukannya:** uji pendek di setiap lajur menuju setiap gardu. Contoh `gates` mencetak tempat gardu di peta jadi, untuk `approaches`. Tes peta jadi sekarang juga mencetak tempat setiap pulau yang terlalu dekat dengan lajur.
- **Diukur:** potongan peta di ketiga gerbang itu, 72 dari 72 uji mobil di semua lajur lulus, dan 36 dari 36 dengan bus Tenryu Liner. Peta Bakauheni penuh: 62 dari 62 uji mobil ke semua gardu lulus, dan jumlah gardunya tetap 28.

## D94. Empat pembetulan terakhir di data peta sebelum rilis pertama

Uji pendek yang jaraknya cukup dan rute panjang di peta setelah D93 menemukan tempat yang masih menjatuhkan mobil. Semuanya dibetulkan di `overrides.toml`, karena aturan umum akan mengubah semua peta.

- **Bundaran Kartasura (Java).** Bundarannya 1,1 m lebih tinggi dari awal Jalan Jenderal Ahmad Yani, dan pelat simpangan jalan keluarnya menjulur ke lajur kanan jalan nasional itu. Jalan keluar ke Yogyakarta sekarang `trunk_link`. Di potongan peta 38 dari 38 uji lulus, sebelumnya 24, dan miring paling jauh 5 derajat, sebelumnya 28.
- **Putaran balik di Karangkamulyan (Java) ditinggalkan.** Belokannya selalu memacetkan mobil. Tanpa itu 8 dari 8 uji lulus.
- **Potongan 13 m dekat Yogyakarta (Java) ditinggalkan.** Tidak ada jalan yang menuju ke sana.
- **Putaran balik di Pondok Indah (Merak) ditinggalkan**, seperti di peta Java (D91). Pelatnya menonjol di lajur kanan Jalan Margaguna Raya. Di potongan peta 48 dari 48 uji lulus, sebelumnya 46, dan miring paling jauh 9 derajat, sebelumnya 28.
- Dipertimbangkan untuk Kartasura: mempersempit jalan (32 dari 38) dan bundaran satu lajur (38 dari 38). Yang kedua mengubah lebar jalan, padahal lebarnya harus mengikuti aslinya.

## D95. Mobil yang menutup jalan keluar pelabuhan disuruh masuk antrean

Kendaraan yang turun dari kapal kadang tidak bisa masuk ke jalan: 2 dari 35 kali di tes feri. Yang menutup adalah mobil lalu lintas yang menyalip selagi kapal berlayar. Semua di depannya sudah berhenti mengantre, jadi mobil itu berhenti di sebelah antrean, di lajur keluar, 1 m sebelum ujung jalan. Petugas pelabuhan hanya memanggil mobil di lajur masuk, dan mobil yang terlihat pemain tidak pernah dihapus.

- Petugas sekarang juga memanggil mobil di lajur keluar, asal menghadap ke pelabuhan. Mobil itu selalu ikut mengantre, tidak putar balik di pelataran.
- **Diukur:** satu mobil dipaksa berhenti di tempat itu, 14 benih acak yang sama. Tanpa perbaikan macet 11 dari 14, dengan perbaikan 1 dari 14. Yang satu itu motor yang melintang akibat paksaannya. Kegagalan aslinya terlalu jarang untuk dibandingkan: 2 dari 369.
- Dipertimbangkan: melarang menyalip menjelang jalan buntu. Hasilnya lemah, dan mengubah seluruh lalu lintas.

## D96. Rilis dijalankan dengan tangan, bukan dengan mendorong tag

Workflow **Maps** dan **Installer** merilis kalau dijalankan dengan pilihan `release`. Tag dibuat oleh workflow, dengan nama dari `tools/release/MAPS` dan versi dari `Cargo.toml`.

- Dulu rilis dimulai dengan mendorong tag. Sesi cloud yang mengerjakan proyek ini tidak boleh mendorong tag, tetapi boleh menjalankan workflow.
- Pemicu tag dihapus, supaya hanya ada satu cara merilis. Kalau tidak, menerbitkan draf akan membuat tag dan menjalankan pembuatan installer sekali lagi.
- Rilis yang sudah ada tidak ditimpa: workflow berhenti dan meminta nomornya dinaikkan.

## D97. Aksesori garasi mengikuti bentuk tiap kendaraan

Aksesori di `parts.glb` dibuat untuk Raizan. Di kendaraan lain dulu hanya digeser dan dilebarkan, jadi boks atap mengambang, bibir depan menggantung di depan bemper, dan spoiler tiga tingkat selebar 2,16 m lebih lebar dari mobilnya.

- `carkit.py` mengukur atap, bagasi, dan dagu tiap model dan menulisnya sebagai `[seats]` di `fit.toml`. Untuk Raizan yang ditulis tangan, angkanya dari `make_car.py seats`.
- `seats.rs` memindahkan setiap titik aksesori saat dimuat: kaki spoiler dan rak turun sampai ke bodi, boks memendek di atap pendek, dan bibir depan mengikuti lengkung bemper. Tesnya memeriksa semua kendaraan.
- Sayap GT selebar 1,4 m dan berdiri 18 cm di atas bagasi, di bawah garis atap mobil rendah. Yang pertama (1,7 m, 32 cm) menurut pemilik proyek masih terlalu besar. Tiga tingkat selebar 1,5 m, dan yang teratas 34 cm di atas bagasi. Knalpot tinggi dipendekkan dari 2,2 m menjadi sekitar 0,8 m, setinggi tutup bagasi, dan berdiri di belakang bodi, tidak lagi menembus bagasi.
- Knalpot ganda keluar dari bemper, di tempat knalpot bawaan (`pipe` dan `stock` di `[seats]`), dan knalpot bawaannya disembunyikan. Dulu keduanya tumpang tindih dan yang ganda tergantung di bawah lantai.
- Rumah roda belakang di kabin dibuka ke arah roda. Sejak kabin dibangun ulang, pelatnya menutupi roda belakang dari luar.
- Dipertimbangkan: aksesori tersendiri per mobil. Itu 14 aksesori untuk 13 kendaraan, dan harus dibuat lagi untuk setiap mobil baru.

## D98. Asap hitam dari knalpot diesel

Pemain meminta asap knalpot untuk truk, bus, dan mobil diesel, yang bisa dimatikan.

- Yang berasap ditentukan `fuel.name` di data kendaraan, bukan daftar baru. Tes memeriksa bahwa setiap mobil diesel punya data pipa, dan yang lain tidak.
- **Tebalnya mengikuti turbo.** Asap hitam muncul kalau solar lebih banyak daripada udaranya, terutama sebelum turbo mengejar pedal ([RACV](https://www.racv.com.au/royalauto/transport/cars/why-diesel-car-engine-blowing-black-smoke.html), [Lubrizol](https://360.lubrizol.com/2013/Black-Smoke-Cause-Impact-and-Prevention)). Jadi kepulan paling hitam keluar saat mulai jalan dan sesudah pindah gigi, lalu menipis. Saat diam hampir tidak ada. Angkanya perkiraan untuk mata, bukan emisi terukur.
- Beban kendaraan lain dihitung dari percepatan, tanjakan, laju, dan tenaganya, karena `traffic-core` tidak punya pedal gas.
- **Ujung pipa ada di `godot/data/exhaust.toml`**, diukur dari model. `extras.tail` di `fit.toml` tidak cocok untuk pipa bawaan: letaknya di tengah belakang, sedangkan pipa truk berakhir di kiri di depan roda belakang. File `fit.toml` juga ditulis ulang oleh alat. Raizan tidak punya pipa yang terlihat, jadi letaknya perkiraan. Knalpot dari garasi dipindahkan dengan `seats::seat`, sama seperti modelnya.
- Dibuat dengan `GPUParticles3D` dan shader partikel. Partikelnya diam terhadap dunia di dalam simpul yang ikut bergeser bersama titik asal, jadi asap tidak melompat. Debu ban tidak melakukan itu. Gumpalan asap lahir di sepanjang jalan pipa sejak frame sebelumnya, supaya tidak menggumpal saat laju.
- Di bawah bak truk asap tidak naik, supaya tidak menembus lantainya.
- Selain pemain, paling banyak 6 kendaraan terdekat yang berasap, sampai 90 m. Kendaraan di antrean feri dan di atas kapal belum. **Biayanya belum diukur di kartu grafis mana pun.**
- Piksel yang tidak terkena cahaya tetap gelap, jadi asap tidak menyala di malam hari.

## D99. Nomor plat ditulis pemain

Baris "Nomor plat" di garasi membuka tulisan: di keyboard diketik, di controller hurufnya diganti dengan D-pad. Paling panjang 11 tanda, hanya huruf A sampai Z, angka, dan spasi. Nomornya disimpan per kendaraan di berkas garasi yang sama, dan tidak berubah oleh "Paket jadi" atau "Acak semuanya".

- Selama menulis, semua tombol lain diam. Kalau tidak, huruf W, Q, atau F ikut menggerakkan menu.
- Gambar plat dirakit dari `crates/game/assets/plate_letters.webp` di CPU, sekali setiap nomor dipasang.
- Plat bawaan tetap "LN 2026 NUS, CONTOH". Plat buatan pemain memuat bulan dan tahun karangan, 12 · 31.
- Lalu lintas tetap memakai `plates.webp`.

## D100. Gedung tinggi dan lampu jalan kota

Kota besar tampak seperti kampung: bangunan paling tinggi dua lantai, kelapa di tepi jalan protokol, dan lampu hanya di tiang listrik.

**Gedung tinggi.** Bangunan OSM dengan `building:levels` 5 atau lebih, atau `height` 18 m atau lebih kalau jumlah lantainya kosong, menjadi gedung tinggi.

- Dari data: letak, arah, luas tapak, dan tinggi. Tapaknya selalu persegi panjang, dikecilkan sampai luasnya sama dengan garis luar OSM.
- Perkiraan: kalau hanya jumlah lantai yang ada, tingginya jumlah lantai dikali tinggi lantai tebakan (kaca 4,0 m, kantor 3,8 m, rumah susun 3,1 m, hotel 3,4 m). `height` yang tidak cocok dengan jumlah lantainya (di luar 2,2 sampai 7,5 m per lantai) atau di atas 400 m tidak dipakai. `report.txt` menulis berapa yang dari data dan berapa yang dari jumlah lantai.
- **Tinggi perkiraan**: di pusat kota, bangunan `office`, `commercial`, `hotel`, `apartments`, dan `condominium` tanpa kedua tag itu, dengan tapak mulai 450 m² dan sisi pendek mulai 15 m, mendapat 5 sampai 22 lantai dari luas tapak dan nomor OSM-nya. Tinggi ini **buatan**. `report.txt` menghitungnya terpisah. Batas 22 lantai membuat gedung tertinggi sebuah kota selalu berasal dari data. Bangunan lain tanpa kedua tag itu tidak dibuat tinggi.
- Angka janggal: lebih dari 90 lantai dianggap salah tulis. Gedung 20 lantai ke atas yang tidak punya `height`, dan tidak punya tetangga 8 lantai ke atas dalam 2 km, tidak dibuat tinggi. `report.txt` menulis jumlahnya, dan juga sepuluh gedung tertinggi dengan letak, nomor OSM, dan asal tingginya, supaya bisa diperiksa.
- Karangan: bentuk, podium, mahkota, warna, jendela, dan garis lampunya. Tidak meniru gedung mana pun, tanpa nama dan logo. Jenisnya mengikuti kegunaan di OSM kalau ada.
- Jarak ke aspal, termasuk jalan layang di atasnya, paling sedikit 3 m. Gedung yang menutup jalan digeser sampai 6 m atau dikecilkan sampai 0,7, dan kalau tetap menutup, ditinggalkan.

**Cakrawala.** Semua gedung ada di `skyline.lns` dan digambar sampai 16 km dalam petak 2 km dengan MultiMesh. Satu gedung dekat hanya tiga badan sederhana, jendelanya dihitung shader. Balkon dan tiang fasad hanya ada dalam jarak 420 m. Lampu merah ada di gedung setinggi 45 m ke atas.

**Lampu jalan.** Tiang 10 m setiap 36 m di jalan kelas primary ke atas, tol dan jalan layang termasuk, kalau di sekitarnya cukup banyak bangunan. OSM hampir tidak punya data tiang lampu, jadi **letaknya tebakan**. Tiang listrik dan patok pengarah tidak ada di jalan itu. Yang benar-benar menerangi jalan 64 lampu terdekat (dulu 48), sisanya hanya bintik terang dan kolam cahaya yang digambar.

**Kota.** Seberapa kota sebuah tempat dihitung dari bagian tanah yang tertutup bangunan, di petak 256 m. Gedung bertingkat dihitung lebih, karena gedung tinggi berdiri berjauhan. Rata-rata petak di sekelilingnya ikut dihitung, supaya simpang susun di tengah kota tetap bagian kota. Aturannya sama untuk semua kota. Di pusat kota:

- Tanah kosong menjadi beton dan paving (kelas lahan baru, 7), juga bahu jalan. Taman, lapangan, makam, dan hutan dari OSM tetap hijau.
- Ruko dan rumah beratap datar jauh lebih sering daripada rumah genteng. Rupa rumah tetap tebakan.
- Kelapa, pisang, dan semak hilang, dan pohon peneduh jarang-jarang.
- Tanah di samping jalan ditarik ke tinggi jalan, paling banyak 9 m. Gedung boleh berdiri di tanah yang beda tingginya sampai 16 m.

**Tanah di bawah kota.** Copernicus GLO-30 mengukur permukaan, termasuk atap. Jakarta yang datar menjadi berbukit: di Sudirman nilainya -6 sampai 50 m. Di tempat yang padat bangunan, tanahnya **diperkirakan** (`bare.rs`):

- Dari contoh setiap 32 m diambil persentil 15 dalam radius 160 m, lalu persentil 85 dari hasilnya, lalu dihaluskan 128 m. Langkah kedua mengembalikan lereng, jadi hanya benda yang lebih sempit dari itu yang hilang: atap, dan lubang yang salah ukur.
- Hasilnya dicampur dengan data asli menurut kepadatan kota. Di luar kota tidak ada yang berubah.
- Kalau tanah perkiraannya sendiri naik turun lebih dari 14 m dalam radius 512 m, pengaruhnya berkurang, dan mulai 28 m data asli dipakai utuh. Jadi kota berbukit tidak diratakan. Diperiksa pada data tinggi Bogor, Sentul, dan Puncak: bukitnya tetap.
- Jalan, gedung, dan rumah memakai tanah yang sama. `report.txt` menulis luas yang diperkirakan.
- Setelah medannya rata, beberapa penghubung yang dulu dibuang karena curam sedikit di bawah batas 25%, dan dindingnya masuk ke lajur. Batasnya sekarang 18%, untuk semua peta. Pagar di tepi simpangan juga tidak berdiri lagi di bawah jembatan yang kurang dari 4 m di atasnya.

- Versi format tetap 8. Jenis baru ada di akhir daftar, dan peta yang sudah terbit tetap terbuka tanpa gedung tinggi. Untuk mendapatkannya, peta harus dibangun ulang.
- Dipertimbangkan: gedung digambar per chunk seperti rumah. Chunk hanya dimuat sampai 1,3 km, jadi cakrawala akan muncul tiba-tiba.
- Dipertimbangkan: membiarkan gedung kantor tanpa tinggi tetap rendah. Ditolak, karena tinggi di OSM banyak yang kosong di sebagian kota, dan pusat kota seperti itu akan tampak seperti kampung.
- Tes otomatisnya memakai kota karangan (`crates/map-builder/tests/common/city.rs`), jadi tidak butuh data unduhan.

Diukur 27 Desember 2026 di container 4 inti tanpa GPU, peta `merak` (Merak sampai Jakarta):

| Hal | Sebelum | Sesudah |
|---|---|---|
| Gedung tinggi dari data | 0 | 2.405: 313 dari `height`, 2.092 dari jumlah lantai |
| Gedung dengan tinggi perkiraan | 0 | 318 |
| Gedung ditolak karena tanah miring | | 0. Sebelum tanahnya diperkirakan 33, dan 690 dengan batas miring yang pertama |
| Tiang lampu jalan besar | 0 | 33.513, 7.808 di antaranya di jembatan dan jalan layang |
| Tanah yang diperkirakan | 0 | 898 km² |
| Ruas jalan di tanah yang tanjakan terbesarnya di atas 4% | 50% panjangnya | 27% |
| Sudirman, 3 km, tanjakan per 30 m | median 2,2%, persentil 95 8,3% | median 0,8%, persentil 95 4,7% |
| Besar peta | 497,1 MB | 434,2 MB. `skyline.lns` 53 KB |
| Cacat di `real_region` | 82 | 85: dinding di lajur 8 menjadi 12, tanah di lajur 6 menjadi 9, pagar atau benda di jalan 17 menjadi 18, tonjolan 17 menjadi 13, jarak ke tanah 33 menjadi 32 |

Angka tanjakan "sebelum" diambil dari cabang ini sebelum tanahnya diperkirakan. Tambahan cacatnya ada di simpang susun yang memang belum rapi, yaitu cabang yang meninggalkan jalan layang saat masih menempel di sampingnya. Peta `bakauheni` (Bandar Lampung) turun dari 11 menjadi 9 cacat, dan `sitinjau` tetap tanpa cacat.

Build memakan 689 detik dan RAM puncak 3,8 GB, sambil tes lain berjalan. Lama build sebelumnya tidak terukur dengan adil, karena berjalan bersamaan dengan pekerjaan lain. **Fps di RTX 2060 belum diukur.** Peta `java` dan `sumatra` belum dibangun ulang dengan aturan ini, jadi jumlah cacat yang tercatat untuk keduanya bisa berubah.

## D101. Nama kota dan kabupaten muncul saat dimasuki

Saat pemain masuk ke kota atau kabupaten lain, kartu kecil dengan namanya turun di tengah atas layar, diam sebentar, lalu naik lagi. Tulisan besar tanpa latar sudah dicoba dan ditolak pemilik proyek. Seluruhnya sekitar 3 detik. Di bawahnya tertulis "Kota di ..." atau "Kabupaten di ..." beserta provinsinya, karena Bogor, Bandung, dan Solok ada dua.

- Batasnya dari relasi administrasi OpenStreetMap tingkat 5: 259 kota dan kabupaten, seluruh Jawa dan Sumatera. `tools/assets/make_areas.py` menuliskannya ke `crates/game/assets/areas.bin` sebagai petak 0,001 derajat, sekitar 110 m, 1,1 MB.
- Berkas itu ikut program, bukan peta. Peta yang sudah terbit tidak perlu dibangun ulang.
- Potongan data terputus di laut utara Riau, jadi batasnya ditutup dengan garis lurus di sana. Satu nama yang salah ketik di sumber dan satu kota tanpa keterangan dibetulkan di alat itu.
- Nama baru muncul setelah 150 m di dalam kawasan, dan tidak diulang dalam 4 menit. Tanpa itu, jalan di sepanjang batas akan menampilkan dua nama bergantian.
- Tidak muncul selama film feri, menu, garasi, foto, atau peta besar, dan tidak di peta contoh yang tempatnya buatan.
- Dipertimbangkan: kecamatan. Datanya tidak lengkap, misalnya Lampung paling banyak punya 31, dan di kota namanya akan muncul terlalu sering.

## D102. Sopir dari MakeHuman, disusun sendiri dari datanya

Mobil, truk, dan bus pemain dikemudikan orang yang terlihat. Modelnya dibuat oleh `tools/assets/make_people.py` dari data CC0 MakeHuman, dengan resep di `tools/assets/people.toml`. Orangnya fiktif. Di showroom ia muncul dengan `--driver`. Motor tetap memakai pengendaranya sendiri, dan kendaraan lain di jalan belum punya sopir.

- Skrip membaca berkas data saja. Kode MPFB berlisensi GPL, jadi tidak dijalankan dan tidak disalin.
- Pose duduk langsung menjadi pose diam model, dan sumbu semua tulang sama dengan sumbu mobil. Tangan mengikuti setir dengan putaran biasa, tanpa menghitung sumbu tiap tulang.
- Letak tangan dihitung dari setir di `fit.toml`: jari menekuk sampai menyentuh lingkar setir. Kiri dan kanan sengaja berbeda, karena yang simetris terlihat kaku.
- Satu model untuk 13 kendaraan. `seats.toml` di folder tiap orang menyimpan putaran tulang lengan, jari, dan kaki per kendaraan, dihitung dari setir, lantai, dan atap di `model.glb`. **Setelah kabin, setir, atau kursi sebuah mobil diubah, jalankan lagi `make_people.py`.** Mobil baru tanpa pose membuat tes `everyone_can_drive_every_car` gagal.
- Semua kursi terlalu jauh dari setir untuk orang setinggi 1,71 m. Kursi sopir digeser 20 cm ke depan di salinan kabin (`crates/game/src/driver.rs`). Kalau setirnya rendah atau atapnya pendek, kursi juga turun sampai 9 cm dan lutut kanan melebar, selama kaki tidak masuk ke konsol, dasbor, atau pintu (batasnya di `[driver.pose.elsewhere]`). File mobil tidak berubah.
- Tekstur orang dikompresi untuk GPU dengan mipmap. Tanpa itu memuatnya sekitar 0,8 detik di llvmpipe; sekarang sekitar 0,4 detik, diukur saat dua proses berjalan bersamaan.
- Tangan ikut berputar bersama setir, lalu lepas dan memegang lagi di tempat baru setelah batas `follow` di `people.toml` (paling jauh 80° searah jarum jam dan 35° sebaliknya, lebih sempit di mobil dengan setir rendah). Lebih jauh dari itu siku menjadi lurus dan lengan terlihat panjang. Satu tangan selalu memegang; pada putaran yang sangat cepat lingkar setir bergeser di dalam genggaman. Hitungannya di `crates/game/src/grip.rs`, tanpa mesin game, dan sudutnya dibaca dari setir mobil.
- Dari pandangan sopir sendiri hanya tangan dan sedikit lengan yang terlihat, atas permintaan pemilik proyek: lengan yang utuh terlihat terlalu panjang dari dekat. Lengan memudar 4,5 sampai 12,5 cm di belakang pergelangan (`seen` di `people.toml`). Bayangan orangnya tetap utuh.
- Potongan yang memudar dipisah dari tangan. Transparansi yang ikut menulis kedalaman (`ALPHA_HASH`, `ALPHA_DEPTH_PRE_PASS`) membuat render llvmpipe macet di sini; di GPU belum dicoba.
- Saat gigi berubah, tangan kiri lepas dari setir, menggenggam tuas, mendorongnya lewat gerbang, lalu kembali: sekitar 0,8 detik. Laju mobil tidak ikut berubah; perpindahan gigi di fisika tetap secepat semula. Tangan kiri menunggu kalau salah satu tangan sedang pindah pegangan, jadi selalu ada satu tangan di setir. Kaki kiri menginjak kopling. Mobil matik hanya digerakkan tuasnya antara maju dan mundur. Badan condong kalau tuasnya jauh, terutama di bus.
- Tuasnya menyatu dengan mesh kabin. `driver.rs` memisahkannya saat mobil dimuat, memakai kotak dari `seats.toml`, dan melenturkannya dengan dua blend shape supaya karet di kakinya ikut. `find_lever` di `make_people.py` mengikuti ukuran di `cabinkit.py`; **kalau tuas di sana diubah, ubah juga di sini.** Pola gigi di kenop dicetak untuk lima gigi, sedangkan tuas bergerak sebanyak gigi mobilnya.
- Ada lima orang di `people.toml`: `driver`, `young_man`, `woman`, `old_man`, `trucker`. Empat yang baru hanya menulis bedanya dari yang pertama. Jarak kursi mengikuti panjang lengan masing-masing. Pemain memilihnya di baris "Sopir" di garasi, dan kamera mendekat ke jendela sopir selama baris itu dipilih. Satu pilihan berlaku untuk semua mobil, truk, dan bus, disimpan di `user://driver.txt`. Di motor barisnya disembunyikan. "Acak semuanya" tidak mengganti sopir. Daftarnya `PEOPLE` di `driver.rs`; orang baru ditambahkan di sana dan di `people.toml`. Sepatu `shoes05` tidak dipakai karena garisnya mirip merek asli.
- Kemeja lengan panjang belum bisa: dari pandangan sopir lengannya hilang, karena `Hands` hanya berisi kulit.

## D103. Lebar dua jalan tol di Cempaka Putih, dan cacat simpang susun yang dibiarkan

Tes `lane walls` menemukan 12 titik di peta Merak-Jakarta tempat sesuatu berdiri di lajur. Sebagian besar bukan pagar, melainkan tepi aspal jalan sebelah: jalan cabang sudah turun, padahal badannya masih menempel di jalan layang. Tes itu sekarang menulis jenis dan letaknya (`step`, `railing`, `guard rail`, `junction step`).

- Tiap titik dilewati mobil uji di setiap lajur menuju ke sana, dengan `approaches` dan `--drive-test --traffic=0`: 64 dari 65 lintasan sampai. Yang gagal terguling di jalan keluar tol layang di timur Cempaka Putih (-6.1650, 106.8799).
- Di sana jalan utama dan jalan keluarnya hanya berjarak 9 sampai 10 m di OSM, dan masing-masing dibuat 10 m. `width_m = 9` untuk ketiga way-nya, di `data/merak` dan `data/java`. **Angka itu perkiraan, bukan hasil ukur.** Setelah peta dibangun ulang, 66 dari 66 lintasan sampai, dan cacat `lane walls` turun dari 12 ke 11.
- Sebelas titik lain dibiarkan. Penyebabnya berbeda di tiap simpang susun, dan mobil bisa lewat.
- Peta kecil di sekitar titik itu tidak menampakkan kegagalannya, karena susunan lajurnya lain. Perbaikan seperti ini harus diuji di peta penuh.
- Titik di luar peta Jakarta diuji di peta kecil di sekitarnya: 57 dari 59 lintasan sampai. Di Jatiasih, pangkal jalan masuk tol dari jalan kota yang tidak ada di peta menjorok 1,7 m di atas lajur JORR, jadi jalan masuk itu dibuang. Di Cimanggis, dua jembatan di atas Tol Cijago saling menindih, jadi keduanya dipersempit ke 18 dan 13 m (**perkiraan**).
- Dari titik Cimanggis juga ketahuan bahwa jalan samping berpindah dari kemiringan jalan utama ke kemiringannya sendiri dalam satu langkah, sampai 8% dalam 3 m. Sekarang itu terjadi sepanjang 15 m, sama seperti ketinggiannya (`rest` di `junction.rs`).
- Mobil lewat tetapi oleng 17 sampai 27° di tujuh tempat, dan itu dirapikan lewat `overrides.toml`: Pasar Rebo (22° jadi 13°), Pandeglang (26° jadi 10°), Jalan Jampea di Cilincing (20° jadi 3°, dengan lajur ketiga di tempat dua jalan bergabung), dan jalan keluar tol di Pondok Aren (27° jadi 10°). Di peta Merak juga: selatan Semanggi (18° jadi 10°), Pondok Pinang (17° jadi 8°), dan Kebon Jeruk (25° jadi 19°, masih yang paling kasar). Lebar dan lajurnya **perkiraan**. Angka diukur dengan `--drive-test` di peta kecil sekitar tiap tempat.

## D104. Dua belas tengara kota

Pemilik proyek meminta bangunan khas tiap kota. Gelombang pertama ada di tempat yang dilewati jalan di peta: Monas, Patung Dirgantara, JIS (Jakarta), Gedung Sate dan Masjid Al Jabbar (Bandung), Monumen Jogja Kembali dan Candi Prambanan (Yogyakarta), Masjid Al-Akbar dan Jembatan Suramadu (Surabaya), Jembatan Ampera (Palembang), Jam Gadang (Bukittinggi), dan Masjid Raya Baiturrahman (Banda Aceh).

- Caranya sama dengan Menara Siger (D63): `[[landmarks]]` di `region.toml`, tiga tingkat kerincian, lampu sorot dihitung sekali. Modelnya dibuat dari nol oleh `tools/assets/make_landmarks.py`, tanpa model atau foto orang lain. `--quick` melewati perhitungan cahaya, untuk melihat bentuknya saja.
- Tempat dan arah berasal dari OSM; nomor way ada di `note` tiap tengara. "Masjid Al Jabbar" di OSM ada dua: way 331745962 adalah masjid lain di Jatinangor, yang dipakai way 761092783 di Gedebage.
- Bangunannya disederhanakan. Ukuran utama dari sumber di bawah; hiasan, jendela, tangga, tinggi tingkat, warna, dan lampu malam **tebakan**.

| Tengara | Ukuran yang dipakai | Sumber |
|---|---|---|
| Monas | 132 m, cawan 45 x 45 m di 17 m, pelataran puncak 115 m, lidah api 14 x 6 m | [Wikipedia](https://en.wikipedia.org/wiki/National_Monument_(Indonesia)), [Jakarta Post](https://www.thejakartapost.com/travel/2018/06/19/interesting-facts-about-the-national-monument.html) |
| Patung Dirgantara | patung 11 m di atas tiang 27 m, tangan ke utara | [Wikipedia](https://en.wikipedia.org/wiki/Dirgantara_Monument) |
| JIS | tinggi 73 m, fasad belang harimau | [StadiumDB](https://stadiumdb.com/news/2020/05/new_design_construction_the_giant_from_north_jakarta) |
| Al Jabbar | 99 x 99 m, menara 99 m, dikelilingi kolam. Tinggi atap tebakan | [Wikipedia](https://en.wikipedia.org/wiki/Al-Jabbar_Grand_Mosque) |
| Gedung Sate | enam ornamen di puncak. Tinggi menara tebakan | [Wikipedia](https://en.wikipedia.org/wiki/Gedung_Sate) |
| Monjali | kerucut 31,8 m. Lebar kolam tebakan | [Wikipedia](https://en.wikipedia.org/wiki/Monumen_Jogja_Kembali) |
| Prambanan | Candi Siwa 47 m di alas 34 m, candi wahana 22 dan 25 m. Halaman 110 m dan tinggi 33 m untuk Brahma dan Wisnu **tidak ditemukan sumbernya** | [World History Encyclopedia](https://www.worldhistory.org/Prambanan/), [Wikipedia](https://en.wikipedia.org/wiki/Prambanan) |
| Al-Akbar | 147 x 128 m, kubah 27 m di atas 54 x 54 m, menara 99 m | [Wikipedia](https://en.wikipedia.org/wiki/Al-Akbar_Mosque) |
| Suramadu | bentang 192 + 434 + 192 m, lebar 30 m, menara 146 m, ruang bebas 35 m. Jumlah kabel tebakan. Liputan6 menyebut menaranya 140 m | [Wikipedia](https://en.wikipedia.org/wiki/Suramadu_Bridge), [Structurae](https://structurae.net/structures/suramadu-bridge) |
| Ampera | dua menara 63 m berjarak 75 m, lebar 22 m, 11,5 m di atas air | [Bina Marga](https://binamarga.pu.go.id/balai-kjtk/berita/pemeriksaan-bersama-menara-jembatan-ampera) |
| Jam Gadang | tinggi 26 m, muka jam 80 cm (di model dibuat 2,5 m supaya terbaca). Denah yang banyak dikutip, 13 x 4 m, tidak dipakai karena menaranya persegi | [Wikipedia](https://en.wikipedia.org/wiki/Jam_Gadang), [Antara](https://www.antaranews.com/berita/5124160/jam-gadang-sang-penunjuk-waktu-ikon-bukittinggi/) |
| Baiturrahman | tujuh kubah, delapan menara, menara utama 35 m. Payung di halaman tidak dibuat | [Wikipedia](https://en.wikipedia.org/wiki/Masjid_Raya_Baiturrahman), [GNFI](https://www.goodnewsfromindonesia.id/2023/01/12/masjid-baiturrahman-aceh-arsitektur-saksi-sejarah-pembakaran-belanda-hingga-tsunami) |

**Jembatan tidak punya pelataran.** Model Ampera dan Suramadu hanya menara, kabel, gelagar, dan pilar di sekeliling jalan. Aspal dan pagarnya tetap dari peta, jadi mobil berjalan di jalan yang sama seperti di tempat lain. Pembangun map tidak menaruh pilar buatannya di bentang itu (`Landmarks::carries`).

**Tinggi dek.** Jembatan panjang di peta lurus dari tepi ke tepi, sehingga Suramadu hanya 6,5 m di atas laut. `deck` di `[[ways]]` `overrides.toml` menaikkan bagian tengah sebuah way: `at` titik tengah, `up_m` tinggi di sana, `level_m` panjang bagian datar. Tanjakannya paling besar 3% dan halus di kedua ujung.

**Jalan menuju ke sana.** Peta pulau hanya berisi tol dan jalan nasional, sehingga Monas berjarak 3,4 km dari jalan terdekat. `[[streets]]` di `region.toml` menyebut way OSM yang ikut dibangun apa pun kelasnya: Sudirman, Thamrin, Bundaran HI, dan lingkar Medan Merdeka di Jakarta, lalu jalan pendek ke Gedung Sate, Al Jabbar, Jam Gadang, dan Baiturrahman. Way-nya dipilih supaya setiap jalan bisa dimasuki dan ditinggalkan mengikuti arah di OSM; yang buntu dibuang, kecuali Jalan Pemuda yang berakhir di dekat Jam Gadang. Diuji di peta kecil di sekitar tiap tempat dengan `--drive-test`, sampai 6 km tanpa henti di sekeliling Monas.

Model dimuat saat pertama kali dibutuhkan, dan dari kapal feri hanya tengara dalam 40 km dari pelabuhan yang dimuat.

## D105. Sungai, danau, dan tambak sebagai warna tanah

Di bawah Ampera ternyata hanya ada pasir: pembangun map mengenal laut, tetapi melewatkan perairan darat. Sekarang `natural=water` dan `landuse` `reservoir`, `basin`, `salt_pond`, `aquaculture` menjadi kelas lahan 8, dan shader tanah menggambarnya sebagai air keruh dengan riak dan pantulan.

- **Hanya digambar, bukan air sungguhan.** Tanahnya tetap padat dan mengikuti model elevasi, jadi mobil yang keluar jalan bisa berjalan di atasnya. Membuat dasar sungai dan muka air sendiri butuh tinggi air yang tidak ada di data.
- Tidak digambar di tanah yang lebih curam dari 25% atau dalam 3 m dari jalan yang menapak tanah. Jalan di atas jembatan tidak dihitung.
- Tidak ada rumah, pohon, atau rumput di atasnya. Sungai yang di OSM hanya berupa garis (`waterway`) tidak ikut.
- Sungai Musi adalah satu relasi dengan 318 garis, dan garis luarnya 35.665 titik. `Ring` di `mapped.rs` mengelompokkan sisi garis luar panjang per 64 m, supaya pencariannya tidak memeriksa semuanya.
- Versi format tetap 8: tata letak chunk tidak berubah. Game lama menolak chunk dengan kelas 8, tetapi ia sudah tidak bisa membaca `region.toml` dengan tengara baru.

**Pantai hanya di dekat laut.** Tanah di bawah sekitar 2,5 m tadinya selalu pasir. Di pesisir utara Jawa itu berarti padang pasir berkilo-kilometer di tengah kota, tanpa rumah. Sekarang pasir hanya ada kalau laut berjarak paling jauh 90 m (`is_near_sea`), dan shader mengikuti kelas lahan itu, bukan ketinggian saja.

## D106. Mobil uji melewati setiap tempat bercacat di peta rilis, dan perbaikan di Bandar Lampung, Matraman, dan Sibolga

Peta rilis `maps-2` lulus semua rute panjang, tetapi rute itu hanya memilih satu cabang di tiap simpang. Jadi setiap tempat yang dicatat tes peta jadi juga dilewati, di semua lajur yang menuju ke sana, dengan `approaches` dan `--drive-test --traffic=0`.

- **Uji yang lama kurang lengkap.** Yang dilewati sebelumnya hanya cacat berjenis pagar melintang. Sekarang semua jenis: undakan, tanah di atas aspal, badan jalan lain di lajur, rumah atau tiang yang terlalu dekat, dan ruang bebas di bawah jembatan.
- **Bandar Lampung:** 11 dari 43 lintasan di peta Bakauheni gagal, sebagian mobilnya terguling. Jalan samping di Jalan Layang Sultan Agung dan di lintas bawah Jalan Zainal Abidin Pagar Alam (Rajabasa) menabrak badan jalan utamanya. Lima way dijadikan satu lajur selebar 4 sampai 4,5 m, dan potongan 60 m di simpangan Jalan Sisingamangaraja (way 653997103) dibuang. Setelahnya 41 dari 41 lintasan sampai, dan cacatnya turun dari 9 menjadi 3.
- **Matraman, Jakarta:** dinding terowongan berdiri di satu lajur jalan samping. Dua way dipersempit ke 4 dan 5 m, di `data/merak` dan `data/java`. Setelahnya 348 dari 348 lintasan di peta Merak sampai.
- **Jalan Sibolga-Tarutung:** di satu tikungan jepit (1.7635, 98.7940) garis OSM kedua kakinya hanya 7 m berjauhan dengan beda tinggi sekitar 4 m. Tanah kaki atas menutup lajur di bawahnya sampai 2,3 m, dan mobil terpental 2,3 m ke samping. Menyempitkan jalan dan bahunya tidak menolong. `moved` di `[[ways]]` `overrides.toml` sekarang bisa menggeser titik sebuah way, dan titik di dekatnya di sepanjang way itu ikut bergeser makin sedikit. Kaki atasnya digeser 7 m (**perkiraan**). Di peta kecil sekitarnya 7 dari 7 lintasan sampai, dan tidak ada lagi tanah di atas lajur.
- **Sumatera:** 129 dari 134 lintasan lolos di `maps-2`. Dua yang gagal ada di tikungan tadi. Tiga lainnya sampai tujuan tetapi melewati batas penyimpangan 1,5 m: putaran balik yang sangat sempit di Jambi dan tikungan jepit dekat Pagar Alam. Keduanya dibiarkan dan dicatat di `ROADMAP.md`. Di `maps-3` lintasan di tikungan Sibolga lolos semua, dan hanya tiga yang dibiarkan itu yang tersisa, 129 dari 132.
- **Lebar dan jumlah lajur di Lampung dan Matraman juga perkiraan**, dipilih supaya jalan yang bersebelahan tidak saling menimpa.
- 910 lintasan lain melewati tempat yang bercacat di peta Merak sebelum perbaikan-perbaikan terdahulu, termasuk tempat di Jakarta yang tadinya tercatat membuat mobil macet. Semuanya sampai, begitu juga simpangan dekat Ciawi dan tikungan jepit dekat Pagar Alam di peta `maps-2`, jadi tempat-tempat itu dihapus dari `ROADMAP.md`. Jalan Raya Bogor dekat Cisalak, yang hanya ada di peta Jawa, juga lolos ke dua arah di `maps-3`.
- Mobil yang hanya oleng, paling besar 22°, dibiarkan: menyempitkan jalannya hampir tidak menolong.
