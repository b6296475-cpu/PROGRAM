// v3.14 (blueprint Fase 3 batch-2 — modularisasi api.rs): endpoint SESI BACKEND (auth/login, auth/logout).
// Dipindah APA ADANYA dari src/api/mod.rs — tanpa perubahan perilaku
// (fungsi jadi pub(super) agar router mod.rs dapat memanggil; dijaga
// uji regresi penuh 29 suite).
use super::*;

/// POST /api/auth/login {username, password} — verifikasi kredensial di
/// BACKEND (akun\pengguna.json FOLDER DATA + akun tertanam; sandi = rantai
/// sha256 3000 putaran persis frontend) lalu terbitkan token sesi.
/// Balasan: {ok, session, role, user, nama} atau 403 AuthError.
pub(super) fn api_auth_login(state: &AppState, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct LoginBody {
        #[serde(default)]
        username: String,
        #[serde(default)]
        password: String,
    }
    let b: LoginBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    match crate::auth::login(state, b.username.trim(), &b.password) {
        Ok((token, sesi)) => {
            state.log_line(
                "info",
                &format!("LOGIN backend ok: {} ({})", sesi.user, sesi.role),
            );
            Reply::ok_json(json!({
                "ok": true, "session": token, "role": sesi.role,
                "user": sesi.user, "nama": sesi.nama,
            }))
        }
        Err(m) => {
            state.log_line("warn", &format!("LOGIN backend GAGAL: {}", b.username.trim()));
            Reply::Json(403, json!({ "ok": false, "error": m, "code": "AuthError" }))
        }
    }
}

/// POST /api/auth/logout — hapus sesi (token dari field `session`).
/// Idempoten: selalu {ok:true}.
pub(super) fn api_auth_logout(state: &AppState, body: &[u8]) -> Reply {
    let t = sesi_dari_body(body);
    let ada = crate::auth::logout(state, &t);
    if ada {
        state.log_line("info", "LOGOUT backend: sesi dihapus");
    }
    Reply::ok_json(json!({ "ok": true }))
}

