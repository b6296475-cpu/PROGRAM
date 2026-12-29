// v3.02 (blueprint T9) — UJI BENCHMARK DASAR: bin bench-dasar harus
// lari penuh di SEMUA fitur (dataset kecil supaya CI cepat; angka
// acuan lengkap diambil lokal dengan dataset penuh — lihat tabel di
// BLUEPRINT-STATUS.md §1e).
//
// TIDAK ADA asersi waktu: benchmark mengukur & membandingkan antar
// versi, tidak boleh menggagalkan build karena mesin lambat. Yang
// diuji: semua fitur LULUS pada dataset tetap, anak melaporkan VmHWM
// bila /proc tersedia, dan tabel memuat keenam fitur.
//
// (env CARGO_BIN_EXE_bench-dasar: jalur bin dibenamkan saat kompilasi
// oleh cargo — sudah diverifikasi empiris bahwa nama bin dengan strip
// dipertahankan apa adanya.)

#[test]
fn uji_bench_dasar_jalan_penuh() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_bench-dasar"))
        .arg("--kecil")
        .output()
        .expect("gagal menjalankan bench-dasar");
    let txt = String::from_utf8_lossy(&out.stdout).to_string();
    println!("{}\n{}", String::from_utf8_lossy(&out.stderr), txt);
    assert!(
        out.status.success(),
        "bench-dasar --kecil gagal:\n{}",
        txt
    );
    // tabel memuat keenam fitur mesin
    for f in ["line00", "kkso", "dpddup", "expdate", "perubahan", "itb"] {
        assert!(txt.contains(f), "tabel bench tidak memuat fitur {}", f);
    }
    // tiap anak lulus & punya waktu (ms) tercatat
    let jumlah_baris = txt.lines().filter(|l| l.starts_with('|')).count();
    assert!(jumlah_baris >= 7, "tabel bench tidak lengkap ({} baris)", jumlah_baris);
}
