//! Wykonanie. Zasada: oryginał znika dopiero, gdy sprawdzona kopia stoi pod docelową nazwą.
mod copy;
mod delete;
mod execute;
mod files;
mod list;
mod transfer;

#[cfg(test)]
pub use delete::refuse;
pub use delete::{delete_forever, recycle};
pub use execute::execute;
pub use list::measure;
pub use transfer::transfer;

use crate::{path::*, sys, Exec};
use px_core::trf;
use std::io;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

#[derive(Debug, PartialEq)]
pub enum Fail {
    Stopped,
    Msg(String),
}
impl From<String> for Fail {
    fn from(s: String) -> Self {
        Fail::Msg(s)
    }
}
type Res<T> = Result<T, Fail>;

#[cfg(test)]
thread_local! {
    pub static HOOK: std::cell::RefCell<Option<Box<dyn FnMut(&str)>>> = const { std::cell::RefCell::new(None) };
    /// udaje, że dysk docelowy to FAT
    pub static FAT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
#[cfg(test)]
pub fn hook(s: &str) {
    HOOK.with(|h| {
        if let Some(f) = h.borrow_mut().as_mut() {
            f(s)
        }
    })
}
#[cfg(not(test))]
pub fn hook(_: &str) {}
/// Przeczekuje pauzę; błąd, gdy kazano przerwać.
fn wait(p: &Exec) -> Res<()> {
    while p.pause.load(Relaxed) && !p.stop.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(50))
    }
    if p.stop.load(Relaxed) {
        Err(Fail::Stopped)
    } else {
        Ok(())
    }
}

/// Błąd systemu prostymi słowami, z nazwą pliku i programem, który go trzyma.
pub fn why(e: &io::Error, path: &str) -> String {
    let p = path.strip_prefix(r"\\?\").unwrap_or(path);
    match e.raw_os_error().unwrap_or(0) {
        2 | 3 => trf!("nie znaleziono: {p}", "not found: {p}"),
        5 => trf!("brak uprawnień do: {p}", "access denied: {p}"),
        19 => trf!("dysk jest zabezpieczony przed zapisem: {p}", "the drive is write-protected: {p}"),
        32 | 33 | 1224 => {
            let w = sys::who_locks(&[vp(p)]);
            if w.is_empty() {
                trf!("używa tego inny program: {p}", "in use by another program: {p}")
            } else {
                trf!("plik {p} jest używany przez: {}", "{p} is in use by: {}", w.join(", "))
            }
        }
        39 | 112 => trf!("zabrakło miejsca na dysku przy: {p}", "out of disk space at: {p}"),
        80 | 183 => trf!("już istnieje: {p}", "already exists: {p}"),
        206 | 111 => trf!("ścieżka jest za długa: {p}", "the path is too long: {p}"),
        223 => trf!("plik jest za duży dla tego dysku: {p}", "the file is too large for this drive: {p}"),
        1314 => trf!(
            "utworzenie dowiązania wymaga trybu programisty w Windows: {p}",
            "creating a link needs Windows Developer Mode: {p}"
        ),
        21 | 23 | 55 | 433 | 1006 | 1117 | 1167 => trf!(
            "dysk przestał odpowiadać lub został odłączony: {p}",
            "the drive stopped responding or was disconnected: {p}"
        ),
        225 | 226 => trf!("antywirus zablokował plik: {p}", "antivirus blocked the file: {p}"),
        _ => format!("{p}: {e}"),
    }
}
fn bad(e: io::Error, p: &Path) -> Fail {
    Fail::Msg(why(&e, &p.to_string_lossy()))
}
