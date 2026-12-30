// v3.14 (blueprint Fase 3 batch-2 — modularisasi api.rs): endpoint PEMBARUAN & PEMULIHAN (update/*, rollback, restart).
// Dipindah APA ADANYA dari src/api/mod.rs — tanpa perubahan perilaku
// (fungsi jadi pub(super) agar router mod.rs dapat memanggil; dijaga
// uji regresi penuh 29 suite).
use super::*;

/// POST /api/update/apply — pasang pembaruan dari folder update\.
/// v1.84/v1.87: persetujuan Telegram (tombol APPROVE/REJECT — TANPA
/// input kode) hanya menggerbangi OPERATOR. Permintaan yang menyertai
/// {"role":"admin"} (dari sesi admin yang login) memasang pembaruan
/// LANGSUNG tanpa persetujuan (permintaan pemilik: admin tidak usah minta
/// persetujuan saat update versi). Tanpa peran admin — operator maupun
/// yang belum login — bila fitur aktif, host memakai persetujuan yang
/// SUDAH DISETUJUI (tombol APPROVE ditekan pemilik di Telegram):
/// belum ada permintaan => 403 OtpRequired; masih menunggu tombol =>
/// 403 OtpPending; REJECT ditekan => 403 OtpRejected. Persetujuan sah
/// terpakai sekali (sekali pakai). Bila fitur belum dikonfigurasi,
/// perilaku lama berlaku (kompatibel exe/halaman versi sebelumnya).
pub(super) fn api_update_apply(state: &AppState, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct ApplyBody {}
    let _b: ApplyBody = parse_body(body).unwrap_or_default();
    // v2.99 (blueprint T3): "admin" kini berarti SESI ADMIN backend yang sah
    // — role pada JSON tidak lagi bisa melewati persetujuan Telegram.
    let admin = crate::auth::cek(state, &sesi_dari_body(body))
        .map(|s| s.role.trim().eq_ignore_ascii_case("admin"))
        .unwrap_or(false);
    if state.otp_enabled() {
        if admin {
            state.log_line(
                "info",
                "Pemasangan pembaruan oleh ADMIN — tanpa persetujuan (v1.84: admin bebas memasang)",
            );
        } else {
            let now = crate::timefmt::now_ms();
            match state.otp.lock().unwrap().ambil_disetujui(now) {
                Ok(()) => state.log_line(
                    "info",
                    "Persetujuan pembaruan TERVERIFIKASI (tombol APPROVE di Telegram) — pemasangan operator disetujui",
                ),
                Err(e) => {
                    state.log_line(
                        "warn",
                        &format!("Pemasangan pembaruan DITOLAK: persetujuan tidak sah ({})", e.code),
                    );
                    return err_reply(&e);
                }
            }
        }
    }
    let r = update::apply_update(state);
    Reply::ok_json(serde_json::to_value(r).unwrap_or(json!({})))
}

/// POST /api/update/download — unduh paket pembaruan dari repo GitHub
/// DI SISI HOST (v1.96). Frontend cukup mengirim {repo}; host yang
/// menyelesaikan seluruh alur segar + validasi (lihat update::download_update).
/// Berhasil: {ok:true, version, size, via, sha} dan paket sudah berada di
/// update\Bli-update.zip (siap dipasang lewat update/apply).
pub(super) fn api_update_download(state: &AppState, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct UnduhBody {
        #[serde(default)]
        repo: String,
    }
    let b: UnduhBody = parse_body(body).unwrap_or_default();
    // v2.9: repo yang dipakai = repo TERSIMPAN admin bila ada (operator
    // tidak bisa mengunduh paket dari repo lain); bila belum ada yang
    // tersimpan, pakai repo dari permintaan (perilaku v1.96).
    let repo = state.gh_repo_effective(&b.repo);
    match update::download_update(state, &repo) {
        Ok(info) => Reply::ok_json(json!({
            "ok": true,
            "version": info.version,
            "size": info.size,
            "via": info.via,
            "sha": info.sha,
        })),
        Err(e) => {
            state.log_line("warn", &format!("Unduhan paket pembaruan gagal: {}", e));
            err_reply(&ApiError::bad_request(e))
        }
    }
}

/// POST /api/update/check — cek versi repo GitHub DI SISI HOST tanpa
/// mengunduh paket (v1.98). Jalur SHA-pinned (api.github.com -> raw/{SHA})
/// dengan cadangan raw/HEAD, sama seperti unduhan, sehingga versi yang
/// terbaca selalu segar. Berhasil: {ok:true, current, repoVersion, newer,
/// via}; repo tidak sah / tidak terjangkau: 400 {ok:false, error} —
/// pemeriksa otomatis frontend mengabaikan galat ini secara senyap.
pub(super) fn api_update_check(state: &AppState, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct CheckBody {
        #[serde(default)]
        repo: String,
    }
    let b: CheckBody = parse_body(body).unwrap_or_default();
    // v2.9: repo yang dipakai = repo TERSIMPAN admin bila ada (operator
    // tidak bisa mengecek repo lain); bila belum ada yang tersimpan, pakai
    // repo dari permintaan (perilaku v1.98).
    let repo = state.gh_repo_effective(&b.repo);
    match update::cek_pembaruan(state, &repo) {
        Ok(c) => Reply::ok_json(serde_json::to_value(c).unwrap_or(json!({}))),
        Err(e) => {
            state.log_line("info", &format!("Cek pembaruan repo gagal: {}", e));
            Reply::Json(400, json!({ "ok": false, "error": e, "code": "InvalidParametersError" }))
        }
    }
}

