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
