// Terapkan perubahan v2.9 ke sumber repo (idempoten) — dijalankan
// GitHub Actions (workflow Uji) SEBELUM uji/build.
//
// v3.14 (Fase 3 batch-2): LOGIKA DISATUKAN ke modul pustaka
// src/terapkan_v29.rs (bli::terapkan_v29::jalankan()) yang dipakai juga
// oleh apply-bridges & gen-golden — sebelumnya bin ini DUPLIKAT penuh
// modul, dan modul+bin harus diperbaiki dua kali (modul kini memahami
// src/api.rs yang dipecah ke src/api/*). Bin tinggal pemanggil CLI:
// exit code sama (exit(2) bila jangkar ganda, 0 bila sukses).
//
// KENAPA patcher ada: commit v2.9 menyentuh 9 file termasuk
// src/frontend.rs (±840 KB) yang tidak mungkin dikirim utuh lewat API
// Contents GitHub; karena itu perubahan dikirim sebagai patcher kecil
// + tabel suntingan patches-v29/data-*.dat, CI menerapkannya lalu
// mengomitnya (git add -A langkah "Komit dist/") sehingga repo akhirnya
// berisi sumber v2.9 utuh. Arsip patcher tetap di repo (pola
// apply-bridges). Format .dat: [JALUR]/[LABEL]/[LAMA]/<byte>/<payload>/
// [BARU]/<byte>/<payload>/[AKHIR] — lihat src/terapkan_v29.rs.

fn main() {
    bli::terapkan_v29::jalankan();
}
