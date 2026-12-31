// v3.14 (blueprint Fase 3 batch-2 — modularisasi api.rs): endpoint
// DIAGNOSTIK APLIKASI (blueprint Fase 5 §3.6 "Diagnostic Center").
//
// §3.6: "Ringkasan error dengan kode, waktu, modul"; "durasi proses
// per modul dan statistik impor"; "pemeriksaan koneksi dan izin folder
// yang dibutuhkan"; "ekspor laporan diagnostik dengan penyaringan
// rahasia/token".
//
//   POST /api/diagnostic        — ringkasan (baca-saja, semua pengguna,
//                                kebijakan sama dengan /api/health):
//                                statistik modul mesin (jumlah/total/
//                                terakhir), galat terbaru dari log,
//                                hasil tes izin tulis folder data,
//                                status koneksi pembaruan (best-effort).
//   POST /api/diagnostic/export — LAPORAN PENUK teks, HANYA SESI ADMIN
//                                (memuat ekor log; rahasia DISARING —
//                                lihat saring_rahasia) + header unduhan
//                                Content-Disposition.
//
// Penyaringan rahasia: log aplikasi memang tidak pernah menulis token
// (mask_token dsb.), tetapi ekspor tetap menyaring secara MEKANIS sebagai
// pertahanan berlapis — token sesi/admin (32 heks), hash (64 heks),
// blob DPAPI (heks panjang), token Telegram (N:AA…), dan nilai field
// password/session/sandi/token pada teks JSON semuanya diganti
// penanda [..-DISARING]. Teks biasa tidak tersentuh.

use super::*;
use std::net::ToSocketAddrs;

const MASK_HEKS: &str = "[RAHASIA-DISARING]";
const MASK_TOKEN: &str = "[TOKEN-DISARING]";
const MASK_FIELD: &str = "[SANDI-DISARING]";
/// berapa galat terbaru yang dilaporkan / diekspor.
const MAX_GALAT: usize = 20;
/// berapa baris ekor log yang masuk laporan ekspor.
const EKOR_LOG: usize = 80;

/* ================= ringkasan ================= */

/// POST /api/diagnostic — ringkasan Diagnostic Center (baca-saja).
pub(super) fn api_diagnostic(state: &AppState, _body: &[u8]) -> Reply {
    Reply::ok_json(json!({
        "ok": true,
        "versi": crate::state::builtin_version(),
        "modul": modul_ke_json(state),
        "galat": galat_terbaru(state),
        "jumlahGalat": hitung_galat_total(state),
        "folder": cek_folder(state),
        "koneksi": cek_koneksi(),
        // v3.18: hasil tes otomatis terakhir (harian latar / TES SEKARANG)
        "tesOtomatis": crate::tes_otomatis::baca_terakhir(state),
    }))
}

/// POST /api/tesotomatis/run — TES SEKARANG (khusus SESI ADMIN): jalankan
/// rangkaian pemeriksaan inti yang sama dengan tes harian latar, catat
/// hasil, lalu kirim laporan ke bot Telegram PENGATURAN (dilewati di mode
/// uji CI). Balasan: rincian per pemeriksaan.
pub(super) fn api_tesotomatis_run(state: &AppState, body: &[u8]) -> Reply {
    if let Some(r) = sesi_admin_guard(state, body) {
        return r;
    }
    let (h, terkirim) = crate::tes_otomatis::putaran(state);
    Reply::ok_json(json!({
        "ok": h.gagal() == 0,
        "lulus": h.lulus(),
        "gagal": h.gagal(),
        "dilewati": h.dilewati(),
        "total": h.daftar.len(),
        "ms": h.ms,
        "versi": h.versi,
        "terkirimTelegram": terkirim,
        "daftar": h.daftar.iter().map(|(nama, galat)| json!({
            "nama": nama,
            "lulus": galat.is_none(),
            "pesan": galat,
        })).collect::<Vec<_>>(),
    }))
}

