# BLUEPRINT STATUS — Bli / PROGRAM

> **STATUS AKHIR: SELURUH 6 FASE BLUEPRINT TUNTAS di v3.17**
> (0 Baseline, 1 Security, 2 Performance, 3 Architecture/Data,
> 4 Automation, 5 Interface — lihat pelacak seksi 2; semua temuan
> audit T1-T12 tertutup dan diverifikasi produksi).

Pelaksanaan **BLI Master Technical Development Blueprint** (dokumen PDF
pemilik, baseline v2.97) — inventaris Fase 0 + pelacak status tiap item
(tata kelola seksi 8 blueprint: PLANNED → AUDITING → IN_PROGRESS →
TESTING → REVIEW → VERIFIED → COMPLETED / BLOCKED).

Perubahan dikerjakan PELAN-PELAN per ruang lingkup kecil yang bisa
diuji, sesuai permintaan pemilik: "ubah pelan-pelan saja, dibuat
semampunya dahulu lalu dilanjutkan lagi". Setiap batch = satu versi +
uji regresi penuh (21+ suite) + dokumentasi di file ini.

---

## 1. FASE 0 — BASELINE (status: COMPLETED untuk inventaris; benchmark RAM = PLANNED)

### 1a. Peta endpoint API (hasil inventaris src/api.rs + src/server.rs)

Perlindungan: semua endpoint di bawah (kecuali ping & focus) mewajibkan
header `X-NPB-Token` sesi aplikasi (server.rs route → 401 bila beda).

| Endpoint | Metode | Muatan | Batas body v2.98 | Catatan keamanan |
|---|---|---|---|---|
| /api/ping | GET | — | — | TANPA token (deteksi instansi kembar) |
| /api/focus | POST | — | ringan | TANPA token (fokus jendela instansi ke-2) |
| /api/auth/login,logout | POST | {username,password}/{session} | ringan | v2.99 BARU: terbitkan/hapus token sesi pengguna (T3; lihat 1b) |
| /api/config | POST | — | ringan | baca konfigurasi folder |
| /api/release | POST | — | ringan | lupakan folder data |
| /api/pick | POST | {purpose} | ringan | dialog folder NATIVE (bukan path bebas) |
| /api/fs/stat,list,read | POST | {root,path} | ringan | root= main/src/customN; path disanitasi; v3.00: komponen symlink/junction ditolak 403 (T5) |
| /api/fs/write | PUT | bytes | BESAR 512MB | tulis file hasil (XLSX/CSV/riwayat); v3.00: tolak symlink (T5) |
| /api/fs/mkdir,touch,remove | POST | {root,path} | ringan | remove: hanya kosong/di-cek; v3.00: tolak symlink (T5) |
| /api/log | POST | {level,msg} | ringan | log aplikasi (juga host log sendiri) |
| /api/backup/status | POST | — | ringan | v3.12: status backup host harian + uji pemulihan (baca-saja, semua pengguna) |
| /api/health | POST | — | ringan | v3.16 (Fase 5 §3.6): agregasi Health Center — baca-saja, semua pengguna (src/api/kesehatan.rs) |
| /api/diagnostic | POST | — | ringan | v3.17 (Fase 5 §3.6): ringkasan diagnostik — modul/galat/izin folder/koneksi (semua pengguna) |
| /api/diagnostic/export | POST | {session} | ringan | v3.17: laporan teks HANYA SESI ADMIN (sesi_admin_guard); rahasia disaring mekanis |
| /api/tesotomatis/run | POST | {session} | ringan | v3.18: TES SEKARANG (admin) — 9 pemeriksaan inti + laporan Telegram (src/tes_otomatis.rs) |
| /api/versions | POST | — | ringan | versi aktif/bawaan/backup |
| /api/update/apply | POST | {session?} | ringan | v2.99: bypass OTP hanya sesi ADMIN (T3); tanpa sesi = jalur operator (OTP) |
| /api/update/download | POST | {repo} | ringan | host mengunci SHA; repo tersimpan admin menang |
| /api/update/check | POST | {repo} | ringan | idem |
| /api/update/repo | POST | — | ringan | baca link tersimpan (semua pengguna) |
| /api/update/repo-set | POST | {repo,session} | ringan | v2.99: KHUSUS SESI ADMIN backend (T3) |
| /api/otp/status,config,request,test,test-keputusan | POST | kecil | ringan | config/test: sesi admin v2.99 (T3); status/request/keputusan bebas; TTL+jeda ada |
| /api/deteksi/status,ack,pasang | POST | {id,paksa} | ringan | pasang: Windows saja |
| /api/cache/preview,clean,progress | POST | {session} | ringan | v2.99: sesi admin (T3); pekerjaan latar |
| /api/rollback | POST | {name} | ringan | SENGAJA tanpa sesi (T11) — jalur pemulihan darurat |
| /api/restart | POST | — | ringan | hidupkan ulang aplikasi |
| /api/convert/line00,perubahan | POST | file teks/base64 | BESAR 512MB | mesin native; progres di log |
| /api/kkso/process, /api/dpddup/process, /api/expdate/process, /api/itb/process | POST | CSV/DBF b64 | BESAR 512MB | idem |
| GET / + statis lain | GET | — | — | hanya aset pembaruan; berkas sistem host diblokir (server.rs) |

### 1b. Alur autentikasi saat ini (peta blueprint: "dari UI sampai backend")

1. Halaman login (frontend, npbGate) — v3.8 (T12): sandi DIVEGASIKAN
   SEPENUHNYA KE POST /api/auth/login (frontend tidak lagi memverifikasi
   sendiri; jawaban backend {session, role, user, nama} jadi sumber
   kebenaran). Backend memverifikasi dengan PENYIMPANAN AKUN YANG SAMA
   (akun\pengguna.json di FOLDER DATA, sumber otoritatif v1.66, dengan
   batu nisan del; cadangan data\pengguna.json; akun tertanam npb):
   v3.01 (T6) jalur utama Argon2id lewat rekaman bayangan
   (akun\sesi-sandi.json, diturunkan otomatis dari login sah pertama;
   kolom fp = sidik jari hash lawas sehingga rotasi sandi menurunkan
   ulang rekaman sendirinya) dan jalur lawas rantai sha256 3000 putaran
   sebagai kompatibilitas + pemicu migrasi.
2. v3.8 (T12): sesudah migrasi Argon2id selesai, backend MENGHAPUS
   kolom s/h lawas dari pengguna.json — hash sha256 (permukaan
   brute-force offline) tidak lagi tersimpan untuk pengguna yang sudah
   migrasi. Ganti sandi / tambah pengguna menulis hash baru; login
   berikutnya bermigrasi ulang otomatis. Dialog GANTI SANDI memverifikasi
   "sandi saat ini" lewat backend; akun tertanam npb tidak bisa dihapus
   hashnya (konstanta exe — sandi bawaan memang pengetahuan publik).
3. Sesi backend: token sesi acak 32-hex (getrandom fail-closed),
   HashMap di memori, TTL 12 jam, rate limit 5 gagal → kunci 30 detik.
   Token dipegang window.__npbSesiBackend dan disuntik pj() ke setiap
   request sebagai field "session".
