// v3.12 (blueprint Fase 4 §3.5) — UJI BACKUP HOST TERJADWAL:
//   1. backup harian OTOMATIS saat server menyala (sekali per hari):
//      file penting tersalin ke BACKUP\HOST\<tanggal>\ + manifest
//      SHA-256, status /api/backup/status melaporkan integritas ok
//      (uji pemulihan: cadangan dibaca balik & di-hash ulang);
//   2. RETENSI: hanya N terbaru yang dipertahankan, sisanya dihapus —
//      dan folder bernama BUKAN tanggal tidak pernah tersentuh;
//   3. INTEGRITAS + BANGUN ULANG: isi cadangan dirusak -> status
//      "rusak"; manifest dihapus -> start berikutnya membangun ulang
//      cadangan hari itu dari file hidup -> kembali "ok".

mod common;

use common::{PassFail, Server};
use serde_json::json;
use std::path::{Path, PathBuf};

/// "YYYY-MM-DD" hari ini — kalender yang sama dengan mesin backup.
fn hari_kini() -> String {
    let t = bli::timefmt::civil_from_ms(bli::timefmt::now_ms());
    format!("{:04}-{:02}-{:02}", t.year, t.month, t.day)
}

/// Siapkan folder uji: app + FOLDER DATA (akun\pengguna.json +
/// akun\sesi-sandi.json), config.json (folder), deteksi.json.
/// Kembalikan (test_dir, app, main).
fn siapkan(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let test_dir = std::env::temp_dir().join(format!(
        "bli-bk-{}-{}-{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let app = test_dir.join("app");
    let main = test_dir.join("datautama");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(main.join("akun")).unwrap();
    std::fs::write(
        &test_dir.join("config.json"),
        json!({ "folder": main.to_string_lossy() }).to_string(),
    )
    .unwrap();
    std::fs::write(&test_dir.join("deteksi.json"), "{}").unwrap();
    std::fs::write(
        main.join("akun").join("pengguna.json"),
        json!({ "users": [ { "u": "uji", "n": "Uji", "r": "admin" } ] }).to_string(),
    )
    .unwrap();
    std::fs::write(
        main.join("akun").join("sesi-sandi.json"),
        json!({ "users": [ { "u": "uji", "s": "garam", "fp": "x", "h": "y" } ] }).to_string(),
    )
    .unwrap();
    (test_dir, app, main)
}

/// Tunggu /api/backup/status memenuhi kondisi (poll sampai 20 detik —
/// thread latar backup menunggu 0,5 dtk lalu jalan sekali).
fn tunggu_status(srv: &Server, kondisi: &dyn Fn(&serde_json::Value) -> bool) -> serde_json::Value {
    let mulai = std::time::Instant::now();
    loop {
        let j = srv.jpost("backup/status", "{}").json();
        if kondisi(&j) {
            return j;
        }
        if mulai.elapsed() > std::time::Duration::from_secs(20) {
            panic!("backup host tidak memenuhi kondisi dalam 20 detik: {:?}", j);
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Buat folder cadangan PALSU bernama tanggal dengan manifest sah-kosong.
fn buat_palsu(host: &Path, tgl: &str) {
    let d = host.join(tgl);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("manifest.json"),
        json!({ "versi": "uji", "tanggal": tgl, "files": [] }).to_string(),
    )
    .unwrap();
}

#[test]
fn uji_backup_harian_otomatis() {
    let mut pf = PassFail::new();
    let (test_dir, app, main) = siapkan("harian");
    let mut srv = Server::spawn_di("bk-harian", &test_dir, &app, &[]);
    let hari = hari_kini();

    println!("== A. backup berjalan sendiri saat server menyala ==");
    let j = tunggu_status(&srv, &|j: &serde_json::Value| {
        j["ada"] == json!(true)
            && j["terakhir"] == json!(hari.clone())
            && j["integritas"] == json!("ok")
    });
    pf.cek(
        j["ada"] == json!(true) && j["terakhir"] == json!(hari),
        &format!("cadangan hari ini tercipta: {} ({})", hari, j),
        &format!("belum ada cadangan hari ini: {:?}", j),
    );

    println!("== B. isi cadangan = byte sumber + manifest SHA-256 ==");
    let dir_hari = main.join("BACKUP").join("HOST").join(&hari);
    for (label, sumber) in [
        ("config.json", test_dir.join("config.json")),
        ("deteksi.json", test_dir.join("deteksi.json")),
        ("akun__pengguna.json", main.join("akun").join("pengguna.json")),
        ("akun__sesi-sandi.json", main.join("akun").join("sesi-sandi.json")),
    ] {
        let salinan = std::fs::read(dir_hari.join(label));
        let asli = std::fs::read(&sumber);
        pf.cek(
            salinan.is_ok() && asli.is_ok() && salinan.unwrap() == asli.unwrap(),
            &format!("{} tersalin persis", label),
            &format!("salinan {} berbeda/hilang", label),
        );
    }
    let man = std::fs::read_to_string(dir_hari.join("manifest.json")).unwrap_or_default();
    let mv: serde_json::Value = serde_json::from_str(&man).unwrap_or(json!(null));
    let files = mv["files"].as_array().cloned().unwrap_or_default();
    pf.cek(files.len() == 4, "manifest memuat 4 file", &format!("manifest files: {:?}", files));
    let sha_config = files
        .iter()
        .find(|f| f["nama"] == json!("config.json"))
        .map(|f| f["sha256"].as_str().unwrap_or("").to_string())
        .unwrap_or_default();
    let asli = std::fs::read(test_dir.join("config.json")).unwrap();
    pf.cek(!sha_config.is_empty(), "SHA-256 tercatat di manifest", "sha kosong");
    // cocokkan SHA manifest dengan hash file asli (hasher produksi)
    let hitung = bli::manifest::sha256_hex(&asli);
    pf.cek(
        hitung == sha_config,
        "SHA-256 manifest == hash file hidup",
        &format!("sha beda: manifest={} asli={}", sha_config, hitung),
    );

    println!("== C. status melaporkan jumlah + retensi bawaan ==");
    pf.cek(
        j["jumlah"].as_u64().unwrap_or(0) >= 1 && j["retensi"].as_u64().unwrap_or(0) >= 1,
        &format!("jumlah={} retensi={}", j["jumlah"], j["retensi"]),
        &format!("status aneh: {:?}", j),
    );

    srv.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
    assert!(pf.ringkas(), "ada pemeriksaan backup harian yang gagal");
}

#[test]
fn uji_backup_retensi() {
    let mut pf = PassFail::new();
    let (test_dir, app, main) = siapkan("retensi");
    let host = main.join("BACKUP").join("HOST");
    // 40 cadangan lama (tanggal NYATA: 2025-11-01..30 + 2025-12-01..10) + satu folder asing
    for d in 1..=30 {
        buat_palsu(&host, &format!("2025-11-{:02}", d));
    }
    for d in 1..=10 {
        buat_palsu(&host, &format!("2025-12-{:02}", d));
    }
    std::fs::create_dir_all(host.join("cadangan-saya")).unwrap();

    let mut srv = Server::spawn_di("bk-retensi", &test_dir, &app, &[("BLI_BACKUP_RETENSI", "5")]);
    let hari = hari_kini();
    println!("== retensi: simpan 5 terbaru (hari ini + 4 lama) ==");
    let j = tunggu_status(&srv, &|j: &serde_json::Value| {
        j["ada"] == json!(true)
            && j["terakhir"] == json!(hari.clone())
            && j["jumlah"] == json!(5)
            && j["integritas"] == json!("ok")
    });
    pf.cek(
        j["jumlah"] == json!(5) && j["terakhir"] == json!(hari),
        &format!("tepat 5 terbaru, terbaru = {} ({})", hari, j["jumlah"]),
        &format!("jumlah tidak 5: {:?}", j),
    );
    pf.cek(host.join("2025-12-07").is_dir(), "2025-12-07 selamat (urutan ke-5)", "2025-12-07 ikut terhapus");
    pf.cek(!host.join("2025-12-06").exists(), "2025-12-06 dihapus (urutan ke-6)", "2025-12-06 masih ada");
    pf.cek(!host.join("2025-11-01").exists(), "2025-11-01 dihapus (terlama)", "2025-11-01 masih ada");
    pf.cek(
        host.join("cadangan-saya").is_dir(),
        "folder BUKAN tanggal TIDAK tersentuh",
        "folder asing ikut terhapus!",
    );

    srv.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
    assert!(pf.ringkas(), "ada pemeriksaan retensi yang gagal");
}

#[test]
fn uji_backup_integritas_dan_bangun_ulang() {
    let mut pf = PassFail::new();
    let (test_dir, app, main) = siapkan("ulang");
    let mut srv = Server::spawn_di("bk-ulang1", &test_dir, &app, &[]);
    let hari = hari_kini();
    tunggu_status(&srv, &|j: &serde_json::Value| {
        j["terakhir"] == json!(hari.clone()) && j["integritas"] == json!("ok")
    });

    println!("== A. isi cadangan dirusak -> status integritas RUSAK ==");
    let dir_hari = main.join("BACKUP").join("HOST").join(&hari);
    std::fs::write(dir_hari.join("config.json"), b"RUSAK-DIPALSUKAN").unwrap();
    let j = srv.jpost("backup/status", "{}").json();
    pf.cek(
        j["integritas"] == json!("rusak"),
        &format!("kerusakan terdeteksi ({:?})", j["integritas"]),
        &format!("status masih ok padahal dirusak: {:?}", j),
    );

    println!("== B. manifest dihapus -> start berikutnya MEMBANGUN ULANG ==");
    srv.henti();
    std::fs::remove_file(dir_hari.join("manifest.json")).unwrap();
    let mut srv2 = Server::spawn_di("bk-ulang2", &test_dir, &app, &[]);
    let j = tunggu_status(&srv2, &|j: &serde_json::Value| {
        j["terakhir"] == json!(hari.clone()) && j["integritas"] == json!("ok")
    });
    pf.cek(
        j["integritas"] == json!("ok"),
        "cadangan dibangun ulang & terverifikasi",
        &format!("tidak dibangun ulang: {:?}", j),
    );
    // salinan baru harus sama dengan file hidup (bukan yang dirusak)
    let salin = std::fs::read(dir_hari.join("config.json")).unwrap_or_default();
    let asli = std::fs::read(test_dir.join("config.json")).unwrap_or_default();
    pf.cek(
        salin == asli,
        "salinan bangun-ulang == file hidup",
        &format!("salinan berbeda: {:?} vs {:?}", String::from_utf8_lossy(&salin).chars().take(20).collect::<String>(), String::from_utf8_lossy(&asli).chars().take(20).collect::<String>()),
    );

    srv2.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
    assert!(pf.ringkas(), "ada pemeriksaan integritas/bangun-ulang yang gagal");
}
