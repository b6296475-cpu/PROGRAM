// v3.18 — TES OTOMATIS HARIAN (permintaan pemilik: "buatkan program tes
// otomatis pada aplikasi yang dimana setiap harinya program dites
// otomatis dilatar belakang setiap hari 1 kali dan melaporkannya pada
// bot tele").
//
// Cara kerja (cermin pola backup harian v3.12 — thread latar menyala
// bersama server):
//   * tunggu 1 menit setelah menyala (tidak berebut dengan deteksi
//     alat/server yang sibuk), lalu periksa GANTI HARI tiap jam;
//   * sekali per hari kalender: jalankan PENGECHECKAN INTI aplikasi
//     (mesin + keamanan + penyimpanan — lihat daftar di bawah), catat
//     hasil ke file tes-otomatis.json (dekat config.json, atomik lewat
//     lapisan penyimpanan), lalu KIRIM RINGKASAN KE BOT TELEGRAM yang
//     sudah terpasang di PENGATURAN (bot persetujuan pembaruan — token
//     sama; otp::send_telegram). Bot belum dikonfigurasi → hasil hanya
//     di log aplikasi.
//   * TES SEKARANG manual: POST /api/tesotomatis/run (panel DIAGNOSTIK,
//     khusus admin) menjalankan rangkaian yang sama kapan pun.
//
// Yang diperiksa (inti, cepat < 1 dtk, tanpa menyentuh data pengguna —
// memakai folder sementara & vektor kecil; LINTAS PLATFORM):
//   1. lapisan penyimpanan: tulis atomik + baca balik (tanpa sisa .tmp)
//   2. sanitasi jalur: tolak "../", drive "C:", karakter NUL
//   3. rahasia DPAPI: proteksi → buka mengembalikan nilai asli
//   4. penyaring rahasia ekspor: token 32-heks diganti penanda
//   5. manifest pembaruan: SHA-256 vektor + tanda tangan terverifikasi
//   6. mesin sandi: hash rantai sha256 3000 putaran == vektor frontend
//   7. mesin DPD DOUBLE: proses 3 baris contoh → keluaran tidak kosong
//   8. stempel waktu: format YYYYMMDD-HHMMSS sah
//   9. folder data (OPSIONAL — hanya bila sudah dipilih): tulis+baca+
//      hapus file jangkar di akar folder
//
// Mode uji otomatis CI: bila env BLI_OTP_TEST_CODE terpasang (seam yang
// sama dengan fitur OTP), PENGIRIMAN Telegram dilewati — hasil tetap
// dihitung & diuji. Panic di dalam putaran ditangkap (thread hidup
// terus, dicoba lagi cek jam berikutnya).

use crate::state::AppState;
use std::path::PathBuf;

/// Nama file status terakhir (dekat config.json — pola deteksi.json).
const NAMA_STATUS: &str = "tes-otomatis.json";
/// Tunggu singkat saat startup sebelum putaran pertama.
const TUNGGU_MULAI_MS: u64 = 60_000;
/// Jeda cek ganti-hari.
const CEK_MS: u64 = 60 * 60 * 1000;

/* ================= hasil ================= */

/// Hasil satu putaran tes.
#[derive(Clone, Debug)]
pub struct HasilTes {
    /// (nama pemeriksaan, None = lulus; Some(alasan) = gagal).
    pub daftar: Vec<(String, Option<String>)>,
    pub ms: u64,
    pub tanggal: String,
    pub versi: String,
}

impl HasilTes {
    pub fn lulus(&self) -> usize {
        self.daftar.iter().filter(|d| d.1.is_none()).count()
    }
    /// Pemeriksaan opsional yang dilewati (folder belum dipilih dsb.)
    /// — BUKAN kegagalan aplikasi.
    pub fn dilewati(&self) -> usize {
        self.daftar
            .iter()
            .filter(|d| d.1.as_deref().map(|m| m.contains("dilewati")).unwrap_or(false))
            .count()
    }
    pub fn gagal(&self) -> usize {
        self.daftar.len() - self.lulus() - self.dilewati()
    }
}

