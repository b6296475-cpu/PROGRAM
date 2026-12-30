// v3.13 — LAPISAN PENYIMPANAN HOST (blueprint Fase 3 §3.4 "Database &
// Data Management": "kelola versi skema dan migrasi secara eksplisit;
// setiap migrasi memiliki validasi, backup, dan jalur pemulihan";
// "kegagalan penulisan tidak meninggalkan konfigurasi setengah jadi").
//
// SEMUA tulis file JSON host kini lewat SATU titik ini (repository
// layer) — sebelum ini blok tulis-atomik (tmp + rename) digandakan di
// state.rs / auth.rs / deteksi.rs, dan installed-files.json (manifest
// yang dipakai ROLLBACK mengenali file pemasangan) bahkan ditulis polos.
//
// Versi skema: file milik EKSKLUSIF host (config.json, akun\sesi-sandi.json)
// memuat field "versiSkema". Saat dimuat, versi lama menjalankan MIGRASI
// EKSPLISIT satu langkah demi langkah — tiap langkah tervalidasi, isi
// ASLI dicadangkan dulu ke <file>.pra-migrasi, dan hasil akhir dipastikan
// masih bisa di-parse sebelum file diganti secara atomik. Gagal di titik
// mana pun → file asli dibiarkan UTUH (jalur pemulihan: pulihkan dari
// cadangan pra-migrasi; aplikasi tetap hidup memakai isi asli).
//
// Migrasi nyata pertama (config v0→v1): token bot Telegram polos →
// DPAPI saat istirahat SEKARANG, tidak lagi menunggu simpan berikutnya
// (v3.00 hanya melindungi saat save_config; config lama yang tidak
// pernah disimpan ulang tetap polos — jendela itu kini tertutup).
//
// File YANG TIDAK dicap versi: akun\pengguna.json (ditulis pula oleh
// frontend — cap akan hilang saat frontend menulis; toleran dibaca),
// deteksi.json (punya versi_teks versi_aplikasi sendiri), manifest
// pemasangan & cadangan harian (sekali-tulis, tanpa evolusi skema).

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Skema config.json (host-eksklusif).
pub const SKEMA_CONFIG: u32 = 1;
/// Skema akun\sesi-sandi.json (host-eksklusif).
pub const SKEMA_SANDI: u32 = 1;

const NAMA_VERSI: &str = "versiSkema";
const AKHIRAN_CADANGAN: &str = "pra-migrasi";

/// Catatan migrasi untuk log aplikasi (level + pesan).
#[derive(Debug)]
pub struct Catatan {
    pub level: &'static str,
    pub pesan: String,
}

impl Catatan {
    pub fn info(pesan: String) -> Self {
        Catatan { level: "info", pesan }
    }
    pub fn warn(pesan: String) -> Self {
        Catatan { level: "warn", pesan }
    }
}

/// Jalur file sementara untuk tulis atomik: <file>.tmp
fn jalur_tmp(jalur: &Path) -> PathBuf {
    PathBuf::from(format!("{}.tmp", jalur.display()))
}

/// Jalur cadangan pra-migrasi: <file>.pra-migrasi
fn jalur_cadangan(jalur: &Path) -> PathBuf {
    PathBuf::from(format!("{}.{}", jalur.display(), AKHIRAN_CADANGAN))
}

/// Tulis byte SECARA ATOMIK: folder dibuat, tulis <file>.tmp lalu rename.
/// Kegagalan di tengah tidak pernah meninggalkan file setengah jadi —
/// file lama tetap utuh sampai rename sukses. Satu-satunya jalur tulis
/// file JSON host.
pub fn tulis_bytes(jalur: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(induk) = jalur.parent() {
        let _ = std::fs::create_dir_all(induk);
    }
    let tmp = jalur_tmp(jalur);
    if let Err(e) = std::fs::write(&tmp, data) {
        return Err(format!("menulis {}: {}", jalur.display(), e));
    }
    match std::fs::rename(&tmp, jalur) {
        Ok(_) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(format!("memasang {}: {}", jalur.display(), e))
        }
    }
}

