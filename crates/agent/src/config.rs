//! Ustawienia dostępu agentów.
use crate::{
    files::{json, retry, write_atomic},
    Access, Config,
};
use px_core::data_dir;
use std::io;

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
pub fn set_config(c: &Config) -> Result<(), String> {
    write_atomic(&data_dir().join("config.json"), &json(c)?)
}
