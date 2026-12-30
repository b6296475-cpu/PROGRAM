// v3.02 — BENCHMARK DASAR (blueprint Fase 0 temuan T9: "belum ada
// benchmark performa tertulis"). Menghasilkan ANGKA ACUAN waktu proses
// + peak RSS (VmHWM) per fitur pada DATASET UJI TETAP (deterministik,
// dibangkitkan LCG berbenih — bukan tanggal berjalan) — pintu masuk
// Fase 2 Performance: setiap perubahan performa di masa depan
// dibandingkan terhadap angka di BLUEPRINT-STATUS.md §1e.
//
// Cara pakai:
//   cargo run --bin bench-dasar           dataset penuh (30.000 baris)
//   cargo run --bin bench-dasar -- --kecil   dataset kecil (2.000 baris)
//
// Arsitektur INDUK/ANAK: tiap fitur dijalankan di PROSES SENDIRI
// (self-reinvocation "--anak <fitur>") supaya peak RSS VmHWM ANAK
// murni milik fitur itu — bukan tumpukan fitur sebelumnya (VmHWM
// tidak pernah turun). Anak mencetak SATU baris JSON ke stdout;
// induk mengumpulkan lalu mencetak tabel markdown.
//
// Yang diukur: baca masukan wire (parse) + jalankan mesin, SEKALI
// per fitur — bukan rata-rata beberapa putaran (dataset besar sudah
// cukup lama; benchmark bandingkan-versi, bukan mikro-detik).
// HASIL dicek jumlah byte-nya ("hasil_byte") supaya compiler tidak
// bisa membuang pekerjaan mesin.
//
// Batas yang disadari (jujur): angka profil DEV (cargo test, opt-
// level 1) — bukan rilis. Ini konsisten lintas versi karena CI selalu
// menjalankan profil yang sama; angka absolut lebih besar dari rilis
// namun PERBANDINGAN antar versi tetap bermakna. Mesin uji berbeda
// (lokal vs runner CI) memberi angka berbeda — catat lingkungan di
// samping tabel. Tidak ada asersi waktu: benchmark mengukur, tidak
// menggagalkan build karena mesin lambat.

use serde_json::{json, Value};
use std::time::Instant;

const BARIS_BESAR: usize = 30_000;
const BARIS_KECIL: usize = 2_000;
const FITUR: [&str; 6] = ["line00", "kkso", "dpddup", "expdate", "perubahan", "itb"];

/// LCG deterministik (tetap, berbenih) — dataset uji TIDAK berubah
/// antar-jalankan supaya angka acuan bisa dibandingkan.
struct Rng(u64);
impl Rng {
    fn new() -> Self {
        Rng(0x424C_4930_3032_3030)
    }
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    /// angka acak 0..batas
    fn acak(&mut self, batas: u32) -> u32 {
        (self.next() as u32) % batas.max(1)
    }
}

/// PRDCD 8 digit (putar di kisaran terbatas supaya mesin menemui
/// pengulangan PLU — realistis: LPP/mstx nyata memang mengulang PLU).
fn plu(mutasi: usize) -> String {
    format!("{:08}", (mutasi % 50_000) + 1)
}

/// Baca peak RSS proses ini (VmHWM, KB) dari /proc — hanya Linux/CI.
/// None di platform tanpa /proc (angka waktu tetap sah).
fn vmhwm_kb() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    s.lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|v| v.trim().split_whitespace().next().and_then(|n| n.parse().ok()))
}

/* ================= generator dataset tetap ================= */

fn minor_csv(n: usize) -> String {
    let mut s = String::from("PLU,PLANOGRAM,TYPE_RAK,FRACTION,MINOR_TOKO\r\n");
    let mut r = Rng::new();
    let tipe = ["TDKPICK", "NONRAK", "PAKET"];
    for i in 0..n {
        s.push_str(&format!(
            "{},{:03}-{},,{},{}\r\n",
            plu(i),
            r.acak(20) + 1,
            tipe[r.acak(3) as usize],
            r.acak(4) + 1,
            r.acak(9) + 1
        ));
    }
    s
}

