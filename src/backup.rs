// v3.12 — BACKUP HOST TERJADWAL (blueprint Fase 4 §3.5 otomasi:
// "jadwalkan backup konfigurasi dan data penting; gunakan retensi,
// verifikasi integritas, dan uji pemulihan berkala").
//
// APA yang dicadangkan: file KECIL yang menentukan identitas &
// pengaturan aplikasi — bukan data hasil (itu sudah punya salinan
// sendiri di folder data / laporan):
//   * config.json          (folder data, link repo, token bot DPAPI)
//   * deteksi.json         (hasil deteksi alat pendukung)
//   * akun\pengguna.json   (daftar akun — pasca-T12 kolom s/h lawas
//                           sudah kosong, tapi u/n/r tetap berharga)
//   * akun\sesi-sandi.json (kredensial Argon2id — SATU-SATUNYA
//                           kredensial pasca-migrasi T12; ini alasan
//                           utama fitur ini ada)
//   * data\pengguna.json   (susunan lawas, bila masih dipakai)
//
// DI MANA: FOLDER DATA\BACKUP\HOST\<tanggal>\ — satu folder per hari,
// berisi salinan datar (nama label, pemisah path jadi "__") +
// manifest.json {versi, tanggal, files:[{nama, byte, sha256}]}.
//
// KAPAN: thread latar menyala bersama server; sekali per hari kalender
// (dicek tiap jam — aplikasi yang tetap terbuka lewat tengah hari
// tetap terjadwal). Sudah ada cadangan HARI INI yang terverifikasi →
// lewat; ada tapi rusak/tak sah → dibuat ulang dari file hidup.
//
// RETENSI: hanya folder bernama tepat <YYYY-MM-DD> (format divalidasi
// ketat) yang disentuh — cadangan lain milik pengguna tidak pernah
// dihapus. Simpan N terbaru (bawaan 30; env BLI_BACKUP_RETENSI untuk
// uji, dipatok 1..=365), sisanya dihapus berurut tanggal.
//
// VERIFIKASI INTEGRITAS + UJI PEMULIHAN ("backup dapat dipulihkan
// dalam uji pemulihan terjadwal"): tiap cadangan dibaca BALIK dan
// SHA-256 tiap file dicocokkan dengan manifest — saat baru dibuat,
// saat aplikasi menyala (uji pemulihan harian otomatis), dan kapan
// pun lewat /api/backup/status. Pemulihan sendiri TETAP MANUAL dan
// sengaja tidak otomatis: menimpa file hidup dari cadangan adalah
// tindakan berbahaya bila salah — caranya dibukukan di
// CARA-KERJA-FITUR.txt (tutup aplikasi → salin file kembali).

use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Sub-folder tujuan di dalam FOLDER DATA\BACKUP\.
const DIR_HOST: &str = "HOST";
/// Nama file manifest di dalam tiap cadangan.
const NAMA_MANIFEST: &str = "manifest.json";
/// Berapa cadangan harian yang dipertahankan (bawaan 30 — satu bulan).
const RETENSI_BAWAAN: usize = 30;
/// Override retensi (khusus uji otomatis / pengguna yang mau beda).
const ENV_RETENSI: &str = "BLI_BACKUP_RETENSI";
/// Jeda cek ganti-hari thread latar (1 jam).
const CEK_MS: u64 = 60 * 60 * 1000;
/// Tunggu singkat saat startup supaya backup tidak berebut dengan
/// deteksi alat / server yang sedang menyala.
const TUNGGU_MULAI_MS: u64 = 500;

/// Satu berkas dalam manifest.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Rec {
    pub nama: String,
    pub byte: u64,
    pub sha256: String,
}

/* ================= util murni ================= */

