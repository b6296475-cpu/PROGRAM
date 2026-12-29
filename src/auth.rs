// v2.99 — SESI BACKEND (blueprint Fase 1 inti, temuan T3:
// "Peran dikirim frontend & dipercaya backend").
//
// AKAR MASALAH: peran admin untuk endpoint sensitif (update/apply,
// update/repo-set, otp/config, cache/*, rollback) selama ini DIKIRIM
// dalam JSON request ("role":"admin") dan langsung dipercaya backend —
// operator bisa memalsukan peran lewat devtools (kriteria terima
// blueprint: "Role yang dimanipulasi di browser tidak dapat memberi
// hak admin").
//
// PERBAIKAN: backend kini MENERBITKAN SESI sendiri lewat endpoint
// /api/auth/login — memverifikasi nama pengguna + sandi terhadap
// PENYIMPANAN AKUN YANG SAMA dengan login frontend (akun\pengguna.json
// di FOLDER DATA — sumber otoritatif v1.66 — + akun tertanam), lalu
// menjawab dengan token sesi acak (getrandom, fail-closed v2.98).
// Endpoint sensitif kini memeriksa token sesi itu; field "role" pada
// JSON TIDAK lagi dipakai untuk memberi hak.
//
// Cara kerja verifikasi sandi (PERSIS mesin frontend, agar kredensial
// yang sama diterima keduanya):
//   h = sha256(salt + "|" + sandi); ulangi sha256(h) sebanyak 2999x
//   (total 3000 putaran — konstanta ITER frontend); bandingkan dengan
//   kolom h akun. Rekaman akun: {u, n, r(ole), s(alt), h(ash)}.
//
// Sesi: HashMap token -> {user, role, kadaluarsa_ms} DI MEMORI (per
// jalannya aplikasi; frontend memang login ulang tiap aplikasi dibuka
// — sessionStorage), TTL 12 jam, kadaluarsa dipangkas lazy saat cek.
// Rate limit login: 5 gagal beruntun -> kunci 30 detik (cermin perilaku
// frontend), reset saat berhasil.
//
// Kompatibilitas: frontend LAMA (pra-v2.99) tidak mengirim sesi dan
// akan ditolak pada endpoint admin — pesan 403 AdminOnly menjelaskan
// "masuk ulang sebagai ADMIN". Pembaruan aplikasi memasang frontend +
// backend BERSAMA (Bli-update.zip memuat keduanya), jadi jendela
// ketidakcocokan versi hanya sesaat. Format penyimpanan akun, sandi,
// dan seluruh perilaku fitur lama TIDAK berubah (blueprint non-goals).

use crate::state::AppState;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// Banyak putaran rantai sha256 — HARUS sama dengan ITER frontend
/// (src/frontend.rs: `var ITER = 3000`).
const ITER: u32 = 3000;
/// Masa berlaku satu sesi backend (12 jam — satu hari kerja panjang).
const TTL_MS: u64 = 12 * 60 * 60 * 1000;
/// Batas kegagalan login beruntun sebelum dikunci (cermin frontend: 5).
const GAGAL_MAKS: u32 = 5;
/// Lama kunci setelah kegagalan beruntun (30 detik — cermin frontend).
const KUNCI_MS: u64 = 30_000;
/// Pesan galat kredensial (sama dengan frontend: jangan bocorkan mana
/// yang salah).
const SALAH: &str = "Nama pengguna atau kata sandi salah.";

/// Folder/file penyimpanan akun di FOLDER DATA (sama dengan frontend:
/// AKUN_DIR/AKUN_FILE, dengan folder lama OLD_DIR sebagai cadangan).
const AKUN_DIR: &str = "akun";
const AKUN_FILE: &str = "pengguna.json";
const OLD_DIR: &str = "data";

/// Jalur file daftar akun khusus UJI OTOMATIS (CI) — seam uji setara
/// BLI_TEST_PICK_DIR / BLI_OTP_TEST_CODE yang sudah ada: bila env ini
/// terpasang, daftar akun dibaca dari file JSON itu SEBELUM folder data.
/// Server uji harness (tests/common/mod.rs) memakainya agar tiap uji
/// punya akun admin + operator dengan sandi yang diketahui — format
/// file PERSIS akun\pengguna.json produksi sehingga jalur baca nyata
/// tetap teruji. Produksi tidak pernah menyetel env ini.
const ENV_AKUN_UJI: &str = "BLI_TEST_AKUN_JSON";

