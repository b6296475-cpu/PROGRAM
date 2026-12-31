// v3.22 — endpoint TES MALAM OTOMATIS (panel DIAGNOSTIK, khusus admin).
//
//   POST /api/tesmalam            — status: {ok, terpasang, namaTugas, jam}
//   POST /api/tesmalam {aksi:"pasang"} — daftarkan tugas harian jam 00:00
//                                   (schtasks /Create — mode diam --tes-diam)
//   POST /api/tesmalam {aksi:"lepas"}  — hapus tugas
//
// Semua aksi lewat sesi_admin_guard (tugas menjalankan aplikasi di
// komputer ini — perubahan sistem, bukan sekadar baca). Balasan selalu
// memuat "terpasang" (kondisi terkini) supaya tombol frontend bisa
// langsung menyesuaikan label PASANG/LEPAS.

use super::*;

pub(super) fn api_tesmalam(state: &AppState, body: &[u8]) -> Reply {
    if let Some(r) = sesi_admin_guard(state, body) {
        return r;
    }
    let v: serde_json::Value = serde_json::from_slice(body).unwrap_or(serde_json::json!({}));
    let aksi = v.get("aksi").and_then(|a| a.as_str()).unwrap_or("status").trim();
    match aksi {
        "pasang" => match crate::tesmalam::pasang() {
            Ok(cmd) => {
                state.log_line("info", "TES MALAM: tugas penjadwal TERPASANG (tiap hari 00:00, mode diam)");
                Reply::ok_json(json!({
                    "ok": true,
                    "terpasang": true,
                    "perintah": cmd,
                    "namaTugas": crate::tesmalam::NAMA_TUGAS,
                    "jam": crate::tesmalam::JAM,
                }))
            }
            Err(e) => {
                state.log_line("warn", &format!("TES MALAM: gagal memasang tugas ({})", e));
                err_reply(&ApiError {
                    status: 500,
                    code: "PenjadwalGagal",
                    message: e,
                })
            }
        },
        "lepas" => match crate::tesmalam::lepas() {
            Ok(()) => {
                state.log_line("info", "TES MALAM: tugas penjadwal DILEPAS");
                Reply::ok_json(json!({
                    "ok": true,
                    "terpasang": false,
                    "namaTugas": crate::tesmalam::NAMA_TUGAS,
                    "jam": crate::tesmalam::JAM,
                }))
            }
            Err(e) => {
                state.log_line("warn", &format!("TES MALAM: gagal melepas tugas ({})", e));
                err_reply(&ApiError {
                    status: 500,
                    code: "PenjadwalGagal",
                    message: e,
                })
            }
        },
        _ => Reply::ok_json(json!({
            "ok": true,
            "terpasang": crate::tesmalam::terpasang(),
            "namaTugas": crate::tesmalam::NAMA_TUGAS,
            "jam": crate::tesmalam::JAM,
        })),
    }
}