fn lpp_csv(n: usize) -> String {
    let mut s = String::from("PLU,DESC2,PTAG,QTY_LPP,G034,G139,G251\r\n");
    let mut r = Rng::new();
    let ptag = ["Y", "R", "E", "N", "D"];
    for i in 0..n {
        s.push_str(&format!(
            "{},PRODUK UJI {},{},{},{},{},{}\r\n",
            plu(i),
            i,
            ptag[r.acak(5) as usize],
            r.acak(10),
            r.acak(9),
            r.acak(9),
            r.acak(9)
        ));
    }
    s
}

fn hrgbeli_csv(n: usize) -> String {
    let mut s = String::from("PRDCD,KDSB,FRAC\r\n");
    let mut r = Rng::new();
    for i in 0..n {
        s.push_str(&format!(
            "{},{:02},{:03}\r\n",
            plu(i),
            r.acak(40) + 1,
            r.acak(4)
        ));
    }
    s
}

fn daftar_plu(n: usize) -> String {
    let mut s = String::from("PLU\n");
    for i in 0..n {
        s.push_str(&format!("{}\n", plu(i)));
    }
    s
}

/// Daftar PLU berjarak tetap (rm: tiap ke-10, fokus: tiap ke-25) —
/// laporan expdate realistis (RM/fokus memang SUBSET produk, bukan semua).
fn daftar_plu_berjarak(n: usize, jarak: usize) -> String {
    let mut s = String::from("PRDCD\n");
    for i in (0..n).step_by(jarak) {
        s.push_str(&format!("{}\n", plu(i)));
    }
    s
}

fn ketplu_csv(n: usize) -> String {
    let mut s = String::from("PLU,KETERANGAN\r\n");
    for i in 0..n {
        s.push_str(&format!("{},KET UJI {}\r\n", plu(i), i));
    }
    s
}

fn mstx_csv(n: usize) -> String {
    let mut s = String::from("GUDANG,RTYPE,TOKO,PRDCD,QTY,TANGGAL1\r\n");
    let mut r = Rng::new();
    for i in 0..n {
        s.push_str(&format!(
            "DC,Y,G034,{},{},11/13/2025\r\n",
            plu(i),
            r.acak(9) + 1
        ));
    }
    s
}

fn masterdc_kkso_csv(n: usize) -> String {
    let mut s = String::from("PRDCD,CAT_COD,ACOST,LCOST,FRAC,LT\r\n");
    let mut r = Rng::new();
    let lt = ["A", "B", "C"];
    for i in 0..n {
        s.push_str(&format!(
            "{},{},{},{},{},{}\r\n",
            plu(i),
            10000 + r.acak(50000),
            100 + r.acak(9000),
            80 + r.acak(8000),
            r.acak(3) + 1,
            lt[r.acak(3) as usize]
        ));
    }
    s
}

fn disp_kkso_csv(n: usize) -> String {
    let mut s = String::from("LINE,RAK,SHELF,CELL,SUBCELL,PLU,QTY\r\n");
    let mut r = Rng::new();
    for i in 0..n {
        s.push_str(&format!(
            "{},{},{},{},{:02},{},{}\r\n",
            r.acak(90) + 1,
            r.acak(3) + 1,
            r.acak(3) + 1,
            r.acak(2) + 1,
            r.acak(4) + 1,
            plu(i),
            r.acak(9)
        ));
    }
    s
}

fn dd_csv(n: usize) -> String {
    let mut s = String::from("LINE,RAK,SHELF,CELL,SUBCELL,PLU,NAMA,ID_DPD\r\n");
    let mut r = Rng::new();
    for i in 0..n {
        // ID_DPD diulang & kadang kosong — dedup mesin punya kerja nyata
        let id = if r.acak(5) == 0 { String::new() } else { format!("{}", r.acak(50) + 1) };
        s.push_str(&format!(
            "{},{},{},{},{},{},PRODUK {},{}\r\n",
            r.acak(90) + 1,
            r.acak(10) + 1,
            1,
            1,
            1,
            plu(i),
            i,
            id
        ));
    }
    s
}