fn tanggal_kini() -> String {
    let t = crate::timefmt::civil_from_ms(crate::timefmt::now_ms());
    format!("{:04}-{:02}-{:02}", t.year, t.month, t.day)
}

/* ================= pemeriksaan inti ================= */

fn cek(nama: &str, f: impl FnOnce() -> Result<(), String>) -> (String, Option<String>) {
    let r = f();
    let alasan = match r {
        Ok(_) => None,
        Err(m) => Some(m.chars().take(200).collect::<String>()),
    };
    (nama.to_string(), alasan)
}

/// Satu putaran pemeriksaan lengkap. Murni & deterministik (folder
/// sementara + vektor) — aman dipanggil kapan pun, tiap hari.
pub fn jalankan_semua(state: &AppState) -> HasilTes {
    let t0 = std::time::Instant::now();
    let mut d: Vec<(String, Option<String>)> = Vec::new();

    // 1. lapisan penyimpanan atomik
    d.push(cek("Penyimpanan atomik (tulis+baca balik)", || {
        let p = std::env::temp_dir().join(format!(
            "bli-tesoto-{}-{}.json",
            std::process::id(),
            crate::timefmt::now_ms()
        ));
        crate::store::tulis_bytes(&p, b"isi-tes-otomatis")?;
        let baca = std::fs::read(&p).map_err(|e| format!("baca balik: {}", e))?;
        std::fs::remove_file(&p).map_err(|e| format!("hapus: {}", e))?;
        if baca != b"isi-tes-otomatis" {
            return Err("isi berubah setelah ditulis".into());
        }
        Ok(())
    }));

    // 2. sanitasi jalur
    d.push(cek("Sanitasi jalur (tolak ../, drive, NUL)", || {
        use crate::paths::sanitize_rel_path;
        for jahat in ["../x", "C:\\Windows", "a\u{0}b"] {
            if sanitize_rel_path(jahat).is_ok() {
                return Err(format!("jalur berbahaya lolos: {:?}", jahat));
            }
        }
        sanitize_rel_path("folder/file.csv")
            .map_err(|e| format!("jalur sah ditolak: {}", e.message))?;
        Ok(())
    }));

    // 3. rahasia (DPAPI di Windows, identitas di tempat lain)
    d.push(cek("Rahasia istirahat (proteksi → buka)", || {
        let asli = "123456789:AAHtokenTesOtomatis";
        let simpan = crate::rahasia::proteksi(asli);
        match crate::rahasia::buka(&simpan) {
            Some(b) if b == asli => Ok(()),
            _ => Err("uji putar gagal (buka != asli)".into()),
        }
    }));

    // 4. penyaring rahasia ekspor diagnostik
    d.push(cek("Penyaring rahasia ekspor", || {
        let hasil = crate::api::saring_rahasia(
            "sesi abcdef0123456789abcdef0123456789 masuk",
        );
        if hasil.contains("abcdef0123456789") {
            return Err("token heks lolos saringan".into());
        }
        Ok(())
    }));

    // 5. manifest pembaruan: sha256 vektor + tanda tangan
    d.push(cek("Manifest pembaruan (SHA-256 + tanda tangan)", || {
        if crate::manifest::sha256_hex(b"abc")
            != "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        {
            return Err("vektor SHA-256 tidak cocok".into());
        }
        let m = crate::manifest::Manifest {
            versi: "3.18".into(),
            files: vec![crate::manifest::FileMan {
                nama: "VERSION.txt".into(),
                sha: "ab".into(),
            }],
            commit: "tes".into(),
        };
        let tanda = crate::manifest::tandatangani(&m);
        if !crate::manifest::verifikasi(&m, &tanda) {
            return Err("tanda tangan sah ditolak".into());
        }
        Ok(())
    }));

    // 6. mesin sandi (rantai sha256 3000 putaran — vektor frontend)
    d.push(cek("Mesin sandi (rantai sha256 3000 putaran)", || {
        if crate::auth::hash_pw("garam-uji-01", "rahasia-uji")
            != "5c9f2af32896403013ca78afcb3c584fb7f5689cda661e35dd7c9c17cb415bc4"
        {
            return Err("vektor hash frontend tidak cocok".into());
        }
        Ok(())
    }));

    // 7. mesin DPD DOUBLE mini
    d.push(cek("Mesin DPD DOUBLE (contoh 3 baris)", || {
        let csv = "LINE,RAK,SHELF,CELL,SUBCELL,PLU,NAMA,ID_DPD\r\n\
                   01,1,1,1,1,100,X,1\r\n\
                   01,2,1,1,1,101,Y,3\r\n\
                   02,1,1,1,1,102,Z,2\r\n";
        let out = crate::dpddup::dd_process(csv, "ListingPlanogram_tes.csv")
            .map_err(|e| format!("mesin gagal: {}", e))?;
        if out.to_json().len() < 10 {
            return Err("keluaran kosong".into());
        }
        Ok(())
    }));

    // 8. stempel waktu
    d.push(cek("Stempel waktu (format sah)", || {
        let s = crate::timefmt::stamp(crate::timefmt::now_ms());
        if s.len() != 15 || !s.chars().all(|c| c.is_ascii_digit() || c == '-') {
            return Err(format!("format aneh: {}", s));
        }
        Ok(())
    }));

    // 9. folder data (opsional — hanya bila sudah dipilih)
    let folder_ada = state.roots.lock().unwrap().get("main").cloned();
    match folder_ada {
        Some(main) => d.push(cek("Folder data (tulis+baca+hapus jangkar)", || {
            let jangkar = main.join(".npb-tes-otomatis");
            std::fs::write(&jangkar, b"tes").map_err(|e| format!("tulis: {}", e))?;
            let b = std::fs::read(&jangkar).map_err(|e| format!("baca: {}", e))?;
            std::fs::remove_file(&jangkar).map_err(|e| format!("hapus: {}", e))?;
            if b != b"tes" {
                return Err("isi jangkar berubah".into());
            }
            Ok(())
        })),
        None => d.push(("Folder data (opsional)".into(), Some("belum dipilih — dilewati".into()))),
    }

    HasilTes {
        daftar: d,
        ms: t0.elapsed().as_millis() as u64,
        tanggal: tanggal_kini(),
        versi: crate::state::builtin_version(),
    }
}

