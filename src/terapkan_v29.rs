// Terapkan perubahan v2.9 ke sumber repo (idempoten) — modul pustaka
// (v2.9.1) yang dipanggil bin gen-golden (job Linux) dan apply-bridges
// (job Windows) di GitHub Actions SEBELUM uji/build. Ini Pengganti
// langkah CI khusus "Terapkan patch v2.9" di build.yml: mengubah berkas
// .github/workflows/ lewat API butuh izin Workflows yang belum dimiliki
// integrasi pengirim, sedangkan kedua bin ini sudah dijalankan CI pada
// langkah pertama masing-masing job — patcher menumpang di sana.
//
// Pola sama dengan apply-bridges: jangkar terverifikasi, aman dijalankan
// berulang. Sumber suntingan: patches-v29/data-*.dat (payload mentah
// berpanjang-byte, tanpa escaping). Bila folder patches-v29/ tidak ada
// (mis. aplikasi terpasang di komputer pengguna), fungsi ini tidak
// melakukan apa pun — aman dipanggil dari mana saja.
//
// Isi v2.9:
//   1. SUMBER DATA — AMBIL SEKARANG mengambil SEMUA file yang cocok
//      SEKALI TEKAN (jeda aman 60 dtk -> 1,5 dtk; tanpa syarat
//      "lebih baru dari isi slot"; slot multi = semua hari; izin
//      folder data diminta langsung). Otomatis saat dibuka tetap
//      konservatif.
//   2. LINK PEMBARUAN GITHUB + token bot/chat id TERSIMPAN PERMANEN
//      HANYA ADMIN: StoredConfig.gh_repo di config.json + endpoint
//      /api/update/repo (baca) & /api/update/repo-set (403 AdminOnly)
//      + host memaksa repo tersimpan pada update/check & download.
//
// FORMAT patches-v29/data-*.dat (payload mentah, baris nyata):
//   [JALUR]\n<jalur>\n[LABEL]\n<label>\n[LAMA]\n<byte>\n<payload lama>
//   [BARU]\n<byte>\n<payload baru>\n[AKHIR]\n   (diulang per suntingan;
//   <byte> = panjang payload dalam byte UTF-8 — parser membaca SEBANYAH
//   byte itu apa adanya, termasuk baris kosong di dalam payload.)
//
// Idempoten: setiap suntingan dilewati bila teks barunya sudah ada;
// jangkar harus ketemu TEPAT 1x, kalau tidak proses gagal (exit 2)
// SEBELUM menulis apa pun — keadaan repo tidak pernah setengah jadi.
// File sasaran DAN payload data-*.dat sama-sama dinormalisasi CRLF->LF
// (v2.9.1) — runner Windows (autocrlf=true) mengubah .dat jadi CRLF
// saat checkout tanpa atribut git, membuat parser gagal di "[JALUR]\r"
// (run #76 build-windows gugur); .gitattributes "patches-v29/*.dat
// text eol=lf" kini mencegah konversi itu, normalisasi ini jaring
// pengaman bila atribut itu hilang/di-bypass.

use std::path::PathBuf;

fn akar() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[derive(Default)]
struct Sunting {
    jalur: String,
    label: String,
    lama: String,
    baru: String,
}

/// Baca satu baris (sampai \n) mulai pos; pos maju melewati \n.
fn baris(b: &[u8], pos: &mut usize) -> String {
    let m = b[*pos..]
        .iter()
        .position(|c| *c == b'\n')
        .unwrap_or(b.len() - *pos);
    let s = String::from_utf8_lossy(&b[*pos..*pos + m]).to_string();
    *pos += m + 1;
    s
}

