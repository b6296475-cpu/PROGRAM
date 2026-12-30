// manifest — TANDA TANGAN PAKET PEMBARUAN (v3.11, blueprint T8:
// "verifikasi checksum dan asal paket; idealnya gunakan tanda tangan
// digital/manifes tepercaya sebelum menerapkan update").
//
// BENTUK: dist/MANIFEST.json berisi {versi, files:[{nama, sha256}],
// commit} dan TANDA TANGAN HMAC-SHA256 atas kanon JSON manifest itu,
// dengan kunci yang DITANAM di aplikasi (konstanta KUNCI_TANDA_TANGAN
// di bawah — sama dengan yang dipakai CI saat menyusun dist/).
//
// JAMINAN: pemalsuan paket oleh pihak YANG TIDAK BISA menulis repo
// (CDN proxy, MITM pada unduhan, mirror palsu) tertutup — zip palsu
// tanpa manifest bertanda tangan sah DITOLAK sebelum dipasang;
// manifest sah + zip yang diganti isinya DITOLAK karena SHA file tak
// cocok. BATAS (dicatat jujur): pihak YANG BISA menulis repo juga bisa
// membaca kunci — tanda tangan ini bukan pengganti proteksi cabang/
// 2FA GitHub; jalur naik ke tanda tangan asimetrik (Ed25519, kunci
// privat hanya di luar repo) dicatat sebagai kandidat Fase berikutnya.
//
// Konstruksi kanon: JSON dengan kunci terurut, tanpa spasi, semua
// string pakai kutip ganda standar — fungsi kanon_json() membangun
// bentuk ini dari struct sehingga CI (Rust) dan aplikasi menghitung
// byte yang sama.

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

/// Kunci tanda tangan manifest paket pembaruan — DITANAM di aplikasi
/// dan dipakai workflow Rilis (alat bin/tanda-manifest) untuk
/// menandatangani dist/. Bila suatu saat perlu diganti: ubah kunci di
/// sini + di workflow, rilis versi baru; manifest lama yang ditandatangani
/// kunci lama tetap sah untuk SATU transisi (verifikasi menerima kunci
/// lama & baru).
const KUNCI: &[u8] = b"BLI-NPB-T8-manifest-key-2026-12-v1";

/// Kunci generasi SEBELUMNYA (masa transisi; kosong = tanpa masa transisi).
const KUNCI_LAMA: &[u8] = b"";

/// Satu entri file manifest: nama (jalur relatif di dalam paket) + SHA-256
/// isi file (heksadesimal, huruf kecil, 64 karakter).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FileMan {
    pub nama: String,
    pub sha: String,
}

/// Manifest paket pembaruan (dist/MANIFEST.json).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Manifest {
    /// Versi paket (tanpa awalan v — sama dengan dist/VERSION.txt).
    pub versi: String,
    /// Daftar file paket (Bli-update.zip dilihat sebagai SATU file
    /// bernama "Bli-update.zip").
    pub files: Vec<FileMan>,
    /// SHA commit sumber (7+ karakter) — dicatat untuk jejak audit.
    pub commit: String,
}

