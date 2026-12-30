// v2.99 — Uji SESI BACKEND (blueprint Fase 1, temuan T3: "Peran dikirim
// frontend & dipercaya backend").
//
// Inti yang dibuktikan:
//   1. login sungguhan: kredensial DIVERIFIKASI backend (sama dengan
//      login frontend — akun\pengguna.json / akun tertanam), jawab token
//      sesi acak;
//   2. KRITIS: role:"admin" PALSU pada JSON request TIDAK lagi memberi
//      hak — hanya token sesi terbitan backend;
//   3. operator sah (login betulan) tetap ditolak pada endpoint admin;
//   4. logout mematikan sesi;
//   5. rate limit login (5 gagal -> kunci 30 detik, login benar pun
//      tertolak selama terkunci);
//   6. salah sandi / user tak dikenal -> pesan sama (tanpa bocorkan
//      mana yang salah).
//
// Akun uji berasal dari daftar akun khusus CI (tests/common/mod.rs ->
// BLI_TEST_AKUN_JSON): adminuji/admin + operatoruji/operator, sandi
// diketahui, hash dihitung runtime oleh mesin produksi (bli::auth::hash_pw).

mod common;

use common::{PassFail, Server};
use serde_json::json;

#[test]
fn uji_sesi_backend() {
    let mut pf = PassFail::new();
    let mut srv = Server::spawn("auth", &[]);

    println!("== A. login admin: verifikasi kredensial + token sesi ==");
    let r = srv.jpost(
        "auth/login",
        r#"{"username":"adminuji","password":"sandi-admin-uji"}"#,
    );
    let j = r.json();
    let ses_adm = j["session"].as_str().unwrap_or("").to_string();
    pf.cek(
        r.status == 200
            && j["ok"] == json!(true)
            && j["role"] == json!("admin")
            && j["user"] == json!("adminuji"),
        &format!("login admin ok, peran dari backend ({})", r.text()),
        &format!("login admin: {} {}", r.status, r.text()),
    );
    pf.cek(
        ses_adm.len() == 32 && ses_adm.chars().all(|c| c.is_ascii_hexdigit()),
        "token sesi 32 heksadesimal (16 byte getrandom)",
        &format!("token bukan 32 heks: {:?}", ses_adm),
    );

    println!("== B. KRITIS T3: role:\"admin\" PALSU pada JSON => tetap 403 ==");
    // dulu: field role dipercaya -> operator bisa jadi admin lewat devtools.
    // kini: tanpa token sesi sah, peran JSON diabaikan.
    let r = srv.jpost("update/repo-set", r#"{"repo":"u/r","role":"admin"}"#);
    pf.cek(
        r.status == 403 && r.ada("AdminOnly"),
        "role palsu ditolak (kriteria blueprint T3 terpenuhi)",
        &format!("role palsu lolos!: {} {}", r.status, r.text()),
    );

    println!("== C. operator SAH (login betulan) tetap ditolak ==");
    let r = srv.jpost(
        "auth/login",
        r#"{"username":"operatoruji","password":"sandi-op-uji"}"#,
    );
    let ses_op = r.json()["session"].as_str().unwrap_or("").to_string();
    pf.cek(
        r.status == 200 && r.json()["role"] == json!("operator"),
        &format!("login operator ok ({})", r.text()),
        &format!("login operator: {} {}", r.status, r.text()),
    );
    let r = srv.jpost("update/repo-set", &srv.bs(r#"{"repo":"u/r"}"#, &ses_op));
    pf.cek(
        r.status == 403 && r.ada("AdminOnly"),
        "sesi operator ditolak pada endpoint admin",
        &format!("operator lolos!: {} {}", r.status, r.text()),
    );

    println!("== D. token sesi asing / acak => 403 ==");
    let r = srv.jpost(
        "update/repo-set",
        r#"{"repo":"u/r","session":"abcdef0123456789abcdef0123456789"}"#,
    );
    pf.cek(
        r.status == 403 && r.ada("AdminOnly"),
        "token asing ditolak",
        &format!("token asing: {} {}", r.status, r.text()),
    );

    println!("== E. sesi admin sah => aksi diterima ==");
    let r = srv.jpost("update/repo-set", &srv.bs(r#"{"repo":"u/r"}"#, &ses_adm));
    pf.cek(
        r.status == 200 && r.json()["repo"] == json!("u/r"),
        &format!("sesi admin sah diterima ({})", r.text()),
        &format!("sesi admin ditolak?: {} {}", r.status, r.text()),
    );

    println!("== F. endpoint cache juga digerbangi sesi ==");
    let r = srv.jpost("cache/preview", "{}");
    pf.cek(
        r.status == 403 && r.ada("AdminOnly"),
        "cache/preview tanpa sesi -> 403",
        &format!("cache tanpa sesi: {} {}", r.status, r.text()),
    );
    let r = srv.jpost("cache/preview", &srv.bs("{}", &ses_adm));
    pf.cek(
        r.status == 200,
        "cache/preview sesi admin -> 200",
        &format!("cache sesi admin: {} {}", r.status, r.text()),
    );

    println!("== G. logout mematikan sesi ==");
    let r = srv.jpost("auth/logout", &srv.bs("{}", &ses_adm));
    pf.cek(
        r.status == 200 && r.json()["ok"] == json!(true),
        "logout dijawab ok",
        &format!("logout: {} {}", r.status, r.text()),
    );
    let r = srv.jpost("update/repo-set", &srv.bs(r#"{"repo":"u/r"}"#, &ses_adm));
    pf.cek(
        r.status == 403 && r.ada("AdminOnly"),
        "sesi lama mati setelah logout",
        &format!("sesi masih hidup setelah logout!: {} {}", r.status, r.text()),
    );
    // logout kedua: idempoten
    let r = srv.jpost("auth/logout", &srv.bs("{}", &ses_adm));
    pf.cek(
        r.status == 200,
        "logout ulang tetap ok (idempoten)",
        &format!("logout ulang: {} {}", r.status, r.text()),
    );

    println!("== H. kredensial salah => 403 pesan seragam (tanpa bocor) ==");
    let t = srv.jpost("auth/login", r#"{"username":"adminuji","password":"salah-total"}"#).text();
    pf.cek(
        t.contains("Nama pengguna atau kata sandi salah."),
        "sandi salah: pesan standar",
        &format!("sandi salah: {}", t),
    );
    let t = srv.jpost("auth/login", r#"{"username":"hantu","password":"apapun"}"#).text();
    pf.cek(
        t.contains("Nama pengguna atau kata sandi salah."),
        "user tak dikenal: pesan yang SAMA (tidak bocor mana yang salah)",
        &format!("user tak dikenal: {}", t),
    );

    srv.henti();
    let _ = std::fs::remove_dir_all(&srv.test_dir);
    assert!(pf.ringkas(), "ada uji sesi backend yang gagal");
}

#[test]
fn uji_sesi_rate_limit_login() {
    let mut pf = PassFail::new();
    // server terpisah: kunci 30 detik global TIDAK mengganggu uji lain
    let mut srv = Server::spawn("auth-lock", &[]);

    println!("== A. 5x gagal beruntun => terkunci 30 detik ==");
    let mut kunci = String::new();
    for i in 1..=5 {
        let r = srv.jpost("auth/login", r#"{"username":"adminuji","password":"ngasal"}"#);
        let t = r.text();
        if i < 5 {
            pf.cek(
                r.status == 403 && t.contains("Nama pengguna atau kata sandi salah."),
                &format!("gagal ke-{}: pesan standar", i),
                &format!("gagal ke-{}: {}", i, t),
            );
        } else {
            kunci = t;
        }
    }
    pf.cek(
        kunci.contains("Terlalu banyak percobaan gagal"),
        "gagal ke-5: pesan KUNCI (rate limit terpicu)",
        &format!("pesan kunci: {}", kunci),
    );

    println!("== B. login BENAR saat terkunci => tetap ditolak ==");
    let r = srv.jpost(
        "auth/login",
        r#"{"username":"adminuji","password":"sandi-admin-uji"}"#,
    );
    pf.cek(
        r.status == 403 && r.text().contains("Terlalu banyak percobaan gagal"),
        "kunci berlaku walau kredensial benar",
        &format!("terkunci tapi lolos: {} {}", r.status, r.text()),
    );

    srv.henti();
    let _ = std::fs::remove_dir_all(&srv.test_dir);
    assert!(pf.ringkas(), "ada uji rate limit yang gagal");
}

/// v3.01 (blueprint T6): MIGRASI ARGON2ID TRANSPARAN lewat API nyata —
/// login pertama menurunkan rekaman bayangan (sesi-sandi.json milik
/// server uji ini), login kedua tetap sah (jalur argon2id), sandi salah
/// tetap ditolak, dan v3.8 (T12): hash lawas s/h DIHAPUS dari file akun
/// sesudah migrasi (permukaan brute-force offline hilang).
#[test]
fn uji_sandi_argon2id_migrasi() {
    let mut pf = PassFail::new();
    let mut srv = Server::spawn("auth-argon", &[]);

    println!("== A. login pertama: sah + rekaman bayangan diturunkan ==");
    let r = srv.jpost(
        "auth/login",
        r#"{"username":"adminuji","password":"sandi-admin-uji"}"#,
    );
    pf.cek(
        r.status == 200 && r.json()["ok"] == json!(true),
        &format!("login pertama ok ({})", r.text()),
        &format!("login pertama: {} {}", r.status, r.text()),
    );
    let p = &srv.sandi_path;
    pf.cek(
        p.exists(),
        "file bayangan sesi-sandi.json tercipta",
        "file bayangan tidak tercipta",
    );
    let txt = std::fs::read_to_string(p).unwrap_or_default();
    pf.cek(
        txt.contains("\"u\"") && txt.contains("adminuji") && txt.contains("\"fp\"") && txt.contains("\"h\""),
        &format!("rekaman memuat user + sidik jari + hash ({})", txt),
        &format!("rekaman tidak lengkap: {}", txt),
    );

    println!("== B. login kedua tetap sah (jalur argon2id) ==");
    let r = srv.jpost(
        "auth/login",
        r#"{"username":"adminuji","password":"sandi-admin-uji"}"#,
    );
    pf.cek(
        r.status == 200 && r.json()["ok"] == json!(true),
        "login kedua ok (argon2id aktif)",
        &format!("login kedua: {} {}", r.status, r.text()),
    );

    println!("== C. sandi salah tetap ditolak (via argon2id / lawas) ==");
    let r = srv.jpost("auth/login", r#"{"username":"adminuji","password":"salah-total"}"#);
    pf.cek(
        r.status == 403 && r.text().contains("Nama pengguna atau kata sandi salah."),
        "sandi salah ditolak",
        &format!("sandi salah: {} {}", r.status, r.text()),
    );

    println!("== D. v3.8 (T12): hash lawas dihapus dari file akun sesudah migrasi ==");
    let akun: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&srv.akun_path).unwrap_or_default())
            .unwrap_or(serde_json::Value::Null);
    let cari = |nama: &str| -> serde_json::Value {
        akun["users"]
            .as_array()
            .and_then(|a| a.iter().find(|r| r["u"].as_str() == Some(nama)).cloned())
            .unwrap_or(serde_json::Value::Null)
    };
    let admin = cari("adminuji");
    pf.cek(
        admin["s"].as_str() == Some("") && admin["h"].as_str() == Some(""),
        "s/h adminuji KOSONG di file akun (hash lawas terhapus)",
        &format!("s/h adminuji masih ada: {}", admin),
    );
    pf.cek(
        admin["u"].as_str() == Some("adminuji") && admin["r"].as_str() == Some("admin"),
        "rekaman adminuji tetap utuh (u/n/r)",
        &format!("rekaman rusak: {}", admin),
    );
    // operator BELUM pernah login -> hash-nya MASIH ada (belum migrasi)
    let op = cari("operatoruji");
    pf.cek(
        op["h"].as_str().map(|h| !h.is_empty()).unwrap_or(false),
        "operatoruji belum migrasi — hashnya masih utuh",
        &format!("operatoruji ikut tersapu? {}", op),
    );
    // ...login operator -> migrasi + hapus juga
    let r = srv.jpost("auth/login", r#"{"username":"operatoruji","password":"sandi-op-uji"}"#);
    pf.cek(
        r.status == 200,
        "login operatoruji ok (migrasi berjalan)",
        &format!("login operatoruji: {} {}", r.status, r.text()),
    );
    let akun: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&srv.akun_path).unwrap_or_default())
            .unwrap_or(serde_json::Value::Null);
    let op2 = akun["users"]
        .as_array()
        .and_then(|a| a.iter().find(|r| r["u"].as_str() == Some("operatoruji")).cloned())
        .unwrap_or(serde_json::Value::Null);
    pf.cek(
        op2["h"].as_str() == Some(""),
        "s/h operatoruji ikut terhapus setelah loginnya",
        &format!("operatoruji masih berhash: {}", op2),
    );

    srv.henti();
    let _ = std::fs::remove_dir_all(&srv.test_dir);
    assert!(pf.ringkas(), "ada uji migrasi argon2id yang gagal");
}
