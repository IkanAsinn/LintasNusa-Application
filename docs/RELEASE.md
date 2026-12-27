# Rilis

Pemain mengunduh `LintasNusa-Setup-<versi>.exe` dari GitHub Releases dan menjalankannya. Alasan di balik bentuk ini ada di D79.

## Yang didapat pemain

| Pilihan | Isi | Unduhan tambahan |
|---|---|---|
| Lengkap | Game, Merak-Jakarta, Bakauheni-Bandar Lampung, Sitinjau Lauik, seluruh Jawa, seluruh Sumatera | Sekitar 9 GB, dilakukan installer |
| Ringkas | Sama, tanpa kedua pulau penuh | Tidak ada |
| Pilih sendiri | Jawa dan Sumatera bisa dipilih satu-satu | Sesuai pilihan |

- Menjalankan installer lagi menambah peta yang belum ada. Pasang versi baru dengan cara yang sama. File peta yang sudah utuh tidak diunduh ulang.
- Kalau unduhan gagal, installer menawarkan mencoba lagi. Kalau dibatalkan, pemasangan pertama dihapus bersih.
- Pengaturan dan perjalanan yang tersimpan ada di `%APPDATA%\Godot\app_userdata`, dan tidak ikut terhapus saat game dilepas.
- Installer belum ditandatangani, jadi Windows bisa menampilkan "Windows protected your PC". Pemain harus memilih "More info", lalu "Run anyway".

## Membuat rilis

Kedua workflow dijalankan dengan tangan dari `main`, dengan pilihan `release`: di halaman Actions lewat "Run workflow", atau dengan perintah di bawah. Tag dibuat oleh workflow, jadi tidak perlu dibuat sendiri (D96). Tidak ada secret yang perlu diisi.

Peta dulu, sekali saja, dan lagi kalau peta berubah. Nama rilisnya diambil dari `tools/release/MAPS`:

```bash
gh api -X POST repos/IkanAsinn/LintasNusa-Application/actions/workflows/maps.yml/dispatches -f ref=main -F 'inputs[release]=true'
```

Workflow **Maps** mengunduh OSM dan Copernicus terbaru, membangun kelima peta di mesin GitHub, mengemasnya, lalu menaruhnya di rilis itu. Baca langkah "Look for faults" di tiap peta: data OSM berubah tiap hari, jadi kesalahan baru bisa muncul. Kesalahan tidak menghentikan rilis.

Peta ini bukan peta yang sudah diuji di mesin pengembang, karena datanya lebih baru. Jadi sebelum merilis game, unduh peta rilis dan jalankan rute panjang autopilot di peta itu:

```bash
gh release download maps-1 --dir data/build/maps-1
```

```bash
python3 tools/release/maps.py unlist data/build/maps-1/java.json data/build/release
```

Kalau ada yang gagal, perbaiki datanya, naikkan nomor di `tools/release/MAPS`, dan jalankan rilis peta lagi.

Setelah semua peta selesai, game. Versinya diambil dari `Cargo.toml`:

```bash
gh api -X POST repos/IkanAsinn/LintasNusa-Application/actions/workflows/installer.yml/dispatches -f ref=main -F 'inputs[release]=true'
```

Workflow **Installer** membangun game untuk Windows, membuat installer, memasangnya di Windows, menjalankan autopilot dengan game yang terpasang, melepasnya, lalu membuat rilis sebagai **draf**. Coba dulu installernya di komputer sungguhan, baru terbitkan draf itu di halaman Releases. Tag-nya, misalnya `v0.1.0`, baru dibuat saat draf diterbitkan. Workflow berhenti kalau rilis dengan versi itu sudah ada.

Kalau format peta (`FORMAT_VERSION`) berubah, naikkan juga nomor di `tools/release/MAPS` dan buat peta baru. Game menolak peta dengan versi lain.

## Uji coba tanpa rilis

Workflow **Installer** juga berjalan saat file yang menyangkut rilis berubah di branch mana pun. Isinya hanya peta Sitinjau Lauik, dan unduhan Jawa dan Sumatera diganti peta yang sama dari server lokal. Hasilnya bisa diunduh di halaman workflow selama lima hari, tetapi pilih "Ringkas" saat mencobanya, karena server lokal itu tidak ada di komputer lain.

## File

| File | Guna |
|---|---|
| `.github/workflows/maps.yml` | Membangun dan menerbitkan peta |
| `.github/workflows/installer.yml` | Membangun, menguji, dan menerbitkan installer |
| `tools/release/installer.iss` | Skrip Inno Setup |
| `tools/release/maps.py` | Daftar file peta, SHA-256, dan bagian unduhan installer |
| `tools/release/try-installer.ps1` | Uji pasang, main, pasang ulang, dan lepas |
| `tools/release/notices.py`, `godot_notices.gd` | Teks lisensi Godot dan pustaka, jadi `LICENSES.txt` |
| `tools/release/MAPS` | Rilis peta yang dipakai installer |
| `tools/release/notes.md` | Teks halaman rilis |
| `godot/export_presets.cfg` | Pengaturan ekspor Godot |