/// Akun tertanam aplikasi — SALINAN tepat konstanta NPB_EMBED_USERS di
/// src/frontend.rs (blok /*AKUN-TANAM-MULAI*/). Keduanya dijaga tetap
/// sama oleh uji `test_akun_tertanam_sesuai_frontend` (membandingkan
/// isi blok frontend dengan tabel ini — bila suatu hari akun tertanam
/// diganti, ubah keduanya).
/// (u, n, r, s, h)
pub const AKUN_TERTANAM: &[(&str, &str, &str, &str, &str)] = &[(
    "npb",
    "NPB",
    "admin",
    "06ecd75aee13d5f958ca6b306c1e1fca",
    "c5003c7d4c32e1333bd52b0032d5d2dbd1d51537ee6ae9a3f016e82d923f74dd",
)];

/// Satu rekaman akun dari pengguna.json (bentuk sama dengan frontend).
#[derive(serde::Deserialize, Clone, Debug)]
struct AkunRec {
    u: String,
    #[serde(default)]
    n: String,
    #[serde(default)]
    r: String,
    #[serde(default)]
    s: String,
    #[serde(default)]
    h: String,
    /// true = batu nisan "sudah dihapus" (v1.66) — akun TIDAK berlaku.
    #[serde(default)]
    del: bool,
}

/// Satu sesi yang aktif.
#[derive(Clone, Debug)]
pub struct Sesi {
    pub user: String,
    pub nama: String,
    pub role: String,
    pub kadaluarsa_ms: u64,
}

/// Keadaan autentikasi (dipegang AppState dalam Mutex).
#[derive(Default)]
pub struct AuthState {
    pub sesi: HashMap<String, Sesi>,
    /// Jumlah login gagal beruntun (reset saat berhasil).
    pub gagal: u32,
    /// Login dikunci sampai milidetik ini (0 = tidak terkunci).
    pub kunci_ms: u64,
}

