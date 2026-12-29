# BLUEPRINT STATUS — Bli / PROGRAM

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
| /api/fs/stat,list,read | POST | {root,path} | ringan | root= main/src/customN; path disanitasi (paths.rs) |
| /api/fs/write | PUT | bytes | BESAR 512MB | tulis file hasil (XLSX/CSV/riwayat) |
| /api/fs/mkdir,touch,remove | POST | {root,path} | ringan | remove: hanya kosong/di-cek |
| /api/log | POST | {level,msg} | ringan | log aplikasi (juga host log sendiri) |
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

1. Halaman login (frontend, npbGate): pengguna/sandi divalidasi DI
   FRONTEND — daftar akun + hash SHA-256 berulang tersimpan di
   localStorage per-komputer (sinkron antar komputer lewat folder
   data, v1.4).
2. Setelah login frontend BERHASIL (v2.99), frontend juga mengirim
   kredensial ke POST /api/auth/login — backend memverifikasi dengan
   PENYIMPANAN AKUN YANG SAMA (akun\pengguna.json di FOLDER DATA,
   sumber otoritatif v1.66, dengan batu nisan del; cadangan data\
   pengguna.json; akun tertanam npb) dan mesin hash yang SAMA (rantai
   sha256 3000 putaran) lalu menerbitkan TOKEN SESI acak 32-hex
   (getrandom fail-closed). Sesi: HashMap di memori, TTL 12 jam,
   rate limit 5 gagal → kunci 30 detik (cermin frontend). Token
   dipegang window.__npbSesiBackend dan disuntik pj() ke setiap
   request sebagai field "session".
3. Endpoint sensitif (update/repo-set, otp/config, otp/test,
   cache/preview/clean/progress) kini menerima SESI ADMIN saja
   (sesi_admin_guard); update/apply membaca sesi untuk bypass OTP
   admin. Field "role" pada JSON TIDAK lagi dipercaya (T3 SELESAI).
4. Header X-NPB-Token (token aplikasi) tetap wajib untuk semua
   endpoint (lapisan 1); sesi backend adalah lapisan per-PENGGUNA.
5. Frontend lama (pra-v2.99) tanpa sesi ditolak 403 AdminOnly dengan
   pesan "masuk ulang sebagai ADMIN" — frontend + backend dipasang
   BERSAMA dalam Bli-update.zip, jadi jendela ketidakcocokan pendek.

Uji khusus: tests/auth_flow.rs (login/role palsu ditolak/operator
ditolak/logout/rate limit) + harness login sesi di tests/common.

### 1c. Format data (inventaris)

- config.json (host): folder, otp_bot_token, otp_chat_id, gh_repo.
- deteksi.json (host): hasil deteksi pendukung + dilaporkan + coba.
- IndexedDB frontend (DB v9): store schedule/pbro/monitoring/itb
  (riwayat hasil per tanggal), settings, sumber (9 slot file + bytes),
  sumberlog. Migrasi skema di openDB().
- Folder data: Hasil_Proses\<MODUL>\<tanggal>.json; Data_Diproses\...;
  BACKUP\ (per-nama-file + TRNH-BULANAN per bulan); riwayat_backup.csv;
  laporan\, cetak\, output\ (CSV/XLSX hasil).
- Paket pembaruan: dist/VERSION.txt + dist/Bli-update.zip
  (index.html + Bli.exe); manifest pemasangan installed-files.json.
- Golden fixture: tests/fixtures/golden-*.json (mesin Rust == JS).

### 1d. Temuan audit cepat Fase 0 → ditindaklanjuti

