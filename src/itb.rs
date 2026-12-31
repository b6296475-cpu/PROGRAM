// Mesin ITEM TIDAK BERGERAK native (v1.90) — port 1:1 dari modul Python
// item_tidak_bergerak.py (aplikasi lama), spesifikasi perilaku dibekukan oleh
// scripts/test_item_tidak_bergerak.py + _v2.py + test_nan_stock.py +
// test_tgl_dinamis.py dari zip referensi pengguna.
//
// Fitur: deteksi stock stagnan ("Stuck 28/14/7/3 Hari") dari file TRNH.
//   - TRNH1  : stock01-06 = stok H-6 s.d H-1 (H-1 = kolom STOCK06).
//   - TRNH2  : stock07-31 = stok H-31 s.d H-7.
//   - MASTERDC (CSV/DBF): desc (DESC2), frac, acost, ptag, jtd, lt
//     (lt masterdc MENANG; fallback lt TRNH1 bila kosong — koreksi user).
//   - ketplu.csv (struktur plu,ket — v2.6): kolom depo berisi NILAI KET
//     dari ketplu (bukan lagi hanya "Y"/"N" — koreksi pemilik: "program
//     aslinya ada [nilainya] di kolom depo"); PLU tidak ada di ketplu ->
//     "DRY" (v3.21 — permintaan pemilik: "keterangan n ... ganti dengan
//     dry"; dulu "N"); ket kosong -> "Y" (penanda keanggotaan).
//   - TGLUPD (kolom trnh1, format YYYYMMDD / YYYY-MM-DD / DD/MM/YYYY) ->
//     tanggal proses; H-1 = tgl-1, H-3 = tgl-3 (dinamis, mapping kolom tetap).
//
// Keluaran (kolom persis sesuai koreksi user — tanpa stock01-31, tanpa type):
//   - UTAMA 12 kolom: prdcd,desc,frac,acost,ptag,stock06,stock04,gross,
//     kriteria,jtd,lt,depo — hanya baris kriteria non-kosong DAN ptag != R
//     (case-insensitive) DAN lt bukan 0 (v3.21 — permintaan pemilik: "untuk
//     lt 0 jangan ditampilkan dilaporan"; history tetap memuat semua PLU).
//     gross = acost * stock06 (acost kosong -> 0), ditulis TERFORMAT
//     pemisah ribuan (v3.21: "gross nya tidak dirapikan atau diberi koma" —
//     fmt_num_id: 5000 -> "5.000").
//   - HISTORY 41 kolom: prdcd,desc,frac,acost,ptag,stock01..stock31,gross,
//     kriteria,jtd,lt,depo — SEMUA PLU (tanpa filter).
//
// Quirk yang dijaga (bug Python yang sudah diperbaiki di referensi):
//   - cell stock KOSONG -> 0 (NaN-safe; dulu "cannot convert float NaN to
//     integer" — test_nan_stock.py membuktikan fix).
//   - run stuck mundur KRONOLOGIS: stock06,05,04,03,02,01 lalu 31,30..07
//     ("URUTAN_STUCK baru" — cell kosong di stock31 memutus run lebih dulu
//     daripada stock07; test_nan_stock AAA4).
//   - ambang kriteria: run >= 28 -> "Stuck 28 Hari"; >= 14 -> "Stuck 14
//     Hari"; >= 7 -> "Stuck 7 Hari"; >= 3 -> "Stuck 3 Hari"; run < 3 -> "".
//   - stock06 <= 0 -> dilewati ("", 0) — bukan stuck.
//   - tidak pernah ada string "nan" di keluaran (bug lt NaN Python).
//   - depo ketplu dicocokkan LEWAT NORMALISASI PLU (v2.5): penyimpanan
//     permanen ketplu aplikasi (data\ketplu.csv / api.ketpluText) menormalkan
//     PLU — nol di depan dibuang ("0021234" -> "21234") dan huruf kecil —
//     sementara PRDCD TRNH mentah. Tanpa normalisasi kedua sisi, PLU ber-nol
//     depan TIDAK PERNAH cocok sehingga depo selalu "N" — inilah sebab hasil
//     kolom depo dulu BEDA dengan program Python (yang membaca ketplu.csv
//     mentah). PLU yang sama (apapun bentuk nol depannya) kini cocok seperti
//     program Python.
//
// v2.6 (koreksi pemilik "hanya tertulis y dan n di kolom depo sedangkan
// program aslinya ada [nilainya]"): ketplu dibaca sebagai PETA plu->ket
// (struktur plu,ket) dan kolom depo kini berisi NILAI KET dari ketplu —
// persis keluaran program aslinya. PLU tidak ada di ketplu -> "DRY"
// (v3.21 — dulu "N"); ket kosong -> "Y" (penanda keanggotaan). Upload
// ketplu kini bisa LANGSUNG
// dari fitur ITB (frontend v2.6) ataupun lewat penyimpanan permanen
// LINE00 (data\ketplu.csv / api.ketpluText) — keduanya struktur plu,ket.

use crate::convert::{csv_join, csv_line, read_csv_stream};
use crate::jsutil::{civil_from_days, days_from_civil, fmt_num_id, js_num_string, parse_dbf, DbfTable};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

/// Sumber tabel: teks CSV atau byte DBF (sama dengan TabSrc kkso).
#[derive(Clone)]
pub enum TabSrc {
    Csv(String),
    Dbf(Vec<u8>),
}

pub struct ItbInput {
    pub trnh1: Option<TabSrc>,
    pub trnh2: Option<TabSrc>,
    pub masterdc: Option<TabSrc>,
    pub ketplu: Option<String>,
}

pub struct ItbError {
    pub message: String,
    pub log: Vec<String>,
}

pub struct InfoTgl {
    pub tgl_proses: String, // YYYY-MM-DD
    pub h1: String,
    pub h3: String,
}

pub struct ItbOutput {
    pub log: Vec<String>,
    pub main_csv: String,
    pub history_csv: String,
    pub n_stuck: BTreeMap<String, usize>,
    pub info_tgl: Option<InfoTgl>,
    pub stats: Map<String, Value>,
}

