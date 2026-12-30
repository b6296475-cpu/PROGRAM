// v3.14 (blueprint Fase 3 batch-2 — modularisasi api.rs): endpoint JEMBATAN FILE (fs/stat,list,read,write,mkdir,touch,remove).
// Dipindah APA ADANYA dari src/api/mod.rs — tanpa perubahan perilaku
// (fungsi jadi pub(super) agar router mod.rs dapat memanggil; dijaga
// uji regresi penuh 29 suite).
use super::*;

#[derive(Deserialize, Default)]
struct FsBody {
    #[serde(default)]
    root: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    recursive: bool,
}

pub(super) fn base_and_rel(state: &AppState, root: &str, path: &str) -> Result<(PathBuf, PathBuf), ApiError> {
    let base = state.resolve_root(root)?;
    let rel = sanitize_rel_path(path)?;
    // v3.00 (blueprint T5): tolak komponen symlink/junction pada jalur —
    // tautan yang ditanam di dalam root tidak bisa dipakai "kabur" ke
    // file/folder luar (fs/stat, list, read, write, mkdir, touch, remove
    // semuanya lewat sini).
    crate::paths::tolak_symlink(&base, &rel)?;
    Ok((base, rel))
}

pub(super) fn fs_stat(state: &AppState, body: &[u8]) -> Reply {
    let b: FsBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let full = match base_and_rel(state, &b.root, &b.path) {
        Ok((base, rel)) => base.join(rel),
        Err(e) => return err_reply(&e),
    };
    match std::fs::metadata(&full) {
        Ok(md) => Reply::ok_json(json!({
            "exists": true,
            "kind": if md.is_dir() { "directory" } else { "file" },
        })),
        Err(_) => Reply::ok_json(json!({ "exists": false, "kind": "" })),
    }
}

pub(super) fn fs_list(state: &AppState, body: &[u8]) -> Reply {
    let b: FsBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let full = match base_and_rel(state, &b.root, &b.path) {
        Ok((base, rel)) => base.join(rel),
        Err(e) => return err_reply(&e),
    };
    if !full.is_dir() {
        return err_reply(&ApiError::not_found(format!("Folder '{}' tidak ada", b.path)));
    }
    let mut items: Vec<serde_json::Value> = Vec::new();
    let mut names: Vec<(String, &'static str)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&full) {
        for e in rd.filter_map(|e| e.ok()) {
            let name = e.file_name().to_string_lossy().to_string();
            // v1.76: tipe dari entri daftar direktor — hemat satu syscall
            // `stat` per file (dulu: e.path().is_dir() per entri)
            let is_dir = e
                .file_type()
                .map(|t| t.is_dir())
                .unwrap_or_else(|_| e.path().is_dir());
            let kind = if is_dir { "directory" } else { "file" };
            names.push((name, kind));
        }
    }
    names.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, kind) in names {
        items.push(json!({ "name": name, "kind": kind }));
    }
    Reply::ok_json(serde_json::Value::Array(items))
}

pub(super) fn fs_read(state: &AppState, body: &[u8]) -> Reply {
    let b: FsBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let full = match base_and_rel(state, &b.root, &b.path) {
        Ok((base, rel)) => base.join(rel),
        Err(e) => return err_reply(&e),
    };
    let md = match std::fs::metadata(&full) {
        Ok(m) => m,
        Err(e) => return err_reply(&io_err(e, &format!("file '{}'", b.path))),
    };
    if !md.is_file() {
        return err_reply(&ApiError::not_found(format!("'{}' bukan file", b.path)));
    }
    let bytes = match std::fs::read(&full) {
        Ok(v) => v,
        Err(e) => return err_reply(&io_err(e, &format!("membaca '{}'", b.path))),
    };
    let mtime = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis().to_string())
        .unwrap_or_else(|| "0".to_string());
    Reply::Raw {
        status: 200,
        data: bytes,
        content_type: "application/octet-stream".into(),
        headers: vec![("X-Mtime".into(), mtime)],
    }
}

