// Implementasi seluruh endpoint API jembatan NPB yang dipakai index.html:
//   POST /api/config, /api/release, /api/pick, /api/log, /api/versions,
//        /api/update/apply, /api/rollback, /api/restart,
//        /api/fs/stat, /api/fs/list, /api/fs/read, /api/fs/mkdir,
//        /api/fs/touch, /api/fs/remove
//   PUT  /api/fs/write?root=&path=  (isi = bytes mentah)
//   v1.83: POST /api/otp/status, /api/otp/config, /api/otp/request,
//        /api/otp/test — persetujuan Telegram untuk pembaruan.
//   v1.84: gerbang persetujuan PER-PERAN — hanya menggerbangi OPERATOR;
//        admin ("role":"admin" dari sesi login) memasang pembaruan tanpa
//        persetujuan, dan /api/otp/config + /api/otp/test HANYA admin.
//   v1.86: POST /api/deteksi/status — deteksi aplikasi pendukung (sekali
//        jalan, tersimpan di komputer).
//   v1.87: /api/otp/request kini mengirim pesan Telegram ber-TOMBOL
//        APPROVE/REJECT (TANPA input kode — permintaan pemilik); hasil
//        tombol diterima thread polling getUpdates.
//        POST /api/deteksi/pasang — pasang ulang otomatis satu alat
//        (juga dinyalakan otomatis saat deteksi baru menemukan alat
//        yang belum terpasang).
//   v2.9: POST /api/update/repo (baca link pembaruan GitHub tersimpan —
//        semua pengguna; operator hanya mengikuti) + POST
//        /api/update/repo-set {repo, role} — pasang/hapus link HANYA
//        ADMIN (403 AdminOnly seperti otp/config); update/check +
//        update/download kini memaksa repo TERSIMPAN admin
//        (gh_repo_effective).
// Semua endpoint (kecuali ping & focus) dicek token X-NPB-Token.

use crate::paths::{io_err, sanitize_rel_path, ApiError};
use crate::state::{folder_display_name, AppState};
use crate::update;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

// v3.14 (Fase 3 batch-2 — modularisasi): router + helper bersama tetap
// di file ini; endpoint dipisah per keluarga (lihat src/api/*.rs).
mod berkas;
mod cache;
mod deteksi;
mod diagnostik;
mod kesehatan;
mod tesmalam;
/// v3.18: penyaring rahasia dipakai tes otomatis (crate::tes_otomatis).
pub use diagnostik::saring_rahasia;
mod mesin;
mod otp;
mod pembaruan;
mod sesi;
use berkas::*;
use cache::*;
use deteksi::*;
use mesin::*;
use otp::*;
use pembaruan::*;
use sesi::*;

/// Batas ukuran isi permintaan BESAR (512 MB — cukup untuk file hasil/XLSX
/// besar; hanya untuk endpoint pemrosesan file).
pub const BODY_LIMIT: u64 = 512 * 1024 * 1024;

/// v2.98 (blueprint Fase 1 — Validasi HTTP, "batas ukuran body per
/// endpoint"): batas untuk endpoint RINGAN — semua endpoint yang hanya
/// menerima parameter kecil (log/versi/otp/deteksi/cache/…). Permintaan
/// liar ratusan MB ke endpoint ringan tidak pernah dibaca masuk memori.
pub const BODY_LIMIT_RINGAN: u64 = 64 * 1024 * 1024;

/// v2.98: batas ukuran isi permintaan PER ENDPOINT.
/// Endpoint PEMROSESAN FILE (convert/kkso/dpddup/expdate/itb + PUT
/// fs/write) menerima payload besar (isi CSV/DBF base64 utuh, XLSX hasil,
/// rekaman riwayat lengkap) -> tetap BODY_LIMIT; SEMUA endpoint lain
/// (log, versi, otp, deteksi, cache, update/*, fs/stat|list|read|…) hanya
/// memuat parameter kecil -> BODY_LIMIT_RINGAN.
/// `path` = jalur TANPA query (…?… sudah dibuang pemanggil).
/// Uji CI bisa mengecilkan batas ringan lewat env BLI_BODY_LIMIT_RINGAN
/// (byte) supaya kasus 413 teruji cepat tanpa memuat 64 MB.
pub fn batas_body(method: &str, path: &str) -> u64 {
    if is_berat(method, path) {
        return BODY_LIMIT;
    }
    if let Ok(v) = std::env::var("BLI_BODY_LIMIT_RINGAN") {
        if let Ok(n) = v.trim().parse::<u64>() {
            if n > 0 {
                return n;
            }
        }
    }
    BODY_LIMIT_RINGAN
}