| ID | Temuan | Status |
|---|---|---|
| T1 | 2 fallback RNG deterministik (waktu^PID) bila getrandom gagal: state::new_token, otp::generate_id | COMPLETED v2.98 — fail closed (fallback dihapus; proses berhenti bila OS-RNG gagal) |
| T2 | Batas body GLOBAL 512MB untuk semua endpoint (isi liar dibaca penuh ke RAM) | COMPLETED v2.98 — batas per endpoint: ringan 64MB (default), pemrosesan file 512MB; env BLI_BODY_LIMIT_RINGAN untuk uji |
| T3 | Peran dikirim frontend & dipercaya backend (update/apply, repo-set, otp/config, cache/*) | COMPLETED v2.99 — sesi backend (src/auth.rs): /api/auth/login verifikasi kredensial di BACKEND (akun yang sama + hash yang sama dengan frontend), token 32-hex getrandom, TTL 12j, rate limit 5→30s; guard sesi_admin_guard pada repo-set, otp/config, otp/test, cache/*; update/apply: bypass OTP dari sesi; role JSON diabaikan; uji auth_flow.rs (role palsu → 403) |
| T4 | Validasi Host/Origin belum ada | COMPLETED v2.98 — guard Origin: non-loopback (situs luar/file://) ditolak 403 sebelum token; tanpa Origin tetap lolos + tetap butuh token |
| T5 | Path traversal: sanitize_rel_path ada; symlink/junction belum diperiksa eksplisit | PLANNED (Fase 1 lanjutan: canonicalize + tolak reparse point keluar root) |
| T6 | Sandi: hash SHA-256 berulang di frontend | PLANNED (Fase 1 lanjutan, bersama T3: verifikasi pindah ke backend; rencana Argon2id; kompatibilitas format lama wajib) |
| T7 | Token Telegram (otp_bot_token) tersimpan polos di config.json | PLANNED (Fase 1 lanjutan: evaluasi DPAPI Windows; jangan pernah ke log) |
| T8 | Updater: SHA-pinned + validasi versi ada; checksum paket belum ditandatangani | PLANNED (Fase 4 — manifest tepercaya/tanda tangan) |
| T9 | Benchmark performa (CSV/RAM/peak RSS) belum ada angka dasar tertulis | PLANNED (Fase 0 lanjutan / input Fase 2) |
| T10 | CI: build.yml memakai konten: write + push otomatis komit dist | PLANNED (Fase 4: pisahkan workflow test vs release, permission minimum) |
| T11 | /api/rollback tetap tanpa guard sesi (audit v2.99): siapa pun dengan token aplikasi bisa memutar balik versi | PLANNED — SENGAJA ditunda: rollback = jalur PEMULIHAN DARURAT, harus hidup saat login/akun bermasalah; rencana: guard sesi peran APA PUN sah (bukan hanya admin) + pintu darurat terdokumentasi |

### 1e. Benchmark (status: PLANNED)

Belum ada benchmark tertulis. Basis pengukuran yang tersedia hari ini:
uji gen-golden (konsistensi mesin), durasi di log proses per fitur
(detik, 1 desimal), dan uji streaming XLSX v2.2 (byte-exact). Angka
dasar RAM/CPU akan dicatat di file ini saat Fase 2 dimulai.

---

## 2. Pelacak fase (ringkas)

| Fase | Fokus | Status | Versi |
|---|---|---|---|
| 0 — Baseline | Inventaris endpoint/autentikasi/data/temuan | COMPLETED (dokumen ini); benchmark PLANNED (T9) | v2.98 |
| 1 — Security | Guard Origin, batas body per endpoint, RNG fail-closed, sesi backend | COMPLETED (T1,T2,T3,T4); lanjutan PLANNED (T5 path, T6 sandi Argon2id, T7 rahasia DPAPI, T11 rollback) | v2.98–v2.99 |
| 2 — Performance | CSV, RAM, konkurensi, cache, UI | PLANNED (tunggu T9) | — |
| 3 — Architecture/Data | Modularisasi, repository layer, migrasi | PLANNED | — |
| 4 — Automation | Updater tanda tangan, backup terjadwal, CI least-privilege | PLANNED (T8, T10) | — |
| 5 — Interface | Health Center, Diagnostic Center | PLANNED | — |

Uji regresi khusus keamanan: tests/security_flow.rs (3 uji negatif:
origin guard, batas per endpoint, sanity RNG) + tests/auth_flow.rs
(2 uji: sesi backend & role palsu ditolak, rate limit login).
Semua 23 suite (177 uji) wajib hijau sebelum rilis tiap batch.

## 3. Rencana batch berikutnya (urut, satu batch per rilis)

1. ~~Fase 1 inti-1: SESI BACKEND (T3)~~ — SELESAI di v2.99.
2. Fase 1 inti-2: T5 path canonicalization/symlink + T7 DPAPI rahasia.
3. Fase 1 inti-3: T6 sandi di backend (Argon2id) + migrasi hash lama.
4. Fase 0 lanjutan: T9 benchmark dasar (waktu proses & peak RSS per
   fitur pada dataset uji tetap) → pintu masuk Fase 2.
5. (audit v2.99) T11: gerbang sesi untuk rollback — sesi peran APA PUN
   sah (bukan hanya admin), jalur darurat CLI terdokumentasi.
