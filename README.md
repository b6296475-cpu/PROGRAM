# Bli — Aplikasi Desktop untuk NPB NYELL

**Bli** adalah aplikasi desktop native berbahasa **Rust** yang menjalankan aplikasi web (frontend NPB NYELL, sejak v1.82 bersumber dari konstanta Rust `src/frontend.rs`) di jendela aplikasinya sendiri — **tanpa membuka browser apa pun**, dengan semua fitur tetap berjalan lancar dan persis seperti yang dirancang.

Aplikasi ini menggantikan peran "host" `NPB NYELL.exe`: menyajikan halaman lewat server lokal `127.0.0.1` dan menyediakan seluruh **API jembatan NPB** (folder data permanen tanpa dialog izin berulang, baca/tulis file, sistem pembaruan & cadangan versi, mulai ulang, dan lainnya).

---

## Cara Pakai (hasil build siap jalan)

1. Ekstrak **seluruh isi ZIP** ke satu folder (misal `D:\Bli`):
   - `Bli.exe` — aplikasinya (**cukup satu file ini saja**, v1.88: exe MANDIRI — CRT statis, tidak butuh VCRUNTIME140.dll / VC++ Redistributable; loader WebView2 tertanam)
2. Klik dua kali `Bli.exe`.
3. Saat pertama kali dibuka, di halaman login pilih **FOLDER DATA** (folder tempat data JadwalSync disimpan — mis. folder `report\NPB TITIP` di jaringan). Pilihan ini **tersimpan permanen** — tidak ditanya lagi pada pembukaan berikutnya.
4. Selesai. Semua fitur (login, proses, ekspor Excel/CSV, SUMBER otomatis, dan lainnya) berjalan di dalam aplikasi.