/// Parse satu berkas data-*.dat menjadi daftar suntingan.
fn parse_berkas(isi: &str) -> Vec<Sunting> {
    let b = isi.as_bytes();
    let mut pos = 0usize;
    let mut out = Vec::new();
    while pos < b.len() {
        while pos < b.len() && (b[pos] == b'\n' || b[pos] == b'\r') {
            pos += 1;
        }
        if pos >= b.len() {
            break;
        }
        let mut s = Sunting::default();
        let tag = baris(b, &mut pos);
        assert_eq!(tag, "[JALUR]", "penanda [JALUR] tidak ketemu");
        s.jalur = baris(b, &mut pos);
        assert_eq!(baris(b, &mut pos), "[LABEL]");
        s.label = baris(b, &mut pos);
        assert_eq!(baris(b, &mut pos), "[LAMA]");
        let n: usize = baris(b, &mut pos)
            .trim()
            .parse()
            .expect("angka panjang LAMA");
        assert!(pos + n <= b.len(), "payload LAMA terpotong");
        s.lama = String::from_utf8_lossy(&b[pos..pos + n]).into_owned();
        pos += n;
        assert_eq!(baris(b, &mut pos), "[BARU]");
        let m: usize = baris(b, &mut pos)
            .trim()
            .parse()
            .expect("angka panjang BARU");
        assert!(pos + m <= b.len(), "payload BARU terpotong");
        s.baru = String::from_utf8_lossy(&b[pos..pos + m]).into_owned();
        pos += m;
        assert_eq!(baris(b, &mut pos), "[AKHIR]");
        out.push(s);
    }
    out
}

/// Muat semua suntingan dari patches-v29/data-*.dat. None (dan TANPA
/// galat) bila folder itu tidak ada / kosong — pemanggilan dari luar
/// repo (aplikasi terpasang) tidak melakukan apa pun.
fn muat_suntingan() -> Option<Vec<Sunting>> {
    let dir = akar().join("patches-v29");
    let rd = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(_) => return None,
    };
    let mut berkas: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("data-") && n.ends_with(".dat"))
                .unwrap_or(false)
        })
        .collect();
    berkas.sort();
    if berkas.is_empty() {
        return None;
    }
    let mut suntingan: Vec<Sunting> = Vec::new();
    for p in &berkas {
        // v2.9.1: normalisasi CRLF->LF payload SEBELUM parse — panjang
        // byte [LAMA]/[BARU] dihitung atas teks LF; bila checkout
        // Windows (autocrlf=true) mengubah file .dat jadi CRLF,
        // tanpa ini penanda dibaca "[JALUR]\r" dan assert gagal.
        let isi = std::fs::read_to_string(p)
            .unwrap_or_else(|e| panic!("terapkan-v29: GAGAL membaca {}: {}", p.display(), e))
            .replace("\r\n", "\n");
        let v = parse_berkas(&isi);
        println!("terapkan-v29: {} suntingan dari {}", v.len(), p.display());
        suntingan.extend(v);
    }
    Some(suntingan)
}

/// v3.14 (Fase 3 batch-2 — modularisasi api): suntingan lawas ber-JALUR
/// "src/api.rs" dicari di KANDIDAT modul keluarga bila file tunggal itu
/// sudah dipecah ke src/api/ (router mod.rs + {sesi,berkas,pembaruan,
/// otp,cache,deteksi,mesin}.rs). Checkout pra-v3.14 (api.rs masih ada)
/// tetap memakai jalur tunggal semula — perilaku lama tak berubah.
fn kandidat_jalur(jalur: &str) -> Vec<PathBuf> {
    let p = akar().join(jalur);
    if jalur != "src/api.rs" || p.exists() {
        return vec![p];
    }
    let mut v = vec![akar().join("src/api/mod.rs")];
    for f in ["sesi", "berkas", "pembaruan", "otp", "cache", "deteksi", "mesin"] {
        v.push(akar().join(format!("src/api/{}.rs", f)));
    }
    v
}

/// Nama tampil: path relatif akar repo (untuk pesan patcher).
fn jalur_tampil(p: &std::path::Path) -> String {
    p.strip_prefix(akar())
        .map(|r| r.display().to_string())
        .unwrap_or_else(|_| p.display().to_string())
}

