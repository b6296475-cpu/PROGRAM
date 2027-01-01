// v3.14 (blueprint Fase 3 batch-2 — modularisasi api.rs): endpoint MESIN PROSES BERAT (kkso/dpddup/expdate/itb/convert).
// Dipindah APA ADANYA dari src/api/mod.rs — tanpa perubahan perilaku
// (fungsi jadi pub(super) agar router mod.rs dapat memanggil; dijaga
// uji regresi penuh 29 suite).
use super::*;

/// v3.17 (blueprint Fase 5 §3.6 Diagnostic Center — "durasi proses per
/// modul"): bungkus satu proses mesin dengan pengukuran durasi; hasil
/// masuk AppState.diag (jumlah/total/terakhir per modul) dan tampil di
/// /api/diagnostic. Statistik TIDAK mengubah jalur proses sedikit pun.
pub(super) fn ukur_modul(state: &AppState, nama: &str, f: impl FnOnce() -> Reply) -> Reply {
    let t0 = std::time::Instant::now();
    let r = f();
    state.catat_modul(nama, t0.elapsed().as_millis() as u64);
    r
}

/// POST /api/convert/line00 — mesin CONVERT LINE00 native (v1.77).
/// Menerima teks CSV input + tanggal, memproses 14 langkah di Rust, lalu
/// menulis hasil (BOM UTF-8 + CRLF) langsung ke folder data utama.
/// Bila folder yang dipilih halaman bukan folder utama host (atau belum
/// ada), balas {"fallback":true} supaya halaman memakai mesin JS-nya.
/// Waktu HARI INI (UTC) "YYYYMMDD" — dipakai validasi tanggal file MSTXHG
/// (ala kkso.prg IF XTG#DATE()); basis UTC seperti CI.
pub(super) fn today_ymd_utc() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    crate::jsutil::ms_to_ymd(ms)
}

/// POST /api/kkso/process — mesin native KKSO (v1.78, port 1:1 dari mesin JS).
/// Berbeda dari line00: TIDAK menulis ke folder data (laporan disajikan ke
/// halaman, penulisan tetap oleh saveOutputs JS) sehingga tidak ada syarat
/// folder utama / fallback — host lama (exe tanpa endpoint) cukup balas 404.
pub(super) fn api_kkso_process(_state: &AppState, body: &[u8]) -> Reply {
    let v: serde_json::Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            return err_reply(&ApiError::bad_request(format!(
                "Parameter kkso tidak valid: {}",
                e
            )))
        }
    };
    let today = today_ymd_utc();
    let inp = match crate::kkso::input_from_value(&v, &today) {
        Ok(i) => i,
        Err(m) => return err_reply(&ApiError::bad_request(m)),
    };
    // v3.6 (Fase 2 batch-3): pohon JSON permintaan di-DROP sebelum mesin
    // jalan — teks file sudah tersalin ke input bertipe; tanpa ini pohon
    // (berisi seluruh isi file) hidup BERSAMA salinannya selama proses.
    drop(v);
    match crate::kkso::kkso_run(&inp) {
        Ok(out) => {
            // v3.6 (Fase 2 batch-3): serialisasi LANGSUNG dari struct —
            // pohon Value tidak dibangun (pola v3.5 DPD DOUBLE).
            let mut b = String::from("{\"log\":");
            b.push_str(&serde_json::to_string(&out.log).unwrap_or_else(|_| "[]".into()));
            b.push_str(",\"result\":");
            b.push_str(&out.to_json());
            b.push('}');
            Reply::Raw {
                status: 200,
                data: b.into_bytes(),
                content_type: "application/json".to_string(),
                headers: Vec::new(),
            }
        }
        Err(e) => Reply::Json(
            400,
            json!({ "error": e.message, "code": "KksoError", "log": e.log }),
        ),
    }
}

