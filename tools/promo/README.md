# Video promosi

Video vertikal 58 detik, 1080x1920, 24 gambar per detik. Semua adegannya direkam dari game, lalu disusun dengan teks, peta, dan musik. Hasilnya ada di `target/promo`, di luar Git.

Butuh kartu grafis dengan Vulkan, Godot 4.7.2, Rust, Python 3.11 ke atas (`numpy`, `pillow`), Node (`playwright-core`), dan FFmpeg. Di Windows, penyusunnya memakai Edge atau Chrome yang sudah ada. Peta yang dipakai: `sitinjau`, `bakauheni`, dan `merak` di `data/build`.

```bash
cargo build
```

```bash
godot --headless --path godot --import
```

```bash
python tools/promo/record.py --godot godot
```

```bash
node tools/promo/compose.js
```

```bash
python tools/promo/finish.py
```

- `record.py NAMA` merekam ulang satu adegan. `--trial` cepat: ukuran kecil, tiap gambar ke-20, di folder lain. `--quality=ultra` menaikkan kualitas gambar.
- `record.py` menaruh `godot/film` dan `godot/override.cfg` selama merekam, lalu menghapusnya. Jangan jalankan dua sekaligus.
- `compose.js 600:700` hanya menggambar frame itu. Adegan yang belum direkam muncul sebagai kotak dengan namanya.
- Suaranya bukan dari layar, jadi komputer boleh dibisukan. Jangan kecilkan jendela Godot ke taskbar saat merekam.

| File | Isi |
|---|---|
| `shots.toml` | Semua adegan: ukuran, peta, kendaraan, jam, dan kamera |
| `film.gd`, `film.tscn` | Kamera di dalam game |
| `video.js` | Susunan video: potongan, teks, peta, dan grafik |
| `finish.py` | Mesin di bawah musik, dan file akhirnya |
| `map/` | Jalan dua pulau dan Semanggi (OpenStreetMap), ketinggian Sitinjau Lauik (Copernicus), dan profil jalannya di game |

Motion blur di adegan knalpot dan motor bukan efek: tiap gambar adalah rata-rata dari beberapa gambar game selama rana terbuka (`blur` dan `shutter` di `shots.toml`).

Musiknya wajib disebut saat video diunggah: `Music: "Soliloquy" by Matthew Pablo (CC BY 3.0), shortened. "The Hope" by TAD.`
