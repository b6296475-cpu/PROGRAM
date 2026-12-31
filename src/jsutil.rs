// jsutil — util semantik JavaScript/FoxPro untuk mesin native v1.78.
// KKSO, DPD DOUBLE dan EXPDATE di-port 1:1 dari mesin JavaScript di
// assets/index.html; util di bawah meniru perilaku JS persis
// (Number(), Math.round, toFixed, trim, slice C(n)) dan pembaca DBF
// (dBase III & Visual FoxPro) agar keluaran mesin Rust identik dengan
// mesin JS (dijaga uji golden-vector tests/fixtures/golden-*.json).
//
// Semua pembulatan/dirancang mengikuti SEMANTIK JS, bukan konvensi Rust.

use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// v2.91 — normalisasi DURASI RUNTIME di satu baris log: run digit
/// (dengan titik desimal) yang LANGSUNG diikuti " detik" atau "s)"
/// ditandai 'N' (mis. "✅ Proses selesai dalam 0.1 detik!" ->
/// "... dalam N detik!", "(0.0s)" -> "(Ns)", "(timeout 5s)" ->
/// "(timeout Ns)"). Dipakai gen-golden & uji jembatan host saat
/// membandingkan log golden: durasi runtime memang bervariasi antar
/// mesin (runner CI bisa 0.1 dtk saat mesin pembangkit golden 0.0 dtk)
/// — tanpa normalisasi ini CI goyah padahal keluaran mesin identik.
/// Angka lain (tanggal, jumlah PLU, langkah, minor01..31) TIDAK
/// disentuh karena tidak diikuti " detik"/"s)".
pub fn norm_durasi(s: &str) -> String {
    let b = s.as_bytes();
    let n = b.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    while i < n {
        if b[i].is_ascii_digit() {
            // run digit(.digit)* — batas byte aman (semua ASCII)
            let mut j = i;
            let mut titik = false;
            while j < n
                && (b[j].is_ascii_digit()
                    || (b[j] == b'.' && !titik && j + 1 < n && b[j + 1].is_ascii_digit()))
            {
                if b[j] == b'.' {
                    titik = true;
                }
                j += 1;
            }
            let durasi = s[j..].starts_with(" detik") || s[j..].starts_with('s');
            if durasi {
                out.push('N');
            } else {
                out.push_str(&s[i..j]);
            }
            i = j;
        } else {
            // run non-digit (batas char UTF-8 aman: berhenti di byte
            // digit ASCII berikutnya)
            let mut k = i;
            while k < n && !b[k].is_ascii_digit() {
                k += 1;
            }
            out.push_str(&s[i..k]);
            i = k;
        }
    }
    out
}

/* ---------------- whitespace ala JS (\s + trim) ---------------- */

fn is_js_ws(c: char) -> bool {
    // JS \s: [ \f\n\r\t\v\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000\ufeff]
    c.is_whitespace() || c == '\u{feff}'
}

/// JS String.trim() (kedua ujung).
pub fn js_trim(s: &str) -> String {
    s.trim_matches(is_js_ws).to_string()
}

/// JS s.replace(/\s+$/,"") — buang whitespace ujung kanan.
pub fn js_rtrim(s: &str) -> String {
    s.trim_end_matches(is_js_ws).to_string()
}

/// JS s.replace(/^\s+/,"") — buang whitespace ujung kiri.
pub fn js_ltrim(s: &str) -> String {
    s.trim_start_matches(is_js_ws).to_string()
}

/// KKSO sTrim(): replace(/\s+$/,"") lalu replace(/^\s+/,"").
pub fn s_trim(v: &str) -> String {
    js_rtrim(&js_ltrim(v))
}

/* ---------------- angka ala JS Number() / parseFloat ---------------- */

/// JS Number(s): trim; "" -> 0; desimal/eksponen/Infinity/heksa; selain itu 0.
pub fn to_num(v: &str) -> f64 {
    let s = js_trim(v);
    if s.is_empty() {
        return 0.0;
    }
    if s == "Infinity" || s == "+Infinity" {
        return f64::INFINITY;
    }
    if s == "-Infinity" {
        return f64::NEG_INFINITY;
    }
    // heksadesimal tanpa tanda (JS Number("0x10") = 16)
    if s.len() > 2 && (s.starts_with("0x") || s.starts_with("0X")) {
        if let Ok(h) = u64::from_str_radix(&s[2..], 16) {
            return h as f64;
        }
        return 0.0;
    }
    parse_js_decimal(&s).unwrap_or(0.0)
}

fn parse_js_decimal(s: &str) -> Option<f64> {
    let b: Vec<char> = s.chars().collect();
    let (i0, sign) = match b.first() {
        Some('+') => (1, 1.0),
        Some('-') => (1, -1.0),
        _ => (0, 1.0),
    };
    let mut i = i0;
    let mut saw_digit = false;
    let mut mant = String::new();
    while i < b.len() && b[i].is_ascii_digit() {
        mant.push(b[i]);
        saw_digit = true;
        i += 1;
    }
    if i < b.len() && b[i] == '.' {
        mant.push('.');
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            mant.push(b[i]);
            saw_digit = true;
            i += 1;
        }
    }
    if !saw_digit {
        return None;
    }
    if i < b.len() && (b[i] == 'e' || b[i] == 'E') {
        let mut e = String::from("e");
        i += 1;
        if i < b.len() && (b[i] == '+' || b[i] == '-') {
            e.push(b[i]);
            i += 1;
        }
        let mut saw_e = false;
        while i < b.len() && b[i].is_ascii_digit() {
            e.push(b[i]);
            saw_e = true;
            i += 1;
        }
        if !saw_e {
            return None; // "1e" -> NaN
        }
        mant.push_str(&e);
    }
    if i != b.len() {
        return None; // sisa karakter -> NaN -> 0
    }
    mant.parse::<f64>().ok().map(|x| sign * x)
}

