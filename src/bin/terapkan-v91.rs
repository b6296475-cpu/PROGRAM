// Terapkan perubahan v2.91 ke sumber repo (idempoten) — dijalankan
// GitHub Actions (build.yml) SEBELUM uji/build, SETELAH terapkan-v29.
// Pola sama dengan terapkan-v29/apply-bridges: patcher kecil + tabel
// suntingan di patches-v91/data-*.dat (frontend ±846 KB mustahil dikirim
// utuh lewat API GitHub dalam satu permintaan), CI yang menerapkannya
// lalu mengomitnya (git add -A pada langkah "Komit dist/") sehingga repo
// akhirnya berisi sumber v2.91 UTUH.
//
// Isi v2.91:
//   1. SUMBER DATA — TANGGAL UPLOAD pada baris slot diganti TANDA CENTANG
//      HIJAU yang hilang sendiri 1 jam setelah upload (permintaan pemilik:
//      "tanggal upload pada sumber data diganti dengan tanda centang hijau
//      yang dimana akan hilang setelah 1 jam"); waktu upload tetap tercatat
//      di tabel CATATAN. Interval pemangkas sangat ringan (30 detik,
//      tanpa render ulang grid).
//   2. PEMBARUAN EXE — replace_exe kini lolos LINTAS PERANGKAT (EXDEV):
//      rename ke folder cadangan yang berada di drive berbeda kini
//      ber-cadangan copy+remove (perbaikan bug pembaruan menyeluruh).
//   3. terapkan-v29.rs — jangkar 0x TIDAK lagi mematikan patcher lama
//      (suntingan yang sudah digantikan versi lebih baru dilewati) supaya
//      CI bisa menjalankan ulang patcher v2.9 pada repo yang sudah v2.91.
//
// FORMAT patches-v91/data-*.dat sama dengan patches-v29 (lihat kepala
// terapkan-v29.rs): [JALUR]/[LABEL]/[LAMA]/<byte>/payload/[BARU]/<byte>/
// payload/[AKHIR] — payload mentah berpanjang-byte UTF-8.
//
// Idempoten: suntingan dilewati bila teks BARUnya sudah ada (terpasang);
// bila teks LAMAnya tidak ketemu sama sekali, suntingan dianggap sudah
// digantikan versi lebih baru dan DILEWATI dengan catatan (bukan gagal);
// jangkar yang ketemu >1x tetap gagal (exit 2) sebelum menulis apa pun.
// File sasaran dinormalisasi CRLF->LF supaya cocok di runner Windows.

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
    let dir = akar().join("patches-v91");
    let mut berkas: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("terapkan-v91: folder patches-v91 tidak bisa dibaca: {}", e))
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
        "terapkan-v91: berkas patches-v91/data-*.dat tidak ketemu"
    );
    let mut suntingan: Vec<Sunting> = Vec::new();
    for p in &berkas {
        // v2.91.1: normalisasi CRLF->LF payload SEBELUM parse — panjang
        // byte [LAMA]/[BARU] dihitung atas teks LF. Jaring pengaman yang
        // sama dengan terapkan-v29 (v2.9.1): .gitattributes "eol=lf"
        // mencegah konversi checkout, tapi berkas bisa tetap ber-CRLF
        // bila ditulis/diunggah dari Windows tanpa atribut — tanpa ini
        // parser menerima "[JALUR]\r" dan gugur di runner Windows.
        let isi = std::fs::read_to_string(p)
            .unwrap_or_else(|e| panic!("terapkan-v91: GAGAL membaca {}: {}", p.display(), e))
            .replace("\r\n", "\n");
        let v = parse_berkas(&isi);
        println!("terapkan-v91: {} suntingan dari {}", v.len(), p.display());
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
            .unwrap_or_else(|e| panic!("terapkan-v91: GAGAL membaca {}: {}", s.jalur, e));
        let isi = isi_mentah.replace("\r\n", "\n");
        if isi.contains(s.baru.as_str()) {
            sudah += 1;
            println!("terapkan-v91: sudah  - {}", s.label);
            continue;
        }
        let n = isi.matches(s.lama.as_str()).count();
        if n == 0 {
            println!(
                "terapkan-v91: lewat  - {} (jangkar tidak ketemu \u{2014} mungkin sudah digantikan suntingan lebih baru)",
                s.label
            );
            continue;
        }
        if n > 1 {
            eprintln!(
                "terapkan-v91: GAGAL - jangkar '{}' di {} ketemu {}x (harus 1x).\n  Repo mungkin sudah berubah - perbarui patches-v91/.",
                s.label, s.jalur, n
            );
            std::process::exit(2);
        }
        std::fs::write(&p, isi.replacen(s.lama.as_str(), s.baru.as_str(), 1))
            .unwrap_or_else(|e| panic!("terapkan-v91: GAGAL menulis {}: {}", s.jalur, e));
        terapkan += 1;
        println!("terapkan-v91: pasang - {}", s.label);
    }
    println!(
        "terapkan-v91: selesai - {} suntingan dipasang, {} sudah ada. Sumber kini v2.91 penuh.",
        terapkan, sudah
    );
}
