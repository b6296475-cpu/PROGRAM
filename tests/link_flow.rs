// Uji alur LINK SUMBER PEMBARUAN GITHUB TERSIMPAN ADMIN (v2.9).
//
// Permintaan pemilik: "buat link github untuk update dan token bot, chat
// id tersimpan terus jadi pengguna operator tidak bisa memasukkannya
// sendiri ... yang bisa mensetting hanya admin dan yang operator hanya
// mengikuti apa yang disetting admin".
//
// Kasus uji:
//   1. /api/update/repo (baca): kosong di awal, terisi setelah dipasang,
//      kembali kosong setelah dihapus admin.
//   2. /api/update/repo-set HANYA admin: operator / tanpa role ditolak
//      403 AdminOnly; alamat dinormalisasi (https://github.com/u/r.git ->
//      "u/r"); alamat salah ditolak 400 TANPA mengubah link terpasang;
//      string kosong = hapus link.
//   3. Link tersimpan PERMANEN di config.json (folder data aplikasi).
//   4. Repo TERSIMPAN DIPAKSA pada update/check + update/download: permintaan
//      dengan repo lain (mis. "hacker/evil") tetap memakai repo yang
//      dipasang admin — server tiruan GitHub hanya mengenali u/r, jadi
//      keberhasilan cek/unduhan membuktikan repo tersimpan yang dipakai.
//      (Operator tidak bisa mengarahkan aplikasi ke repo lain.)

mod common;

use common::Server;
use std::io::Write;

/// SHA palsu yang stabil sepanjang uji (40 hex).
const SHA: &str = "abc123def4567890abc123def4567890abcdef12";

fn html_v(v: &str) -> Vec<u8> {
    format!(
        "<!DOCTYPE html><html><head><meta name=\"npb-version\" content=\"{}\"></head><body>UJI {}</body></html>",
        v, v
    )
    .into_bytes()
}

/// Paket zip pembaruan DI MEMORI (Stored supaya > ambang 1000 byte).
fn zip_uji(versi: &str) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts: zip::write::SimpleFileOptions =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let entri: Vec<(&str, Vec<u8>)> = vec![
        ("index.html", html_v(versi)),
        ("aset.txt", vec![b'x'; 2000]),
    ];
    for (nama, data) in entri {
        w.start_file(nama.to_string(), opts)
            .unwrap_or_else(|e| panic!("gagal menambah entri {}: {}", nama, e));
        w.write_all(&data).unwrap();
    }
    w.finish().unwrap().into_inner()
}

/// v3.11 (T8): MANIFEST.json bertanda tangan sah untuk zip versi v.
fn manifest_sah(v: &str, zip: &[u8]) -> Vec<u8> {
    let m = bli::manifest::Manifest {
        versi: v.trim_start_matches('v').to_string(),
        files: vec![bli::manifest::FileMan {
            nama: "Bli-update.zip".into(),
            sha: bli::manifest::sha256_hex(zip),
        }],
        commit: "tiruan".into(),
    };
    let tanda = bli::manifest::tandatangani(&m);
    bli::manifest::BerkasManifest { manifest: m, tanda }.ke_json().into_bytes()
}