pub(super) fn fs_write(state: &AppState, query: &str, body: &[u8]) -> Reply {
    let params = parse_query(query);
    let root = params.get("root").cloned().unwrap_or_default();
    let path = params.get("path").cloned().unwrap_or_default();
    let full = match base_and_rel(state, &root, &path) {
        Ok((base, rel)) => base.join(rel),
        Err(e) => return err_reply(&e),
    };
    if full.is_dir() {
        return err_reply(&ApiError::type_mismatch(format!(
            "'{}' adalah folder, bukan file",
            path
        )));
    }
    if let Some(parent) = full.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return err_reply(&io_err(e, "menyiapkan folder tujuan"));
        }
    }
    match std::fs::write(&full, body) {
        Ok(_) => Reply::ok_json(json!({})),
        Err(e) => err_reply(&io_err(e, &format!("menulis '{}'", path))),
    }
}

pub(super) fn fs_mkdir(state: &AppState, body: &[u8]) -> Reply {
    let b: FsBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let full = match base_and_rel(state, &b.root, &b.path) {
        Ok((base, rel)) => base.join(rel),
        Err(e) => return err_reply(&e),
    };
    match std::fs::metadata(&full) {
        Ok(md) if md.is_dir() => return Reply::ok_json(json!({})),
        Ok(_) => {
            return err_reply(&ApiError::type_mismatch(format!(
                "'{}' sudah ada sebagai file",
                b.path
            )))
        }
        Err(_) => {}
    }
    match std::fs::create_dir_all(&full) {
        Ok(_) => Reply::ok_json(json!({})),
        Err(e) => err_reply(&io_err(e, &format!("membuat folder '{}'", b.path))),
    }
}

pub(super) fn fs_touch(state: &AppState, body: &[u8]) -> Reply {
    let b: FsBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let full = match base_and_rel(state, &b.root, &b.path) {
        Ok((base, rel)) => base.join(rel),
        Err(e) => return err_reply(&e),
    };
    match std::fs::metadata(&full) {
        Ok(md) if md.is_file() => return Reply::ok_json(json!({})),
        Ok(md) if md.is_dir() => {
            return err_reply(&ApiError::type_mismatch(format!(
                "'{}' adalah folder, bukan file",
                b.path
            )))
        }
        _ => {}
    }
    if let Some(parent) = full.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return err_reply(&io_err(e, "menyiapkan folder tujuan"));
        }
    }
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&full) {
        Ok(_) => Reply::ok_json(json!({})),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Reply::ok_json(json!({})),
        Err(e) => err_reply(&io_err(e, &format!("membuat file '{}'", b.path))),
    }
}

pub(super) fn fs_remove(state: &AppState, body: &[u8]) -> Reply {
    let b: FsBody = match parse_body(body) {
        Ok(b) => b,
        Err(e) => return err_reply(&e),
    };
    let full = match base_and_rel(state, &b.root, &b.path) {
        Ok((base, rel)) => base.join(rel),
        Err(e) => return err_reply(&e),
    };
    let md = match std::fs::metadata(&full) {
        Ok(m) => m,
        Err(e) => return err_reply(&io_err(e, &format!("'{}'", b.path))),
    };
    let res: Result<(), ApiError> = if md.is_dir() {
        if b.recursive {
            std::fs::remove_dir_all(&full)
                .map_err(|e| io_err(e, &format!("menghapus folder '{}'", b.path)))
        } else {
            std::fs::remove_dir(&full).map_err(|e| {
                // folder masih ada setelah gagal = tidak kosong / terkunci
                if full.is_dir() {
                    ApiError::invalid_modification(format!(
                        "Folder '{}' tidak kosong (perlu recursive)",
                        b.path
                    ))
                } else {
                    io_err(e, &format!("menghapus folder '{}'", b.path))
                }
            })
        }
    } else {
        std::fs::remove_file(&full).map_err(|e| io_err(e, &format!("menghapus file '{}'", b.path)))
    };
    match res {
        Ok(()) => Reply::ok_json(json!({})),
        Err(e) => err_reply(&e),
    }
}