/* ================= laporan ================= */

/// Rakit teks laporan Telegram (ringkas, per baris ✓/✗).
pub fn susun_pesan(h: &HasilTes) -> String {
    use std::fmt::Write as _;
    let mut t = String::new();
    let _ = writeln!(t, "\u{1F916} TES OTOMATIS HARIAN \u{2014} NPB NYELL");
    let _ = writeln!(t, "{} \u{00b7} versi {} \u{00b7} {} dtk", h.tanggal, h.versi, h.ms as f64 / 1000.0);
    if h.gagal() == 0 {
        let tambah = if h.dilewati() > 0 {
            format!(" ({} opsional dilewati)", h.dilewati())
        } else {
            String::new()
        };
        let _ = writeln!(
            t,
            "Hasil: {}/{} LULUS \u{2705}{}",
            h.lulus(),
            h.daftar.len() - h.dilewati(),
            tambah
        );
        let _ = writeln!(t, "Semua pemeriksaan inti sehat.");
    } else {
        let _ = writeln!(
            t,
            "Hasil: {} GAGAL dari {} \u{274C}",
            h.gagal(),
            h.daftar.len()
        );
        for (nama, galat) in &h.daftar {
            if let Some(g) = galat {
                if g.contains("dilewati") {
                    continue;
                }
                let _ = writeln!(t, "\u{274C} {} \u{2014} {}", nama, g);
            }
        }
    }
    t
}

/* ================= file status ================= */

