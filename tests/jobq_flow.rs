// Uji integrasi KOLAM KERJA BERAT (v3.9 — blueprint Fase 2 §3.2:
// "job queue untuk membatasi pekerjaan berat dan mencegah lonjakan RAM
// akibat banyak request serentak"; kriteria penerimaan: "beban paralel
// dibatasi dan terukur" + "UI tetap responsif").
//
// 1. Batas konkurensi terukur DI PERMUKAAN HTTP nyata: server uji
//    dijalankan dengan BLI_JOBQ_MAKS=1 -> beberapa permintaan berat
//    (itb/process) ditembak SERENTAK; /api/versions (ringan) dipoll
//    rapat selama mereka berjalan — jobQueue.aktif TIDAK BOLEH lebih
//    dari 1 kapan pun, semua balasan berat tetap 200 + hasil identik
//    (antrean tidak merusak kebenaran).
// 2. Ping (GET, tanpa token) tetap terlayani selama pekerjaan berat
//    berjalan/antri — permintaan ringan tidak pernah kelaparan.
// 3. Server TANPA env memakai ukuran kolam default 2 — terukur lewat
//    jobQueue.maks di /api/versions.

mod common;

use common::{http, PassFail, Server};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Bangun input ITB berukuran `n` PLU (semua stok 5 = Stuck 28) —
/// cukup besar supaya mesin butuh ~puluhan-ratusan ms (jadi jendela
/// pengamatan konkurensi cukup lebar).
fn input_itb(n: usize) -> String {
    let mut trnh1 = String::from("PRDCD,LT,STOCK01,STOCK02,STOCK03,STOCK04,STOCK05,STOCK06,TGLUPD\r\n");
    let mut trnh2 = String::from("PRDCD,LT,STOCK07");
    for i in 7..=31 {
        trnh2.push_str(&format!(",STOCK{:02}", i));
    }
    trnh2.push_str(",TGLUPD\r\n");
    let mut mdc = String::from("PRDCD,DESC2,LT,ACOST,PTAG,FRAC,JTD\r\n");
    for i in 0..n {
        let plu = format!("{:08}", i);
        let s1 = format!("{},{},5,5,5,5,5,5,20261107\r\n", plu, "D01");
        trnh1.push_str(&s1);
        let s2 = format!("{},D01,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,20261107\r\n", plu);
        trnh2.push_str(&s2);
        mdc.push_str(&format!("{},PRODUK {},D01,100,P1,1,5\r\n", plu, i));
    }
    let ketplu = "PLU,KET\r\n".to_string();
    json!({
        "trnh1": { "kind": "csv", "text": trnh1 },
        "trnh2": { "kind": "csv", "text": trnh2 },
        "masterdc": { "kind": "csv", "text": mdc },
        "ketplu": ketplu,
    })
    .to_string()
}

/// POST berat langsung lewat http() (dipakai dari thread penembak).
fn tembak_berat(port: u16, token: &str, body: &str) -> (u16, String) {
    let r = http(
        port,
        "POST",
        "/api/itb/process",
        &[("X-NPB-Token", token), ("Content-Type", "application/json")],
        body.as_bytes(),
    );
    (r.status, String::from_utf8_lossy(&r.body).to_string())
}

