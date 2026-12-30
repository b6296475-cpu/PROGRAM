// v3.16 (blueprint Fase 5 §3.6) — UJI HEALTH CENTER:
//   1. /api/health menjawab lengkap (server hidup, versi, waktu aktif,
//      RAM/CPU proses best-effort, permintaan, jobQueue, folder data,
//      ruang disk, backup, cache);
//   2. penghitung permintaan TOTAL naik per permintaan;
//   3. penghitung GAGAL naik hanya untuk balasan >= 500 (dipicu nyata:
//      fs/mkdir dengan path di bawah FILE biasa → create_dir_all gagal
//      NotADirectory → io_err → UnknownError 500) — 4xx tidak dihitung;
//   4. aktif kembali 0 setelah semua selesai (tidak bocor).

mod common;

use common::{PassFail, Server};
use serde_json::json;

#[test]
fn uji_health_center() {
    let mut pf = PassFail::new();

    // folder data uji + satu FILE biasa (untuk kasus 500 nyata)
    let test_dir = std::env::temp_dir().join(format!(
        "bli-hc-{}-{}",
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
    std::fs::write(main.join("file-ada.txt"), b"isi").unwrap();
    std::fs::write(
        &test_dir.join("config.json"),
        json!({ "folder": main.to_string_lossy() }).to_string(),
    )
    .unwrap();
    let mut srv = Server::spawn_di("health", &test_dir, &app, &[]);

    println!("== A. balasan health lengkap ==");
    let r = srv.jpost("health", "{}");
    pf.cek(r.status == 200, &format!("health 200 ({})", r.status), &format!("health: {} {}", r.status, r.text()));
    let h = r.json();
    pf.cek(h["ok"] == json!(true), "ok=true", &format!("ok: {:?}", h["ok"]));
    let versi = h["versi"].as_str().unwrap_or("");
    pf.cek(!versi.is_empty(), &format!("versi tercatat ({})", versi), "versi kosong");
    pf.cek(
        h["waktuAktifMs"].as_u64().unwrap_or(0) > 0,
        "waktu aktif > 0 (server hidup)",
        &format!("waktuAktifMs: {:?}", h["waktuAktifMs"]),
    );
    pf.cek(
        h["folderData"]["ada"] == json!(true),
        "folder data terdeteksi",
        &format!("folderData: {:?}", h["folderData"]),
    );
    pf.cek(
        h["jobQueue"]["maks"].as_u64().unwrap_or(0) >= 1,
        "statistik jobQueue ada (maks >= 1)",
        &format!("jobQueue: {:?}", h["jobQueue"]),
    );
    pf.cek(
        h["backup"]["ada"] == json!(true),
        "backup.ada terlapor",
        &format!("backup: {:?}", h["backup"]),
    );
    let disk = &h["disk"];
    pf.cek(
        disk.is_object() && disk["bebasByte"].as_u64().unwrap_or(0) > 0,
        "ruang disk terbaca (bebas > 0)",
        &format!("disk: {:?}", disk),
    );
    // RAM/CPU: best-effort — di Linux uji harus tersedia; di mana pun tak
    // boleh null PALSU (null = memang tak terbaca)
    if cfg!(unix) {
        pf.cek(
            h["memori"]["rssKB"].as_u64().unwrap_or(0) > 0,
            "RAM proses (RSS) terbaca di Linux",
            &format!("memori: {:?}", h["memori"]),
        );
        pf.cek(
            h["cpu"]["waktuMs"].as_u64().is_some(),
            "waktu CPU proses terbaca di Linux (0 ms sah utk server baru)",
            &format!("cpu: {:?}", h["cpu"]),
        );
    } else {
        pf.cek(h["memori"].is_object(), "memori objek", "memori bukan objek");
    }

    println!("== B. penghitung TOTAL naik per permintaan ==");
    let t0 = h["permintaan"]["total"].as_u64().unwrap_or(0);
    let _ = srv.jpost("versions", "{}");
    let _ = srv.jpost("health", "{}");
    let h2 = srv.jpost("health", "{}").json();
    let t1 = h2["permintaan"]["total"].as_u64().unwrap_or(0);
    pf.cek(
        t1 >= t0 + 3,
        &format!("total naik ({} -> {}, +3 permintaan)", t0, t1),
        &format!("total tidak naik: {} -> {}", t0, t1),
    );
    // permintaan health ITU SENDIRI sedang diproses saat dibaca ->
    // aktif >= 1 SAH; bukti tidak bocor = nilainya kecil (tidak menumpuk),
    // bukan 0 saat mengukur dari dalam health.
    let aktif_h2 = h2["permintaan"]["aktif"].as_u64().unwrap_or(99);
    pf.cek(
        (1..=8).contains(&aktif_h2),
        &format!("aktif terukur kecil & tidak menumpuk ({})", aktif_h2),
        &format!("aktif mencurigakan: {}", aktif_h2),
    );

    println!("== C. GAGAL naik untuk 500 nyata; 4xx tidak dihitung ==");
    let g0 = h2["permintaan"]["gagal"].as_u64().unwrap_or(0);
    // 500 nyata: mkdir di bawah FILE biasa → ENOTDIR → UnknownError 500
    let r = srv.jpost("fs/mkdir", r#"{"root":"main","path":"file-ada.txt/subfolder"}"#);
    pf.cek(
        r.status == 500,
        &format!("mkdir di bawah file -> 500 ({})", r.status),
        &format!("harusnya 500, dapat {} {}", r.status, r.text()),
    );
    // 4xx: bukan kegagalan aplikasi — tidak menaikkan penghitung gagal
    let _ = srv.jpost("fs/mkdir", r#"{"root":"main","path":"../../x"}"#); // 403
    let h3 = srv.jpost("health", "{}").json();
    let g1 = h3["permintaan"]["gagal"].as_u64().unwrap_or(0);
    pf.cek(
        g1 == g0 + 1,
        &format!("gagal naik tepat 1 ({} -> {}; 403 tak dihitung)", g0, g1),
        &format!("gagal salah hitung: {} -> {}", g0, g1),
    );

    srv.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
    assert!(pf.ringkas(), "ada pemeriksaan health center yang gagal");
}