/// POST /api/dpddup/process — mesin native MONITORING ID DPD DOUBLE (v1.78).
pub(super) fn api_dpddup_process(_state: &AppState, body: &[u8]) -> Reply {
    let v: serde_json::Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            return err_reply(&ApiError::bad_request(format!(
                "Parameter dpddup tidak valid: {}",
                e
            )))
        }
    };
    let (text, name) = match crate::dpddup::input_from_value(&v) {
        Ok(t) => t,
        Err(m) => return err_reply(&ApiError::bad_request(m)),
    };
    // v3.6 (Fase 2 batch-3): pohon JSON permintaan di-DROP sebelum mesin
    // jalan — teks file sudah tersalin ke `text`.
    drop(v);
    match crate::dpddup::dd_process(&text, &name) {
        Ok(out) => {
            // v3.5 (Fase 2 batch-2): serialisasi LANGSUNG dari struct —
            // pohon serde_json::Value (terukur ~234 MB @30 ribu baris,
            // beberapa kali lipat keluaran) tidak pernah dibangun; balasan
            // bytes mentah + content-type JSON identik jalur Reply::Json.
            let mut b = String::from("{\"log\":[],\"result\":");
            b.push_str(&out.to_json());
            b.push('}');
            Reply::Raw {
                status: 200,
                data: b.into_bytes(),
                content_type: "application/json".to_string(),
                headers: Vec::new(),
            }
        }
        Err(e) => Reply::Json(400, json!({ "error": e, "code": "DpddupError", "log": [] })),
    }
}

/// POST /api/expdate/process — mesin native EXPDATE (v1.78).
pub(super) fn api_expdate_process(_state: &AppState, body: &[u8]) -> Reply {
    let v: serde_json::Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            return err_reply(&ApiError::bad_request(format!(
                "Parameter expdate tidak valid: {}",
                e
            )))
        }
    };
    let inp = match crate::expdate::input_from_value(&v) {
        Ok(i) => i,
        Err(m) => return err_reply(&ApiError::bad_request(m)),
    };
    // v3.6 (Fase 2 batch-3): pohon JSON permintaan di-DROP sebelum mesin
    // jalan (terukur −37 MB peak @30 ribu baris pada mesin uji).
    drop(v);
    match crate::expdate::exp_run(&inp) {
        Ok(out) => {
            // v3.6 (Fase 2 batch-3): serialisasi LANGSUNG dari struct —
            // pohon Value tidak dibangun (pola v3.5 DPD DOUBLE).
            let mut b = String::from("{\"log\":");
            b.push_str(&serde_json::to_string(&out.log).unwrap_or_else(|_| "[]".into()));
            b.push_str(",\"result\":");
            b.push_str(&out.to_json());
            b.push('}');
            Reply::Raw {
                status: 200,
                data: b.into_bytes(),
                content_type: "application/json".to_string(),
                headers: Vec::new(),
            }
        }
        Err(e) => Reply::Json(
            400,
            json!({ "error": e.message, "code": "ExpdateError", "log": e.log }),
        ),
    }
}

/// POST /api/itb/process — mesin native ITEM TIDAK BERGERAK (v1.90/v2.6).
/// Input: trnh1/trnh2/masterdc ({kind:"csv",text} | {kind:"dbf",b64}) +
/// ketplu (teks CSV struktur plu,ket — v2.6: kolom depo berisi NILAI KET
/// dari ketplu, ket kosong -> "Y", PLU tidak ada -> "N"). Keluaran: log +
/// result {mainCsv, historyCsv, nStuck,
/// infoTgl, stats}. Mesin HANYA ada di host (Rust) — sesuai permintaan
/// pengguna fitur ini ditulis murni Rust, halaman tidak memakai mesin JS.
pub(super) fn api_itb_process(_state: &AppState, body: &[u8]) -> Reply {
    let v: serde_json::Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            return err_reply(&ApiError::bad_request(format!(
                "Parameter item tidak bergerak tidak valid: {}",
                e
            )))
        }
    };
    let inp = match crate::itb::input_from_value(&v) {
        Ok(i) => i,
        Err(m) => return err_reply(&ApiError::bad_request(m)),
    };
    // v3.6 (Fase 2 batch-3): pohon JSON permintaan di-DROP sebelum mesin
    // jalan — isi TRNH/MASTERDC sudah tersalin ke TabSrc input.
    drop(v);
    match crate::itb::itb_run(&inp) {
        Ok(out) => Reply::ok_json(json!({ "log": out.log, "result": out.to_value() })),
        Err(e) => Reply::Json(
            400,
            json!({ "error": e.message, "code": "ItbError", "log": e.log }),
        ),
    }
}

