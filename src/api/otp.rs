// v3.14 (blueprint Fase 3 batch-2 — modularisasi api.rs): endpoint PERSETUJUAN TELEGRAM (otp/*).
// Dipindah APA ADANYA dari src/api/mod.rs — tanpa perubahan perilaku
// (fungsi jadi pub(super) agar router mod.rs dapat memanggil; dijaga
// uji regresi penuh 29 suite).
use super::*;

/// POST /api/otp/status — keadaan fitur persetujuan Telegram (untuk
/// tampilan menu AKUN + polling panel persetujuan). Token bot TIDAK
/// pernah dibalas utuh — hanya versi tertutupnya. v1.87: memuat juga
/// `status` permintaan aktif ("pending" | "approved" | "rejected" | null)
/// dan `requestId`-nya — frontend memakainya untuk tahu kapan tombol
/// APPROVE/REJECT sudah ditekan pemilik.
pub(super) fn api_otp_status(state: &AppState) -> Reply {
    let cfg = state.cfg.lock().unwrap().clone();
    let enabled = !cfg.otp_bot_token.trim().is_empty() && !cfg.otp_chat_id.trim().is_empty();
    let (sisa, status, id) = {
        let s = state.otp.lock().unwrap();
        let now = crate::timefmt::now_ms();
        (
            s.pending(now),
            s.status(now),
            s.id_aktif(),
        )
    };
    let mut j = json!({
        "enabled": enabled,
        "botTokenMasked": crate::otp::mask_token(&cfg.otp_bot_token),
        "chatId": cfg.otp_chat_id,
        "pending": sisa.is_some(),
        "secondsLeft": sisa.unwrap_or(0),
        "ttlSeconds": crate::otp::OTP_TTL_MS / 1000,
        "status": status,
    });
    if let Some(id) = id {
        j["requestId"] = serde_json::Value::String(id);
    }
    Reply::ok_json(j)
}

/// Baca angka u64 dari variabel lingkungan (fallback ke bawaan) — dipakai
/// pengaturan jeda anti-spam OTP khusus uji otomatis CI.
pub(super) fn env_u64(nama: &str, bawaan: u64) -> u64 {
    std::env::var(nama).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(bawaan)
}

/// POST /api/otp/config {botToken, chatId, role?} — simpan / nonaktifkan
/// konfigurasi persetujuan Telegram. v1.84/v1.87: HANYA ADMIN (sesi login
/// dengan role "admin", tombol PENGATURAN di menu akun) yang boleh
/// menyimpan — permintaan lain ditolak 403 AdminOnly. Bila fitur SUDAH
/// aktif, SETIAP perubahan (termasuk menonaktifkan) tetap wajib persetujuan
/// yang sudah DISETUJUI lewat tombol Telegram (tanpa input kode —
/// operator tidak bisa mematikan proteksi diam-diam, dan admin pun harus
/// menekan APPROVE pada Telegram-nya sendiri). Pengaturan pertama kali
/// bebas (belum ada yang dilindungi). Pemulihan darurat bila Telegram
/// terkunci: sunting config.json saat aplikasi tertutup.
pub(super) fn api_otp_config(state: &AppState, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct CfgBody {
        #[serde(default, rename = "botToken")]
        bot_token: String,
        #[serde(default, rename = "chatId")]
        chat_id: String,
    }
    // v2.99 (blueprint T3): hanya SESI ADMIN backend — role JSON diabaikan.
    if let Some(r) = sesi_admin_guard(state, body) {
        return r;
    }
    let b: CfgBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let tok = b.bot_token.trim().to_string();
    let chat = b.chat_id.trim().to_string();
    let aktif = !tok.is_empty() && !chat.is_empty();
    if !aktif && !(tok.is_empty() && chat.is_empty()) {
        return err_reply(&ApiError::bad_request(
            "Token bot dan chat id Telegram harus keduanya terisi (mengaktifkan persetujuan) atau keduanya kosong (menonaktifkan).",
        ));
    }
    if aktif && !tok.contains(':') {
        return err_reply(&ApiError::bad_request(
            "Token bot Telegram tidak valid — bentuknya <angka>:<huruf-angka>, salin utuh dari @BotFather.",
        ));
    }
    // proteksi: mengubah konfigurasi yang SUDAH aktif butuh persetujuan
    // yang sudah DISETUJUI (tombol APPROVE di Telegram — tanpa input kode)
    if state.otp_enabled() {
        let now = crate::timefmt::now_ms();
        if let Err(e) = state.otp.lock().unwrap().ambil_disetujui(now) {
            state.log_line(
                "warn",
                &format!(
                    "Perubahan konfigurasi persetujuan DITOLAK: persetujuan tidak sah ({})",
                    e.code
                ),
            );
            return err_reply(&e);
        }
    }
    state.set_otp_config(&tok, &chat);
    state.log_line(
        "info",
        if aktif {
            "Konfigurasi persetujuan Telegram disimpan — pembaruan oleh OPERATOR kini hanya jalan setelah tombol APPROVE ditekan"
        } else {
            "Konfigurasi persetujuan Telegram DINONAKTIFKAN — pembaruan tidak lagi meminta persetujuan"
        },
    );
    Reply::ok_json(json!({
        "enabled": aktif,
        "botTokenMasked": crate::otp::mask_token(&tok),
        "chatId": chat,
    }))
}