/// v3.9 (blueprint Fase 2 §3.2 — job queue pekerjaan berat): apakah
/// endpoint ini BERAT (body hingga 512 MB + mesin proses)? Permintaan
/// berat DIPINDAHKAN ke kolam berbatas (src/jobq.rs) oleh server —
/// paling banyak `BLI_JOBQ_MAKS` (default 2) permintaan berat hidup
/// bersamaan, pekerja HTTP selalu bebas melayani permintaan ringan.
/// Klasifikasi = kelompok batas 512 MB yang sama.
pub fn is_berat(method: &str, path: &str) -> bool {
    const BERAT: &[&str] = &[
        "/api/convert/line00",
        "/api/convert/perubahan",
        "/api/kkso/process",
        "/api/dpddup/process",
        "/api/expdate/process",
        "/api/itb/process",
    ];
    (method == "PUT" && path == "/api/fs/write") || BERAT.contains(&path)
}

/// Balasan endpoint: JSON atau bytes mentah (+ header tambahan).
pub enum Reply {
    Json(u16, serde_json::Value),
    Raw {
        status: u16,
        data: Vec<u8>,
        content_type: String,
        headers: Vec<(String, String)>,
    },
}

impl Reply {
    pub fn ok_json(v: serde_json::Value) -> Self {
        Reply::Json(200, v)
    }
    /// v3.16 (Fase 5 Health Center): kode status HTTP balasan — dipakai
    /// penghitung permintaan server (status >= 500 = galat aplikasi).
    pub fn status(&self) -> u16 {
        match self {
            Reply::Json(s, _) => *s,
            Reply::Raw { status, .. } => *status,
        }
    }
}

fn err_reply(e: &ApiError) -> Reply {
    Reply::Json(e.status, json!({ "error": e.message, "code": e.code }))
}


fn parse_body<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, ApiError> {
    serde_json::from_slice(body)
        .map_err(|e| ApiError::bad_request(format!("Parameter tidak valid: {}", e)))
}

/// v2.99: ambil token SESI BACKEND dari field `session` pada body JSON
/// (frontend menyuntikkannya otomatis lewat pj() ke setiap permintaan).
fn sesi_dari_body(body: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("session").and_then(|s| s.as_str()).map(|s| s.to_string()))
        .unwrap_or_default()
}

/// v2.99 (blueprint T3): gerbang ADMIN berbasis SESI BACKEND — bukan
/// lagi role dari JSON request. Some(reply-403) bila sesi tidak sah /
/// bukan admin; None = lolos. Kriteria blueprint: "Role yang dimanipulasi
/// di browser tidak dapat memberi hak admin."
fn sesi_admin_guard(state: &AppState, body: &[u8]) -> Option<Reply> {
    match crate::auth::cek(state, &sesi_dari_body(body)) {
        Some(s) if s.role.trim().eq_ignore_ascii_case("admin") => None,
        _ => {
            state.log_line(
                "warn",
                "DITOLAK: aksi butuh SESI ADMIN backend (role pada JSON tidak lagi dipercaya — blueprint v2.99 T3)",
            );
            Some(err_reply(&ApiError {
                status: 403,
                code: "AdminOnly",
                message: "Aksi ini hanya untuk ADMIN \u{2014} masuk ulang sebagai ADMIN lalu ulangi \
                          (bila pesan terus muncul, perbarui aplikasi)."
                    .into(),
            }))
        }
    }
}

