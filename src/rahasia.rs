// v3.00 — RAHASIA ISTIRAHAT (blueprint Fase 1, temuan T7: "Token
// Telegram (otp_bot_token) tersimpan polos di config.json").
//
// MASALAH: config.json berisi token bot Telegram dalam TEKS POLOS —
// siapa pun yang bisa membaca file itu (cadangan, sinkronisasi folder,
// file dikirim saat minta bantuan) ikut mendapat kendali bot.
//
// PERBAIKAN: token kini disimpan terproteksi DPAPI Windows
// (CryptProtectData, cakupan PENGGUNA saat itu + CRYPTPROTECT_UI_
// FORBIDDEN): hanya akun Windows yang sama di mesin yang sama yang bisa
// membukanya kembali. Format di config.json: "dpapi:" + heksadesimal
// blob. Di memori tetap polos (dipakai runtime), proteksi hanya SAAT
// ISTIRAHAT di disk.
//
// Kompatibilitas (penting — perilaku lama tidak boleh putus):
//   - nilai POLOS tanpa penanda tetap DITERIMA saat dibaca (config lawas
//     pra-v3.00, atau pemilik menyunting config.json manual saat
//     aplikasi tertutup — jalur darurat yang terdokumentasi di
//     state.rs::StoredConfig). Penyimpanan berikutnya mengenkripsinya
//     (migrasi otomatis, tanpa langkah tambahan).
//   - gagal membuka blob (config disalin ke mesin/akun lain) → token
//     dianggap KOSONG (fail-closed: fitur OTP nonaktif, pengaturan
//     diulang lewat panel — bukan diam-diam memakai nilai rusak).
//   - non-Windows (dev/uji CI): proteksi = identitas (tulis apa adanya)
//     — DPAPI tidak ada di sana; file config di lingkungan uji bukan
//     rahasia produksi. Blok DPAPI tetap dikompilasi-hanya di Windows
//     sehingga CI build-windows memverifikasinya.
//
// Kriteria T7 "jangan pernah ke log": nilai balik otentik TIDAK pernah
// dicatat — log aplikasi hanya memuat versi TERMASKING (otp::mask_token,
// sudah diuji tests/otp_flow.rs "token bot tidak bocor di balasan").

/// Penanda nilai terproteksi di config.json.
const PENANDA: &str = "dpapi:";

/// Blok DPAPI — hanya dikompilasi di Windows (CI build-windows
/// memverifikasi kompilasi + tanda tangan tervalidasi dari sumber
/// windows-sys 0.59: CryptProtectData/CryptUnprotectData di crypt32,
/// LocalFree di kernel32 via Win32::Foundation).
#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    /// Amankan byte → blob DPAPI (acak pengguna saat ini; UI dilarang
    /// supaya tidak pernah muncul dialog dari thread server).
    pub fn proteksi(data: &[u8]) -> Option<Vec<u8>> {
        if data.is_empty() {
            return Some(Vec::new());
        }
        unsafe {
            let masuk = CRYPT_INTEGER_BLOB {
                cbData: data.len() as u32,
                pbData: data.as_ptr() as *mut u8,
            };
            let mut keluar = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
            let ok = CryptProtectData(
                &masuk,
                "Bli-otp-token".as_ptr() as *const u16, // deskripsi (bukan kunci)
                std::ptr::null(),                        // tanpa entropi tambahan
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut keluar,
            );
            if ok == 0 || keluar.pbData.is_null() {
                return None; // gagal proteksi → pemanggil menyimpan polos? TIDAK — lihat proteksi()
            }
            let hasil = std::slice::from_raw_parts(keluar.pbData, keluar.cbData as usize).to_vec();
            LocalFree(keluar.pbData as *mut c_void);
            Some(hasil)
        }
    }

    /// Buka blob DPAPI kembali menjadi byte.
    pub fn buka(data: &[u8]) -> Option<Vec<u8>> {
        if data.is_empty() {
            return Some(Vec::new());
        }
        unsafe {
            let masuk = CRYPT_INTEGER_BLOB {
                cbData: data.len() as u32,
                pbData: data.as_ptr() as *mut u8,
            };
            let mut keluar = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
            let ok = CryptUnprotectData(
                &masuk,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut keluar,
            );
            if ok == 0 || keluar.pbData.is_null() {
                return None; // mesin/akun berbeda, blob rusak, dsb. — fail closed
            }
            let hasil = std::slice::from_raw_parts(keluar.pbData, keluar.cbData as usize).to_vec();
            LocalFree(keluar.pbData as *mut c_void);
            Some(hasil)
        }
    }
}