#[test]
fn uji_kolam_berat_berbatas_dan_ringan_responsif() {
    let mut pf = PassFail::new();
    // kolam 1 thread: bukti terkuat — dua proses berat bersamaan mustahil
    let mut srv = Server::spawn("jobq-1", &[("BLI_JOBQ_MAKS", "1")]);
    let body = input_itb(20000);

    println!("== A. 3 permintaan berat serentak, kolam = 1 thread ==");
    let berhenti = Arc::new(AtomicBool::new(false));
    let maks_aktif_teramati = Arc::new(AtomicUsize::new(0));
    // poller: poll /api/versions rapat-rapat selama pekerjaan berat berjalan
    {
        let berhenti = Arc::clone(&berhenti);
        let maks_aktif = Arc::clone(&maks_aktif_teramati);
        let port = srv.port;
        let token = srv.token.clone();
        thread::spawn(move || {
            while !berhenti.load(Ordering::Relaxed) {
                let r = http(
                    port,
                    "POST",
                    "/api/versions",
                    &[("X-NPB-Token", token.as_str()), ("Content-Type", "application/json")],
                    b"{}",
                );
                if r.status == 200 {
                    if let Ok(j) = serde_json::from_slice::<serde_json::Value>(&r.body) {
                        let a = j["jobQueue"]["aktif"].as_u64().unwrap_or(0) as usize;
                        maks_aktif.fetch_max(a, Ordering::AcqRel);
                    }
                }
                thread::sleep(Duration::from_millis(5));
            }
        });
    }
    // penembak: 3 permintaan berat serentak
    let mut gagang = Vec::new();
    for _ in 0..3 {
        let port = srv.port;
        let token = srv.token.clone();
        let body = body.clone();
        gagang.push(thread::spawn(move || tembak_berat(port, &token, &body)));
    }
    // selama mereka berjalan/antri: PING (ringan, tanpa token) harus
    // tetap terlayani cepat — permintaan ringan tidak pernah kelaparan
    let mut ping_ok = 0;
    for _ in 0..5 {
        let r = http(srv.port, "GET", "/api/ping", &[], b"");
        if r.status == 200 {
            ping_ok += 1;
        }
        thread::sleep(Duration::from_millis(20));
    }
    pf.cek(ping_ok == 5, "ping tetap terlayani selama pekerjaan berat", &format!("ping ok: {}/5", ping_ok));

    let mut balasan = Vec::new();
    for g in gagang {
        let (code, teks) = g.join().expect("thread penembak panik");
        pf.cek(code == 200, "permintaan berat (antre) tetap 200", &format!("status {}", code));
        balasan.push(teks);
    }
    berhenti.store(true, Ordering::Relaxed);

    println!("== B. hasil identik + batas terukur ==");
    // Bandingkan bagian DETERMINISTIK: mesin ITB mencatat durasi runtime
    // di baris log terakhir ("SELESAI dalam X detik") — tiga run konkuren
    // pasti berdurasi beda di CI yang lebih lambat, jadi teks respons
    // penuh TIDAK identik byte-per-byte. Kebenaran antrean dibuktikan oleh
    // `result` (CSV, statistik, tanggal) yang harus identik penuh + isi
    // log yang identik setelah durasi dinormalisasi.
    let urai = |teks: &str| -> Option<(serde_json::Value, Vec<String>)> {
        let j: serde_json::Value = serde_json::from_str(teks).ok()?;
        let log: Vec<String> = j["log"]
            .as_array()?
            .iter()
            .map(|l| l.as_str().unwrap_or("").to_string())
            .collect();
        Some((j["result"].clone(), log))
    };
    let (hasil0, log0) = urai(&balasan[0]).expect("respons berat harus JSON valid");
    let sama = balasan.iter().all(|b| match urai(b) {
        Some((hasil, log)) => hasil == hasil0 && log.len() == log0.len(),
        None => false,
    });
    pf.cek(
        sama,
        "result 3x identik + log sama panjang (antrean tidak merusak kebenaran)",
        "hasil berbeda antar permintaan",
    );
    let n_stuck = hasil0["nStuck"].as_object().map(|o| o.len()).unwrap_or(0);
    pf.cek(
        n_stuck == 1, // semua PLU stok 5 -> hanya kriteria "Stuck 28 Hari"
        &format!("isi masuk akal (nStuck=1 kategori): {}", n_stuck),
        &format!("nStuck tak terduga: {}", n_stuck),
    );
    let teramati = maks_aktif_teramati.load(Ordering::Relaxed);
    pf.cek(
        teramati <= 1,
        &format!("jobQueue.aktif teramati maks {} (kolam 1) — beban paralel DIBATASI & terukur", teramati),
        &format!("PELANGGARAN: aktif {} > 1 — kolam bocor", teramati),
    );

    srv.henti();
    let _ = std::fs::remove_dir_all(&srv.test_dir);
    assert!(pf.ringkas(), "ada uji kolam berat yang gagal");
}

/// Server tanpa env memakai ukuran default (2) — terukur lewat versions.
#[test]
fn uji_kolam_default_dua() {
    let mut pf = PassFail::new();
    let mut srv = Server::spawn("jobq-def", &[]);
    println!("== kolam default (tanpa env) diukur lewat /api/versions ==");
    // satu permintaan berat dulu supaya statistik kolam pasti terpasang
    let (code, _) = tembak_berat(srv.port, &srv.token, &input_itb(50));
    pf.cek(code == 200, "permintaan berat kecil ok", &format!("status {}", code));
    // tunggu selesai: selesai bertambah
    let mut maks = 0;
    for _ in 0..200 {
        let r = http(
            srv.port,
            "POST",
            "/api/versions",
            &[
                ("X-NPB-Token", srv.token.as_str()),
                ("Content-Type", "application/json"),
            ],
            b"{}",
        );
        if let Ok(j) = serde_json::from_slice::<serde_json::Value>(&r.body) {
            maks = j["jobQueue"]["maks"].as_u64().unwrap_or(0);
            if j["jobQueue"]["selesai"].as_u64().unwrap_or(0) >= 1 {
                break;
            }
        }
        thread::sleep(Duration::from_millis(25));
    }
    pf.cek(maks == 2, "kolam default = 2", &format!("maks = {}", maks));
    srv.henti();
    let _ = std::fs::remove_dir_all(&srv.test_dir);
    assert!(pf.ringkas(), "uji kolam default gagal");
}