/// v3.3 (blueprint T11): gerbang SESI SAH peran APA PUN — dipakai
/// /api/rollback. Dasar blueprint: endpoint pemulihan tidak boleh
/// tergantung peran ADMIN saja (operator sah di lapangan juga berhak
/// memulihkan versi saat versi berat jalan buruk), tetapi TIDAK lagi
/// bebas total (temuan T11: siapa pun dengan token aplikasi bisa
/// memutar balik versi). Jalur darurat TANPA sesi tetap ada lewat CLI:
/// `Bli.exe --rollback <nama>` (lihat winapp.rs — terdokumentasi di
/// BLUEPRINT-STATUS.md & CARA-KERJA-FITUR.txt).
fn sesi_sah_guard(state: &AppState, body: &[u8]) -> Option<Reply> {
    match crate::auth::cek(state, &sesi_dari_body(body)) {
        Some(_) => None,
        None => {
            state.log_line(
                "warn",
                "DITOLAK: rollback butuh SESI SAH (peran apa pun) \u{2014} blueprint v3.3 T11; \
                 jalur darurat: Bli.exe --rollback <nama>",
            );
            Some(err_reply(&ApiError {
                status: 403,
                code: "SesiDibutuhkan",
                message: "Masuk dulu untuk memutar balik versi \u{2014} jalur darurat tanpa login: \
                          jalankan  Bli.exe --rollback <nama cadangan>  dari Command Prompt \
                          (lihat CARA-KERJA-FITUR.txt)."
                    .into(),
            }))
        }
    }
}

