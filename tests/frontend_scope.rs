// v3.17.2 (perbaikan tombol MASUK) — UJI STATIS LINTAS-SCOPE SKRIP.
//
// AKAR MASALAH yang dijaga uji ini: index.html tersusun dari banyak blok
// <script> yang SALING TERPISAH (scope per blok). Jembatan API lokal
// (pj = POST + token + suntik sesi, post = POST + token) didefinisikan di
// dalam IIFE blok "npbNative" — sejak v2.99 blok lain (npbLogin, lalu
// npbSumberModule di v3.12+) memanggil pj()/post() LANGSUNG tanpa
// kualifikasi. Karena keduanya tidak pernah diekspos ke scope global,
// SETIAP klik MASUK sejak v3.8 melempar ReferenceError "pj is not defined"
// di dalam promise — login gagal TANPA pesan; tombol terasa mati (laporan
// pemilik: "tombol masuk tidak bekerja"). Galat hanya terlihat di
// error-log host sebagai baris [promise].
//
// Uji ini memindai INDEX_HTML secara statis (frontend tak punya harness
// uji JS — pola yang sama dengan tests/frontend_skema.rs) dan menjaga
// EMPAT invariant agar kelas bug ini tidak kembali:
//   A. blok npbNative WAJIB mengekspos jembatan ke scope global
//      (window.pj= / window.post=) di jalur aplikasi (?npb= ada);
//   B. jalur browser-biasa (tanpa ?npb=) WAJIB tetap menyediakan
//      window.pj/window.post penolakan-jelas (NoHostError) — supaya
//      kegagalan SELALU tampak sebagai pesan, bukan ReferenceError diam;
//   C. setiap blok <script> yang memanggil pj()/post() tanpa kualifikasi
//      harus puas syarat A (atau mendefinisikan keduanya sendiri).
//   D. (v3.17.3) LOGIN CADANGAN LOKAL: backend hanya mengenal folder yang
//      DICATAT HOST + akun tertanam — folder tersambung lewat pemilih
//      WebView2 tidak terlihat host, jadi verifikasi lokal pra-v3.8 wajib
//      tetap ada sebagai cadangan (tanpa sesi backend, rate-limit
//      dihormati); ganti sandi punya cadangan setara.
//   E. (v3.25+) LIQUID GLASS + SALIN TEKS HANYA PBRO + PERFORMA + TAMPILAN:
//      blok <style id="npbGlass"> wajib ada dan memuat (1) material kaca
//      HANYA untuk KOTAK LUAR (.card/.npbFeat/login/modal — klarifikasi
//      pemilik v3.25.3: "hanya kolom luar saja yang diberi liquid glass,
//      yang dalam jangan"); (1b) elemen DALAM kartu (chip .cpStat, kartu
//      statistik, tabel, isian, panel) TIDAK boleh disentuh kaca;
//      (1c) teks KECIL (pil/aturan/catatan/status) TANPA gelembung — polos
//      (v3.25.2), (2) user-select:none global, (3) user-select:text
//      HANYA untuk #pbroResults — seleksi teks di luar PBRO tidak boleh
//      diaktifkan kembali, (4) PERFORMA: backdrop-filter pada elemen STATIS
//      dalam aliran gulir DILARANG (laporan pemilik "aplikasi terasa berat":
//      110 permukaan blur serentak = gulir 19 FPS vs 60 FPS; bahkan 6
//      permukaan blur besar = 28 FPS) — blur hanya boleh di lapisan
//      melayang (kartu login/modal) dan keadaan :hover; latar body yang
//      terkunci-gulir (fixed background attachment) juga dilarang karena
//      memaksa repaint penuh tiap frame.
//
// Uji ini sengaja TIDAK mencoba mem-parse JavaScript sepenuhnya — ia
// hanya mematok pola spesifik yang dipakai kode nyata (panggilan
// `pj(` / `post(` tidak didahului `.` atau `$`), sehingga cukup kuat
// menangkap regresi kelas ini tanpa parser JS penuh.

