# KurvaEQ (web)

Editor dan pengirim **EQ parametrik ke dalam DAC/amp USB**, berjalan di browser lewat WebHID — terinspirasi
dari [ContourEQ](https://github.com/Chronosauros/contour). EQ ditulis ke dalam dongle, jadi tetap aktif
setelah dicabut dan berlaku di perangkat apa pun tempat DAC dicolok. Tidak memproses audio, tidak butuh internet.

## Pakai langsung

Unduh `dist/index.html`, lalu buka di **Chrome atau Edge desktop** (Windows, macOS, Linux, ChromeOS).
Colok DAC → tab **DAC** → **HUBUNGKAN DAC**. Browser HP (Chrome Android, Safari) tidak punya WebHID.

Di Linux, beri izin hidraw untuk DAC, misalnya `/etc/udev/rules.d/70-kurvaeq.rules`:
```
KERNEL=="hidraw*", ATTRS{idVendor}=="3302", MODE="0666"
KERNEL=="hidraw*", ATTRS{idVendor}=="2972", MODE="0666"
KERNEL=="hidraw*", ATTRS{idVendor}=="0a12", MODE="0666"
```

## Fitur

- Pustaka profil (ikon, keterangan, duplikat, arsip, hapus yang bisa diurungkan, cadangan JSON)
- Editor grafik: seret titik, scroll/pinch untuk Q, klik-ganda tambah/hapus band, slider FREQ/GAIN/Q, undo/redo
- Preamp manual atau AUTO (anti-clipping, dibulatkan ke bawah)
- **TAHAN UNTUK KIRIM** (0,7 detik): tulis → baca ulang → bandingkan setiap register → simpan ke memori DAC
- **BACA DAC** jadi profil; slot USER FiiO/SnowSky (pilih slot, ganti nama)
- Impor/ekspor teks Equalizer APO / AutoEQ / squig.link dan JSON
- **Grafik & AutoEQ**: muat pengukuran respons frekuensi + target, susun band otomatis sesuai batas DAC
- Mode demo (DAC simulasi) dan log HID

## DAC yang didukung

| DAC | USB ID | Band |
|---|---|---|
| CrinEar Protocol Micro | 3302:C20F | 8 |
| CrinEar Protocol Max | 3302:43CC | 10 |
| TRN Black Pearl | 3302:43E8 | 10 |
| TANCHJIM SPACE II | 3302:4381 | 10 |
| EPZ TP65 (eksperimental) | 3302:4325 | 10 |
| Moondrop Echo-A (eksperimental) | 3302:12C5 | 8 |
| FiiO KA15 | 2972:0104 / 0103 | 10 |
| FiiO K13 R2R | 2972:0120 | 10 |
| SnowSky Melody | 2972:0126 | 10 |
| SnowSky Tiny A | 2972:0147 | 10 |
| FiiO JadeAudio JIEZI | 2972:0151 | 10 |
| SnowSky RETRO NANO | 0A12:4007 | 10 |
| FiiO JadeAudio JA11 | 2972:0102 | 5 |

> Belum diuji di hardware asli. Byte protokol diuji terhadap tangkapan asli dari Contour (`test/`), dan
> setiap pengiriman dibaca ulang. Coba dulu dengan profil sederhana dan volume rendah.

## Deploy ke Vercel

Repo ini sudah berisi `vercel.json` (build `node build.mjs`, folder output `dist/`, header `Permissions-Policy: hid=(self)`).
Di Vercel: **Add New → Project → Import** repo `kurvaeq-web` → **Deploy**. Setiap push ke `main` otomatis
dideploy ulang. Vercel menyajikan lewat HTTPS, jadi WebHID langsung jalan di Chrome/Edge desktop.

## Pengembangan

```bash
npm install
npm test            # tes protokol, simulasi DAC, impor, AutoEQ
node build.mjs      # -> dist/index.html (satu file mandiri)
```

| File | Isi |
|---|---|
| `src/devices.js` | Katalog DAC dan batasnya |
| `src/walkplay.js` | Protokol WalkPlay (CrinEar, TRN, TANCHJIM, EPZ, Echo-A) |
| `src/fiio.js` | Protokol FiiO / JadeAudio / SnowSky |
| `src/transport.js` | WebHID, jembatan Android, pencocokan balasan |
| `src/dsp.js`, `src/graph.js` | Kurva biquad dan grafik interaktif |
| `src/autoeq.js`, `src/codecs.js` | AutoEQ, impor/ekspor teks |
| `src/sim.js` | DAC simulasi (mode demo dan tes) |
| `src/app.js`, `src/index.html`, `src/style.css` | Antarmuka |

## Lisensi

Apache-2.0. Berisi kode yang di-port dari Contour (Apache-2.0) dan devicePEQ (0BSD) — lihat `NOTICE`.
Tidak resmi; tidak berafiliasi dengan merek mana pun yang disebut.