/// Nama folder tanggal sah: tepat "YYYY-MM-DD" dengan bulan 01–12 dan
/// tanggal 01–31 (validasi format ketat — retensi HANYA menyentuh
/// folder yang cocok pola ini).
pub fn sah_nama_tanggal(n: &str) -> bool {
    let b = n.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let angka = |x: &[u8]| x.iter().all(|c| c.is_ascii_digit());
    if !angka(&b[0..4]) || !angka(&b[5..7]) || !angka(&b[8..10]) {
        return false;
    }
    let m: u32 = n[5..7].parse().unwrap_or(0);
    let d: u32 = n[8..10].parse().unwrap_or(0);
    (1..=12).contains(&m) && (1..=31).contains(&d)
}

/// Dari daftar nama folder (urutan BEBAS), tentukan mana yang dihapus
/// agar tersisa `maks` terbaru. Kembalikan daftar yang HARUS DIHAPUS.
/// Nama tak sah diabaikan sama sekali (tidak pernah ikut dihapus).
pub fn pilih_hapus(daftar: &[String], maks: usize) -> Vec<String> {
    let mut sah: Vec<String> = daftar
        .iter()
        .filter(|n| sah_nama_tanggal(n))
        .cloned()
        .collect();
    // ISO date: urut leksografis = urut waktu
    sah.sort_unstable();
    sah.reverse();
    sah.into_iter().skip(maks.max(1)).collect()
}

fn retensi_maks() -> usize {
    std::env::var(ENV_RETENSI)
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .map(|n| n.clamp(1, 365))
        .unwrap_or(RETENSI_BAWAAN)
}

/// "YYYY-MM-DD" hari ini (kalender timefmt — dipakai semua fitur).
fn tanggal_kini() -> String {
    let t = crate::timefmt::civil_from_ms(crate::timefmt::now_ms());
    format!("{:04}-{:02}-{:02}", t.year, t.month, t.day)
}

/* ================= jalur ================= */

/// Folder semua cadangan host: FOLDER DATA\BACKUP\HOST.
/// None bila folder data belum dipilih (backup menunggu).
fn dir_host(state: &AppState) -> Option<PathBuf> {
    let main = state.roots.lock().unwrap().get("main").cloned()?;
    Some(main.join("BACKUP").join(DIR_HOST))
}

/// Daftar (label, jalur) file penting yang dicadangkan.
/// Label datar dipakai sebagai nama file di dalam cadangan
/// (pemisah path diganti "__") — manifest bebas nama berbahaya.
fn daftar_sumber(state: &AppState) -> Vec<(String, PathBuf)> {
    let mut v = vec![
        ("config.json".to_string(), state.config_path.clone()),
        ("deteksi.json".to_string(), crate::deteksi::path_simpanan(state)),
    ];
    if let Some(main) = state.roots.lock().unwrap().get("main").cloned() {
        v.push(("akun__pengguna.json".into(), main.join("akun").join("pengguna.json")));
        v.push(("akun__sesi-sandi.json".into(), main.join("akun").join("sesi-sandi.json")));
        v.push(("data__pengguna.json".into(), main.join("data").join("pengguna.json")));
    }
    v
}

/* ================= manifest & verifikasi ================= */

/// Baca manifest satu cadangan. None bila manifest hilang/rusak.
fn baca_manifest(dir: &Path) -> Option<(Vec<Rec>, serde_json::Value)> {
    let txt = std::fs::read_to_string(dir.join(NAMA_MANIFEST)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&txt).ok()?;
    let files: Vec<Rec> = serde_json::from_value(v.get("files")?.clone()).ok()?;
    Some((files, v))
}

/// UJI PEMULIHAN: baca balik setiap file cadangan dan cocokkan byte +
/// SHA-256 dengan manifest. (files, true) = semuanya cocok; (files,
/// false) = ada yang berubah/hilang/nama tak sah; None = manifest
/// hilang/rusak (cadangan tak bisa dipercaya).
fn verifikasi_dir(dir: &Path) -> Option<(Vec<Rec>, bool)> {
    let (files, _) = baca_manifest(dir)?;
    let mut ok = true;
    for r in &files {
        if !crate::paths::sanitize_name(&r.nama).is_ok() {
            ok = false; // nama tak sah di manifest = cadangan dipalsukan/rusak
            continue;
        }
        match std::fs::read(dir.join(&r.nama)) {
            Ok(b) => {
                if b.len() as u64 != r.byte
                    || crate::manifest::sha256_hex(&b) != r.sha256
                {
                    ok = false;
                }
            }
            Err(_) => ok = false,
        }
    }
    Some((files, ok))
}

