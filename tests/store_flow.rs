// v3.13 (blueprint Fase 3 §3.4) — UJI LAPISAN PENYIMPANAN + MIGRASI
// SKEMA ujung-ke-ujung lewat server NYATA:
//   1. config.json LAWAS (tanpa versiSkema, token bot polos) → saat
//      server menyala: dimigrasi tervalidasi (token terproteksi saat
//      istirahat + cap versiSkema 1), ISI ASLI dicadangkan ke
//      config.json.pra-migrasi, folder data lestari, server hidup;
//   2. menyala KEDUA kali (versi terkini): TANPA migrasi baru — file
//      tak ditulis ulang & cadangan tak terganti;
//   3. sesi-sandi.json (ditulis login Argon2id) bercap versiSkema.

mod common;

use common::{PassFail, Server};
use serde_json::{json, Value};
use std::path::PathBuf;

#[test]
fn uji_migrasi_skema_config() {
    let mut pf = PassFail::new();
    let test_dir = std::env::temp_dir().join(format!(
        "bli-store-{}-{}",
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
    let cfg_path = test_dir.join("config.json");
    let asli = json!({ "folder": main.to_string_lossy(), "otp_bot_token": "111:UjiPolos" });
    std::fs::write(&cfg_path, asli.to_string()).unwrap();
    let pra_migrasi: PathBuf = PathBuf::from(format!("{}.pra-migrasi", cfg_path.display()));

    println!("== A. menyala dengan config lawas -> migrasi + cadangan ==");
    let mut srv = Server::spawn_di("store-m1", &test_dir, &app, &[]);
    let r = srv.jpost("versions", "{}");
    pf.cek(r.status == 200, &format!("server hidup ({})", r.status), &format!("server: {}", r.status));

    let isi: Value =
        serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap_or(json!(null));
    pf.cek(
        isi["versiSkema"] == json!(bli::store::SKEMA_CONFIG),
        &format!("config bercap versiSkema ({})", isi["versiSkema"]),
        &format!("tanpa cap versiSkema: {}", isi["versiSkema"]),
    );
    pf.cek(
        isi["folder"] == json!(main.to_string_lossy()),
        "folder data lestari lewat migrasi",
        &format!("folder berubah: {:?}", isi["folder"]),
    );
    let tok = isi["otp_bot_token"].as_str().unwrap_or("");
    pf.cek(
        bli::rahasia::buka(tok).as_deref() == Some("111:UjiPolos"),
        "token di file tetap bisa dibuka ke nilai asli (uji putar migrasi)",
        &format!("token rusak pasca-migrasi: {:?}", tok),
    );
    pf.cek(
        tok.starts_with("dpapi:") || tok == "111:UjiPolos",
        "token terproteksi (Windows dpapi; Linux identitas — keduanya sah)",
        &format!("token tak terproteksi: {:?}", tok),
    );
    pf.cek(
        pra_migrasi.exists(),
        "cadangan pra-migrasi tercipta",
        "cadangan pra-migrasi tidak ada",
    );
    if pra_migrasi.exists() {
        let c = std::fs::read_to_string(&pra_migrasi).unwrap();
        pf.cek(
            serde_json::from_str::<Value>(&c).map(|v| v == asli).unwrap_or(false),
            "cadangan berisi ISI ASLI sebelum migrasi",
            &format!("cadangan bukan isi asli: {}", c),
        );
    }

    println!("== B. folder data dari config termigrasi tetap berlaku ==");
    let r = srv.jpost("fs/list", r#"{"root":"main","path":""}"#);
    pf.cek(
        r.status == 200,
        "root main aktif dari config termigrasi",
        &format!("root main tak aktif: {} {}", r.status, r.text()),
    );

    println!("== C. menyala KEDUA kali: tanpa migrasi baru ==");
    srv.henti();
    let isi_v1 = std::fs::read_to_string(&cfg_path).unwrap();
    let cad_v1 = std::fs::read_to_string(&pra_migrasi).unwrap();
    let mut srv2 = Server::spawn_di("store-m2", &test_dir, &app, &[]);
    let r = srv2.jpost("versions", "{}");
    pf.cek(r.status == 200, "server kedua hidup", &format!("server kedua: {}", r.status));
    pf.cek(
        std::fs::read_to_string(&cfg_path).unwrap() == isi_v1,
        "config TIDAK ditulis ulang (versi sudah terkini)",
        "config ditulis ulang tanpa migrasi",
    );
    pf.cek(
        std::fs::read_to_string(&pra_migrasi).unwrap() == cad_v1,
        "cadangan pra-migrasi tak terganti",
        "cadangan terganti oleh migrasi kedua",
    );

    println!("== D. sesi-sandi.json bercap versiSkema setelah login ==");
    let ses = srv2.sesi_admin();
    pf.cek(!ses.is_empty(), "login admin jalan", "login gagal");
    let sandi = test_dir.join("sesi-sandi.json"); // BLI_TEST_SANDI_JSON harness
    let isi_s: Value =
        serde_json::from_str(&std::fs::read_to_string(&sandi).unwrap()).unwrap_or(json!(null));
    pf.cek(
        isi_s["versiSkema"] == json!(bli::store::SKEMA_SANDI),
        &format!("sesi-sandi bercap versiSkema ({})", isi_s["versiSkema"]),
        &format!("sesi-sandi tanpa cap: {}", isi_s["versiSkema"]),
    );
    pf.cek(
        isi_s["users"].as_array().map(|a| !a.is_empty()).unwrap_or(false),
        "rekaman argon2id ada",
        &format!("rekaman kosong: {}", isi_s),
    );

    srv2.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
    assert!(pf.ringkas(), "ada pemeriksaan migrasi skema yang gagal");
}