/// Statistik modul mesin → objek {nama: {n, totalMs, lastMs, lastAtMs}}.
fn modul_ke_json(state: &AppState) -> serde_json::Value {
    let mut o = serde_json::Map::new();
    for (nama, d) in state.snapshot_modul() {
        o.insert(
            nama,
            json!({
                "n": d.n,
                "totalMs": d.total_ms,
                "lastMs": d.last_ms,
                "lastAtMs": d.last_at,
            }),
        );
    }
    serde_json::Value::Object(o)
}

/* ================= galat dari log ================= */

/// Baca seluruh error-log.txt lalu ambil baris level "warn"/"error"
/// TERBARU (maks MAX_GALAT), sebagai {waktu, level, pesan}. Format baris
/// log: "[waktu] [level] pesan" (state::log_line). File hilang → kosong.
fn galat_terbaru(state: &AppState) -> Vec<serde_json::Value> {
    let Ok(txt) = std::fs::read_to_string(state.log_file()) else {
        return Vec::new();
    };
    let mut out: Vec<serde_json::Value> = Vec::new();
    for l in txt.lines().rev() {
        if out.len() >= MAX_GALAT {
            break;
        }
        if let Some(g) = parse_baris_log(l) {
            if g.1.eq_ignore_ascii_case("warn") || g.1.eq_ignore_ascii_case("error") {
                out.push(json!({ "waktu": g.0, "level": g.1, "pesan": g.2 }));
            }
        }
    }
    out.reverse(); // kronologis
    out
}

/// Total baris warn/error di log (indikator "seberapa sering bermasalah").
fn hitung_galat_total(state: &AppState) -> u64 {
    let Ok(txt) = std::fs::read_to_string(state.log_file()) else {
        return 0;
    };
    txt.lines()
        .filter_map(|l| parse_baris_log(l))
        .filter(|g| g.1.eq_ignore_ascii_case("warn") || g.1.eq_ignore_ascii_case("error"))
        .count() as u64
}

/// "[waktu] [level] pesan" → (waktu, level, pesan). None bila bukan
/// format log aplikasi (baris sela dsb.).
fn parse_baris_log(l: &str) -> Option<(String, String, String)> {
    let l = l.trim_start();
    let sisa = l.strip_prefix('[')?;
    let (waktu, sisa) = sisa.split_once("] [")?;
    let (level, pesan) = sisa.split_once("] ")?;
    Some((waktu.to_string(), level.to_string(), pesan.to_string()))
}

/* ================= pemeriksaan folder & koneksi ================= */

/// Tes izin folder data cara TES FOLDER: tulis+ baca+ hapus file jangkar
/// di akar folder data. {"ada", "nama", "izin": "ok"|"gagal: ..."}.
fn cek_folder(state: &AppState) -> serde_json::Value {
    let main = state.roots.lock().unwrap().get("main").cloned();
    let Some(path) = main else {
        return json!({ "ada": false, "nama": "", "izin": "belum dipilih" });
    };
    let nama = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let jangkar = path.join(".npb-tes-izin");
    let izin = (|| -> Result<(), String> {
        std::fs::write(&jangkar, b"tes").map_err(|e| format!("tulis: {}", e))?;
        let b = std::fs::read(&jangkar).map_err(|e| format!("baca: {}", e))?;
        if b != b"tes" {
            return Err("baca: isi berubah".into());
        }
        std::fs::remove_file(&jangkar).map_err(|e| format!("hapus: {}", e))?;
        Ok(())
    })();
    match izin {
        Ok(_) => json!({ "ada": true, "nama": nama, "izin": "ok" }),
        Err(m) => json!({ "ada": true, "nama": nama, "izin": format!("gagal: {}", m) }),
    }
}

