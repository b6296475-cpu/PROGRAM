// Uji alur PERUBAHAN FRAC/KDSB/MINOR — sumber folder CUSTOM (v1.89).
//
// Laporan pengguna yang dilayani uji ini: "file prd sudah ada di output akan
// tetapi tidak terbaca h-1 maupun h". Akar masalahnya: tombol PILIH FOLDER
// (CUSTOM) di tab PERUBAHAN memanggil __NPB.pick("src") — sejak v1.15 host
// membalas folder APLIKASI TANPA DIALOG, sehingga:
//   1) pengguna tidak pernah bisa memilih folder sumbernya sendiri;
//   2) mesin perubahan memindai folder aplikasi (tanpa prdDD.csv) —
//      status H/H-1 di tab menampilkan "tidak ada" untuk h-1 DAN h
//      walau file prd benar-benar ada di folder data pengguna.
//
// Alur baru yang dibuktikan uji ini:
//   A. /api/pick purpose "custom" -> dialog folder -> root "custom<N>"
//      (tiap pemilihan dapat kunci berbeda; nama folder dilaporkan).
//   B. jembatan fs (fs/list) membaca root "custom<N>".
//   C. /api/convert/perubahan mode CUSTOM + customRootKey -> mesin native
//      membaca prdDD.csv DARI FOLDER PILIHAN (dibuktikan lewat nilai h-1/h
//      yang HANYA ada di folder custom, bukan folder utama).
//   D. kunci tidak sah / tidak dikenal -> fallback mesin JS (bukan error).
//   E. mode AUTO (YYBLN) tetap terbaca dari folder utama (regresi).

mod common;

use common::{PassFail, Server};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Header 9 kolom prdDD.csv persis keluaran LINE00.
const PRD_HEADER: &str = "plu,diskripsi,lokasi,type,kdsb,ptag,frac,minor_toko,qty_lpp\r\n";

/// Satu baris prdDD.csv (kolom sesuai header, urutan tetap).
fn prd_row(plu: &str, desc: &str, lokasi: &str, tipe: &str, kdsb: &str, frac: &str, mtoko: &str, qty: &str) -> String {
    format!("{},{},{},{},{},Y,{},{},{}\r\n", plu, desc, lokasi, tipe, kdsb, frac, mtoko, qty)
}

fn tulis(path: &PathBuf, isi: &str) {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).expect("gagal membuat folder fixture");
    }
    std::fs::write(path, isi).expect("gagal menulis fixture");
}

/// Folder prd versi UTAMA (maindata/output/2612):
/// - 0001 (TDKPICK): TIDAK berubah — frac 1->1, kdsb sama, minor_toko sama
/// - 0002 (NONRAK) : BERUBAH — frac 2->5, kdsb SB-02->SB-05, minor_toko 5->9
fn prd_utama(dd: u32) -> String {
    let (f2, k2, m2) = if dd >= 5 { ("5", "SB-05", "9") } else { ("2", "SB-02", "5") };
    let mut s = String::from(PRD_HEADER);
    s.push_str(&prd_row("0001", "Sepatu Roda", "A-01", "TDKPICK", "SB-01", "1", "3", "10"));
    s.push_str(&prd_row("0002", "Chitato", "B-02", "NONRAK", k2, f2, m2, "0"));
    s
}

/// Folder prd versi CUSTOM (customdata): pola perubahan BERBEDA dari utama
/// supaya uji bisa membuktikan folder mana yang benar-benar dibaca:
/// - 0001 (NONRAK) : BERUBAH — frac 1->4, kdsb SB-01->SB-09, minor_toko 3->8
/// - 0002 (TDKPICK): TIDAK berubah — frac 7, kdsb SB-07, minor_toko 70
fn prd_custom(dd: u32) -> String {
    let (f1, k1, m1) = if dd >= 5 { ("4", "SB-09", "8") } else { ("1", "SB-01", "3") };
    let mut s = String::from(PRD_HEADER);
    s.push_str(&prd_row("0001", "Sepatu Roda", "A-01", "NONRAK", k1, f1, m1, "10"));
    s.push_str(&prd_row("0002", "Chitato", "B-02", "TDKPICK", "SB-07", "7", "70", "0"));
    s
}

