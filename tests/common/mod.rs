// Modul bersama uji integrasi: klien HTTP mentah (std, tanpa dependensi
// baru) + spawner server uji Bli (binari target/debug/Bli mode Linux).
// Pengganti curl/jq/rg dari skrip shell lama (test-api.sh / test-update.sh).

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Resp {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Resp {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or(serde_json::Value::Null)
    }
    pub fn header(&self, nama: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(nama))
            .map(|(_, v)| v.as_str())
    }
    pub fn ada(&self, jarum: &str) -> bool {
        self.text().contains(jarum)
    }
}

/// Uraikan bingkai Transfer-Encoding: chunked: {hexsize}\r\n data \r\n}*0.
/// Isi rusak/tersisa (respons terpotong) dikembalikan apa adanya — uji
/// berikutnya akan menolak JSON-nya.
fn urai_chunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let pos = match b.windows(2).position(|w| w == b"\r\n") {
            Some(p) => p,
            None => {
                out.extend_from_slice(b);
                return out;
            }
        };
        let kepala = String::from_utf8_lossy(&b[..pos]);
        let n = usize::from_str_radix(kepala.trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
        if n == 0 {
            return out; // chunk penutup
        }
        let mulai = (pos + 2).min(b.len());
        let akhir = (mulai + n).min(b.len());
        out.extend_from_slice(&b[mulai..akhir]);
        b = if akhir + 2 <= b.len() { &b[akhir + 2..] } else { &[] };
    }
}

/// Satu permintaan HTTP/1.1 ke 127.0.0.1:port (Connection: close).
pub fn http(port: u16, method: &str, url: &str, headers: &[(&str, &str)], body: &[u8]) -> Resp {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("gagal sambung ke server uji");
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let mut req = format!("{} {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n", method, url, port);
    let body_len = if method == "POST" || method == "PUT" { Some(body.len()) } else { None };
    for (k, v) in headers {
        req.push_str(&format!("{}: {}\r\n", k, v));
    }
    if let Some(n) = body_len {
        req.push_str(&format!("Content-Length: {}\r\n", n));
    }
    req.push_str("Connection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    if body_len.is_some() && !body.is_empty() {
        stream.write_all(body).unwrap();
    }
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();

    // pisahkan kepala dan isi
    let pos = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("respon tanpa pemisah kepala");
    let kepala = String::from_utf8_lossy(&buf[..pos]).to_string();
    let mut body = buf[pos + 4..].to_vec();
    // v3.9: respons BESAR dikirim tiny_http dengan Transfer-Encoding:
    // chunked (respons kecil memakai Content-Length) — urai bingkai chunk
    // supaya isi JSON tetap terbaca uji (permintaan berat besar kini
    // melewati kolam jobq dan membalas isi multi-MB).
    let chunked = kepala
        .lines()
        .any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked"));
    if chunked {
        body = urai_chunk(&body);
    }
    let mut baris = kepala.lines();
    let status: u16 = baris
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let headers = baris
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    Resp { status, headers, body }
}

/// v2.99 (blueprint T3) — akun khusus uji CI: sandi DIKETAHUI uji.
/// Hash dihitung runtime dengan mesin yang sama dengan produksi
/// (bli::auth::hash_pw) sehingga jalur verifikasi nyata teruji.
pub const UJI_ADMIN_USER: &str = "adminuji";
pub const UJI_ADMIN_SANDI: &str = "sandi-admin-uji";
pub const UJI_OP_USER: &str = "operatoruji";
pub const UJI_OP_SANDI: &str = "sandi-op-uji";

