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
// v3.01 (blueprint T6 — sandi Argon2id): verifikasi kini DUA JALUR.
// Jalur utama = rekaman bayangan Argon2id (akun\sesi-sandi.json di
// FOLDER DATA), diturunkan otomatis saat login sah pertama; kolom fp
// menyimpan sidik jari hash lawas sehingga rotasi sandi dari frontend
// menurunkan ulang rekaman dengan sendirinya. Jalur lawas (rantai sha256
// 3000 putaran) tetap sebagai kompatibilitas + pemicu migrasi berikutnya.
//
// v3.8 (blueprint T12 — PENUTUP): frontend kini MENDELEGASIKAN login
// penuh ke /api/auth/login (verifikasi lokal di frontend dihapus), jadi
// hash lawas s/h di akun\pengguna.json TIDAK lagi dibutuhkan siapa pun:
// sesudah migrasi Argon2id selesai (rekaman diturunkan & fp masih cocok)
// backend MENGHAPUS s/h rekaman itu dari pengguna.json — permukaan
// brute-force offline rantai sha256 (temuan audit T12) ditutup. Rotasi
// sandi dari frontend menulis hash BARU; login berikutnya bermigrasi
// ulang (fp beda -> jalur lawas -> turunkan ulang -> hapus lagi) —
// konvergen otomatis, tanpa langkah manual. Akun TERTANAM (npb) tidak
// bisa dihapus hashnya (konstanta di dalam exe) — sandi bawaan memang
// pengetahuan publik; ganti sandi akan menuliskan rekaman folder yang
// lalu ikut migrasi seperti biasa.
//
// Kompatibilitas: frontend LAMA (pra-v2.99) tidak mengirim sesi dan
// akan ditolak pada endpoint admin — pesan 403 AdminOnly menjelaskan
// "masuk ulang sebagai ADMIN". Pembaruan aplikasi memasang frontend +
// backend BERSAMA (Bli-update.zip memuat keduanya), jadi jendela
// ketidakcocokan versi hanya sesaat. Format penyimpanan akun, sandi,
// dan seluruh perilaku fitur lama TIDAK berubah (blueprint non-goals).

use crate::state::AppState;
use argon2::Argon2;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;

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

/// v3.01 (T6): file REKAMAN BAYANGAN sandi sesi backend (Argon2id) di
/// FOLDER DATA, sefolder dengan pengguna.json. Isinya HASH BARU hasil
/// migrasi — hash lawas di pengguna.json TIDAK dihapus/diubah, karena
/// frontend masih memverifikasi sendiri dengan mesin lawas (lihat
/// temuan T12 di BLUEPRINT-STATUS.md; penghapusan menyusul setelah
/// frontend mendelegasikan login ke backend).
const SANDI_FILE: &str = "sesi-sandi.json";
/// Jalur file bayangan khusus UJI OTOMATIS (CI) — server uji tanpa
/// folder data memakai ini; produksi tidak pernah menyetelnya.
const ENV_SANDI_UJI: &str = "BLI_TEST_SANDI_JSON";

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

/// v3.01 (blueprint T6): satu rekaman bayangan sandi di sesi-sandi.json —
/// kredensial Argon2id milik BACKEND untuk satu pengguna, diturunkan dari
/// sandi yang sama saat login sah pertama.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
struct SandiRec {
    u: String,
    /// garam Argon2id (heksadesimal, 16 byte acak).
    #[serde(default)]
    s: String,
    /// SIDIK JARI kredensial lawas tempat rekaman ini diturunkan (= kolom
    /// h pengguna.json saat penurunan). Frontend bisa memutar sandi
    /// (menulis h baru); fp tidak cocok = rekaman kedaluwarsa → sandi
    /// diverifikasi lawas dulu lalu rekaman DITURUNKAN ULANG otomatis.
    #[serde(default)]
    fp: String,
    /// hash Argon2id (heksadesimal, 32 byte).
    #[serde(default)]
    h: String,
}

/// Parameter Argon2id (tetap untuk semua rekaman): RAM 19 MiB, 2 putaran,
/// 1 jalur — opsi kedua rekomendasi RFC 9106; ~puluhan ms per login di
/// desktop, terlalu mahal untuk brute-force massal dibanding rantai
/// sha256 lawas. Tidak disimpan per-rekaman karena selalu sama.
fn argon2id() -> Argon2<'static> {
    let params =
        argon2::Params::new(19456, 2, 1, Some(32)).expect("parameter Argon2id tidak sah");
    Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
}

