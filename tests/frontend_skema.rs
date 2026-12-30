// v3.15 (blueprint Fase 3 §3.4) — UJI SKEMA INDEXEDDB FRONTEND + AUDIT
// IMPOR-ULANG. Frontend tak punya harness uji JS; dua hal yang paling
// mudah melenceng diam-diam (versi skema & pola kunci anti-duplikasi)
// dijaga lewat pemeriksaan STATIS atas INDEX_HTML dari sisi Rust —
// masuk suite cargo test CI.
//
//   A. SKEMA EKSPLISIT: DB_VERSION konstan + riwayat versi di komentar;
//      DB_STORES satu sumber kebenaran (8 store termasuk meta); peta
//      migrasi DB_MIGRASI punya entri untuk SETIAP versi >= 9 (langkah
//      migrasi baru yang lupa entri = uji ini merah); openDB fast-path
//      & validasi memakai DB_STORES; meta dicatat atomik di transaksi
//      upgrade; tiap store MODULES ada di DB_STORES.
//   B. AUDIT IMPOR-ULANG TANPA DUPLIKASI (§3.4): setiap jalur impor
//      harus KUNCI (timpa), bukan tambah — riwayat IndexedDB
//      "date:"+tanggal; Hasil_Proses <tanggal>.json create:true; file
//      sumber Data_Diproses getFileHandle(nama,{create:true}) (nama
//      sama = timpa); manifest slot slots[rec.key] (kunci slot);
//      satu-satunya yang MENAMBAH adalah backup upload (uniqueName —
//      riwayat sengaja disimpan, bukan duplikasi liar).

const HTML: &str = include_str!("../src/frontend.rs");

/// ambil potongan setelah penanda pertama
fn setelah<'a>(h: &'a str, pat: &str) -> Option<&'a str> {
    let i = h.find(pat)? + pat.len();
    Some(&h[i..])
}

fn angka_setelah(pat: &str) -> Option<u32> {
    let s = setelah(HTML, pat)?;
    let n: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    n.parse().ok()
}

#[test]
fn uji_skema_indexeddb_eksplisit() {
    // versi skema konstan (v3.15 = 10; naikkan bersama entri DB_MIGRASI)
    assert_eq!(angka_setelah("const DB_VERSION="), Some(10), "DB_VERSION harus 10 (v3.15)");

    // DB_STORES: 8 store termasuk meta — satu sumber kebenaran
    let toko = setelah(HTML, "const DB_STORES=[").and_then(|s| s.split("];").next());
    let toko = toko.expect("DB_STORES tidak ketemu");
    for wajib in [
        "schedule", "pbro", "settings", "monitoring", "sumber", "sumberlog", "itb", "meta",
    ] {
        assert!(toko.contains(&format!("\"{}\"", wajib)), "DB_STORES kurang store {}", wajib);
    }

    // peta migrasi: SETIAP versi >= 9 wajib punya entri (baru lupa = merah)
    let migrasi = setelah(HTML, "const DB_MIGRASI={")
        .and_then(|s| s.split("};").next())
        .expect("DB_MIGRASI tidak ketemu");
    assert!(migrasi.contains("9:["), "migrasi v9 (itb) harus tercatat");
    assert!(migrasi.contains("[\"itb\"]"), "migrasi v9 = store itb");
    assert!(migrasi.contains("10:["), "migrasi v10 (meta) harus tercatat");
    assert!(migrasi.contains("[\"meta\"]"), "migrasi v10 = store meta");
    // entri untuk versi yang TIDAK dikenal (9..=10) tidak boleh ada
    for v in 11..=20 {
        assert!(
            !migrasi.contains(&format!("{}:[", v)),
            "migrasi memuat entri versi {} yang > DB_VERSION — entri basi",
            v
        );
    }

    // loop migrasi berjalan dari 1 sampai DB_VERSION, melewati versi lama
    assert!(
        HTML.contains("for(var v=1;v<=DB_VERSION;v++){"),
        "loop migrasi 1..=DB_VERSION wajib ada"
    );

    // jaring pengaman pra-v3.15: store inti tetap dibuat bila belum ada
    assert!(
        HTML.contains("[\"schedule\",\"pbro\",\"settings\",\"monitoring\",\"sumber\",\"sumberlog\"].forEach"),
        "jaring pengaman store inti pra-v3.15 wajib tetap ada"
    );

    // openDB fast-path & validasi memakai DB_STORES (bukan daftar lepas)
    assert!(
        HTML.contains("DB_STORES.every(function(n){return db.objectStoreNames.contains(n);})"),
        "fast-path openDB harus memakai DB_STORES"
    );
    assert!(
        HTML.contains("DB_STORES.filter(function(n){return !db.objectStoreNames.contains(n);})"),
        "validasi store-kurang harus memakai DB_STORES"
    );

    // meta dicatat ATOMIK di transaksi upgrade (d.transaction), kunci "versi"
    assert!(
        HTML.contains("d.transaction.objectStore(\"meta\")"),
        "penanda meta harus ditulis lewat transaksi upgrade"
    );
    assert!(
        HTML.contains(".put({skema:DB_VERSION,dari:dari,waktu:new Date().toISOString()},\"versi\")"),
        "rekaman meta {{skema,dari,waktu}} pada kunci \"versi\" wajib"
    );
}

#[test]
fn uji_modul_store_konsisten_db_stores() {
    // tiap MODULES.store yang dipakai dbPut riwayat harus ada di DB_STORES
    let toko = setelah(HTML, "const DB_STORES=[").and_then(|s| s.split("];").next()).unwrap();
    for m in ["schedule", "pbro", "monitoring", "itb"] {
        assert!(
            HTML.contains(&format!("store:\"{}\"", m)),
            "konfigurasi MODULES.{} hilang",
            m
        );
        assert!(toko.contains(&format!("\"{}\"", m)), "store modul {} tak ada di DB_STORES", m);
    }
}

#[test]
fn uji_impor_ulang_tanpa_duplikasi() {
    // (1) riwayat IndexedDB: kunci "date:"+tanggal -> proses ulang hari
    //     sama MENIMPA, tidak menambah baris kembar.
    assert!(
        HTML.contains("dbPut(MODULES[modul].store,\"date:\"+date,rec)"),
        "riwayat per modul harus berkunci date:<tanggal>"
    );
    // (2) Hasil_Proses\<modul>\<tanggal>.json — create:true = timpa
    assert!(
        HTML.contains("getFileHandle(date+\".json\",{create:true})"),
        "file hasil per tanggal harus timpa (create:true)"
    );
    // (3) file sumber Data_Diproses — nama sama = timpa
    assert!(
        HTML.contains("getFileHandle(file.name,{create:true})"),
        "file sumber harus timpa per nama (create:true)"
    );
    // (4) manifest slot — kunci slot (rec.key) = timpa entri slot
    assert!(
        HTML.contains("man.slots[rec.key] = {"),
        "manifest slot harus berkunci rec.key (timpa, bukan tambah)"
    );
    // (5) satu-satunya yang MENAMBAH: backup upload (riwayat disengaja)
    assert!(
        HTML.contains("uniqueName(bdir, f.name)"),
        "backup upload memakai uniqueName (riwayat sengaja — bukan duplikasi)"
    );
}