/// FoxPro VAL()/JS parseFloat angka awalan: regex ^\s*([+-]?(\d+\.?\d*|\.\d+)).
pub fn val(s: &str) -> f64 {
    let t = js_ltrim(s);
    let b: Vec<char> = t.chars().collect();
    let mut i = 0;
    let mut prefix = String::new();
    if i < b.len() && (b[i] == '+' || b[i] == '-') {
        prefix.push(b[i]);
        i += 1;
    }
    let start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i > start {
        prefix.push_str(&t[start..i]);
        let mut j = i;
        if j < b.len() && b[j] == '.' {
            let dot = j;
            j += 1;
            let ds = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if j > ds || dot + 1 == ds {
                // ada digit sesudah titik ATAU titik di akhir ("3.")
                prefix.push('.');
                for k in ds..j {
                    prefix.push(b[k]);
                }
            }
        }
        prefix.parse::<f64>().unwrap_or(0.0)
    } else if i < b.len() && b[i] == '.' {
        // .5 bentuk
        let mut j = i + 1;
        let ds = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > ds {
            prefix.push_str(&t[i..j]);
            prefix.parse::<f64>().unwrap_or(0.0)
        } else {
            0.0
        }
    } else {
        0.0
    }
}

/// JS Math.round (positif): floor(x+0.5).
pub fn js_round_pos(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// KKSO r0(x) = Math.round(Math.abs(x)) * (x<0 ? -1 : 1).
pub fn r0(x: f64) -> f64 {
    js_round_pos(x.abs()) * if x < 0.0 { -1.0 } else { 1.0 }
}

/// KKSO rd(x,d) = Math.round(Math.abs(x)*f)/f * sign  (pembulatan DBF N(d)).
pub fn rd_kkso(x: f64, d: u32) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    let f = 10f64.powi(d as i32);
    js_round_pos(x.abs() * f) / f * if x < 0.0 { -1.0 } else { 1.0 }
}

/// EXPDATE rd(x,d): s * floor(parseFloat((|x|*f).toFixed(9)) + 0.5) / f.
/// toFixed(9) ditiru dengan pembulatan ke 9 desimal (setengah menjauhi nol).
pub fn rd_exp(x: f64, d: u32) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return 0.0;
    }
    let f = 10f64.powi(d as i32);
    let s = if x < 0.0 { -1.0 } else { 1.0 };
    let a = x.abs() * f;
    let a9 = round_dp(a, 9);
    s * ((a9 + 0.5).floor()) / f
}

fn round_dp(x: f64, d: u32) -> f64 {
    if !x.is_finite() || x.abs() >= 1e15 {
        return x;
    }
    let f = 10f64.powi(d as i32);
    // pembulatan setengah menjauhi nol pada 9 desimal
    let s = if x < 0.0 { -1.0 } else { 1.0 };
    s * ((x.abs() * f + 0.5).floor()) / f
}

/// JS toFixed(d) — dipakai kolom DEC2 EXPDATE (CTN, ED_STORAGE, dst).
/// Mengikuti spec ECMAScript pada NILAI BINER eksak: n = integer terdekat
/// x*10^d; seri mengambil n TERBESAR (menuju +tak-hingga). Dekomposisi
/// eksak m*2^e menangani artefak biner (4.35->"4.3", 1.005->"1.00",
/// 0.125->"0.13", -0.125->"-0.12") persis seperti JS.
pub fn js_tofix(x: f64, d: u32) -> String {
    if !x.is_finite() {
        return js_num_string(x);
    }
    let d = d.min(9);
    let f = 10i128.pow(d as u32);
    let bits = x.to_bits();
    let sign_neg = bits >> 63 == 1;
    let exp = ((bits >> 52) & 0x7FF) as i64;
    let mant = (bits & 0xF_FFFF_FFFF_FFFF) as i128;
    let (m, e) = if exp == 0 {
        (mant, -1074i64)
    } else {
        (mant + (1i128 << 52), exp - 1075)
    };
    let a = m * f; // eksak (mantissa murni * 10^d)
    let n: i128 = if e >= 0 {
        // x*10^d sudah integer eksak (rentang data <= 1e15 aman di i128)
        a.wrapping_shl(e as u32)
    } else {
        let k = (-e) as u32;
        if k >= 120 {
            0 // |x| terlalu kecil: hasil pembulatan selalu 0
        } else {
            let div = 1i128 << k;
            let q = a.div_euclid(div);
            let r = a.rem_euclid(div);
            let half = div >> 1;
            if r > half || r == half {
                q + 1 // seri -> n terbesar (spec toFixed)
            } else {
                q
            }
        }
    };
    let mag = (n.abs() as u128).to_string();
    let dd = d as usize;
    let out = if dd == 0 {
        mag
    } else if mag.len() <= dd {
        let zeros = "0".repeat(dd - mag.len());
        format!("0.{}{}", zeros, mag)
    } else {
        let (int, frac) = mag.split_at(mag.len() - dd);
        format!("{}.{}", int, frac)
    };
    if sign_neg && n != 0 {
        format!("-{}", out)
    } else {
        out
    }
}

