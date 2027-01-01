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

/// Definisi tugas XML (Task Scheduler) — v3.24 mengganti jalur /TR
/// kutip-meny kutip: schtasks /TR dengan jalur berkutip + argumen rawan
/// terpotong oleh Windows (kutip makan / dibiarkan), sehingga tugas bisa
/// diam-diam menjalankan aplikasi TANPA --tes-diam (terlihat sebagai
/// jendela di tengah malam) atau gagal jalan sama sekali. XML memisahkan
/// <Command> dan <Arguments> secara native — jalur berspasi aman tanpa
/// kutip apa pun. StartWhenAvailable: bila jam 00:00 terlewat (komputer
/// mati), tugas jalan begitu komputer tersedia.
pub fn rakit_xml(jalur_exe: &str) -> String {
    let esc = |v: &str| -> String {
        v.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\
  <Triggers>\r\
    <CalendarTrigger>\r\
      <StartBoundary>2027-01-01T00:00:00</StartBoundary>\r\
      <Enabled>true</Enabled>\r\
      <ScheduleByDay>\r\
        <DaysInterval>1</DaysInterval>\r\
      </ScheduleByDay>\r\
    </CalendarTrigger>\r\
  </Triggers>\r\
  <Settings>\r\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\
    <StartWhenAvailable>true</StartWhenAvailable>\r\
    <AllowHardTerminate>true</AllowHardTerminate>\r\
    <ExecutionTimeLimit>PT10M</ExecutionTimeLimit>\r\
  </Settings>\r\
  <Actions Context=\"Author\">\r\
    <Exec>\r\
      <Command>{}</Command>\r\
      <Arguments>--tes-diam</Arguments>\r\
    </Exec>\r\
  </Actions>\r\
</Task>",
        esc(jalur_exe)
    )
}

/// Jalankan SATU putaran tes otomatis + kirim laporan Telegram.
/// Murni — dipakai mode diam (winapp) DAN uji unit. Kembalikan
/// (lulus, gagal, dilewati, terkirim) untuk tampilan/catat.
pub fn jalankan_diam(state: &AppState) -> (usize, usize, usize, bool) {
    let (h, terkirim) = crate::tes_otomatis::putaran(state);
    (h.lulus(), h.gagal(), h.dilewati(), terkirim)
}

/* ================= Penjadwal Windows (schtasks) ================= */

/// Daftarkan tugas harian jam JAM yang menjalankan mode diam (lewat
/// XML — lihat rakit_xml). /F = tumpuk bila sudah ada (idempoten).
/// Kembalikan baris perintah untuk ditampilkan di laporan balasan.
pub fn pasang() -> Result<String, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("jalur aplikasi tidak terbaca: {}", e))?;
    let xml = rakit_xml(&exe.to_string_lossy());
    // Tulis XML sebagai UTF-16LE ber-BOM (format Task Scheduler).
    let path_xml = std::env::temp_dir().join("npb-tes-malam.xml");
    let mut data: Vec<u8> = Vec::from([0xFF, 0xFE]);
    for u in xml.encode_utf16() {
        data.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(&path_xml, &data).map_err(|e| format!("gagal menulis XML tugas: {}", e))?;
    let tn = NAMA_TUGAS.to_string();
    let px = path_xml.to_string_lossy().to_string();
    let out = std::process::Command::new(bin_schtasks())
        .args(["/Create", "/TN", &tn, "/XML", &px, "/F"])
        .output()
        .map_err(|e| format!("gagal memanggil penjadwal Windows: {}", e))?;
    let _ = std::fs::remove_file(&path_xml);
    if !out.status.success() {
        return Err(format!(
            "penjadwal menolak: {} {}",
            String::from_utf8_lossy(&out.stdout).trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(format!(
        "schtasks /Create /TN \"{}\" /XML {} /F (harian jam {} — mode diam --tes-diam)",
        NAMA_TUGAS, px, JAM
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
    fn test_rakit_xml() {
        // v3.24: tugas via XML — <Command> dan <Arguments> terpisah native
        // (jalur berspasi aman tanpa kutip), StartWhenAvailable hidup.
        let x = rakit_xml("C:\\Program Files\\NPB\\Bli.exe");
        assert!(x.contains("<Command>C:\\Program Files\\NPB\\Bli.exe</Command>"));
        assert!(x.contains("<Arguments>--tes-diam</Arguments>"));
        assert!(x.contains("<StartWhenAvailable>true</StartWhenAvailable>"));
        assert!(x.contains("<DaysInterval>1</DaysInterval>"));
        // karakter XML di-escape
        let x2 = rakit_xml("C:\\A & B\\Bli.exe");
        assert!(x2.contains("C:\\A &amp; B\\Bli.exe"));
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