/// POST /api/otp/request {user?, fromVersion?, toVersion?} — v1.87: kirim
/// pesan PERSETUJUAN ber-TOMBOL ke Telegram pemilik: pesan hanya memuat
/// tombol [APPROVE] [REJECT] — TIDAK ADA kode untuk diketik (permintaan
/// pemilik: "UNTUK OTP JANGAN DIBUAT INPUT, BUAT PESAN PADA TELEGRAM HANYA
/// TOMBOL APPROVE/REJECT"). Host lalu menunggu tombol ditekan lewat
/// thread polling getUpdates; frontend memantau /api/otp/status.
/// Jeda anti-spam 30 detik; persetujuan berlaku 5 menit, sekali pakai.
/// Bila pengiriman Telegram gagal, permintaan DIBATALKAN.
pub(super) fn api_otp_request(state: &AppState, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct ReqBody {
        #[serde(default)]
        user: String,
        #[serde(default, rename = "fromVersion")]
        from_version: String,
        #[serde(default, rename = "toVersion")]
        to_version: String,
    }
    let b: ReqBody = parse_body(body).unwrap_or_default();
    let (tok, chat) = {
        let cfg = state.cfg.lock().unwrap().clone();
        (
            cfg.otp_bot_token.trim().to_string(),
            cfg.otp_chat_id.trim().to_string(),
        )
    };
    if tok.is_empty() || chat.is_empty() {
        return err_reply(&ApiError::bad_request(
            "Persetujuan Telegram belum dikonfigurasi \u{2014} admin membuka tombol PENGATURAN (khusus admin, menu akun) dan mengisi token bot + chat id terlebih dulu.",
        ));
    }
    let now = crate::timefmt::now_ms();
    let interval = env_u64("BLI_OTP_TEST_INTERVAL_MS", crate::otp::OTP_MIN_INTERVAL_MS);
    // mode uji otomatis (CI): id permintaan deterministik, tanpa jaringan
    // Telegram — tombol ditekan lewat /api/otp/test-keputusan.
    let kode_uji = std::env::var("BLI_OTP_TEST_CODE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let id = if let Some(k) = kode_uji.clone() { k } else { crate::otp::generate_id() };
    if let Err(e) = state.otp.lock().unwrap().issue_dengan_id(id.clone(), now, interval) {
        return err_reply(&e);
    }
    if kode_uji.is_some() {
        state
            .log_line("info", "Permintaan persetujuan terbit (MODE UJI otomatis — tanpa kirim Telegram, tombol via /api/otp/test-keputusan)");
        return Reply::ok_json(json!({
            "ok": true,
            "via": "test",
            "sentTo": chat,
            "requestId": id,
            "expiresInSeconds": crate::otp::OTP_TTL_MS / 1000,
        }));
    }
    let pesan = crate::otp::pesan_persetujuan(&b.user, &b.from_version, &b.to_version);
    match crate::otp::send_telegram_persetujuan(&tok, &chat, &pesan, &id) {
        Ok((chat_dari_telegram, message_id)) => {
            {
                let mut s = state.otp.lock().unwrap();
                s.set_telegram_info(&chat_dari_telegram, message_id);
            }
            // thread latar: tunggu tombol APPROVE/REJECT ditekan pemilik
            {
                let otp_arc = state.otp.clone();
                let tok2 = tok.clone();
                let id2 = id.clone();
                std::thread::spawn(move || {
                    crate::otp::poll_persetujuan(tok2, otp_arc, id2);
                });
            }
            let pemohon = if b.user.is_empty() { "?" } else { &b.user };
            state.log_line(
                "info",
                &format!(
                    "Pesan persetujuan ber-tombol APPROVE/REJECT dikirim ke Telegram chat {} (permintaan oleh {}) — menunggu tombol ditekan",
                    chat, pemohon
                ),
            );
            Reply::ok_json(json!({
                "ok": true,
                "via": "telegram",
                "sentTo": chat,
                "requestId": id,
                "expiresInSeconds": crate::otp::OTP_TTL_MS / 1000,
            }))
        }
        Err(e) => {
            state.otp.lock().unwrap().clear();
            state.log_line("error", &format!("Gagal kirim pesan persetujuan ke Telegram: {}", e));
            err_reply(&ApiError {
                status: 502,
                code: "OtpSendFailed",
                message: format!(
                    "Pesan persetujuan gagal terkirim ke Telegram: {}. Periksa token bot / chat id / koneksi internet.",
                    e
                ),
            })
        }
    }
}

/// POST /api/otp/test-keputusan {keputusan:"approve"|"reject"} — v1.87:
/// tekan tombol APPROVE/REJECT dari sisi UJI (CI). Endpoint ini HANYA
/// aktif bila aplikasi berjalan dengan BLI_OTP_TEST_CODE (mode uji
/// otomatis) — di produksi selalu 404. Jalur yang sama persis dengan
/// tombol Telegram asli (OtpStore::tekan_tombol).
pub(super) fn api_otp_test_keputusan(state: &AppState, body: &[u8]) -> Reply {
    if std::env::var("BLI_OTP_TEST_CODE").unwrap_or_default().trim().is_empty() {
        return Reply::Json(
            404,
            json!({ "error": "Endpoint tidak dikenal", "code": "UnknownError" }),
        );
    }
    #[derive(Deserialize, Default)]
    struct PutusanBody {
        #[serde(default)]
        keputusan: String,
    }
    let b: PutusanBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let setuju = match b.keputusan.trim().to_ascii_lowercase().as_str() {
        "approve" | "setuju" => true,
        "reject" | "tolak" => false,
        lain => {
            return err_reply(&ApiError::bad_request(format!(
                "keputusan harus 'approve' atau 'reject' — dapat '{}'",
                lain
            )))
        }
    };
    let now = crate::timefmt::now_ms();
    let hasil = {
        let mut s = state.otp.lock().unwrap();
        let id = match s.id_aktif() {
            Some(i) => i,
            None => {
                return err_reply(&ApiError {
                    status: 404,
                    code: "OtpRequired",
                    message: "Belum ada permintaan persetujuan aktif.".into(),
                })
            }
        };
        s.tekan_tombol(&id, setuju, now)
    };
    match hasil {
        Ok(_) => {
            let st = state.otp.lock().unwrap().status(now);
            state.log_line(
                "info",
                &format!(
                    "(MODE UJI) tombol {} ditekan — status persetujuan: {}",
                    if setuju { "APPROVE" } else { "REJECT" },
                    st.unwrap_or("-")
                ),
            );
            Reply::ok_json(json!({ "ok": true, "status": st }))
        }
        Err(e) => err_reply(&e),
    }
}

/// POST /api/otp/test {role?} — kirim pesan uji ke chat Telegram tujuan
/// (memastikan token bot & chat id benar SEBELUM berpegang padanya untuk
/// persetujuan pembaruan). Tidak menerbitkan permintaan. v1.84: HANYA ADMIN.
pub(super) fn api_otp_test(state: &AppState, body: &[u8]) -> Reply {
    // v2.99 (blueprint T3): hanya SESI ADMIN backend — role JSON diabaikan.
    if let Some(r) = sesi_admin_guard(state, body) {
        return r;
    }
    #[derive(Deserialize, Default)]
    struct TestBody {}
    let _b: TestBody = parse_body(body).unwrap_or_default();
    let (tok, chat) = {
        let cfg = state.cfg.lock().unwrap().clone();
        (
            cfg.otp_bot_token.trim().to_string(),
            cfg.otp_chat_id.trim().to_string(),
        )
    };
    if tok.is_empty() || chat.is_empty() {
        return err_reply(&ApiError::bad_request(
            "Isi lalu simpan token bot + chat id Telegram dulu.",
        ));
    }
    let pesan = "Tes koneksi OTP \u{2014} Bli (NPB NYELL): pengaturan Telegram BENAR. \
                 Kode OTP persetujuan pembaruan akan dikirim ke chat ini.";
    match crate::otp::send_telegram(&tok, &chat, pesan) {
        Ok(()) => {
            state.log_line("info", "Uji kirim Telegram OTP BERHASIL");
            Reply::ok_json(json!({ "ok": true }))
        }
        Err(e) => {
            state.log_line("error", &format!("Uji kirim Telegram OTP gagal: {}", e));
            err_reply(&ApiError {
                status: 502,
                code: "OtpSendFailed",
                message: e,
            })
        }
    }
}