/// String(number) JS untuk sel laporan / perbandingan golden:
/// bulat (|x| < 1e15) tanpa ".0"; selain itu repr terpendek Rust
/// (setara repr terpendek JS untuk rentang data ini).
pub fn js_num_string(x: f64) -> String {
    if !x.is_finite() {
        return if x.is_nan() {
            "NaN".into()
        } else if x > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    if x == 0.0 {
        return "0".into();
    }
    if x.fract() == 0.0 && x.abs() < 1e15 {
        return format!("{}", x as i64);
    }
    format!("{}", x)
}

/// v3.21 (permintaan pemilik: "dihasil csv item tidak bergerak gross nya
/// tidak dirapikan atau diberi koma"): format angka gaya Indonesia —
/// pemisah ribuan "." dan desimal "," (maks 2 desimal, nol di belakang
/// dibuang) — SAMA dengan fmt()/fmtUang() frontend
/// (toLocaleString("id-ID", {maximumFractionDigits:2})): 5000 -> "5.000",
/// 1234567.5 -> "1.234.567,5", 1234.05 -> "1.234,05", 0 -> "0".
/// Dipakai kolom GROSS laporan ITEM TIDAK BERGERAK (utama + history).
pub fn fmt_num_id(x: f64) -> String {
    if !x.is_finite() {
        return js_num_string(x); // NaN/Infinity — serahkan penangan lawas
    }
    if x == 0.0 {
        return "0".into();
    }
    let neg = x < 0.0;
    // bulatkan ke 2 desimal (maximumFractionDigits: 2)
    let a = (x.abs() * 100.0).round() / 100.0;
    let int = a.trunc() as i64;
    let dec = ((a - a.trunc()) * 100.0).round() as i64; // 0..=99
    // sisipkan "." tiap 3 digit dari kanan
    let t = int.to_string();
    let b = t.as_bytes();
    let mut s = String::with_capacity(t.len() + t.len() / 3 + 4);
    for (i, c) in b.iter().enumerate() {
        if i > 0 && (b.len() - i) % 3 == 0 {
            s.push('.');
        }
        s.push(*c as char);
    }
    if dec > 0 {
        s.push(',');
        s.push_str(&format!("{:02}", dec));
        if dec % 10 == 0 {
            s.pop(); // ,50 -> ,5 (maximumFractionDigits memangkas nol akhir)
        }
    }
    if neg {
        format!("-{}", s)
    } else {
        s
    }
}

/// v3.21 (permintaan pemilik: "semua fitur yang ada kolom tablok maupun
/// lokasi tolong dibuat otomatis sort a-z pada hasil laporan maupun
/// cetak"): pembanding urut A-Z untuk kolom LOKASI — abaikan huruf
/// besar/kecil dan spasi tepi. sort_by Rust STABIL: baris dengan lokasi
/// sama mempertahankan urutan aslinya.
pub fn urut_az(a: &str, b: &str) -> std::cmp::Ordering {
    a.trim().to_uppercase().cmp(&b.trim().to_uppercase())
}

/// Ambil f64 dari Value JSON (angka atau teks).
pub fn v_f64(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => to_num(s),
        _ => 0.0,
    }
}

/* ---------------- field C(n) ala FoxPro / slice JS ---------------- */

