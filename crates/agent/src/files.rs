//! Pliki propozycji: położenie, zapis w całości naraz i ponawianie.
use crate::new_id;
use px_core::{data_dir, trf};
use serde::Serialize;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) fn dir() -> PathBuf {
    data_dir().join("propozycje")
}
pub(crate) fn closed_dir() -> PathBuf {
    dir().join("zamkniete")
}
pub(crate) fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Windows odmawia na chwilę, gdy drugi proces właśnie podmienia plik.
pub(crate) fn retry<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..20 {
        match f() {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32) => {
                std::thread::sleep(Duration::from_millis(5))
            }
            r => return r,
        }
    }
    f()
}
pub(crate) fn write_atomic(p: &Path, data: &[u8]) -> Result<(), String> {
    let tmp = p.with_extension(format!("{}.tmp", new_id()));
    let r = (|| {
        std::fs::create_dir_all(p.parent().unwrap_or(p))?;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        retry(|| std::fs::rename(&tmp, p))
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r.map_err(|e| trf!("Nie udało się zapisać {}: {e}", "Could not save {}: {e}", p.display()))
}
pub(crate) fn json<T: Serialize>(v: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(v).map_err(|e| e.to_string())
}
