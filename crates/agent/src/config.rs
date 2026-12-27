//! Ustawienia dostępu agentów.
use crate::{
    files::{json, retry, write_atomic},
    Access, Config,
};
use px_core::{data_dir, tr};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Brak pliku = ustawienia domyślne. Plik, którego nie da się odczytać, wyłącza dostęp, a nie włącza pełny.
pub fn config() -> Config {
    match retry(|| std::fs::read(data_dir().join("config.json"))) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Config::default(),
        r => r
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(Config { access: Access::Off, ..Default::default() }),
    }
}
/// Lista „Chroń przed usunięciem” z okna (okno.json) dla px_plan. Osobny proces (CLI, MCP) woła to przed każdym
/// sprawdzeniem, bo użytkownik mógł ją właśnie zmienić. Raz wczytana lista zostaje, gdy pliku nie ma albo jest
/// uszkodzony; uszkodzony od początku to błąd, żeby nikt nie sprawdzał zmian bez ochrony.
pub fn load_protected() -> Result<(), String> {
    static READ: AtomicBool = AtomicBool::new(false);
    let r = retry(|| std::fs::read(data_dir().join("okno.json")));
    if r.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
        return Ok(());
    }
    #[derive(serde::Deserialize)]
    struct Window {
        #[serde(default)]
        protect: Vec<String>,
    }
    match r.ok().and_then(|b| serde_json::from_slice::<Window>(&b).ok()) {
        Some(w) => {
            px_plan::set_protected(w.protect);
            READ.store(true, Relaxed);
            Ok(())
        }
        None if READ.load(Relaxed) => Ok(()),
        None => Err(tr!(
            "Nie mogę odczytać listy chronionych folderów (okno.json). Otwórz okno pixtree i zmień dowolne ustawienie.",
            "Cannot read the list of protected folders (okno.json). Open the pixtree window and change any setting."
        )
        .into()),
    }
}
pub fn set_config(c: &Config) -> Result<(), String> {
    write_atomic(&data_dir().join("config.json"), &json(c)?)
}