/// Normalisasi PLU/PRDCD untuk pencocokan depo ketplu (v2.5) — sama dengan
/// api.normPlu di halaman: trim; bila murni angka, buang nol di depan (min.
/// "0"); selain itu huruf kecil. Ketplu permanen aplikasi sudah dalam bentuk
/// normal sementara PRDCD TRNH bisa mentah — kedua sisi dinormalkan supaya
/// PLU yang sama tetap cocok (persis perilaku program Python yang membaca
/// ketplu.csv mentah).
fn norm_plu(s: &str) -> String {
    let t = s.trim();
    if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
        let stripped = t.trim_start_matches('0');
        if stripped.is_empty() {
            "0".to_string()
        } else {
            stripped.to_string()
        }
    } else {
        t.to_lowercase()
    }
}

impl ItbOutput {
    pub fn to_value(&self) -> Value {
        let mut v = Map::new();
        v.insert("mainCsv".into(), json!(self.main_csv));
        v.insert("historyCsv".into(), json!(self.history_csv));
        v.insert(
            "nStuck".into(),
            Value::Object(
                self.n_stuck
                    .iter()
                    .map(|(k, x)| (k.clone(), json!(x)))
                    .collect(),
            ),
        );
        v.insert(
            "infoTgl".into(),
            match &self.info_tgl {
                Some(t) => json!({
                    "tglProses": t.tgl_proses,
                    "h1": t.h1,
                    "h3": t.h3,
                }),
                None => Value::Null,
            },
        );
        v.insert("stats".into(), Value::Object(self.stats.clone()));
        Value::Object(v)
    }
}

fn err<T>(log: &mut Vec<String>, msg: String) -> Result<T, ItbError> {
    Err(ItbError {
        message: msg,
        log: std::mem::take(log),
    })
}

// ================= tabel DBF (materialisasi) + akses kolom berindeks =================

/// v3.4 (Fase 2 blueprint, optimasi ITB) — dua lapis perbaikan:
///
/// 1. Jalur CSV kini SEPENUHNYA STREAMING lewat `read_csv_stream`
///    (CsvDictIter v2.4): indeks kolom dicari SEKALI per file lalu tiap
///    baris diekstrak HANYA untuk sel yang dipakai mesin (PRDCD/PLU, LT,
///    TGLUPD, STOCK rentang; desc/frac/acost/ptag/jtd masterdc; PLU/KET
///    ketplu) — file TRNH 155 kolom x 10 ribu baris x 2 file TIDAK pernah
///    dimaterialisasi. Sebelumnya `csv_rows` membangun SATU HashMap per
///    baris berisi SEMUA kolom (kunci String dialokasi ulang tiap baris)
///    DI ATAS hasil `read_csv_auto` yang juga mematerialisasi peta per
///    barisnya — jutaan alokasi kunci + dua salinan isi file hidup
///    bersamaan (puncak RSS 554 MB & ~1,8 dtk — tabel 1e).
/// 2. Hasil bagian TRNH tidak lagi di-clone() utuh dua kali.
///
/// TabRows kini HANYA untuk jalur DBF (parse_dbf memang mematerialisasi);
/// representasinya matriks berindeks — tanpa HashMap per baris.
/// Semantik sel identik dengan lawas: kolom tak ada / baris pendek -> ""
/// (NStr Python); nama duplikat -> kemunculan TERAKHIR menang (cermin
/// insert-terakhir-menang peta lawas).
struct TabRows {
    colidx: HashMap<String, usize>, // nama UPPERCASE -> indeks kolom
    rows: Vec<Vec<String>>,         // nilai per baris (urut kolom asli)
}

impl TabRows {
    /// Semantik find_col lawas (kandidat berurutan, trim + tanpa peduli
    /// besar huruf, nama duplikat: TERAKHIR menang) — versi indeks.
    fn find_col(&self, candidates: &[&str]) -> Option<usize> {
        for c in candidates {
            if let Some(&i) = self.colidx.get(&c.trim().to_uppercase()) {
                return Some(i);
            }
        }
        None
    }
}

fn dbf_rows(t: &DbfTable) -> TabRows {
    let mut colidx = HashMap::with_capacity(t.fields.len());
    for (i, f) in t.fields.iter().enumerate() {
        // duplikat nama (tak lazim di DBF): TERAKHIR menang (cermin peta lawas)
        colidx.insert(f.name.to_uppercase(), i);
    }
    let mut rows = Vec::with_capacity(t.records.len());
    for r in &t.records {
        let v: Vec<String> = t
            .fields
            .iter()
            .map(|f| match r.get(&f.name) {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => js_num_string(n.as_f64().unwrap_or(0.0)),
                Some(Value::Bool(b)) => b.to_string(),
                _ => String::new(),
            })
            .collect();
        rows.push(v);
    }
    TabRows { colidx, rows }
}

/// _to_num Python (NaN-safe): cell kosong / bukan angka -> 0.
fn to_num(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return 0.0;
    }
    // "nan" / "NaN" string dari file lama juga -> 0 (bukan NaN f64)
    match crate::convert::try_float(t) {
        Some(f) if f.is_finite() => f,
        _ => 0.0,
    }
}

// ================= hitung_stuck =================

/// URUTAN_STUCK baru (kronologis mundur dari H-1):
/// stock06 (H-1), stock05..stock01 (H-2..H-6), stock31 (H-7) .. stock07 (H-31).
const URUTAN_STUCK: [usize; 31] = [
    6, 5, 4, 3, 2, 1, 31, 30, 29, 28, 27, 26, 25, 24, 23, 22, 21, 20, 19, 18, 17, 16, 15, 14, 13,
    12, 11, 10, 9, 8, 7,
];

/// Klasifikasi stuck. stocks berindeks 1..=31 (indeks 0 tak dipakai).
/// Kembalikan (label kriteria, panjang run).
pub fn hitung_stuck(stocks: &[f64; 32]) -> (String, usize) {
    let v = stocks[6];
    if v <= 0.0 {
        return (String::new(), 0);
    }
    let mut run = 0usize;
    for &i in URUTAN_STUCK.iter() {
        if stocks[i] == v {
            run += 1;
        } else {
            break;
        }
    }
    let lbl = if run >= 28 {
        "Stuck 28 Hari"
    } else if run >= 14 {
        "Stuck 14 Hari"
    } else if run >= 7 {
        "Stuck 7 Hari"
    } else if run >= 3 {
        "Stuck 3 Hari"
    } else {
        ""
    };
    (lbl.to_string(), run)
}

// ================= TGLUPD dinamis =================