#[test]
fn uji_perubahan_sumber_custom() {
    let mut pf = PassFail::new();
    let test_dir = std::env::temp_dir().join(format!(
        "bli-perubahan-custom-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let app_dir = test_dir.join("app");
    let maindir = test_dir.join("maindata");
    let customdir = test_dir.join("customdata");
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::create_dir_all(maindir.join("output").join("2612")).unwrap();
    std::fs::create_dir_all(&customdir).unwrap();

    // fixture prd: utama (output/2612) + custom (customdata)
    for dd in 1..=5u32 {
        tulis(&maindir.join("output").join("2612").join(format!("prd{:02}.csv", dd)), &prd_utama(dd));
        tulis(&customdir.join(format!("prd{:02}.csv", dd)), &prd_custom(dd));
    }
    // line00.csv (keterangan) di folder utama — dipakai mesin frac
    tulis(
        &maindir.join("output").join("line00.csv"),
        "plu,diskripsi,lokasi,type,kdsb,ptag,qty_lpp,keterangan\r\n0001,Sepatu Roda,A-01,TDKPICK,SB-01,Y,10,PROMO GORENG\r\n0002,Chitato,B-02,NONRAK,SB-02,Y,0,\r\n",
    );

    let mut srv = Server::spawn_di(
        "perubahan-custom",
        &test_dir,
        &app_dir,
        &[
            ("BLI_TEST_PICK_DIR", maindir.to_str().unwrap()),
            ("BLI_TEST_PICK_CUSTOM_DIR", customdir.to_str().unwrap()),
        ],
    );

    println!("== 0. pasang folder data utama (seperti aplikasi sungguhan) ==");
    let r = srv.jpost("pick", r#"{"purpose":"main"}"#);
    pf.cek(
        r.status == 200 && r.json()["cancel"] == json!(false) && r.json()["name"] == json!("maindata"),
        "pick main -> maindata terpasang",
        &format!("pick main = {}", r.text()),
    );

    println!("== 1. pick purpose custom (dialog folder sumber) ==");
    let r = srv.jpost("pick", r#"{"purpose":"custom"}"#);
    pf.cek(
        r.status == 200,
        "pick custom status 200",
        &format!("pick custom status = {}", r.status),
    );
    let j = r.json();
    let key1 = j["root"].as_str().unwrap_or("").to_string();
    pf.cek(
        j["cancel"] == json!(false) && key1.starts_with("custom"),
        &format!("pick custom -> root \"{}\" + nama folder", key1),
        &format!("pick custom balas aneh: {}", r.text()),
    );
    pf.cek(
        j["name"] == json!("customdata"),
        "pick custom melaporkan nama folder",
        &format!("nama folder custom = {}", r.text()),
    );

    println!("== 2. jembatan fs pada root custom ==");
    let r = srv.jpost("fs/list", &json!({ "root": key1, "path": "" }).to_string());
    let names: Vec<String> = r
        .json()
        .as_array()
        .map(|a| a.iter().map(|x| x["name"].as_str().unwrap_or("").to_string()).collect())
        .unwrap_or_default();
    pf.cek(
        names.iter().any(|n| n == "prd05.csv"),
        "fs/list custom memuat prd05.csv",
        &format!("fs/list custom = {:?}", names),
    );

    println!("== 3. pemilihan kedua -> kunci root berbeda ==");
    let r = srv.jpost("pick", r#"{"purpose":"custom"}"#);
    let key2 = r.json()["root"].as_str().unwrap_or("").to_string();
    pf.cek(
        key2.starts_with("custom") && key2 != key1,
        &format!("root kedua beda ({} vs {})", key1, key2),
        &format!("root kedua = {}", r.text()),
    );

    println!("== 4. perubahan tanpa kunci / kunci tidak dikenal -> fallback ==");
    for (label, body) in [
        ("tanpa customRootKey", json!({"modKey":"frac","tanggal":"05/12/2026","folderName":"maindata","folderMode":"custom","customRoot":"[SUMBER FRAC] customdata"})),
        ("kunci tidak terdaftar", json!({"modKey":"frac","tanggal":"05/12/2026","folderName":"maindata","folderMode":"custom","customRoot":"[SUMBER FRAC] customdata","customRootKey":"custom999"})),
        ("kunci bukan custom<N>", json!({"modKey":"frac","tanggal":"05/12/2026","folderName":"maindata","folderMode":"custom","customRoot":"[SUMBER FRAC] customdata","customRootKey":"main"})),
    ] {
        let r = srv.jpost("convert/perubahan", &body.to_string());
        pf.cek(
            r.json()["fallback"] == json!(true),
            &format!("{} -> fallback", label),
            &format!("{} seharusnya fallback: {}", label, r.text()),
        );
    }

    println!("== 5. FRAC mode CUSTOM — baca dari folder pilihan ==");
    let per = json!({
        "modKey": "frac", "tanggal": "05/12/2026", "folderName": "maindata",
        "folderMode": "custom", "customRoot": "[SUMBER FRAC] customdata",
        "customRootKey": key1,
        "minorText": "plu,deskripsi\r\n0001,Sepatu Roda Roda\r\n0002,Chitato Besar\r\n",
        "minorName": "Minor.csv", "sumberDesc": {}, "sumberQty": {}, "sumberLoaded": false
    });
    let r = srv.jpost("convert/perubahan", &per.to_string());
    pf.cek(r.status == 200, "frac custom status 200", &format!("status = {}", r.status));
    let t = r.text();
    pf.cek(t.contains("\"ok\":true"), "frac custom ok:true", &format!("frac custom = {}", t));
    pf.cek(
        t.contains("\"files_read\":5"),
        "frac custom membaca 5 file prdDD",
        &format!("files_read salah: {}", t),
    );
    pf.cek(
        t.contains("\"final_count\":1") && t.contains("\"h_col\":\"frac05\"") && t.contains("\"prev_col\":\"frac04\""),
        "frac custom final 1 (0001) h=05 h-1=04",
        &format!("statistik frac custom: {}", t),
    );
    pf.cek(
        !t.contains("File H-1 (prd04.csv) tidak ada"),
        "tidak ada peringatan H-1 hilang",
        &format!("masih ada peringatan H-1: {}", t),
    );
    // v1.92: laporan HASIL disimpan ke laporan\ (history tetap di output\)
    let hasil = std::fs::read_to_string(maindir.join("laporan").join("Perubahan Frac.csv")).unwrap_or_default();
    pf.cek(
        hasil.contains("1,4,Perubahan Frac"),
        "hasil frac: h-1=1 h=4 dari folder CUSTOM",
        &format!("isi Perubahan Frac.csv: {}", hasil),
    );
    pf.cek(
        !hasil.contains("2,5,Perubahan Frac"),
        "hasil frac BUKAN pola folder utama (2,5)",
        &format!("terbaca folder utama?: {}", hasil),
    );

    println!("== 6. KDSB mode CUSTOM ==");
    let mut per_kd = per.clone();
    per_kd["modKey"] = json!("kdsb");
    per_kd["customRootKey"] = json!(key2);
    per_kd["customRoot"] = json!("[SUMBER KDSB] customdata");
    let r = srv.jpost("convert/perubahan", &per_kd.to_string());
    pf.cek(r.status == 200, "kdsb custom status 200", &format!("status = {}", r.status));
    let t = r.text();
    pf.cek(t.contains("\"ok\":true"), "kdsb custom ok:true", &format!("kdsb custom = {}", t));
    pf.cek(
        t.contains("\"final_count\":1"),
        "kdsb custom final 1 (0001 SB-01->SB-09)",
        &format!("statistik kdsb custom: {}", t),
    );
    let hasil = std::fs::read_to_string(maindir.join("laporan").join("Perubahan Kdsb.csv")).unwrap_or_default();
    pf.cek(
        hasil.contains("SB-01") && hasil.contains("SB-09"),
        "hasil kdsb: h-1=SB-01 h=SB-09 dari folder CUSTOM",
        &format!("isi Perubahan Kdsb.csv: {}", hasil),
    );
    pf.cek(
        !hasil.contains("SB-05"),
        "hasil kdsb BUKAN pola folder utama (SB-05)",
        &format!("terbaca folder utama?: {}", hasil),
    );

    println!("== 7. MINOR mode CUSTOM ==");
    let mut per_mn = per.clone();
    per_mn["modKey"] = json!("minor");
    per_mn["customRootKey"] = json!(key1);
    per_mn["customRoot"] = json!("[SUMBER MINOR] customdata");
    let r = srv.jpost("convert/perubahan", &per_mn.to_string());
    pf.cek(r.status == 200, "minor custom status 200", &format!("status = {}", r.status));
    let j: Value = r.json();
    pf.cek(
        j["result"]["final_count"] == json!(1),
        "minor custom final 1 (0001 3->8)",
        &format!("minor custom = {}", r.text()),
    );
    let hasil = std::fs::read_to_string(maindir.join("laporan").join("Perubahan Minor.csv")).unwrap_or_default();
    pf.cek(
        hasil.contains("3,8,Perubahan Minor"),
        "hasil minor: h-1=3 h=8 dari folder CUSTOM",
        &format!("isi Perubahan Minor.csv: {}", hasil),
    );

    println!("== 8. regresi: mode AUTO tetap dari folder utama ==");
    let mut per_auto = per.clone();
    per_auto["folderMode"] = json!("auto");
    per_auto["customRoot"] = json!("");
    per_auto["customRootKey"] = json!(null);
    let r = srv.jpost("convert/perubahan", &per_auto.to_string());
    pf.cek(r.status == 200, "frac auto status 200", &format!("status = {}", r.status));
    let t = r.text();
    pf.cek(
        t.contains("\"ok\":true") && t.contains("\"final_count\":1"),
        "frac auto final 1 (0002 2->5 dari utama)",
        &format!("frac auto = {}", t),
    );
    let hasil = std::fs::read_to_string(maindir.join("laporan").join("Perubahan Frac.csv")).unwrap_or_default();
    pf.cek(
        hasil.contains("2,5,Perubahan Frac"),
        "hasil frac auto: pola folder utama (2,5)",
        &format!("isi Perubahan Frac.csv (auto): {}", hasil),
    );

    srv.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
    assert!(
        pf.ringkas(),
        "ada pemeriksaan yang gagal pada alur perubahan sumber custom"
    );
}

/// v3.23 (laporan pemilik: "setiap proses perubahan minor aplikasi
/// mengalami crash dan close sendiri"): fallback desc/qty SUMBER tidak
/// lagi dikirim utuh di body — host membacanya SENDIRI dari salinan slot
/// di FOLDER DATA\SUMBER\<slot>\<tanggal>\ (penanda sumberDariFolder).
/// Dibuktikan: proses FRAC (satu-satunya modus pemakai fallback sumber)
/// tanpa sumberDesc/sumberQty sama sekali tetap memuat fallback dari
/// SUMBER\MINOR + SUMBER\LPP (log "1 desc + 1 qty siap"); tanpa penanda
/// -> jalur lawas tetap jalan (regresi kompatibilitas).
/// Bonus temuan: modus MINOR/KDSB TIDAK PERNAH memakai fallback sumber —
/// pengiriman map utuh selama ini pemborosan murni (pemicu crash).
#[test]
fn uji_perubahan_sumber_dari_folder_v323() {
    let mut pf = PassFail::new();
    let test_dir = std::env::temp_dir().join(format!(
        "bli-perubahan-sumfolder-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let app_dir = test_dir.join("app");
    let maindir = test_dir.join("maindata");
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::create_dir_all(maindir.join("output").join("2612")).unwrap();

    // prd: 0002 deskripsi + qty_lpp KOSONG (supaya fallback sumber terlihat)
    // + frac BERUBAH 2->5 mulai dd 5 (supaya masuk laporan perubahan)
    let prd_min = |dd: u32| -> String {
        let (m2, f2) = if dd >= 5 { ("9", "5") } else { ("5", "2") };
        let mut s = String::from(PRD_HEADER);
        s.push_str(&prd_row("0001", "Sepatu Roda", "A-01", "TDKPICK", "SB-01", "1", "3", "10"));
        s.push_str(&prd_row("0002", "", "B-02", "NONRAK", "SB-02", f2, m2, ""));
        s
    };
    for dd in 1..=5u32 {
        tulis(&maindir.join("output").join("2612").join(format!("prd{:02}.csv", dd)), &prd_min(dd));
    }
    // salinan slot SUMBER di folder data: tanggal LAMA (kalahan) + BARU
    tulis(
        &maindir.join("SUMBER").join("MINOR").join("2026-12-01").join("minor.csv"),
        "PLU,DESKRIPSI\r\n0002,DESKRIPSI-LAMA\r\n",
    );
    tulis(
        &maindir.join("SUMBER").join("MINOR").join("2026-12-30").join("minor.csv"),
        "PLU,DESC2\r\n0002,Chitato Sapi 70g\r\n",
    );
    tulis(
        &maindir.join("SUMBER").join("LPP").join("2026-12-30").join("lpp.csv"),
        "PRDCD,QTY_LPP\r\n0002,7\r\n",
    );

    let mut srv = Server::spawn_di(
        "perubahan-sumfolder",
        &test_dir,
        &app_dir,
        &[("BLI_TEST_PICK_DIR", maindir.to_str().unwrap())],
    );
    let r = srv.jpost("pick", r#"{"purpose":"main"}"#);
    pf.cek(r.status == 200 && r.json()["name"] == json!("maindata"), "folder utama terpasang", &r.text());

    println!("== A. FRAC sumberDariFolder:true (body TANPA map sumber) ==");
    // modKey FRAC = satu-satunya modus yang memakai fallback sumber
    // (minor/kdsb tidak pernah memakainya — selama ini frontend tetap
    // mengirim map utuh = pemborosan murni, pemicu crash v3.23 perbaiki).
    let body = json!({
        "modKey": "frac", "tanggal": "05/12/2026", "folderName": "maindata",
        "folderMode": "auto", "sumberLoaded": true, "sumberDariFolder": true
    });
    pf.cek(body.to_string().len() < 400, "body permintaan KECIL (tanpa map utuh)", "body membesar");
    let r = srv.jpost("convert/perubahan", &body.to_string());
    pf.cek(r.status == 200, "frac status 200", &format!("{} {}", r.status, r.text()));
    let t = r.text();
    pf.cek(t.contains("\"ok\":true") && t.contains("\"final_count\":1"), "frac ok (0002 berubah 2->5)", &t);
    pf.cek(t.contains("\"files_read\":5"), "5 file prd dibaca", &t);
    // bukti utama: HOST memuat sumber sendiri dari folder — log proses
    // mencatat "1 desc + 1 qty siap dari SUMBER DATA" padahal body TIDAK
    // membawa sumberDesc/sumberQty sama sekali. (Fallback desc/qty di
    // mesin berlaku untuk PLU file plu.csv LINE00 yang tidak ada di prdDD
    // — perilaku 1:1 mesin JS; tanggal-terbaru-menang diuji unit
    // test_baca_sumber_folder.)
    pf.cek(
        t.contains("1 desc + 1 qty siap dari SUMBER DATA"),
        "log: sumber dimuat HOST dari FOLDER DATA\\SUMBER (1 desc + 1 qty)",
        &format!("log sumber tidak terlihat: {}", t),
    );

    println!("== B. regresi: TANPA sumberDariFolder -> jalur lawas tetap jalan ==");
    let body_lama = json!({
        "modKey": "frac", "tanggal": "05/12/2026", "folderName": "maindata",
        "folderMode": "auto", "sumberLoaded": false
    });
    let r = srv.jpost("convert/perubahan", &body_lama.to_string());
    pf.cek(r.status == 200, "frac jalur lawas tetap 200", &format!("{} {}", r.status, r.text()));
    let t2 = r.text();
    pf.cek(t2.contains("\"ok\":true"), "frac jalur lawas ok", &t2);
    pf.cek(
        t2.contains("SUMBER DATA belum lengkap") && !t2.contains("siap dari SUMBER DATA"),
        "jalur lawas (tanpa penanda) tidak membaca folder sumber",
        &format!("log sumber nyasar: {}", t2),
    );

    println!("== C. v3.24: MINOR tidak memuat sumber sama sekali (frac-only) ==");
    let body_min = json!({
        "modKey": "minor", "tanggal": "05/12/2026", "folderName": "maindata",
        "folderMode": "auto", "sumberLoaded": true, "sumberDariFolder": true
    });
    let r = srv.jpost("convert/perubahan", &body_min.to_string());
    pf.cek(r.status == 200, "minor status 200", &format!("{} {}", r.status, r.text()));
    let t3 = r.text();
    pf.cek(t3.contains("\"ok\":true"), "minor ok", &t3);
    pf.cek(
        !t3.contains("siap dari SUMBER DATA"),
        "MINOR tidak memuat MINOR/LPP dari folder (±115 MB sia-sia — hanya FRAC yang memakai fallback)",
        &format!("minor memuat sumber?: {}", t3),
    );

    srv.henti();
    let _ = std::fs::remove_dir_all(&test_dir);
    assert!(pf.ringkas(), "ada pemeriksaan yang gagal pada alur sumber-dari-folder v3.23");
}