/// Baca file JSON → T (None bila hilang/rusak — pemanggil memakai bawaan).
pub fn baca_json<T: DeserializeOwned>(jalur: &Path) -> Option<T> {
    std::fs::read_to_string(jalur)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

/// Tulis nilai sebagai JSON rapat-pretty SECARA ATOMIK.
pub fn tulis_json<T: Serialize + ?Sized>(jalur: &Path, v: &T) -> Result<(), String> {
    let teks = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    tulis_bytes(jalur, teks.as_bytes())
}

/// Tulis objek skema: sisipkan "versiSkema" lalu tulis atomik.
/// Nilai bukan objek ditolak (skema host selalu objek).
pub fn tulis_json_versi(jalur: &Path, v: serde_json::Value, versi: u32) -> Result<(), String> {
    let mut o = v;
    if !o.is_object() {
        return Err(format!(
            "skema {} harus objek JSON, bukan {}",
            jalur.display(),
            nama_jenis(&o)
        ));
    }
    if let serde_json::Value::Object(ref mut m) = o {
        m.insert(NAMA_VERSI.into(), serde_json::json!(versi));
    }
    tulis_json(jalur, &o)
}

fn nama_jenis(v: &serde_json::Value) -> &'static str {
    match v {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "bool",
        serde_json::Value::Number(_) => "angka",
        serde_json::Value::String(_) => "string",
        serde_json::Value::Array(_) => "array",
        serde_json::Value::Object(_) => "objek",
    }
}

/// Satu langkah migrasi skema: mutasi Value.
/// Ok(true) = data berubah; Ok(false) = tidak ada yang perlu diubah;
/// Err = VALIDASI GAGAL → seluruh migrasi dibatalkan, file asli
/// dibiarkan apa adanya.
pub type LangkahMigrasi = fn(&mut serde_json::Value) -> Result<bool, String>;

/// Muat file skema host dengan MIGRASI EKSPLISKIT:
///   1. baca Value; versi = field versiSkema (tiada = 0);
///   2. versi > terkini → catat (file dari aplikasi lebih baru), baca apa adanya;
///   3. versi < terkini → cadangkan ASLI ke <file>.pra-migrasi, jalankan
///      langkah berurutan, pastikan hasil masih bisa di-parse T
///      (VALIDASI SKEMA), lalu tulis ulang atomik dengan versi terkini;
///   4. gagal langkah / gagal validasi / gagal tulis → FILE ASLI UTUH,
///      T dikembalikan dari isi ASLI, catatan warn menjelaskan
///      cara pemulihannya.
/// None hanya bila file hilang/bukan JSON/bukan objek (pemanggil → bawaan).
pub fn muat_skema<T: DeserializeOwned>(
    jalur: &Path,
    nama: &str,
    versi_terkini: u32,
    langkah: &[LangkahMigrasi],
    catatan: &mut Vec<Catatan>,
) -> Option<T> {
    let teks = std::fs::read_to_string(jalur).ok()?;
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&teks) else {
        catatan.push(Catatan::warn(format!(
            "{} tidak terbaca sebagai JSON — memakai nilai bawaan",
            nama
        )));
        return None;
    };
    if !v.is_object() {
        catatan.push(Catatan::warn(format!(
            "{} bukan objek JSON — memakai nilai bawaan",
            nama
        )));
        return None;
    }
    let versi = v.get(NAMA_VERSI).and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    if versi > versi_terkini {
        catatan.push(Catatan::warn(format!(
            "SKEMA {}: versiSkema {} > terkini {} — file dari aplikasi LEBIH BARU; bidang asing diabaikan",
            nama, versi, versi_terkini
        )));
    } else if versi < versi_terkini {
        let cadangan = jalur_cadangan(jalur);
        // cadangan ASLI dibuat SEBELUM apa pun disentuh (jalur pemulihan)
        let _ = std::fs::write(&cadangan, &teks);
        let mut gagal: Option<String> = None;
        for (i, langkah_fn) in langkah.iter().enumerate() {
            let ke = (i + 1) as u32;
            if versi >= ke {
                continue; // sudah lebih baru dari langkah ini
            }
            match langkah_fn(&mut v) {
                Ok(_) => {}
                Err(e) => {
                    gagal = Some(format!("migrasi v{}->v{} GAGAL validasi ({})", ke - 1, ke, e));
                    break;
                }
            }
        }
        match gagal {
            Some(g) => {
                catatan.push(Catatan::warn(format!(
                    "SKEMA {}: {} — file asli dibiarkan UTUH; pulihkan dari {} bila perlu",
                    nama,
                    g,
                    cadangan.display()
                )));
                // asli dipakai apa adanya (aplikasi tetap hidup)
                return serde_json::from_str(&teks).ok();
            }
            None => {
                if let serde_json::Value::Object(ref mut m) = v {
                    m.insert(NAMA_VERSI.into(), serde_json::json!(versi_terkini));
                }
                match serde_json::from_value::<T>(v.clone()) {
                    Ok(_) => match tulis_json(jalur, &v) {
                        Ok(_) => catatan.push(Catatan::info(format!(
                            "SKEMA {}: v{} -> v{} — migrasi tervalidasi, file diperbarui; cadangan asli: {}",
                            nama, versi, versi_terkini, cadangan.display()
                        ))),
                        Err(e) => catatan.push(Catatan::warn(format!(
                            "SKEMA {}: migrasi sah tetapi GAGAL ditulis ({}) — file asli dibiarkan utuh",
                            nama, e
                        ))),
                    },
                    Err(e) => catatan.push(Catatan::warn(format!(
                        "SKEMA {}: hasil migrasi TIDAK LOLOS validasi skema ({}) — file asli dibiarkan utuh; pulihkan dari {} bila perlu",
                        nama, e, cadangan.display()
                    ))),
                }
            }
        }
    }
    serde_json::from_value::<T>(v).ok()
}

