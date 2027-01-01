// v3.22 — UJI TES MALAM OTOMATIS (permintaan pemilik: "komputer saya
// memang nyala terus akan tetapi tidak selalu dibuka aplikasinya...
// mengetes fungsi-fungsi aplikasi setiap harinya atau setiap jam
// 00:00"):
//   A. gerbang: /api/tesmalam tanpa sesi / operator -> 403 AdminOnly
//      (tugas menjalankan aplikasi di komputer ini — perubahan sistem);
//   B. (unix) aksi status/pasang/lepas lewat schtasks TIRUAN
//      (env BLI_SCHTASKS_BIN -> skrip yang mencatat argumen):
//      pasang memanggil /Create + /TN NAMA + /TR "..." --tes-diam +
//      /SC DAILY + /ST 00:00 + /F; status mengikuti; lepas memanggil
//      /Delete; idempoten.
// (Mode diam sendiri = tes_otomatis::putaran — diuji unit
// tesmalam::test_jalankan_diam + seluruh suite tes_otomatis.)

mod common;

use common::{PassFail, Server};
use serde_json::json;

/// Gerbang admin — semua platform (tanpa schtasks).
#[test]
fn uji_tesmalam_gerbang() {
    let mut pf = PassFail::new();
    let mut srv = Server::spawn("tesmalam-gate", &[]);
    let ses_op = srv.sesi_operator();
    let ses_adm = srv.sesi_admin();

    println!("== TES MALAM: gerbang admin ==");
    let r = srv.jpost("tesmalam", "{}");
    pf.cek(r.status == 403 && r.ada("AdminOnly"), "tanpa sesi -> 403 AdminOnly", &format!("{} {}", r.status, r.text()));
    let r = srv.jpost("tesmalam", &srv.bs("{}", &ses_op));
    pf.cek(r.status == 403 && r.ada("AdminOnly"), "operator -> 403 AdminOnly", &format!("{} {}", r.status, r.text()));
    // admin: status sah (terpasang:false di lingkungan uji tanpa schtasks)
    let r = srv.jpost("tesmalam", &srv.bs("{}", &ses_adm));
    pf.cek(r.status == 200, "admin status -> 200", &format!("{} {}", r.status, r.text()));
    let j = r.json();
    pf.cek(j["ok"] == json!(true), "ok=true", &r.text());
    pf.cek(j["jam"] == json!("00:00"), "jam 00:00 (permintaan pemilik)", &j["jam"].to_string());
    pf.cek(j["terpasang"].is_boolean(), "terpasang boolean", &j["terpasang"].to_string());

    srv.henti();
    assert!(pf.ringkas(), "ada pemeriksaan gerbang tes malam yang gagal");
}