pub fn ke_hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for v in b {
        s.push_str(&format!("{:02x}", v));
    }
    s
}

pub fn dari_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let hi = (b[i] as char).to_digit(16)?;
        let lo = (b[i + 1] as char).to_digit(16)?;
        out.push((hi * 16 + lo) as u8);
        i += 2;
    }
    Some(out)
}

/// Proteksi satu nilai rahasia untuk DISIMPAN ke config.json.
/// Windows: penanda DPAPI + heksadesimal blob. Gagal proteksi → kembalikan
/// polos dengan penanda "dpapi:"? TIDAK — bila DPAPI gagal, nilai polos
/// yang disimpan lebih baik daripada fitur mati: kembalikan apa adanya
/// (tetap berfungsi; proteksi dicoba lagi pada penyimpanan berikutnya).
/// Non-Windows: identitas.
pub fn proteksi(v: &str) -> String {
    if v.is_empty() {
        return String::new();
    }
    #[cfg(windows)]
    {
        if let Some(blob) = dpapi::proteksi(v.as_bytes()) {
            return format!("{}{}", PENANDA, ke_hex(&blob));
        }
        // gagal DPAPI: simpan polos agar fitur tidak putus (komentar di atas)
        return v.to_string();
    }
    #[cfg(not(windows))]
    {
        v.to_string()
    }
}

/// Buka kembali nilai dari config.json:
///   - polos tanpa penanda → Some(nilai) (config lawas / suntingan manual);
///   - berpenanda "dpapi:" → dibuka DPAPI; gagal/terpaksa → None (fail
///     closed: fitur nonaktif sampai pengaturan diulang);
///   - kosong → Some("").
pub fn buka(v: &str) -> Option<String> {
    if let Some(sisa) = v.strip_prefix(PENANDA) {
        if sisa.is_empty() {
            return None; // penanda tanpa blob = format tidak sah
        }
        #[cfg(windows)]
        {
            let blob = dari_hex(sisa)?;
            let bukaan = dpapi::buka(&blob)?;
            Some(String::from_utf8_lossy(&bukaan).to_string())
        }
        #[cfg(not(windows))]
        {
            // blob Windows tidak bisa dibuka di mesin lain — fail closed
            let _ = sisa;
            None
        }
    } else {
        Some(v.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Putar penuh: proteksi → buka mengembalikan nilai semula.
    /// Di Windows ini menempuh DPAPI SUNGGUHAN (encrypt+decrypt crypt32);
    /// di tempat lain identitas. Jalan di CI uji-linux maupun dev Windows.
    #[test]
    fn test_rahasia_putar() {
        let asli = "123456789:AAHtokenRahasiaUji";
        let simpan = proteksi(asli);
        assert_eq!(buka(&simpan).as_deref(), Some(asli));
        // nilai kosong tetap kosong
        assert_eq!(proteksi(""), "");
        assert_eq!(buka("").as_deref(), Some(""));
    }

    /// Nilai POLOS tanpa penanda tetap diterima — config pra-v3.00 dan
    /// penyuntingan manual config.json saat aplikasi tertutup.
    #[test]
    fn test_rahasia_plaintext_legacy() {
        assert_eq!(buka("111:UjiLama").as_deref(), Some("111:UjiLama"));
        assert_eq!(buka("tanpa-format-apa-pun").as_deref(), Some("tanpa-format-apa-pun"));
    }

    /// Blob berpenanda yang TIDAK bisa dibuka di mesin/akun ini → None
    /// (fail closed). Di Windows hex "deadbeef" bukan blob sah → gagal;
    /// di non-Windows semua penanda → None.
    #[test]
    fn test_rahasia_dpapi_asing() {
        assert!(buka("dpapi:deadbeef").is_none());
        assert!(buka("dpapi:").is_none()); // blob kosong salah format
        assert!(buka("dpapi:zz").is_none()); // bukan heksadesimal
    }
}