> Prasyarat: Windows 10 (64-bit) yang pernah di-update — memakai **WebView2 Runtime** bawaan sistem. Bila muncul pesan "WebView2 tidak ditemukan", pasang sekali dari: https://developer.microsoft.com/microsoft-edge/webview2/
>
> Sejak v1.88 **Bli.exe MANDIRI (CRT statis)** — tidak lagi memerlukan Visual C++ Redistributable; galat *"VCRUNTIME140.dll was not found"* tidak muncul lagi di PC mana pun. (Exe v1.87 dan lebih lama di PC tanpa VC++ Redistributable: pasang `vc_redist.x64.exe` dari https://aka.ms/vs/17/release/vc_redist.x64.exe — atau cukup perbarui ke v1.88+.)

## Fitur pembaruan manual MENYELURUH

Inti permintaan: *"pembaruan menyeluruh dari index.html sampai file host/fs"* — semua tercakup:

| Jenis paket | Yang diperbarui |
| --- | --- |
| `xxx.html` | `index.html` saja (versi aplikasi web) |
| `xxx.zip` | **Semuanya**: `index.html` + seluruh aset pendukung di dalam ZIP (js/css/gambar/font/file data) + **`Bli.exe` (host/fs) itu sendiri** bila ZIP memuat file bernama `Bli.exe` |

Cara pakai: salin paket ke folder `update\` di sebelah `Bli.exe` → klik tombol **NPB NYELL** (pojok kanan atas aplikasi) → *Pasang pembaruan sekarang* → setuju mulai ulang bila diminta.

Aturan & jaminan:
- ZIP wajib memuat `index.html` (di akar atau dalam satu folder induk) dengan `npb-version` **naik** dari versi aktif.
- Jalur terlarang otomatis ditolak: `update\`, `backup\`, `config`, `error-log.txt`, `installed-files.json`, `..`, drive letter.
- `Bli.exe` pengganti wajib program Windows sah (header MZ) — diganti dengan aman lewat teknik rename (exe berjalan boleh di-rename di Windows), berlaku setelah mulai ulang.
- Sebelum memasang, kondisi lama **dicadangkan menyeluruh** ke `backup\app-<waktu>-<versi>\` (semua file terpasang + exe bila pernah diganti). Salinan paket disimpan di `backup\update-terpasang-<waktu>\`.
- **Rollback menyeluruh**: dari dialog versi, pilih cadangan mana pun → SEMUA file (termasuk host exe) dipulihkan; "Versi bawaan exe" membersihkan semua file pembaruan kembali ke versi tertanam.
- **Transaksi aman**: bila pemasangan gagal di tengah jalan, kondisi otomatis dipulihkan dari cadangan.
- Aset hasil pembaruan otomatis **tersaji sebagai file statis** (`/aset/app.js`, dll) dengan MIME benar; berkas sistem host (exe/dll/config/log) tidak pernah disajikan; rute tanpa ekstensi jatuh ke halaman utama (dukungan SPA).
- Cadangan dibatasi **3 terbaru** per jenis, otomatis (v1.75 — dulu 10; riwayat rollback lebih pendek, fitur rollback tetap utuh).

## File & folder yang muncul di sebelah Bli.exe

| Nama | Kegunaan |
| --- | --- |
| `index.html` | Versi aplikasi web yang sedang terpasang (muncul setelah pembaruan; bila tidak ada, versi tertanam di dalam exe yang dipakai) |
| `installed-files.json` | Daftar file yang dipasang pembaruan terakhir (dipakai rollback/pembersihan) |
| `update\` | Letakkan file pembaruan (`.html` atau `.zip`) di sini |
| `update\ditolak\` | File pembaruan yang ditolak (versi sama / tidak valid / jalur terlarang) — dibersihkan otomatis, 5 terbaru (v1.75) |
| `backup\` | Cadangan otomatis: `app-<waktu>-<versi>\` (menyeluruh) dan `update-terpasang-<waktu>\` (salinan paket). Dibatasi 3 terbaru per jenis otomatis (v1.75) |
| `error-log.txt` | Catatan galat/kejadian aplikasi (dipakai juga oleh halaman web) |

Pengaturan lokasi folder data tersimpan permanen di `%LOCALAPPDATA%\Bli\config.json`.

## Membandingkan dengan browser biasa

| Hal | Di browser | Di Bli |
| --- | --- | --- |
| Folder data | Harus dipilih ulang + izin ulang tiap buka | **Tersambung otomatis** |
| Dialog pilih folder | Milik browser | **Dialog Windows milik aplikasi** |
| Tombol versi & pembaruan | Tidak berfungsi | **Berfungsi penuh** (pasang menyeluruh, kembalikan versi, mulai ulang) |
| Alamat & bookmark | Perlu server/port | Sekali klik dari ikon |

---

## Membangun sendiri dari source (Windows)

Kebutuhan sekali saja:

1. **Rust** — pasang dari https://rustup.rs (pilih default: `x86_64-pc-windows-msvc`)
2. **Visual Studio Build Tools 2022** — komponen *"Desktop development with C++"* — https://visualstudio.microsoft.com/visual-cpp-build-tools/

Lalu (v1.81 — seluruh alat kini Rust, tidak ada lagi skrip batch/shell/Python):

```
cargo run --bin build-windows
```

atau manual:

```bat
cargo build --release
```

Hasilnya: `target\release\Bli.exe` — MANDIRI: build MSVC tidak memerlukan `WebView2Loader.dll` (loader tertanam statis di dalam exe) dan sejak v1.88 juga TIDAK memerlukan VCRUNTIME140.dll / Visual C++ Redistributable (CRT statis — otomatis lewat `.cargo/config.toml`).

### Membangun lewat GitHub Actions (tanpa pasang apa pun)

Repo ini sudah memuat workflow `.github/workflows/build.yml`. Setelah di-push ke GitHub, buka tab **Actions** → **Build Bli.exe** → jalankan → unduh artefak `Bli-windows-x64` (berisi `Bli.exe`). Tiap build berhasil juga mengkomit `Bli.exe` segar di akar repo sehingga unduhan manual tidak basi.

### Pembaruan otomatis dari repo GitHub (v1.74; unduhan sisi host sejak v1.96)

Setiap kali workflow Actions selesai, ia juga membuat dan mengkomit folder **`dist/`** ke dalam repo:

- `dist/VERSION.txt` — nomor versi aplikasi web (dibaca dari `npb-version` frontend di `src/frontend.rs`)
- `dist/Bli-update.zip` — paket pembaruan menyeluruh (`index.html` + `Bli.exe` + `WebView2Loader.dll` bila ada)

Keduanya ditulis CI **dalam satu komit yang sama**, sehingga nomor versi dan isi paket selalu sinkron.

Di aplikasi, klik tombol **NPB NYELL** (pojok kanan atas) → bagian **Pembaruan otomatis dari repo GitHub** → **CEK PEMBARUAN GITHUB**. Sejak **v2.9** alamat repo **dipasang oleh ADMIN sekali** lewat jendela **PENGATURAN** (menu akun) → *Sumber Pembaruan (GitHub)* — tersimpan permanen di `config.json` dan dipakai semua pengguna; operator hanya melihat link yang dipasang admin (tanpa kotak isian) dan host menolak repo lain pada cek/unduhan. Aplikasi membaca `dist/VERSION.txt` dari repo, membandingkan dengan versi aktif, lalu **host** (bukan halaman web) yang mengunduh `dist/Bli-update.zip`: host mengunci commit SHA terbaru lewat `api.github.com` (tanpa cache CDN), mengambil `VERSION.txt` + `Bli-update.zip` **dari commit yang sama**, memvalidasi versi di dalam zip, baru menulisnya ke folder `update\`, lalu memasangnya lewat mekanisme pembaruan menyeluruh yang sudah ada (cadangan + rollback + pembatas cadangan tetap berjalan). Repo harus **PUBLIC**.

Sejak **v1.98** pemeriksaan berjalan **OTOMATIS saat aplikasi dibuka** — bila alamat repo pernah disimpan, aplikasi memeriksa diam-diam (paling sering tiap 12 jam) lewat endpoint host `update/check` (SHA-pinned, tanpa mengunduh paket); ada versi baru → notif kecil **"PEMBARUAN v… TERSEDIA"** muncul di pojok kanan-bawah, klik untuk membuka jendela pembaruan. Tidak ada versi baru / jaringan gagal → tidak ada yang tampil.

Alur SHA-pinned inilah yang memperbaiki bug v1.95: dulu halaman web mengunduh `raw/HEAD/dist/Bli-update.zip` sendiri, sehingga saat `VERSION.txt` sudah baru tetapi zip masih lama (CI belum selesai / cache CDN), zip basi ditolak host dengan pesan "versi sama dengan yang sedang aktif".

> Riwayat rilis dan perubahan versi dipisahkan ke [CHANGELOG.md](CHANGELOG.md). Seluruh catatan versi sebelumnya dipertahankan.

---

## Struktur proyek

```
Bli/
├── src/
│   ├── frontend.rs       FRONTEND WEB NPB NYELL — kini konstanta Rust
│   │                     INDEX_HTML (v1.82; dulu assets/index.html).
│   │                     build.rs mengekstrak + mengompresi gzip
│   │                     saat build; ekstrak-frontend menuliskannya
│   │                     kembali menjadi file index.html bila perlu
│   ├── build.rs          ekstrak konstanta frontend -> gzip saat build
│   │                     (v1.75; sumber pindah ke Rust di v1.82)
│   ├── lib.rs            pustaka host: seluruh modul (v1.81) — dipakai
│   │                     exe, binari alat, dan uji integrasi
│   ├── main.rs            titik masuk + mode uji (Linux)
│   ├── winapp.rs          jendela + WebView2 + dialog folder (khusus Windows)
│   ├── server.rs          server HTTP lokal 127.0.0.1 (tiny_http, 6 thread)
│   │                      + penyaji file statis hasil pembaruan
│   ├── api.rs             implementasi endpoint API jembatan NPB
│   ├── state.rs           keadaan bersama + index.html bawaan (dekompresi gzip)
│   ├── update.rs          sistem pembaruan MENYELURUH (zip multi-file + ganti exe,
│   │                      cadangan, rollback, transaksi aman, pemangkasan)
│   ├── convert.rs         mesin CONVERT LINE00 native (v1.77) — parser CSV,
│   │                      pipeline 14 langkah, port 1:1 dari mesin JS
│   ├── kkso.rs            mesin KKSO native (v1.78; v1.92: 2 laporan
│   │                      LINEVIRTUAL/RESUME_VIR — LINE00 dihapus), port kkso.prg FoxPro
│   ├── dpddup.rs          mesin MONITORING ID DPD DOUBLE native (v1.78) —
│   │                      status, ID_DPD SEHARUSNYA, saran roling
│   ├── expdate.rs         mesin EXPDATE native (v1.78) — 8 laporan umur
│   │                      exp STORAGE & DISPLAY, port expdate.prg
│   ├── itb.rs             mesin ITEM TIDAK BERGERAK native (v1.90) — deteksi
│   │                      stok stagnan Stuck 28/14/7/3 Hari dari TRNH1+
│   │                      TRNH2+MASTERDC+ketplu (port item_tidak_bergerak.py)
│   ├── cache.rs           HAPUS CACHE (v1.93/v1.94, khusus admin) — buka
│   │                      folder data utama + daftar centang yang TIDAK
│   │                      boleh dihapus, sisanya dihapus bersih oleh thread
│   │                      latar dengan progres % per file; fase sampah
│   │                      aplikasi tetap cerdas (paket pembaruan lama,
│   │                      cadangan lama — terbaru tetap, log, cache
│   │                      WebView2, sisa penginstal)
│   ├── perubahan.rs       mesin PERUBAHAN FRAC/KDSB/MINOR native (v1.80) —
│   │                      tabel + hasil CSV ber-BOM + History XLSX (writer
│   │                      ZIP STORE byte-exact), port 1:1 dari mesin JS
│   ├── jsutil.rs          util semantik JS/FoxPro (Number, toFixed eksak,
│   │                      3 dialek parser CSV, parser DBF) + uji unit
│   ├── paths.rs           validasi jalur (anti path-traversal)
│   ├── timefmt.rs         format waktu tanpa dependensi
│   └── bin/               perkakas Rust (v1.81 — seluruh alat repo):
│       ├── apply-bridges.rs   terapkan jembatan native v1.78 di dalam
│       │                     src/frontend.rs (dijalankan CI, idempoten)
│       ├── ekstrak-frontend.rs tulis INDEX_HTML menjadi file index.html
│       │                     (dipakai CI untuk paket dist/Bli-update.zip)
│       ├── gen-golden.rs      generator/verifikator golden-vector mesin
│       │                     (default: verifikasi; --write: tulis ulang)
│       ├── build-windows.rs  bangun Bli.exe release (pengganti .bat)
│       └── push-ke-github.rs unggah kode sumber ke repositori GitHub
│                            (pengganti .bat, perilaku & pesan sama)
├── tests/
│   ├── common/            klien HTTP std + spawner server uji (bersama)
│   ├── api.rs             uji integrasi API (pengganti test-api.sh)
│   ├── update_flow.rs     uji alur pembaruan menyeluruh
│   │                      (pengganti test-update.sh)
│   ├── unduh_flow.rs      9 uji alur unduh GitHub sisi host (v1.96)
│   ├── cek_flow.rs        5 uji alur cek pembaruan tanpa unduh (v1.98)
│   ├── cache_flow.rs      2 uji alur HAPUS CACHE (v1.93/v1.94)
│   ├── otp_flow.rs        2 uji alur persetujuan Telegram
│   ├── deteksi_flow.rs    4 uji alur deteksi pendukung (v1.86-v1.99)
│   ├── perubahan_flow.rs  uji alur PERUBAHAN folder sumber custom (v1.89)
│   ├── itb_flow.rs        4 uji alur ITEM TIDAK BERGERAK (v1.90; 124
│   │                      pemeriksaan — port 4 skrip uji Python referensi)
│   ├── bridge_host.rs     12 uji kontrak jembatan host vs golden
│   │                      (pengganti tests/js/test-bridge.js)
│   └── fixtures/          golden-vector mesin (line00, kkso, dpddup,
│                          expdate, perubahan) — referensi beku
└── .github/workflows/     build otomatis Bli.exe + uji Linux di Actions
```

## Cara kerja singkat

1. Saat dibuka, aplikasi mengikat port **tetap** `127.0.0.1:39271` (agar asal halaman tidak berubah — localStorage/IndexedDB dan izin WebView2 tetap teringat). Bila port dipakai instansi Bli lain, jendela instansi lama difokuskan dan instansi baru menutup sendiri (satu aplikasi saja).
2. Server lokal menyajikan `index.html` di `http://127.0.0.1:39271/?npb=<port>:<token>` dan menyediakan endpoint API (token acak per-jalannya aplikasi). Sejak **v2.7** server diawasi **PENGAWAS (supervisor)**: bila thread accept berhenti karena galat socket sementara (mis. sesudah komputer tidur/bangun), port diikat ulang + pekerja baru dimulai otomatis — server tidak bisa mati permanen, aplikasi tetap terpakai berhari-hari.
3. Jendela aplikasi memuat URL tersebut dengan **WebView2** (mesin render yang tertanam di dalam aplikasi — bukan browser). Sejak **v2.7** ada **denyut jantung tiap 20 detik**: bila proses WebView2 berhenti saat lama menganggur, tampilan dipulihkan otomatis (WebView2 dibangun ulang, data pengguna aman) dan aplikasi **tidak lagi close sendiri**; kepanikan di loop jendela ditangkap, aplikasi tetap terbuka. Target memori WebView2 otomatis **LOW saat jendela idle** (RAM tetap ringan) dan **NORMAL saat dipakai lagi**. Sejak **v2.8** jalan keluar aplikasi tinggal SATU — tombol tutup asli pengguna: jendela yang hancur tak terduga dibangun ulang otomatis di dalam loop yang sama, loop yang menggantung dilepaskan oleh **watchdog** (proses WebView2 milik aplikasi dihentikan lalu tampilan dipulihkan), dan pengawas server sendiri kini anti-panik.
4. Skrip jembatan `npbNative` di dalam index.html mendeteksi parameter `npb` dan otomatis memakai API aplikasi untuk semua operasi file.

### Endpoint API yang diimplementasikan

| Endpoint | Fungsi |
| --- | --- |
| `POST /api/config`, `POST /api/release` | status/lupakan folder data utama |
| `POST /api/pick` | dialog folder Windows (`main`) / folder aplikasi langsung (`src`) |
| `POST /api/fs/stat`, `/api/fs/list` | status & daftar isi |
| `POST /api/fs/read` | baca file (+ header `X-Mtime`) |
| `PUT /api/fs/write?root=&path=` | tulis file (isi mentah) |
| `POST /api/fs/mkdir`, `/api/fs/touch`, `/api/fs/remove` | buat folder/file, hapus |
| `POST /api/update/download` | v1.96 — unduh paket pembaruan GitHub DI SISI HOST: kunci commit SHA (api.github.com), ambil VERSION.txt + Bli-update.zip dari commit yang sama, validasi versi zip sebelum menulis ke `update\Bli-update.zip` (memperbaiki zip basi dari CDN) |
| `POST /api/update/check` | v1.98 — cek versi repo DI SISI HOST tanpa mengunduh paket: SHA-pinned + cadangan raw/HEAD; `{ok, current, repoVersion, newer, via}` — dipakai cek otomatis saat aplikasi dibuka & tombol CEK PEMBARUAN GITHUB |
| `POST /api/versions`, `/api/update/apply`, `/api/rollback` | sistem versi & pembaruan menyeluruh (apply operator wajib persetujuan tombol bila aktif, v1.83–v1.87) |
| `POST /api/otp/status`, `/api/otp/config`, `/api/otp/request`, `/api/otp/test` | persetujuan Telegram ber-tombol APPROVE/REJECT untuk pembaruan (v1.83; tombol tanpa kode v1.87) |
| `POST /api/deteksi/status` | deteksi aplikasi pendukung (WebView2, Visual C++ Redistributable, Rust, Git — sesuai kebutuhan repo) — sekali jalan, hasil tersimpan di komputer; `{"paksa":true}` = cek ulang; memuat `memasang` + `pasangOtomatis` (v1.86–v1.88) |
| `POST /api/deteksi/pasang` | nyalakan pemasangan otomatis satu alat pendukung — tombol COBA PASANG LAGI (v1.87) |
| `POST /api/restart` | mulai ulang aplikasi |
| `POST /api/log` | catat ke `error-log.txt` |
| `POST /api/convert/line00` | mesin CONVERT LINE00 native (v1.77) |
| `POST /api/kkso/process`, `/api/dpddup/process`, `/api/expdate/process` | mesin native KKSO / ID DPD DOUBLE / EXPDATE (v1.78) |
| `POST /api/itb/process` | mesin native ITEM TIDAK BERGERAK (v1.90/v2.6) — deteksi stok stagnan Stuck 28/14/7/3 Hari dari TRNH1+TRNH2+MASTERDC+ketplu (struktur plu,ket — depo = nilai KET); laporan utama 12 kolom + history 41 kolom |
| `POST /api/cache/preview` | HAPUS CACHE (v1.94, khusus admin 403 AdminOnly) — pratinjau isi FOLDER DATA UTAMA yang sebelumnya dipilih (entri + jumlah file + ukuran) untuk dialog centang "TIDAK boleh dihapus" |
| `POST /api/cache/clean` | HAPUS CACHE (v1.93/v1.94, khusus admin 403 AdminOnly) — gaya baru `{keep:[nama yang TIDAK boleh dihapus], sampahAplikasi}` menjalankan pekerjaan latar: anak folder data yang tidak dilindungi dihapus bersih + sampah aplikasi (cadangan TERBARU tetap agar rollback bisa); gaya lama `{role}` tetap sinkron dengan laporan v1.93 |
| `POST /api/cache/progress` | HAPUS CACHE (v1.94, khusus admin 403 AdminOnly) — status pekerjaan latar: persentase per file, fase, item yang sedang dihapus, laporan lengkap saat selesai (dipantau notif % di frontend) |
| `GET /api/ping`, `POST /api/focus` | identifikasi & fokus instansi (tanpa token) |
| `GET /<file>` | penyaji file statis hasil pembaruan (aset dilindungi blacklist) |

Keamanan: server hanya mendengar di `127.0.0.1`, semua endpoint (kecuali ping/focus) wajib membawa token `X-NPB-Token`, semua jalur file divalidasi (tolak `..`, `:`, jalur absolut), dan file sistem host tidak disajikan ke halaman.

## Pengujian

Lima lapis uji otomatis — semuanya `cargo test`, tanpa dependensi eksternal (curl/python3/node tidak dibutuhkan lagi, v1.81):
- **112 uji unit** (`cargo test --lib`) — parsing versi, validasi jalur, cache html bawaan/kustom (v1.76), pemuatan paket ZIP (deteksi folder induk, tolak jalur terlarang/traversal, deteksi exe + validasi MZ), mesin CONVERT LINE00 native (v1.77), mesin native v1.78/v1.80 (KKSO, DPD DOUBLE, EXPDATE, PERUBAHAN + util JS/FoxPro), v1.83: OTP (terbit/verifikasi sekali-pakai, kedaluwarsa, jeda anti-spam, mask token), v1.86/v1.87: deteksi pendukung (simpanan, versi WebView2, URL penginstal resmi, aset Git, perbarui simpanan pasca-pasang) + persetujuan tombol (tekan APPROVE/REJECT, keyboard JSON, parse callback getUpdates), v1.88: pencarian `vcruntime140.dll`/`vcruntime140_1.dll` di folder, v1.89: validasi kunci root custom (`is_custom_root_key`) + pendaftaran root `custom<N>` (`register_custom_root`), v1.90: mesin ITEM TIDAK BERGERAK (`hitung_stuck`, URUTAN_STUCK kronologis, `baca_tglupd`, NaN-safe), v1.93: HAPUS CACHE (`bersihkan_di` — cadangan terbaru selamat, Local Storage/IndexedDB tidak disentuh, idempoten), v1.94: pekerjaan latar HAPUS CACHE (`mulai` — keep-list dipertahankan tanpa peduli huruf besar/kecil, progres berakhir 100%, validasi nama + tolak sibuk), v1.95: regresi bug beranda (`test_menu_utama_menyembunyikan_semua_layar_fitur` — semua layar fitur wajib disembunyikan chromeHide & dikenal switchTab), v1.96: unduhan GitHub sisi host (`normalize_repo` URL/.git/SCP/segmen jahil, `versi_teks_sah`, `bandingkan_versi` numerik per segmen, `url_host`, kestabilan nama fallback paket) — termasuk uji golden-vector byte-per-byte terhadap referensi mesin JavaScript asli (fixture beku).
- **99 uji integrasi API** (`cargo test --test api`) — seluruh kontrak endpoint terhadap perilaku yang diharapkan index.html (termasuk mesin native v1.77–v1.80: line00, perubahan, kkso, dpddup, expdate).
- **31 uji pembaruan menyeluruh** (`cargo test --test update_flow`) — paket ZIP multi-file, penyajian statis, penggantian host exe, penolakan exe palsu, rollback penuh (host exe kembali identik), pembersihan versi bawaan.
- **9 uji alur unduh GitHub sisi host** (`cargo test --test unduh_flow`, v1.96) — server GitHub TIRUAN (tiny_http di 127.0.0.1, lewat `BLI_GH_API_BASE`/`BLI_GH_RAW_BASE`): unduh sukses (kunci SHA → VERSION.txt + zip dari commit sama → validasi → `update\Bli-update.zip` → apply terpasang → versi aktif berubah), zip BASI (VERSION.txt ≠ isi zip) ditolak 400 "belum konsisten" SEBELUM menyentuh `update\`, versi tidak naik (sama/lebih lama) ditolak 400, paket lama DIGANTI + sisa `.npbtmp` dibersihkan, alamat repo jahil ditolak tanpa menyentuh jaringan, repo 404 → pesan syarat PUBLIC, zip hilang → pesan paket tidak ditemukan, JALUR CADANGAN raw/HEAD saat api.github.com menjawab 403 batas laju (paket lebih baru diterima via `@HEAD`; paket sama-dengan-aktif tetap ditolak).
- **5 uji alur cek pembaruan tanpa unduh** (`cargo test --test cek_flow`, v1.98) — server GitHub tiruan dengan konfigurasi TERUBAH-SAAT-UJI (Arc<Mutex>): versi repo lebih baru → `newer:true` via `@SHA`, versi SAMA dengan aktif (nomornya diambil dinamis dari `/api/versions`) dan versi lebih lama → `newer:false`, alamat repo jahil → 400 tanpa menyentuh jaringan, api.github.com 403 → jalur cadangan `@HEAD` + catatan, repo 404 → pesan syarat PUBLIC. Ditambah uji fungsional Node untuk logika frontend `ghFetchVer`/`ghAutoCheck`/`ghToastTampil` (fungsi asli diekstrak dari `src/frontend.rs`; 16 pemeriksaan: host dipakai bila ada, fallback raw/HEAD, senyap tanpa repo/dalam jeda 12 jam/bukan lebih baru/host gagal, notif tampil + stempel cek tercatat, klik isi membuka jendela versi, X menutup tanpa membuka).
- **12 uji jembatan host** (`cargo test --test bridge_host`) — kontrak jembatan native vs golden (hasil identik, log, replay progress, fallback 404 host-lama, penerusan error mesin).
- **6 uji alur ITEM TIDAK BERGERAK** (`cargo test --test itb_flow`, v1.90→v2.6; 154 pemeriksaan) — port lengkap 4 skrip uji Python referensi: layout 12 kolom & sumber field (masterdc/ketplu/trnh), koreksi lt-masterdc + depo + filter ptag R/r + gross acost kosong, cell stok KOSONG NaN-safe + URUTAN_STUCK kronologis (stock31 memutus run), TGLUPD dinamis (3 format + kosong) + file TRNH tunggal lengkap, MASTERDC versi DBF, normalisasi PLU ketplu (v2.5) + depo = nilai KET struktur plu,ket (v2.6: nilai KET, ket kosong → Y, PLU tidak ada → N, ketplu tanpa kolom PLU → 400).
- **2 uji alur HAPUS CACHE** (`cargo test --test cache_flow`, v1.93+v1.94; 48 pemeriksaan) — v1.93: gerbang peran (operator 403 AdminOnly tanpa menghapus apa pun), laporan 6 kategori, file sampah terhapus, cadangan TERBARU selamat (rollback tetap bisa), file inti (Bli.exe/index.html/installed-files.json) selamat, log dikosongkan, idempoten. v1.94: pratinjau folder data utama (entri + ukuran + folder dulu), gerbang admin di preview/clean/progress, nama keep jahil (`../`, `a/b`) ditolak 400, keep-list dipertahankan TANPA peduli huruf besar/kecil, sisanya dihapus bersih, folder data itu sendiri tetap ada, sampah aplikasi ikut dibersihkan (cadangan terbaru selamat), laporan 7 kategori + daftar dipertahankan, progres berakhir fase selesai/100%, panggilan gaya lama tetap sinkron.
- **2 uji alur persetujuan tombol** (`cargo test --test otp_flow`, v1.83→v1.87) — status, konfigurasi pertama bebas lalu terlindungi persetujuan, gerbang `update/apply` (403 OtpRequired/OtpPending/OtpRejected), tombol APPROVE → pemasangan operator, sekali pakai, tombol REJECT menolak, jeda anti-spam 429, ubah konfigurasi aktif lewat APPROVE, rollback tetap bebas.
- **4 uji alur deteksi pendukung** (`cargo test --test deteksi_flow`, v1.86–v1.99) — daftar 4 alat sesuai kebutuhan repo, termasuk Visual C++ Redistributable x64, tanpa Node.js + notifikasi terbentuk, simpanan deteksi.json dibuat di komputer, panggilan kedua membaca simpanan ("sekali saja"), `paksa:true` memaksa cek ulang, simpanan versi lama dideteksi ulang, endpoint `deteksi/pasang` menolak anggun di Linux (400 PasangWindowsSaja). v1.99: `uji_deteksi_notif_sekali_lintas_pembaruan` — notif sekali saja (`kurangBaru` → `deteksi/ack` → senyap), **tetap senyap setelah simulasi PEMBARUAN APLIKASI** (deteksi ulang terjadi tetapi daftar "sudah dilaporkan" dibawa), alat baru hilang → notif sekali lagi, ack id jahil ditolak tanpa sisa.
- **Verifikasi golden-vector** (`cargo run --bin gen-golden`) — 21 skenario (input, log, statistik, CSV & XLSX byte-per-byte) dibandingkan dengan fixture; dijalankan CI Linux sebelum `cargo test`.

Kode Windows tervalidasi type-check penuh terhadap target `x86_64-pc-windows-msvc` (dipakai CI) dan `x86_64-pc-windows-gnu`.

## Lisensi & aturan kepemilikan (ownership)

Aplikasi web NPB NYELL adalah milik pembuatnya. Kode host Bli dibuat untuk keperluan pengguna aplikasi tersebut.

Sejak **v2.7** (permintaan pemilik: "tolong untuk isi pada repo diberi aturan owner ship") kepemilikan repo ditulis menjadi aturan resmi:

- **`.github/CODEOWNERS`** — seluruh jalur (`*`) diwajibkan ditinjau/disetujui pemilik `@b6296475-cpu` sebelum perubahan bisa digabung; komit CI hanya menulis paket pembaruan (dist/, Bli.exe, frontend sinkron versi).
- **`LICENSE`** — seluruh isi repo (kode host Rust, frontend NPB NYELL, alur CI, paket pembaruan, dokumentasi, konfigurasi build) adalah milik pemilik repo; semua hak dilindungi (All rights reserved); tidak boleh dipakai/disalin/diubah/dibagikan pihak lain tanpa izin tertulis pemilik.

