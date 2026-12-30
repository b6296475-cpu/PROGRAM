// Validasi jalur relatif + tipe kesalahan API.
// Semua jalur dari halaman web harus relatif terhadap "root" (folder data /
// folder aplikasi) — karakter berbahaya ditolak agar file di luar root tidak
// bisa dijangkau.

use std::path::PathBuf;

/// Kesalahan API: status HTTP + kode (dipakai JS sebagai `e.name`) + pesan.
#[derive(Debug)]
pub struct ApiError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn not_found(msg: impl Into<String>) -> Self {
        Self { status: 404, code: "NotFoundError", message: msg.into() }
    }
    pub fn security(msg: impl Into<String>) -> Self {
        Self { status: 403, code: "SecurityError", message: msg.into() }
    }
    pub fn type_mismatch(msg: impl Into<String>) -> Self {
        Self { status: 409, code: "TypeMismatchError", message: msg.into() }
    }
    pub fn invalid_modification(msg: impl Into<String>) -> Self {
        Self { status: 409, code: "InvalidModificationError", message: msg.into() }
    }
    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self { status: 400, code: "InvalidParametersError", message: msg.into() }
    }
    pub fn internal(msg: impl Into<String>) -> Self {
        Self { status: 500, code: "UnknownError", message: msg.into() }
    }
}

/// Ubah kesalahan IO menjadi ApiError dengan pesan yang jelas.
pub fn io_err(e: std::io::Error, ctx: &str) -> ApiError {
    match e.kind() {
        std::io::ErrorKind::NotFound => {
            ApiError::not_found(format!("{}: tidak ditemukan", ctx))
        }
        std::io::ErrorKind::PermissionDenied => {
            ApiError::security(format!("{}: tidak punya izin", ctx))
        }
        // v3.17.1 (audit): parameter permintaan yang tidak sah (path
        // memuat NUL, nama file terlalu panjang, dsb.) adalah SALAH
        // INPUT KLIEN — balas 400 rapi, bukan "Kesalahan internal" 500
        // (dulu: NUL di path lolos sanitasi lalu fs menolaknya dan
        // dijawab 500 — ditemukan probe audit).
        std::io::ErrorKind::InvalidInput | std::io::ErrorKind::InvalidFilename => {
            ApiError::bad_request(format!("{}: jalur/nama file tidak sah ({})", ctx, e))
        }
        _ => ApiError::internal(format!("{}: {}", ctx, e)),
    }
}

/// Normalisasi jalur relatif dari halaman web.
/// - `\` diubah menjadi `/`
/// - segmen kosong dan `.` dibuang
/// - `..` dan `:` ditolak (keamanan)
/// - hasil: jalur relatif bersih (boleh kosong = root itu sendiri)
pub fn sanitize_rel_path(raw: &str) -> Result<PathBuf, ApiError> {
    // v3.17.1 (audit): NUL byte TIDAK SAH di path Windows maupun Linux —
    // tolak di gerbang. Sebelumnya lolos sanitasi dan baru ditolak std::fs
    // dengan error InvalidInput yang dijawab 500 "Kesalahan internal".
    if raw.contains('\0') {
        return Err(ApiError::bad_request(
            "Jalur tidak boleh mengandung karakter NUL".to_string(),
        ));
    }
    let normalized = raw.replace('\\', "/");
    if normalized.contains(':') {
        return Err(ApiError::security(format!(
            "Jalur tidak boleh mengandung karakter ':' ({})",
            raw
        )));
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in normalized.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(ApiError::security(
                "Jalur tidak boleh mengandung '..'".to_string(),
            ));
        }
        parts.push(seg);
    }
    Ok(PathBuf::from(parts.join("/")))
}

/// Validasi satu nama berkas/folder (untuk nama cadangan dari endpoint
/// rollback) — tanpa pemisah jalur, tanpa `..`.
pub fn sanitize_name(name: &str) -> Result<(), ApiError> {
    let bad = name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name.contains('\0');
    if bad {
        return Err(ApiError::bad_request("Nama tidak valid"));
    }
    Ok(())
}