/// JS s.slice(0, n) — potong ke n KARAKTER.
pub fn ch(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// JS pad: tambah spasi sampai panjang n, lalu slice(0, n).
pub fn pad_js(s: &str, n: usize) -> String {
    let mut v: String = s.to_string();
    while v.chars().count() < n {
        v.push(' ');
    }
    ch(&v, n)
}

/// EXPDATE right(s, n, width): pad(s,width) lalu slice(-n).
pub fn right_js(s: &str, n: usize, width: usize) -> String {
    let p = pad_js(s, width);
    let cnt = p.chars().count();
    let take = n.min(cnt);
    let skip = cnt - take;
    p.chars().skip(skip).collect()
}

/// SET EXACT OFF FoxPro: a = b berarti a BERAWAL dgn b.
pub fn starts(a: &str, b: &str) -> bool {
    a.starts_with(b)
}

/// EXPDATE blankKey: PRDCD = " " (kosong atau karakter pertama spasi).
pub fn blank_key(s: &str) -> bool {
    s.is_empty() || s.starts_with(' ')
}

/* ---------------- tanggal ---------------- */

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// EXPDATE ddmmyyyy: "DD/MM/YYYY" (boleh spasi) -> "YYYYMMDD"; kalender
/// diuji; tidak valid -> "".
pub fn ddmmyyyy(s: &str) -> String {
    let t = js_trim(s);
    let parts: Vec<&str> = t.split('/').collect();
    if parts.len() != 3 {
        return String::new();
    }
    let ok = parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    if !ok {
        return String::new();
    }
    let d: i64 = parts[0].parse().unwrap_or(0);
    let mo: i64 = parts[1].parse().unwrap_or(0);
    let y: i64 = parts[2].parse().unwrap_or(0);
    if parts[0].len() > 2 || parts[1].len() > 2 || parts[2].len() != 4 {
        return String::new();
    }
    if mo < 1 || mo > 12 || d < 1 || d > days_in_month(y, mo) {
        return String::new();
    }
    format!("{:04}{:02}{:02}", y, mo, d)
}

/// EXPDATE fmtDate("YYYYMMDD") -> "DD/MM/YYYY".
pub fn fmt_date(ymd: &str) -> String {
    if ymd.len() != 8 {
        return String::new();
    }
    format!("{}/{}/{}", &ymd[6..8], &ymd[4..6], &ymd[0..4])
}

/// EXPDATE dayNo: hari sejak 1970-01-01 (algoritma days-from-civil).
pub fn day_no(ymd: &str) -> i64 {
    if ymd.len() != 8 {
        return 0;
    }
    let y: i64 = ymd[0..4].parse().unwrap_or(0);
    let m: i64 = ymd[4..6].parse().unwrap_or(0);
    let d: i64 = ymd[6..8].parse().unwrap_or(0);
    days_from_civil(y, m, d)
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Konversi milidetik-epoch -> "YYYYMMDD" (basis UTC).
pub fn ms_to_ymd(ms: i64) -> String {
    let days = (ms / 86_400_000) as i64;
    civil_from_days(days)
}

pub fn civil_from_days(z: i64) -> String {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}{:02}{:02}", y, m, d)
}

/* ---------------- CSV: tiga dialek mesin JS ---------------- */

/// KKSO detectDelim: banding jumlah pemisah ; vs , di baris pertama.
pub fn detect_delim_kkso(first_line: &str) -> char {
    let semi = first_line.matches(';').count();
    let comma = first_line.matches(',').count();
    if semi > comma {
        ';'
    } else {
        ','
    }
}

fn strip_bom(s: &str) -> &str {
    if let Some(stripped) = s.strip_prefix('\u{feff}') {
        stripped
    } else {
        s
    }
}

/// KKSO parseCsvRows: parser RFC-ish dengan kutip ganda; deteksi pemisah
/// otomatis; baris benar2 kosong dibuang.
pub fn parse_csv_rows_kkso(text: &str) -> Vec<Vec<String>> {
    let text = strip_bom(text);
    let nl = text.find('\n');
    let first = match nl {
        Some(p) => &text[..p],
        None => text,
    };
    let delim = detect_delim_kkso(first);
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_q = false;
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if in_q {
            if c == '"' {
                if i + 1 < n && chars[i + 1] == '"' {
                    field.push('"');
                    i += 1;
                } else {
                    in_q = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' {
            in_q = true;
        } else if c == delim {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' {
            if field.ends_with('\r') {
                field.pop();
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(c);
        }
        i += 1;
    }
    if !field.is_empty() || !row.is_empty() {
        if field.ends_with('\r') {
            field.pop();
        }
        row.push(field);
        rows.push(row);
    }
    // buang baris benar2 kosong (r.length > 1 || r[0] trim != "")
    rows.into_iter()
        .filter(|r| r.len() > 1 || js_trim(r.first().unwrap_or(&"".to_string())) != "")
        .collect()
}

/// KKSO normCol: sTrim + buang BOM + UPPERCASE.
pub fn norm_col(h: &str) -> String {
    s_trim(h).trim_start_matches('\u{feff}').to_uppercase()
}

/// KKSO csvDict -> (header ternormalisasi, baris objek).
///
/// v3.6 (Fase 2 batch-3): implementasi lawas (BTreeMap per baris)
/// dipertahankan untuk pemanggil non-panas; mesin KKSO/EXPDATE kini
/// memakai `KksoDictIter` STREAMING (lihat bawah) — semantik sel & kolom
/// identik, tanpa peta per baris.
pub fn csv_dict_kkso(text: &str) -> (Vec<String>, Vec<BTreeMap<String, String>>) {
    let rows = parse_csv_rows_kkso(text);
    if rows.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let header: Vec<String> = rows[0].iter().map(|h| norm_col(h)).collect();
    let mut out = Vec::new();
    for r in rows.iter().skip(1) {
        let mut o = BTreeMap::new();
        for (c, h) in header.iter().enumerate() {
            let v = r.get(c).cloned().unwrap_or_default();
            o.insert(h.clone(), v);
        }
        out.push(o);
    }
    (header, out)
}

/// KKSO findCol(header, names) — normCol == name.uppercase().
pub fn find_col_kkso(header: &[String], names: &[&str]) -> Option<usize> {
    for nm in names {
        let want = nm.to_uppercase();
        for (i, h) in header.iter().enumerate() {
            if norm_col(h) == want {
                return Some(i);
            }
        }
    }
    None
}

// ================= streaming KKSO (v3.6 — Fase 2 batch-3) =================
//
// `csv_dict_kkso` mematerialisasi SATU BTreeMap per baris untuk setiap file
// (MSTXHG x2, LPP, DISP, MASTERDC, VIRTUAL...) — untuk 30 ribu baris itu
// jutaan simpul pohon merah-hitam dialokasi sekaligus bersama matriks
// antara `parse_csv_rows_kkso`. `KksoDictIter` memancarkan baris SATU PER
// SATU: pemanggil membangun struktur hasilnya langsung dari baris yang
// lewat, peta per baris tidak pernah dibangun.
//
// Semantik PERSIS (dijaga uji unit test_kkso_iter + golden fixtures):
// - parser baris = parse_csv_rows_kkso (BOM dibuang, delimiter dideteksi
//   dari baris pertama, kutip SELALU membuka mode kutip, `""` dalam kutip
//   jadi satu kutip, `\r` di ujung field terakhir sebelum `\n` dibuang);
// - baris benar-benar kosong TIDAK dihasilkan (`r.len() > 1 || r[0] trim
//   != ""`) — berlaku juga bagi baris header;
// - header = baris pertama ternormalisasi norm_col; tanpa baris -> header
//   kosong;
// - find_col(kandidat berurutan, nama uppercase TANPA trim) — nama
//   duplikat menunjuk kemunculan TERAKHIR (nilai yang sama dengan pencarian
//   nama BTreeMap lawas yang menimpa nilai terakhir); kolom tak ada /
//   baris pendek -> "" lewat `nstr_kkso`.

/// Iterator baris mentah dengan semantik parse_csv_rows_kkso.
pub struct KksoRowIter<'a> {
    ch: std::iter::Peekable<std::str::Chars<'a>>,
    delim: char,
}

impl<'a> KksoRowIter<'a> {
    pub fn new(text: &'a str) -> Self {
        let text = strip_bom(text);
        let first = match text.find('\n') {
            Some(p) => &text[..p],
            None => text,
        };
        KksoRowIter {
            ch: text.chars().peekable(),
            delim: detect_delim_kkso(first),
        }
    }
}

impl<'a> Iterator for KksoRowIter<'a> {
    type Item = Vec<String>;

    fn next(&mut self) -> Option<Vec<String>> {
        loop {
            let mut row: Vec<String> = Vec::new();
            let mut field = String::new();
            let mut in_q = false;
            let mut via_newline = false;
            while let Some(c) = self.ch.next() {
                if in_q {
                    if c == '"' {
                        if self.ch.peek() == Some(&'"') {
                            field.push('"'); // "" -> satu kutip
                            let _ = self.ch.next();
                        } else {
                            in_q = false;
                        }
                    } else {
                        field.push(c);
                    }
                    continue;
                }
                if c == '"' {
                    in_q = true; // kutip SELALU membuka (persis parser lawas)
                    continue;
                }
                if c == self.delim {
                    row.push(std::mem::take(&mut field));
                    continue;
                }
                if c == '\n' {
                    if field.ends_with('\r') {
                        field.pop(); // \r di ujung field terakhir dibuang
                    }
                    row.push(std::mem::take(&mut field));
                    via_newline = true;
                    break;
                }
                field.push(c);
            }
            if !via_newline {
                // akhir teks: baris terakhir tanpa newline hanya bila ada
                // isinya (idem `!field.is_empty() || !row.is_empty()` lawas).
                if field.is_empty() && row.is_empty() {
                    return None;
                }
                if field.ends_with('\r') {
                    field.pop();
                }
                row.push(field);
            }
            // saring baris benar-benar kosong — persis filter akhir lawas
            // (`r.len() > 1 || js_trim(r[0]) != ""`), berlaku juga bagi
            // baris header.
            if row.len() > 1 || js_trim(row.first().unwrap_or(&"".to_string())) != "" {
                return Some(row);
            }
            // baris kosong: lanjut membaca baris berikutnya
        }
    }
}

/// DictReader streaming KKSO: header norm_col + pencari kolom nama->indeks.
pub struct KksoDictIter<'a> {
    rows: KksoRowIter<'a>,
    /// header ternormalisasi (norm_col) — juga untuk pesan galat/warn.
    pub header: Vec<String>,
    hidx: HashMap<String, usize>,
}

impl<'a> KksoDictIter<'a> {
    pub fn new(text: &'a str) -> Self {
        let mut rows = KksoRowIter::new(text);
        let header: Vec<String> = rows
            .next()
            .map(|h| h.iter().map(|x| norm_col(x)).collect())
            .unwrap_or_default();
        let mut hidx = HashMap::with_capacity(header.len());
        for (i, h) in header.iter().enumerate() {
            hidx.insert(h.clone(), i); // duplikat: TERAKHIR menang (nilai BTreeMap lawas)
        }
        KksoDictIter { rows, header, hidx }
    }

    /// Semantik find_col_kkso (kandidat berurutan; nama duplikat ->
    /// indeks TERAKHIR — nilai sama dengan pencarian-nama lawas).
    pub fn find_col(&self, names: &[&str]) -> Option<usize> {
        for nm in names {
            if let Some(i) = self.hidx.get(&nm.to_uppercase()) {
                return Some(*i);
            }
        }
        None
    }
}

impl<'a> Iterator for KksoDictIter<'a> {
    type Item = Vec<String>;

    fn next(&mut self) -> Option<Vec<String>> {
        self.rows.next()
    }
}

/// Sel KKSO berindeks: kolom tak ada / baris pendek -> "".
pub fn nstr_kkso(row: &[String], c: &Option<usize>) -> String {
    match c {
        Some(i) => row.get(*i).cloned().unwrap_or_default(),
        None => String::new(),
    }
}

/// DPD findCol: trim+uppercase header dibanding nama apa adanya.
pub fn find_col_dd(header: &[String], names: &[&str]) -> Option<usize> {
    for nm in names {
        for (i, h) in header.iter().enumerate() {
            if js_trim(h).to_uppercase() == *nm {
                return Some(i);
            }
        }
    }
    None
}

/// EXPDATE parseCsv (koma): kutip hanya membuka bila field masih kosong.
pub fn parse_csv_exp(text: &str) -> Vec<Vec<String>> {
    let text = strip_bom(text);
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut f = String::new();
    let mut in_q = false;
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if in_q {
            if c == '"' {
                if i + 1 < n && chars[i + 1] == '"' {
                    f.push('"');
                    i += 1;
                } else {
                    in_q = false;
                }
            } else {
                f.push(c);
            }
        } else if c == '"' && f.is_empty() {
            in_q = true;
        } else if c == ',' {
            row.push(std::mem::take(&mut f));
        } else if c == '\n' {
            row.push(std::mem::take(&mut f));
            rows.push(std::mem::take(&mut row));
        } else if c != '\r' {
            f.push(c);
        }
        i += 1;
    }
    if !f.is_empty() || !row.is_empty() {
        row.push(f);
        rows.push(row);
    }
    rows
}

