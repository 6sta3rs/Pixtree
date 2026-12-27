//! Skan dysku: szybki (tabela MFT, wymaga administratora) i zwykły (wielowątkowy).
mod common;
mod mft;
mod root;
mod sys;
mod usn;
mod walk;
pub use sys::{drives, is_admin, relaunch_as_admin};
pub use usn::update;

pub(crate) use common::{flags, mark, name_hash, rank, u16_at, u32_at, u64_at, unix, utf8, REC_MAX};

use px_core::{Tree, ROOT};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    Mutex,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drive {
    /// "C:\\"
    pub root: String,
    /// etykieta woluminu, np. "Toshiba USB"; pusta, gdy brak
    pub label: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
    /// numer seryjny woluminu
    pub serial: u32,
    pub cluster: u32,
    /// da się odłączyć: pendrive, karta, dysk USB
    pub removable: bool,
    pub network: bool,
    /// model z systemu, np. "Samsung MZVL8512HELU"
    pub model: String,
    /// "NVMe", "USB", "SATA"...
    pub bus: String,
    /// Some(true) = talerzowy (IOCTL seek penalty)
    pub spinning: Option<bool>,
}
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub cancel: AtomicBool,
    pub current: Mutex<String>,
    /// foldery najwyższego poziomu na bieżąco: (nazwa, bajty, pliki)
    pub top: Mutex<Vec<(String, u64, u64)>>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Fast,
    Normal,
}

fn stopped() -> String {
    px_core::tr!("Przerwano", "Cancelled").into()
}

/// `root`: "C:\\" albo folder. Mode::Fast działa tylko dla całego dysku NTFS i z uprawnieniami, inaczej Err.
pub fn scan(root: &str, mode: Mode, p: &Progress) -> Result<Tree, String> {
    let t0 = std::time::Instant::now();
    let root = sys::full_path(root)?;
    p.files.store(0, Relaxed);
    p.bytes.store(0, Relaxed);
    p.top.lock().unwrap().clear();
    let journal = usn::position(&root); // przed skanem, żeby zmiany w trakcie trafiły do następnego odświeżenia
    let guard = root::Root::new(&root, journal.is_some());
    let mut t = if mode == Mode::Fast { mft::scan(&root, p)? } else { walk::scan(&root, p)? };
    if p.cancel.load(Relaxed) {
        return Err(stopped());
    }
    guard.check()?;
    finish(&mut t, p, t0, journal, guard.serial);
    t.fast = mode == Mode::Fast;
    Ok(t)
}
/// Zapisany skan, o ile jest z tego samego folderu i z tego samego dysku.
pub fn load(root: &str) -> Result<Tree, String> {
    let t = Tree::load(&px_core::store::snapshot_path(root)).map_err(|e| e.to_string())?;
    if px_core::norm(&t.root) != px_core::norm(root) {
        return Err(
            px_core::tr!("Zapisany skan jest z innego folderu", "The saved scan is of a different folder").into()
        );
    }
    if t.serial != sys::serial(root) {
        return Err(px_core::tr!("Zapisany skan jest z innego dysku", "The saved scan is of a different drive").into());
    }
    Ok(t)
}
fn finish(t: &mut Tree, p: &Progress, t0: std::time::Instant, journal: Option<(u64, i64)>, serial: u32) {
    if let Some(j) = journal {
        t.journal = j
    } else {
        t.dirs.clear()
    }
    t.serial = serial;
    *p.top.lock().unwrap() = t
        .kids(ROOT)
        .iter()
        .filter(|&&k| t.get(k).is_dir())
        .map(|&k| (t.name(k).to_string(), t.get(k).alloc, t.get(k).files as u64))
        .collect();
    t.secs = t0.elapsed().as_secs_f32();
    t.stamp();
}
