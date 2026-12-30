// jobq — KOLAM KERJA BERAT BERBATAS (v3.9, blueprint Fase 2 §3.2:
// "Gunakan semaphore/job queue untuk membatasi pekerjaan berat dan
// mencegah lonjakan RAM akibat banyak request serentak").
//
// MASALAH: server HTTP memakai 6 pekerja konkuren; setiap pekerja bebas
// menjalankan SATU permintaan BERAT (body hingga 512 MB + mesin proses)
// — 6 permintaan serentak = 6 body + 6 mesin hidup bersamaan. Pada PC
// 4 GB yang juga menjalankan WebView2 itu berisiko OOM/killed-OS.
//
// SOLUSI: permintaan BERAT (klasifikasi sama dengan batas body 512 MB:
// convert/*, kkso/dpddup/expdate/itb/process, PUT fs/write) TIDAK lagi
// diproses pekerja HTTP. Pekerja HTTP hanya MENGANTREKAN seluruh
// penanganan (baca isi + proses + balas) ke kolam ini yang punya sedikit
// thread tetap (default 2). Akibatnya:
//   - paling banyak `maks` permintaan berat (isi + mesin) hidup bersamaan
//     — puncak RAM terbatas dan terukur;
//   - pekerja HTTP SELALU bebas melayani permintaan ringan (ping, log,
//     config, cache/progress, versi) — UI tetap responsif selama
//     pekerjaan berat berjalan/antri (kriteria penerimaan §3.2);
//   - isi permintaan berat baru dibaca OLEH thread kolam saat gilirannya
//     tiba — permintaan yang masih menunggu di antrean tidak memakai RAM
//     apa pun (stream di socket menunggu).
//
// Konfigurasi: env BLI_JOBQ_MAKS (default 2; dipatuhi 1..=6). Ukuran
// kolam tercatat di balasan /api/versions (field jobQueue — additive,
// frontend mengabaikan field asing).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::thread;

type Tugas = Box<dyn FnOnce() + Send + 'static>;

/// Statistik kolam (dipantau lewat /api/versions & uji).
#[derive(Default)]
pub struct Stat {
    /// maksimum pekerjaan berat bersamaan (ukuran kolam).
    pub maks: usize,
    /// pekerjaan berat yang sedang berjalan sekarang.
    pub aktif: AtomicUsize,
    /// total pekerjaan berat yang pernah masuk antrean (sejak start).
    pub masuk: AtomicUsize,
    /// total pekerjaan berat yang selesai (sukses maupun galat).
    pub selesai: AtomicUsize,
}

/// Satu kolam pekerja berat berbatas.
pub struct Kolam {
    tx: Sender<Tugas>,
    pub stat: Stat,
}

impl Kolam {
    /// Bangun kolam dengan `maks` thread pekerja tetap (min 1).
    pub fn new(maks: usize) -> Self {
        let maks = maks.max(1);
        let (tx, rx) = mpsc::channel::<Tugas>();
        let rx = std::sync::Arc::new(std::sync::Mutex::new(rx));
        for i in 0..maks {
            let rx = std::sync::Arc::clone(&rx);
            thread::Builder::new()
                .name(format!("bli-berat-{}", i))
                .spawn(move || loop {
                    // recv di balik Mutex supaya thread berikutnya bisa
                    // mengambil giliran begitu slot terbuka (FIFO).
                    let tugas = { rx.lock().unwrap().recv() };
                    match tugas {
                        Ok(f) => f(),
                        Err(_) => break, // kolam dijatuhkan — keluar tenang
                    }
                })
                .expect("GAGAL memulai thread pekerja berat (jobq)");
        }
        Kolam {
            tx,
            stat: Stat {
                maks,
                ..Default::default()
            },
        }
    }

    /// Antrekan satu pekerjaan berat.
    pub fn kirim(&self, f: impl FnOnce() + Send + 'static) {
        self.stat.masuk.fetch_add(1, Ordering::Relaxed);
        let _ = self.tx.send(Box::new(f));
    }
}

/// Kolam global proses (sekali per aplikasi/uji).
pub fn kolam() -> &'static Kolam {
    static POOL: OnceLock<Kolam> = OnceLock::new();
    POOL.get_or_init(|| Kolam::new(maks_env()))
}

/// Ukuran kolam dari env BLI_JOBQ_MAKS (default 2; dipatuhi 1..=6).
fn maks_env() -> usize {
    clamp_maks(
        std::env::var("BLI_JOBQ_MAKS")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok()),
    )
}

/// Nilai mentah env -> ukuran waras (None/konyol -> default 2; dipatuhi 1..=6).
fn clamp_maks(n: Option<usize>) -> usize {
    n.unwrap_or(2).clamp(1, 6)
}

/// Antrekan pekerjaan ke kolam global.
pub fn kirim(f: impl FnOnce() + Send + 'static) {
    kolam().kirim(f);
}

