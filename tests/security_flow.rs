// v2.98 — UJI KEAMANAN (blueprint Fase 1, "perubahan keamanan memiliki
// test negatif, bukan hanya test jalur sukses"):
//   1. GUARD ORIGIN: permintaan menyertakan header Origin dari halaman
//      web LAIN ditolak 403 SecurityError SEBELUM token dibaca; Origin
//      loopback (aplikasi sendiri) & tanpa Origin (klien/alat uji) lolos.
//   2. BATAS BODY PER ENDPOINT: endpoint ringan (log) menerima isi kecil
//      dan menolak isi melebihi batas dengan 413; endpoint PEMROSESAN
//      (convert/line00) tetap memakai batas besar — isi yang sama tidak
//      tertolak 413 (batas ringan kecil khusus uji lewat env
//      BLI_BODY_LIMIT_RINGAN supaya kasus 413 teruji cepat).
//   3. RNG FAIL-CLOSED: dua token/id tidak pernah sama, panjang & bentuk
//      heksadesimal sah (sanity — jalur gagal-acak memang menghentikan
//      proses, tidak bisa diuji positif di sini).
// v3.00 (T5):
//   4. TOLAK SYMLINK: tautan yang ditanam di dalam folder data TIDAK bisa
//      dipakai "kabur" dari root — fs/stat, list, read, write, mkdir,
//      remove lewat komponen symlink ditolak 403 SecurityError; file
//      asli di dalam root tetap berfungsi normal (regresi).

mod common;

use common::Server;

#[test]
fn uji_origin_guard() {
    let srv = Server::spawn("sec-origin", &[]);
    let tok = srv.token.clone();
    // Origin dari situs luar -> 403 SecurityError (sebelum cek token:
    // bahkan DENGAN token valid pun ditolak).
    let r = common::http(
        srv.port,
        "POST",
        "/api/versions",
        &[("Content-Type", "application/json"), ("Origin", "http://contoh-jelek.example"), ("X-NPB-Token", tok.as_str())],
        b"{}",
    );
    assert_eq!(r.status, 403, "origin luar harus 403: {}", r.text());
    assert!(r.ada("SecurityError"), "kode harus SecurityError: {}", r.text());

    // Origin "null" (file://) -> 403 juga.
    let r = common::http(
        srv.port,
        "POST",
        "/api/versions",
        &[("Content-Type", "application/json"), ("Origin", "null"), ("X-NPB-Token", tok.as_str())],
        b"{}",
    );
    assert_eq!(r.status, 403, "origin file:// harus 403: {}", r.text());

    // Origin loopback (aplikasi sendiri di port lain) -> LOLOS.
    let r = common::http(
        srv.port,
        "POST",
        "/api/versions",
        &[("Content-Type", "application/json"), ("Origin", "http://127.0.0.1:39999"), ("X-NPB-Token", tok.as_str())],
        b"{}",
    );
    assert_eq!(r.status, 200, "origin loopback harus lolos: {}", r.text());

    // Tanpa Origin (alat uji/curl; jpost tidak mengirim Origin) -> lolos.
    let r = srv.jpost("versions", "{}");
    assert_eq!(r.status, 200, "tanpa origin harus lolos: {}", r.text());
}

