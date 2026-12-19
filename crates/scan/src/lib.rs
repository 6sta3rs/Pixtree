//! Skan dysku: szybki (tabela MFT, wymaga administratora) i zwykły (wielowątkowy).
mod mft;
mod sys;
mod usn;
mod walk;
pub use sys::{drives, is_admin, relaunch_as_admin};
pub use usn::update;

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

const STOP: &str = "Przerwano";

/// `root`: "C:\\" albo folder. Mode::Fast działa tylko dla całego dysku NTFS i z uprawnieniami, inaczej Err.
pub fn scan(root: &str, mode: Mode, p: &Progress) -> Result<Tree, String> {
    let t0 = std::time::Instant::now();
    let root = sys::full_path(root)?;
    p.files.store(0, Relaxed);
    p.bytes.store(0, Relaxed);
    p.top.lock().unwrap().clear();
    let journal = usn::position(&root); // przed skanem, żeby zmiany w trakcie trafiły do następnego odświeżenia
    let mut t = if mode == Mode::Fast { mft::scan(&root, p)? } else { walk::scan(&root, p)? };
    if p.cancel.load(Relaxed) {
        return Err(STOP.into());
    }
    finish(&mut t, p, t0, journal);
    t.fast = mode == Mode::Fast;
    Ok(t)
}
/// Zapisany skan, o ile jest z tego samego folderu i z tego samego dysku.
pub fn load(root: &str) -> Result<Tree, String> {
    let t = Tree::load(&px_core::store::snapshot_path(root)).map_err(|e| e.to_string())?;
    if px_core::norm(&t.root) != px_core::norm(root) {
        return Err("Zapisany skan jest z innego folderu".into());
    }
    if t.serial != sys::serial(root) {
        return Err("Zapisany skan jest z innego dysku".into());
    }
    Ok(t)
}
fn finish(t: &mut Tree, p: &Progress, t0: std::time::Instant, journal: Option<(u64, i64)>) {
    if let Some(j) = journal {
        t.journal = j
    } else {
        t.dirs.clear()
    }
    t.serial = sys::serial(&t.root);
    *p.top.lock().unwrap() = t
        .kids(ROOT)
        .iter()
        .filter(|&&k| t.get(k).is_dir())
        .map(|&k| (t.name(k).to_string(), t.get(k).alloc, t.get(k).files as u64))
        .collect();
    t.secs = t0.elapsed().as_secs_f32();
    t.scanned_at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
}

// --- wspólne dla obu trybów ---

/// Bajty little-endian spod `o`; None poza zakresem.
fn le<const N: usize>(b: &[u8], o: usize) -> Option<[u8; N]> {
    b.get(o..o.checked_add(N)?)?.try_into().ok()
}
fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    le(b, o).map(u16::from_le_bytes)
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    le(b, o).map(u32::from_le_bytes)
}
fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    le(b, o).map(u64::from_le_bytes)
}

/// FILETIME -> sekundy od 1970
fn unix(ft: u64) -> u32 {
    (ft / 10_000_000).saturating_sub(11_644_473_600).min(u32::MAX as u64) as u32
}

/// UTF-16LE -> dopisane do `out` (pojedyncze surogaty zamieniane na U+FFFD)
fn utf8(b: &[u8], out: &mut String) {
    let it = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
    out.extend(char::decode_utf16(it).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)));
}

fn flags(dir: bool, attr: u32, tag: u32) -> u16 {
    let (reparse, offline) = (attr & 0x400 != 0, attr & 0x1000 != 0);
    let cloud_tag = reparse && tag & 0xFFFF_0FFF == 0x9000_001A;
    let mut f = if dir { px_core::DIR } else { 0 };
    // bit "name surrogate": junction, symlink, punkt montowania
    if reparse && tag & 0x2000_0000 != 0 {
        f |= px_core::LINK
    }
    // RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS; folder z tym drugim jest zwykłym folderem
    if attr & 0x4_0000 != 0 || !dir && (attr & 0x40_0000 != 0 || offline && cloud_tag) {
        f |= px_core::CLOUD
    }
    f
}

// Plik z kilkoma nazwami (hard link) liczymy raz. Rozmiar dostaje nazwa w folderze o najniższej randze, żeby wynik
// był taki sam przy każdym skanie i w obu trybach. WinSxS zawsze przegrywa: pokazuje tylko to, co ma na wyłączność.
const SXS: u64 = 1 << 63;
fn name_hash(n: &str) -> u64 {
    let h = n.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    h & !SXS | if n.eq_ignore_ascii_case("WinSxS") { SXS } else { 0 }
}
fn rank(parent: u64, name: u64) -> u64 {
    ((parent.rotate_left(5) ^ name).wrapping_mul(0x9E37_79B9_7F4A_7C15) & !SXS) | (parent | name) & SXS
}
