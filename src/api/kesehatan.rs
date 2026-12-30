// v3.14 (blueprint Fase 3 batch-2 — modularisasi api.rs): endpoint
// KESEHATAN APLIKASI (blueprint Fase 5 §3.6 "Operational Health Center").
//
// §3.6: "pengguna dapat mengetahui kondisi aplikasi dan pekerjaan yang
// berjalan tanpa membuka log teknis secara manual" — status backend,
// waktu aktif, CPU/RAM proses (bila tersedia SECARA AMAN dan AKURAT),
// jumlah permintaan aktif/total/gagal, antrean pekerjaan berat,
// status storage/ruang disk, versi aplikasi + backup terakhir +
// validasi integritas.
//
// Satu endpoint baca-saja POST /api/health (ringan; semua pengguna —
// ini info kesehatan operasional, bukan rahasia; X-NPB-Token tetap
// wajib seperti endpoint lain). Frontend merender panel KESEHATAN
// APLIKASI dari balasan ini.
//
// Sumber daya platform (RAM/CPU/disk) dibaca best-effort: gagal baca
// → null (bukan angka bohong); blueprint mempersilakan menghilangkan
// data yang tidak tersedia secara aman/akurat. CPU dilaporkan sebagai
// TOTAL WAKTU CPU proses (user+kernel) — akurat & portabel; persentase
// CPU sesaat rawan menyesatkan tanpa sampling jendela tetap.

use super::*;

/// v3.17: ruang disk drive patokan folder data (fallback folder aplikasi)
/// — dibagi ke ekspor diagnostik (modul saudara).
pub(in crate::api) fn disk_bebas_total_patokan(state: &AppState) -> Option<serde_json::Value> {
    let patokan = state
        .roots
        .lock()
        .unwrap()
        .get("main")
        .cloned()
        .unwrap_or_else(|| state.app_dir.clone());
    disk_bebas_total(&patokan)
}

/// POST /api/health — agregasi seluruh indikator Health Center.
pub(super) fn api_health(state: &AppState, _body: &[u8]) -> Reply {
    let kini = crate::timefmt::now_ms();
    let (folder_ada, folder_nama) = {
        let roots = state.roots.lock().unwrap();
        match roots.get("main") {
            Some(p) => (
                true,
                p.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.to_string_lossy().to_string()),
            ),
            None => (false, String::new()),
        }
    };
    // ruang disk drive folder data (fallback: folder aplikasi)
    let patokan_disk = state
        .roots
        .lock()
        .unwrap()
        .get("main")
        .cloned()
        .unwrap_or_else(|| state.app_dir.clone());
    let disk = disk_bebas_total(&patokan_disk);
    let cache_jalan = state.cache_job.lock().unwrap().jalan;
    let backup = crate::backup::status(state);
    Reply::ok_json(json!({
        "ok": true,
        "versi": crate::state::builtin_version(),
        "mulaiMs": state.mulai_ms,
        "waktuAktifMs": kini.saturating_sub(state.mulai_ms),
        "permintaan": {
            "aktif": state.req.aktif(),
            "total": state.req.total(),
            "gagal": state.req.gagal(),
        },
        "jobQueue": crate::jobq::ke_json(),
        "folderData": { "ada": folder_ada, "nama": folder_nama },
        "disk": disk,
        "memori": memori_rss_kb().map(|kb| json!({ "rssKB": kb })),
        "cpu": cpu_waktu_ms().map(|ms| json!({ "waktuMs": ms })),
        "cache": { "jalan": cache_jalan },
        "backup": {
            "ada": backup.get("ada").cloned().unwrap_or(json!(false)),
            "terakhir": backup.get("terakhir").cloned().unwrap_or(serde_json::Value::Null),
            "jumlah": backup.get("jumlah").cloned().unwrap_or(json!(0)),
            "integritas": backup.get("integritas").cloned().unwrap_or(json!("belum")),
        },
    }))
}

/* ================= pembaca platform ================= */

/// (bebasByte, totalByte) drive yang memuat `patokan`; None bila tak
/// terbaca (best-effort).
fn disk_bebas_total(patokan: &std::path::Path) -> Option<serde_json::Value> {
    #[cfg(unix)]
    {
        let c = std::ffi::CString::new(patokan.as_os_str().to_string_lossy().as_bytes()).ok()?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            return None;
        }
        let frsize = st.f_frsize.max(1) as u64;
        let bebas = st.f_bavail as u64 * frsize;
        let total = st.f_blocks as u64 * frsize;
        Some(json!({ "bebasByte": bebas, "totalByte": total }))
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = patokan.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let mut bebas: u64 = 0;
        let mut total: u64 = 0;
        let mut bebas_user: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut bebas_user as *mut u64, &mut total as *mut u64, &mut bebas as *mut u64)
        };
        if ok == 0 {
            return None;
        }
        Some(json!({ "bebasByte": bebas, "totalByte": total }))
    }
}