/// Pemisah utama endpoint API (dipanggil server.rs setelah token dicek).
/// `state` berupa Arc agar endpoint bisa menyalakan thread latar
/// (polling tombol Telegram, pemasangan otomatis aplikasi pendukung).
pub fn handle_api(
    state: &std::sync::Arc<AppState>,
    method: &str,
    path: &str,
    query: &str,
    body: &[u8],
) -> Reply {
    match (method, path) {
        ("POST", "/api/config") => api_config(state),
        // v2.99 (blueprint T3): SESI BACKEND — login menerbitkan token sesi
        // (verifikasi kredensial DI BACKEND atas penyimpanan akun yang sama
        // dengan frontend); logout menghapusnya. Endpoint sensitif kini
        // memeriksa token sesi (field `session` pada body), bukan lagi
        // `role` dari JSON (bisa dipalsukan lewat devtools).
        ("POST", "/api/auth/login") => api_auth_login(state, body),
        ("POST", "/api/auth/logout") => api_auth_logout(state, body),
        ("POST", "/api/release") => {
            state.clear_main_folder();
            state.log_line("info", "Folder data utama dilupakan (release)");
            Reply::ok_json(json!({}))
        }
        ("POST", "/api/pick") => api_pick(state, body),
        ("POST", "/api/fs/stat") => fs_stat(state, body),
        ("POST", "/api/fs/list") => fs_list(state, body),
        ("POST", "/api/fs/read") => fs_read(state, body),
        ("PUT", "/api/fs/write") => fs_write(state, query, body),
        ("POST", "/api/fs/mkdir") => fs_mkdir(state, body),
        ("POST", "/api/fs/touch") => fs_touch(state, body),
        ("POST", "/api/fs/remove") => fs_remove(state, body),
        ("POST", "/api/log") => api_log(state, body),
        // v3.12 (blueprint Fase 4 §3.5): status backup host harian —
        // baca-saja (uji pemulihan: cadangan terbaru di-hash ulang);
        // semua pengguna boleh melihat (kesehatan aplikasi, ala /versions).
        ("POST", "/api/backup/status") => api_backup_status(state, body),
        // v3.16 (blueprint Fase 5 §3.6 Health Center): agregasi kesehatan
        // aplikasi — baca-saja, semua pengguna (lihat src/api/kesehatan.rs).
        ("POST", "/api/health") => kesehatan::api_health(state, body),
        // v3.17 (blueprint Fase 5 §3.6 Diagnostic Center): ringkasan
        // diagnostik (semua pengguna) + ekspor laporan HANYA ADMIN
        // (memuat ekor log — disaring rahasianya; src/api/diagnostik.rs).
        ("POST", "/api/diagnostic") => diagnostik::api_diagnostic(state, body),
        // v3.18 (tes otomatis harian): TES SEKARANG — admin; sama seperti
        // putaran harian latar + laporan Telegram.
        ("POST", "/api/tesotomatis/run") => diagnostik::api_tesotomatis_run(state, body),
        ("POST", "/api/tesmalam") => tesmalam::api_tesmalam(state, body),
        ("POST", "/api/diagnostic/export") => diagnostik::api_diagnostic_export(state, body),
        ("POST", "/api/versions") => {
            let v = update::versions_info(state);
            // v3.9 (Fase 2 §3.2): statistik kolam pekerjaan berat —
            // ukuran/antrean TERUKUR (field additive; frontend lama
            // mengabaikan field asing).
            let mut j = serde_json::to_value(v).unwrap_or(json!({}));
            if let serde_json::Value::Object(ref mut m) = j {
                m.insert("jobQueue".into(), crate::jobq::ke_json());
            }
            Reply::ok_json(j)
        }
        ("POST", "/api/update/apply") => api_update_apply(state, body),
        // v1.96: unduh paket pembaruan dari GitHub DI SISI HOST — kunci
        // commit SHA lewat api.github.com (tanpa cache CDN), tarik
        // VERSION.txt + Bli-update.zip dari commit YANG SAMA, validasi
        // versi di dalam zip, baru tulis ke update\Bli-update.zip.
        // Memperbaiki bug v1.95: zip basi dari CDN ditolak host dengan
        // "versi sama dengan yang sedang aktif".
        ("POST", "/api/update/download") => api_update_download(state, body),
        // v1.98: cek versi repo DI SISI HOST tanpa mengunduh paket —
        // dipakai pemeriksaan OTOMATIS saat aplikasi dibuka (ghAutoCheck)
        // dan tombol CEK PEMBARUAN GITHUB. Jalur SHA-pinned yang sama
        // dengan unduhan sehingga versi tampil selalu segar.
        ("POST", "/api/update/check") => api_update_check(state, body),
        // v2.9: LINK SUMBER PEMBARUAN GitHub TERSIMPAN admin — baca untuk
        // semua pengguna (operator hanya mengikuti link yang dipasang
        // admin; host memaksa repo tersimpan pada check + download) dan
        // pasang/hapus KHUSUS ADMIN (403 AdminOnly seperti otp/config).
        ("POST", "/api/update/repo") => api_update_repo(state),
        ("POST", "/api/update/repo-set") => api_update_repo_set(state, body),
        ("POST", "/api/otp/status") => api_otp_status(state),
        ("POST", "/api/otp/config") => api_otp_config(state, body),
        ("POST", "/api/otp/request") => api_otp_request(state, body),
        ("POST", "/api/otp/test") => api_otp_test(state, body),
        // v1.87: tekan tombol APPROVE/REJECT dari sisi uji (HANYA aktif
        // bila aplikasi jalan dengan BLI_OTP_TEST_CODE — mode uji CI).
        ("POST", "/api/otp/test-keputusan") => api_otp_test_keputusan(state, body),
        // v1.86: deteksi aplikasi pendukung (sekali jalan, hasil tersimpan
        // di komputer — baca /api/deteksi/status di bawah).
        ("POST", "/api/deteksi/status") => api_deteksi_status(state, body),
        ("POST", "/api/deteksi/ack") => api_deteksi_ack(state, body),
        // v1.87: pasang ULANG otomatis satu alat pendukung (tombol COBA
        // PASANG LAGI pada notifikasi deteksi).
        ("POST", "/api/deteksi/pasang") => api_deteksi_pasang(state, body),
        // v1.93/v1.94: HAPUS CACHE — khusus ADMIN (tombol di jendela
        // PENGATURAN). v1.94: pratinjau isi FOLDER DATA UTAMA (dialog
        // centang "tidak boleh dihapus"), pekerjaan latar dengan %
        // progres (/api/cache/progress), dan jalur sinkron v1.93 lama
        // tetap didukung (pemilihan folder sampah di src/cache.rs).
        ("POST", "/api/cache/preview") => api_cache_preview(state, body),
        ("POST", "/api/cache/clean") => api_cache_clean(state, body),
        ("POST", "/api/cache/progress") => api_cache_progress(state, body),
        ("POST", "/api/rollback") => api_rollback(state, body),
        ("POST", "/api/restart") => api_restart(state),
        ("POST", "/api/convert/line00") => ukur_modul(state, "line00", || api_convert_line00(state, body)),
        ("POST", "/api/convert/perubahan") => ukur_modul(state, "perubahan", || api_convert_perubahan(state, body)),
        ("POST", "/api/kkso/process") => ukur_modul(state, "kkso", || api_kkso_process(state, body)),
        ("POST", "/api/dpddup/process") => ukur_modul(state, "dpddup", || api_dpddup_process(state, body)),
        ("POST", "/api/expdate/process") => ukur_modul(state, "expdate", || api_expdate_process(state, body)),
        // v1.90: mesin native ITEM TIDAK BERGERAK (port Python
        // item_tidak_bergerak.py) — input file dikirim halaman sebagai
        // {kind:"csv",text}|{kind:"dbf",b64} (pola kkso/expdate).
        ("POST", "/api/itb/process") => ukur_modul(state, "itb", || api_itb_process(state, body)),
        _ => Reply::Json(404, json!({ "error": "Endpoint tidak dikenal", "code": "UnknownError" })),
    }
}