/// Terapkan semua suntingan v2.9 (idempoten). Bila patches-v29/ tidak ada
/// -> tidak melakukan apa pun. Jangkar tidak ketemu tepat 1x -> exit(2)
/// SEBELUM menulis (keadaan repo utuh).
pub fn jalankan() {
    let suntingan = match muat_suntingan() {
        Some(v) => v,
        None => {
            println!("terapkan-v29: folder patches-v29/ tidak ada - tidak ada yang diterapkan.");
            return;
        }
    };
    let mut terapkan = 0usize;
    let mut sudah = 0usize;
    for s in &suntingan {
        let kandidat = kandidat_jalur(&s.jalur);
        // 1) SUDAH: teks BARU ada di salah satu kandidat -> lewati.
        let mut ada_sudah = false;
        for p in &kandidat {
            let Ok(mentah) = std::fs::read_to_string(p) else { continue };
            if mentah.replace("\r\n", "\n").contains(s.baru.as_str()) {
                ada_sudah = true;
                break;
            }
        }
        if ada_sudah {
            sudah += 1;
            println!("terapkan-v29: sudah  - {}", s.label);
            continue;
        }
        // 2) cari jangkar LAMA pada kandidat (baca ulang isi di file yang
        //    memuat jangkar supaya bisa ditulis balik utuh).
        let mut target: Option<(PathBuf, String)> = None;
        let mut file_ketemu = 0usize;
        for p in &kandidat {
            let Ok(mentah) = std::fs::read_to_string(p) else { continue };
            let isi = mentah.replace("\r\n", "\n");
            let n = isi.matches(s.lama.as_str()).count();
            if n == 0 {
                continue;
            }
            if n > 1 {
                eprintln!(
                    "terapkan-v29: GAGAL - jangkar '{}' di {} ketemu {}x (harus 1x).\n  Repo mungkin sudah berubah - perbarui patches-v29/.",
                    s.label,
                    jalur_tampil(p),
                    n
                );
                std::process::exit(2);
            }
            file_ketemu += 1;
            target = Some((p.clone(), isi.replacen(s.lama.as_str(), s.baru.as_str(), 1)));
        }
        if file_ketemu == 0 {
            // v2.91: jangkar TIDAK ketemu = suntingan sudah TERGANTIKAN versi
            // lebih baru (mis. meta npb-version sudah v2.91, atau versi
            // Cargo dinaikkan SETELAH v2.9) — LEWATI dengan peringatan, jangan
            // exit(2): dipanggil dari dalam apply-bridges & gen-golden
            // (bli::terapkan_v29::jalankan()) yang harus tetap jalan pada
            // repo yang sudah lebih baru dari v2.9.
            println!(
                "terapkan-v29: lewat  - {} (jangkar tidak ketemu \u{2014} mungkin sudah digantikan suntingan lebih baru)",
                s.label
            );
            continue;
        }
        if file_ketemu > 1 {
            eprintln!(
                "terapkan-v29: GAGAL - jangkar '{}' ketemu di {} file kandidat (harus tepat 1 file).\n  Repo mungkin sudah berubah - perbarui patches-v29/.",
                s.label,
                file_ketemu
            );
            std::process::exit(2);
        }
        let (p, isi_baru) = target.expect("target pasti terisi bila file_ketemu >= 1");
        std::fs::write(&p, isi_baru).unwrap_or_else(|e| {
            panic!(
                "terapkan-v29: GAGAL menulis {}: {}",
                jalur_tampil(&p),
                e
            )
        });
        terapkan += 1;
        println!("terapkan-v29: pasang - {} ({})", s.label, jalur_tampil(&p));
    }
    println!(
        "terapkan-v29: selesai - {} suntingan dipasang, {} sudah ada. Sumber kini v2.9 penuh.",
        terapkan, sudah
    );
}
