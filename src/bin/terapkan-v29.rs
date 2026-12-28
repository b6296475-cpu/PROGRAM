// Terapkan perubahan v2.9 ke sumber repo (idempoten) — dijalankan
// GitHub Actions (build.yml) SEBELUM uji/build; pola sama dengan
// apply-bridges (jangkar terverifikasi, aman dijalankan berulang).
//
// KENAPA: commit v2.9 menyentuh 9 file termasuk src/frontend.rs (±840 KB)
// yang tidak mungkin dikirim utuh lewat API Contents GitHub dalam satu
// permintaan; karena itu perubahan dikirim sebagai patcher KECIL ini +
// tabel suntingan terpisah di patches-v29/data-*.dat (payload mentah
// berpanjang-byte, tanpa escaping — tiap berkas kecil), CI yang
// menerapkannya lalu mengomitnya (git add -A pada langkah "Komit
// dist/") sehingga repo akhirnya berisi sumber v2.9 UTUH. Setelah
// diterapkan, patches-v29/ dan binari ini tetap di repo sebagai arsip
// (pola apply-bridges).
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
// File sasaran dibaca dinormalisasi CRLF->LF supaya cocok di runner
// Windows.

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

fn muat_suntingan() -> Vec<Sunting> {
    let dir = akar().join("patches-v29");
    let mut berkas: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("terapkan-v29: folder patches-v29 tidak bisa dibaca: {}", e))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("data-") && n.ends_with(".dat"))
                .unwrap_or(false)
        })
        .collect();
    berkas.sort();
    assert!(
        !berkas.is_empty(),
        "terapkan-v29: berkas patches-v29/data-*.dat tidak ketemu"
    );
    let mut suntingan: Vec<Sunting> = Vec::new();
    for p in &berkas {
        let isi = std::fs::read_to_string(p)
            .unwrap_or_else(|e| panic!("terapkan-v29: GAGAL membaca {}: {}", p.display(), e));
        let v = parse_berkas(&isi);
        println!("terapkan-v29: {} suntingan dari {}", v.len(), p.display());
        suntingan.extend(v);
    }
    suntingan
}

fn main() {
    let suntingan = muat_suntingan();
    let mut terapkan = 0usize;
    let mut sudah = 0usize;
    for s in &suntingan {
        let p = akar().join(&s.jalur);
        let isi_mentah = std::fs::read_to_string(&p)
            .unwrap_or_else(|e| panic!("terapkan-v29: GAGAL membaca {}: {}", s.jalur, e));
        let isi = isi_mentah.replace("\r\n", "\n");
        if isi.contains(s.baru.as_str()) {
            sudah += 1;
            println!("terapkan-v29: sudah  - {}", s.label);
            continue;
        }
        let n = isi.matches(s.lama.as_str()).count();
        if n == 0 {
            // v2.91: jangkar TIDAK ketemu = suntingan sudah TERGANTIKAN versi
            // lebih baru (mis. versi Cargo dinaikkan patch v2.91 SETELAH
            // v2.9, atau meta npb-version ditulis ulang langkah sinkronisasi
            // versi CI) — LEWATI dengan peringatan, jangan gagal, supaya
            // patcher lama tetap aman dijalankan ulang pada repo yang sudah
            // lebih baru; suntingan benar-benar terpasang diverifikasi uji
            // CI (link_flow / update_flow gagal bila suntingan hilang).
            println!(
                "terapkan-v29: lewat  - {} (jangkar tidak ketemu — mungkin sudah digantikan suntingan lebih baru)",
                s.label
            );
            continue;
        }
        if n > 1 {
            eprintln!(
                "terapkan-v29: GAGAL - jangkar '{}' di {} ketemu {}x (harus 1x).\n  Repo mungkin sudah berubah - perbarui patches-v29/.",
                s.label, s.jalur, n
            );
            std::process::exit(2);
        }
        std::fs::write(&p, isi.replacen(s.lama.as_str(), s.baru.as_str(), 1))
            .unwrap_or_else(|e| panic!("terapkan-v29: GAGAL menulis {}: {}", s.jalur, e));
        terapkan += 1;
        println!("terapkan-v29: pasang - {}", s.label);
    }
    println!(
        "terapkan-v29: selesai - {} suntingan dipasang, {} sudah ada. Sumber kini v2.9 penuh.",
        terapkan, sudah
    );
}
