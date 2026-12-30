// v3.14 (blueprint Fase 3 batch-2 — modularisasi api.rs): endpoint HAPUS CACHE (cache/*).
// Dipindah APA ADANYA dari src/api/mod.rs — tanpa perubahan perilaku
// (fungsi jadi pub(super) agar router mod.rs dapat memanggil; dijaga
// uji regresi penuh 29 suite).
use super::*;

/// POST /api/cache/preview {role} — v1.94: PRATINJAU isi folder data
/// utama yang sebelumnya dipilih pengguna (root "main" dari config).
/// Dipakai dialog HAPUS CACHE untuk menampilkan daftar folder/file +
/// centang "TIDAK boleh dihapus". Non-admin ditolak 403 AdminOnly.
pub(super) fn api_cache_preview(state: &AppState, body: &[u8]) -> Reply {
    // v2.99 (blueprint T3): hanya SESI ADMIN backend — role JSON diabaikan.
    if let Some(r) = sesi_admin_guard(state, body) {
        return r;
    }
    Reply::ok_json(crate::cache::pratinjau(state))
}

/// POST /api/cache/progress {role} — v1.94: status pekerjaan HAPUS CACHE
/// di thread latar (persentase file yang sudah diproses, item yang
/// sedang dihapus, laporan lengkap setelah selesai). Dipantau frontend
/// untuk NOTIF "% proses menghapus sampah". Non-admin ditolak.
pub(super) fn api_cache_progress(state: &AppState, body: &[u8]) -> Reply {
    // v2.99 (blueprint T3): hanya SESI ADMIN backend — role JSON diabaikan.
    if let Some(r) = sesi_admin_guard(state, body) {
        return r;
    }
    Reply::ok_json(crate::cache::status_pekerjaan(state))
}

/// POST /api/cache/clean {role, keep?, sampahAplikasi?} — v1.93/v1.94:
/// HAPUS CACHE (khusus ADMIN, tombol di jendela PENGATURAN menu akun).
///
/// v1.94 (gaya baru — dipakai dialog "pilih yang TIDAK boleh
/// dihapus"): `keep` = nama folder/file anak LANGSUNG folder data utama
/// yang TIDAK boleh dihapus; semua anak lainnya dihapus bersih beserta
/// isinya oleh thread latar (src/cache.rs::mulai). `sampahAplikasi` =
/// bersihkan juga sampah aplikasi (paket pembaruan lama, cadangan versi
/// lama — TERBARU dipertahankan agar rollback tetap bisa —, log,
/// cache WebView2, sisa penginstal). Progres dipantau lewat
/// /api/cache/progress (notif % di frontend). Pekerjaan lain yang
/// masih berjalan ditolak 409 CacheSedangBerjalan.
///
/// v1.93 (gaya lama — kompatibilitas): panggilan yang HANYA membawa
/// {"role":"admin"} tanpa field keep/sampahAplikasi tetap dijawab
/// SINKRON dengan laporan lama (frontend v1.93 tetap berfungsi).
/// Permintaan non-admin ditolak 403 AdminOnly (pola /api/otp/config).
pub(super) fn api_cache_clean(state: &std::sync::Arc<AppState>, body: &[u8]) -> Reply {
    // v2.99 (blueprint T3): hanya SESI ADMIN backend — role JSON diabaikan.
    if let Some(r) = sesi_admin_guard(state, body) {
        return r;
    }
    #[derive(Deserialize, Default)]
    struct CleanBody {
        /// v1.94: nama anak folder data utama yang TIDAK boleh dihapus.
        #[serde(default)]
        keep: Option<Vec<String>>,
        /// v1.94: bersihkan juga sampah aplikasi (bawaan true).
        #[serde(default, rename = "sampahAplikasi")]
        sampah_aplikasi: Option<bool>,
    }
    let b: CleanBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };

    match (b.keep, b.sampah_aplikasi) {
        // ---- gaya v1.93 lama: sinkron + laporan lengkap ----
        (None, None) => {
            let hasil = crate::cache::bersihkan(state);
            state.log_line(
                "info",
                &format!(
                    "HAPUS CACHE oleh admin: {} file, {} folder, {} byte dibebaskan",
                    hasil["totalFile"].as_u64().unwrap_or(0),
                    hasil["totalFolder"].as_u64().unwrap_or(0),
                    hasil["totalByte"].as_u64().unwrap_or(0)
                ),
            );
            Reply::ok_json(hasil)
        }
        // ---- gaya v1.94 baru: pekerjaan latar + notif persentase ----
        (keep, sampah_aplikasi) => {
            let keep = keep.unwrap_or_default();
            for n in &keep {
                if n.is_empty()
                    || n.len() > 255
                    || n.contains('/')
                    || n.contains('\\')
                    || n == "."
                    || n == ".."
                {
                    return err_reply(&ApiError::bad_request(format!(
                        "Nama item tidak valid: {:?} \u{2014} hanya nama folder/file \
                         langsung di dalam folder data (tanpa / \\\\ atau ..).",
                        n
                    )));
                }
            }
            match crate::cache::mulai(state, keep, sampah_aplikasi.unwrap_or(true)) {
                Ok(()) => Reply::ok_json(json!({ "mulai": true })),
                Err(e) if e == "SEDANG-BERJALAN" => err_reply(&ApiError {
                    status: 409,
                    code: "CacheSedangBerjalan",
                    message: "Pembersihan cache masih berjalan \u{2014} tunggu notif \
                             persentase sampai SELESAI, lalu coba lagi."
                        .into(),
                }),
                Err(e) => err_reply(&ApiError::bad_request(format!(
                    "Gagal memulai pembersihan cache: {}",
                    e
                ))),
            }
        }
    }
}

