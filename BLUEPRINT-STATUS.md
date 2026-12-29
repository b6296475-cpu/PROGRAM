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
| /api/config | POST | — | ringan | baca konfigurasi folder |
| /api/release | POST | — | ringan | lupakan folder data |
| /api/pick | POST | {purpose} | ringan | dialog folder NATIVE (bukan path bebas) |
| /api/fs/stat,list,read | POST | {root,path} | ringan | root= main/src/customN; path disanitasi (paths.rs) |
| /api/fs/write | PUT | bytes | BESAR 512MB | tulis file hasil (XLSX/CSV/riwayat) |
| /api/fs/mkdir,touch,remove | POST | {root,path} | ringan | remove: hanya kosong/di-cek |
| /api/log | POST | {level,msg} | ringan | log aplikasi (juga host log sendiri) |
| /api/versions | POST | — | ringan | versi aktif/bawaan/backup |
| /api/update/apply | POST | {role?} | ringan | role ADMIN dari frontend (lihat temuan T3) |
| /api/update/download | POST | {repo} | ringan | host mengunci SHA; repo tersimpan admin menang |
| /api/update/check | POST | {repo} | ringan | idem |
| /api/update/repo | POST | — | ringan | baca link tersimpan (semua pengguna) |
| /api/update/repo-set | POST | {repo,role} | ringan | KHUSUS ADMIN — role dari frontend (T3) |
| /api/otp/status,config,request,test,test-keputusan | POST | kecil | ringan | config: admin-only (T3); TTL+jeda ada |
| /api/deteksi/status,ack,pasang | POST | {id,paksa} | ringan | pasang: Windows saja |
| /api/cache/preview,clean,progress | POST | {role} | ringan | admin-only (T3); pekerjaan latar |
| /api/rollback | POST | {name,role?} | ringan | |
| /api/restart | POST | — | ringan | hidupkan ulang aplikasi |
| /api/convert/line00,perubahan | POST | file teks/base64 | BESAR 512MB | mesin native; progres di log |
| /api/kkso/process, /api/dpddup/process, /api/expdate/process, /api/itb/process | POST | CSV/DBF b64 | BESAR 512MB | idem |
| GET / + statis lain | GET | — | — | hanya aset pembaruan; berkas sistem host diblokir (server.rs) |

### 1b. Alur autentikasi saat ini (peta blueprint: "dari UI sampai backend")

1. Halaman login (frontend, npbGate): pengguna/sandi divalidasi DI
   FRONTEND — daftar akun + hash SHA-256 berulang tersimpan di
   localStorage per-komputer (sinkron antar komputer lewat folder
   data, v1.4). Backend TIDAK mengenal login/peran pengguna.
2. Setelah masuk, halaman memanggil API lokal dengan header
   X-NPB-Token (token sesi aplikasi, diterbitkan host saat start).
3. Peran (admin/operator) untuk endpoint sensitif (update/apply,
   update/repo-set, otp/config, cache/*) DIKIRIM dalam JSON request
   dan DIPERCAYAI backend → temuan T3 (lihat 1d).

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
| T3 | Peran dikirim frontend & dipercaya backend (update/apply, repo-set, otp/config, cache/*) | PLANNED (Fase 1 inti — butuh sesi backend; desain: token sesi login diterbitkan backend, guard peran baca dari sesi server, migrasi bertahap per endpoint; TIDAK memutus fitur lama) |
| T4 | Validasi Host/Origin belum ada | COMPLETED v2.98 — guard Origin: non-loopback (situs luar/file://) ditolak 403 sebelum token; tanpa Origin tetap lolos + tetap butuh token |
| T5 | Path traversal: sanitize_rel_path ada; symlink/junction belum diperiksa eksplisit | PLANNED (Fase 1 lanjutan: canonicalize + tolak reparse point keluar root) |
| T6 | Sandi: hash SHA-256 berulang di frontend | PLANNED (Fase 1 lanjutan, bersama T3: verifikasi pindah ke backend; rencana Argon2id; kompatibilitas format lama wajib) |
| T7 | Token Telegram (otp_bot_token) tersimpan polos di config.json | PLANNED (Fase 1 lanjutan: evaluasi DPAPI Windows; jangan pernah ke log) |
| T8 | Updater: SHA-pinned + validasi versi ada; checksum paket belum ditandatangani | PLANNED (Fase 4 — manifest tepercaya/tanda tangan) |
| T9 | Benchmark performa (CSV/RAM/peak RSS) belum ada angka dasar tertulis | PLANNED (Fase 0 lanjutan / input Fase 2) |
| T10 | CI: build.yml memakai konten: write + push otomatis komit dist | PLANNED (Fase 4: pisahkan workflow test vs release, permission minimum) |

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
| 1 — Security | Guard Origin, batas body per endpoint, RNG fail-closed | COMPLETED (T1,T2,T4); inti PLANNED (T3 sesi backend, T5 path, T6 sandi, T7 rahasia) | v2.98 → lanjut |
| 2 — Performance | CSV, RAM, konkurensi, cache, UI | PLANNED (tunggu T9) | — |
| 3 — Architecture/Data | Modularisasi, repository layer, migrasi | PLANNED | — |
| 4 — Automation | Updater tanda tangan, backup terjadwal, CI least-privilege | PLANNED (T8, T10) | — |
| 5 — Interface | Health Center, Diagnostic Center | PLANNED | — |

Uji regresi khusus keamanan: tests/security_flow.rs (3 uji negatif:
origin guard, batas per endpoint, sanity RNG). Semua 21+ suite wajib
hijau sebelum rilis tiap batch.

## 3. Rencana batch berikutnya (urut, satu batch per rilis)

1. Fase 1 inti-1: SESI BACKEND (T3) — endpoint login backend menerbitkan
   token sesi; guard peran membaca sesi, bukan JSON; mulai dari
   update/repo-set + otp/config (paling sensitif); frontend ikut
   mengirim sesi; format lama tetap jalan selama migrasi.
2. Fase 1 inti-2: T5 path canonicalization/symlink + T7 DPAPI rahasia.
3. Fase 1 inti-3: T6 sandi di backend (Argon2id) + migrasi hash lama.
4. Fase 0 lanjutan: T9 benchmark dasar (waktu proses & peak RSS per
   fitur pada dataset uji tetap) → pintu masuk Fase 2.
