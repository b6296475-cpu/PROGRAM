// tanda-manifest — alat CI (workflow Rilis) untuk menyusun dan
// MENANDATANGANI dist/MANIFEST.json (v3.11, blueprint T8).
//
// Pemakaian (CI, Linux job rilis; urutan:
//   tanda-manifest <dist_dir> <versi> <commit_sha>
// menghasilkan <dist_dir>/MANIFEST.json berisi versi, SHA-256 tiap
// file di dist/ (kecuali MANIFEST.json sendiri), commit sumber, dan
// tanda tangan HMAC-SHA256 atas manifest kanon.
//
// KUNCI: kunci ditanam di src/manifest.rs (KUNCI) — sama yang dipakai
// aplikasi saat verifikasi. Penggantian kunci = ubah konstanta di
// manifest.rs + workflow, lalu rilis.

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 3 {
        eprintln!("pemakaian: tanda-manifest <dist_dir> <versi> <commit_sha>");
        std::process::exit(2);
    }
    let dir = Path::new(&args[0]);
    let versi = args[1].trim().trim_start_matches('v').to_string();
    let commit = args[2].trim().to_string();
    let mut files: Vec<bli::manifest::FileMan> = Vec::new();
    let mut nama: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.filter_map(|e| e.ok()) {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let n = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            if n.eq_ignore_ascii_case("MANIFEST.json") {
                continue; // jangan tandatangani manifest sendiri
            }
            nama.push(n);
        }
    }
    nama.sort();
    for n in &nama {
        let b = std::fs::read(dir.join(n)).unwrap_or_default();
        files.push(bli::manifest::FileMan {
            nama: n.clone(),
            sha: bli::manifest::sha256_hex(&b),
        });
    }
    if files.is_empty() {
        eprintln!("tidak ada file di {} — dist belum tersusun?", dir.display());
        std::process::exit(1);
    }
    let m = bli::manifest::Manifest { versi, files, commit };
    let tanda = bli::manifest::tandatangani(&m);
    let berkas = bli::manifest::BerkasManifest { manifest: m, tanda };
    let jalur = dir.join("MANIFEST.json");
    std::fs::write(&jalur, berkas.ke_json()).expect("gagal menulis MANIFEST.json");
    println!("MANIFEST.json ditandatangani: {}", jalur.display());
}