fn api_config(state: &AppState) -> Reply {
    let cfg = state.cfg.lock().unwrap().clone();
    let folder = cfg.folder.clone();
    // available=false hanya bila folder tercatat tapi tidak terjangkau;
    // tanpa folder tercatat -> true (tidak ada yang perlu ditunggu).
    let available = folder.is_empty() || std::path::Path::new(&folder).exists();
    let name = if folder.is_empty() {
        String::new()
    } else {
        folder_display_name(std::path::Path::new(&folder))
    };
    Reply::ok_json(json!({ "folder": folder, "name": name, "available": available }))
}

fn api_pick(state: &AppState, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct PickBody {
        #[serde(default)]
        purpose: String,
    }
    let b: PickBody = parse_body(body).unwrap_or_default();
    match b.purpose.as_str() {
        "src" => {
            // folder aplikasi langsung — tanpa dialog (perilaku host v1.15+,
            // dipakai sistem pembatas cadangan pembaruan)
            let name = folder_display_name(&state.app_dir);
            Reply::ok_json(json!({ "cancel": false, "root": "src", "name": name }))
        }
        "main" => match pick_main_dialog(state) {
            Some(path) => {
                state.set_main_folder(path.clone());
                let name = folder_display_name(&path);
                state.log_line(
                    "info",
                    &format!("Folder data utama dipilih: {}", path.to_string_lossy()),
                );
                Reply::ok_json(json!({ "cancel": false, "root": "main", "name": name }))
            }
            None => Reply::ok_json(json!({ "cancel": true })),
        },
        // v1.89: folder SUMBER custom — tombol PILIH FOLDER di tab PERUBAHAN
        // FRAC/KDSB/MINOR. Dulu tombol ini memanggil pick("src") yang balas
        // folder APLIKASI tanpa dialog, sehingga pengguna tidak pernah bisa
        // memilih foldernya sendiri dan prdDD.csv tidak pernah terbaca dari
        // folder pilihan (laporan: "file prd sudah ada di output tetapi tidak
        // terbaca h-1/h"). Kini dialog sungguhan dibuka; hasilnya didaftarkan
        // sebagai root "custom<N>" (tiap pemilihan kunci sendiri — beberapa
        // tab boleh beda folder) dan dipakai jembatan fs + mesin native.
        "custom" => match pick_custom_dialog(state) {
            Some(path) => {
                let key = state.register_custom_root(path.clone());
                let name = folder_display_name(&path);
                state.log_line(
                    "info",
                    &format!(
                        "Folder SUMBER custom dipilih: {} (root {})",
                        path.to_string_lossy(),
                        key
                    ),
                );
                Reply::ok_json(json!({ "cancel": false, "root": key, "name": name }))
            }
            None => Reply::ok_json(json!({ "cancel": true })),
        },
        other => err_reply(&ApiError::bad_request(format!(
            "purpose tidak valid ({}) — harus 'main', 'src', atau 'custom'",
            other
        ))),
    }
}