#[test]
fn uji_batas_body_per_endpoint() {
    // batas ringan dikecilkan khusus uji: 1 KB
    let srv = Server::spawn("sec-body", &[("BLI_BODY_LIMIT_RINGAN", "1024")]);
    let tok = srv.token.clone();
    let hdr_ok = [("Content-Type", "application/json"), ("X-NPB-Token", tok.as_str())];

    // endpoint ringan (/api/log): isi kecil -> 200
    let kecil = format!("{{\"level\":\"info\",\"msg\":\"{}\"}}", "a".repeat(200));
    let r = common::http(srv.port, "POST", "/api/log", &hdr_ok, kecil.as_bytes());
    assert_eq!(r.status, 200, "isi kecil harus diterima: {}", r.text());

    // endpoint ringan: isi 2 KB (di atas batas 1 KB) -> 413
    let besar = format!("{{\"level\":\"info\",\"msg\":\"{}\"}}", "a".repeat(2048));
    let r = common::http(srv.port, "POST", "/api/log", &hdr_ok, besar.as_bytes());
    assert_eq!(r.status, 413, "isi melebihi batas ringan harus 413: {}", r.text());
    assert!(r.ada("terlalu besar"), "pesan 413 jelas: {}", r.text());

    // endpoint PEMROSESAN (/api/convert/line00): isi 2 KB yang sama TIDAK
    // tertolak 413 (batas besar tetap berlaku) — respon apa pun dari
    // mesin (400 parameter dsb.) sah, asalkan bukan 413 batas ringan.
    let r = common::http(srv.port, "POST", "/api/convert/line00", &hdr_ok, besar.as_bytes());
    assert_ne!(r.status, 413, "endpoint pemrosesan tidak memakai batas ringan: {} {}", r.status, r.text());
}

#[test]
fn uji_rng_fail_closed_sanity() {
    // getrandom adalah sumber tunggal (fallback deterministik dihapus);
    // sanity: token 32 heks & unik antar-panggilan, id OTP 8 heks & unik.
    let t1 = bli::state::new_token();
    let t2 = bli::state::new_token();
    assert_eq!(t1.len(), 32, "token 32 karakter heksadesimal");
    assert!(t1.chars().all(|c| c.is_ascii_hexdigit()), "token heksadesimal");
    assert_ne!(t1, t2, "dua panggilan token tidak boleh sama");
    let i1 = bli::otp::generate_id();
    let i2 = bli::otp::generate_id();
    assert_eq!(i1.len(), 8, "id OTP 8 karakter heksadesimal");
    assert!(i1.chars().all(|c| c.is_ascii_hexdigit()), "id heksadesimal");
    assert_ne!(i1, i2, "dua id tidak boleh sama");
}

