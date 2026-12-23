# Rencana Kendaraan Lain

Status: **belum dibuat**. Baru ada SUV "Raizan". Dokumen ini menyimpan daftar permintaan pemilik proyek dan angka acuannya.

Nama, logo, dan bentuk tetap fiktif. Kendaraan asli di bawah hanya acuan kelas: ukuran, berat, tenaga, dan cara jalannya. Setiap file data wajib mengisi `real_life`, supaya pemain melihat tulisan seperti "Raizan (real life: Pajero Sport, Fortuner)". "Belum ada" berarti angkanya tidak ditemukan pada pencarian 23 Desember 2026 dan harus dicari lagi. Jangan diisi dengan tebakan tanpa tanda.

| Nama dan kelas di game | Acuan | P x L x T (mm) | Sumbu roda (mm) | Berat (kg) | Tenaga | Torsi (Nm) | Sumber |
|---|---|---|---|---|---|---|---|
| **Raizan**, SUV diesel sasis tangga | Pajero Sport, Fortuner | 4785 x 1815 x 1805 | 2800 | 2010-2025 | 181 PS | 430 | 1, 2 |
| **Kazeno**, SUV monokok | CR-V, X-Trail | 4596 x 1855 x 1689 | 2660 | 1595 | 190 PS | 240 | 3, 4 |
| **Akari 7**, MPV keluarga | Avanza, Xenia | 4395 x 1730 x 1700 | 2750 | belum ada | 106 hp | 138 | 5, 6 |
| **Emperion**, SUV mewah | Range Rover | belum ada | belum ada | belum ada | belum ada | belum ada | |
| **Ronin Trail**, jip | Jeep Wrangler | belum ada | belum ada | belum ada | belum ada | belum ada | |
| **Hakobi**, minibus | HiAce Commuter | 5380 x 1880 x 2285 | 3110 | belum ada | 134 hp | 300 | 7 |
| **Tenryu Liner**, bus besar, mesin belakang | Mercedes-Benz OH 1626 dengan bodi karoseri | belum ada | 5950 | sasis 5950, total 16000 | 262 PS | 950 | 8, 9 |
| **Akatsuki RS**, sedan | Civic RS | 4662 x 1799 x 1416 (varian umum) | belum ada | belum ada | 176-180 hp | 240 | 10, 11 |
| **Ryusei GT**, coupe sport | GR Supra 3.0 | 4379 x 1854 x 1292 | 2470 | belum ada | 335-382 hp | 500 | 11, 12 |
| **Tanuki 1500**, mobil jadul | Kijang Super | belum ada | belum ada | belum ada | 63-72 PS | 115 | 13, 14 |
| **Tsubame 125**, motor bebek | Supra X 125, Revo | 1918 x 709 x belum ada | 1235 | belum ada | 8,7-10 hp | 9,3-11 | 15, 16 |
| **Raiko 250RR**, motor sport 250 | Ninja ZX-25R | 1980 x 750 x 1100 | 1380 | 180 | 50 PS | 22,9 | 17 |
| **Ryujin 1000RR**, motor sport 1000 | YZF-R1, CBR1000RR-R | belum ada | 1405, 1450 | 199, 200 | 200, 217 hp | 113 | 18 |

Nama memakai gaya Inggris atau Jepang sesuai permintaan pemilik proyek. Baru "Raizan", "Tenryu", dan "Ryujin" yang dicari, dan tidak ditemukan mobil atau motor bernama sama. Nama lain wajib dicek sebelum dipakai. "Kurogane" dan "Shiden" dihindari karena sudah pernah dipakai.

Bahan bakar diisi di `fuel.name`: `diesel` memakai pompa solar, `petrol` memakai pompa bensin 92.

Rasio gigi tidak ditemukan untuk satu pun kendaraan. Angka dari situs pihak ketiga perlu dicocokkan dengan brosur pabrik.

Sumber:

1. https://www.auto-data.net/en/mitsubishi-pajero-sport-iii-2.4-di-d-181hp-4wd-33405
2. https://mitsubishicengkreng.blogspot.com/2022/05/spesifikasi-mitsubishi-pajero-sport.html
3. https://paultan.org/research/honda/cr-v/5th-gen/1.5tc-4wd-2020/ (versi 4WD, pasar Malaysia)
4. https://www.carmudi.co.id/journal/spesifikasi-lengkap-generasi-kelima-honda-cr-v/
5. https://www.carmudi.co.id/journal/review-toyota-all-new-avanza-spesifikasi-dimensi-fitur-harga/
6. https://www.toyota.astra.co.id/sites/default/files/2022-02/brochures/Leaflet_Avanza_Update_Feb_2022.pdf
7. https://www.oto.com/en/mobil-baru/toyota/hiace/commuter-manual
8. https://www.mercedes-benz-bus.com/en_ID/models/oh-1626-l.html
9. https://www.autofun.co.id/berita/mercedes-benz-465874 (tenaga dan torsi)
10. https://cdn.honda.co.za/main-03/general/cars/civic-rs/All-New-CIVIC-Specification-Sheet.pdf
11. https://www.oto.com.sg/compare-cars/honda-civic-vs-toyota-supra
12. https://www.carsguide.com.au/toyota/supra/vs/honda-civic
13. https://www.carmudi.co.id/journal/spesifikasi-dan-harga-toyota-kijang-super-bekas-mulai-rp35-jutaan/
14. https://www.gridoto.com/amp/224386751/seri-k-mesin-legendaris-toyota-kijang-yang-dipakai-4-generasi?page=all
15. https://www.oto.com/en/motor-baru/honda/supra-x-125-fi/spesifikasi
16. https://www.autofun.co.id/motor/honda/supra-x-125-fi/spesifikasi
17. https://www.zigwheels.co.id/motovaganza/spesifikasi-lengkap-kawasaki-ninja-zx-25r
18. https://www.1000ps.com/en-us/comparison/295165/yamaha-r1-2021-vs-honda-cbr1000rr-r-fireblade-2024

## Yang harus berubah di kode

1. **Pilih kendaraan.** `raizan.toml` dan `raizan.glb` sekarang dimuat dengan nama tetap. Perlu daftar kendaraan dan menu pilihan.
2. **Mobil empat roda.** Fisika sudah dibaca dari file data, jadi MPV, sedan, jip, minibus, dan mobil jadul butuh file parameter dan model baru. Mobil jadul juga butuh transmisi manual tanpa bantuan rem.
3. **Bus.** Roda belakang ganda, rem angin, dan ekor panjang di belakang gandar. Lebar jalan jadi benar-benar terasa.
4. **Motor.** Butuh fisika sendiri: dua roda, keseimbangan, dan miring saat menikung. Pengendaranya harus terlihat, jadi butuh model manusia. Ini bagian paling besar.

Urutan yang disarankan: pilih kendaraan dan MPV, lalu SUV monokok, sedan, dan jip, lalu mobil jadul dan minibus, lalu bus, terakhir motor. Model yang sama bisa dipakai untuk lalu lintas di Milestone 4.