/// Iterator baris CSV dengan semantik PERSIS parse_csv_page (mesin
/// berstatus "global halaman" DPD) — versi streaming v3.5 (Fase 2
/// blueprint, batch-2):
///
/// - teks TIDAK dikumpulkan menjadi `Vec<char>` seluruh file (4 byte per
///   karakter, ~puluhan MB untuk file ListingPlanogram besar);
/// - baris dipancarkan SATU PER SATU sehingga pemanggil membangun
///   struktur hasilnya langsung dari baris yang lewat — matriks
///   `Vec<Vec<String>>` antara tidak pernah materialis.
///
/// Semantik identik (dijaga uji unit test_csv_page + golden-dpddup):
/// kutip hanya membuka bila field masih kosong; `""` dalam kutip menjadi
/// satu kutip; `\r` tepat sebelum `\n` dibuang; `\r` di ujung teks dibuang
/// bila berada setelah event parser terakhir (kuetip termasuk); baris tengah
/// SELALU dihasilkan; baris terakhir tanpa newline hanya dihasilkan bila
/// ada sel tak kosong.
///
/// `tail_cr` menandai " karakter terakhir yang dikonsumsi adalah \r dan
/// berada setelah event parser terakhir" — cermin posisi kondisi strip
/// versi lawas (`end > field_start && chars[end-1] == '\r'`).
pub struct PageRowIter<'a> {
    ch: std::iter::Peekable<std::str::Chars<'a>>,
    delim: char,
}