const HTML: &str = include_str!("../src/frontend.rs");

/// Satu blok <script ...> ... </script> (batas baris).
struct Blok {
    id: String,
    isi: String,
}

/// Pisahkan INDEX_HTML menjadi daftar blok <script> (id dari atribut;
/// blok tanpa id diberi nama "anon<n>").
fn blok_script() -> Vec<Blok> {
    let mut out = Vec::new();
    let sisa = HTML
        .split("<script")
        .skip(1) // bagian sebelum <script pertama
        .map(|s| s.strip_prefix(' ').unwrap_or(s));
    for (n, bagian) in sisa.enumerate() {
        // potong sampai </script> pertama (isi blok)
        let Some(isi) = bagian.split("</script>").next() else {
            continue;
        };
        // id dari tag pembuka: <script id="...">
        let id = isi
            .split('>')
            .next()
            .and_then(|tag| {
                tag.split("id=\"").nth(1).map(|s| s.split('"').next().unwrap_or("").to_string())
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("anon{}", n + 1));
        out.push(Blok { id, isi: isi.to_string() });
    }
    out
}

/// Apakah teks memuat panggilan `pj(` / `post(` TANPA kualifikasi
/// (tidak didahului '.', '$', '_' atau huruf/angka — mengecualikan
/// `__NPB.post(`, `window.pj(`, `npbPj(`, `x.post(`, `dgEkspor(` dll).
fn panggilan_bugil(teks: &str, nama: &str) -> bool {
    let bait = teks.as_bytes();
    let pat = format!("{}(", nama);
    let mut dari = 0;
    while let Some(pos) = teks[dari..].find(&pat) {
        let i = dari + pos;
        let sebelum_ok = i == 0
            || {
                let c = bait[i - 1];
                !(c == b'.' || c == b'$' || c == b'_' || c.is_ascii_alphanumeric())
            };
        // definisi sendiri ("function pj(" / "pj =") bukan pemanggilan
        let sekitar = &teks[i.saturating_sub(12)..(i + pat.len()).min(teks.len())];
        let definisi = sekitar.contains("function ") || sekitar.contains("= function");
        if sebelum_ok && !definisi {
            return true;
        }
        dari = i + pat.len();
    }
    false
}

/// Apakah blok MENDFINISIKAN sendiri pj/post lokal.
fn definisi_sendiri(teks: &str, nama: &str) -> bool {
    teks.contains(&format!("function {}(", nama))
        || teks.contains(&format!("var {} =", nama))
        || teks.contains(&format!("window.{} =", nama))
}

#[test]
fn uji_jembatan_pj_post_ekspos_global() {
    let blok = blok_script();
    let nat = blok
        .iter()
        .find(|b| b.id == "npbNative")
        .expect("blok npbNative harus ada");

    // A. jalur aplikasi: window.pj= / window.post= WAJIB diekspos.
    //    (letak persisnya boleh berapa pun di dalam IIFE; yang penting
    //    penetapan global itu ada.)
    assert!(
        nat.isi.contains("window.pj=pj;"),
        "npbNative harus mengekspos window.pj=pj; — tanpa ini SETIAP login (auth/login) melempar ReferenceError diam-diam (bug v3.8–v3.17.1: tombol MASUK tidak bekerja)"
    );
    assert!(
        nat.isi.contains("window.post=post;"),
        "npbNative harus mengekspos window.post=post; — npbSumberModule (diagnostic/export) memanggil post() tanpa kualifikasi"
    );

    // B. jalur browser biasa (tanpa host): tetap ada window.pj/window.post
    //    yang menolak jelas — pengguna lihat pesan, bukan tombol mati.
    let cabang_biasa = nat
        .isi
        .split("if(!q){")
        .nth(1)
        .and_then(|s| s.split("return;").next())
        .expect("cabang browser-biasa if(!q){...return;} harus ada di npbNative");
    assert!(
        cabang_biasa.contains("window.pj=") && cabang_biasa.contains("window.post="),
        "cabang browser-biasa npbNative harus menyediakan window.pj/window.post penolakan (NoHostError) supaya galat selalu tampak sebagai pesan"
    );
}

#[test]
fn uji_blok_lain_pakai_pj_post_terjaga() {
    let blok = blok_script();
    let nat = blok
        .iter()
        .find(|b| b.id == "npbNative")
        .expect("blok npbNative harus ada");
    let terekspos = nat.isi.contains("window.pj=pj;") && nat.isi.contains("window.post=post;");

    // C. setiap blok pemanggil tanpa kualifikasi tergantung pada eksposisi
    //    global (atau definisi sendiri) — daftar semua pelanggar sekaligus
    //    supaya kegagalan uji langsung menunjuk bloknya.
    let mut pelanggar = Vec::new();
    for b in &blok {
        if b.id == "npbNative" {
            continue;
        }
        for nama in ["pj", "post"] {
            if panggilan_bugil(&b.isi, nama)
                && !definisi_sendiri(&b.isi, nama)
                && !terekspos
            {
                pelanggar.push(format!("blok {} memanggil {}() tanpa kualifikasi", b.id, nama));
            }
        }
    }
    assert!(
        pelanggar.is_empty(),
        "panggilan pj()/post() lintas-scope tanpa jembatan global: {:?} — ekspos window.pj/window.post di npbNative (lihat uji_jembatan_pj_post_ekspos_global)",
        pelanggar
    );

    // daftar blok pemakai jembatan — kutub dokumentasi: kalau blok ini
    // berubah nama/dihapus, tinjau ulang pemakaiannya.
    let pemakai: Vec<String> = blok
        .iter()
        .filter(|b| {
            b.id != "npbNative"
                && (panggilan_bugil(&b.isi, "pj") || panggilan_bugil(&b.isi, "post"))
        })
        .map(|b| b.id.clone())
        .collect();
    assert_eq!(
        pemakai,
        vec!["npbLogin".to_string(), "npbSumberModule".to_string()],
        "blok pemakai pj/post saat ini: npbLogin (auth/login, auth/logout, ganti sandi) + npbSumberModule (backup/status, health, diagnostic, diagnostic/export) — perubahan daftar ini harus disertai peninjauan scope"
    );
}

#[test]
fn uji_do_login_galat_sinkron_tertangkap() {
    // v3.17.2: panggilan auth/login di doLogin/savePassword dibungkus
    // Promise.resolve().then(...) — pelajaran dari bug: lempar-sinkron
    // (ReferenceError) lolos dari .catch dan login mati TANPA pesan.
    // Pola ini memastikan galat apa pun (termasuk regresi jembatan)
    // SELALU sampai ke gagalLogin/showErr sebagai pesan pengguna.
    let login = blok_script()
        .into_iter()
        .find(|b| b.id == "npbLogin")
        .expect("blok npbLogin harus ada");
    let n_bungkus = login.isi.matches("Promise.resolve().then(function () {").count()
        + login.isi.matches("Promise.resolve().then(function(){").count();
    assert!(
        n_bungkus >= 2,
        "doLogin dan savePassword harus memanggil pj('auth/login',...) lewat pembungkus Promise.resolve().then(...) supaya galat sinkron tertangkap .catch (ditemukan: {} pembungkus)",
        n_bungkus
    );
}

/// v3.17.3 (perbaikan "hanya akun npb yang bisa masuk") — LOGIN CADANGAN
/// LOKAL. Backend (verifikator tunggal sejak v3.8) hanya membaca FOLDER
/// DATA yang DICATAT HOST + akun tertanam; folder tersambung lewat pemilih
/// WebView2 tidak pernah dilihat host, sehingga semua akun folder ditolak
/// (hanya npb lolos). Uji ini menjaga agar cadangan lokal tidak hilang
/// lagi: kedua cabang gagal auth/login di doLogin HARUS melewati
/// loginCadangan, yang (a) menghormati kunci rate-limit backend, (b) hanya
/// menerima rekaman dengan s+hash sah dan hashPw yang cocok, (c) tidak
/// pernah menyetel sesi backend; ganti sandi punya cadangan setara.
#[test]
fn uji_login_cadangan_lokal() {
    let login = blok_script()
        .into_iter()
        .find(|b| b.id == "npbLogin")
        .expect("blok npbLogin harus ada");

    // fungsi cadangan ada + dipakai di KEDUA cabang gagal (tanpa sesi & .catch)
    assert!(
        login.isi.contains("function loginCadangan("),
        "loginCadangan harus ada di npbLogin — tanpa ini akun folder pada komputer yang foldernya TIDAK tercatat host (pemilih WebView2) tidak bisa masuk sama sekali (bug v3.8–v3.17.2: hanya akun tertanam npb yang lolos)"
    );
    assert!(
        login.isi.contains("loginCadangan(u, p, null, synced);"),
        "cabang .then tanpa sesi harus memanggil loginCadangan"
    );
    assert!(
        login.isi.contains("loginCadangan(u, p, e, synced);"),
        "cabang .catch harus memanggil loginCadangan"
    );

    // (a) kunci rate-limit backend dihormati — "Terlalu banyak" tidak dicoba lokal
    let n_hormat = login
        .isi
        .matches("pesanAwal.indexOf(\"Terlalu banyak\") === 0")
        .count();
    assert_eq!(
        n_hormat, 1,
        "loginCadangan wajib memeriksa pesan rate-limit backend sebelum mencoba verifikasi lokal"
    );

    // (b) verifikasi lokal: rekaman dengan s+hash sah + hashPw yang cocok
    assert!(
        login.isi.contains("user.s && user.h && String(hashPw(user.s, p)) === String(user.h)"),
        "loginCadangan hanya boleh menerima bila salt+hash terisi dan hashPw(salt, sandi) cocok — hash kosong (sudah dihapus backend lewat migrasi Argon2id) tidak akan pernah cocok"
    );

    // (c) login cadangan TANPA sesi backend — penanda sesi terbatas disetel,
    //     sesi backend justru dikosongkan (aksi admin tetap dijaga T3)
    assert!(
        login.isi.contains("window.__npbLoginLokal = true;"),
        "login cadangan wajib menandai __npbLoginLokal (chip peringatan admin)"
    );
    assert!(
        login.isi.contains("window.__npbSesiBackend = \"\";\n      window.__npbLoginLokal = true;"),
        "login cadangan tidak boleh membawa sesi backend (keamanan T3: gerbang admin tetap berbasis sesi)"
    );

    // ganti sandi: cadangan setara (sandi lama diverifikasi lokal)
    assert!(
        login.isi.contains("function sandiLamaDitolak("),
        "savePassword wajib punya cadangan lokal (sandiLamaDitolak) — akun yang tidak dikenal backend tetap harus bisa ganti sandi"
    );
    assert!(
        login.isi.contains("cu.s && cu.h && String(hashPw(cu.s, o)) === String(cu.h)"),
        "cadangan ganti sandi memverifikasi sandi lama terhadap salt+hash lokal"
    );

    // chip admin: tanda "sesi admin nonaktif" untuk login cadangan
    assert!(
        login.isi.contains("__npbLoginLokal && u.r === \"admin\""),
        "doUnlock wajib menandai admin login-cadangan (sesi admin nonaktif) supaya jelas kenapa aksi host ditolak"
    );
}

/// v3.25 (permintaan pemilik 2027-01-02) — LIQUID GLASS + SALIN TEKS
/// HANYA PBRO + PERFORMA (revisi "aplikasi terasa berat") + TAMPILAN
/// (v3.25.2: "kolom teks kecil diberi gelembung keliatan aneh; background
/// terlalu menyala tidak elegan"; v3.25.3: "hanya kolom luar saja yang
/// diberi liquid glass, yang dalam jangan" — chip status SLOT FILE).
/// Menjaga invariant desain DAN invariant performa:
/// (1) blok <style id="npbGlass"> ada; material kaca HANYA pada KOTAK
///     LUAR: .card (pembungkus fitur), .npbFeat (kartu menu utama),
///     kartu login/modal (blur);
/// (1b) elemen DALAM kartu TIDAK boleh kaca — chip .cpStat (SLOT FILE)
///     tidak boleh muncul di blok ini sama sekali; material kaca tidak
///     boleh menyelektor elemen dalam (.stat/.percentCard/.drop/.tablewrap/
///     .cpPanel/.cpLog/.cpLogWrap/isian);
/// (1c) teks KECIL (pil/aturan/catatan/status) TANPA gelembung — polos;
/// (2) wallpaper warna = SATU lapisan body::before position:fixed yang
///     terkomposit sekali — bukan latar body terkunci-gulir;
/// (3) backdrop-filter HANYA pada lapisan melayang (kartu login/modal)
///     dan keadaan :hover — elemen statis dalam aliran gulir dilarang
///     memakainya (pelajaran terukur: 110 blur = 19 FPS, 6 blur besar =
///     28 FPS, tanpa blur = 60 FPS pada layar hasil PBRO 120 ribu baris);
/// (4) seleksi teks dimatikan global (body user-select:none);
/// (5) seleksi teks diaktifkan HANYA untuk #pbroResults — tidak ada
///     selektor user-select:text lain di luar input/kontrol formulir.
#[test]
fn uji_liquid_glass_dan_salin_pbro() {
    // blok gaya kaca harus ada sebagai blok <style> tersendiri
    let glass = HTML
        .split("<style id=\"npbGlass\">")
        .nth(1)
        .and_then(|s| s.split("</style>").next())
        .expect("blok <style id=\"npbGlass\"> harus ada di INDEX_HTML (v3.25)");

    // (1) material kaca HANYA untuk KOTAK LUAR: .card + .npbFeat
    //     (klarifikasi pemilik v3.25.3: "hanya kolom luar saja yang
    //     diberi liquid glass, yang dalam jangan")
    assert!(
        glass.contains(".card{background:linear-gradient(165deg,rgba(255,255,255,"),
        "kotak luar .card (pembungkus fitur) wajib berbahan kaca dengan kilau gradasi"
    );
    assert!(
        glass.contains(".npbFeat{background:linear-gradient(160deg,rgba(255,255,255,"),
        "kotak luar .npbFeat (kartu MENU UTAMA) wajib berbahan kaca"
    );

    // (1b) elemen DALAM kartu TIDAK boleh kaca: tidak ada baris gaya
    //      (non-komentar) yang menyelektor elemen dalam dengan material
    //      kaca (gradasi kaca putih) — termasuk chip status SLOT FILE
    //      .cpStat yang sama sekali tidak boleh muncul di blok ini.
    let mut dalam_komentar = false;
    for l in glass.lines() {
        if dalam_komentar {
            if l.contains("*/") { dalam_komentar = false; }
            continue;
        }
        let t = l.trim_start();
        if t.starts_with("/*") {
            if !l.contains("*/") { dalam_komentar = true; }
            continue;
        }
        assert!(
            !l.contains(".cpStat"),
            "chip status SLOT FILE .cpStat TIDAK boleh diberi gaya kaca apa pun (laporan pemilik v3.25.3: chip dalam kartu jangan kaca) — baris: {}",
            t
        );
        if l.contains("linear-gradient(16") && l.contains("rgba(255,255,255,") {
            assert!(
                l.contains(".card{") || l.contains(".npbFeat") || l.contains("#npbGate"),
                "material kaca (gradasi kaca putih) hanya boleh untuk KOTAK LUAR (.card/.npbFeat/login) — baris melanggar: {}",
                t
            );
        }
    }

    // (1c) teks KECIL tetap polos tanpa gelembung (v3.25.2)
    assert!(
        glass.contains(".pill,.rule{background:transparent;border:0;box-shadow:none"),
        "teks kecil (pil/aturan) wajib dinetralkan total — polos tanpa kotak/latar (revisi pemilik v3.25.2: gelembung pada teks kecil terlihat aneh)"
    );

    // (2) wallpaper: lapisan body::before position:fixed (dicat SEKALI,
    //     terkomposit) — bukan latar body yang terkunci gulir
    assert!(
        glass.contains("body::before{content:\"\";position:fixed;inset:0;z-index:-1"),
        "wallpaper warna wajib berupa lapisan body::before position:fixed (satu lapisan terkomposit) — bukan isian body langsung"
    );
    assert!(
        !glass.contains("background-attachment"),
        "latar terkunci-gulir (fixed background attachment) DILARANG — memaksa repaint penuh tiap frame gulir (akibat terukur: gulir berat)"
    );

    // (3) backdrop-filter HANYA untuk lapisan melayang / keadaan :hover —
    //     elemen statis dalam aliran gulir dilarang (performa GPU).
    //     (komentar /* multi-baris */ dilewati; "backdrop-filter" di daftar
    //     transition bukan penerapan blur — yang diperiksa adalah
    //     deklarasi "backdrop-filter:blur" pada CSS.)
    let mut dalam_komentar = false;
    let pelanggar: Vec<&str> = glass
        .lines()
        .filter(|l| {
            if dalam_komentar {
                if l.contains("*/") { dalam_komentar = false; }
                return false;
            }
            if l.trim_start().starts_with("/*") {
                if !l.contains("*/") { dalam_komentar = true; }
                return false;
            }
            l.contains("backdrop-filter:blur")
        })
        .filter(|l| !(l.contains("#npbGate") || l.contains(".npbModal") || l.contains(":hover")))
        .collect();
    assert!(
        pelanggar.is_empty(),
        "backdrop-filter pada elemen statis aliran gulir DILARANG (blur serentak = gulir 19-28 FPS vs 60 FPS): {:?} — blur hanya untuk lapisan melayang (#npbGate/.npbModal) atau keadaan :hover",
        pelanggar
    );
    assert!(
        glass.contains("body #npbGate .npbCard,body #npbGate .npbSide,.npbModal .npbMCard{"),
        "kartu login & modal (lapisan melayang) tetap memakai kaca blur"
    );

    // (4) seleksi teks dimatikan global
    assert!(
        glass.contains("body{-webkit-user-select:none;user-select:none}"),
        "seleksi teks dimatikan di seluruh aplikasi (kaca + anti salin) — hanya PBRO boleh menyalin"
    );

    // (5) user-select:text HANYA untuk kontrol formulir + #pbroResults
    let seleksi_text: Vec<&str> = glass
        .lines()
        .filter(|l| l.contains("user-select:text"))
        .collect();
    for l in &seleksi_text {
        assert!(
            l.contains("input,textarea,select") || l.contains("#pbroResults"),
            "user-select:text hanya boleh untuk kontrol formulir (input,textarea,select) dan #pbroResults — baris melanggar: {}",
            l.trim()
        );
    }
    assert!(
        glass.contains("#pbroResults{-webkit-user-select:text;user-select:text}"),
        "area hasil PBRO (#pbroResults: Hasil 1 PBRO + Hasil 2 FT + Tabel Pencarian) wajib bisa menyalin teks"
    );

    // elemen hasil PBRO tetap ada di markup (jangkar ID tidak boleh hilang)
    for id in ["pTotalQty", "pStoreCount", "ftQty", "searchUnifiedBody"] {
        assert!(
            HTML.contains(&format!("id=\"{}\"", id)),
            "elemen hasil PBRO #{} harus tetap ada (nilai yang bisa disalin)",
            id
        );
    }
}