/// v3.00 (blueprint Fase 1, temuan T5): tolak komponen SYMLINK/JUNCTION
/// pada jalur relatif di bawah root — serangan "escape root" klasik
/// (mis. tautan ditanam di dalam folder data menunjuk ke file luar,
/// lalu /api/fs/read dipakai membacanya atau /api/fs/write menimpanya).
///
/// Cara kerja: jalur dijalankan KOMPONEN DEMI KOMPONEN dari root; setiap
/// komponen yang SUDAH ADA diperiksa lewat symlink_metadata (metadata
/// TANPA mengikuti tautan). Komponen berupa symlink / reparse point →
/// 403 SecurityError. Komponen yang belum ada aman (anak dari folder
/// yang tidak ada tidak mungkin ada).
///
/// Catatan desain (mengapa ditolak SEMUA tautan, bukan hanya yang keluar
/// root): perbandingan canonicalize-prefix rapuh di drive jaringan
/// (\\?\C:\ vs \\server\share untuk folder yang sama) dan TOCTOU antara
/// pemeriksaan dan pemakaian. Penolakan seragam lebih mudah diprediksi
/// dan tidak menghapus jalan pintas apa pun — aplikasi tidak pernah
/// membuat symlink di folder data secara sah (cache.rs sendiri sudah
/// melepas tautan tanpa mengikuti isinya). Pada Windows, junction/reparse
/// point dilaporkan is_symlink() oleh std modern — tercakup juga.
pub fn tolak_symlink(base: &std::path::Path, rel: &std::path::Path) -> Result<(), ApiError> {
    let mut cur = base.to_path_buf();
    for seg in rel.components() {
        match seg {
            std::path::Component::Normal(nm) => {
                cur = cur.join(nm);
                if let Ok(md) = std::fs::symlink_metadata(&cur) {
                    if md.file_type().is_symlink() {
                        return Err(ApiError::security(format!(
                            "Jalur memuat tautan/simbolik '{}' — ditolak demi keamanan.",
                            nm.to_string_lossy()
                        )));
                    }
                }
            }
            _ => {} // komponen lain (prefix dsb.) tak terjadi pada rel hasil sanitasi
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(raw: &str) -> Result<String, ()> {
        sanitize_rel_path(raw).map(|p| p.to_string_lossy().to_string()).map_err(|_| ())
    }

    #[test]
    fn test_sanitize_ok() {
        assert_eq!(s("a/b/c.txt").unwrap(), "a/b/c.txt");
        assert_eq!(s("a\\b\\c.txt").unwrap(), "a/b/c.txt");
        assert_eq!(s("/abs/path").unwrap(), "abs/path");
        assert_eq!(s("a//b").unwrap(), "a/b");
        assert_eq!(s("./a/./b").unwrap(), "a/b");
        assert_eq!(s("").unwrap(), "");
        assert_eq!(s("file berjudul spasi.csv").unwrap(), "file berjudul spasi.csv");
        assert_eq!(s("folder/nilai-2024.json").unwrap(), "folder/nilai-2024.json");
    }

    #[test]
    fn test_sanitize_rejected() {
        // v3.17.1 (audit): NUL byte ditolak di gerbang (dulu 500 di fs/*)
        assert!(s("a\u{0}b").is_err());
        assert!(s("folder/a\u{0}").is_err());
        assert!(s("../x").is_err());
        assert!(s("a/../x").is_err());
        assert!(s("a/..").is_err());
        assert!(s("C:\\Windows").is_err());
        assert!(s("a:b/c").is_err());
        assert!(s("..\\..\\x").is_err());
    }

    #[test]
    fn test_sanitize_name() {
        assert!(sanitize_name("app-20251222-v1-71").is_ok());
        assert!(sanitize_name("..").is_err());
        assert!(sanitize_name("a/b").is_err());
        assert!(sanitize_name("a\\b").is_err());
        assert!(sanitize_name("").is_err());
        assert!(sanitize_name("a:b").is_err());
    }
}