pub(super) fn api_convert_line00(state: &AppState, body: &[u8]) -> Reply {
    #[derive(Deserialize)]
    struct ConvFile {
        name: String,
        text: String,
    }
    #[derive(Deserialize)]
    struct ConvBody {
        minor: ConvFile,
        lpp: ConvFile,
        hrgbeli: ConvFile,
        #[serde(default, rename = "pluline00Text")]
        pluline00_text: Option<String>,
        #[serde(default, rename = "ketpluText")]
        ketplu_text: Option<String>,
        tanggal: String,
        #[serde(default, rename = "folderName")]
        folder_name: String,
    }
    let b: ConvBody = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            return err_reply(&ApiError::bad_request(format!(
                "Parameter convert tidak valid: {}",
                e
            )))
        }
    };

    // folder utama harus ada dan cocok dengan yang dipilih halaman
    let main = match state.resolve_root("main") {
        Ok(p) => p,
        Err(_) => return Reply::ok_json(json!({ "fallback": true })),
    };
    if b.folder_name != folder_display_name(&main) {
        return Reply::ok_json(json!({ "fallback": true }));
    }

    let tanggal = match crate::convert::parse_tanggal(&b.tanggal) {
        Some(t) => t,
        None => {
            return err_reply(&ApiError::bad_request(
                "Tanggal tidak valid (format DD/MM/YYYY)",
            ))
        }
    };

    let inp = crate::convert::Line00Input {
        minor: crate::convert::NamedText {
            name: b.minor.name,
            text: b.minor.text,
        },
        lpp: crate::convert::NamedText {
            name: b.lpp.name,
            text: b.lpp.text,
        },
        hrgbeli: crate::convert::NamedText {
            name: b.hrgbeli.name,
            text: b.hrgbeli.text,
        },
        pluline00_text: b.pluline00_text,
        ketplu_text: b.ketplu_text,
        tanggal,
        base_label: format!("[{}]", b.folder_name),
    };

    let mut out = match crate::convert::process_line00(&inp) {
        Ok(o) => o,
        Err(e) => {
            return Reply::Json(
                400,
                json!({ "error": e.message.clone(), "code": "ConvertError", "log": e.log }),
            )
        }
    };

    // tulis hasil: BOM UTF-8 + isi (isi sudah CRLF) — sama dengan
    // saveOutputs JS (withBom + teks)
    let mut written: Vec<String> = Vec::new();
    let mut failed: Vec<(String, String)> = Vec::new();
    for f in &out.files {
        let disp = format!("{}\\{}", inp.base_label, f.rel_path.replace('/', "\\"));
        let rel = match sanitize_rel_path(&f.rel_path) {
            Ok(r) => r,
            Err(e) => {
                failed.push((f.name.clone(), e.message.clone()));
                out.log.push(format!("   \u{2717} GAGAL simpan {} ({})", disp, e.message));
                continue;
            }
        };
        let full = main.join(&rel);
        if let Some(parent) = full.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                let msg = io_err(e, "menyiapkan folder tujuan").message;
                failed.push((f.name.clone(), msg.clone()));
                out.log.push(format!("   \u{2717} GAGAL simpan {} ({})", disp, msg));
                continue;
            }
        }
        let mut bytes: Vec<u8> = "\u{FEFF}".as_bytes().to_vec();
        bytes.extend_from_slice(f.data.as_bytes());
        match std::fs::write(&full, &bytes) {
            Ok(()) => {
                written.push(disp.clone());
                out.log.push(format!("   \u{2713} Tersimpan: {}", disp));
            }
            Err(e) => {
                let msg = io_err(e, &format!("menulis '{}'", f.rel_path)).message;
                failed.push((f.name.clone(), msg.clone()));
                out.log.push(format!("   \u{2717} GAGAL simpan {} ({})", disp, msg));
            }
        }
    }

    if !failed.is_empty() {
        let daftar: Vec<String> = failed.iter().map(|(n, _)| n.clone()).collect();
        return Reply::Json(
            500,
            json!({
                "error": format!(
                    "{} file gagal disimpan ke folder data: {}. Cek log untuk penyebabnya.",
                    failed.len(),
                    daftar.join(", ")
                ),
                "code": "ConvertError",
                "log": out.log,
            }),
        );
    }

    out.result.saved.written = written;
    Reply::ok_json(json!({
        "ok": true,
        "log": out.log,
        "result": serde_json::to_value(&out.result).unwrap_or(serde_json::Value::Null),
    }))
}