/// RAM proses (RSS, KB) — Linux: /proc/self/status VmRSS; Windows:
/// GetProcessMemoryInfo WorkingSetSize. None bila tak terbaca.
fn memori_rss_kb() -> Option<u64> {
    #[cfg(unix)]
    {
        let t = std::fs::read_to_string("/proc/self/status").ok()?;
        parse_vm_rss_kb(&t)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        let mut pmc: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let handle = unsafe {
            windows_sys::Win32::System::Threading::GetCurrentProcess()
        };
        let ok = unsafe { GetProcessMemoryInfo(handle, &mut pmc, pmc.cb) };
        if ok == 0 {
            return None;
        }
        Some(pmc.WorkingSetSize as u64 / 1024)
    }
}

/// CPU total proses (user+kernel, ms) — Linux: /proc/self/stat field
/// 14+15 (clock ticks, SC_CLK_TCK); Windows: GetProcessTimes. None bila
/// tak terbaca.
fn cpu_waktu_ms() -> Option<u64> {
    #[cfg(unix)]
    {
        let t = std::fs::read_to_string("/proc/self/stat").ok()?;
        parse_cpu_ticks_ms(&t)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let mut create: windows_sys::Win32::Foundation::FILETIME = unsafe { std::mem::zeroed() };
        let mut keluar: windows_sys::Win32::Foundation::FILETIME = unsafe { std::mem::zeroed() };
        let mut kernel: windows_sys::Win32::Foundation::FILETIME = unsafe { std::mem::zeroed() };
        let mut user: windows_sys::Win32::Foundation::FILETIME = unsafe { std::mem::zeroed() };
        let h = unsafe { GetCurrentProcess() };
        let ok = unsafe { GetProcessTimes(h, &mut create, &mut keluar, &mut kernel, &mut user) };
        if ok == 0 {
            return None;
        }
        // FILETIME = 100ns sejak 1601 → ms
        let f64ms = |f: windows_sys::Win32::Foundation::FILETIME| -> u64 {
            ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) / 10_000
        };
        Some(f64ms(kernel).saturating_add(f64ms(user)))
    }
}

/* ================= parser murni (diuji unit) ================= */

/// "VmHWM:\t 123 kB" / "VmRSS:  456 kB" → 456 (KB). None bila baris
/// VmRSS tak ada / format aneh.
#[cfg(unix)]
pub fn parse_vm_rss_kb(status: &str) -> Option<u64> {
    let baris = status.lines().find(|l| l.starts_with("VmRSS:"))?;
    let angka: String = baris
        .split_whitespace()
        .nth(1)
        .unwrap_or("")
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    angka.parse().ok()
}

/// /proc/self/stat: field 14 (utime) + 15 (stime) dalam clock ticks →
/// milidetik. Field dipisah SPASI tapi comm (field 2) boleh memuat
/// spasi dalam kurung — mulai hitung SETELAH kurung penutup terakhir.
#[cfg(unix)]
pub fn parse_cpu_ticks_ms(stat: &str) -> Option<u64> {
    let akhir = stat.rfind(')')?;
    let sisa = &stat[akhir + 1..];
    let mut it = sisa.split_whitespace();
    // field 3..13 dibuang; 14=utime, 15=stime
    for _ in 0..11 {
        it.next();
    }
    let utime: u64 = it.next()?.parse().ok()?;
    let stime: u64 = it.next()?.parse().ok()?;
    let ticks = utime.checked_add(stime)?;
    let hz = tick_per_detik();
    Some(ticks.saturating_mul(1000) / hz.max(1))
}

#[cfg(unix)]
fn tick_per_detik() -> u64 {
    // sysconf umumnya 100; panggilan sekali per health — murah
    let v = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if v <= 0 {
        100
    } else {
        v as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parser RSS: format nyata /proc + format aneh → None.
    #[cfg(unix)]
    #[test]
    fn test_parse_vm_rss() {
        let t = "Name:\tbli\nVmPeak:\t 99999 kB\nVmRSS:     142016 kB\n";
        assert_eq!(parse_vm_rss_kb(t), Some(142016));
        assert_eq!(parse_vm_rss_kb("tanpa baris"), None);
        assert_eq!(parse_vm_rss_kb("VmRSS: abc kB"), None);
    }

    /// Parser CPU: comm dengan spasi + kurung tetap benar (hitung field
    /// SETELAH ')' terakhir), tick 100/dtk → ms.
    #[cfg(unix)]
    #[test]
    fn test_parse_cpu_ticks() {
        // comm "(bli wor) ker" memuat spasi & kurung → rfind(')') tetap benar
        let stat = "1 (bli wor) ker) R 2 3 4 5 6 7 8 9 10 11 250 100 20 0";
        // setelah ')': field3.. = R 2 3 ... ; utime=250 stime=100
        assert_eq!(parse_cpu_ticks_ms(stat), Some(3500));
        assert!(parse_cpu_ticks_ms("tanpa stat").is_none());
    }

    /// Health endpoint terima semua platform: pembaca balasan tidak
    /// boleh panik — RSS/CPU best-effort (angka bebas di mesin uji).
    #[test]
    fn test_pembaca_platform_tidak_panik() {
        let _ = memori_rss_kb();
        let _ = cpu_waktu_ms();
        let _ = disk_bebas_total(std::path::Path::new("."));
    }
}
