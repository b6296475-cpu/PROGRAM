// v3.17.1 — UJI AUDIT REGRESI: menembak server nyata dengan input
// jahat/aneh (JSON rusak, tipe salah, NUL byte, string ekstrem, body
// besar) — semuanya HARUS dijawab rapi (200/4xx), bukan 500 "Kesalahan
// internal" (gejala panic). Asal: audit menyeluruh v3.17.1 menemukan
// fs/read dengan NUL di path dijawab 500 — kini ditolak 400 di gerbang
// sanitize_rel_path (unit uji paths.rs) + io_err memetakan InvalidInput/
// InvalidFilename ke 400; suite ini menjaga agar kelas celah serupa
// (input jahat -> panic/500) tidak kembali.

mod common;

use common::Server;
use serde_json::json;

#[test]
fn probe_input_jahat() {
    let test_dir = std::env::temp_dir().join(format!(
        "bli-audit-{}-{}",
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
    let mut srv = Server::spawn_di("audit", &test_dir, &app, &[]);
    let ses_adm = srv.sesi_admin();
    let mut isu: Vec<String> = Vec::new();

    // (nama, endpoint, body) — semua harus balas 4xx rapi (atau 200 utk idempoten), bukan 500
    let probe: Vec<(&str, &str, String)> = vec![
        ("json rusak", "versions", "{[rusak,,,".into()),
        ("json kosong", "config", "".into()),
        ("json array", "update/repo", "[1,2,3]".into()),
        ("json string", "otp/status", "\"teks\"".into()),
        ("json null", "backup/status", "null".into()),
        ("json angka", "health", "123".into()),
        ("field type salah", "fs/list", json!({"root": 123, "path": true}).to_string()),
        ("field hilang", "fs/stat", json!({}).to_string()),
        ("path null byte", "fs/read", json!({"root":"main","path":"a\u{0}b"}).to_string()),
        ("path unicode", "fs/mkdir", json!({"root":"main","path":"folder emoji 🎉/dalam"}).to_string()),
        ("recursive type salah", "fs/remove", json!({"root":"main","path":"","recursive":"bukan-bool"}).to_string()),
        ("username null byte", "auth/login", json!({"username":"a\u{0}dmin","password":"x"}).to_string()),
        ("username super panjang", "auth/login", json!({"username": "u".repeat(5000), "password": "x"}).to_string()),
        ("password emoji", "auth/login", json!({"username":"adminuji","password":"🎉🎉🎉"}).to_string()),
        ("repo angka", "update/repo-set", json!({"repo": 12345}).to_string()),
        ("repo 10KB", "update/repo-set", json!({"repo": "x".repeat(10_000)}).to_string()),
        ("body 100KB di endpoint ringan", "log", json!({"level":"info","msg":"x".repeat(100_000)}).to_string()),
        ("rollback nama ganda", "rollback", json!({"name":"..//..//etc"}).to_string()),
        ("deteksi pasang non-windows", "deteksi/pasang", json!({"id":"hantu","paksa":true}).to_string()),
        ("otp config type salah", "otp/config", json!({"botToken": [1], "chatId": {}}).to_string()),
        ("health body aneh", "health", json!({"apa": "saja"}).to_string()),
        ("nama file 300 karakter", "fs/touch", json!({"root":"main","path":"x".repeat(300)}).to_string()),
        ("folder dalam 300 karakter", "fs/mkdir", json!({"root":"main","path":"a/".repeat(150)}).to_string()),
    ];

    println!("== probe {} input jahat ==",
        probe.len());
    for (nama, ep, body) in &probe {
        let r = srv.jpost(ep, body);
        let status = r.status;
        let d = r.text();
        let kode = if d.contains("Kesalahan internal") { "PANIK-500" } else { "" };
        println!("{:38} /api/{:20} -> {} {}", format!("[{}]", nama), ep, status, kode);
        if status >= 500 {
            isu.push(format!("{} ({}): {} {}", nama, ep, status, &d[..d.len().min(80)]));
        }
    }

    // dengan sesi admin (endpoint terkunci)
    let probe_adm: Vec<(&str, &str, String)> = vec![
        ("cache clean tanpa keep type salah", "cache/clean", json!({"keep": "bukan-array", "sampahAplikasi": "ya"}).to_string()),
        ("cache clean keep berisi objek", "cache/clean", json!({"keep": [{"aneh":1}], "sampahAplikasi": true}).to_string()),
        ("repo-set unicode", "update/repo-set", json!({"repo": "user/repo-🎉"}).to_string()),
    ];
    for (nama, ep, body) in &probe_adm {
        let r = srv.jpost(ep, &srv.bs(body, &ses_adm));
        println!("{:38} /api/{:20} -> {}", format!("[{}]", nama), ep, r.status);
        if r.status >= 500 {
            isu.push(format!("{} ({}): {}", nama, ep, r.status));
        }
    }

    // endpoint tak dikenal & metode salah
    let r = srv.jpost("endpoint/hantu", "{}");
    println!("{:38} /api/endpoint/hantu -> {}", "[tak dikenal]", r.status);
    if r.status >= 500 {
        isu.push(format!("endpoint tak dikenal: {}", r.status));
    }

    srv.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
    assert!(isu.is_empty(), "DITEMUKAN MASALAH:\n{}", isu.join("\n"));
}
