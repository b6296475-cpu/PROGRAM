// v3.17 (blueprint Fase 5 §3.6) — UJI DIAGNOSTIC CENTER:
//   A. /api/diagnostic menjawab ringkasan lengkap (modul, galat,
//      jumlahGalat, folder + izin tulis teruji, koneksi best-effort);
//   B. statistik modul tercatat lewat proses NYATA (dpddup dua kali —
//      n, totalMs, lastMs, lastAtMs naik);
//   C. ekspor HANYA ADMIN: tanpa sesi 403, operator 403, admin 200;
//   D. ekspor MENYARING RAHASIA: token 32-heks + token Telegram yang
//      sengaja ditanam di log TIDAK BOLEH muncul di laporan — penanda
//      saringan yang muncul; teks biasa tetap ada.

mod common;

use common::{PassFail, Server};
use serde_json::json;

const DPDDUP_KECIL: &str = "LINE,RAK,SHELF,CELL,SUBCELL,PLU,NAMA,ID_DPD\r\n01,1,1,1,1,100,X,1\r\n";

#[test]
fn uji_diagnostic_center() {
    let mut pf = PassFail::new();
    let test_dir = std::env::temp_dir().join(format!(
        "bli-dg-{}-{}",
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
    let mut srv = Server::spawn_di("diag", &test_dir, &app, &[]);
    let ses_adm = srv.sesi_admin();
    let ses_op = srv.sesi_operator();

    println!("== A. ringkasan /api/diagnostic lengkap ==");
    let r = srv.jpost("diagnostic", "{}");
    pf.cek(r.status == 200, &format!("diagnostic 200 ({})", r.status), &format!("diagnostic: {} {}", r.status, r.text()));
    let d = r.json();
    pf.cek(d["ok"] == json!(true), "ok=true", &format!("ok: {:?}", d["ok"]));
    pf.cek(d["modul"].is_object(), "objek modul ada", &format!("modul: {:?}", d["modul"]));
    pf.cek(d["galat"].is_array(), "daftar galat array", &format!("galat: {:?}", d["galat"]));
    pf.cek(d["jumlahGalat"].is_u64(), "jumlahGalat angka", &format!("jumlahGalat: {:?}", d["jumlahGalat"]));
    pf.cek(
        d["folder"]["ada"] == json!(true) && d["folder"]["izin"] == json!("ok"),
        "folder data terdeteksi + izin tulis OK (tes tulis+baca+hapus)",
        &format!("folder: {:?}", d["folder"]),
    );
    // koneksi: best-effort — status apapun sah asal string (offline = "tidak tersambung")
    pf.cek(
        d["koneksi"]["github"].is_string(),
        &format!("status koneksi dilaporkan ({})", d["koneksi"]["github"]),
        &format!("koneksi: {:?}", d["koneksi"]),
    );

    println!("== B. statistik modul tercatat lewat proses NYATA ==");
    let body = json!({ "text": DPDDUP_KECIL, "fileName": "ListingPlanogram_131125.csv" }).to_string();
    let r1 = srv.jpost("dpddup/process", &body);
    pf.cek(r1.status == 200, &format!("dpddup #1 jalan ({})", r1.status), &format!("dpddup #1: {} {}", r1.status, r1.text()));
    let r2 = srv.jpost("dpddup/process", &body);
    pf.cek(r2.status == 200, "dpddup #2 jalan", &format!("dpddup #2: {}", r2.status));
    let d = srv.jpost("diagnostic", "{}").json();
    let md = &d["modul"]["dpddup"];
    pf.cek(
        md["n"].as_u64() == Some(2),
        &format!("modul dpddup n=2 ({})", md["n"]),
        &format!("n tidak 2: {:?}", md),
    );
    pf.cek(
        md["totalMs"].as_u64().unwrap_or(0) >= md["lastMs"].as_u64().unwrap_or(0)
            && md["lastMs"].is_u64()
            && md["lastAtMs"].as_u64().unwrap_or(0) > 0,
        "totalMs/lastMs/lastAtMs tercatat",
        &format!("angka modul: {:?}", md),
    );

    println!("== C. ekspor HANYA SESI ADMIN ==");
    let r = srv.jpost("diagnostic/export", "{}");
    pf.cek(
        r.status == 403 && r.ada("AdminOnly"),
        "tanpa sesi -> 403 AdminOnly",
        &format!("tanpa sesi: {} {}", r.status, r.text()),
    );
    let r = srv.jpost("diagnostic/export", &srv.bs("{}", &ses_op));
    pf.cek(
        r.status == 403 && r.ada("AdminOnly"),
        "operator -> 403 AdminOnly",
        &format!("operator: {} {}", r.status, r.text()),
    );
    let r = srv.jpost("diagnostic/export", &srv.bs("{}", &ses_adm));
    pf.cek(r.status == 200, &format!("admin -> 200 ({})", r.status), &format!("admin: {} {}", r.status, r.text()));
    let cd = r
        .header("content-disposition")
        .unwrap_or("")
        .to_string();
    pf.cek(
        cd.contains("attachment; filename=\"diagnostik-npb-"),
        &format!("header unduhan ada ({})", cd),
        &format!("Content-Disposition: {:?}", cd),
    );

    println!("== D. ekspor MENYARING RAHASIA dari log ==");
    // tanam dua rahasia PALSU lewat /api/log (jalur tulis log asli)
    let heks = "abcdef0123456789abcdef0123456789";
    let tgl = "123456789:AAHfakeTokenUjiRahasiaPjgsekali";
    let _ = srv.jpost("log", &json!({ "level": "info", "msg": format!("uji saring ekspor sesi={} token={}", heks, tgl) }).to_string());
    let r = srv.jpost("diagnostic/export", &srv.bs("{}", &ses_adm));
    let teks = r.text();
    pf.cek(r.status == 200 && teks.contains("LAPORAN DIAGNOSTIK"), "laporan berisi judul", &format!("isi: {}...", &teks[..teks.len().min(60)]));
    pf.cek(
        !teks.contains(heks),
        "token 32-heks TIDAK muncul (disaring)",
        "token heks BOCOR di laporan!",
    );
    pf.cek(
        !teks.contains(tgl),
        "token Telegram TIDAK muncul (disaring)",
        "token bot BOCOR di laporan!",
    );
    pf.cek(
        teks.contains("[RAHASIA-DISARING]") && teks.contains("[TOKEN-DISARING]"),
        "penanda saringan muncul di tempat rahasia",
        "penanda saringan tidak ada",
    );
    // baris log tersaring tetap TERBACA (bukan dibuang)
    pf.cek(
        teks.contains("uji saring ekspor sesi="),
        "teks baris log tetap terbaca (hanya rahasianya diganti)",
        "baris log malah dibuang",
    );

    srv.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
    assert!(pf.ringkas(), "ada pemeriksaan diagnostic center yang gagal");
}
