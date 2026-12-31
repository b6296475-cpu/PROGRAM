// v3.18 — UJI TES OTOMATIS HARIAN (permintaan pemilik: tes latar belakang
// tiap hari + laporan bot Telegram):
//   A. TES SEKARANG lewat endpoint (admin): SEMUA pemeriksaan inti lulus
//      (folder data terpasang → pemeriksaan opsional ikut dijalankan),
//      rincian per pemeriksaan dikembalikan, status tersimpan hari ini;
//   B. gerbang: tanpa sesi / operator → 403 AdminOnly;
//   C. mode uji CI (BLI_OTP_TEST_CODE terpasang): pengiriman Telegram
//      DILEWATI (terkirimTelegram=false) — tidak menyentuh jaringan;
//   D. /api/diagnostic memuat hasil tes terakhir (tanggal hari ini).
// (Thread latar harian memakai pola yang sama dengan backup harian
// v3.12 — sudah teruji di backup_flow; putarannya = fungsi yang diuji
// endpoint ini.)

mod common;

use common::{PassFail, Server};
use serde_json::json;

#[test]
fn uji_tes_otomatis() {
    let mut pf = PassFail::new();
    let test_dir = std::env::temp_dir().join(format!(
        "bli-to-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let app = test_dir.join("app");
    let main = test_dir.join("datautama");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(&main).unwrap();
    std::fs::write(
        &test_dir.join("config.json"),
        json!({ "folder": main.to_string_lossy() }).to_string(),
    )
    .unwrap();
    // mode uji: pengiriman Telegram dilewati (seam yang sama dengan OTP)
    let mut srv = Server::spawn_di("tesoto", &test_dir, &app, &[("BLI_OTP_TEST_CODE", "424242")]);
    let ses_adm = srv.sesi_admin();
    let ses_op = srv.sesi_operator();

    println!("== A. TES SEKARANG (admin): semua pemeriksaan inti lulus ==");
    let r = srv.jpost("tesotomatis/run", &srv.bs("{}", &ses_adm));
    pf.cek(r.status == 200, &format!("run 200 ({})", r.status), &format!("run: {} {}", r.status, r.text()));
    let h = r.json();
    pf.cek(h["ok"] == json!(true), &format!("ok=true — {} lulus", h["lulus"]), &format!("ada gagal: {}", r.text()));
    pf.cek(
        h["gagal"] == json!(0) && h["dilewati"] == json!(0),
        &format!("0 gagal, 0 dilewati (folder data terpasang → 9/9 dijalankan: {}/{})", h["lulus"], h["total"]),
        &format!("gagal/dilewati: {} / {}", h["gagal"], h["dilewati"]),
    );
    pf.cek(h["total"].as_u64() == Some(9), &format!("total 9 pemeriksaan ({})", h["total"]), &format!("total: {}", h["total"]));
    let daftar = h["daftar"].as_array().cloned().unwrap_or_default();
    for wajib in [
        "Penyimpanan atomik (tulis+baca balik)",
        "Sanitasi jalur (tolak ../, drive, NUL)",
        "Rahasia istirahat (proteksi \u{2192} buka)",
        "Manifest pembaruan (SHA-256 + tanda tangan)",
        "Mesin sandi (rantai sha256 3000 putaran)",
        "Mesin DPD DOUBLE (contoh 3 baris)",
        "Folder data (tulis+baca+hapus jangkar)",
    ] {
        pf.cek(
            daftar.iter().any(|d| d["nama"] == json!(wajib)),
            &format!("pemeriksaan \"{}\" ada", &wajib[..24]),
            &format!("pemeriksaan {} tidak ada di daftar", &wajib[..24]),
        );
    }

    println!("== B. gerbang: tanpa sesi / operator -> 403 AdminOnly ==");
    let r = srv.jpost("tesotomatis/run", "{}");
    pf.cek(
        r.status == 403 && r.ada("AdminOnly"),
        "tanpa sesi -> 403 AdminOnly",
        &format!("tanpa sesi: {} {}", r.status, r.text()),
    );
    let r = srv.jpost("tesotomatis/run", &srv.bs("{}", &ses_op));
    pf.cek(
        r.status == 403 && r.ada("AdminOnly"),
        "operator -> 403 AdminOnly",
        &format!("operator: {} {}", r.status, r.text()),
    );

    println!("== C. mode uji CI: pengiriman Telegram dilewati ==");
    pf.cek(
        h["terkirimTelegram"] == json!(false),
        "terkirimTelegram=false (mode uji — tidak menyentuh jaringan)",
        &format!("terkirimTelegram: {:?}", h["terkirimTelegram"]),
    );

    println!("== D. status tersimpan + tampil di ringkasan diagnostik ==");
    let file = test_dir.join("tes-otomatis.json");
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap_or_default()).unwrap_or(json!(null));
    pf.cek(
        v["tanggal"].is_string() && v["gagal"] == json!(0),
        &format!("file status terisi (tanggal {})", v["tanggal"]),
        &format!("file status: {}", v),
    );
    let d = srv.jpost("diagnostic", "{}").json();
    pf.cek(
        d["tesOtomatis"]["tanggal"].is_string(),
        &format!("diagnostic memuat tesOtomatis ({})", d["tesOtomatis"]["tanggal"]),
        &format!("tesOtomatis: {:?}", d["tesOtomatis"]),
    );

    srv.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
    assert!(pf.ringkas(), "ada pemeriksaan tes otomatis yang gagal");
}
