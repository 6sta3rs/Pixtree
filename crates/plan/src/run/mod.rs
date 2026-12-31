//! Wykonanie. Zasada: oryginał znika dopiero, gdy sprawdzona kopia stoi pod docelową nazwą.
mod copy;
mod delete;
mod execute;
mod files;
mod lanes;
mod list;
mod load;
mod transfer;

pub(crate) use copy::drop_dirs;
#[cfg(test)]
pub use delete::refuse;
pub use delete::{bin, delete_forever, recycle};
pub use execute::execute;
pub use lanes::LANES;
#[cfg(test)]
pub use lanes::RETRY;
pub use list::measure;
#[cfg(test)]
pub use load::ROOM;
pub use transfer::transfer;

use crate::{path::*, sys, Exec, Why};
use px_core::trf;
use std::io;
use std::path::Path;
use std::sync::{atomic::Ordering::Relaxed, Condvar, Mutex};
use std::time::Duration;

#[derive(Debug, PartialEq)]
pub enum Fail {
    Stopped,
    Msg(Why, String),
}
impl From<String> for Fail {
    fn from(s: String) -> Self {
        Fail::Msg(Why::Other, s)
    }
}
impl Fail {
    pub fn text(self) -> Option<String> {
        match self {
            Fail::Stopped => None,
            Fail::Msg(_, m) => Some(m),
        }
    }
    /// Ten sam powód, inny tekst.
    fn map(self, f: impl FnOnce(String) -> String) -> Fail {
        match self {
            Fail::Stopped => Fail::Stopped,
            Fail::Msg(w, m) => Fail::Msg(w, f(m)),
        }
    }
}
type Res<T> = Result<T, Fail>;

/// Tyle plików naraz czyta i zapisuje cały program, niezależnie od liczby torów i wątków jednej operacji.
const FILES: usize = 8;
static OPEN: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());
/// Miejsce na pracę z jednym plikiem; zwalnia się samo. Wątek trzyma najwyżej jedno, więc nikt nie czeka na siebie.
struct Slot;
fn slot() -> Slot {
    let n = OPEN.0.lock().unwrap_or_else(|e| e.into_inner());
    *OPEN.1.wait_while(n, |n| *n >= FILES).unwrap_or_else(|e| e.into_inner()) += 1;
    Slot
}
impl Drop for Slot {
    fn drop(&mut self) {
        *OPEN.0.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        OPEN.1.notify_one()
    }
}

/// Wspólne dla wątków, bo operacje biegną w kilku; testy na plikach idą po kolei.
#[cfg(test)]
pub type Hook = Box<dyn FnMut(&str) + Send>;
#[cfg(test)]
pub static HOOK: Mutex<Option<Hook>> = Mutex::new(None);
/// udaje, że dysk docelowy to FAT
#[cfg(test)]
pub static FAT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
pub fn hook(s: &str) {
    // wyjęty na czas wywołania, bo może uruchomić coś, co znów tu trafi
    let f = HOOK.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(mut f) = f {
        f(s);
        HOOK.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(f);
    }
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
fn reason(e: &io::Error) -> Why {
    match e.raw_os_error().unwrap_or(0) {
        // zniknął plik w środku, sam element sprawdzamy osobno
        2 | 3 => Why::Changed,
        5 | 19 | 225 | 226 => Why::Rights,
        32 | 33 | 1224 => Why::Locked,
        39 | 112 => Why::Space,
        80 | 183 => Why::Exists,
        223 => Why::Unfit,
        21 | 23 | 55 | 433 | 1006 | 1117 | 1167 => Why::Drive,
        _ => Why::Other,
    }
}
fn bad(e: io::Error, p: &Path) -> Fail {
    Fail::Msg(reason(&e), why(&e, &p.to_string_lossy()))
}
