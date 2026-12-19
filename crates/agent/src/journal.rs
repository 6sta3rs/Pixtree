//! Dziennik tego, co robili agenci.
use crate::{
    clean,
    files::{retry, write_atomic},
    now, LogLine,
};
use px_core::data_dir;
use std::io::{self, Write};
use std::path::PathBuf;

/// Przycinanie dziennika: powyżej `LOG_MAX` bajtów zostaje `LOG_KEEP` ostatnich wpisów.
pub(crate) const LOG_MAX: u64 = 512 << 10;
pub(crate) const LOG_KEEP: usize = 1000;

/// Dopisuje wiersz dziennika. Błąd zapisu jest pomijany: dziennik nie może zatrzymać pracy.
pub fn log(who: &str, text: &str, error: bool) {
    let l = LogLine { when: now(), who: clean(who, 64), text: clean(text, 400), error };
    let _ = (|| -> io::Result<()> {
        // blokada między procesami, żeby przycinanie nie zgubiło cudzego wpisu; zwalnia się z zamknięciem pliku
        let lock = std::fs::File::create(data_dir().join("dziennik.lock"))?;
        lock.lock()?;
        let p = log_path();
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p)?;
        f.write_all((serde_json::to_string(&l)? + "\n").as_bytes())?;
        let big = f.metadata()?.len() > LOG_MAX;
        drop(f);
        if big {
            let s = String::from_utf8_lossy(&std::fs::read(&p)?).into_owned();
            let v: Vec<&str> = s.lines().collect();
            let _ = write_atomic(&p, (v[v.len().saturating_sub(LOG_KEEP)..].join("\n") + "\n").as_bytes());
        }
        Ok(())
    })();
}
pub(crate) fn log_path() -> PathBuf {
    data_dir().join("dziennik.jsonl")
}
/// Ostatnie `n` wpisów, najstarszy pierwszy.
pub fn log_tail(n: usize) -> Vec<LogLine> {
    let b = retry(|| std::fs::read(log_path())).unwrap_or_default();
    let mut v: Vec<LogLine> =
        String::from_utf8_lossy(&b).lines().rev().filter_map(|l| serde_json::from_str(l).ok()).take(n).collect();
    v.reverse();
    v
}