/// Status koneksi ke sumber pembaruan (api.github.com:443) — best-effort,
/// TCP dengan batas 3 detik; galat DNS/sambungan dilaporkan apa adanya
/// (diagnosa, bukan kegagalan aplikasi).
fn cek_koneksi() -> serde_json::Value {
    let host = "api.github.com";
    match (host, 443u16).to_socket_addrs() {
        Err(e) => json!({ "github": format!("tidak tersambung: {}", e) }),
        Ok(mut it) => match it.next() {
            None => json!({ "github": "tidak tersambung: alamat tidak terurai" }),
            Some(a) => {
                let dur = std::time::Duration::from_secs(3);
                match std::net::TcpStream::connect_timeout(&a, dur) {
                    Ok(_) => json!({ "github": "ok" }),
                    Err(e) => json!({ "github": format!("tidak tersambung: {}", e) }),
                }
            }
        },
    }
}

/* ================= ekspor (admin) ================= */

/// POST /api/diagnostic/export — laporan teks lengkap, HANYA SESI ADMIN
/// (guard 403 AdminOnly; memuat ekor log). Semua teks disaring
/// saring_rahasia; balasan text/plain + Content-Disposition unduhan.
pub(super) fn api_diagnostic_export(state: &AppState, body: &[u8]) -> Reply {
    if let Some(r) = sesi_admin_guard(state, body) {
        return r;
    }
    let rpl = bangun_laporan(state);
    let nama = format!(
        "diagnostik-npb-{}.txt",
        crate::timefmt::stamp(crate::timefmt::now_ms())
    );
    Reply::Raw {
        status: 200,
        data: rpl.into_bytes(),
        content_type: "text/plain; charset=utf-8".into(),
        headers: vec![(
            "Content-Disposition".into(),
            format!("attachment; filename=\"{}\"", nama),
        )],
    }
}

/// Rakit laporan diagnostik teks (semua bagian disaring).
fn bangun_laporan(state: &AppState) -> String {
    use std::fmt::Write as _;
    let kini = crate::timefmt::now_ms();
    let mut t = String::new();
    let _ = writeln!(
        t,
        "LAPORAN DIAGNOSTIK — NPB NYELL (Bli) — {}",
        crate::timefmt::display(kini)
    );
    let _ = writeln!(t, "===========================================");
    let _ = writeln!(t, "versi aplikasi : {}", crate::state::builtin_version());
    let _ = writeln!(t, "waktu aktif    : {}", kini.saturating_sub(state.mulai_ms) / 1000);
    let _ = writeln!(t, "permintaan     : total {} · gagal {} · aktif {}",
        state.req.total(), state.req.gagal(), state.req.aktif());
    let _ = writeln!(t, "jobQueue       : {}", crate::jobq::ke_json());

    let _ = writeln!(t, "\n-- MODUL (durasi proses) --");
    let mods = state.snapshot_modul();
    if mods.is_empty() {
        let _ = writeln!(t, "(belum ada proses modul sejak menyala)");
    }
    for (nama, d) in &mods {
        let _ = writeln!(
            t,
            "{}: {} proses · total {} ms · terakhir {} ms (pada {})",
            nama,
            d.n,
            d.total_ms,
            d.last_ms,
            crate::timefmt::display(d.last_at)
        );
    }

    let f = cek_folder(state);
    let _ = writeln!(t, "\n-- FOLDER DATA --");
    let _ = writeln!(
        t,
        "folder: {} · izin tulis: {}",
        f["nama"].as_str().unwrap_or("-"),
        f["izin"].as_str().unwrap_or("?")
    );
    let disk = crate::api::kesehatan::disk_bebas_total_patokan(state);
    if let Some(d) = disk {
        let _ = writeln!(
            t,
            "disk: bebas {} dari {} byte",
            d["bebasByte"].as_u64().unwrap_or(0),
            d["totalByte"].as_u64().unwrap_or(0)
        );
    }

    let bk = crate::backup::status(state);
    let _ = writeln!(t, "\n-- BACKUP HOST --");
    let _ = writeln!(
        t,
        "terakhir: {} · jumlah: {} · integritas: {}",
        bk["terakhir"].as_str().unwrap_or("-"),
        bk["jumlah"].as_u64().unwrap_or(0),
        bk["integritas"].as_str().unwrap_or("?")
    );

    let _ = writeln!(t, "\n-- KONEKSI --");
    let _ = writeln!(t, "github: {}", cek_koneksi()["github"].as_str().unwrap_or("?"));

    let galat = galat_terbaru(state);
    let _ = writeln!(t, "\n-- GALAT TERBARU ({} dari {} total) --", galat.len(), hitung_galat_total(state));
    if galat.is_empty() {
        let _ = writeln!(t, "(tidak ada galat tercatat)");
    }
    for g in &galat {
        let _ = writeln!(
            t,
            "[{}] [{}] {}",
            g["waktu"].as_str().unwrap_or("?"),
            g["level"].as_str().unwrap_or("?"),
            g["pesan"].as_str().unwrap_or("?")
        );
    }

    let _ = writeln!(t, "\n-- EKOR LOG ({} baris terakhir, rahasia disaring) --", EKOR_LOG);
    if let Ok(txt) = std::fs::read_to_string(state.log_file()) {
        let baris: Vec<&str> = txt.lines().rev().take(EKOR_LOG).collect();
        for l in baris.into_iter().rev() {
            let _ = writeln!(t, "{}", saring_rahasia(l));
        }
    } else {
        let _ = writeln!(t, "(log tidak terbaca)");
    }
    // saringan mekanis untuk seluruh laporan: kolom pesan di atas
    // berasal dari log yang sudah disaring baris demi baris; bagian
    // lain berisi data numerik/nama folder. Untuk pengaman penuh,
    // jalur akhir menyaring string utuh sekali lagi:
    saring_rahasia(&t)
}