/// Jalur file status terakhir (dekat config.json — pola deteksi.json).
fn jalur_status(state: &AppState) -> PathBuf {
    state
        .config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.join(NAMA_STATUS))
        .unwrap_or_else(|| state.app_dir.join(NAMA_STATUS))
}

/// Simpan hasil terakhir (atomik; dipakai cek ganti-hari + /api/diagnostic).
fn simpan_status(state: &AppState, h: &HasilTes, terkirim: bool) {
    let v = serde_json::json!({
        "tanggal": h.tanggal,
        "versi": h.versi,
        "lulus": h.lulus(),
        "gagal": h.gagal(),
        "total": h.daftar.len(),
        "ms": h.ms,
        "terkirimTelegram": terkirim,
    });
    let _ = crate::store::tulis_json(&jalur_status(state), &v);
}

/// Baca status terakhir (None bila belum pernah jalan).
pub fn baca_terakhir(state: &AppState) -> Option<serde_json::Value> {
    crate::store::baca_json(&jalur_status(state))
}

/* ================= kirim & jalankan putaran ================= */

/// True bila mode uji otomatis CI (pengiriman nyata dilewati).
fn mode_uji() -> bool {
    std::env::var("BLI_OTP_TEST_CODE").map(|v| !v.trim().is_empty()).unwrap_or(false)
}

/// Jalankan SATU putaran + catat + kirim laporan. Kembalikan (hasil,
/// terkirim). Dipakai thread harian DAN endpoint TES SEKARANG.
pub fn putaran(state: &AppState) -> (HasilTes, bool) {
    let h = jalankan_semua(state);
    // kirim laporan ke bot Telegram PENGATURAN (bot persetujuan)
    let mut terkirim = false;
    // laporan dikirim SELALU (lulus maupun gagal — pemilik tahu aplikasi
    // dites setiap hari, bukan hanya saat bermasalah)
    let (token, chat) = {
        let c = state.cfg.lock().unwrap().clone();
        (c.otp_bot_token.trim().to_string(), c.otp_chat_id.trim().to_string())
    };
    if token.is_empty() || chat.is_empty() {
        state.log_line(
            "info",
            "TES OTOMATIS: bot Telegram belum dikonfigurasi \u{2014} hasil hanya tercatat di log aplikasi (pasang di PENGATURAN agar lapor ke bot)",
        );
    } else if mode_uji() {
        state.log_line("info", "TES OTOMATIS: mode uji \u{2014} pengiriman Telegram dilewati");
    } else {
        match crate::otp::send_telegram(&token, &chat, &susun_pesan(&h)) {
            Ok(_) => {
                terkirim = true;
                state.log_line("info", "TES OTOMATIS: laporan terkirim ke Telegram");
            }
            Err(e) => state.log_line(
                "warn",
                &format!("TES OTOMATIS: GAGAL mengirim laporan ke Telegram ({})", e),
            ),
        }
    }
    let lulus = h.lulus();
    let total = h.daftar.len();
    let gagal = h.gagal();
    let ms = h.ms;
    simpan_status(state, &h, terkirim);
    if gagal == 0 {
        state.log_line(
            "info",
            &format!("TES OTOMATIS: {}/{} lulus ({} ms) \u{2014} aplikasi sehat", lulus, total, ms),
        );
    } else {
        state.log_line(
            "warn",
            &format!(
                "TES OTOMATIS: {} dari {} pemeriksaan GAGAL ({} ms) \u{2014} lihat laporan",
                gagal, total, ms
            ),
        );
    }
    (h, terkirim)
}

/* ================= thread latar harian ================= */