impl<'a> PageRowIter<'a> {
    pub fn new(text: &'a str, delim: char) -> Self {
        PageRowIter {
            ch: strip_bom(text).chars().peekable(),
            delim,
        }
    }
}

impl<'a> Iterator for PageRowIter<'a> {
    type Item = Vec<String>;

    fn next(&mut self) -> Option<Vec<String>> {
        let mut row: Vec<String> = Vec::new();
        let mut field = String::new();
        let mut quoted = false;
        let mut tail_cr = false;
        while let Some(c) = self.ch.next() {
            if quoted {
                if c == '"' {
                    if self.ch.peek() == Some(&'"') {
                        field.push('"'); // "" -> satu kutip
                        let _ = self.ch.next();
                        tail_cr = false;
                    } else {
                        quoted = false; // kutip penutup
                        tail_cr = false;
                    }
                } else {
                    field.push(c);
                    tail_cr = c == '\r';
                }
                continue;
            }
            if c == '"' {
                quoted = true;
                tail_cr = false;
                continue;
            }
            if c == self.delim {
                row.push(std::mem::take(&mut field));
                tail_cr = false;
                continue;
            }
            if c == '\n' {
                if tail_cr {
                    field.pop(); // \r tepat sebelum \n dibuang
                }
                row.push(std::mem::take(&mut field));
                return Some(row); // baris tengah SELALU dihasilkan
            }
            field.push(c);
            tail_cr = c == '\r';
        }
        // akhir teks: sel terakhir selalu ditutup; baris hanya dihasilkan
        // bila ada sel tak kosong (idem parse_csv_page lawas).
        if tail_cr {
            field.pop(); // \r di ujung teks setelah event terakhir
        }
        row.push(field);
        if row.iter().any(|x| !x.is_empty()) {
            Some(row)
        } else {
            None
        }
    }
}

/// parseCSV GLOBAL halaman (dipakai modul DPD) — sejak v3.5 didelegasikan
/// ke `PageRowIter` (semantik satu sumber; versi lawas mengumpulkan
/// seluruh teks jadi Vec<char> + matriks penuh sekaligus).
pub fn parse_csv_page(text: &str, delim: char) -> Vec<Vec<String>> {
    PageRowIter::new(text, delim).collect()
}

/* ---------------- DBF (dBase III & Visual FoxPro) ---------------- */

pub struct DbfField {
    pub name: String,
    pub ftype: char,
    pub len: u8,
    #[allow(dead_code)] // desimal field DBF (N(d)) — struktur asli dipertahankan
    pub dec: u8,
}

pub struct DbfTable {
    pub fields: Vec<DbfField>,
    pub records: Vec<BTreeMap<String, Value>>,
}

fn cp1252_char(b: u8) -> char {
    // 0x80..0x9F memakai pemetaan Windows-1252; sisanya Latin-1.
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{02C6}',
        '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}',
        '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{0178}',
    ];
    if b >= 0x80 && b < 0xA0 {
        HIGH[(b - 0x80) as usize]
    } else {
        b as char
    }
}

fn cp1252_decode(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| cp1252_char(b)).collect()
}

/// Port 1:1 parseDbf JS (dBase III & VFP; C/N/F/I/B/D/L).
pub fn parse_dbf(buf: &[u8]) -> DbfTable {
    if buf.len() < 32 {
        return DbfTable { fields: Vec::new(), records: Vec::new() };
    }
    let n_rec = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
    let h_size = u16::from_le_bytes([buf[8], buf[9]]) as usize;
    let r_size = u16::from_le_bytes([buf[10], buf[11]]) as usize;
    let mut fields: Vec<DbfField> = Vec::new();
    let mut p = 32usize;
    while p + 32 <= buf.len() && p < h_size.saturating_sub(1) && buf[p] != 0x0D {
        let mut name = String::new();
        for k in 0..11 {
            let b = buf[p + k];
            if b == 0 {
                break;
            }
            name.push(b as char);
        }
        fields.push(DbfField {
            name: js_trim(&name),
            ftype: buf[p + 11] as char,
            len: buf[p + 16],
            dec: buf[p + 17],
        });
        p += 32;
    }
    let mut recs: Vec<BTreeMap<String, Value>> = Vec::new();
    for r in 0..n_rec {
        let base = h_size + r * r_size;
        if base + r_size > buf.len() {
            break;
        }
        if buf[base] == 0x2A {
            continue; // terhapus
        }
        let mut rec = BTreeMap::new();
        let mut o = base + 1;
        for fd in &fields {
            let len = fd.len as usize;
            if o + len > buf.len() {
                break;
            }
            let raw = &buf[o..o + len];
            o += len;
            match fd.ftype {
                'I' => {
                    let b4 = [raw[0], raw[1], raw[2], raw[3]];
                    rec.insert(fd.name.clone(), Value::from(i32::from_le_bytes(b4)));
                }
                'B' => {
                    let b8: [u8; 8] = [raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7]];
                    rec.insert(fd.name.clone(), Value::from(f64::from_le_bytes(b8)));
                }
                'C' => {
                    let s = js_rtrim(&cp1252_decode(raw));
                    rec.insert(fd.name.clone(), Value::String(s));
                }
                'N' | 'F' => {
                    let s = js_trim(&cp1252_decode(raw));
                    let v = if s.is_empty() { 0.0 } else { val(&s) };
                    rec.insert(fd.name.clone(), Value::from(v));
                }
                _ => {
                    let s = js_trim(&cp1252_decode(raw));
                    rec.insert(fd.name.clone(), Value::String(s));
                }
            }
        }
        recs.push(rec);
    }
    DbfTable { fields, records: recs }
}