/// Tulis daftar akun uji UNTUK SATU SERVER dan kembalikan jalurnya —
/// dipasang ke env BLI_TEST_AKUN_JSON oleh spawn_di. Format {users:[...]}
/// PERSIS akun\pengguna.json produksi.
/// v3.8 (T12): file kini UNIK PER SERVER (bukan lagi sekali per proses
/// uji) — backend menghapus s/h dari file ini saat migrasi Argon2id,
/// jadi berbagi satu file antar server akan membuat server berikutnya
/// kehilangan kredensial (hash sudah terhapus, bayangan milik server
/// lain tidak ada).
fn tulis_akun_uji() -> PathBuf {
    static URUT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = URUT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let p = std::env::temp_dir().join(format!(
        "bli-akun-uji-{}-{}.json",
        std::process::id(),
        n
    ));
    {
        let garam = "garam-uji-01";
        let txt = format!(
            r#"{{"users":[{{"u":"{}","n":"Admin Uji","r":"admin","s":"{}","h":"{}"}},{{"u":"{}","n":"Operator Uji","r":"operator","s":"{}","h":"{}"}}]}}"#,
            UJI_ADMIN_USER,
            garam,
            bli::auth::hash_pw(garam, UJI_ADMIN_SANDI),
            UJI_OP_USER,
            garam,
            bli::auth::hash_pw(garam, UJI_OP_SANDI),
        );
        std::fs::write(&p, txt).expect("gagal menulis daftar akun uji");
    }
    p
}

/// Pencatat jumlah laporan PASS/FAIL ala skrip shell lama.
pub struct PassFail {
    pub pass: usize,
    pub fail: usize,
}

impl PassFail {
    pub fn new() -> Self {
        PassFail { pass: 0, fail: 0 }
    }
    pub fn ok(&mut self, msg: &str) {
        self.pass += 1;
        println!("  ok   - {}", msg);
    }
    pub fn bad(&mut self, msg: &str) {
        self.fail += 1;
        println!("  GAGAL- {}", msg);
    }
    pub fn cek(&mut self, kondisi: bool, msg_ok: &str, msg_bad: &str) {
        if kondisi {
            self.ok(msg_ok);
        } else {
            self.bad(msg_bad);
        }
    }
    pub fn ringkas(&self) -> bool {
        println!("\nHASIL: {} lulus, {} gagal", self.pass, self.fail);
        self.fail == 0
    }
}

/// Server uji Bli: binari target/debug/Bli dijalankan pada port bebas
/// dengan folder aplikasi BLI_APP_DIR + BLI_CONFIG (dan env tambahan),
/// token dibaca dari keluaran standar.
pub struct Server {
    pub port: u16,
    pub token: String,
    child: std::process::Child,
    pub app_dir: PathBuf,
    pub test_dir: PathBuf,
    pub log_path: PathBuf,
    /// v3.01 (T6): jalur file rekaman bayangan sandi (sesi-sandi.json)
    /// milik server uji ini (env BLI_TEST_SANDI_JSON).
    pub sandi_path: PathBuf,
    /// v3.8 (T12): jalur daftar akun uji milik server ini
    /// (env BLI_TEST_AKUN_JSON) — s/h di dalamnya terhapus backend saat
    /// migrasi Argon2id selesai.
    pub akun_path: PathBuf,
}