/// Nyalakan thread tes otomatis harian — dipanggil sekali dari
/// server::start. Panic di dalam putaran ditangkap; cek jam berikutnya
/// mencoba lagi.
pub fn mulai(state: std::sync::Arc<AppState>) {
    let _ = std::thread::Builder::new()
        .name("bli-tes-otomatis".into())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(TUNGGU_MULAI_MS));
            loop {
                let hari = tanggal_kini();
                let sudah = baca_terakhir(&state)
                    .and_then(|v| v.get("tanggal").and_then(|t| t.as_str()).map(|s| s.to_string()))
                    .unwrap_or_default();
                // v3.22 ANTI-DOBEL: TES MALAM (penjadwal 00:00, mode diam
                // --tes-diam) "memegang" pergantian hari. Cek yang jatuh
                // pukul 00:00-00:30 MENUNDA putarannya (tidak jalan sekarang)
                // supaya aplikasi yang kebetulan terbuka tidak mengirim
                // laporan kedua; cek jam berikutnya (>= 01:xx) melihat status
                // tanggal sudah terisi oleh mode diam -> tidak dobel. Bila
                // mode diam TIDAK terpasang / komputer mati jam 00:00, status
                // belum terisi dan cek >= 01:xx tetap menjalankan tes hari
                // itu (hanya lebih awal dari biasanya).
                let menit_hari = {
                    let t = crate::timefmt::civil_from_ms(crate::timefmt::now_ms());
                    (t.hour * 60 + t.min) as u32
                };
                if hari != sudah && menit_hari >= 30 {
                    let st = state.clone();
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        putaran(&st)
                    }));
                    if r.is_err() {
                        state.log_line(
                            "warn",
                            "TES OTOMATIS: galat tak terduga saat menguji \u{2014} dicoba lagi pada cek jam berikutnya",
                        );
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(CEK_MS));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_uji() -> AppState {
        let dir = std::env::temp_dir().join(format!("bli-tesoto-u-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        AppState::new("t".into(), dir.clone(), dir.join("config.json"))
    }

    /// Semua pemeriksaan inti LULUS pada state bersih (folder data belum
    /// dipilih → pemeriksaan opsional ditandai dilewati, bukan gagal).
    #[test]
    fn test_putaran_lulus() {
        let st = state_uji();
        let (h, terkirim) = putaran(&st);
        assert_eq!(h.gagal(), 0, "ada pemeriksaan gagal: {:?}", h.daftar);
        assert!(h.lulus() >= 8, "terlalu sedikit pemeriksaan: {}", h.daftar.len());
        assert!(!terkirim, "tanpa bot terpasang tidak boleh terkirim");
        // status tersimpan + bertanggal hari ini
        let v = baca_terakhir(&st).expect("status harus tersimpan");
        assert_eq!(v["tanggal"], serde_json::json!(h.tanggal));
        assert_eq!(v["gagal"], serde_json::json!(0));
        let _ = std::fs::remove_dir_all(dir_uji(&st));
    }

    fn dir_uji(_st: &AppState) -> PathBuf {
        std::env::temp_dir().join(format!("bli-tesoto-u-{}", std::process::id()))
    }

    /// Pesan laporan: lulus → tampil "LULUS" + tidak ada baris ✗;
    /// gagal → tampil ✗ + nama pemeriksaan.
    #[test]
    fn test_susun_pesan() {
        let h = HasilTes {
            daftar: vec![
                ("A".into(), None),
                ("B".into(), None),
                ("Opsional".into(), Some("belum dipilih — dilewati".into())),
            ],
            ms: 812,
            tanggal: "2026-12-31".into(),
            versi: "v3.18".into(),
        };
        let t = susun_pesan(&h);
        assert!(t.contains("2/2 LULUS"), "pesan: {}", t);
        assert!(t.contains("1 opsional dilewati"), "pesan: {}", t);
        assert!(!t.contains("\u{274C}"), "opsional dilewati tak ikut baris gagal: {}", t);
        let h2 = HasilTes {
            daftar: vec![("Sanitasi jalur".into(), Some("jalus berbahaya lolos".into()))],
            ms: 1,
            tanggal: "2026-12-31".into(),
            versi: "v3.18".into(),
        };
        let t2 = susun_pesan(&h2);
        assert!(t2.contains("1 GAGAL"), "pesan: {}", t2);
        assert!(t2.contains("Sanitasi jalur"), "nama gagal tampil: {}", t2);
    }
}