/// Bungkus pekerjaan dengan pencatatan aktif/selesai (dipakai server).
pub fn jalankan_berat(f: impl FnOnce() + Send + 'static) {
    let stat = &kolam().stat;
    stat.aktif.fetch_add(1, Ordering::Relaxed);
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    stat.aktif.fetch_sub(1, Ordering::Relaxed);
    stat.selesai.fetch_add(1, Ordering::Relaxed);
}

/// Ringkasan untuk /api/versions: {maks, aktif, antre, masuk, selesai}.
/// `antre` = masuk - selesai - aktif (pekerjaan menunggu giliran).
pub fn ke_json() -> serde_json::Value {
    let k = kolam();
    let aktif = k.stat.aktif.load(Ordering::Relaxed);
    let masuk = k.stat.masuk.load(Ordering::Relaxed);
    let selesai = k.stat.selesai.load(Ordering::Relaxed);
    serde_json::json!({
        "maks": k.stat.maks,
        "aktif": aktif,
        "antre": masuk.saturating_sub(selesai).saturating_sub(aktif),
        "masuk": masuk,
        "selesai": selesai,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// BATAS KONKURENSI terukur: kirim 8 pekerjaan ke kolam 2 thread —
    /// jumlah pekerjaan bersamaan yang PERNAH diamati tidak boleh lebih
    /// dari 2, dan semua pekerjaan tetap berjalan (kriteria penerimaan
    /// §3.2: "beban paralel dibatasi dan terukur").
    #[test]
    fn test_batas_konkurensi_kolam() {
        let kolam = Kolam::new(2);
        let aktif = Arc::new(AtomicUsize::new(0));
        let maks_teramati = Arc::new(AtomicUsize::new(0));
        let selesai_count = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::channel::<()>();
        for _ in 0..8 {
            let aktif = Arc::clone(&aktif);
            let maks_teramati = Arc::clone(&maks_teramati);
            let selesai_count = Arc::clone(&selesai_count);
            let tx = tx.clone();
            kolam.kirim(move || {
                let kini = aktif.fetch_add(1, Ordering::AcqRel) + 1;
                maks_teramati.fetch_max(kini, Ordering::AcqRel);
                std::thread::sleep(std::time::Duration::from_millis(30));
                aktif.fetch_sub(1, Ordering::AcqRel);
                selesai_count.fetch_add(1, Ordering::Relaxed);
                let _ = tx.send(());
            });
        }
        drop(tx);
        // tunggu semua selesai (batas longgar — uji tetap cepat)
        for _ in 0..8 {
            rx.recv_timeout(std::time::Duration::from_secs(10))
                .expect("pekerjaan tidak selesai — kolam macet");
        }
        assert_eq!(selesai_count.load(Ordering::Relaxed), 8, "semua pekerjaan berjalan");
        assert!(
            maks_teramati.load(Ordering::Relaxed) <= 2,
            "konkurensi teramati {} > 2 — batas kolam bocor",
            maks_teramati.load(Ordering::Relaxed)
        );
        assert!(
            maks_teramati.load(Ordering::Relaxed) >= 1,
            "kolam tidak memproses apa pun"
        );
        // statistik kolam konsisten
        assert_eq!(kolam.stat.maks, 2);
        assert_eq!(kolam.stat.masuk.load(Ordering::Relaxed), 8);
    }

    /// Kolam 1 thread = pemrosesan benar-benar berurutan (maks teramati 1).
    #[test]
    fn test_kolam_tunggal_serial() {
        let kolam = Kolam::new(1);
        let aktif = Arc::new(AtomicUsize::new(0));
        let maks_teramati = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::channel::<()>();
        for _ in 0..6 {
            let aktif = Arc::clone(&aktif);
            let maks_teramati = Arc::clone(&maks_teramati);
            let tx = tx.clone();
            kolam.kirim(move || {
                let kini = aktif.fetch_add(1, Ordering::AcqRel) + 1;
                maks_teramati.fetch_max(kini, Ordering::AcqRel);
                std::thread::sleep(std::time::Duration::from_millis(15));
                aktif.fetch_sub(1, Ordering::AcqRel);
                let _ = tx.send(());
            });
        }
        drop(tx);
        for _ in 0..6 {
            rx.recv_timeout(std::time::Duration::from_secs(10)).expect("macet");
        }
        assert_eq!(maks_teramati.load(Ordering::Relaxed), 1, "harus serial");
    }

    /// nilai mentah env -> ukuran kolam: default 2, dipatuhi 1..=6.
    #[test]
    fn test_clamp_maks() {
        assert_eq!(clamp_maks(None), 2, "tanpa env -> default 2");
        assert_eq!(clamp_maks(Some(1)), 1);
        assert_eq!(clamp_maks(Some(4)), 4);
        assert_eq!(clamp_maks(Some(0)), 1, "0 tidak waras -> dinaikkan ke 1");
        assert_eq!(clamp_maks(Some(99)), 6, "terlalu besar -> dipangkas ke 6");
    }
}
