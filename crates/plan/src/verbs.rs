//! Operacje "od razu": otwórz, właściwości, pokaż w Eksploratorze, terminal.
use crate::{path, run, sys};
use px_core::trf;

fn local(path: &str) -> Result<String, String> {
    let p = path::clean(path)?;
    if std::fs::symlink_metadata(path::vp(&p)).is_err() {
        return Err(trf!("Nie ma już: {p}", "No longer there: {p}"));
    }
    Ok(p)
}
fn shell(verb: &str, path: &str) -> Result<(), String> {
    let p = local(path)?;
    sys::shell(verb, &p).map_err(|e| run::why(&e, &p))
}
pub fn open(path: &str) -> Result<(), String> {
    shell("open", path)
}
/// Kosz nie ma ścieżki z literą dysku, więc omija `local`. Adres jest stały: to nie droga dla dowolnych poleceń powłoki.
pub fn open_recycle_bin() -> Result<(), String> {
    const BIN: &str = "shell:RecycleBinFolder";
    sys::shell("open", BIN).map_err(|e| run::why(&e, BIN))
}
pub fn properties(path: &str) -> Result<(), String> {
    shell("properties", path)
}
pub fn show_in_explorer(path: &str) -> Result<(), String> {
    let p = local(path)?;
    sys::select(&p).map_err(|e| run::why(&e, &p))
}
pub fn open_terminal(dir: &str) -> Result<(), String> {
    use std::{os::windows::process::CommandExt, process::Command};
    let mut p = local(dir)?;
    if !std::path::Path::new(&p).is_dir() {
        p = path::parent(&p).unwrap_or(&p).to_string()
    }
    // folder idzie jako katalog roboczy, więc żadne znaki w nazwie nie wymagają cudzysłowów
    let wt = std::env::var("LOCALAPPDATA").map(|l| format!(r"{l}\Microsoft\WindowsApps\wt.exe")).unwrap_or_default();
    if std::fs::symlink_metadata(&wt).is_ok() && Command::new(&wt).args(["-d", "."]).current_dir(&p).spawn().is_ok() {
        return Ok(());
    }
    Command::new("powershell.exe")
        .arg("-NoExit")
        .current_dir(&p)
        .creation_flags(0x10)
        .spawn()
        .map(drop)
        .map_err(|e| run::why(&e, &p))
}

#[cfg(test)]
mod tests {
    #[test]
    fn open_takes_only_disk_paths() {
        for p in ["shell:RecycleBinFolder", "shell:startup", "https://example.com", "calc.exe"] {
            assert!(super::open(p).is_err(), "{p}");
        }
    }
}