fn valid_ymd(y: i32, m: u32, d: u32) -> bool {
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return false;
    }
    // validasi kalender riil lewat roundtrip days_from_civil/civil_from_days
    let z = days_from_civil(y as i64, m as i64, d as i64);
    let s = civil_from_days(z);
    let yy: i32 = s[0..4].parse().unwrap_or(0);
    let mm: u32 = s[4..6].parse().unwrap_or(0);
    let dd: u32 = s[6..8].parse().unwrap_or(0);
    yy == y && mm == m && dd == d
}

fn ymd_str(y: i32, m: u32, d: u32) -> String {
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// _baca_tglupd Python: teks TGLUPD -> (tgl_proses, H-1, H-3) "YYYY-MM-DD".
/// Format: YYYYMMDD, YYYY-MM-DD (atau YYYY/MM/DD), DD/MM/YYYY (atau DD-MM-YYYY).
/// Kosong / "nan" / tak valid -> None.
fn baca_tglupd(s: &str) -> Option<(String, String, String)> {
    let t = s.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("nan") || t.eq_ignore_ascii_case("none") {
        return None;
    }
    let only: String = t.chars().filter(|c| c.is_ascii_digit()).collect();
    let (y, m, d) = if only.len() == 8 && t.len() == 8 {
        // YYYYMMDD murni
        let y: i32 = t[0..4].parse().ok()?;
        let m: u32 = t[4..6].parse().ok()?;
        let d: u32 = t[6..8].parse().ok()?;
        (y, m, d)
    } else if only.len() == 8 {
        // ada pemisah: YYYY-MM-DD bila bagian pertama 4 digit, lainnya DD/MM/YYYY
        let bag: Vec<&str> = t.split(['-', '/']).collect();
        if bag.len() == 3 {
            if bag[0].len() == 4 {
                let y: i32 = bag[0].parse().ok()?;
                let m: u32 = bag[1].parse().ok()?;
                let d: u32 = bag[2].parse().ok()?;
                (y, m, d)
            } else {
                let d: u32 = bag[0].parse().ok()?;
                let m: u32 = bag[1].parse().ok()?;
                let y: i32 = bag[2].parse().ok()?;
                (y, m, d)
            }
        } else {
            return None;
        }
    } else {
        return None;
    };
    if !valid_ymd(y, m, d) {
        return None;
    }
    let z = days_from_civil(y as i64, m as i64, d as i64);
    let parse = |zz: i64| -> String {
        let s = civil_from_days(zz);
        let yy: i32 = s[0..4].parse().unwrap_or(0);
        let mm: u32 = s[4..6].parse().unwrap_or(1);
        let dd: u32 = s[6..8].parse().unwrap_or(1);
        ymd_str(yy, mm, dd)
    };
    Some((ymd_str(y, m, d), parse(z - 1), parse(z - 3)))
}

// ================= mesin utama =================

#[derive(Clone)]
struct TrnhRow {
    prdcd: String,
    lt: String,
    stocks: [f64; 32], // terisi sesuai bagian file (trnh1: 1..6, trnh2: 7..31)
}

/// Indeks kolom TRNH yang dipakai mesin — dicari SEKALI per file
/// (bukan per baris seperti peta lawas).
struct TrnhIdx {
    prdcd: Option<usize>,
    lt: Option<usize>,
    tglupd: Option<usize>,
    stock: [Option<usize>; 32], // 1..=31 terpakai (indeks 0 sengaja kosong)
}

/// `f` = pencari kolom: CsvDictIter::find_col (CSV streaming) atau
/// TabRows::find_col (DBF materialisasi) — semantik kandidat berurutan.
fn trnh_idx(mut f: impl FnMut(&[&str]) -> Option<usize>) -> TrnhIdx {
    let mut stock = [None; 32];
    for i in 1..=31usize {
        let nm = format!("STOCK{:02}", i);
        stock[i] = f(&[&nm]);
    }
    TrnhIdx {
        prdcd: f(&["PRDCD", "PLU"]),
        lt: f(&["LT"]),
        tglupd: f(&["TGLUPD"]),
        stock,
    }
}

/// Ekstraksi SATU baris TRNH -> TrnhRow (dipakai jalur CSV streaming dan
/// DBF). `tglupd` menerima kandidat TGLUPD sah pertama (persis lawas:
/// baris dengan sel kosong/"nan" dilewati). Kolom tak ada / baris pendek
/// -> nilai "" (NStr Python); PRDCD kosong -> baris dilewati.
fn trnh_row(
    r: &[String],
    idx: &TrnhIdx,
    range_lo: usize,
    range_hi: usize,
    tglupd: &mut Option<String>,
) -> Option<TrnhRow> {
    let prdcd = match idx.prdcd {
        Some(i) => r.get(i).map(|s| s.trim()).unwrap_or(""),
        None => "",
    };
    if prdcd.is_empty() {
        return None;
    }
    let mut stocks = [0.0f64; 32];
    for i in range_lo..=range_hi {
        if let Some(ix) = idx.stock[i] {
            // baris pendek: sel tak ada -> stok tetap 0 (idem "" -> 0)
            if let Some(v) = r.get(ix) {
                stocks[i] = to_num(v);
            }
        }
    }
    let lt = match idx.lt {
        Some(i) => r.get(i).map(|s| s.trim()).unwrap_or(""),
        None => "",
    };
    if tglupd.is_none() {
        if let Some(i) = idx.tglupd {
            if let Some(v) = r.get(i) {
                let s = v.trim();
                if !s.is_empty() && !s.eq_ignore_ascii_case("nan") {
                    *tglupd = Some(s.to_string());
                }
            }
        }
    }
    Some(TrnhRow {
        prdcd: prdcd.to_string(),
        lt: lt.to_string(),
        stocks,
    })
}

/// Jalur DBF (materialisasi parse_dbf — tak terhindarkan untuk DBF):
/// matriks berindeks + ekstraksi kolom terpakai.
fn baca_trnh_dbf(t: &TabRows, range_lo: usize, range_hi: usize) -> (Vec<TrnhRow>, Option<String>) {
    let idx = trnh_idx(|c| t.find_col(c));
    let mut out = Vec::with_capacity(t.rows.len());
    let mut tglupd: Option<String> = None;
    for r in &t.rows {
        if let Some(row) = trnh_row(r, &idx, range_lo, range_hi, &mut tglupd) {
            out.push(row);
        }
    }
    (out, tglupd)
}

/// Jalur CSV STREAMING (v3.4): baris TRNH diekstrak langsung dari
/// CsvDictIter — hanya sel terpakai (PRDCD/PLU, LT, TGLUPD, STOCK rentang)
/// yang dialokasikan; kolom lain TRNH tidak pernah masuk RAM. Semantik sel
/// persis jalur lawas (kolom tak ada / baris pendek -> "").
fn baca_trnh_csv(
    text: &str,
    label: &str,
    range_lo: usize,
    range_hi: usize,
) -> Result<(Vec<TrnhRow>, Option<String>), String> {
    let it = read_csv_stream(text, label)?;
    let idx = trnh_idx(|c| it.find_col(c));
    let mut out = Vec::new();
    let mut tglupd: Option<String> = None;
    for r in it {
        if let Some(row) = trnh_row(&r, &idx, range_lo, range_hi, &mut tglupd) {
            out.push(row);
        }
    }
    Ok((out, tglupd))
}

/// Baca satu sumber TRNH sesuai rentang stok (CSV streaming; DBF lewat
/// parse_dbf). None = slot kosong / file kosong (idem read_tab lawas).
fn baca_trnh_tab(
    src: &Option<TabSrc>,
    label: &str,
    lo: usize,
    hi: usize,
) -> Result<Option<(Vec<TrnhRow>, Option<String>)>, String> {
    match src {
        None => Ok(None),
        Some(TabSrc::Csv(text)) => {
            if text.trim().is_empty() {
                return Ok(None);
            }
            baca_trnh_csv(text, label, lo, hi).map(Some)
        }
        Some(TabSrc::Dbf(buf)) => {
            if buf.is_empty() {
                return Ok(None);
            }
            let t = dbf_rows(&parse_dbf(buf));
            Ok(Some(baca_trnh_dbf(&t, lo, hi)))
        }
    }
}

struct MdcRow {
    desc2: String,
    lt: String,
    acost: String,
    acost_num: f64,
    ptag: String,
    frac: String,
    jtd: String,
}

/// Indeks kolom MASTERDC yang dipakai vlookup — dicari SEKALI per file.
struct MdcIdx {
    prdcd: Option<usize>,
    desc: Option<usize>,
    lt: Option<usize>,
    acost: Option<usize>,
    ptag: Option<usize>,
    frac: Option<usize>,
    jtd: Option<usize>,
}

fn mdc_idx(f: impl Fn(&[&str]) -> Option<usize>) -> MdcIdx {
    MdcIdx {
        prdcd: f(&["PRDCD", "PLU"]),
        desc: f(&["DESC2", "DESC", "DESKRIPSI", "DISKRIPSI"]),
        lt: f(&["LT"]),
        acost: f(&["ACOST"]),
        ptag: f(&["PTAG"]),
        frac: f(&["FRAC"]),
        jtd: f(&["JTD"]),
    }
}

/// Sel berindeks: kolom tak ada / baris pendek -> "" (idem g lawas).
fn sel(r: &[String], i: Option<usize>) -> String {
    match i {
        Some(x) => r.get(x).map(|v| v.trim().to_string()).unwrap_or_default(),
        None => String::new(),
    }
}

/// Baris MASTERDC -> (PRDCD, MdcRow) — pemakaian sel lewat indeks.
fn mdc_row(r: &[String], idx: &MdcIdx) -> (String, MdcRow) {
    let prdcd = sel(r, idx.prdcd);
    let acost = sel(r, idx.acost);
    let acost_num = to_num(&acost);
    (
        prdcd,
        MdcRow {
            desc2: sel(r, idx.desc),
            lt: sel(r, idx.lt),
            acost_num,
            acost,
            ptag: sel(r, idx.ptag),
            frac: sel(r, idx.frac),
            jtd: sel(r, idx.jtd),
        },
    )
}

/// MASTERDC -> peta vlookup per PRDCD.
/// v3.4 (Fase 2): CSV dibaca STREAMING (CsvDictIter) — peta terbangun
/// langsung dari baris yang lewat, file penuh tidak dimaterialisasi; DBF
/// tetap lewat parse_dbf. Baris kembar: TERAKHIR menang (idem insert lawas).
fn baca_mdc(src: &Option<TabSrc>) -> Result<HashMap<String, MdcRow>, String> {
    let mut mdc: HashMap<String, MdcRow> = HashMap::new();
    match src {
        None => return Ok(mdc),
        Some(TabSrc::Csv(text)) => {
            if text.trim().is_empty() {
                return Ok(mdc);
            }
            let it = read_csv_stream(text, "MASTERDC")?;
            let idx = mdc_idx(|c| it.find_col(c));
            for r in it {
                let (prdcd, row) = mdc_row(&r, &idx);
                if prdcd.is_empty() {
                    continue;
                }
                mdc.insert(prdcd, row);
            }
        }
        Some(TabSrc::Dbf(buf)) => {
            if buf.is_empty() {
                return Ok(mdc);
            }
            let t = dbf_rows(&parse_dbf(buf));
            let idx = mdc_idx(|c| t.find_col(c));
            for r in &t.rows {
                let (prdcd, row) = mdc_row(r, &idx);
                if prdcd.is_empty() {
                    continue;
                }
                mdc.insert(prdcd, row);
            }
        }
    }
    Ok(mdc)
}

pub fn itb_run(inp: &ItbInput) -> Result<ItbOutput, ItbError> {
    let t0 = Instant::now();
    let mut log: Vec<String> = Vec::new();

    log.push("[Step 1/6] Baca file TRNH1 / TRNH2 / MASTERDC / ketplu...".into());

    // TRNH1 / TRNH2 — minimal satu harus ada.
    // v3.4 (Fase 2): dibaca STREAMING hanya kolom terpakai (baca_trnh_tab);
    // hasil bagian tidak lagi di-clone() utuh dua kali.
    let m1 = match baca_trnh_tab(&inp.trnh1, "TRNH1", 1, 6) {
        Ok(x) => x,
        Err(e) => return err(&mut log, format!("Gagal membaca TRNH1: {}", e)),
    };
    let m2 = match baca_trnh_tab(&inp.trnh2, "TRNH2", 7, 31) {
        Ok(x) => x,
        Err(e) => return err(&mut log, format!("Gagal membaca TRNH2: {}", e)),
    };
    if m1.is_none() && m2.is_none() {
        return err(
            &mut log,
            "File TRNH1 dan TRNH2 belum ada — upload keduanya (slot SUMBER DATA TRNH1 = stok H-1 s.d H-6, TRNH2 = stok H-7 s.d H-31), atau salah satu bila file TRNH lengkap 31 hari.".into(),
        );
    }

    // TRNH1: stock01-06; TRNH2: stock07-31.
    // Bila salah satu file tidak ada, bagian yang hilang dibaca dari file
    // yang ada (file TRNH lengkap 31 hari sah dipakai sendirian).
    let dari_trnh2 = m1.is_none() && m2.is_some(); // baris "TRNH1" datang dari TRNH2
    let dari_trnh1 = m2.is_none() && m1.is_some(); // baris "TRNH2" datang dari TRNH1
    let (rows1_b, tgl1_b) = match m1 {
        Some(x) => x,
        None => {
            // TRNH2 saja: ambil stock01-06 dari TRNH2 (file lengkap)
            match baca_trnh_tab(&inp.trnh2, "TRNH2", 1, 6) {
                Ok(Some(x)) => x,
                Ok(None) => (Vec::new(), None),
                Err(e) => return err(&mut log, format!("Gagal membaca TRNH2: {}", e)),
            }
        }
    };
    let (rows2_b, tgl2_b) = match m2 {
        Some(x) => x,
        None => {
            // TRNH1 saja: ambil stock07-31 dari TRNH1 (file lengkap)
            match baca_trnh_tab(&inp.trnh1, "TRNH1", 7, 31) {
                Ok(Some(x)) => x,
                Ok(None) => (Vec::new(), None),
                Err(e) => return err(&mut log, format!("Gagal membaca TRNH1: {}", e)),
            }
        }
    };

    log.push(format!(
        "   TRNH1: {} baris (stock01-06 = H-6 s.d H-1){}",
        rows1_b.len(),
        if dari_trnh2 { " — dari file TRNH2 (file tunggal lengkap)" } else { "" }
    ));
    log.push(format!(
        "   TRNH2: {} baris (stock07-31 = H-31 s.d H-7){}",
        rows2_b.len(),
        if dari_trnh1 { " — dari file TRNH1 (file tunggal lengkap)" } else { "" }
    ));

    // gabung stock per PRDCD. Set sumber HANYA menulis bagiannya sendiri
    // (stock01-06 untuk sumber A, stock07-31 untuk sumber B) sehingga file
    // terpisah yang kosong di bagian lain tidak pernah menimpa nilai jadi 0;
    // file tunggal lengkap otomatis mengisi kedua bagian.
    let mut order: Vec<String> = Vec::new();
    let mut merge: HashMap<String, [f64; 32]> = HashMap::new();
    let mut lt_trnh: HashMap<String, String> = HashMap::new();
    {
        let mut simpan = |rows: &[TrnhRow], lo: usize, hi: usize| {
            for r in rows {
                if !merge.contains_key(&r.prdcd) {
                    order.push(r.prdcd.clone());
                }
                let e = merge.entry(r.prdcd.clone()).or_insert([0.0; 32]);
                for i in lo..=hi {
                    e[i] = r.stocks[i];
                }
                lt_trnh.entry(r.prdcd.clone()).or_insert(r.lt.clone());
            }
        };
        simpan(&rows1_b, 1, 6);
        simpan(&rows2_b, 7, 31);
    }

    // MASTERDC
    // v3.4 (Fase 2): vlookup dibaca STREAMING — lihat baca_mdc.
    let mdc = match baca_mdc(&inp.masterdc) {
        Ok(m) => m,
        Err(e) => return err(&mut log, format!("Gagal membaca MASTERDC: {}", e)),
    };
    log.push(format!(
        "   MASTERDC: {} baris (desc/frac/acost/ptag/jtd/lt) — vlookup per PRDCD",
        mdc.len()
    ));

    // ketplu (v2.6 — struktur plu,ket): PETA norm_plu -> keterangan (nilai
    // KET), bukan lagi sekadar himpunan keanggotaan. Kolom depo keluaran
    // berisi NILAI KET (koreksi pemilik: "program aslinya ada [nilainya]
    // di kolom depo, bukan hanya y dan n"); ket KOSONG -> "Y" (penanda
    // keanggotaan, perilaku lama); PLU tidak ada di ketplu -> "DRY"
    // (v3.21 — permintaan pemilik: "keterangan n ... ganti dengan dry").
    // Sumber teks ketplu: upload langsung di fitur ITB (frontend v2.6)
    // atau penyimpanan permanen LINE00 — keduanya struktur plu,ket.
    let mut ketplu_map: HashMap<String, String> = HashMap::new();
    if let Some(text) = &inp.ketplu {
        if !text.trim().is_empty() {
            // v3.4 (Fase 2): streaming (idem mesin lain — tidak mematerialisasi).
            match read_csv_stream(text, "ketplu") {
                Ok(it) => {
                    let c_plu = it.find_col(&["PLU", "PRDCD"]);
                    let c_ket = it.find_col(&["KET", "KETERANGAN"]);
                    match c_plu {
                        Some(ci) => {
                            for r in it {
                                if let Some(v) = r.get(ci) {
                                    let s = v.trim();
                                    if s.is_empty() || s.eq_ignore_ascii_case("nan") {
                                        continue;
                                    }
                                    let ket = match c_ket {
                                        Some(ki) => r
                                            .get(ki)
                                            .map(|x| x.trim().to_string())
                                            .unwrap_or_default(),
                                        None => String::new(),
                                    };
                                    ketplu_map.insert(norm_plu(s), ket);
                                }
                            }
                        }
                        None => {
                            return err(
                                &mut log,
                                "ketplu.csv tidak punya kolom PLU — struktur file harus plu,ket (header kolom PLU + KET/KETERANGAN).".into(),
                            )
                        }
                    }
                }
                Err(e) => return err(&mut log, format!("Gagal membaca ketplu.csv: {}", e)),
            }
        }
    }
    log.push(format!(
        "   ketplu: {} PLU (struktur plu,ket — v2.6: kolom depo berisi nilai KET; PLU tidak ada di ketplu -> DRY)",
        ketplu_map.len()
    ));

    // TGLUPD dinamis
    let info_tgl: Option<InfoTgl> = {
        let raw = tgl1_b.as_deref().or(tgl2_b.as_deref());
        match raw {
            Some(s) => baca_tglupd(s).map(|(tgl, h1, h3)| InfoTgl { tgl_proses: tgl, h1, h3 }),
            None => None,
        }
    };
    match &info_tgl {
        Some(t) => log.push(format!(
            "   TGLUPD: tanggal proses {} -> H-1 (stock06) = {}, H-3 (stock04) = {}",
            t.tgl_proses, t.h1, t.h3
        )),
        None => log.push(
            "   TGLUPD tidak ada/kosong — tanggal proses tidak diketahui (mapping kolom stock tetap: stock06 = H-1, stock04 = H-3)".into(),
        ),
    }

    log.push("[Step 2/6] Gabung stok 31 hari per PRDCD (stock01-06 dari TRNH1, stock07-31 dari TRNH2)...".into());
    log.push(format!("   {} PLU unik dari TRNH.", order.len()));

    log.push("[Step 3/6] Klasifikasi stuck (run stok sama mundur dari H-1)...".into());

    // baris hasil untuk SEMUA PLU (history) — urutan order
    struct OutRow {
        prdcd: String,
        desc: String,
        frac: String,
        acost: String,
        ptag: String,
        stocks: [f64; 32],
        gross: f64,
        kriteria: String,
        jtd: String,
        lt: String,
        depo: String,
    }
    let mut hist: Vec<OutRow> = Vec::with_capacity(order.len());
    let mut n_blank = 0usize;
    let mut n_ptag_r = 0usize;
    for prdcd in &order {
        let stocks = *merge.get(prdcd).unwrap_or(&[0.0; 32]);
        let (kriteria, _run) = hitung_stuck(&stocks);
        let m = mdc.get(prdcd);
        let lt_mdc = m.map(|x| x.lt.clone()).unwrap_or_default();
        let lt = if !lt_mdc.is_empty() {
            lt_mdc // masterdc MENANG
        } else {
            lt_trnh.get(prdcd).cloned().unwrap_or_default() // fallback trnh
        };
        let acost = m.map(|x| x.acost.clone()).unwrap_or_default();
        let acost_num = m.map(|x| x.acost_num).unwrap_or(0.0);
        let stock06 = stocks[6];
        let gross = acost_num * stock06;
        let ptag = m.map(|x| x.ptag.clone()).unwrap_or_default();
        let depo = match ketplu_map.get(&norm_plu(prdcd)) {
            Some(ket) if !ket.is_empty() => ket.clone(),
            Some(_) => "Y".to_string(), // di ketplu tapi ket kosong -> penanda keanggotaan
            // v3.21: PLU tidak ada di ketplu -> "DRY" (dulu "N") —
            // permintaan pemilik: "keterangan n ... ganti dengan dry".
            None => "DRY".to_string(),
        };
        hist.push(OutRow {
            prdcd: prdcd.clone(),
            desc: m.map(|x| x.desc2.clone()).unwrap_or_default(),
            frac: m.map(|x| x.frac.clone()).unwrap_or_default(),
            acost,
            ptag,
            stocks,
            gross,
            kriteria,
            jtd: m.map(|x| x.jtd.clone()).unwrap_or_default(),
            lt,
            depo,
        });
    }

    log.push("[Step 4/6] Filter: hanya kriteria non-kosong, ptag bukan R, lt bukan 0...".into());
    let mut n_lt0 = 0usize;
    let main: Vec<&OutRow> = hist
        .iter()
        .filter(|r| {
            if r.kriteria.trim().is_empty() {
                n_blank += 1;
                return false;
            }
            if r.ptag.trim().to_uppercase() == "R" {
                n_ptag_r += 1;
                return false;
            }
            // v3.21 (permintaan pemilik: "untuk lt 0 jangan ditampilkan
            // dilaporan item tidak bergerak"): lt ANGKA 0 dikeluarkan dari
            // laporan utama (barang yang lt-nya 0 bukan barang stagnan);
            // lt teks (mis. "A01") / kosong tidak tersentuh. History tetap
            // memuat SEMUA PLU tanpa filter.
            if r
                .lt
                .trim()
                .parse::<f64>()
                .map(|v| v == 0.0)
                .unwrap_or(false)
            {
                n_lt0 += 1;
                return false;
            }
            true
        })
        .collect();
    log.push(format!(
        "   {} PLU masuk laporan utama; dikeluarkan: {} kriteria kosong (stok 0 / run < 3), {} ptag R, {} lt 0.",
        main.len(),
        n_blank,
        n_ptag_r,
        n_lt0
    ));

    log.push("[Step 5/6] Hitung ringkasan kriteria...".into());
    let mut n_stuck: BTreeMap<String, usize> = BTreeMap::new();
    for r in &main {
        *n_stuck.entry(r.kriteria.clone()).or_insert(0) += 1;
    }
    for (k, v) in &n_stuck {
        log.push(format!("   {}: {} PLU", k, v));
    }

    log.push("[Step 6/6] Susun keluaran CSV (utama 12 kolom + history 41 kolom)...".into());

    // kolom utama: prdcd,desc,frac,acost,ptag,stock06,stock04,gross,kriteria,jtd,lt,depo
    let mut lines: Vec<String> = Vec::with_capacity(main.len() + 1);
    lines.push(csv_line(
        &[
            "prdcd", "desc", "frac", "acost", "ptag", "stock06", "stock04", "gross", "kriteria",
            "jtd", "lt", "depo",
        ],
        ',',
    ));
    for r in &main {
        let f: Vec<String> = vec![
            r.prdcd.clone(),
            r.desc.clone(),
            r.frac.clone(),
            r.acost.clone(),
            r.ptag.clone(),
            js_num_string(r.stocks[6]),
            js_num_string(r.stocks[4]),
            // v3.21: gross TERFORMAT pemisah ribuan (fmt_num_id — 5000 ->
            // "5.000"; desimal -> "1.234.567,5", dikutip otomatis oleh
            // csv_field karena memuat koma). Kolom lain tetap mentah.
            fmt_num_id(r.gross),
            r.kriteria.clone(),
            r.jtd.clone(),
            r.lt.clone(),
            r.depo.clone(),
        ];
        let fr: Vec<&str> = f.iter().map(|x| x.as_str()).collect();
        lines.push(csv_line(&fr, ','));
    }
    let main_csv = csv_join(&lines);

    // history: prdcd,desc,frac,acost,ptag,stock01..31,gross,kriteria,jtd,lt,depo
    let mut hlines: Vec<String> = Vec::with_capacity(hist.len() + 1);
    let mut head_owned: Vec<String> = vec![
        "prdcd".to_string(),
        "desc".to_string(),
        "frac".to_string(),
        "acost".to_string(),
        "ptag".to_string(),
    ];
    for i in 1..=31 {
        head_owned.push(format!("stock{:02}", i));
    }
    head_owned.extend(
        ["gross", "kriteria", "jtd", "lt", "depo"]
            .iter()
            .map(|s| s.to_string()),
    );
    // 5 + 31 + 5 = 41 kolom
    let head_ref: Vec<&str> = head_owned.iter().map(|s| s.as_str()).collect();
    hlines.push(csv_line(&head_ref, ','));
    for r in &hist {
        let mut f: Vec<String> = vec![
            r.prdcd.clone(),
            r.desc.clone(),
            r.frac.clone(),
            r.acost.clone(),
            r.ptag.clone(),
        ];
        for i in 1..=31 {
            f.push(js_num_string(r.stocks[i]));
        }
        f.push(fmt_num_id(r.gross)); // v3.21: terformat, sama dengan laporan utama
        f.push(r.kriteria.clone());
        f.push(r.jtd.clone());
        f.push(r.lt.clone());
        f.push(r.depo.clone());
        let fr: Vec<&str> = f.iter().map(|x| x.as_str()).collect();
        hlines.push(csv_line(&fr, ','));
    }
    let history_csv = csv_join(&hlines);

    log.push(format!(
        "SELESAI dalam {} detik — laporan utama {} PLU, history {} PLU (semua PLU).",
        crate::jsutil::js_tofix(t0.elapsed().as_secs_f64(), 1),
        main.len(),
        hist.len()
    ));

    let mut stats = Map::new();
    stats.insert("pluTotal".into(), json!(hist.len()));
    stats.insert("pluStuck".into(), json!(main.len()));
    stats.insert("excludedBlank".into(), json!(n_blank));
    stats.insert("excludedPtagR".into(), json!(n_ptag_r));
    stats.insert("excludedLt0".into(), json!(n_lt0)); // v3.21
    stats.insert("trnh1Rows".into(), json!(rows1_b.len()));
    stats.insert("trnh2Rows".into(), json!(rows2_b.len()));
    stats.insert("masterdcRows".into(), json!(mdc.len()));
    stats.insert("ketpluRows".into(), json!(ketplu_map.len()));
    // v2.96: TOTAL GROSS laporan utama (jumlah kolom gross seluruh baris
    // stuck) — tampil di ringkasan dengan format rupiah (permintaan
    // lanjutan "berapa rupiahnya"); tidak mengubah kolom CSV (tetap mentah).
    stats.insert(
        "totalGross".into(),
        json!(main.iter().map(|r| r.gross).sum::<f64>()),
    );

    Ok(ItbOutput {
        log,
        main_csv,
        history_csv,
        n_stuck,
        info_tgl,
        stats,
    })
}

/// Baca ItbInput dari JSON permintaan (pola input_from_value kkso/expdate):
/// trnh1/trnh2/masterdc = {kind:"csv",text} | {kind:"dbf",b64} | null;
/// ketplu = teks CSV.
pub fn input_from_value(v: &Value) -> Result<ItbInput, String> {
    let tab = |p: &str| -> Result<Option<TabSrc>, String> {
        let t = match v.get(p) {
            Some(t) => t,
            None => return Ok(None),
        };
        if t.is_null() {
            return Ok(None);
        }
        let kind = t["kind"].as_str().unwrap_or("");
        if kind == "dbf" {
            let b64 = t["b64"].as_str().unwrap_or("");
            let bytes = b64_decode(b64)
                .ok_or_else(|| format!("{} DBF tidak terbaca (base64)", p))?;
            Ok(Some(TabSrc::Dbf(bytes)))
        } else if kind == "csv" {
            Ok(Some(TabSrc::Csv(
                t["text"].as_str().unwrap_or("").to_string(),
            )))
        } else if t.is_string() {
            Ok(Some(TabSrc::Csv(t.as_str().unwrap_or("").to_string())))
        } else {
            Ok(None)
        }
    };
    Ok(ItbInput {
        trnh1: tab("trnh1")?,
        trnh2: tab("trnh2")?,
        masterdc: tab("masterdc")?,
        ketplu: v["ketplu"].as_str().map(|x| x.to_string()),
    })
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    const TBL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut buf: u32 = 0;
    let mut bits = 0u32;
    for c in s.bytes() {
        if c == b'=' || c == b'\n' || c == b'\r' {
            continue;
        }
        let v = TBL.iter().position(|&t| t == c)? as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

// ================= uji unit (mirror test_item_tidak_bergerak.py TEST 1) =================

#[cfg(test)]
mod tests {
    use super::*;

    fn d(val: f64, run: usize) -> [f64; 32] {
        // run pertama di URUTAN_STUCK = val, sisanya 1 (beda)
        let mut s = [1.0f64; 32];
        for (j, &i) in URUTAN_STUCK.iter().enumerate() {
            s[i] = if j < run { val } else { 1.0 };
        }
        s
    }

    #[test]
    fn uji_hitung_stuck() {
        // 31 hari sama -> Stuck 28
        let (l, r) = hitung_stuck(&d(5.0, 31));
        assert_eq!((l.as_str(), r), ("Stuck 28 Hari", 31));
        // 15 hari -> Stuck 14
        let (l, r) = hitung_stuck(&d(3.0, 15));
        assert_eq!((l.as_str(), r), ("Stuck 14 Hari", 15));
        // 8 hari -> Stuck 7
        let (l, r) = hitung_stuck(&d(8.0, 8));
        assert_eq!((l.as_str(), r), ("Stuck 7 Hari", 8));
        // 4 hari -> Stuck 3
        let (l, r) = hitung_stuck(&d(2.0, 4));
        assert_eq!((l.as_str(), r), ("Stuck 3 Hari", 4));
        // 2 hari -> kosong (run < 3)
        let (l, r) = hitung_stuck(&d(6.0, 2));
        assert_eq!((l.as_str(), r), ("", 2));
        // stock06 = 0 -> dilewati
        let z = [0.0f64; 32];
        let (l, r) = hitung_stuck(&z);
        assert_eq!((l.as_str(), r), ("", 0));
        // AAA4 test_nan_stock: 6 hari terisi, stock31 kosong(0) memutus run
        let mut a4 = [5.0f64; 32];
        a4[11] = 0.0; // stock11 kosong
        a4[21] = 0.0; // stock21 kosong
        a4[31] = 0.0; // stock31 kosong -> run putus setelah stock01
        let (l, r) = hitung_stuck(&a4);
        assert_eq!((l.as_str(), r), ("Stuck 3 Hari", 6));
    }

    #[test]
    fn uji_urutan_stuck_kronologis() {
        // URUTAN_STUCK baru: setelah stock01 harus stock31 (bukan stock07)
        assert_eq!(URUTAN_STUCK[0], 6);
        assert_eq!(URUTAN_STUCK[5], 1);
        assert_eq!(URUTAN_STUCK[6], 31);
        assert_eq!(URUTAN_STUCK[30], 7);
    }

    #[test]
    fn uji_baca_tglupd() {
        // YYYYMMDD
        let (t, h1, h3) = baca_tglupd("20261107").unwrap();
        assert_eq!(t, "2026-11-07");
        assert_eq!(h1, "2026-11-06");
        assert_eq!(h3, "2026-11-04");
        // tanggal lain
        let (t, h1, h3) = baca_tglupd("20261215").unwrap();
        assert_eq!(t, "2026-12-15");
        assert_eq!(h1, "2026-12-14");
        assert_eq!(h3, "2026-12-12");
        // YYYY-MM-DD
        let (t, h1, _) = baca_tglupd("2026-03-10").unwrap();
        assert_eq!(t, "2026-03-10");
        assert_eq!(h1, "2026-03-09");
        // DD/MM/YYYY
        let (t, _, _) = baca_tglupd("07/11/2026").unwrap();
        assert_eq!(t, "2026-11-07");
        // bulan berganti (H-1 lintas bulan)
        let (_, h1, _) = baca_tglupd("2026-12-01").unwrap();
        assert_eq!(h1, "2026-11-30");
        // kosong / nan / tidak valid
        assert!(baca_tglupd("").is_none());
        assert!(baca_tglupd("nan").is_none());
        assert!(baca_tglupd("20261301").is_none()); // bulan 13
        assert!(baca_tglupd("20260230").is_none()); // 30 Feb
    }

    #[test]
    fn uji_to_num_nan_safe() {
        assert_eq!(to_num(""), 0.0);
        assert_eq!(to_num("nan"), 0.0);
        assert_eq!(to_num("5"), 5.0);
        assert_eq!(to_num(" 8 "), 8.0);
    }

    #[test]
    fn uji_itb_run_depo_ket_nilai() {
        // v2.6: kolom depo berisi NILAI KET dari ketplu (struktur plu,ket),
        // bukan hanya Y/N. Ket terisi -> nilai; ket KOSONG -> "Y"; PLU tidak
        // ada di ketplu -> "DRY" (v3.21 — dulu "N").
        let trnh = "PRDCD,LT,STOCK01,STOCK02,STOCK03,STOCK04,STOCK05,STOCK06,TGLUPD\r\n\
                    1001,LT01,5,5,5,5,5,5,20261107\r\n\
                    1002,LT02,5,5,5,5,5,5,20261107\r\n\
                    1003,LT03,5,5,5,5,5,5,20261107\r\n";
        let mdc = "PRDCD,DESC2,LT,ACOST,PTAG,FRAC,JTD\r\n\
                   1001,PRODUK 1,A01,1000,P1,1,5\r\n\
                   1002,PRODUK 2,A02,500,P2,1,3\r\n\
                   1003,PRODUK 3,A03,200,P3,1,7\r\n";
        let inp = ItbInput {
            trnh1: Some(TabSrc::Csv(trnh.to_string())),
            trnh2: None,
            masterdc: Some(TabSrc::Csv(mdc.to_string())),
            ketplu: Some("PLU,KET\r\n1001,DEPO JAKARTA\r\n1003,\r\n".to_string()),
        };
        let out = match itb_run(&inp) {
            Ok(o) => o,
            Err(e) => panic!("itb_run gagal: {}", e.message),
        };
        let depo_kolom = |csv: &str, p: &str| -> String {
            for line in csv.split('\n').skip(1) {
                let l = line.trim_end_matches('\r');
                if l.starts_with(&format!("{},", p)) {
                    if let Some(pos) = l.rfind(',') {
                        return l[pos + 1..].trim_matches('"').to_string();
                    }
                }
            }
            String::new()
        };
        // 3 PLU Stuck 3 Hari (stok 01-06 = 5; kolom STOCK07-31 tidak ada
        // di file -> 0 memutus run setelah 6 hari) -> semua masuk laporan.
        assert_eq!(depo_kolom(&out.main_csv, "1001"), "DEPO JAKARTA");
        assert_eq!(depo_kolom(&out.main_csv, "1002"), "DRY");
        assert_eq!(depo_kolom(&out.main_csv, "1003"), "Y");
        // history (semua PLU) memakai nilai depo yang sama
        assert_eq!(depo_kolom(&out.history_csv, "1001"), "DEPO JAKARTA");
        assert_eq!(depo_kolom(&out.history_csv, "1002"), "DRY");
        assert_eq!(depo_kolom(&out.history_csv, "1003"), "Y");
        assert_eq!(
            out.stats.get("ketpluRows").and_then(|v| v.as_u64()),
            Some(2)
        );
        assert!(out.log.iter().any(|l| l.contains("struktur plu,ket")));

        // ketplu TANPA kolom PLU -> error jelas (struktur plu,ket diwajibkan)
        let bad = ItbInput {
            trnh1: Some(TabSrc::Csv(trnh.to_string())),
            trnh2: None,
            masterdc: None,
            ketplu: Some("XXX,YYY\r\n1001,A\r\n".to_string()),
        };
        let msg = match itb_run(&bad) {
            Ok(_) => String::new(),
            Err(e) => e.message,
        };
        assert!(msg.contains("kolom PLU"));
    }
}