/* ---------------- kanonikasi JSON untuk uji golden ---------------- */

/// Penulis kanonik: angka -> String(angka) JS; kunci objek terurut.
#[allow(dead_code)] // dipakai uji golden-vector modul mesin
pub fn canon_json(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => if *b { "true".into() } else { "false".into() },
        Value::Number(n) => match n.as_f64() {
            Some(f) => js_num_string(f),
            None => n.to_string(),
        },
        Value::String(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
        Value::Array(a) => {
            let inner: Vec<String> = a.iter().map(canon_json).collect();
            format!("[{}]", inner.join(","))
        }
        Value::Object(m) => {
            let inner: Vec<String> = m
                .iter()
                .map(|(k, x)| format!("\"{}\":{}", k.replace('\\', "\\\\").replace('"', "\\\""), canon_json(x)))
                .collect();
            format!("{{{}}}", inner.join(","))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fmt_num_id() {
        // v3.21: gross CSV ITEM TIDAK BERGERAK — pemisah ribuan "." +
        // desimal "," (id-ID), persis fmt() frontend.
        assert_eq!(fmt_num_id(0.0), "0");
        assert_eq!(fmt_num_id(5000.0), "5.000");
        assert_eq!(fmt_num_id(1600.0), "1.600");
        assert_eq!(fmt_num_id(12500.0), "12.500");
        assert_eq!(fmt_num_id(12345678.0), "12.345.678");
        assert_eq!(fmt_num_id(1234567.5), "1.234.567,5");
        assert_eq!(fmt_num_id(1234.05), "1.234,05");
        assert_eq!(fmt_num_id(999.99), "999,99");
        assert_eq!(fmt_num_id(-2500.0), "-2.500");
        assert_eq!(fmt_num_id(5000.004), "5.000"); // dibulatkan ke 2 desimal
    }

    #[test]
    fn test_urut_az() {
        // v3.21: urut A-Z kolom LOKASI — case-insensitive, trim, stabil
        assert_eq!(urut_az("11.2.1.1.01", "11.3.1.1.01"), std::cmp::Ordering::Less);
        assert_eq!(urut_az("B2", "a1"), std::cmp::Ordering::Greater); // "A1" < "B2"
        assert_eq!(urut_az("A1 ", " a1"), std::cmp::Ordering::Equal);
    }

    #[test]
    fn test_to_num() {
        assert_eq!(to_num(""), 0.0);
        assert_eq!(to_num("  "), 0.0);
        assert_eq!(to_num("12.5"), 12.5);
        assert_eq!(to_num("1e3"), 1000.0);
        assert_eq!(to_num("0x10"), 16.0);
        assert_eq!(to_num("-2.5"), -2.5);
        assert_eq!(to_num("12.5.3"), 0.0); // NaN -> 0
        assert_eq!(to_num("abc"), 0.0);
        assert_eq!(to_num("+7"), 7.0);
    }

    #[test]
    fn test_val() {
        assert_eq!(val("3 B"), 3.0);
        assert_eq!(val("10 HARI"), 10.0);
        assert_eq!(val(".5x"), 0.5);
        assert_eq!(val("-2.75 kg"), -2.75);
        assert_eq!(val("bulan"), 0.0);
    }

    #[test]
    fn test_rounding() {
        // r0 / rd_kkso (Math.round)
        assert_eq!(r0(2.5), 3.0);
        assert_eq!(r0(-2.5), -3.0);
        assert_eq!(rd_kkso(2.675, 2), 2.68); // toFixed9 JS -> 267.5 -> 268
        // rd_exp (toFixed(9) lalu floor(+0.5))
        assert_eq!(rd_exp(2.675, 2), 2.68);
        assert_eq!(rd_exp(123.456789, 2), 123.46);
        assert_eq!(rd_exp(0.0, 2), 0.0);
    }

    #[test]
    fn test_js_tofix() {
        assert_eq!(js_tofix(4.0, 2), "4.00");
        assert_eq!(js_tofix(2.5, 2), "2.50");
        assert_eq!(js_tofix(0.125, 2), "0.13"); // seri ambil lebih besar (JS)
        assert_eq!(js_tofix(-0.125, 2), "-0.13"); // V8: seri menjauhi nol
        assert_eq!(js_tofix(4.35, 1), "4.3"); // artefak biner sama dgn JS
        assert_eq!(js_tofix(1.005, 2), "1.00"); // kasus klasik JS
        assert_eq!(js_tofix(13.17, 2), "13.17");
        assert_eq!(js_tofix(25.33, 2), "25.33");
        assert_eq!(js_tofix(0.0, 2), "0.00");
    }

    #[test]
    fn test_js_num_string() {
        assert_eq!(js_num_string(10.0), "10");
        assert_eq!(js_num_string(2.5), "2.5");
        assert_eq!(js_num_string(0.0), "0");
        assert_eq!(js_num_string(-3.0), "-3");
    }

    #[test]
    fn test_csv_kkso() {
        let rows = parse_csv_rows_kkso("A;B;C\n1;2;3\n");
        assert_eq!(rows, vec![vec!["A", "B", "C"], vec!["1", "2", "3"]]);
        let rows = parse_csv_rows_kkso("A,B\n\"x,y\",2\n");
        assert_eq!(rows, vec![vec!["A", "B"], vec!["x,y", "2"]]);
        // baris kosong dibuang
        let rows = parse_csv_rows_kkso("A,B\n\n1,2\n");
        assert_eq!(rows.len(), 2);
        // BOM dibuang
        let rows = parse_csv_rows_kkso("\u{feff}A,B\n1,2\r\n");
        assert_eq!(rows, vec![vec!["A", "B"], vec!["1", "2"]]);
    }

    #[test]
    fn test_csv_expdate() {
        let rows = parse_csv_exp("A,B\n1,2\n");
        assert_eq!(rows, vec![vec!["A", "B"], vec!["1", "2"]]);
        // kutip hanya membuka saat field kosong (quirk EXPDATE)
        let rows = parse_csv_exp("a\"b,c\n");
        assert_eq!(rows, vec![vec!["a\"b", "c"]]);
        let rows = parse_csv_exp("\"a,b\",c\n");
        assert_eq!(rows, vec![vec!["a,b", "c"]]);
    }

    #[test]
    fn test_csv_page() {
        // parseCSV global: kutip ganda jadi satu kutip
        let rows = parse_csv_page("A,\"q\"\"z\"\n", ',');
        assert_eq!(rows, vec![vec!["A", "q\"z"]]);
        let rows = parse_csv_page("A,\"x,y\"\n", ',');
        assert_eq!(rows, vec![vec!["A", "x,y"]]);
        let rows = parse_csv_page("A,1\r\nB,2\r\n", ',');
        assert_eq!(rows, vec![vec!["A", "1"], vec!["B", "2"]]);
        // baris terakhir kosong tidak ditambah
        let rows = parse_csv_page("A,B\n1,2\n", ',');
        assert_eq!(rows.len(), 2);

        // ---- tepi semantik (v3.5: kunci ekuivalensi PageRowIter streaming) ----
        // teks kosong -> tidak ada baris
        assert_eq!(parse_csv_page("", ','), Vec::<Vec<String>>::new());
        // tanpa newline akhir -> baris terakhir tetap dihasilkan
        assert_eq!(parse_csv_page("A,1", ','), vec![vec!["A", "1"]]);
        // \r di ujung teks (luar kutip) dibuang dari sel terakhir
        assert_eq!(parse_csv_page("A,1\r", ','), vec![vec!["A", "1"]]);
        // baris "\r\n" menghasilkan SATU baris [""] (baris kosong sah di tengah teks)
        assert_eq!(parse_csv_page("\r\n", ','), vec![vec![""]]);
        // kutip tak tertutup: seluruh sisa menjadi isi sel
        assert_eq!(parse_csv_page("\"a,b", ','), vec![vec!["a,b"]]);
        // \r di ujung teks DALAM kutip tak tertutup -> dibuang (posisi > event terakhir)
        assert_eq!(parse_csv_page("\"a\r", ','), vec![vec!["a"]]);
        // \r DI DALAM kutip yang tertutup -> DIPERTAHANKAN
        assert_eq!(parse_csv_page("\"a\r\"", ','), vec![vec!["a\r"]]);
        // \r sesudah kutip penutup (luar kutip) di ujung teks -> dibuang
        assert_eq!(parse_csv_page("\"a\"\r", ','), vec![vec!["a"]]);
        // seluruh baris koma saja -> tidak ada baris (semua sel kosong)
        assert_eq!(parse_csv_page(",,", ','), Vec::<Vec<String>>::new());
    }

    #[test]
    fn test_dates() {
        assert_eq!(ddmmyyyy("20/11/2025"), "20251120");
        assert_eq!(ddmmyyyy(" 31/02/2025 "), "");
        assert_eq!(ddmmyyyy("29/02/2024"), "20240229");
        assert_eq!(ddmmyyyy("29/02/2025 "), "");
        assert_eq!(fmt_date("20251120"), "20/11/2025");
        assert_eq!(day_no("19700101"), 0);
        assert_eq!(day_no("19700102"), 1);
        assert_eq!(ms_to_ymd(0), "19700101");
    }

    #[test]
    fn test_fields() {
        assert_eq!(ch("Indomie Goreng", 8), "Indomie ");
        assert_eq!(pad_js("SB", 4), "SB  ");
        assert_eq!(right_js("3 BULAN", 5, 8), "ULAN "); // persis JS: slice(-5)
        assert_eq!(right_js("3 BULAN", 6, 8), "BULAN ");
        assert!(starts("TDKPICK X", "TDKPICK"));
        assert!(blank_key(" "));
        assert!(!blank_key("A"));
    }

    #[test]
    fn test_dbf() {
        // DBF mini: 1 field C(8) "PRDCD", 1 record "00000001"
        let mut b: Vec<u8> = vec![0x03; 32];
        let name = b"PRDCD\0\0\0\0\0";
        b[0] = 0x03;
        b[1] = 99; b[2] = 11; b[3] = 24;
        let n_rec: u32 = 1;
        b[4..8].copy_from_slice(&n_rec.to_le_bytes());
        let h_size: u16 = 32 + 32 + 1;
        b[8..10].copy_from_slice(&h_size.to_le_bytes());
        let r_size: u16 = 1 + 8;
        b[10..12].copy_from_slice(&r_size.to_le_bytes());
        let mut f = vec![0u8; 32];
        f[..6].copy_from_slice(&name[..6]);
        f[11] = b'C';
        f[16] = 8;
        b.extend_from_slice(&f);
        b.push(0x0D);
        b.push(b' ');
        b.extend_from_slice(b"00000001");
        b.push(0x1A);
        let t = parse_dbf(&b);
        assert_eq!(t.fields.len(), 1);
        assert_eq!(t.fields[0].name, "PRDCD");
        assert_eq!(t.records.len(), 1);
        assert_eq!(t.records[0]["PRDCD"].as_str().unwrap(), "00000001");
    }

}