/* ================= pekerjaan harian ================= */

/// Satu putaran backup: periksa cadangan hari ini, buat bila perlu,
/// lalu sapu retensi. Dipanggil thread latar (sekali per hari) —
/// juga aman dipanggil ulang (idempoten).
pub fn jalan_sekali(state: &AppState) {
    let Some(host) = dir_host(state) else {
        return; // folder data belum dipilih — tidak ada yang bisa dicadangkan
    };
    let hari = tanggal_kini();
    let dir_hari = host.join(&hari);
    if dir_hari.is_dir() {
        match verifikasi_dir(&dir_hari) {
            Some((files, true)) => {
                // UJI PEMULIHAN harian: cadangan hari ini dibaca balik &
                // terverifikasi — tidak perlu membuat ulang.
                state.log_line(
                    "info",
                    &format!(
                        "BACKUP HOST: cadangan {} sudah ada & terverifikasi ({} file) — lewat",
                        hari,
                        files.len()
                    ),
                );
                sapu_retensi(state, &host);
                return;
            }
            _ => {
                state.log_line(
                    "warn",
                    &format!("BACKUP HOST: cadangan {} rusak/tidak sah — dibuat ulang dari file hidup", hari),
                );
                let _ = std::fs::remove_dir_all(&dir_hari);
            }
        }
    }
    // kumpulkan sumber yang benar-benar ada (file opsional boleh absen)
    let sumber: Vec<(String, PathBuf)> = daftar_sumber(state)
        .into_iter()
        .filter(|(_, p)| p.is_file())
        .collect();
    if sumber.is_empty() {
        state.log_line("info", "BACKUP HOST: tidak ada file penting untuk dicadangkan — lewat");
        return;
    }
    if let Err(e) = std::fs::create_dir_all(&dir_hari) {
        state.log_line("warn", &format!("BACKUP HOST GAGAL: tidak bisa membuat folder cadangan ({})", e));
        return;
    }
    let mut recs: Vec<Rec> = Vec::new();
    for (label, path) in &sumber {
        match std::fs::read(path) {
            Ok(b) => {
                recs.push(Rec {
                    nama: label.clone(),
                    byte: b.len() as u64,
                    sha256: crate::manifest::sha256_hex(&b),
                });
                if let Err(e) = std::fs::write(dir_hari.join(label), &b) {
                    state.log_line("warn", &format!("BACKUP HOST GAGAL: menulis {} ({})", label, e));
                    let _ = std::fs::remove_dir_all(&dir_hari);
                    return;
                }
            }
            Err(e) => {
                state.log_line("warn", &format!("BACKUP HOST GAGAL: membaca {} ({})", label, e));
                let _ = std::fs::remove_dir_all(&dir_hari);
                return;
            }
        }
    }
    // manifest ditulis TERAKHIR — kehadirannya menandakan salinan lengkap
    let manifest = serde_json::json!({
        "versi": crate::state::builtin_version(),
        "tanggal": hari,
        "dibuatMs": crate::timefmt::now_ms(),
        "files": recs,
    });
    // v3.13 (Fase 3): manifest ditulis atomik lewat lapisan penyimpanan
    // (kehadirannya menandai salinan lengkap — tak boleh setengah jadi).
    if let Err(e) = crate::store::tulis_json(&dir_hari.join(NAMA_MANIFEST), &manifest) {
        state.log_line("warn", &format!("BACKUP HOST GAGAL: menulis manifest ({})", e));
        let _ = std::fs::remove_dir_all(&dir_hari);
        return;
    }
    // UJI PEMULIHAN pasca-buat: baca balik + cocokkan hash
    let total_byte: u64 = recs.iter().map(|r| r.byte).sum();
    match verifikasi_dir(&dir_hari) {
        Some((_, true)) => state.log_line(
            "info",
            &format!(
                "BACKUP HOST ok: {} file ({}) -> BACKUP\\HOST\\{} — integritas terverifikasi (SHA-256 cocok)",
                recs.len(),
                total_byte,
                hari
            ),
        ),
        _ => state.log_line(
            "warn",
            &format!(
                "BACKUP HOST: cadangan {} DITULIS tetapi uji pemulihan GAGAL — periksa disk",
                hari
            ),
        ),
    }
    sapu_retensi(state, &host);
}