/// Dialog folder data utama milik aplikasi (dialog Windows asli, diparent ke jendela).
#[cfg(windows)]
fn pick_main_dialog(state: &AppState) -> Option<PathBuf> {
    use std::sync::mpsc;
    let proxy = state.proxy.lock().ok()?.as_ref()?.clone();
    let (tx, rx) = mpsc::channel();
    proxy
        .send_event(crate::winapp::UserEvent::PickFolder(tx))
        .ok()?;
    // dialog bisa lama terbuka — beri waktu 15 menit
    rx.recv_timeout(std::time::Duration::from_secs(900)).ok().flatten()
}

/// Di Linux (mode uji): folder "pilihan" disimulasikan lewat BLI_TEST_PICK_DIR.
#[cfg(not(windows))]
fn pick_main_dialog(_state: &AppState) -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("BLI_TEST_PICK_DIR") {
        let p = PathBuf::from(dir);
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

/// Dialog folder SUMBER custom (v1.89) — dialog yang sama dengan folder
/// utama, tetapi hasilnya TIDAK disimpan ke config dan TIDAK mengganti
/// folder utama; pemanggil (api_pick) yang mendaftarkannya sebagai root
/// "custom<N>".
#[cfg(windows)]
fn pick_custom_dialog(state: &AppState) -> Option<PathBuf> {
    pick_main_dialog(state)
}

/// Di Linux (mode uji): folder custom disimulasikan lewat BLI_TEST_PICK_CUSTOM_DIR.
#[cfg(not(windows))]
fn pick_custom_dialog(_state: &AppState) -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("BLI_TEST_PICK_CUSTOM_DIR") {
        let p = PathBuf::from(dir);
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

/// POST /api/backup/status — status BACKUP HOST TERJADWAL (§3.5):
/// tanggal cadangan terbaru, jumlah, retensi, dan hasil UJI PEMULIHAN
/// (tiap file cadangan dibaca balik + SHA-256 dicocokkan manifest —
/// murah karena file yang dicadangkan memang kecil).
fn api_backup_status(state: &AppState, _body: &[u8]) -> Reply {
    Reply::ok_json(crate::backup::status(state))
}

fn api_log(state: &AppState, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct LogBody {
        #[serde(default)]
        level: String,
        #[serde(default)]
        msg: String,
    }
    let b: LogBody = match parse_body(body) {
        Ok(b) => b,
        Err(_) => LogBody::default(),
    };
    state.log_line(&b.level, &b.msg);
    Reply::ok_json(json!({}))
}

/// Parse query string "a=1&b=2" (nilai ter-encode persen) menjadi peta.
pub fn parse_query(q: &str) -> HashMap<String, String> {
    use percent_encoding::percent_decode_str;
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let k = percent_decode_str(k).decode_utf8_lossy().to_string();
        let v = percent_decode_str(v).decode_utf8_lossy().to_string();
        map.insert(k, v);
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_query() {
        let q = parse_query("root=main&path=sub%2Ffile%20satu.csv&x=");
        assert_eq!(q.get("root").unwrap(), "main");
        assert_eq!(q.get("path").unwrap(), "sub/file satu.csv");
        assert_eq!(q.get("x").unwrap(), "");
        let q2 = parse_query("");
        assert!(q2.is_empty());
        let q3 = parse_query("novalue");
        assert_eq!(q3.get("novalue").unwrap(), "");
    }
}
