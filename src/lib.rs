// Bli — pustaka host NPB NYELL.
// Sejak v1.81 seluruh kode host berada di pustaka ini; `src/main.rs` hanya
// titik masuk exe (jendela Windows / server uji Linux) dan seluruh
// perkakas pendamping (apply-bridges, gen-golden, terapkan-v29,
// build-windows, push-ke-github) serta uji integrasi di tests/ memakai
// modul-modul berikut lewat crate `bli`.

pub mod api;
pub mod auth;
pub mod backup;
pub mod rahasia;
pub mod cache;
pub mod deteksi;
pub mod guard;
pub mod itb;
pub mod jobq;
pub mod manifest;
pub mod jsutil;
pub mod kkso;
pub mod dpddup;
pub mod expdate;
pub mod convert;
pub mod frontend;
pub mod otp;
pub mod perubahan;
pub mod paths;
pub mod server;
pub mod state;
pub mod store;
pub mod tes_otomatis;
pub mod tesmalam;
pub mod terapkan_v29;
pub mod timefmt;
pub mod update;
#[cfg(windows)]
pub mod winapp;

/// Port tetap agar asal (origin) halaman tidak berubah — localStorage,
/// IndexedDB, dan izin folder WebView2 tetap teringat antar-jalannya aplikasi.
pub const FIXED_PORT: u16 = 39271;