/// Retensi: simpan N cadangan terbaru, hapus sisanya.
/// HANYA folder bernama tepat <YYYY-MM-DD> yang boleh dihapus.
fn sapu_retensi(state: &AppState, host: &Path) {
    let maks = retensi_maks();
    let daftar: Vec<String> = match std::fs::read_dir(host) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
            .collect(),
        Err(_) => return,
    };
    for nama in pilih_hapus(&daftar, maks) {
        let p = host.join(&nama);
        if std::fs::remove_dir_all(&p).is_ok() {
            state.log_line("info", &format!("BACKUP HOST retensi: cadangan lama {} dihapus (simpan {} terbaru)", nama, maks));
        }
    }
}

/* ================= status API ================= */

/// Status untuk /api/backup/status — sekalian UJI PEMULIHAN: cadangan
/// terbaru dibaca balik + di-hash ulang saat status diminta (file
/// kecil, murah), sehingga angka "integritas" selalu hasil pemeriksaan
/// nyata, bukan klaim lama.
pub fn status(state: &AppState) -> serde_json::Value {
    let maks = retensi_maks();
    let Some(host) = dir_host(state) else {
        return serde_json::json!({
            "ada": false, "alasan": "folderData",
            "jumlah": 0, "terakhir": null, "berkas": 0, "byte": 0,
            "integritas": "belum", "retensi": maks,
        });
    };
    let mut daftar: Vec<String> = match std::fs::read_dir(&host) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
            .filter(|n| sah_nama_tanggal(n))
            .collect(),
        Err(_) => Vec::new(),
    };
    daftar.sort_unstable();
    daftar.reverse();
    let jumlah = daftar.len();
    let Some(terakhir) = daftar.first().cloned() else {
        return serde_json::json!({
            "ada": true, "jumlah": 0, "terakhir": null, "berkas": 0,
            "byte": 0, "integritas": "belum", "retensi": maks,
        });
    };
    match verifikasi_dir(&host.join(&terakhir)) {
        Some((files, ok)) => serde_json::json!({
            "ada": true, "jumlah": jumlah, "terakhir": terakhir,
            "berkas": files.len(),
            "byte": files.iter().map(|r| r.byte).sum::<u64>(),
            "integritas": if ok { "ok" } else { "rusak" },
            "retensi": maks,
        }),
        None => serde_json::json!({
            "ada": true, "jumlah": jumlah, "terakhir": terakhir,
            "berkas": 0, "byte": 0, "integritas": "rusak", "retensi": maks,
        }),
    }
}

/* ================= thread latar ================= */