/// Server tiruan GitHub yang HANYA mengenali repo u/r (pola tests/unduh_flow):
///   GET /repos/u/r                   -> {"default_branch":"main"}
///   GET /repos/u/r/commits/main      -> {"sha": SHA}
///   GET /u/r/<SHA>/dist/VERSION.txt -> "9.9"
///   GET /u/r/<SHA>/dist/Bli-update.zip -> paket v9.9
///   (alamat lain -> 404, termasuk repo hacker/evil)
fn jalankan_tiruan() -> u16 {
    let listener =
        std::net::TcpListener::bind(("127.0.0.1", 0)).expect("gagal memilih port tiruan");
    let port = listener.local_addr().unwrap().port();
    let server =
        tiny_http::Server::from_listener(listener, None).expect("gagal jalan server tiruan");
    std::thread::spawn(move || {
        let versi_txt = b"9.9".to_vec();
        let zip = zip_uji("v9.9");
        let manifest = manifest_sah("v9.9", &zip);
        for req in server.incoming_requests() {
            let url = req.url().split('?').next().unwrap_or("").to_string();
            let (status, data, ct): (u16, Vec<u8>, &str) = if url == "/repos/u/r" {
                (200, br#"{"default_branch":"main"}"#.to_vec(), "application/json")
            } else if url == "/repos/u/r/commits/main" {
                (
                    200,
                    format!("{{\"sha\":\"{}\"}}", SHA).into_bytes(),
                    "application/json",
                )
            } else if url == format!("/u/r/{}/dist/VERSION.txt", SHA) {
                (200, versi_txt.clone(), "text/plain")
            } else if url == format!("/u/r/{}/dist/Bli-update.zip", SHA) {
                (200, zip.clone(), "application/zip")
            } else if url == format!("/u/r/{}/dist/MANIFEST.json", SHA) {
                (200, manifest.clone(), "application/json")
            } else if url == "/u/r/HEAD/dist/MANIFEST.json" {
                (200, manifest.clone(), "application/json")
            } else {
                (404, b"404: Not Found".to_vec(), "text/plain")
            };
            let mut resp = tiny_http::Response::from_data(data).with_status_code(status);
            if let Ok(h) = tiny_http::Header::from_bytes(b"Content-Type".as_ref(), ct.as_bytes()) {
                resp = resp.with_header(h);
            }
            let _ = req.respond(resp);
        }
    });
    port
}

fn spawn_dengan_tiruan(tag: &str, port_tiruan: u16) -> Server {
    let alamat = format!("http://127.0.0.1:{}", port_tiruan);
    Server::spawn(
        tag,
        &[
            ("BLI_GH_API_BASE", alamat.as_str()),
            ("BLI_GH_RAW_BASE", alamat.as_str()),
        ],
    )
}

#[test]
fn uji_link_admin_saja() {
    let srv = Server::spawn("link-admin", &[]);
    // v2.99 (T3): login backend SUNGGUHAN — peran kini diverifikasi dari
    // sesi server, bukan field "role" JSON yang bisa dipalsukan.
    let ses_adm = srv.sesi_admin();
    let ses_op = srv.sesi_operator();

    // awal: belum ada link tersimpan — operator hanya melihat kosong
    let r = srv.jpost("update/repo", "{}");
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["repo"], serde_json::json!(""));

    // OPERATOR mencoba memasang => 403 AdminOnly (link hanya admin)
    let r = srv.jpost("update/repo-set", &srv.bs(r#"{"repo":"u/r"}"#, &ses_op));
    assert_eq!(r.status, 403, "{}", r.text());
    assert!(r.ada("AdminOnly"), "harus AdminOnly: {}", r.text());

    // tanpa sesi => 403 juga (belum login backend)
    let r = srv.jpost("update/repo-set", r#"{"repo":"u/r"}"#);
    assert_eq!(r.status, 403, "{}", r.text());

    // role:"admin" PALSU tanpa sesi => tetap 403 (peran frontend tak dipercaya)
    let r = srv.jpost("update/repo-set", r#"{"repo":"u/r","role":"admin"}"#);
    assert_eq!(r.status, 403, "{}", r.text());
    assert!(r.ada("AdminOnly"), "role palsu harus ditolak: {}", r.text());

    // link tetap kosong setelah penolakan
    let r = srv.jpost("update/repo", "{}");
    assert_eq!(r.json()["repo"], serde_json::json!(""));

    // ADMIN memasang alamat lengkap (.git) => dinormalisasi jadi "u/r"
    let r = srv.jpost(
        "update/repo-set",
        &srv.bs(r#"{"repo":"https://github.com/u/r.git"}"#, &ses_adm),
    );
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["repo"], serde_json::json!("u/r"));

    // tersimpan PERMANEN di config.json (folder data aplikasi)
    let cfg = std::fs::read_to_string(srv.test_dir.join("config.json"))
        .expect("config.json harus terbaca");
    assert!(
        cfg.contains("\"gh_repo\": \"u/r\""),
        "gh_repo harus ada di config.json: {}",
        cfg
    );

    // baca kembali: link sudah terpasang
    let r = srv.jpost("update/repo", "{}");
    assert_eq!(r.json()["repo"], serde_json::json!("u/r"));

    // alamat SALAH ditolak 400 — link terpasang TIDAK berubah
    let r = srv.jpost(
        "update/repo-set",
        &srv.bs(r#"{"repo":"repo tidak valid!"}"#, &ses_adm),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let r = srv.jpost("update/repo", "{}");
    assert_eq!(r.json()["repo"], serde_json::json!("u/r"));

    // ADMIN menghapus link (string kosong)
    let r = srv.jpost("update/repo-set", &srv.bs(r#"{"repo":""}"#, &ses_adm));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["repo"], serde_json::json!(""));
    let r = srv.jpost("update/repo", "{}");
    assert_eq!(r.json()["repo"], serde_json::json!(""));
}

#[test]
fn uji_link_repo_tersimpan_dipaksa() {
    let port = jalankan_tiruan();
    let srv = spawn_dengan_tiruan("link-paksa", port);

    // admin memasang link tersimpan u/r (v2.99: lewat sesi backend)
    let ses_adm = srv.sesi_admin();
    let r = srv.jpost("update/repo-set", &srv.bs(r#"{"repo":"u/r"}"#, &ses_adm));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["repo"], serde_json::json!("u/r"));

    // permintaan cek menyebut repo LAIN — host harus MEMAKSA repo
    // tersimpan admin (tiruan hanya mengenali u/r; repo lain = 404)
    let r = srv.jpost("update/check", r#"{"repo":"hacker/evil"}"#);
    assert_eq!(
        r.status,
        200,
        "cek harus jalan lewat repo TERSIMPAN admin, bukan repo permintaan: {}",
        r.text()
    );
    let j = r.json();
    assert_eq!(j["ok"], serde_json::json!(true), "isi: {}", r.text());
    assert_eq!(j["repoVersion"], serde_json::json!("9.9"), "isi: {}", r.text());

    // unduhan paket juga dipaksa ke repo tersimpan admin
    let r = srv.jpost("update/download", r#"{"repo":"hacker/evil"}"#);
    assert_eq!(
        r.status,
        200,
        "unduh harus jalan lewat repo TERSIMPAN admin: {}",
        r.text()
    );
    assert_eq!(r.json()["ok"], serde_json::json!(true), "isi: {}", r.text());
    assert_eq!(r.json()["version"], serde_json::json!("v9.9"));
    assert!(
        srv.app_dir.join("update").join("Bli-update.zip").exists(),
        "paket harus tertulis di update\\"
    );
}