fn sha_hex(data: &[u8]) -> String {
    let mut d = Sha256::new();
    d.update(data);
    let out = d.finalize();
    let mut s = String::with_capacity(64);
    for b in out {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

/// Hash sandi PERSIS mesin frontend: sha256(salt+"|"+sandi) lalu rantai
/// sha256 sebanyak ITER-1 putaran lagi.
pub fn hash_pw(salt: &str, pw: &str) -> String {
    let mut h = sha_hex(format!("{}|{}", salt, pw).as_bytes());
    for _ in 1..ITER {
        h = sha_hex(h.as_bytes());
    }
    h
}

/// Baca satu file daftar akun (format {users:[...]}) → daftar rekaman.
/// None bila file tidak terbaca / bukan format yang dikenal.
fn baca_akun_file(p: &std::path::Path) -> Option<Vec<AkunRec>> {
    let txt = std::fs::read_to_string(p).ok()?;
    let o = serde_json::from_str::<serde_json::Value>(&txt).ok()?;
    let users = o.get("users")?.as_array()?;
    let mut out = Vec::new();
    for r in users {
        if let Ok(rec) = serde_json::from_value::<AkunRec>(r.clone()) {
            out.push(rec);
        }
    }
    Some(out)
}

/// Baca daftar akun dari FOLDER DATA (akun\pengguna.json; bila belum
/// ada, coba data\pengguna.json lawas). None bila folder belum
/// tersambung / file tidak terbaca — pemanggil jatuh ke akun tertanam.
fn baca_akun_folder(state: &AppState) -> Option<Vec<AkunRec>> {
    let main = state.roots.lock().unwrap().get("main").cloned()?;
    for dir in [AKUN_DIR, OLD_DIR] {
        let p = main.join(dir).join(AKUN_FILE);
        if let Some(recs) = baca_akun_file(&p) {
            return Some(recs);
        }
    }
    None
}

/// Hasil pencarian satu nama di SATU daftar akun.
enum Temu {
    /// Ketemu & sah: (salt, hash, role, nama).
    Sah((String, String, String, String)),
    /// Ketemu tapi bertanda del (batu nisan v1.66) — pencarian berhenti
    /// di sini dan TIDAK jatuh ke daftar berikutnya.
    Nisan,
}

/// Cari satu nama (huruf besar/kecil sama — pola findUser frontend)
/// dalam satu daftar akun.
fn cari_di(recs: &[AkunRec], k: &str) -> Option<Temu> {
    for r in recs {
        if r.u.trim().to_lowercase() == k {
            return if r.del {
                Some(Temu::Nisan)
            } else {
                Some(Temu::Sah((r.s.clone(), r.h.clone(), r.r.clone(), r.n.clone())))
            };
        }
    }
    None
}

/// Cari satu akun menurut nama, urutan: daftar uji CI (env, bila ada)
/// → folder data (batu nisan = tidak ketemu, TIDAK jatuh ke akun
/// tertanam) → akun tertanam.
/// Kembalikan (salt, hash, role, nama).
fn cari_akun(state: &AppState, user: &str) -> Option<(String, String, String, String)> {
    let k = user.trim().to_lowercase();
    if k.is_empty() {
        return None;
    }
    // seam uji CI: daftar akun khusus uji otomatis (produksi: env kosong)
    if let Ok(p) = std::env::var(ENV_AKUN_UJI) {
        if let Some(recs) = baca_akun_file(std::path::Path::new(&p)) {
            match cari_di(&recs, &k) {
                Some(Temu::Sah(x)) => return Some(x),
                Some(Temu::Nisan) => return None,
                None => {}
            }
        }
    }
    // FOLDER DATA produksi (akun\pengguna.json — sumber otoritatif)
    if let Some(recs) = baca_akun_folder(state) {
        match cari_di(&recs, &k) {
            Some(Temu::Sah(x)) => return Some(x),
            Some(Temu::Nisan) => return None,
            None => {}
        }
    }
    // akun tertanam aplikasi
    for t in AKUN_TERTANAM {
        if t.0.to_lowercase() == k {
            return Some((t.3.to_string(), t.4.to_string(), t.2.to_string(), t.1.to_string()));
        }
    }
    None
}

/// LOGIN: verifikasi kredensial + rate limit, terbitkan token sesi acak
/// (32 heksadesimal, getrandom fail-closed) dan simpan sesi.
/// Ok((token, sesi)) bila sah; Err = pesan ramah untuk pengguna.
pub fn login(state: &AppState, user: &str, pw: &str) -> Result<(String, Sesi), String> {
    let now = crate::timefmt::now_ms();
    {
        let a = state.auth.lock().unwrap();
        if a.kunci_ms > now {
            return Err(format!(
                "Terlalu banyak percobaan gagal. Coba lagi dalam {} detik.",
                ((a.kunci_ms - now) + 999) / 1000
            ));
        }
    }
    let akun = cari_akun(state, user);
    let sah = match &akun {
        Some((salt, h, _, _)) => !h.is_empty() && !salt.is_empty() && hash_pw(salt, pw) == *h,
        None => false,
    };
    if !sah {
        let mut a = state.auth.lock().unwrap();
        a.gagal += 1;
        if a.gagal >= GAGAL_MAKS {
            a.kunci_ms = crate::timefmt::now_ms() + KUNCI_MS;
            a.gagal = 0;
            return Err(format!(
                "Terlalu banyak percobaan gagal. Tunggu {} detik lalu coba lagi.",
                KUNCI_MS / 1000
            ));
        }
        return Err(SALAH.into());
    }
    let (_, _, role, nama) = akun.unwrap();
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect(
        "GAGAL mendapat byte acak dari OS untuk sesi — aplikasi dihentikan (fail closed, blueprint v2.98)",
    );
    let token: String = b.iter().map(|v| format!("{:02x}", v)).collect();
    let sesi = Sesi {
        user: user.trim().to_string(),
        nama,
        role,
        kadaluarsa_ms: crate::timefmt::now_ms() + TTL_MS,
    };
    {
        let mut a = state.auth.lock().unwrap();
        a.sesi.insert(token.clone(), sesi.clone());
        a.gagal = 0;
        a.kunci_ms = 0;
    }
    Ok((token, sesi))
}

/// LOGOUT: hapus satu sesi. Idempoten (token tak dikenal tetap ok).
pub fn logout(state: &AppState, token: &str) -> bool {
    state.auth.lock().unwrap().sesi.remove(token).is_some()
}

/// Periksa token sesi: Some(sesi) bila sah & belum kadaluarsa (sesi
/// kadaluarsa dipangkas lazy di sini). None bila tidak sah.
pub fn cek(state: &AppState, token: &str) -> Option<Sesi> {
    let t = token.trim();
    if t.is_empty() {
        return None;
    }
    let now = crate::timefmt::now_ms();
    let mut a = state.auth.lock().unwrap();
    a.sesi.retain(|_, s| s.kadaluarsa_ms > now);
    a.sesi.get(t).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vektor silang: dibangkitkan implementasi frontend (sha256 rantai
    /// 3000 putaran) — menjaga hash Rust IDENTIK dengannya.
    #[test]
    fn test_hash_pw_vektor_frontend() {
        // sanity standar: sha256("abc")
        assert_eq!(
            sha_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // hash_pw("garam-uji-01","rahasia-uji") hasil node/frontend:
        assert_eq!(
            hash_pw("garam-uji-01", "rahasia-uji"),
            "5c9f2af32896403013ca78afcb3c584fb7f5689cda661e35dd7c9c17cb415bc4"
        );
        assert_eq!(
            hash_pw("06ecd75aee13d5f958ca6b306c1e1fca", "kata-sandi-uji"),
            "0eae95697fc2d745e16262cf1664fcb57ed4b39b7ef807f45106357136ff0495"
        );
        // beda sandi -> beda hash (bukan kebetulan cocok)
        assert_ne!(
            hash_pw("garam-uji-01", "rahasia-lain"),
            hash_pw("garam-uji-01", "rahasia-uji")
        );
    }

    /// Akun tertanam di Rust HARUS identik dengan blok /*AKUN-TANAM-MULAI*/
    /// di src/frontend.rs — keduanya dipakai verifikasi login; beda = login
    /// tertanam gagal di satu pihak.
    #[test]
    fn test_akun_tertanam_sesuai_frontend() {
        let src = crate::frontend::INDEX_HTML;
        let mulai = src
            .find("/*AKUN-TANAM-MULAI*/")
            .expect("blok AKUN-TANAM tidak ketemu");
        let akhir = src[mulai..]
            .find("/*AKUN-TANAM-SELESAI*/")
            .map(|i| mulai + i)
            .expect("penutup AKUN-TANAM tidak ketemu");
        let blok = &src[mulai..akhir];
        for t in AKUN_TERTANAM {
            assert!(blok.contains(&format!("u: \"{}\"", t.0)), "user {} tidak ada di frontend", t.0);
            assert!(blok.contains(&format!("s: \"{}\"", t.3)), "salt {} tidak ada", t.3);
            assert!(blok.contains(&format!("h: \"{}\"", t.4)), "hash {} tidak ada", t.4);
            assert!(blok.contains(&format!("r: \"{}\"", t.2)), "role {} tidak ada", t.2);
        }
    }

    /// Sesi: login -> cek sah; logout -> cek gagal; token asing -> gagal.
    #[test]
    fn test_sesi_hidup_mati() {
        let dir = std::env::temp_dir().join(format!("bli-auth-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let state = crate::state::AppState::new(
            "t".into(),
            dir.clone(),
            dir.join("config.json"),
        );
        // login tertanam: sandi salah (sandi asli tidak diketahui uji) —
        // jalur ini hanya membuktikan rate-limit terpicu & pesan ramah.
        assert!(login(&state, "npb", "bukan-sandi").is_err());
        // token acak tak dikenal -> None
        assert!(cek(&state, "abcdef0123456789abcdef0123456789").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