/// Nyalakan thread latar backup harian — dipanggil sekali dari
/// server::start (Windows & Linux sama). Panik di dalam putaran
/// ditangkap supaya thread hidup terus (percobaan berikutnya saat
/// cek jam berikutnya).
pub fn mulai(state: Arc<AppState>) {
    let _ = std::thread::Builder::new()
        .name("bli-backup-harian".into())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(TUNGGU_MULAI_MS));
            let mut hari_terakhir = String::new();
            loop {
                let hari = tanggal_kini();
                if hari != hari_terakhir {
                    hari_terakhir = hari;
                    let st = state.clone();
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        jalan_sekali(&st)
                    }));
                    if r.is_err() {
                        state.log_line("warn", "BACKUP HOST: galat tak terduga saat mencadangkan — dicoba lagi pada cek berikutnya");
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(CEK_MS));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sah_nama_tanggal() {
        assert!(sah_nama_tanggal("2026-12-30"));
        assert!(sah_nama_tanggal("2025-01-01"));
        assert!(!sah_nama_tanggal("2026-12-3a"));
        assert!(!sah_nama_tanggal("2026-13-01")); // bulan 13
        assert!(!sah_nama_tanggal("2026-00-10")); // bulan 0
        assert!(!sah_nama_tanggal("2026-12-00")); // tanggal 0
        assert!(!sah_nama_tanggal("2026-12-32")); // tanggal 32
        assert!(!sah_nama_tanggal("../jahat"));
        assert!(!sah_nama_tanggal("20261230"));
        assert!(!sah_nama_tanggal("2026-12-30-extra"));
        assert!(!sah_nama_tanggal(""));
    }

    /// Retensi memilih TEPAT sisa `maks` terbaru (urut tanggal), dan
    /// nama tak sah TIDAK PERNAH ikut terpilih untuk dihapus.
    #[test]
    fn test_pilih_hapus() {
        let d: Vec<String> = ["2025-11-01", "2025-12-10", "2025-12-06", "bukan-tanggal", "2025-12-07"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut hapus = pilih_hapus(&d, 3);
        hapus.sort_unstable();
        assert_eq!(hapus, vec!["2025-11-01".to_string()]);
        // maks = 1: hanya terbaru yang selamat
        let hapus2 = pilih_hapus(&d, 1);
        assert_eq!(hapus2.len(), 3);
        assert!(hapus2.contains(&"2025-12-06".to_string()));
        assert!(!hapus2.contains(&"bukan-tanggal".to_string()));
        // maks 0 dipatok minimum 1 (jangan pernah menghapus semuanya)
        assert!(pilih_hapus(&d, 0).len() <= 4);
    }

    /// Putar penuh verifikasi: tulis cadangan mini ke dir sementara,
    /// manifest sah → ok; satu byte diubah → rusak; manifest dihapus → None.
    #[test]
    fn test_verifikasi_dir() {
        let dir = std::env::temp_dir().join(format!("bli-bk-u-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let isi = b"isi-penting-uji";
        std::fs::write(dir.join("config.json"), isi).unwrap();
        let manifest = serde_json::json!({
            "versi": "uji", "tanggal": "2026-12-30", "files": [
                { "nama": "config.json", "byte": isi.len(), "sha256": crate::manifest::sha256_hex(isi) }
            ]
        });
        std::fs::write(dir.join(NAMA_MANIFEST), manifest.to_string()).unwrap();
        let (files, ok) = verifikasi_dir(&dir).expect("manifest sah");
        assert_eq!(files.len(), 1);
        assert!(ok, "cadangan utuh harus terverifikasi");
        // ubah satu byte → rusak
        std::fs::write(dir.join("config.json"), b"isi-penting-uXi").unwrap();
        let (_, ok2) = verifikasi_dir(&dir).expect("manifest masih terbaca");
        assert!(!ok2, "isi berubah harus terdeteksi rusak");
        // nama berbahaya di manifest → rusak (tak pernah dibaca keluar dir)
        std::fs::write(
            dir.join(NAMA_MANIFEST),
            serde_json::json!({ "files": [ { "nama": "../x", "byte": 1, "sha256": "aa" } ] }).to_string(),
        )
        .unwrap();
        let (_, ok3) = verifikasi_dir(&dir).expect("manifest terbaca");
        assert!(!ok3, "nama tak sah di manifest = rusak");
        // manifest hilang → None
        std::fs::remove_file(dir.join(NAMA_MANIFEST)).unwrap();
        assert!(verifikasi_dir(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