/// POST /api/convert/perubahan — mesin native PERUBAHAN FRAC/KDSB/MINOR (v1.80).
/// Port 1:1 dari api.processPerubahan JS. Membaca prdDD.csv dari folder output
/// utama (mode AUTO YYBLN) atau folder SUMBER pilihan pengguna (mode CUSTOM,
/// v1.89: root "custom<N>" hasil tombol PILIH FOLDER — kunci dikirim halaman
/// sebagai customRootKey; tanpa kunci yang sah balas {"fallback":true} supaya
/// halaman memakai mesin JS-nya), menulis tabel data\*.csv ber-BOM +
/// Perubahan *.csv ber-BOM (History_*.xlsx ZIP STORE sudah ditulis MESIN
/// secara STREAMING saat proses — v2.2, tidak lagi melewati endpoint)
/// langsung ke folder data utama. Bila folder yang dipilih halaman bukan
/// folder utama host (atau belum ada), juga balas {"fallback":true}.
pub(super) fn api_convert_perubahan(state: &AppState, body: &[u8]) -> Reply {
    #[derive(Deserialize)]
    struct PerBody {
        #[serde(rename = "modKey")]
        mod_key: String,
        tanggal: String,
        #[serde(rename = "folderName", default)]
        folder_name: String,
        #[serde(rename = "folderMode", default)]
        folder_mode: String,
        #[serde(rename = "customRoot", default)]
        custom_root: String,
        #[serde(rename = "customRootKey", default)]
        custom_root_key: Option<String>,
        #[serde(rename = "minorText", default)]
        minor_text: Option<String>,
        #[serde(rename = "minorName", default)]
        minor_name: Option<String>,
        #[serde(rename = "sumberDesc", default)]
        sumber_desc: std::collections::BTreeMap<String, String>,
        #[serde(rename = "sumberQty", default)]
        sumber_qty: std::collections::BTreeMap<String, String>,
        #[serde(rename = "sumberLoaded", default)]
        sumber_loaded: bool,
        /// v3.23: fallback desc/qty dibaca HOST SENDIRI dari salinan slot
        /// SUMBER di folder data (SUMBER\MINOR + SUMBER\LPP) — frontend
        /// tidak lagi mengirim map utuh (pemicu crash "close sendiri").
        #[serde(rename = "sumberDariFolder", default)]
        sumber_dari_folder: bool,
    }
    let b: PerBody = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            return err_reply(&ApiError::bad_request(format!(
                "Parameter perubahan tidak valid: {}",
                e
            )))
        }
    };

    // folder utama harus ada dan cocok dengan yang dipilih halaman
    let main = match state.resolve_root("main") {
        Ok(p) => p,
        Err(_) => return Reply::ok_json(json!({ "fallback": true })),
    };
    if b.folder_name != folder_display_name(&main) {
        return Reply::ok_json(json!({ "fallback": true }));
    }
    // v1.89: mode CUSTOM — folder sumber pilihan pengguna (root "custom<N>").
    // Kunci divalidasi formatnya (custom<angka>) lalu di-resolve; kunci tidak
    // sah / tak terdaftar -> fallback ke mesin JS (halaman membaca lewat
    // jembatan fs, akurat sama — bukan error).
    let custom_base: Option<PathBuf> = match b.custom_root_key.as_deref() {
        Some(k) if crate::state::is_custom_root_key(k) => state.resolve_root(k).ok(),
        _ => None,
    };
    if b.folder_mode == "custom" && custom_base.is_none() {
        return Reply::ok_json(json!({ "fallback": true }));
    }
    // folder aplikasi (dipakai mesin hanya pada mode custom pra-v1.89;
    // mode auto membaca main\output\YYBLN dan tidak menyentuh root ini)
    let src_dir = match (b.folder_mode.as_str(), &custom_base) {
        ("custom", Some(p)) => p.clone(),
        _ => state.resolve_root("src").unwrap_or_else(|_| state.app_dir.clone()),
    };

    let tanggal = match crate::convert::parse_tanggal(&b.tanggal) {
        Some(t) => t,
        None => {
            return err_reply(&ApiError::bad_request(
                "Tanggal tidak valid (format DD/MM/YYYY)",
            ))
        }
    };

    // v3.24: sumber dari FOLDER hanya untuk FRAC — satu-satunya modus yang
    // memakai fallback desc/qty (minor/kdsb tidak pernah membacanya; memuat
    // MINOR/LPP utk minor/kdsb = ±115 MB sia-sia di awal proses = pemicu
    // "malah langsung close sendiri" pada v3.23 — diukur alat ukur 300 ribu
    // PLU). Map utuh lawas tetap diterima (kompatibel) bila penanda tidak
    // dikirim.
    let (sumber_desc, sumber_qty) = if b.sumber_dari_folder && b.mod_key == "frac" {
        let (d, q, _catatan) = crate::perubahan::baca_sumber_folder(&main);
        (d, q)
    } else {
        (b.sumber_desc, b.sumber_qty)
    };
    let sumber_loaded = b.sumber_loaded
        || (b.sumber_dari_folder && b.mod_key == "frac" && !sumber_desc.is_empty());

    // v3.24: penanda proses di log HOST (error-log.txt) — bila aplikasi
    // masih mati di tengah proses, log menyisakan titik terakhir yang
    // tercatat (bukti diagnostik utk pemilik).
    state.log_line(
        "info",
        &format!(
            "PERUBAHAN {} MULAI (folder {} mode {})...",
            b.mod_key,
            folder_display_name(&main),
            if b.folder_mode.is_empty() { "auto" } else { b.folder_mode.as_str() }
        ),
    );

    let inp = crate::perubahan::PerubahanInput {
        mod_key: b.mod_key.clone(),
        tanggal,
        main: &main,
        src: &src_dir,
        main_display: folder_display_name(&main).to_string(),
        folder_mode: if b.folder_mode.is_empty() { "auto".to_string() } else { b.folder_mode },
        custom_root: b.custom_root,
        minor_text: b.minor_text,
        minor_name: b.minor_name,
        sumber_desc,
        sumber_qty,
        sumber_loaded,
    };

    let out = match crate::perubahan::run(&inp) {
        Ok(o) => {
            state.log_line(
                "info",
                &format!(
                    "PERUBAHAN {} SELESAI: {} PLU, {} baris perubahan ({} detik).",
                    b.mod_key, o.plu_count, o.final_count, o.total_time
                ),
            );
            o
        }
        Err(e) => {
            state.log_line(
                "warn",
                &format!("PERUBAHAN {} GAGAL: {}", b.mod_key, e.message),
            );
            return Reply::Json(
                400,
                json!({ "error": e.message, "code": "PerubahanError", "log": e.log }),
            )
        }
    };

    // v2.4: SELURUH file hasil (tabel data\*.csv + laporan Perubahan *.csv
    // ber-BOM + History_*.xlsx streaming v2.2) kini ditulis LANGSUNG oleh
    // mesin perubahan saat proses berjalan — endpoint tidak lagi menerima
    // salinan isi CSV utuh di RAM (28-45 MB per salinan pada data 300 ribu
    // PLU = pemicu sisa kehabisan memori / aplikasi close sendiri di PC
    // Windows 4 GB). Cukup catat path file yang tersimpan.
    let written: Vec<String> = vec![
        out.table_path.clone(),
        out.hasil_path.clone(),
        out.history_path.clone(),
    ];

    Reply::ok_json(json!({
        "ok": true,
        "log": out.log,
        "result": crate::perubahan::result_to_value(&out, &written),
    }))
}

