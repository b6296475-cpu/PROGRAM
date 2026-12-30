// v3.14 (blueprint Fase 3 batch-2 — modularisasi api.rs): endpoint DETEKSI ALAT PENDUKUNG (deteksi/*).
// Dipindah APA ADANYA dari src/api/mod.rs — tanpa perubahan perilaku
// (fungsi jadi pub(super) agar router mod.rs dapat memanggil; dijaga
// uji regresi penuh 29 suite).
use super::*;

/// v1.86/v1.87: POST /api/deteksi/status {paksa?} — status APLIKASI
/// PENDUKUNG yang dibutuhkan program. v1.87: daftar disesuaikan dengan
/// yang DIPAKAI repo (WebView2 Runtime WAJIB, Rust/cargo, Git — Node.js
/// dihapus: repo tidak memakainya). v1.88: + Visual C++ Redistributable
/// (x64) — penyedia VCRUNTIME140.dll (laporan pengguna: galat sistem
/// "VCRUNTIME140.dll was not found" di PC tanpa pendukung; sejak v1.88
/// exe CRT-statis sehingga item ini opsional). Deteksi hanya berjalan SEKALI per
/// versi aplikasi; hasilnya TERSIMPAN di komputer (deteksi.json di
/// sebelah config.json). paksa=true memeriksa ulang (tombol CEK ULANG).
/// v1.87 BARU: bila deteksi BARU menemukan alat yang belum terpasang,
/// host OTOMATIS MENYALAKAN PEMASANGAN OTOMATIS di thread latar (hanya
/// Windows — lihat deteksi::mulai_pemasangan_otomatis); frontend memantau
/// lewat field `memasang`.
/// v1.99: (a) pemasangan otomatis kini dinyalakan SETIAP pembacaan
/// status untuk alat yang kurang (dulu hanya saat deteksi baru — akar
/// masalah "install paksa tidak mau menginstal otomatis"); (b) respons
/// memuat `kurangBaru` — id alat yang KURANG dan belum pernah
/// dilaporkan; HANYA ini yang membuat spanduk tampil (riwayat
/// dilaporkan tersimpan di deteksi.json dan DIBAWA LINTAS PEMBARUAN
/// APLIKASI — notifikasi tidak muncul terus setiap update lagi;
/// frontend menandai lewat /api/deteksi/ack).
/// Balasan: {ok, lengkap, baru, versiApp, waktu,
/// alat:[{id,nama,ada,versi,wajib,keterangan}], kurangBaru:[id],
/// pasangOtomatis, memasang:{id:{status,pesan,waktu}}}.
pub(super) fn api_deteksi_status(state: &std::sync::Arc<AppState>, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct DeteksiBody {
        #[serde(default)]
        paksa: bool,
    }
    let b: DeteksiBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let (hasil, baru, kurang_baru) = crate::deteksi::cek(state, b.paksa);
    // v1.99: pemasangan otomatis dinyalakan SETIAP KALI status dibaca
    // (dulu hanya saat deteksi BARU — itulah sebabnya alat yang kurang
    // tidak pernah dipasang otomatis lagi setelah hasil tersimpan).
    // Jeda backoff setelah gagal dijaga di dalam mulai_pemasangan_otomatis
    // (di luar Windows / keran darurat BLI_DETEKSI_PASANG_OFF: senyap).
    crate::deteksi::mulai_pemasangan_otomatis(state, &hasil);
    let ok = hasil.semua_wajib_ada();
    let lengkap = hasil.semua_ada();
    let sedang_pasang = {
        let p = state.pasang.lock().unwrap();
        !p.is_empty()
    };
    state.log_line(
        "info",
        &format!(
            "Deteksi aplikasi pendukung ({}): {} alat (WebView2 wajib; VC++ Redist, Rust, Git opsional), wajib lengkap: {}, semua lengkap: {}{}{}",
            if baru { "baru saja dijalankan" } else { "dari simpanan komputer" },
            hasil.alat.len(),
            ok,
            lengkap,
            if !kurang_baru.is_empty() {
                format!(" — alat KURANG belum pernah dilaporkan: {:?} (notif tampil sekali)", kurang_baru)
            } else {
                String::new()
            },
            if sedang_pasang { " — pemasangan otomatis sedang berjalan" } else { "" }
        ),
    );
    let alat: Vec<serde_json::Value> = hasil
        .alat
        .iter()
        .map(|a| {
            json!({
                "id": a.id, "nama": a.nama, "ada": a.ada, "versi": a.versi,
                "wajib": a.wajib, "keterangan": a.keterangan
            })
        })
        .collect();
    let memasang: serde_json::Map<String, serde_json::Value> = {
        let p = state.pasang.lock().unwrap();
        p.iter()
            .map(|(id, info)| {
                (
                    id.clone(),
                    json!({
                        "status": info.status,
                        "pesan": info.pesan,
                        "waktu": info.waktu
                    }),
                )
            })
            .collect()
    };
    Reply::ok_json(json!({
        "ok": ok,
        "lengkap": lengkap,
        "baru": baru,
        "versiApp": hasil.versi_app,
        "waktu": hasil.waktu,
        "alat": alat,
        "kurangBaru": kurang_baru,
        "pasangOtomatis": crate::deteksi::pasang_diwindows()
            && crate::deteksi::pasang_otomatis_aktif(),
        "memasang": serde_json::Value::Object(memasang),
    }))
}