4. Endpoint sensitif (update/repo-set, otp/config, otp/test,
   cache/preview/clean/progress) menerima SESI ADMIN saja
   (sesi_admin_guard); update/apply membaca sesi untuk bypass OTP
   admin; rollback butuh sesi sah peran apa pun (T11) + jalur darurat
   CLI. Field "role" pada JSON TIDAK dipercaya (T3 SELESAI).
5. Header X-NPB-Token (token aplikasi) tetap wajib untuk semua
   endpoint (lapisan 1); sesi backend adalah lapisan per-PENGGUNA.
6. TRADE-OFF T12 tercatat: pasca-migrasi, sesi-sandi.json adalah
   SATU-SATU kredensial — hilang/rusak = RESET SANDI (tombol admin
   menulis hash baru → migrasi berjalan ulang; atau akun bawaan npb).
   Kedua file (pengguna.json + sesi-sandi.json) hidup bersama di
   FOLDER DATA\akun\ sehingga ikut tersalin bersama.

Uji khusus: tests/auth_flow.rs (login/role palsu ditolak/operator
ditolak/logout/rate limit + migrasi Argon2id & penghapusan s/h) +
harness login sesi di tests/common + unit src/auth.rs (6 uji termasuk
blanking, race, pemulihan reset).

### 1c. Format data (inventaris)

- config.json (host): folder, otp_chat_id, gh_repo; otp_bot_token
  v3.00 terproteksi DPAPI ("dpapi:"+hex; polos lawas tetap diterima);
  v3.13 bercap versiSkema=1 & dimigrasi tervalidasi lewat lapisan
  penyimpanan (src/store.rs; cadangan pra-migrasi config.json.pra-migrasi).
- akun\sesi-sandi.json (v3.01, T6; v3.13 bercap versiSkema=1):
  rekaman bayangan sandi Argon2id milik backend
  {versiSkema, users:[{u,s(garam),fp(sidik jari h lawas),h}]},
  diturunkan otomatis saat login sah.
- deteksi.json (host): hasil deteksi pendukung + dilaporkan + coba.
- IndexedDB frontend (DB v10, skema eksplisit v3.15): store
  schedule/pbro/monitoring/itb (riwayat hasil per tanggal "date:<tgl>"
  — timpa, tanpa duplikat), settings, sumber (9 slot file + bytes,
  kunci slot), sumberlog, + meta v3.15 (penanda versi skema di dalam
  database, ditulis atomik saat upgrade). Migrasi eksplisit: peta
  DB_MIGRASI per versi (9: itb; 10: meta) + jaring pengaman store inti
  pra-v3.15 + riwayat versi di komentar DB_VERSION; dijaga uji statis
  tests/frontend_skema.rs.
- Folder data: Hasil_Proses\<MODUL>\<tanggal>.json; Data_Diproses\...;
  BACKUP\ (per-nama-file + TRNH-BULANAN per bulan); riwayat_backup.csv;
  laporan\, cetak\, output\ (CSV/XLSX hasil).
- Paket pembaruan: dist/VERSION.txt + dist/Bli-update.zip
  (index.html + Bli.exe); manifest pemasangan installed-files.json.
- Golden fixture: tests/fixtures/golden-*.json (mesin Rust == JS).
- BACKUP\HOST\<tanggal>\ (v3.12, §3.5): cadangan harian file
  penting host (config.json, deteksi.json, akun\pengguna.json,
  akun\sesi-sandi.json, data\pengguna.json) + manifest.json
  berisi SHA-256 tiap file; retensi 30 terbaru; src/backup.rs.

### 1d. Temuan audit cepat Fase 0 → ditindaklanjuti