/// v3.00 (blueprint T5): symlink ditanam di dalam FOLDER DATA menunjuk ke
/// file/folder DI LUAR root tidak bisa dipakai fs/* untuk membaca/menulis/
/// membuat/menghapus — semuanya 403 SecurityError; jalur asli tanpa
/// tautan tetap berfungsi (regresi).
#[cfg(unix)] // symlink tak butuh hak istimewa di Linux CI (uji-linux)
#[test]
fn uji_tolak_symlink_dalam_root() {
    // ---- folder uji: app + main (folder data) + luar (rahasia di luar root) ----
    let test_dir = std::env::temp_dir().join(format!(
        "bli-sec-symlink-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let app = test_dir.join("app");
    let main = test_dir.join("datautama");
    let luar = test_dir.join("luar");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(main.join("sub")).unwrap();
    std::fs::create_dir_all(&luar).unwrap();
    // isi nyata di dalam root + rahasia di luar root
    std::fs::write(main.join("sub").join("file-nyata.txt"), b"isi-nyata").unwrap();
    std::fs::write(luar.join("rahasia-luar.txt"), b"JANGAN-DIBACA").unwrap();
    // TAUTAN JAHAT di dalam root menunjuk keluar (relatif, seperti nyata)
    std::os::unix::fs::symlink("../luar/rahasia-luar.txt", main.join("curi-file")).unwrap();
    std::os::unix::fs::symlink("../luar", main.join("curi-folder")).unwrap();
    // config.json: main = folder data, ditulis SEBELUM server jalan
    std::fs::write(
        test_dir.join("config.json"),
        serde_json::json!({ "folder": main.to_string_lossy() }).to_string(),
    )
    .unwrap();

    let mut srv = Server::spawn_di("sec-symlink", &test_dir, &app, &[]);

    println!("== A. fs/read lewat symlink FILE -> 403 (bukan isi luar!) ==");
    let r = srv.jpost("fs/read", r#"{"root":"main","path":"curi-file"}"#);
    assert_eq!(r.status, 403, "read lewat symlink harus 403: {}", r.text());
    assert!(r.ada("SecurityError"), "kode harus SecurityError: {}", r.text());
    assert!(!r.text().contains("JANGAN-DIBACA"), "isi luar TIDAK boleh terbaca: {}", r.text());

    println!("== B. fs/stat lewat symlink -> 403 ==");
    let r = srv.jpost("fs/stat", r#"{"root":"main","path":"curi-file"}"#);
    assert_eq!(r.status, 403, "stat lewat symlink: {} {}", r.status, r.text());

    println!("== C. fs/list lewat symlink FOLDER -> 403 (daftar luar bocor?) ==");
    let r = srv.jpost("fs/list", r#"{"root":"main","path":"curi-folder"}"#);
    assert_eq!(r.status, 403, "list lewat symlink: {} {}", r.status, r.text());
    assert!(!r.text().contains("rahasia-luar"), "nama file luar tidak boleh muncul: {}", r.text());

    println!("== D. fs/write MENIMPA target symlink -> 403 ==");
    let tok = srv.token.clone();
    let r = common::http(
        srv.port,
        "PUT",
        "/api/fs/write?root=main&path=curi-file",
        &[("X-NPB-Token", tok.as_str())],
        b"serangan",
    );
    assert_eq!(r.status, 403, "write menimpa symlink: {} {}", r.status, r.text());
    assert_eq!(
        std::fs::read(luar.join("rahasia-luar.txt")).unwrap(),
        b"JANGAN-DIBACA",
        "file luar TIDAK boleh tertimpa"
    );

    println!("== E. fs/write di DALAM folder symlink -> 403 ==");
    let r = common::http(
        srv.port,
        "PUT",
        "/api/fs/write?root=main&path=curi-folder/serang.txt",
        &[("X-NPB-Token", tok.as_str())],
        b"serangan",
    );
    assert_eq!(r.status, 403, "write dalam symlink: {} {}", r.status, r.text());
    assert!(!luar.join("serang.txt").exists(), "file luar tidak boleh tercipta");

    println!("== F. fs/mkdir + fs/remove lewat symlink -> 403 ==");
    let r = srv.jpost("fs/mkdir", r#"{"root":"main","path":"curi-folder/target"}"#);
    assert_eq!(r.status, 403, "mkdir lewat symlink: {} {}", r.status, r.text());
    let r = srv.jpost("fs/remove", r#"{"root":"main","path":"curi-folder","recursive":true}"#);
    assert_eq!(r.status, 403, "remove lewat symlink: {} {}", r.status, r.text());
    assert!(luar.join("rahasia-luar.txt").exists(), "isi luar tidak boleh terhapus");

    println!("== G. REGRESI: jalur asli tanpa symlink tetap berfungsi ==");
    let r = srv.jpost("fs/read", r#"{"root":"main","path":"sub/file-nyata.txt"}"#);
    assert_eq!(r.status, 200, "read file nyata: {} {}", r.status, r.text());
    assert_eq!(r.body, b"isi-nyata", "isi file nyata harus persis");
    let r = srv.jpost("fs/list", r#"{"root":"main","path":""}"#);
    assert_eq!(r.status, 200, "list root utama: {}", r.status);
    let r = srv.jpost("fs/touch", r#"{"root":"main","path":"sub/baru.txt"}"#);
    assert_eq!(r.status, 200, "touch file baru: {} {}", r.status, r.text());
    assert!(main.join("sub").join("baru.txt").exists(), "file baru harus tercipta");
    let r = common::http(
        srv.port,
        "PUT",
        "/api/fs/write?root=main&path=sub/tulis.txt",
        &[("X-NPB-Token", tok.as_str())],
        b"tersimpan",
    );
    assert_eq!(r.status, 200, "write file baru: {} {}", r.status, r.text());
    assert_eq!(std::fs::read(main.join("sub").join("tulis.txt")).unwrap(), b"tersimpan");

    srv.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
}