/// v1.99: POST /api/deteksi/ack {ids:[...]} — tandai alat yang kurang
/// SUDAH DILAPORKAN ke pengguna (frontend memanggil ini tepat setelah
/// spanduk notifikasi tampil). Tersimpan ke deteksi.json (bertahan
/// lintas pembaruan aplikasi) — spanduk tidak muncul lagi untuk alat
/// yang sama sampai ada alat BARU yang kurang / alat terpasang lalu
/// hilang lagi. Id tak dikenal diam-diam diabaikan.
pub(super) fn api_deteksi_ack(state: &std::sync::Arc<AppState>, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct AckBody {
        #[serde(default)]
        ids: Vec<String>,
    }
    let b: AckBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let bersih: Vec<String> = b
        .ids
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let jumlah = bersih.len();
    crate::deteksi::tandai_dilaporkan(state, &bersih);
    state.log_line(
        "info",
        &format!("Notifikasi deteksi ditandai sudah dibaca: {} id", jumlah),
    );
    Reply::ok_json(json!({ "ok": true, "jumlah": jumlah }))
}

/// v1.87: POST /api/deteksi/pasang {id} — nyalakan ULANG pemasangan
/// otomatis satu alat (tombol COBA PASANG LAGI pada notifikasi deteksi
/// bila pemasangan otomatis pertama gagal). Di luar Windows ditolak
/// dengan pesan jelas (pemasangan otomatis hanya didukung di Windows).
pub(super) fn api_deteksi_pasang(state: &std::sync::Arc<AppState>, body: &[u8]) -> Reply {
    #[derive(Deserialize, Default)]
    struct PasangBody {
        #[serde(default)]
        id: String,
    }
    let b: PasangBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let id = b.id.trim().to_string();
    if !matches!(id.as_str(), "webview2" | "vcredist" | "rust" | "git") {
        return err_reply(&ApiError::bad_request(format!(
            "Alat '{}' tidak dikenal — gunakan webview2 / vcredist / rust / git.",
            id
        )));
    }
    if !crate::deteksi::pasang_diwindows() {
        return err_reply(&ApiError {
            status: 400,
            code: "PasangWindowsSaja",
            message: "Pemasangan otomatis hanya didukung di Windows \u{2014} di sistem \
                     ini pasang manual (WebView2: developer.microsoft.com; Visual \
                     C++: aka.ms/vs/17/release/vc_redist.x64.exe; Rust: rustup.rs; \
                     Git: git-scm.com)."
                .into(),
        });
    }
    if !crate::deteksi::pasang_otomatis_aktif() {
        return err_reply(&ApiError::bad_request(
            "Pemasangan otomatis dimatikan lewat BLI_DETEKSI_PASANG_OFF \u{2014} pasang manual bila diperlukan.",
        ));
    }
    let mulai = crate::deteksi::mulai_pemasangan_alat(state, &id, true);
    Reply::ok_json(json!({
        "ok": true,
        "mulai": mulai,
        "pesan": if mulai {
            format!(
                "Pemasangan {} dinyalakan \u{2014} penginstal resmi dibuka TERLIHAT; \
                 bila jendela persetujuan Administrator (UAC) muncul, klik YA, lalu \
                 ikuti jendela penginstalnya sampai selesai.",
                crate::deteksi::nama_alat(&id)
            )
        } else {
            format!("{} sudah dipasang / sedang dipasang \u{2014} tidak diulang.", crate::deteksi::nama_alat(&id))
        },
    }))
}