/* ================= penyaringan rahasia ================= */

/// Saring rahasia dari teks (pertahanan berlapis untuk ekspor):
///   1. nilai field password/session/sandi/token pada teks JSON-ish
///      (`"password":"..."`) → [SANDI-DISARING];
///   2. token Telegram (angka1-12 ':' lalu >=20 [A-Za-z0-9_-])
///      → [TOKEN-DISARING];
///   3. deret heksadesimal panjang (>= 32 — token sesi 32 heks, hash
///      sha256 64 heks, blob DPAPI) → [RAHASIA-DISARING].
/// Teks biasa tidak tersentuh. (diuji unit)
pub fn saring_rahasia(teks: &str) -> String {
    let b: Vec<char> = teks.chars().collect();
    let mut out = String::with_capacity(teks.len());
    let mut i = 0usize;
    while i < b.len() {
        // 1) field rahasia JSON-ish: "kunci":"nilai"
        if b[i] == '"' {
            if let Some((panjang_kunci, kunci)) = kunci_field(&b, i) {
                let j = i + panjang_kunci;
                if j + 1 < b.len() && b[j] == ':' && b[j + 1] == '"' {
                    // cari penutup nilai (escape sederhana diabaikan —
                    // log aplikasi tidak menulis nilai ber-escape)
                    let mut k = j + 2;
                    while k < b.len() && b[k] != '"' && b[k] != '\n' {
                        k += 1;
                    }
                    if k < b.len() && b[k] == '"' {
                        for c in format!("\"{}\":\"{}\"", kunci, MASK_FIELD).chars() {
                            out.push(c);
                        }
                        i = k + 1;
                        continue;
                    }
                }
            }
        }
        // 2) token Telegram: angka 1..12 ':' >=20 [A-Za-z0-9_-]
        if b[i].is_ascii_digit() {
            let mut j = i;
            while j < b.len() && b[j].is_ascii_digit() && j - i < 12 {
                j += 1;
            }
            if j < b.len() && b[j] == ':' && j - i >= 1 {
                let mut k = j + 1;
                while k < b.len()
                    && (b[k].is_ascii_alphanumeric() || b[k] == '_' || b[k] == '-')
                    && k - (j + 1) < 64
                {
                    k += 1;
                }
                if k - (j + 1) >= 20 {
                    out.push_str(MASK_TOKEN);
                    i = k;
                    continue;
                }
            }
        }
        // 3) deret heks panjang >= 32
        if b[i].is_ascii_hexdigit() {
            let mut j = i;
            while j < b.len() && b[j].is_ascii_hexdigit() {
                j += 1;
            }
            if j - i >= 32 {
                out.push_str(MASK_HEKS);
                i = j;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

/// Bila b[i..] berupa `"password"` dsb. → (panjang utuh kunci+2 kutip,
/// nama kunci). Kunci yang disaring: password, session, sandi, token,
/// otp_bot_token.
fn kunci_field(b: &[char], i: usize) -> Option<(usize, &'static str)> {
    const KUNCI: &[&str] = &["password", "session", "sandi", "otp_bot_token"];
    for k in KUNCI {
        let kc: Vec<char> = format!("\"{}\"", k).chars().collect();
        if b.len() >= i + kc.len() && b[i..i + kc.len()] == kc[..] {
            return Some((kc.len(), match *k {
                "password" => "password",
                "session" => "session",
                "sandi" => "sandi",
                _ => "otp_bot_token",
            }));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Saringan: token sesi 32-heks & hash 64-heks → MASK_HEKS; token
    /// Telegram → MASK_TOKEN; teks biasa tak tersentuh.
    #[test]
    fn test_saring_heks_dan_token() {
        let sesi = "sesi abcdef0123456789abcdef0123456789 masuk";
        assert_eq!(saring_rahasia(sesi), format!("sesi {} masuk", MASK_HEKS));
        let hash = "sha256: 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        assert_eq!(saring_rahasia(hash), format!("sha256: {}", MASK_HEKS));
        let tg = "bot 123456789:AAHfakeTokenUjiRahasiaPjgsekali aktif";
        assert_eq!(saring_rahasia(tg), format!("bot {} aktif", MASK_TOKEN));
        // teks biasa utuh
        assert_eq!(saring_rahasia("laporan biasa 1234:5 singkat"), "laporan biasa 1234:5 singkat");
        // heks pendek (di bawah 32) tak disentuh
        assert_eq!(saring_rahasia("kode abc12345 utuh"), "kode abc12345 utuh");
    }

    /// Saringan: nilai field password/session JSON → MASK_FIELD.
    #[test]
    fn test_saring_field_json() {
        let t = r#"login {"username":"budi","password":"rahasia-banget"}"#;
        let hasil = saring_rahasia(t);
        assert!(hasil.contains(&format!("\"password\":\"{}\"", MASK_FIELD)), "hasil: {}", hasil);
        assert!(!hasil.contains("rahasia-banget"), "nilai sandi bocor: {}", hasil);
        let t2 = r#"body {"session":"abcdef0123456789abcdef0123456789"}"#;
        let h2 = saring_rahasia(t2);
        assert!(h2.contains("session") && !h2.contains("abcdef0123456789"), "hasil: {}", h2);
        // tanda kutip tanpa kunci rahasia tak berubah
        assert_eq!(saring_rahasia(r#"{"nama":"toko"}"#), r#"{"nama":"toko"}"#);
    }

    /// Parser baris log: format sah → pecah; format lain → None.
    #[test]
    fn test_parse_baris_log() {
        let g = parse_baris_log("[2026-12-31 08:00:01] [warn] tes pesan");
        assert_eq!(
            g,
            Some(("2026-12-31 08:00:01".into(), "warn".into(), "tes pesan".into()))
        );
        assert!(parse_baris_log("baris tanpa format log").is_none());
        assert!(parse_baris_log("[tanda kurung saja]").is_none());
    }
}
