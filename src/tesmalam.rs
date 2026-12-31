// v3.22 — TES MALAM OTOMATIS (permintaan pemilik: "komputer saya memang
// nyala terus akan tetapi tidak selalu dibuka aplikasinya... mengetes
// fungsi-fungsi aplikasi setiap harinya atau setiap jam 00:00").
//
// Cara kerja — TIGA bagian:
//   1. MODE DIAM: `Bli.exe --tes-diam` menjalankan SATU putaran tes
//      otomatis (pemeriksaan inti yang sama dengan tes harian v3.18 —
//      mesin, keamanan, penyimpanan, folder data) TANPA membuka jendela
//      aplikasi, mengirim ringkasannya ke bot Telegram PENGATURAN,
//      mencatat hasil ke tes-otomatis.json, lalu keluar. Jalur & config
//      SAMA dengan aplikasi normal (folder exe + config.json yang sama)
//      sehingga rahasia DPAPI tetap bisa dibuka (tugas dijalankan
//      sebagai akun Windows yang login — bukan SYSTEM).
//   2. PENJADWAL WINDOWS: tombol PASANG TES MALAM (panel DIAGNOSTIK,
//      khusus admin) mendaftarkan tugas terjadwal `schtasks` bernama
//      NAMA_TUGAS yang menjalankan mode diam SETIAP HARI jam 00:00
//      (JAM). Komputer cukup MENYALA + akun tetap login — aplikasi
//      tidak perlu dibuka. Tombol LEPAS menghapus tugasnya.
//   3. ANTI-DOBEL: thread tes harian di dalam aplikasi menunda putaran
//      yang jatuh pukul 00:00-00:30 (aturan di tes_otomatis::mulai)
//      sehingga mode diam yang "memegang" pergantian hari — aplikasi
//      yang kebetulan terbuka tidak mengirim laporan kedua. Bila
//      komputer/tugas gagal jam 00:00, cek jam berikutnya dari aplikasi
//      yang dibuka pagi itu tetap menjalankan tes (status tanggal di
//      tes-otomatis.json belum terisi hari baru).
//
// Penjadwal hanya ada di Windows; mode diam sendiri LINTAS PLATFORM
// (dipakai uji otomatis CI). Untuk uji tanpa Windows sungguhan, jalur
// biner schtasks bisa diganti lewat env BLI_SCHTASKS_BIN (seam uji —
// tests/tesmalam_flow.rs memakai skrip tiruan yang mencatat argumen).

use crate::state::AppState;

/// Nama tugas Penjadwal Windows (konstan — dipakai pasang/lepas/cek).
pub const NAMA_TUGAS: &str = "NPB NYELL Tes Malam";
/// Jam jalannya tugas setiap hari (permintaan pemilik: "setiap jam 00:00").
pub const JAM: &str = "00:00";
/// Seam uji: ganti biner schtasks (default: schtasks di PATH Windows).
const ENV_BIN: &str = "BLI_SCHTASKS_BIN";

fn bin_schtasks() -> String {
    std::env::var(ENV_BIN)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "schtasks".to_string())
}

/// Apakah proses ini dipanggil untuk mode diam (`--tes-diam`).
pub fn diminta() -> bool {
    std::env::args().any(|a| a == "--tes-diam")
}

/// Baris perintah tugas: jalur exe DIKUTIP (boleh mengandung spasi) +
/// argumen mode diam. Dipisah supaya bisa diuji tanpa current_exe.
pub fn rakit_tr(jalur_exe: &str) -> String {
    format!("\"{}\" --tes-diam", jalur_exe)
}

/// Jalankan SATU putaran tes otomatis + kirim laporan Telegram.
/// Murni — dipakai mode diam (winapp) DAN uji unit. Kembalikan
/// (lulus, gagal, dilewati, terkirim) untuk tampilan/catat.
pub fn jalankan_diam(state: &AppState) -> (usize, usize, usize, bool) {
    let (h, terkirim) = crate::tes_otomatis::putaran(state);
    (h.lulus(), h.gagal(), h.dilewati(), terkirim)
}