/// Langkah config v0→v1: token bot Telegram POLAS → terproteksi DPAPI
/// saat istirahat SEKARANG (menutup jendela v3.00 yang menunggu simpan
/// berikutnya). Validasi: buka(proteksi(x)) == x (putar penuh).
fn config_v1_token_dpapi(v: &mut serde_json::Value) -> Result<bool, String> {
    let tok = v
        .get("otp_bot_token")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if tok.is_empty() || tok.starts_with("dpapi:") {
        return Ok(false); // kosong / sudah terproteksi — tidak ada yang diubah
    }
    let baru = crate::rahasia::proteksi(&tok);
    match crate::rahasia::buka(&baru) {
        Some(b) if b == tok => {
            if let serde_json::Value::Object(ref mut m) = v {
                m.insert("otp_bot_token".into(), serde_json::json!(baru));
            }
            Ok(true)
        }
        _ => Err("uji putar DPAPI token bot gagal (buka != asli)".into()),
    }
}

/// Muat config.json — SATU-SATUNYA jalur baca config host.
/// (Token tetap polos di memori: pemanggil membukanya lewat
/// rahasia::buka seperti sebelumnya — di FILE nilai terproteksi.)
pub fn muat_config(jalur: &Path, catatan: &mut Vec<Catatan>) -> crate::state::StoredConfig {
    muat_skema::<crate::state::StoredConfig>(
        jalur,
        "config.json",
        SKEMA_CONFIG,
        &[config_v1_token_dpapi],
        catatan,
    )
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dir_uji(nama: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bli-store-{}-{}", nama, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Tulis atomik: folder dibuat, isi terganti, tanpa sisa .tmp.
    #[test]
    fn test_tulis_bytes_atomik() {
        let d = dir_uji("atomik");
        let p = d.join("dalam").join("lagi").join("coba.json");
        tulis_bytes(&p, b"satu").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"satu");
        tulis_bytes(&p, b"dua-isi-baru").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"dua-isi-baru");
        // tidak ada sisa file sementara
        let sisa: Vec<_> = std::fs::read_dir(p.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(sisa.is_empty(), "ada sisa .tmp: {:?}", sisa);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Migrasi sintetis v0→v1: langkah menambah bidang, file dicap
    /// versi, cadangan pra-migrasi = isi asli, T terparse dari hasil.
    #[test]
    fn test_migrasi_sukses() {
        let d = dir_uji("migrasi");
        let p = d.join("skema.json");
        let asli = json!({ "a": 1 }).to_string();
        std::fs::write(&p, &asli).unwrap();
        let langkah: &[LangkahMigrasi] = &[|v: &mut serde_json::Value| {
            v["b"] = json!(2);
            Ok(true)
        }];
        // NOTE: daftar langkah pakai pointer fn — beri bentuk slice const
        let mut catatan = Vec::new();
        #[derive(serde::Deserialize, Debug)]
        #[allow(dead_code)]
        struct T {
            a: i64,
            #[serde(default)]
            b: i64,
        }
        let t: Option<T> = muat_skema(&p, "skema.json", 1, langkah, &mut catatan);
        assert!(t.is_some(), "harus terparse: {:?}", catatan);
        // file kini bercap versi + bidang baru
        let isi: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(isi["versiSkema"], json!(1));
        assert_eq!(isi["b"], json!(2));
        assert_eq!(isi["a"], json!(1), "bidang asli lestari");
        // cadangan pra-migrasi = isi ASLI
        assert_eq!(
            std::fs::read_to_string(jalur_cadangan(&p)).unwrap(),
            asli,
            "cadangan harus isi asli"
        );
        assert!(catatan.iter().any(|c| c.level == "info" && c.pesan.contains("v0 -> v1")));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Gagal validasi langkah → file asli UTUH + T dari isi asli + warn.
    #[test]
    fn test_migrasi_gagal_asli_utuh() {
        let d = dir_uji("gagal");
        let p = d.join("skema.json");
        let asli = json!({ "a": 7 }).to_string();
        std::fs::write(&p, &asli).unwrap();
        let langkah: &[LangkahMigrasi] = &[|_v: &mut serde_json::Value| Err("sengaja gagal".into())];
        let mut catatan = Vec::new();
        #[derive(serde::Deserialize, Debug)]
        #[allow(dead_code)]
        struct T {
            a: i64,
        }
        let t: Option<T> = muat_skema(&p, "skema.json", 1, langkah, &mut catatan);
        assert_eq!(t.map(|x| x.a), Some(7), "T tetap dari isi ASLI");
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            asli,
            "file asli harus utuh"
        );
        assert!(catatan.iter().any(|c| c.level == "warn" && c.pesan.contains("UTUH")));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Versi sudah terkini → TIDAK ada tulis ulang / cadangan baru.
    #[test]
    fn test_migrasi_sudah_terkini() {
        let d = dir_uji("terkini");
        let p = d.join("skema.json");
        let isi = json!({ "versiSkema": 1, "a": 3 }).to_string();
        std::fs::write(&p, &isi).unwrap();
        let langkah: &[LangkahMigrasi] = &[|_v: &mut serde_json::Value| {
            panic!("langkah tidak boleh dipanggil bila versi terkini")
        }];
        let mut catatan = Vec::new();
        #[derive(serde::Deserialize, Debug)]
        #[allow(dead_code)]
        struct T {
            a: i64,
        }
        let t: Option<T> = muat_skema(&p, "skema.json", 1, langkah, &mut catatan);
        assert_eq!(t.map(|x| x.a), Some(3));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), isi, "file tak boleh berubah");
        assert!(!jalur_cadangan(&p).exists(), "tanpa migrasi tak ada cadangan");
        assert!(catatan.is_empty(), "tanpa catatan: {:?}", catatan);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Migrasi nyata config v0→v1: token polos terproteksi + lolos uji
    /// putar; token kosong / sudah dpapi tidak disentuh (tanpa proteksi
    /// ganda).
    #[test]
    fn test_config_v1_token() {
        let mut v = json!({});
        assert_eq!(config_v1_token_dpapi(&mut v), Ok(false), "token kosong: tanpa ubah");
        let mut v = json!({ "otp_bot_token": "dpapi:abcd" });
        assert_eq!(config_v1_token_dpapi(&mut v), Ok(false), "sudah dpapi: tanpa proteksi ganda");
        let mut v = json!({ "otp_bot_token": "111:UjiPolos" });
        assert_eq!(config_v1_token_dpapi(&mut v), Ok(true));
        let hasil = v["otp_bot_token"].as_str().unwrap();
        assert_eq!(
            crate::rahasia::buka(hasil).as_deref(),
            Some("111:UjiPolos"),
            "uji putar: token tetap bisa dibuka ke nilai asli"
        );
    }

    /// muat_config ujung-ke-ujung pada file lawas: token terproteksi di
    /// file + bercap versi + cadangan; versi baru tak migrasi ulang.
    #[test]
    fn test_muat_config_lawas() {
        let d = dir_uji("config");
        let p = d.join("config.json");
        std::fs::write(
            &p,
            json!({ "folder": "C:\\DATA", "otp_bot_token": "222:Rahasia" }).to_string(),
        )
        .unwrap();
        let mut catatan = Vec::new();
        let cfg = muat_config(&p, &mut catatan);
        assert_eq!(cfg.folder, "C:\\DATA");
        assert!(cfg.otp_bot_token.starts_with("dpapi:") || cfg.otp_bot_token == "222:Rahasia",
            "di Linux proteksi identitas (tetap polos), di Windows dpapi — keduanya sah");
        assert_eq!(
            crate::rahasia::buka(&cfg.otp_bot_token).as_deref(),
            Some("222:Rahasia")
        );
        // file bercap versi + cadangan asli ada
        let isi: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(isi["versiSkema"], json!(SKEMA_CONFIG));
        assert!(jalur_cadangan(&p).exists(), "cadangan pra-migrasi harus ada");
        assert!(catatan.iter().any(|c| c.pesan.contains("v0 -> v1")));
        // muat KEDUA (versi terkini): tanpa migrasi baru, cadangan tak terganti
        let isi_sebelum = std::fs::read_to_string(&p).unwrap();
        let cadangan_sebelum = std::fs::read_to_string(jalur_cadangan(&p)).unwrap();
        let mut catatan2 = Vec::new();
        let _ = muat_config(&p, &mut catatan2);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), isi_sebelum, "tak ditulis ulang");
        assert_eq!(
            std::fs::read_to_string(jalur_cadangan(&p)).unwrap(),
            cadangan_sebelum,
            "cadangan tak terganti"
        );
        assert!(catatan2.is_empty(), "tanpa catatan kedua: {:?}", catatan2);
        let _ = std::fs::remove_dir_all(&d);
    }
}