impl Server {
    pub fn spawn(tag: &str, env_tambahan: &[(&str, &str)]) -> Server {
        let test_dir = std::env::temp_dir().join(format!(
            "bli-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        let app_dir = test_dir.join("app");
        std::fs::create_dir_all(&app_dir).expect("gagal membuat folder uji");
        Server::spawn_di(tag, &test_dir, &app_dir, env_tambahan)
    }

    pub fn spawn_di(
        _tag: &str,
        test_dir: &Path,
        app_dir: &Path,
        env_tambahan: &[(&str, &str)],
    ) -> Server {
        // pilih port bebas: ikat lalu lepas (race kecil, diterima — sama
        // seperti pola skrip lama yang memakai port tetap).
        let port = {
            let l = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("gagal memilih port");
            l.local_addr().unwrap().port()
        };
        let log_path = test_dir.join("server.log");
        let log_file = std::fs::File::create(&log_path).expect("gagal membuat log server");
        // v3.01 (blueprint T6): file rekaman bayangan sandi Argon2id milik
        // server uji ini (tiap server punya folder uji sendiri).
        let sandi_path = test_dir.join("sesi-sandi.json");
        // v3.8 (T12): jalur daftar akun uji milik server ini (dipakai uji
        // integrasi untuk membuktikan s/h terhapus dari file akun).
        let akun_path = tulis_akun_uji();
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_Bli"));
        cmd.arg(port.to_string())
            .env("BLI_APP_DIR", app_dir)
            .env("BLI_CONFIG", test_dir.join("config.json"))
            // v2.99 (blueprint T3): tiap server uji otomatis dapat daftar
            // akun uji (admin + operator, sandi diketahui) lewat seam env
            // — backend kini menerima /api/auth/login sungguhan.
            .env("BLI_TEST_AKUN_JSON", &akun_path)
            .env("BLI_TEST_SANDI_JSON", &sandi_path)
            .stdout(std::process::Stdio::from(log_file))
            .stderr(std::process::Stdio::null());
        for (k, v) in env_tambahan {
            cmd.env(k, v);
        }
        let child = cmd.spawn().expect("gagal menjalankan binari uji Bli");

        // tunggu token muncul di log (maks 10 detik)
        let mulai = Instant::now();
        let mut token = String::new();
        while mulai.elapsed() < Duration::from_secs(10) {
            if let Ok(s) = std::fs::read_to_string(&log_path) {
                for l in s.lines() {
                    if let Some(i) = l.find("token : ") {
                        token = l[i + 8..].trim().to_string();
                    }
                }
                if !token.is_empty() {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if token.is_empty() {
            panic!(
                "server uji tidak jalan / token tidak ketemu (log: {})",
                log_path.display()
            );
        }
        Server {
            port,
            token,
            child,
            app_dir: app_dir.to_path_buf(),
            test_dir: test_dir.to_path_buf(),
            log_path,
            sandi_path,
            akun_path,
        }
    }

    pub fn auth(&self) -> Vec<(&'static str, String)> {
        vec![("X-NPB-Token", self.token.clone())]
    }

    /// POST JSON ke /api/<endpoint> dengan token.
    pub fn jpost(&self, endpoint: &str, body: &str) -> Resp {
        let mut h = self.auth();
        h.push(("Content-Type", "application/json".to_string()));
        http(
            self.port,
            "POST",
            &format!("/api/{}", endpoint),
            &h.iter().map(|(a, b)| (*a, b.as_str())).collect::<Vec<_>>(),
            body.as_bytes(),
        )
    }

    /// POST JSON ke /api/<endpoint> — hanya status.
    pub fn jcode(&self, endpoint: &str, body: &str) -> u16 {
        self.jpost(endpoint, body).status
    }

    /// v2.99 (T3): login backend lewat /api/auth/login — kembalikan
    /// token sesi (32 heksadesimal). Panik bila gagal: akun uji harus
    /// selalu bisa masuk.
    pub fn login(&self, user: &str, sandi: &str) -> String {
        let r = self.jpost(
            "auth/login",
            &format!(r#"{{"username":"{}","password":"{}"}}"#, user, sandi),
        );
        let j = r.json();
        let s = j["session"].as_str().unwrap_or("").to_string();
        assert!(
            r.status == 200 && !s.is_empty(),
            "login uji ({}) gagal: {} {}",
            user,
            r.status,
            r.text()
        );
        s
    }

    /// Token sesi admin uji (login penuh lewat backend).
    pub fn sesi_admin(&self) -> String {
        self.login(UJI_ADMIN_USER, UJI_ADMIN_SANDI)
    }

    /// Token sesi operator uji (login penuh lewat backend).
    pub fn sesi_operator(&self) -> String {
        self.login(UJI_OP_USER, UJI_OP_SANDI)
    }

    /// Gabungkan token sesi ke body JSON sebagai field "session" —
    /// cermin apa yang pj() frontend lakukan untuk tiap permintaan.
    /// Body bukan objek JSON diganti {}.
    pub fn bs(&self, body: &str, sesi: &str) -> String {
        let mut v: serde_json::Value =
            serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
        if !v.is_object() {
            v = serde_json::json!({});
        }
        v["session"] = serde_json::json!(sesi);
        v.to_string()
    }

    /// GET path bebas tanpa token.
    pub fn get(&self, path: &str) -> Resp {
        http(self.port, "GET", path, &[], &[])
    }

    pub fn henti(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.henti();
    }
}

/// Persentase-encode sisi kueri PUT fs/write (meniru encodeURIComponent
/// untuk karakter path umum: spasi, /, unicode).
pub fn pct_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