/// status/pasang/lepas lewat schtasks TIRUAN yang mencatat argumen ke
/// file + flag "terpasang". Lintas-OS dijamin oleh skrip sh (CI Linux);
/// schtasks asli di Windows memakai antarmuka argumen yang sama.
#[cfg(unix)]
#[test]
fn uji_tesmalam_pasang_lepas() {
    let mut pf = PassFail::new();
    let test_dir = std::env::temp_dir().join(format!(
        "bli-tesmalam-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let app = test_dir.join("app");
    std::fs::create_dir_all(&app).unwrap();
    // skrip tiruan "schtasks": catat argumen; /Create -> pasang flag;
    // /Delete -> hapus; /Query -> 0 bila flag ada, 1 bila tidak.
    let skrip = test_dir.join("schtasks-tiruan.sh");
    std::fs::write(
        &skrip,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$TM_DIR/rekam.txt\"\nprev=\"\"\nfor a in \"$@\"; do\n  if [ \"$prev\" = \"/XML\" ]; then cp \"$a\" \"$TM_DIR/salin.xml\" 2>/dev/null; fi\n  prev=\"$a\"\ndone\ncase \" $* \" in\n  *\" /Create \"*) touch \"$TM_DIR/terpasang.flag\"; exit 0;;\n  *\" /Delete \"*) rm -f \"$TM_DIR/terpasang.flag\"; exit 0;;\n  *\" /Query \"*) [ -f \"$TM_DIR/terpasang.flag\" ] && exit 0; exit 1;;\nesac\nexit 0\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&skrip, std::fs::Permissions::from_mode(0o755)).unwrap();

    let mut srv = Server::spawn_di(
        "tesmalam-flow",
        &test_dir,
        &app,
        &[
            ("BLI_SCHTASKS_BIN", skrip.to_string_lossy().as_ref()),
            ("TM_DIR", test_dir.to_string_lossy().as_ref()),
        ],
    );
    let ses = srv.sesi_admin();
    let rekam = test_dir.join("rekam.txt");
    let baca_rekam = || -> Vec<String> {
        std::fs::read_to_string(&rekam)
            .map(|s| s.lines().filter(|l| !l.is_empty()).map(|l| l.to_string()).collect())
            .unwrap_or_default()
    };

    println!("== A. status awal: belum terpasang ==");
    let r = srv.jpost("tesmalam", &srv.bs("{}", &ses));
    pf.cek(r.status == 200 && r.json()["terpasang"] == json!(false), "status awal terpasang=false", &r.text());

    println!("== B. pasang: /Create + NAMA + --tes-diam + DAILY + 00:00 + /F ==");
    let r = srv.jpost("tesmalam", &srv.bs("{\"aksi\":\"pasang\"}", &ses));
    pf.cek(r.status == 200, "pasang -> 200", &format!("{} {}", r.status, r.text()));
    let j = r.json();
    pf.cek(j["ok"] == json!(true) && j["terpasang"] == json!(true), "pasang ok + terpasang=true", &r.text());
    pf.cek(j["jam"] == json!("00:00"), "jam tugas 00:00", &j["jam"].to_string());
    let n = baca_rekam().len();
    pf.cek(n >= 1, "schtasks terpanggil", "schtasks tidak terpanggil");
    let terakhir = baca_rekam().pop().unwrap_or_default();
    for wajib in ["/Create", "/TN", "NPB NYELL Tes Malam", "/XML", "/F"] {
        pf.cek(
            terakhir.contains(wajib),
            &format!("perintah memuat \"{}\"", wajib),
            &format!("tidak ada \"{}\" di: {}", wajib, terakhir),
        );
    }
    // v3.24: definisi tugas XML (disalin skrip tiruan) — Command dan
    // --tes-diam terpisah native (jalur berspasi aman), StartWhenAvailable.
    let mut xb = std::fs::read(test_dir.join("salin.xml")).unwrap_or_default();
    if xb.len() >= 2 && xb[0] == 0xFF && xb[1] == 0xFE {
        xb.drain(..2);
    }
    let unit: Vec<u16> = xb.chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
    let xml = String::from_utf16_lossy(&unit);
    pf.cek(xml.contains("<Arguments>--tes-diam</Arguments>"), "XML memuat --tes-diam", &xml.chars().take(300).collect::<String>());
    pf.cek(xml.contains("<StartWhenAvailable>true</StartWhenAvailable>"), "XML StartWhenAvailable", &xml[..300.min(xml.len())]);
    pf.cek(xml.contains("<DaysInterval>1</DaysInterval>"), "XML harian (DaysInterval=1)", &xml[..300.min(xml.len())]);
    pf.cek(xml.contains("<Command>"), "XML memuat Command exe", &xml[..300.min(xml.len())]);

    println!("== C. status: terpasang ==");
    let r = srv.jpost("tesmalam", &srv.bs("{}", &ses));
    pf.cek(r.json()["terpasang"] == json!(true), "status terpasang=true", &r.text());

    println!("== D. pasang LAGI: idempoten (/F menimpa) ==");
    let r = srv.jpost("tesmalam", &srv.bs("{\"aksi\":\"pasang\"}", &ses));
    pf.cek(r.status == 200 && r.json()["terpasang"] == json!(true), "pasang kedua tetap ok", &r.text());

    println!("== E. lepas: /Delete + /F ==");
    let r = srv.jpost("tesmalam", &srv.bs("{\"aksi\":\"lepas\"}", &ses));
    pf.cek(r.status == 200, "lepas -> 200", &format!("{} {}", r.status, r.text()));
    pf.cek(r.json()["terpasang"] == json!(false), "lepas terpasang=false", &r.text());
    let terakhir = baca_rekam().pop().unwrap_or_default();
    for wajib in ["/Delete", "NPB NYELL Tes Malam", "/F"] {
        pf.cek(
            terakhir.contains(wajib),
            &format!("lepas memuat \"{}\"", wajib),
            &format!("tidak ada \"{}\" di: {}", wajib, terakhir),
        );
    }

    println!("== F. status akhir: terlepas ==");
    let r = srv.jpost("tesmalam", &srv.bs("{}", &ses));
    pf.cek(r.json()["terpasang"] == json!(false), "status akhir terpasang=false", &r.text());

    println!("== G. lepas LAGI: idempoten (tugas tak ada bukan galat) ==");
    let r = srv.jpost("tesmalam", &srv.bs("{\"aksi\":\"lepas\"}", &ses));
    pf.cek(r.status == 200, "lepas kedua tetap 200", &format!("{} {}", r.status, r.text()));

    srv.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
    assert!(pf.ringkas(), "ada pemeriksaan tes malam pasang/lepas yang gagal");
}