/// POST /api/update/repo — baca LINK SUMBER PEMBARUAN GitHub yang dipasang
/// ADMIN (v2.9). Boleh dibaca semua pengguna (token dicek di server.rs):
/// operator memang harus bisa melihat link yang dipasang admin untuk cek /
/// pasang pembaruan — tetapi TIDAK BISA mengubahnya (repo-set hanya admin)
/// dan host selalu memakai repo tersimpan ini (gh_repo_effective).
pub(super) fn api_update_repo(state: &AppState) -> Reply {
    let repo = state.cfg.lock().unwrap().gh_repo.trim().to_string();
    Reply::ok_json(json!({ "repo": repo }))
}

/// POST /api/update/repo-set {repo, role} — pasang / hapus LINK SUMBER
/// PEMBARUAN GitHub (v2.9). HANYA ADMIN (sesi login role "admin", tombol
/// PENGATURAN di menu akun) — permintaan lain ditolak 403 AdminOnly (pola
/// /api/otp/config). Repo dinormalisasi (menerima https://github.com/USER/
/// REPO, USER/REPO.git, dsb.); string kosong = hapus link tersimpan.
/// Tersimpan permanen di config.json (folder data aplikasi) sehingga semua
/// pengguna aplikasi di komputer ini mengikuti link yang dipasang admin.
pub(super) fn api_update_repo_set(state: &AppState, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct RepoBody {
        #[serde(default)]
        repo: String,
    }
    // v2.99 (blueprint T3): hanya SESI ADMIN backend — role JSON diabaikan.
    if let Some(r) = sesi_admin_guard(state, body) {
        return r;
    }
    let b: RepoBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let minta = b.repo.trim();
    if minta.is_empty() {
        state.set_gh_repo("");
        state.log_line(
            "info",
            "Link pembaruan GitHub dihapus admin \u{2014} aplikasi kembali tanpa link tersimpan",
        );
        return Reply::ok_json(json!({ "repo": "" }));
    }
    let repo = match update::normalize_repo(minta) {
        Some(r) => r,
        None => {
            return err_reply(&ApiError::bad_request(
                "Alamat repo GitHub tidak dikenali \u{2014} tulis bentuk https://github.com/USER/REPO atau USER/REPO (repo PUBLIC).",
            ))
        }
    };
    state.set_gh_repo(&repo);
    state.log_line(
        "info",
        &format!(
            "Link pembaruan GitHub dipasang admin: {} \u{2014} semua pengguna mengikuti link ini",
            repo
        ),
    );
    Reply::ok_json(json!({ "repo": repo }))
}

pub(super) fn api_rollback(state: &AppState, body: &[u8]) -> Reply {
    // v3.3 (blueprint T11): rollback kini digerbangi SESI SAH (peran APA
    // PUN — admin ATAU operator: keduanya berhak memulihkan versi saat
    // versi berat berjalan buruk). Dulu (v2.99) SENGAJA bebas total
    // (temuan audit: siapa pun dengan token aplikasi bisa memutar balik);
    // jalur PEMULIHAN DARURAT tanpa sesi tetap TERSEDIA lewat CLI:
    // `Bli.exe --rollback <nama>` dari Command Prompt (winapp.rs) —
    // tetap hidup bila login/akun sendiri yang bermasalah.
    if let Some(r) = sesi_sah_guard(state, body) {
        return r;
    }
    #[derive(Deserialize, Default)]
    struct RbBody {
        #[serde(default)]
        name: String,
    }
    let b: RbBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    match update::rollback(state, &b.name) {
        Ok(()) => {
            state.log_line("info", &format!("Rollback ke '{}' selesai", b.name));
            Reply::ok_json(json!({}))
        }
        Err(e) => err_reply(&e),
    }
}

pub(super) fn api_restart(state: &AppState) -> Reply {
    state.log_line("info", "Aplikasi diminta mulai ulang (restart)");
    #[cfg(windows)]
    {
        if let Ok(exe) = std::env::current_exe() {
            match std::process::Command::new(exe).arg("--takeover").spawn() {
                Ok(_) => {
                    // beri waktu balasan HTTP terkirim, lalu tutup aplikasi
                    std::thread::spawn(|| {
                        std::thread::sleep(std::time::Duration::from_millis(300));
                        std::process::exit(0);
                    });
                }
                Err(e) => {
                    state.log_line("error", &format!("Gagal memulai ulang: {}", e));
                    return err_reply(&ApiError::internal(format!(
                        "Gagal memulai ulang aplikasi: {}",
                        e
                    )));
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        state.log_line("info", "(mode uji) restart diabaikan");
    }
    Reply::ok_json(json!({}))
}

