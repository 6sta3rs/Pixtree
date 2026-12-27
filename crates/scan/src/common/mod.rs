//! Wspólne dla obu trybów skanu: znaczniki plików i twarde linki.
mod bytes;
pub(crate) use bytes::{u16_at, u32_at, u64_at, unix, utf8};

pub(crate) fn flags(dir: bool, attr: u32, tag: u32) -> u16 {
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

/// Zaznacza rekord MFT; true = był już zaznaczony. Rekordy są numerowane po kolei, więc wystarczy tablica,
/// a limit chroni przed bzdurnym numerem.
pub(crate) fn mark(v: &mut Vec<bool>, rec: usize) -> bool {
    if rec >= REC_MAX {
        return false;
    }
    if rec >= v.len() {
        v.resize((rec + 1).next_power_of_two(), false)
    }
    std::mem::replace(&mut v[rec], true)
}
pub(crate) const REC_MAX: usize = 1 << 28;

// Plik z kilkoma nazwami (hard link) liczymy raz. Rozmiar dostaje nazwa w folderze o najniższej randze, żeby wynik
// był taki sam przy każdym skanie i w obu trybach. WinSxS zawsze przegrywa: pokazuje tylko to, co ma na wyłączność.
const SXS: u64 = 1 << 63;
pub(crate) fn name_hash(n: &str) -> u64 {
    let h = n.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    h & !SXS | if n.eq_ignore_ascii_case("WinSxS") { SXS } else { 0 }
}
pub(crate) fn rank(parent: u64, name: u64) -> u64 {
    ((parent.rotate_left(5) ^ name).wrapping_mul(0x9E37_79B9_7F4A_7C15) & !SXS) | (parent | name) & SXS
}