fn sto_expdate_csv(n: usize) -> String {
    let mut s = String::from("LINE,RAK,SHELF,CELL,SUBCELL,PRDCD,NAMA,C1,C2,QTY,C3,C4,C5,C6,EXP_DATE\r\n");
    let mut r = Rng::new();
    // LINE = kunci yang TERPETAKAN zona di pspq (01/11/12/13/34) supaya
    // baris tidak tersaring zona-NR (laporan RM memang buang NR); tanggal
    // exp DISEBAR (kadaluarsa-lewat, segera, sedang, jauh) supaya laporan
    // punya kerja output nyata — bukan cuma pemindaian.
    let line = ["01", "11", "12", "13", "34"];
    let thn = [2025, 2025, 2026, 2027];
    for i in 0..n {
        s.push_str(&format!(
            "{},{},{},{},{},{},PRODUK {},x,y,{},a,b,c,d,{}/0{}/{}\r\n",
            line[r.acak(5) as usize],
            1,
            1,
            1,
            1,
            plu(i),
            i,
            r.acak(9),
            r.acak(9) + 1,
            r.acak(9) + 1,
            thn[r.acak(4) as usize]
        ));
    }
    s
}

fn disp_expdate_csv(n: usize) -> String {
    let mut s = String::from("LINE,RAK,SHELF,CELL,SUBCELL,PRDCD,NAMA,C1,C2,QTY,C3,C4,EXP_DATE\r\n");
    let mut r = Rng::new();
    let line = ["01", "11", "12", "13", "34"];
    let thn = [2025, 2025, 2026, 2027];
    for i in 0..n {
        s.push_str(&format!(
            "{},{},{},{},{},{},PRODUK {},x,y,{},a,b,{}/0{}/{}\r\n",
            line[r.acak(5) as usize],
            1,
            1,
            1,
            1,
            plu(i),
            i,
            r.acak(9),
            r.acak(9) + 1,
            r.acak(9) + 1,
            thn[r.acak(4) as usize]
        ));
    }
    s
}

fn umur_csv(n: usize) -> String {
    let mut s = String::from("PRDCD,DESC,UMR,KET,TURNPJG\r\n");
    let mut r = Rng::new();
    let umr = ["3 BULAN", "10 HARI", "6 BULAN", ""];
    for i in 0..n {
        s.push_str(&format!(
            "{},PRODUK {},{},catatan,{} HARI\r\n",
            plu(i),
            i,
            umr[r.acak(4) as usize],
            r.acak(30) + 1
        ));
    }
    s
}

fn lpp_expdate_csv(n: usize) -> String {
    let mut s = String::from("DIVISI,DEPT,KATEGORI,PRDCD,DESC2,PTAG,QTY_LPP,PUTPICK,SELISIH\r\n");
    let mut r = Rng::new();
    let ptag = ["Y", "R", "E", "N", "D"];
    for i in 0..n {
        // TANPA spasi sebelum PRDCD: mesin memotong kolom ke 8 char
        // SEBELUM rtrim — spasi depan membuat kunci join tak pernah cocok.
        s.push_str(&format!(
            "D1,01,K{},{},PRODUK {},{},{},{},{}\r\n",
            r.acak(9) + 1,
            plu(i),
            i,
            ptag[r.acak(5) as usize],
            r.acak(10),
            r.acak(5),
            r.acak(10) as i64 - 5
        ));
    }
    s
}