/* ================= Penjadwal Windows (schtasks) ================= */

/// Daftarkan tugas harian jam JAM yang menjalankan mode diam.
/// /F = tumpuk bila sudah ada (idempoten). Kembalikan baris perintah
/// untuk ditampilkan di laporan balasan.
pub fn pasang() -> Result<String, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("jalur aplikasi tidak terbaca: {}", e))?;
    let tr = rakit_tr(&exe.to_string_lossy());
    let out = std::process::Command::new(bin_schtasks())
        .args([
            "/Create",
            "/TN",
            NAMA_TUGAS,
            "/TR",
            &tr,
            "/SC",
            "DAILY",
            "/ST",
            JAM,
            "/F",
        ])
        .output()
        .map_err(|e| format!("gagal memanggil penjadwal Windows: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "penjadwal menolak: {} {}",
            String::from_utf8_lossy(&out.stdout).trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(format!(
        "schtasks /Create /TN \"{}\" /TR \"{}\" /SC DAILY /ST {} /F",
        NAMA_TUGAS, tr, JAM
    ))
}

/// Hapus tugas tes malam (tombol LEPAS). Bila tugas tidak ada,
/// tetap dianggap sukses (idempoten).
pub fn lepas() -> Result<(), String> {
    let out = std::process::Command::new(bin_schtasks())
        .args(["/Delete", "/TN", NAMA_TUGAS, "/F"])
        .output()
        .map_err(|e| format!("gagal memanggil penjadwal Windows: {}", e))?;
    // 1 = tugas tidak ditemukan -> sudah terlepas; bukan kegagalan.
    if !out.status.success() && Some(1) != out.status.code() {
        return Err(format!(
            "penjadwal menolak: {} {}",
            String::from_utf8_lossy(&out.stdout).trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// Apakah tugas tes malam sudah terdaftar (schtasks /Query).
pub fn terpasang() -> bool {
    std::process::Command::new(bin_schtasks())
        .args(["/Query", "/TN", NAMA_TUGAS])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rakit_tr() {
        // jalur dengan spasi harus DIKUTIP penuh + argumen mode diam
        let tr = rakit_tr("C:\\Program Files\\NPB\\Bli.exe");
        assert!(tr.starts_with("\"C:\\Program Files\\NPB\\Bli.exe\""));
        assert!(tr.ends_with("--tes-diam"));
        assert_eq!(tr, "\"C:\\Program Files\\NPB\\Bli.exe\" --tes-diam");
    }

    #[test]
    fn test_diminta_tanpa_arg() {
        // proses uji tidak membawa --tes-diam -> false (argumen tes
        // runner tidak mengandung flag ini; aman dipakai guard main).
        assert!(!diminta());
    }

    /// Mode diam menjalankan putaran TANPA server/jendela: status
    /// tes-otomatis.json terisi hari ini, 0 gagal (pemeriksaan opsional
    /// ditandai dilewati, bukan gagal), bot belum terpasang -> tidak
    /// terkirim. Menjamin mode diam = putaran tes yang sama persis.
    #[test]
    fn test_jalankan_diam() {
        let dir = std::env::temp_dir().join(format!("bli-tesmalam-u-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::new("t".into(), dir.clone(), dir.join("config.json"));
        let (lulus, gagal, dilewati, terkirim) = jalankan_diam(&state);
        assert_eq!(gagal, 0, "mode diam tidak boleh ada pemeriksaan gagal");
        assert!(lulus >= 8, "terlalu sedikit pemeriksaan: {}", lulus);
        assert!(dilewati <= 1);
        assert!(!terkirim, "tanpa bot terpasang tidak boleh terkirim");
        let v = crate::tes_otomatis::baca_terakhir(&state).expect("status harus tersimpan");
        assert!(v["tanggal"].is_string(), "status bertanggal");
        assert_eq!(v["gagal"], serde_json::json!(0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