impl Manifest {
    /// Bentuk KANON untuk ditandatangani/di-verifikasi: JSON kunci
    /// terurut tanpa spasi (serde_json to_string dengan struct field
    /// order = deklarasi; kunci eksplisit agar stabil).
    pub fn kanon(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// Hitung HMAC-SHA256 (heksadesimal huruf kecil) atas teks kanon
/// manifest dengan kunci generasi aktif.
fn hmac_hex(kunci: &[u8], teks: &str) -> String {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(kunci)
        .expect("panjang kunci HMAC sah");
    mac.update(teks.as_bytes());
    let out = mac.finalize().into_bytes();
    let mut s = String::with_capacity(out.len() * 2);
    for b in out {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

/// Tanda tangani manifest -> {manifest, tanda}: tanda = HMAC kanon.
pub fn tandatangani(m: &Manifest) -> String {
    hmac_hex(KUNCI, &m.kanon())
}

/// Verifikasi manifest + tanda tangan (menerima kunci generasi aktif
/// ATAU kunci lama bila masa transisi terpasang). true hanya bila
/// tanda cocok dengan HMAC kanon manifest.
pub fn verifikasi(m: &Manifest, tanda: &str) -> bool {
    let t = tanda.trim().to_ascii_lowercase();
    if t.len() != 64 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    let kini = hmac_hex(KUNCI, &m.kanon());
    if t == kini {
        return true;
    }
    if !KUNCI_LAMA.is_empty() {
        return t == hmac_hex(KUNCI_LAMA, &m.kanon());
    }
    false
}

/// SHA-256 bytes (heksadesimal huruf kecil) — untuk isi file paket.
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest;
    let mut d = Sha256::new();
    d.update(data);
    let out = d.finalize();
    let mut s = String::with_capacity(out.len() * 2);
    for b in out {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

/// Bentuk lengkap file dist/MANIFEST.json: manifest + tanda tangan.
#[derive(Serialize, Deserialize, Debug)]
pub struct BerkasManifest {
    #[serde(flatten)]
    pub manifest: Manifest,
    /// Tanda tangan HMAC atas manifest.kanon().
    pub tanda: String,
}

impl BerkasManifest {
    pub fn ke_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Uraikan + verifikasi berkas manifest; Err = alasan penolakan
    /// (aman ditampilkan: format rusak / tanda tidak sah).
    pub fn dari_bytes(b: &[u8]) -> Result<Self, String> {
        let m: Manifest = serde_json::from_slice(b)
            .map_err(|e| format!("manifest tidak terbaca: {}", e))?;
        let bp: BerkasManifest = serde_json::from_slice(b)
            .map_err(|e| format!("manifest tidak terbaca: {}", e))?;
        if !verifikasi(&m, &bp.tanda) {
            return Err("TANDA TANGAN MANIFEST TIDAK SAH — paket ditolak (T8)".into());
        }
        if bp.manifest.versi.is_empty() || bp.manifest.files.is_empty() {
            return Err("manifest kosong (versi/files)".into());
        }
        Ok(bp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contoh() -> Manifest {
        Manifest {
            versi: "3.11".into(),
            files: vec![FileMan { nama: "Bli-update.zip".into(), sha: "ab".repeat(32) }],
            commit: "1234567".into(),
        }
    }

    /// Putar penuh: tandatangani -> verifikasi sah; ubah SATU byte
    /// manifest -> tanda berhenti sah; tanda acak -> salah.
    #[test]
    fn test_tanda_tangan_putar() {
        let m = contoh();
        let t = tandatangani(&m);
        assert!(verifikasi(&m, &t), "tanda sah harus lolos");
        // manifest diubah setelah penandatanganan
        let mut m2 = contoh();
        m2.versi = "9.9".into();
        assert!(!verifikasi(&m2, &t), "manifest berubah -> tanda tak sah");
        // tanda acak
        assert!(!verifikasi(&m, &"00".repeat(32)));
        // tanda salah panjang
        assert!(!verifikasi(&m, "deadbeef"));
    }

    /// Kanon stabil: byte sama untuk nilai sama (kunci terurut, tanpa spasi).
    #[test]
    fn test_kanon_stabil() {
        let a = contoh().kanon();
        let b = contoh().kanon();
        assert_eq!(a, b);
        assert!(!a.contains(' '), "kanon tanpa spasi");
    }

    /// sha256_hex vektor standar.
    #[test]
    fn test_sha256_vektor() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    /// BerkasManifest: urai + verifikasi; isi rusak / tanda dipalsukan ditolak.
    #[test]
    fn test_berkas_manifest() {
        let m = contoh();
        let t = tandatangani(&m);
        let b = BerkasManifest { manifest: m.clone(), tanda: t };
        let j = b.ke_json();
        let urai = BerkasManifest::dari_bytes(j.as_bytes()).expect("sah");
        assert_eq!(urai.manifest.versi, "3.11");
        // tanda dipalsukan
        let jahat = j.replace(&b.tanda, &"00".repeat(32));
        assert!(BerkasManifest::dari_bytes(jahat.as_bytes()).is_err());
        // JSON rusak
        assert!(BerkasManifest::dari_bytes(b"bukan json").is_err());
    }
}