/// TRNH (format tests/itb_flow.rs::tulis_trnh — kolom RECD..MIN31 + TGLUPD).
fn trnh_csv(n: usize, hari: (u32, u32), tglupd: &str) -> String {
    let mut header: Vec<String> = ["RECID", "DIV", "LT", "RAK", "BAR", "PRDCD"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for i in 1..=31u32 {
        let n = format!("{:02}", i);
        header.push(format!("STOCK{}", n));
        header.push(format!("TAG{}", n));
        header.push(format!("STOT{}", n));
        header.push(format!("MAX{}", n));
        header.push(format!("MIN{}", n));
    }
    header.push("TGLUPD".to_string());
    let mut s = String::from(&header.join(","));
    s.push_str("\r\n");
    let mut r = Rng::new();
    for i in 0..n {
        let mut baris: Vec<String> = Vec::with_capacity(header.len());
        baris.push((i + 1).to_string());
        baris.push("01".to_string());
        baris.push(format!("LT{}", r.acak(9) + 1));
        baris.push("1".to_string());
        baris.push("1".to_string());
        baris.push(plu(i));
        for h in 1..=31u32 {
            if h >= hari.0 && h <= hari.1 {
                baris.push(format!("{}", r.acak(8) + 1)); // stock ada stok
            } else {
                baris.push(String::new());
            }
            baris.push(String::new()); // TAG
            baris.push(String::new()); // STOT
            baris.push(String::new()); // MAX
            baris.push(String::new()); // MIN
        }
        baris.push(tglupd.to_string());
        s.push_str(&baris.join(","));
        s.push_str("\r\n");
    }
    s
}

/// MASTERDC (format tests/itb_flow.rs::tulis_mdc — 29 kolom).
fn mdc_itb_csv(n: usize) -> String {
    let mut s = String::from("PRDCD,DESC2,LT,RAK,BAR,CELL,KDSB,MINOR,BRG_AKTIF,ACOST,LCOST,PTAG,FRAC,JTD,PKM,SLS1,SLS2,SLS3,AVG,STOCK_DCI,STOCK_DCS,TOT_STOCK,KETER1,KETER,REORDER,PALET,PO,BPB,SL\r\n");
    let mut r = Rng::new();
    for i in 0..n {
        let mut baris = format!("{},{},LT{}", plu(i), format!("PRODUK {}", i), r.acak(9) + 1);
        baris.push_str(",1,2,3,S01,4,Y,");
        baris.push_str(&format!("{},", 100 + r.acak(9000)));
        baris.push_str("800,P1,1,5,10,8,6,8,20,10,30,OK,ACTIVE,2,4,5,3,2");
        s.push_str(&baris);
        s.push_str("\r\n");
    }
    s
}

/// CSV prd (P_COLS gen-golden) untuk fitur PERUBAHAN.
fn prd_perubahan_csv(n: usize) -> String {
    let mut s = String::from("plu,diskripsi,lokasi,type,kdsb,ptag,frac,minor_toko,qty_lpp\r\n");
    let mut r = Rng::new();
    let tipe = ["TDKPICK", "NONRAK", "PAKET"];
    let ptag = ["Y", "R", "E", "N", "D"];
    for i in 0..n {
        s.push_str(&format!(
            "{},PRODUK {},{},,{:02},{},{},{},{}\r\n",
            plu(i),
            i,
            tipe[r.acak(3) as usize],
            r.acak(40) + 1,
            ptag[r.acak(5) as usize],
            r.acak(4) + 1,
            r.acak(9) + 1,
            r.acak(10)
        ));
    }
    s
}

/* ================= pelari per fitur ================= */

/// Jalankan SATU fitur; kembalikan (baris_data, ms, hasil_byte).
fn jalankan_fitur(nama: &str, n: usize) -> Result<(usize, f64, u64), String> {
    let t0 = Instant::now();
    let baris = n;
    let hasil: u64;
    match nama {
        "line00" => {
            let inp = bli::convert::Line00Input {
                minor: bli::convert::NamedText { name: "Minor.csv".into(), text: minor_csv(n) },
                lpp: bli::convert::NamedText { name: "Lpp.csv".into(), text: lpp_csv(n) },
                hrgbeli: bli::convert::NamedText { name: "hrgbeli.csv".into(), text: hrgbeli_csv(n) },
                pluline00_text: Some(daftar_plu(n)),
                ketplu_text: Some(ketplu_csv(n)),
                tanggal: bli::convert::Tgl { d: 5, m: 12, y: 2026 },
                base_label: "[BENCH]".into(),
            };
            let out = bli::convert::process_line00(&inp).map_err(|e| e.message)?;
            hasil = out.files.iter().map(|f| f.name.len() as u64 + f.data.len() as u64).sum();
        }
        "kkso" => {
            // v3.6 (Fase 2): cermin jalur produksi — pohon JSON permintaan
            // di-DROP sebelum mesin jalan (idem api_kkso_process).
            let parsed = {
                let inp = json!({
                    "tanggal": "13/11/2025",
                    "mstx": [
                        { "name": "MSTXHG11A.CSV", "text": mstx_csv(n), "lastModified": null },
                        { "name": "MSTXHG11B.CSV", "text": mstx_csv(n / 2), "lastModified": null },
                    ],
                    "lpp": lpp_csv(n),
                    "disp": disp_kkso_csv(n),
                    "masterdc": { "kind": "csv", "text": masterdc_kkso_csv(n) },
                    "stor": { "kind": "csv", "text": "PRDCD,QTY\n00000001,10\n00000002,5\n" },
                    "virtual": "LOKASI\n11.2.1.1.01\nTABLOK\n11.3.1.1.01\n"
                });
                let p = bli::kkso::input_from_value(&inp, "20251124").map_err(|m| m)?;
                drop(inp);
                p
            };
            let out = bli::kkso::kkso_run(&parsed).map_err(|e| e.message)?;
            // v3.6 (Fase 2): jalur produksi — serialisasi langsung tanpa pohon Value
            hasil = out.to_json().len() as u64;
        }
        "dpddup" => {
            let out = bli::dpddup::dd_process(&dd_csv(n), "ListingPlanogram_131125.csv")?;
            // v3.5 (Fase 2): jalur produksi — serialisasi langsung tanpa pohon Value
            hasil = out.to_json().len() as u64;
        }
        "expdate" => {
            let mdc: Vec<Value> = (0..n)
                .map(|i| json!({ "PRDCD": plu(i), "KDSB": format!("SB-{:02}", i % 40 + 1), "FRAC": 1, "CAT_COD": format!("{}", 10000 + (i % 50000)) }))
                .collect();
            let inp = json!({
                "tanggal": "20/11/2025",
                "lpp": lpp_expdate_csv(n),
                "umur": umur_csv(n),
                "storage": sto_expdate_csv(n),
                "disp": disp_expdate_csv(n),
                "masterdc": mdc,
                "pspq": [["01","01"],["11","02"],["12","02"],["13","03"],["34","18"],["00","NR"],["99","NR"]],
                "rm": daftar_plu_berjarak(n, 10),
                "fokus": daftar_plu_berjarak(n, 25),
            });
            // v3.6 (Fase 2): cermin jalur produksi — pohon JSON permintaan
            // di-DROP sebelum mesin jalan (idem api_expdate_process).
            let parsed = {
                let p = bli::expdate::input_from_value(&inp).map_err(|m| m)?;
                drop(inp);
                p
            };
            let out = bli::expdate::exp_run(&parsed).map_err(|e| e.message)?;
            // v3.6 (Fase 2): jalur produksi — serialisasi langsung tanpa pohon Value
            hasil = out.to_json().len() as u64;
        }
        "perubahan" => {
            // folder main/output/<bulan>/prdDD.csv tetap (mode AUTO,
            // tanpa SUMBER) — cermin layout gen-golden.
            let root = std::env::temp_dir().join(format!("bench-perubahan-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let main = root.join("main");
            let src = root.join("src");
            std::fs::create_dir_all(&src).map_err(|e| e.to_string())?;
            for d in 1..=6 {
                let p = main.join("output").join("2612").join(format!("prd0{}.csv", d));
                std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
                std::fs::write(&p, prd_perubahan_csv(n)).map_err(|e| e.to_string())?;
            }
            let p = main.join("output").join("2611").join("prd30.csv");
            std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(&p, prd_perubahan_csv(n)).map_err(|e| e.to_string())?;
            std::fs::write(main.join("output").join("line00.csv"), daftar_plu(n))
                .map_err(|e| e.to_string())?;
            let inp = bli::perubahan::PerubahanInput {
                mod_key: "frac".into(),
                tanggal: bli::convert::Tgl { d: 5, m: 12, y: 2026 },
                main: &main,
                src: &src,
                main_display: "[BENCH]".into(),
                folder_mode: "auto".into(),
                custom_root: String::new(),
                minor_text: None,
                minor_name: None,
                sumber_desc: Default::default(),
                sumber_qty: Default::default(),
                sumber_loaded: false,
            };
            let out = bli::perubahan::run(&inp).map_err(|e| e.message)?;
            hasil = (out.plu_count + out.final_count + out.files_read.max(0) as usize) as u64;
            let _ = std::fs::remove_dir_all(&root);
        }
        "itb" => {
            let inp = bli::itb::ItbInput {
                trnh1: Some(bli::itb::TabSrc::Csv(trnh_csv(n, (1, 6), "20261107"))),
                trnh2: Some(bli::itb::TabSrc::Csv(trnh_csv(n, (7, 31), "20261107"))),
                masterdc: Some(bli::itb::TabSrc::Csv(mdc_itb_csv(n))),
                ketplu: None,
            };
            let out = bli::itb::itb_run(&inp).map_err(|e| e.message)?;
            hasil = (out.main_csv.len() + out.history_csv.len()) as u64;
        }
        _ => return Err(format!("fitur tidak dikenal: {}", nama)),
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    Ok((baris, ms, hasil))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let kecil = args.iter().any(|a| a == "--kecil");

    // Jumlah baris dataset TETAP per fitur. ITB dipatok 10.000 pada mode
    // penuh (paling berat: 155 kolom x 2 file TRNH + 31 hari stok per
    // produk) supaya benchmark keseluruhan tetap cepat; lainnya 30.000.
    // Angka ini BAGIAN dari definisi benchmark — mengubahnya mengganti
    // baseline (catat ulang tabel di BLUEPRINT-STATUS.md bila diubah).
    let n = |fitur: &str| -> usize {
        if kecil {
            BARIS_KECIL
        } else if fitur == "itb" {
            10_000
        } else {
            BARIS_BESAR
        }
    };

    // ---- MODE ANAK: jalankan satu fitur, cetak JSON, keluar ----
    if let Some(i) = args.iter().position(|a| a == "--anak") {
        let nama = args.get(i + 1).cloned().unwrap_or_default();
        match jalankan_fitur(&nama, n(&nama)) {
            Ok((baris, ms, hasil)) => {
                println!(
                    "{}",
                    json!({ "ok": true, "fitur": nama, "baris": baris, "ms": (ms * 10.0).round() / 10.0, "vmhwm_kb": vmhwm_kb(), "hasil_byte": hasil })
                );
            }
            Err(e) => {
                println!("{}", json!({ "ok": false, "fitur": nama, "error": e }));
                std::process::exit(1);
            }
        }
        return;
    }

    // ---- MODE INDUK: satu anak per fitur, kumpulkan, cetak tabel ----
    eprintln!(
        "bench-dasar: dataset tetap (LCG berbenih) — umum {} baris, ITB {}, profil DEV",
        n("kkso"),
        n("itb")
    );
    eprintln!("catatan: angka indikatif untuk perbandingan antar versi (lihat BLUEPRINT-STATUS.md 1e)\n");
    let mut baris_json: Vec<Value> = Vec::new();
    let mut semua_ok = true;
    for f in FITUR {
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        cmd.arg("--anak").arg(f);
        if kecil {
            cmd.arg("--kecil");
        }
        let out = cmd.output().expect("gagal menjalankan anak bench");
        let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let v: Value = serde_json::from_str(txt.lines().last().unwrap_or("{}"))
            .unwrap_or_else(|_| json!({ "ok": false, "fitur": f, "error": "balasan anak bukan JSON" }));
        if !v["ok"].as_bool().unwrap_or(false) {
            semua_ok = false;
            eprintln!("GAGAL {}: {}", f, v["error"].as_str().unwrap_or("?"));
        }
        baris_json.push(v);
    }
    println!("| Fitur | Baris data | Waktu proses (ms) | Peak RSS VmHWM (KB) | Hasil (byte) |");
    println!("|---|---|---|---|---|");
    for v in &baris_json {
        println!(
            "| {} | {} | {} | {} | {} |",
            v["fitur"].as_str().unwrap_or("?"),
            v["baris"].as_i64().unwrap_or(0),
            v["ms"].as_f64().unwrap_or(0.0),
            v["vmhwm_kb"].as_i64().map(|x| x.to_string()).unwrap_or_else(|| "n/a".into()),
            v["hasil_byte"].as_i64().unwrap_or(0)
        );
    }
    if !semua_ok {
        std::process::exit(1);
    }
}