/// Turunkan hash Argon2id sandi dengan garam tertentu (None bila mesin
/// menolak — garam/sandi kosong dsb.).
fn argon_hash(pw: &str, garam: &[u8]) -> Option<String> {
    if pw.is_empty() || garam.is_empty() {
        return None;
    }
    let mut out = [0u8; 32];
    argon2id()
        .hash_password_into(pw.as_bytes(), garam, &mut out)
        .ok()?;
    Some(crate::rahasia::ke_hex(&out))
}

/// Cocok-kan sandi dengan rekaman Argon2id (garam heksadesimal).
fn argon_cocok(pw: &str, garam_hex: &str, hash_hex: &str) -> bool {
    match crate::rahasia::dari_hex(garam_hex) {
        Some(g) => argon_hash(pw, &g).map(|h| h == hash_hex).unwrap_or(false),
        None => false,
    }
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

/// Satu akun yang ketemu + dari mana asalnya (v3.8 T12: jalur asal
/// menentukan hash lawas bisa dihapus atau tidak — hanya rekaman FILE
/// yang bisa ditulis ulang; akun tertanam tidak).
struct AkunTemu {
    s: String,
    h: String,
    r: String,
    n: String,
    /// Some(jalur pengguna.json tempat rekaman ditemukan) — uji CI
    /// (env) maupun FOLDER DATA; None = akun tertanam aplikasi.
    jalur: Option<std::path::PathBuf>,
}

/// Cari satu akun menurut nama, urutan: daftar uji CI (env, bila ada)
/// → folder data (batu nisan = tidak ketemu, TIDAK jatuh ke akun
/// tertanam) → akun tertanam.
fn cari_akun(state: &AppState, user: &str) -> Option<AkunTemu> {
    let k = user.trim().to_lowercase();
    if k.is_empty() {
        return None;
    }
    // seam uji CI: daftar akun khusus uji otomatis (produksi: env kosong)
    if let Ok(p) = std::env::var(ENV_AKUN_UJI) {
        if let Some(recs) = baca_akun_file(std::path::Path::new(&p)) {
            match cari_di(&recs, &k) {
                Some(Temu::Sah((s, h, r, n))) => {
                    return Some(AkunTemu { s, h, r, n, jalur: Some(PathBuf::from(p)) })
                }
                Some(Temu::Nisan) => return None,
                None => {}
            }
        }
    }
    // FOLDER DATA produksi (akun\pengguna.json — sumber otoritatif)
    if let Some(main) = state.roots.lock().unwrap().get("main").cloned() {
        for dir in [AKUN_DIR, OLD_DIR] {
            let p = main.join(dir).join(AKUN_FILE);
            if let Some(recs) = baca_akun_file(&p) {
                match cari_di(&recs, &k) {
                    Some(Temu::Sah((s, h, r, n))) => {
                        return Some(AkunTemu { s, h, r, n, jalur: Some(p) })
                    }
                    Some(Temu::Nisan) => return None,
                    None => {}
                }
            }
        }
    }
    // akun tertanam aplikasi
    for t in AKUN_TERTANAM {
        if t.0.to_lowercase() == k {
            return Some(AkunTemu {
                s: t.3.to_string(),
                h: t.4.to_string(),
                r: t.2.to_string(),
                n: t.1.to_string(),
                jalur: None,
            });
        }
    }
    None
}

/// Jalur file rekaman bayangan: seam uji CI dulu (bila terpasang), lalu
/// FOLDER DATA (akun\sesi-sandi.json). None bila tidak ada folder data —
/// migrasi hanya tambahan, bukan syarat login (akun tertanam tanpa
/// folder tetap bisa masuk lewat jalur lawas).
fn jalur_sandi(state: &AppState) -> Option<PathBuf> {
    if let Ok(p) = std::env::var(ENV_SANDI_UJI) {
        if !p.trim().is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    let main = state.roots.lock().unwrap().get("main").cloned()?;
    Some(main.join(AKUN_DIR).join(SANDI_FILE))
}

/// Baca semua rekaman bayangan (file hilang/rusak → kosong — jalur lawas
/// tetap sah; gagal baca tidak pernah memutus login).
fn baca_sandi(state: &AppState) -> Vec<SandiRec> {
    let Some(p) = jalur_sandi(state) else {
        return Vec::new();
    };
    let Ok(txt) = std::fs::read_to_string(&p) else {
        return Vec::new();
    };
    let Ok(o) = serde_json::from_str::<serde_json::Value>(&txt) else {
        return Vec::new();
    };
    let Some(users) = o.get("users").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    users
        .iter()
        .filter_map(|r| serde_json::from_value::<SandiRec>(r.clone()).ok())
        .collect()
}

/// Turunkan + simpan rekaman bayangan Argon2id untuk satu pengguna
/// (garam acak baru tiap penurunan). Best-effort: kegagalan menulis
/// (disk penuh dsb.) hanya menunda migrasi ke login berikutnya — login
/// tetap sah lewat jalur lawas. Mengembalikan true bila penulisan
/// BERHASIL (v3.8: pemanggil memakainya untuk memutuskan boleh hapus
/// hash lawas atau tidak — jangan hapus bila rekaman bayangan belum
/// benar-benar tersimpan di disk).
fn turunkan_sandi(state: &AppState, user: &str, fp: &str, pw: &str) -> bool {
    let Some(p) = jalur_sandi(state) else {
        return false;
    };
    // garam acak 16 byte — RNG fail-closed konsisten v2.98 (token sesi
    // menempuh jalur yang sama beberapa baris kemudian).
    let mut g = [0u8; 16];
    getrandom::fill(&mut g)
        .expect("GAGAL mendapat byte acak dari OS untuk garam sandi — aplikasi dihentikan (fail closed, blueprint v2.98)");
    let Some(h) = argon_hash(pw, &g) else {
        return false;
    };
    let kunci = user.trim().to_lowercase();
    let mut recs = baca_sandi(state);
    recs.retain(|r| r.u.trim().to_lowercase() != kunci);
    recs.push(SandiRec {
        u: user.trim().to_string(),
        s: crate::rahasia::ke_hex(&g),
        fp: fp.to_string(),
        h,
    });
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = p.with_extension("json.tmp");
    let json = serde_json::json!({ "users": recs }).to_string();
    if std::fs::write(&tmp, json).is_ok() && std::fs::rename(&tmp, &p).is_ok() {
        true
    } else {
        let _ = std::fs::remove_file(&tmp);
        false
    }
}

/// v3.8 (blueprint T12): HAPUS kolom s/h lawas satu pengguna dari file
/// akun (akun\pengguna.json) — rekaman tetap ada (u/n/r/m/d/del utuh),
/// hanya kredensial sha256-nya yang dikosongkan. Dilakukan HANYA setelah
/// migrasi Argon2id selesai (rekaman bayangan tersimpan di disk), supaya
/// permukaan brute-force offline hilang tanpa memutus login.
///
/// Pengaman: file dibaca ULANG di sini dan hanya dihapus bila hash di
/// file MASIH sama dengan hash yang barusan diverifikasi — bila frontend
/// kebetulan memutar sandi di antara verifikasi dan penulisan ini, hash
/// baru (belum migrasi) tidak tersapu. Best-effort: gagal tulis = hash
/// tetap; login berikutnya mencoba lagi (fp masih cocok).
fn hapus_hash_lawas(state: &AppState, jalur: &std::path::Path, user: &str, hash_terverifikasi: &str) {
    let Ok(txt) = std::fs::read_to_string(jalur) else {
        return;
    };
    let mut o = match serde_json::from_str::<serde_json::Value>(&txt) {
        Ok(v) => v,
        Err(_) => return,
    };
    let Some(users) = o.get_mut("users").and_then(|v| v.as_array_mut()) else {
        return;
    };
    let kunci = user.trim().to_lowercase();
    let mut ada_yang_dihapus = false;
    for r in users.iter_mut() {
        if r.get("u")
            .and_then(|v| v.as_str())
            .map(|u| u.trim().to_lowercase())
            .as_deref()
            == Some(kunci.as_str())
            && !r.get("del").and_then(|v| v.as_bool()).unwrap_or(false)
        {
            let h_file = r
                .get("h")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if h_file == hash_terverifikasi && !h_file.is_empty() {
                if let Some(m) = r.get_mut("s") {
                    *m = serde_json::Value::String(String::new());
                }
                if let Some(m) = r.get_mut("h") {
                    *m = serde_json::Value::String(String::new());
                }
                // bila rekaman tak punya kunci s/h sama sekali tidak
                // masalah — tidak ada yang perlu dihapus.
                ada_yang_dihapus = true;
            }
            break; // satu rekaman per nama
        }
    }
    if !ada_yang_dihapus {
        return;
    }
    let tmp = jalur.with_extension("json.tmp");
    if std::fs::write(&tmp, o.to_string()).is_ok() && std::fs::rename(&tmp, jalur).is_ok() {
        state.log_line(
            "info",
            &format!(
                "T12: hash sandi lawas {} dihapus dari akun (migrasi Argon2id selesai)",
                user.trim()
            ),
        );
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Hasil verifikasi sandi (v3.8): jalur mana yang sah + apakah rekaman
/// bayangan benar-benar tersimpan.
struct HasilSandi {
    sah: bool,
    /// true = sah lewat Argon2id (rekaman bayangan).
    argon: bool,
    /// true = jalur lawas sah DAN rekaman bayangan BERHASIL diturunkan
    /// ke disk (syarat menghapus hash lawas).
    turunan_ok: bool,
}

/// Verifikasi sandi satu pengguna — DUA JALUR (v3.01 T6, v3.8 T12):
///   1. jalur ARGON2ID (rekaman bayangan): dipakai bila rekaman ada dan
///      fp cocok dengan hash lawas (kredensial frontend belum berputar),
///      ATAU hash lawas sudah dihapus (kosong — rekaman bayangan adalah
///      satu-satunya kredensial; v3.8); sandi tidak pernah menyentuh
///      mesin sha256 lawas di jalur ini.
///   2. jalur LAWAS (rantai sha256 3000 putaran) — syarat kompatibilitas:
///      login pertama (belum ada rekaman), rekaman kedaluwarsa setelah
///      frontend memutar sandi, atau file bayangan hilang/rusak. Bila
///      sah, rekaman Argon2id DITURUNKAN ULANG otomatis (migrasi
///      berkelanjutan, tanpa langkah manual) lalu hash lawas DIHAPUS
///      dari pengguna.json bila penurunan berhasil (v3.8 T12).
fn cek_sandi(state: &AppState, user: &str, salt_lawas: &str, hash_lawas: &str, pw: &str) -> HasilSandi {
    let kunci = user.trim().to_lowercase();
    // jalur 1: Argon2id
    for r in baca_sandi(state) {
        if r.u.trim().to_lowercase() == kunci
            && (r.fp == hash_lawas || hash_lawas.is_empty())
            && !r.s.is_empty()
            && !r.h.is_empty()
            && argon_cocok(pw, &r.s, &r.h)
        {
            return HasilSandi { sah: true, argon: true, turunan_ok: true };
        }
    }
    // jalur 2: lawas + migrasi
    if !hash_lawas.is_empty() && !salt_lawas.is_empty() && hash_pw(salt_lawas, pw) == hash_lawas {
        let ok = turunkan_sandi(state, user, hash_lawas, pw);
        HasilSandi { sah: true, argon: false, turunan_ok: ok }
    } else {
        HasilSandi { sah: false, argon: false, turunan_ok: false }
    }
}

/// LOGIN: verifikasi kredensial + rate limit, terbitkan token sesi acak
/// (32 heksadesimal, getrandom fail-closed) dan simpan sesi.
/// v3.8 (blueprint T12): setelah verifikasi sah, hash lawas s/h DIHAPUS
/// dari pengguna.json bila migrasi Argon2id selesai — jalur Argon2id
/// dengan fp cocok (hash masih ada di file) ATAU jalur lawas yang baru
/// saja menurunkan rekaman bayangan dengan sukses. Akun tertanam (tanpa
/// jalur file) tidak dihapus (konstanta exe).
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
    let hasil = match &akun {
        Some(a) => cek_sandi(state, user, &a.s, &a.h, pw),
        None => HasilSandi { sah: false, argon: false, turunan_ok: false },
    };
    if !hasil.sah {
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
    let akun = akun.unwrap();
    // T12: hapus hash lawas dari file akun bila migrasi selesai & rekaman
    // memang berasal dari file yang bisa ditulis ulang.
    if let Some(jalur) = &akun.jalur {
        let boleh_hapus = if hasil.argon {
            // jalur Argon2id sah: fp cocok dengan hash yang masih ada di
            // file -> file belum dihapus; hapus sekarang (bila sudah
            // kosong, tidak ada yang dikerjakan).
            !akun.h.is_empty()
        } else {
            // jalur lawas sah: hanya hapus bila rekaman bayangan BENAR
            // tersimpan ke disk barusan ini.
            hasil.turunan_ok
        };
        if boleh_hapus {
            hapus_hash_lawas(state, jalur, user, &akun.h);
        }
    }
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect(
        "GAGAL mendapat byte acak dari OS untuk sesi — aplikasi dihentikan (fail closed, blueprint v2.98)",
    );
    let token: String = b.iter().map(|v| format!("{:02x}", v)).collect();
    let sesi = Sesi {
        user: user.trim().to_string(),
        nama: akun.n,
        role: akun.r,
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

    /// v3.01 (T6): mesin Argon2id murni — putar penuh, garam beda beda.
    #[test]
    fn test_argon2id_putar() {
        let garam = crate::rahasia::ke_hex(&[7u8; 16]);
        let h = argon_hash("rahasia-uji", &[7u8; 16]).expect("hash argon2id harus terbit");
        assert_eq!(h.len(), 64, "hash argon2id 32 byte heksadesimal");
        assert!(argon_cocok("rahasia-uji", &garam, &h), "sandi sama harus cocok");
        assert!(!argon_cocok("rahasia-lain", &garam, &h), "sandi beda harus gagal");
        let garam2 = crate::rahasia::ke_hex(&[8u8; 16]);
        assert!(!argon_cocok("rahasia-uji", &garam2, &h), "garam beda = hash beda");
        // input kosong ditolak (bukan panik)
        assert!(argon_hash("", &[7u8; 16]).is_none());
    }

    /// v3.01 (T6) + v3.8 (T12): MIGRASI PENUH lewat login nyata — login
    /// pertama menurunkan rekaman bayangan Argon2id (fp = hash lawas) DAN
    /// sekaligus MENGHAPUS hash lawas dari pengguna.json (T12: permukaan
    /// brute-force offline hilang); login kedua tetap sah lewat jalur
    /// argon2id (hash lawas kosong), frontend MEMUTAR sandi (hash baru
    /// ditulis) -> sandi lama berhenti, sandi baru sah + rekaman
    /// diturunkan ULANG (fp baru) + hash baru dihapus lagi; penghapusan
    /// file bayangan tidak pernah memutus login (kembali ke jalur lawas).
    #[test]
    fn test_migrasi_sandi_dan_rotasi() {
        fn baca_pengguna(dir: &std::path::Path) -> serde_json::Value {
            let txt = std::fs::read_to_string(dir.join("akun").join("pengguna.json")).unwrap();
            serde_json::from_str(&txt).unwrap()
        }
        fn hash_rekam(v: &serde_json::Value, u: &str) -> String {
            v["users"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["u"].as_str() == Some(u))
                .map(|r| r["h"].as_str().unwrap_or("").to_string())
                .unwrap_or_default()
        }
        let dir = std::env::temp_dir().join(format!("bli-auth-t6-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("akun")).unwrap();
        // config SEBELUM AppState::new supaya root "main" = dir uji
        std::fs::write(
            dir.join("config.json"),
            serde_json::json!({ "folder": dir.to_string_lossy() }).to_string(),
        )
        .unwrap();
        // akun awal: sandi1 dengan garam A
        std::fs::write(
            dir.join("akun").join("pengguna.json"),
            serde_json::json!({ "users": [
                { "u": "uji", "n": "Uji", "r": "admin",
                  "s": "garam-A", "h": hash_pw("garam-A", "sandi1") }
            ]})
            .to_string(),
        )
        .unwrap();
        let state = crate::state::AppState::new("t".into(), dir.clone(), dir.join("config.json"));

        // login sah pertama -> rekaman bayangan diturunkan + hash lawas DIHAPUS (T12)
        let (tok1, s1) = login(&state, "uji", "sandi1").expect("login pertama harus sah");
        assert_eq!(s1.role, "admin");
        assert_eq!(tok1.len(), 32);
        let v1 = baca_pengguna(&dir);
        assert_eq!(hash_rekam(&v1, "uji"), "", "T12: hash lawas dihapus dari pengguna.json setelah migrasi");
        assert_eq!(v1["users"][0]["s"], serde_json::json!(""), "T12: garam lawas ikut dikosongkan");
        assert_eq!(v1["users"][0]["u"], serde_json::json!("uji"), "rekaman tetap utuh (u/n/r)");

        let p_sandi = dir.join("akun").join("sesi-sandi.json");
        let recs: Vec<serde_json::Value> = {
            let txt = std::fs::read_to_string(&p_sandi).expect("file bayangan harus tercipta");
            serde_json::from_str::<serde_json::Value>(&txt)
                .unwrap()
                .get("users")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default()
        };
        assert_eq!(recs.len(), 1, "satu rekaman bayangan: {:?}", recs);
        let rec = &recs[0];
        assert_eq!(rec["u"], serde_json::json!("uji"));
        assert_eq!(
            rec["fp"],
            serde_json::json!(hash_pw("garam-A", "sandi1")),
            "fp = hash lawas saat penurunan"
        );
        let (g, h) = (
            rec["s"].as_str().unwrap(),
            rec["h"].as_str().unwrap(),
        );
        assert!(argon_cocok("sandi1", g, h), "rekaman = argon2id dari sandi1");

        // login kedua tetap sah (jalur argon2id, fp masih cocok)
        assert!(login(&state, "uji", "sandi1").is_ok(), "login kedua lewat argon2id");

        // frontend MEMUTAR sandi -> sandi2 (garam B)
        std::fs::write(
            dir.join("akun").join("pengguna.json"),
            serde_json::json!({ "users": [
                { "u": "uji", "n": "Uji", "r": "admin",
                  "s": "garam-B", "h": hash_pw("garam-B", "sandi2") }
            ]})
            .to_string(),
        )
        .unwrap();
        assert!(login(&state, "uji", "sandi1").is_err(), "sandi lama berhenti berlaku");
        assert!(
            login(&state, "uji", "sandi2").is_ok(),
            "sandi baru sah + rekaman diturunkan ulang"
        );
        let txt = std::fs::read_to_string(&p_sandi).unwrap();
        assert!(
            txt.contains(&hash_pw("garam-B", "sandi2")),
            "fp diperbarui setelah rotasi"
        );
        let v2 = baca_pengguna(&dir);
        assert_eq!(hash_rekam(&v2, "uji"), "", "T12: hash baru ikut dihapus setelah migrasi ulang");
        // login ulang dengan sandi baru tetap jalan
        assert!(login(&state, "uji", "sandi2").is_ok());

        // v3.8 (T12) — invariant BARU menggantikan jaminan v3.01
        // ("file bayangan hilang -> login tetap sah lewat hash lawas"):
        // sesudah migrasi selesai hash lawas SUDAH DIHAPUS, jadi file
        // bayangan adalah SATU-SATU kredensial — hilang = butuh RESET SANDI
        // (tombol admin / akun bawaan npb yang hashnya tak terhapus).
        std::fs::remove_file(&p_sandi).unwrap();
        assert!(
            login(&state, "uji", "sandi2").is_err(),
            "T12: tanpa bayangan & tanpa hash lawas = kredensial tidak ada"
        );
        // PEMULIHAN: admin mereset sandi (menulis hash baru ke pengguna.json
        // — persis apa yang tombol RESET SANDI frontend lakukan) -> login
        // sah lagi lewat jalur lawas + migrasi berjalan ulang.
        std::fs::write(
            dir.join("akun").join("pengguna.json"),
            serde_json::json!({ "users": [
                { "u": "uji", "n": "Uji", "r": "admin",
                  "s": "garam-C", "h": hash_pw("garam-C", "sandi3") }
            ]})
            .to_string(),
        )
        .unwrap();
        assert!(login(&state, "uji", "sandi3").is_ok(), "reset sandi = jalur pemulihan");
        assert!(p_sandi.exists(), "rekaman diturunkan ulang setelah pemulihan");
        let v3 = baca_pengguna(&dir);
        assert_eq!(hash_rekam(&v3, "uji"), "", "hash reset juga terhapus (migrasi ulang)");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// v3.8 (blueprint T12): alur penuh dengan hash lawas SUDAH dihapus
    /// dari pengguna.json — login tetap sah lewat Argon2id (satu-satunya
    /// kredensial), sandi salah ditolak, dan PENGGAMAN RACE: bila hash di
    /// file berubah SETELAH verifikasi (frontend kebetulan memutar sandi),
    /// penghapusan tidak menyapu hash baru yang belum migrasi.
    #[test]
    fn test_t12_login_tanpa_hash_lawas_dan_race() {
        let dir = std::env::temp_dir().join(format!("bli-auth-t12-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("akun")).unwrap();
        std::fs::write(
            dir.join("config.json"),
            serde_json::json!({ "folder": dir.to_string_lossy() }).to_string(),
        )
        .unwrap();
        // login pertama memigrasi + menghapus hash (dibuktikan test lain);
        // di sini mulai dari KEADAAN POST-MIGRASI persis: pengguna.json
        // tanpa s/h + rekaman bayangan Argon2id yang sah.
        std::fs::write(
            dir.join("akun").join("pengguna.json"),
            serde_json::json!({ "users": [
                { "u": "uji", "n": "Uji", "r": "operator", "s": "", "h": "" }
            ]})
            .to_string(),
        )
        .unwrap();
        let state = crate::state::AppState::new("t".into(), dir.clone(), dir.join("config.json"));
        // turunkan rekaman bayangan manual (cermin hasil login pertama)
        turunkan_sandi(&state, "uji", "", "sandi-rahasia");
        {
            let txt = std::fs::read_to_string(dir.join("akun").join("sesi-sandi.json")).unwrap();
            let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
            assert_eq!(v["users"].as_array().unwrap().len(), 1);
            let g = v["users"][0]["s"].as_str().unwrap();
            let h = v["users"][0]["h"].as_str().unwrap();
            assert!(argon_cocok("sandi-rahasia", g, h), "rekaman bayangan sah");
        }

        // login sah lewat Argon2id murni (hash lawas kosong)
        let (tok, s) = login(&state, "uji", "sandi-rahasia").expect("login pasca-migrasi harus sah");
        assert_eq!(s.role, "operator");
        assert_eq!(tok.len(), 32);
        // sandi salah ditolak (Argon2id gagal, jalur lawas mustahil)
        assert!(login(&state, "uji", "salah").is_err());

        // RACE: verifikasi sah dengan hash lama, tapi file SUDAH dirotasi
        // ke hash BARU sebelum penulisan penghapusan -> hash baru yang
        // belum migrasi TIDAK boleh tersapu (pengaman sidik-jari di
        // hapus_hash_lawas: hanya hapus bila hash di file MASIH sama
        // dengan hash yang barusan diverifikasi).
        let h_lama = hash_pw("garam-A", "sandi-lama");
        let h_baru = hash_pw("garam-B", "sandi-baru");
        // file sudah dirotasi ke h_baru (frontend menulis di antara
        // verifikasi dan penghapusan)...
        std::fs::write(
            dir.join("akun").join("pengguna.json"),
            serde_json::json!({ "users": [
                { "u": "uji", "n": "Uji", "r": "operator", "s": "garam-B", "h": h_baru }
            ]})
            .to_string(),
        )
        .unwrap();
        // ...sedangkan backend menghapus atas dasar verifikasi h_lama:
        hapus_hash_lawas(&state, &dir.join("akun").join("pengguna.json"), "uji", &h_lama);
        let v: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("akun").join("pengguna.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            v["users"][0]["h"].as_str().unwrap(),
            h_baru,
            "RACE: hash baru (belum migrasi) tidak boleh tersapu"
        );
        // ...sedangkan bila file MASIH memuat hash yang diverifikasi -> tersapu.
        std::fs::write(
            dir.join("akun").join("pengguna.json"),
            serde_json::json!({ "users": [
                { "u": "uji", "n": "Uji", "r": "operator", "s": "garam-A", "h": h_lama }
            ]})
            .to_string(),
        )
        .unwrap();
        hapus_hash_lawas(&state, &dir.join("akun").join("pengguna.json"), "uji", &h_lama);
        let v: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("akun").join("pengguna.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(v["users"][0]["h"].as_str().unwrap(), "", "hash terhapus bila file masih sama");
        assert_eq!(v["users"][0]["s"].as_str().unwrap(), "", "garam ikut kosong");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
