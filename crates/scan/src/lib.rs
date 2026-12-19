//! Skan dysku: szybki (tabela MFT, wymaga administratora) i zwykły (wielowątkowy).
use px_core::Tree;
use std::sync::{atomic::{AtomicBool, AtomicU64}, Mutex};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drive {
    /// "C:\\"
    pub root: String,
    /// etykieta woluminu, np. "Toshiba USB"; pusta, gdy brak
    pub label: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub cluster: u32,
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
pub enum Mode { Fast, Normal }

pub fn drives() -> Vec<Drive> { vec![] }
pub fn is_admin() -> bool { false }
/// Uruchamia program ponownie z prośbą Windows o zgodę (UAC). Err, gdy użytkownik odmówi.
pub fn relaunch_as_admin(_args: &[String]) -> Result<(), String> { Err("brak".into()) }
/// `root`: "C:\\" albo folder. Mode::Fast działa tylko dla całego dysku NTFS i z uprawnieniami, inaczej Err.
pub fn scan(_root: &str, _mode: Mode, _p: &Progress) -> Result<Tree, String> { Err("brak".into()) }