| ID | Temuan | Status |
|---|---|---|
| T1 | 2 fallback RNG deterministik (waktu^PID) bila getrandom gagal: state::new_token, otp::generate_id | COMPLETED v2.98 — fail closed (fallback dihapus; proses berhenti bila OS-RNG gagal) |
| T2 | Batas body GLOBAL 512MB untuk semua endpoint (isi liar dibaca penuh ke RAM) | COMPLETED v2.98 — batas per endpoint: ringan 64MB (default), pemrosesan file 512MB; env BLI_BODY_LIMIT_RINGAN untuk uji |
| T3 | Peran dikirim frontend & dipercaya backend (update/apply, repo-set, otp/config, cache/*) | COMPLETED v2.99 — sesi backend (src/auth.rs): /api/auth/login verifikasi kredensial di BACKEND (akun yang sama + hash yang sama dengan frontend), token 32-hex getrandom, TTL 12j, rate limit 5→30s; guard sesi_admin_guard pada repo-set, otp/config, otp/test, cache/*; update/apply: bypass OTP dari sesi; role JSON diabaikan; uji auth_flow.rs (role palsu → 403) |
| T4 | Validasi Host/Origin belum ada | COMPLETED v2.98 — guard Origin: non-loopback (situs luar/file://) ditolak 403 sebelum token; tanpa Origin tetap lolos + tetap butuh token |
| T5 | Path traversal: sanitize_rel_path ada; symlink/junction belum diperiksa eksplisit | COMPLETED v3.00 — paths::tolak_symlink: jalur dijalankan komponen demi komponen dengan symlink_metadata (tanpa mengikuti tautan); komponen symlink/junction → 403 SecurityError. Dipasang di base_and_rel → semua fs/stat,list,read,write,mkdir,touch,remove. Ditolak SEMUA tautan (bukan hanya yang keluar root): perbandingan canonicalize-prefix rapuh di drive jaringan + TOCTOU; aplikasi tidak pernah membuat symlink di folder data secara sah (cache.rs melepas tautan tanpa mengikuti). Uji: security_flow uji_tolak_symlink_dalam_root (read/stat/list/write menimpa/write dalam folder/mkdir/remove → 403 & isi luar tak tersentuh; file asli tetap jalan) |
| T6 | Sandi: hash SHA-256 berulang di frontend | COMPLETED v3.01 (jalur backend) — sesi kini diverifikasi dengan Argon2id memory-hard (19 MiB, 2 putaran, 1 jalur — opsi kedua RFC 9106) lewat rekaman bayangan akun\sesi-sandi.json: diturunkan otomatis saat login sah pertama; tahan rotasi sandi frontend lewat sidik jari fp (fp beda → verifikasi lawas → turun ulang); file hilang/rusak TIDAK pernah memutus login (jalur rantai sha256 lawas tetap sah); uji unit migrasi+rotasi+kehilangan + integrasi API. Hash lawas di pengguna.json sengaja tidak dihapus — frontend masih memverifikasi sendiri (lanjutan = T12) |
| T7 | Token Telegram (otp_bot_token) tersimpan polos di config.json | COMPLETED v3.00 — src/rahasia.rs: nilai diproteksi DPAPI Windows (CryptProtectData, cakupan pengguna, UI-forbidden; format "dpapi:"+hex) SAAT DISIMPAN; di memori tetap polos. config lawas polos tetap diterima (sunting manual saat tertutup tetap bisa) & terenkripsi otomatis pada simpan berikutnya; blob dari mesin/akun lain → kosong (fail closed); gagal proteksi → simpan polos agar fitur tidak putus. non-Windows = identitas (dev/uji). Log tetap hanya versi termasking (mask_token). Compile Windows diverifikasi silang (x86_64-pc-windows-msvc, windows-sys 0.59 feature Win32_Security_Cryptography) |
| T8 | Updater: SHA-pinned + validasi versi ada; checksum paket belum ditandatangani | COMPLETED v3.11 — dist/MANIFEST.json BERTANDA TANGAN: workflow Rilis (alat bin/tanda-manifest, langkah "Tandatangani MANIFEST.json") menulis manifest {versi, SHA-256 tiap file dist/, commit} + tanda tangan HMAC-SHA256 (kunci ditanam aplikasi — src/manifest.rs; rotasi kunci didukung lewat KUNCI_LAMA transisi). Unduhan pembaruan memungut manifest dari commit yang sama dgn paket: tanda diverifikasi + SHA-256 paket dicocokkan + versi manifest==versi zip; paket >= 3.11 TANPA manifest sah DITOLAK, paket pra-3.11 tetap sah (kompatibilitas satu langkah). DUA lapis galat: manifest ADA tapi tanda palsu = tolak keras; manifest sah + zip diganti = SHA tak cocok = tolak. BATAS dicatat jujur: pihak yang BISA menulis repo bisa membaca kunci — tanda tangan ini menutup pemalsuan oleh pihak TANPA akses tulis (CDN/MITM/mirror); jalur naik kelas ke tanda asimetrik (Ed25519, kunci privat di luar repo) dicatat kandidat berikutnya. TERVERIFIKASI DI PRODUKSI (tag v3.11): dist/ memuat MANIFEST.json {3.11, SHA 2 file, commit 5ef7748} bertanda sah; verifikasi independen ujung-ke-ujung atas file terunduh: SHA VERSION.txt & Bli-update.zip cocok + HMAC sahih. Uji: unit manifest (putar tanda, kanon, vektor sha256, berkas) + unduh_flow 4 uji T8 (tanpa manifest ditolak; zip diganti SHA tak cocok ditolak; tanda palsu ditolak; pra-3.11 tanpa manifest sah) + mock uji unduh/link menyajikan manifest bertanda sah |
| T9 | Benchmark performa (CSV/RAM/peak RSS) belum ada angka dasar tertulis | COMPLETED v3.2 — bin bench-dasar: dataset uji TETAP (LCG berbenih, tanpa tanggal berjalan), arsitektur induk/anak (tiap fitur di proses sendiri supaya VmHWM murni per fitur), 6 fitur mesin (line00, kkso, dpddup, expdate, perubahan, itb); uji tests/benchmark.rs menjaga bin jalan di CI tanpa asersi waktu; angka acuan di tabel 1e |
| T10 | CI: build.yml memakai konten: write + push otomatis komit dist | COMPLETED v3.10 — workflow dipecah DUA dengan izin minimum & pin SHA: `uji.yml` (semua push/PR — SELURUH uji Linux; permissions contents: read TANPA menulis repo) dan `rilis.yml` (HANYA tag v* / manual — job uji read-only sebagai GATE, lalu job build-windows satu-satunya yang memegang contents: write untuk pemasangan dist/; `needs:` memastikan dist hanya dipasang bila uji lulus). GitHub Actions dipatok ke COMMIT SHA (checkout 11d5960, rust-toolchain d915a31, rust-cache e9d7b9f, upload-artifact ea165f8 — tag bergerak tidak dipercaya). Push otomatis `git add -A` diganti PATH DIBATASI (dist Bli.exe Cargo.lock src patches-v29) — skrip pemasangan tidak menyentuh path lain. Dokumentasi rilis (tag vX.Y.Z) di README. Pola bahaya lama tertutup: komit/dependensi yang disusupi di jalur uji tidak lagi bisa menulis repo. TERVERIFIKASI DI PRODUKSI (tag v3.10): push biasa hanya menjalankan Uji (read-only, TANPA dist otomatis); tag v3.10 menjalankan Rilis = gate uji-linux lulus -> build-windows (contents:write) -> dist v3.10 terpasang (VERSION.txt=3.10). Dua kecil diperbaiki saat verifikasi: action rust-toolchain dipin SHA TANPA default -> input toolchain:stable eksplisit; checkout pada tag = DETACHED HEAD -> push origin HEAD:main eksplisit |
| T11 | /api/rollback tetap tanpa guard sesi (audit v2.99): siapa pun dengan token aplikasi bisa memutar balik versi | COMPLETED v3.3 — sesi_sah_guard (api.rs): rollback kini butuh SESI SAH peran APA PUN (admin ATAU operator — keduanya sah: pemulihan versi tidak boleh tergantung admin saja; role JSON tetap tidak dipercaya). JALUR DARURAT tanpa sesi tetap ada: CLI `Bli.exe --rollback <nama>` (winapp.rs, dijalankan SEBELUM jendela dibuka, hasil di kotak pesan + log) — tetap hidup bila login/akun sendiri bermasalah; terdokumentasi di CARA-KERJA-FITUR.txt. Uji: otp_flow R1–R4 (tanpa sesi 403 / operator OK / admin OK / sesi palsu 403), api.rs 15–16 pakai sesi operator, update_flow F–G idem, api.rs nama-jahat: 403 gerbang dulu lalu 400 (dengan sesi) |
| T12 | (turunan T6, audit v3.01) Frontend masih memverifikasi sandi sendiri dengan rantai sha256 dan hash lawas tetap tersimpan di akun\pengguna.json — offline brute-force hash lawas masih mungkin | COMPLETED v3.8 — login frontend SEPENUHNYA didelegasikan ke /api/auth/login (verifikasi sha256 lokal dihapus dari doLogin & dialog ganti sandi; jawaban backend {session,role,user,nama} jadi sumber kebenaran); backend lalu MENGHAPUS kolom s/h lawas dari pengguna.json sesudah migrasi Argon2id selesai (jalur Argon2id fp-cocok ATAU jalur lawas + penurunan rekaman sukses — pengaman race: hash di file dibaca ulang & hanya dihapus bila masih sama dengan yang diverifikasi). Rotasi sandi/tambah pengguna menulis hash baru → login berikutnya bermigrasi ulang otomatis (konvergen). TRADE-OFF tercatat: sesudah migrasi, sesi-sandi.json adalah SATU-SATU kredensial — hilang = reset sandi (tombol admin / akun bawaan npb yang hashnya tak terhapus karena konstanta exe). Uji: auth_flow D (s/h kosong di file akun pasca-login; operator belum-login tak tersapu), unit auth (migrasi+rotasi+blanking, alur tanpa-hash-lawas, race, pemulihan lewat reset) |

### 1e. Benchmark dasar (status: COMPLETED v3.2 — pintu masuk Fase 2)

Alat: `cargo run --bin bench-dasar` (mode penuh) / `--kecil` (uji CI).
Dataset uji TETAP — dibangkitkan LCG berbenih (30.000 baris/fitur,
ITB 10.000; PRDCD berputar 50 ribu — realistis mengulang PLU), tanpa
ketergantungan tanggal berjalan (tanggal proses dikunci), sehingga
angka ANTAR VERSI bisa dibandingkan. Tiap fitur dijalankan di PROSES
TERPISAH (induk memanggil anak `--anak <fitur>`) supaya peak RSS
(VmHWM) murni milik fitur itu. Profil DEV (opt-level 1 — sama dengan
profil uji CI); angka absolut lebih besar dari rilis, perbandingan
antar versi tetap bermakna. Tidak ada asersi waktu (benchmark
mengukur, bukan menggagalkan build).

Angka acuan (sandbox Linux x86_64, profil DEV, 2026-12-29 — angka
lokal vs runner CI akan beda; catat lingkungan saat membandingkan):

| Fitur | Baris data | Waktu proses (ms) | Peak RSS VmHWM (KB) | Hasil (byte) |
|---|---|---|---|---|
| line00 | 30.000 | **253,6 (v3.7)** | **94.736 (v3.7)** | 4.346.509 |
| kkso | 30.000 | **260,0 (v3.6)** | **49.217 (v3.6)** | 8.881.861 |
| dpddup | 30.000 | **366,4 (v3.5)** | **48.424 (v3.5)** | 7.909.667 |
| expdate | 30.000 | **588,7 (v3.6)** | **185.879 (v3.6)** | 4.836.758 |
| perubahan | 30.000 | 650,2 | 32.844 | 30.006* |
| itb | 10.000 | **191,3 (v3.4)** | **36.690 (v3.4)** | 1.095.913 |

*perubahan: hasil = jumlah baris terproses (bukan byte keluaran).

Angka `itb` versi v3.2 (sebelum optimalisasi Fase 2): 1.974,9 ms /
553.876 KB / 1.095.913 byte — sesudah optimalisasi v3.4 (streaming
kolom-terpakai, dataset & profil sama): **191,3 ms / 36.690 KB /
1.095.913 byte** — 10x lebih cepat, puncak RSS turun 93%, byte
keluaran IDENTIK (regresi nol; dijaga uji ekuivalensi TRNH-DBF
baru + fixture golden). Definisi benchmark tidak berubah (dataset
dan parameter sama), baris lain tidak disentuh sehingga tetap
banding-antar-versi.

Angka `dpddup` versi v3.2/v3.4: 723–791 ms / ~273.720 KB —
sesudah v3.5 (Fase 2 batch-2): **366,4 ms / 48.424 KB /
7.909.667 byte** — 2x lebih cepat, puncak RSS turun 82%, panjang
keluaran IDENTIK. TEMUAN KUNCI v3.5: penjahat RAM bukan pembacaan
file (streaming v3.5 mengecilkan fase baca ke 41 MB) melainkan
POHON serde_json::Value hasil `to_value()` di jalur balasan API —
terukur 234 MB pohon utk keluaran 7,9 MB @30 ribu baris (instrumentasi
per-fase: dd_process 41 MB -> to_value 275 MB). v3.5 mengganti jalur
itu: serialisasi LANGSUNG dari struct (Serialize) ke bytes JSON —
pohon tidak pernah dibangun; isi JSON setara (dijaga uji kesetaraan
baru + golden-vector). Pola sama kemungkinan besar berlaku pada
kkso (216 MB) & expdate (220 MB) — kandidat batch berikutnya.

Angka `line00` versi v3.2–v3.6: ~365–372 ms / ~142.016 KB — sesudah
v3.7 (Fase 2 batch-4): **253,6 ms / 94.736 KB / 4.346.509 byte** —
1,5x lebih cepat, puncak RSS turun ±33%, isi file keluaran & log
IDENTIK (golden-vector byte-per-byte + log identik). Perubahan:
Minor/hrgbeli/ketplu/pluline00 dibaca STREAMING (read_csv_stream /
CsvDictIter / CsvRowIter — kamus dibangun langsung dari baris yang
lewat; read_csv_auto lawas mematerialisasi HashMap PER BARIS per
file: terukur 76 MB hanya untuk tiga pembacaan awal); Lpp disimpan
sebagai matriks ringan Vec<Vec<String>> (jumlah barisnya dibutuhkan
log step 2 & label step 9 sebelum join — matriks ~4x lebih hemat
dari peta per baris); helper baru find_col_idx (semantik find_col,
versi indeks — duplikat kolom tetap TERAKHIR menang). Sisa 95 MB =
ukuran data itu sendiri (input 4 file + prodmast/prdDD + 4 file
keluaran ×2 salinan selama perakitan).

Angka `kkso` versi v3.2–v3.5: ~701–713 ms / ~216.016 KB — sesudah
v3.6 (Fase 2 batch-3): **260,0 ms / 49.217 KB / 8.881.861 byte** —
hampir 3x lebih cepat, puncak RSS turun ±77%, isi keluaran IDENTIK.
Perubahan: (a) semua file masukan dibaca STREAMING (KksoDictIter —
peta BTreeMap per baris tidak pernah dibangun; semantik kolom/sel
identik, duplikat kolom tetap nilai-terakhir), (b) serialisasi
LANGSUNG dari struct (reports sebagai objek; So2Row derive
UPPERCASE), (c) pohon JSON permintaan di-DROP sebelum mesin jalan.

Angka `expdate` versi v3.2–v3.5: ~677–723 ms / ~219.712 KB —
sesudah v3.6: **588,7 ms / 185.879 KB / 4.836.758 byte** — waktu
turun ±13%, RSS turun ±16% (−34 MB terutama dari drop pohon
permintaan; terukur eksperimen: 223 MB -> 186 MB), isi keluaran
IDENTIK. Perubahan: sel laporan jadi teks final (semua sel memang
selalu keluar sebagai JSON string di versi lawas — pembulatan/
fmt sudah diterapkan), serialisasi langsung, drop pohon permintaan.
SISA puncak 186 MB adalah ukuran data itu sendiri (30 ribu baris
stok × 24 kolom + salinan FIFO + 8 laporan) — bukan pemborosan
format; penggalian lebih dalam (streaming parse_csv_exp) imbal
hasilnya mengecil — dicatat sebagai kandidat bila mau.

Pengamatan awal untuk Fase 2 (Performance):
- ~~ITB jauh paling berat: ~2 detik & 554 MB peak untuk 10 ribu
  produk~~ — SELESAI di v3.4 (Fase 2 batch-1): baca TRNH/MASTERDC/
  ketplu kini streaming hanya kolom terpakai; lihat tabel di atas.
- ~~dpddup paling besar RAM-nya (274 MB)~~ — SELESAI di v3.5
  (Fase 2 batch-2): streaming input + serialisasi langsung; akar
  masalah pohon Value di balasan API (lihat catatan dpddup di atas).
- ~~kkso & expdate (216/220 MB — pola pohon-Value sama)~~ —
  SELESAI di v3.6 (Fase 2 batch-3): kkso streaming+serialisasi
  langsung (49 MB); expdate sel-teks+serialisasi langsung+drop
  pohon (186 MB, sisa = ukuran data hasil itu sendiri).
- ~~line00 (142 MB — terakhir >100 MB)~~ — SELESAI di v3.7
  (Fase 2 batch-4): streaming kamus-langsung + matriks Lpp ringan
  (95 MB; sisa = ukuran data itu sendiri).
- Semua mesin CSV besar di tabel 1e kini sudah dioptimalkan;
  yang tersisa tanpa angka baru hanya perubahan (33 MB — kecil).
- Bila menambah baris dataset/parameter benchmark, angka acuan tabel
  ini WAJIB dicatat ulang (definisi benchmark berubah).

---

## 2. Pelacak fase (ringkas)

| Fase | Fokus | Status | Versi |
|---|---|---|---|
| 0 — Baseline | Inventaris endpoint/autentikasi/data/temuan/benchmark | COMPLETED (dokumen ini + benchmark 1e) | v2.98, v3.2 |
| 1 — Security | Guard Origin, batas body, RNG fail-closed, sesi backend Argon2id, tolak symlink, DPAPI rahasia, gerbang rollback, delegasi login + hapus hash lawas | **COMPLETED SELURUHNYA (T1–T7, T11, T12)** | v2.98–v3.01, v3.3, v3.8 |
| 2 — Performance | CSV, RAM, konkurensi, cache, UI | IN_PROGRESS — batch-1 ITB (v3.4), batch-2 DPD (v3.5), batch-3 KKSO+EXPDATE (v3.6), batch-4 LINE00 (v3.7) mesin CSV selesai; batch-5 ANTREAN KERJA BERAT (v3.9, §3.2 job queue) selesai; sisa: profil rilis / cache-evaluasi / worker frontend (non-inti) | v3.4–v3.7, v3.9 |
| 3 — Architecture/Data | Modularisasi, repository layer, migrasi | IN_PROGRESS — batch-1 v3.13 lapisan penyimpanan host; batch-2 v3.14 modularisasi api.rs; batch-3 v3.15 skema IndexedDB eksplisit + audit impor-ulang; sisa non-inti: audit import pipeline lain bila ada kebutuhan | v3.13–v3.15 |
| 4 — Automation | Updater tanda tangan, backup terjadwal/retensi, CI least-privilege | COMPLETED SELURUHNYA (T10 v3.10; T8 v3.11 — audit T1-T12 tertutup; backup terjadwal §3.5 v3.12) | v3.10–v3.12 |
| 5 — Interface | Health Center, Diagnostic Center | **COMPLETED (SELURUHNYA)** — batch-1 v3.16 Health Center; batch-2 v3.17 Diagnostic Center (statistik modul via ukur_modul, galat log terbaru, tes izin folder, koneksi, ekspor admin + saring rahasia mekanis) | v3.16, v3.17 |

Uji regresi khusus keamanan: tests/security_flow.rs (4 uji negatif:
origin guard, batas per endpoint, sanity RNG, tolak symlink) +
tests/auth_flow.rs (3 uji: sesi backend & role palsu ditolak, rate
limit login, migrasi argon2id transparan) + unit src/rahasia.rs
(3 uji DPAPI putar/legacy/asing) + unit src/auth.rs (2 uji argon2id:
putar murni, migrasi+rotasi+kehilangan file) + tests/benchmark.rs
(1 uji: bench-dasar lari penuh semua fitur di CI, mode --kecil) +
tests/backup_flow.rs (3 uji: backup harian otomatis + manifest
SHA-256, retensi, integritas & bangun ulang) + unit src/backup.rs
(3 uji: nama-tanggal, pilih-retensi, verifikasi dir) + unit
src/store.rs (6 uji: tulis atomik, migrasi sukses/gagal/sudah-
terkini, langkah token dpapi, muat config lawas) +
tests/store_flow.rs (1 uji: migrasi skema ujung-ke-ujung di server
nyata + tanpa migrasi ulang + cap sesi-sandi) + tests/frontend_skema.rs
(3 uji statis: skema IndexedDB eksplisit — DB_VERSION/DB_STORES/peta
migrasi/validasi/meta atomik; store MODULES konsisten DB_STORES;
audit impor-ulang tanpa duplikasi — riwayat "date:", Hasil_Proses per
tanggal create:true, Data_Diproses per nama, manifest per kunci slot,
backup uniqueName = riwayat disengaja).
tests/health_flow.rs (1 uji: balasan health lengkap + penghitung
total naik + gagal naik tepat 1 untuk 500 nyata (403 tak dihitung) +
aktif terukur tidak menumpuk) + unit src/api/kesehatan.rs (3 uji:
parser VmRSS, parser CPU ticks (comm berkurung), pembaca platform
tak panik) + tests/diag_flow.rs (1 uji: ringkasan lengkap; statistik
modul tercatat via proses dpddup NYATA 2x; ekspor 403 tanpa sesi /
403 operator / 200 admin + Content-Disposition; saringan: token
32-heks + token Telegram ditanam di log TIDAK muncul di laporan,
penanda saringan muncul, teks baris tetap terbaca) + unit
src/api/diagnostik.rs (3 uji: saring heks/token, saring field JSON,
parser baris log).
Semua 36 suite (250 uji) wajib hijau sebelum rilis tiap batch.
Uji audit input-jahat permanen: tests/audit_flow.rs (v3.17.1 — 25
probe: JSON rusak/null/array, tipe salah, NUL byte di path, nama file
300 karakter, username 5000 karakter, body 100KB di endpoint ringan,
endpoint tak dikenal — semuanya wajib dijawab rapi 200/4xx, bukan
500 "Kesalahan internal"; asal: audit menyeluruh menemukan NUL di
path fs/read dijawab 500 — diperbaiki di gerbang sanitize_rel_path).

## 3. Rencana batch berikutnya (urut, satu batch per rilis)

1. ~~Fase 1 inti-1: SESI BACKEND (T3)~~ — SELESAI di v2.99.
2. ~~Fase 1 inti-2: T5 tolak symlink/junction + T7 DPAPI rahasia~~ —
   SELESAI di v3.00.
3. ~~Fase 1 inti-3: T6 sandi Argon2id + migrasi~~ — SELESAI di v3.01
   (rekaman bayangan; sisa frontend dicatat di T12).
4. ~~Fase 0 lanjutan: T9 benchmark dasar~~ — SELESAI di v3.2
   (tabel angka acuan di 1e).
5. ~~(audit v2.99) T11: gerbang sesi untuk rollback~~ — SELESAI di
   v3.3 (sesi peran apa pun + jalur darurat CLI --rollback).
6. ~~Fase 2 Performance batch-1: ITB (paling berat: ~2 dtk & 554 MB
   @10 ribu produk, lihat 1e)~~ — SELESAI di v3.4 (streaming kolom
   terpakai; 191 ms / 36 MB; byte keluaran identik; uji ekuivalensi
   TRNH-DBF baru).
7. ~~Fase 2 lanjutan: dpddup (274 MB peak — terbesar sesudah ITB)~~ —
   SELESAI di v3.5 (Fase 2 batch-2): input streaming + serialisasi
   langsung tanpa pohon Value; akar masalah = pohon serde_json::Value
   234 MB di jalur balasan API (lihat 1e) — temuan yang memandu batch
   kkso/expdate berikutnya.
8. ~~Fase 2 lanjutan: kkso & expdate (pola pohon-Value sama; kkso
   membangun BTreeMap per baris via csv_dict_kkso)~~ — SELESAI di
   v3.6 (Fase 2 batch-3): kkso streaming+serialisasi langsung (216 MB ->
   49 MB); expdate sel-teks+drop pohon permintaan (220 MB -> 186 MB);
   KksoDictIter streaming bersama + drop pohon JSON permintaan di
   KEEMPAT handler fitur (kkso/expdate/dpddup/itb) — pola produksi
   kini tercermin di benchmark.
9. ~~Fase 2 lanjutan: line00 (142 MB — terakhir >100 MB)~~ — SELESAI
   di v3.7 (Fase 2 batch-4): streaming kamus-langsung untuk Minor/
   hrgbeli/ketplu/pluline00 + matriks Lpp ringan (95 MB) — seluruh
   mesin CSV di tabel 1e kini streaming.
10. ~~T12: delegasi login frontend + penghapusan hash lawas (sisa
    terakhir Fase 1)~~ — SELESAI di v3.8: FASE 1 SECURITY KINI
    TERTUTUP SELURUHNYA (T1–T12).
11. ~~Fase 2 §3.2 job queue: batasi pekerjaan berat serentak~~ —
    SELESAI di v3.9 (Fase 2 batch-5): kolam kerja berat berbatas
    (src/jobq.rs) — permintaan berat (klasifikasi batas 512 MB) tidak
    lagi diproses pekerja HTTP: dibaca+ diproses + dibalas di kolam
    default-2-thread (env BLI_JOBQ_MAKS, dipatuhi 1..=6), FIFO;
    pekerja HTTP selalu bebas melayani permintaan ringan (UI responsif);
    paling banyak `maks` isi+mesin berat hidup bersamaan (puncak RAM
    terbatas; statistik terukur di /api/versions jobQueue). Uji: unit
    jobq (batas konkurensi terukur 8 tugas di kolam-2: maks teramati
    ≤2, semua tuntas; kolam-1 serial) + integrasi jobq_flow (3 berat
    serentak di server BLI_JOBQ_MAKS=1: jobQueue.aktif tak pernah >1,
    hasil 3x identik, ping tetap terlayani; default = 2 terukur).
    Bonus: harness uji kini mengurai Transfer-Encoding chunked (respons
    multi-MB dari tiny_http sebelumnya tak terbaca uji).
12. ~~Fase 4 T10: CI least-privilege~~ — SELESAI di v3.10 (workflow
    dipecah uji/rilis + pin SHA + gate uji + path dibatasi; lihat 1d).
13. ~~Fase 4 T8: manifest tepercaya/tanda tangan paket pembaruan~~ —
    SELESAI di v3.11 (lihat 1d T8; SELURUH temuan audit T1-T12 kini
    TERTUTUP).
14. ~~Fase 4 §3.5: backup terjadwal/retensi (sisa Fase 4)~~ — SELESAI
    di v3.12 (src/backup.rs: backup harian otomatis saat aplikasi
    menyala + manifest SHA-256 + retensi 30 + uji pemulihan tiga
    titik: saat dibuat / tiap menyala / /api/backup/status; panel
    SUMBER frontend + tests/backup_flow.rs).
15. ~~Fase 3 batch-1: lapisan penyimpanan host (repository layer) +
    versi skema eksplisit + migrasi tervalidasi~~ — SELESAI di v3.13
    (src/store.rs; migrasi nyata pertama: config v0→v1 token bot
    polos → DPAPI saat istirahat; installed-files.json kini atomik).
16. ~~Fase 3 batch-2: modularisasi api.rs~~ — SELESAI di v3.14:
    src/api.rs (1993 baris) dipecah jadi src/api/mod.rs (router +
    helper bersama + Reply/ApiError guards, 468 baris) + 7 modul
    keluarga src/api/{sesi,berkas,pembaruan,otp,cache,deteksi,mesin}.rs
    (pindah apa adanya, fungsi jadi pub(super); tanpa perubahan
    perilaku — 29 suite / 213 uji tetap hijau). Patcher arsip
    disesuaikan: terapkan-v29 kini memahami src/api.rs yang dipecah
    (kandidat modul keluarga; checkout pra-v3.14 tetap memakai jalur
    tunggal) dan bin terapkan-v29 disatukan ke modul pustaka (hapus
    duplikasi 176 baris). BASELINE idempotence patcher berubah dan
    dicatat sadar: v29 tetap "31 sudah"; v91 kini "9 sudah + 6 lewat"
    (dulu 10+5) — data-07 (blok lewat v2.91 di bin) kini "lewat"
    permanen karena fungsinya hidup di modul yang dipanggil bin;
    data-08 sudah "lewat" sejak v3.13 (em-dash literal di patch vs
    escape di sumber). Tidak ada patch yang menulis ulang (0 dipasang)
    — aman; verifikasi sebenarnya tetap di uji CI (link_flow/
    update_flow), sesuai catatan patch v2.91 sendiri.
17. ~~Fase 3 batch-3: versi skema IndexedDB frontend + audit
    impor-ulang tanpa duplikasi~~ — SELESAI di v3.15: skema IndexedDB
    kini EKSPLISIT (DB_VERSION 9→10; peta migrasi DB_MIGRASI per versi;
    store meta penanda versi di dalam database, ditulis atomik di
    transaksi upgrade; validasi store-setelah-buka; riwayat versi
    terdokumentasi). AUDIT impor-ulang: seluruh jalur impor ternyata
    sudah berkunci-idempoten BY DESIGN (riwayat "date:<tanggal>",
    Hasil_Proses <tanggal>.json timpa, Data_Diproses per-nama timpa,
    manifest slot per kunci; satu-satunya yang menambah = backup upload
    via uniqueName = riwayat yang MEMANG disengaja, bukan duplikasi) —
    hasil audit dipatri lewat uji statis tests/frontend_skema.rs
    (pola kunci berubah tanpa sengaja = uji merah).
18. ~~Fase 5 batch-1: Health Center~~ — SELESAI di v3.16: POST
    /api/health (modul keluarga baru src/api/kesehatan.rs — manfaat
    langsung modularisasi v3.14) + panel KESEHATAN APLIKASI di SUMBER.
    Isi: versi + waktu aktif server; RAM proses (RSS) + total waktu CPU
    (best-effort per platform — Linux /proc, Windows Win32 API; gagal
    baca → null, tidak bohong; CPU = total user+kernel yang akurat,
    bukan persen sesaat rawan menyesatkan); permintaan aktif/total/
    gagal (penghitung atomik satu titik di server::layani — guard Drop
    agar aktif tak bocor di jalur apa pun; gagal = status >= 500 saja,
    4xx = galat klien); antrean pekerjaan berat (jobq); ruang disk
    drive folder data (statvfs / GetDiskFreeSpaceExW); backup terakhir
    + integritas (uji pemulihan dibaca ulang) + status pekerjaan cache.
19. ~~Fase 5 batch-2: Diagnostic Center~~ — SELESAI di v3.17:
    POST /api/diagnostic (modul keluarga baru src/api/diagnostik.rs)
    — statistik modul mesin (pembungkus ukur_modul di router: jumlah/
    total/terakhir per kkso/dpddup/expdate/itb/line00/perubahan),
    galat terbaru dari log (parser baris [waktu][level]pesan, level
    warn/error), tes izin folder data (tulis+baca+hapus file jangkar),
    koneksi pembaruan (TCP api.github.com:443, 3 dtk, best-effort).
    Ekspor POST /api/diagnostic/export HANYA SESI ADMIN (laporan teks +
    header unduhan) dengan PENYARINGAN RAHASIA MEKANIS pertahanan
    berlapis: nilai field password/session/sandi/otp_bot_token,
    token Telegram (N:AA…), deret heks >= 32 (token sesi, hash, blob
    DPAPI) → penanda [..-DISARING]; teks biasa utuh. Panel DIAGNOSTIK
    frontend + tombol UNDUH LAPORAN (blob download; pesan jelas bila
    bukan admin).

=== PENUTUP: SELURUH BLUEPRINT TUNTAS di v3.17 ===

Enam fase selesai (v2.98 → v3.17, satu batch per rilis, pelan-pelan
sesuai permintaan pemilik): Fase 0 Baseline (inventaris + benchmark
tabel 1e), Fase 1 Security (T1-T7,T11,T12 — semua temuan audit
tertutup & terverifikasi), Fase 2 Performance (semua mesin CSV
dioptimalkan 1,5-10x + RSS turun 33-93% + job queue berbatas), Fase
3 Architecture/Data (lapisan penyimpanan + versi skema host & IndexedDB
+ modularisasi api.rs), Fase 4 Automation (CI least-privilege pin-SHA,
manifest bertanda tangan, backup terjadwal + retensi + uji pemulihan),
Fase 5 Interface (Health Center + Diagnostic Center). 32 suite / 224
uji regresi hijau tiap rilis; dist bertanda tangan tervalidasi.
Pekerjaan lanjutan di luar blueprint tetap memakai pola batch ini
(baru → BLUEPRINT-STATUS seksi 3).

Riwayat batch terbaru:
- v3.24 — PERBAIKAN LANJUTAN CRASH "MALAH LANGSUNG CLOSE SENDIRI"
  (laporan pemilik setelah v3.23): DIUKUR alat ukur proses terpisah
  (300 ribu PLU, VmHWM): baca file utuh = ±2x ukuran file per file;
  v3.23 menambah MINOR mentah + LPP (±115 MB) DI AWAL proses minor —
  padahal fallback itu tidak pernah dipakai modus minor/kdsb →
  proses yang sudah di batas langsung mati. Perbaikan: (1) sumber
  fallback frac-ONLY; (2) pembaca CSV file STREAMING baca_csv_file
  (perubahan.rs: potongan 256 KB + dekode bertahap UTF-8/cp1252 —
  keputusan mode dari file penuh via putaran validasi ringan; mesin
  baris port persis CsvRowIter) menggantikan fs::read+decode_buf di
  8 titik (prdDD x2, file H x2, h-1 x2, lookup, sumber x2); (3)
  INTERN nilai kolom berulang (lokasi/ptag/type/qty_lpp/lpp/frac/
  keterangan -> u32 per PLU; ±100 MB); Days offs u32->u16 (guard
  60 KB); (4) penanda PERUBAHAN MULAI/SELESAI/GAGAL di log host
  (error-log.txt — bukti titik terakhir bila masih mati); (5) tugas
  tes malam via XML Task Scheduler (/TR kutipan rawan rusak:
  <Command>+<Arguments> terpisah native; StartWhenAvailable). Hasil
  ukur: minor 520->230 MB efektif (−56%), frac 437->251 (−43%);
  golden PERUBAHAN + KKSO + EXP semuanya byte-identik. Uji: +3 unit
  round-trip streaming (chunk 3/7/13/64/256KB, UTF-8 terbelah,
  cp1252, BOM, CRLF/LF, tanpa-newline) + flow bagian C (minor tak
  memuat sumber) + unit rakit_xml; tesmalam_flow XML.
- v3.23 — PERBAIKAN CRASH "CLOSE SENDIRI" SAAT PROSES PERUBAHAN
  MINOR (laporan pemilik: "setiap proses perubahan minor aplikasi
  mengalami crash dan close sendiri"): frontend TIDAK LAGI mengirim
  map utuh sumberDesc/sumberQty (ratusan ribu entri = JSON puluhan MB
  dibangun di WebView + parse ganda di host = puncak memori yang
  mematikan aplikasi — sisa "salinan utuh" terakhir, pola perbaikan
  v2.2/v2.4); host kini membaca fallback desc/qty SENDIRI dari
  salinan slot SUMBER di FOLDER DATA\SUMBER\MINOR\<tgl-terbaru>\ +
  SUMBER\LPP\<tgl-terbaru>\ (baca_sumber_folder perubahan.rs —
  streaming, kolom & kunci persis sumberFeedMinor/sumberFeedLpp;
  penanda body sumberDariFolder; jalur lawas tetap didukung untuk
  kompatibilitas). Uji: unit test_baca_sumber_folder (tanggal
  terbaru menang, G034+G139+G251, tanpa salinan) +
  uji_perubahan_sumber_dari_folder_v323 (end-to-end: body < 400 byte,
  deskripsi+qty dari SUMBER\ terpakai di tabel minor.csv; jalur lawas
  regresi) + uji statis frontend test_perubahan_body_kecil_v323.
- v3.22 — TES MALAM OTOMATIS TANPA APLIKASI DIBUKA (permintaan
  pemilik: "komputer saya memang nyala terus akan tetapi tidak
  selalu dibuka aplikasinya... setiap jam 00:00"): mode diam
  `Bli.exe --tes-diam` (winapp — satu putaran tes otomatis + lapor
  Telegram, tanpa jendela, lalu keluar; jalur/config sama dengan
  aplikasi normal); tugas Penjadwal Windows NAMA_TUGAS "NPB NYELL
  Tes Malam" harian 00:00 (schtasks /Create /TN /TR "/SC DAILY
  /ST 00:00 /F"); pasang/lepas/status lewat POST /api/tesmalam
  (sesi_admin_guard; seam uji BLI_SCHTASKS_BIN) + tombol panel
  DIAGNOSTIK (admin); ANTI-DOBEL: thread tes harian menunda
  putaran pukul 00:00-00:30 (mode diam memegang pergantian hari;
  fallback tetap: bila tugas gagal, tes jalan saat aplikasi
  dibuka). Uji: unit tesmalam (rakit_tr, diminta, jalankan_diam)
  + tesmalam_flow (gerbang admin semua-OS; pasang/lepas/status/
  idempoten via schtasks tiruan unix).
- v3.21 — LAPORAN ITB + URUT A-Z LOKASI (permintaan pemilik): (1)
  kolom GROSS CSV ITEM TIDAK BERGERAK (utama + history) TERFORMAT
  pemisah ribuan id-ID (fmt_num_id: 5000 -> "5.000"; desimal
  "1.234.567,5" dikutip csv_field) — sama dengan preview; fmtUang
  frontend mengenali angka terformat (Number("5.000") = 5 dijaga);
  (2) baris lt 0 ("0"/"0.0") TIDAK dimuat di laporan utama
  ("untuk lt 0 jangan ditampilkan dilaporan") — stats excludedLt0 +
  ringkasan frontend; history tetap SEMUA PLU; (3) keterangan depo
  PLU tak-terdaftar ketplu: "N" -> "DRY" (semua fitur yang
  memakainya); (4) kolom LOKASI diurut A-Z otomatis pada hasil
  laporan maupun cetak ("semua fitur yang ada kolom tablok maupun
  lokasi"): KKSO LINEVIRTUAL + EXPDATE (EXPSTORAGE, EXPDISPLAY, RM,
  FIFO, FOKUS_TDKFIFO) lewat urut_az (jsutil; stabil). Golden
  KKSO/EXPDATE ditulis ulang: skenario baru "urut-lokasi-v321"
  dengan data sengaja tak terurut membekukan urutan terurut sebagai
  regresi permanen; golden-dpddup penataan kunci alfabetis saja
  (kanonik identik — terbukti programatik). Uji: +test_fmt_num_id,
  +test_urut_az (jsutil), +uji_itb_lt0_dry (itb_flow), +uji statis
  frontend; 8 asersi depo N -> DRY + 4 gross -> terformat diperbarui.
- v3.20 — DETEKSI TRNH BULANAN (permintaan pemilik: "buat fitur
  khusus untuk TRNH bulanan — dekat akhir bulan bila sudah upload
  tidak usah diberi notif; saat notif muncul dan sudah update jangan
  diberi notif lagi"): pengingat v1.93 (3 hari terakhir bulan) kini
  digerbangi DETEKSI trnhBulanSiklus (fungsi murni) — notif hanya
  bila slot TRNH2 belum menerima file sejak tanggal 1 bulan berjalan;
  stempel = terbaru antara rec.uploaded (setiap saveSlot: otomatis
  tanggal 1 / upload manual layar mana pun lewat hookInputs) &
  lastModified file. TUTUP = jangan tampil lagi bulan ini
  (localStorage npbTrnhIngatOff per bulan). Baris "DETEKSI TRNH
  BULANAN" (itbTrnh2Deteksi) selalu tampil di layar ITEM TIDAK
  BERGERAK; disegarkan setelah pengisian otomatis & upload manual;
  notif yang sedang tampil ikut menutup saat siklus terpenuhi.
  Uji: unit frontend test_trnh_bulanan_deteksi + cek fungsional
  trnhBulanSiklus 11 kasus tanggal (cek-js-frontend.js).
- v3.19 — SUMBER DATA TRNH1 (HARIAN) AMBIL AWALAN "TRNH" APA PUN
  (permintaan pemilik: "dibuat mengambil file yang awal katanya
  TRNH, jangan dibuat harus TRNH1 nama filenya"): autoMatch
  (folder sumber) membalas slot TRNH1 untuk nama BERAWALAN "TRNH"
  apa pun (TRNHHARIAN.CSV, TRNHSLS261122.DBF, TRNHG034.CSV ...)
  sebelum pencocokan nama slot lain; ekstensi tetap csv/dbf;
  saringan TRNH2/bulanan tetap jalan lebih dulu (mengandung
  "TRNH2" tanpa tanggal diabaikan; TRNH+tanggal tetap file penuh);
  hint slot TRNH1 + modal ITB ikut menerangkan aturan baru; uji:
  unit frontend test_sumber_trnh_ambil_awalan_trnh (asersi aturan)
  + cek fungsional autoMatch di skrip cek-js-frontend.js (26 kasus).
- v3.18 — TES OTOMATIS HARIAN (permintaan pemilik): thread latar
  (pola backup harian) menguji 9 pemeriksaan inti sekali per hari &
  melaporkan ke bot Telegram PENGATURAN (send_telegram; mode uji CI
  BLI_OTP_TEST_CODE = kirim dilewati); TES SEKARANG admin
  /api/tesotomatis/run + tombol panel DIAGNOSTIK; hasil terakhir di
  ringkasan diagnostik; uji: unit (putaran lulus, susun pesan) +
  tesotomatis_flow (9/9 lulus, gerbang admin, kirim dilewati mode
  uji, status tersimpan).
- v3.17.3 — PERBAIKAN "HANYA AKUN npb YANG BISA MASUK": login cadangan
  lokal (patch data-21.dat — bila backend tak bisa memverifikasi akun,
  doLogin jatuh ke loginCadangan lewat akun tertanam npb; chip "sesi
  admin nonaktif"; savePassword jalur cadangan serupa) + jembatan
  window.pj/post global (perbaikan tombol MASUK) + dgEkspor bawa sesi;
  4 uji statis baru tests/frontend_scope.rs. Catatan rilis: patch sempat
  didorong TANPA tag rilis sehingga dist tertinggal di 3.17.1 dan
  aplikasi v3.17.2 menolak pembaruan — diterapkan + dirilis v3.17.3
  (dist 3.17.3; 34 suite/229 uji hijau).
- v3.17.1 — AUDIT menyeluruh pasca-blueprint: 225 uji + probe input
  jahat; celah NUL-byte fs/* ditutup (500 → 400); io_err InvalidInput/
  InvalidFilename → 400 (nama file terlalu panjang); 25 probe jadi
  uji regresi permanen audit_flow.rs; clippy bersih dari error.
- v3.17 — Fase 5 batch-2: Diagnostic Center (diagnostik + ekspor tersaring) — BLUEPRINT TUNTAS.
- v3.16 — Fase 5 batch-1: Health Center (/api/health + panel frontend).
- v3.15 — Fase 3 batch-3: skema IndexedDB eksplisit + audit impor-ulang tanpa duplikasi.
- v3.14 — Fase 3 batch-2: modularisasi api.rs (router + 7 modul keluarga; tanpa perubahan perilaku).
- v3.13 — Fase 3 batch-1: lapisan penyimpanan host + versi skema + migrasi tervalidasi.
- v3.12 — Fase 4 §3.5: backup host terjadwal + retensi + uji pemulihan (FASE 4 SELURUHNYA SELESAI).
- v3.11 — Fase 4 T8: manifest paket pembaruan bertanda tangan (audit T1-T12 tertutup seluruhnya).
- v3.10 — Fase 4 T10: CI least-privilege (uji/rilis terpisah, pin SHA, gate uji).
- v3.9 — Fase 2 batch-5: antrean pekerjaan berat berbatas (job queue §3.2).
- v3.8 — Fase 1 T12: delegasi login frontend + hapus hash lawas (FASE 1 SELESAI).
- v3.7 — Fase 2 batch-4: optimalisasi LINE00 (lihat 1e).
- v3.6 — Fase 2 batch-3: optimalisasi KKSO & EXPDATE (lihat 1e).
- v3.5 — Fase 2 batch-2: optimalisasi DPD DOUBLE (lihat 1e).
- v3.4 — Fase 2 batch-1: optimalisasi ITB (lihat 1e).
- v3.3 — Fase 1 T11: gerbang sesi rollback + jalur darurat CLI.
- v3.2 — Fase 0 T9: benchmark dasar (tabel 1e).
