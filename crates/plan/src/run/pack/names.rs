//! Nazwy, dowiązania i czasy z archiwum: przechodzi tylko to, co zostaje w rozpakowanym folderze.
use super::{flow::damaged, write::EPOCH};
use crate::{path::check_name, run::Res, sys::fold};
use px_core::tr;
use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Najdłuższa ścieżka, jaką przyjmuje Windows.
pub(super) fn long(n: &str) -> bool {
    n.encode_utf16().count() > 32_767
}
/// Najwięcej folderów jeden w drugim. Każdy poziom kosztuje przejście całej ścieżki, więc bez tej granicy
/// archiwum o rozmiarze 113 bajtów zajmowało dysk na 22 s.
const DEEP: usize = 1000;
/// Tyle bajtów nazw folderów i dowiązań najwyżej czeka w pamięci na koniec rozpakowywania: około miliona folderów.
const KEPT: usize = if cfg!(test) { 2 << 20 } else { 256 << 20 };

/// Części nazwy, gdy da się ją utworzyć w Windows. Ta sama reguła przy pakowaniu i rozpakowaniu.
pub(super) fn parts(n: &str) -> Result<Vec<&str>, &'static str> {
    let v: Vec<&str> = n.strip_suffix('/').unwrap_or(n).split('/').collect();
    if long(n) || v.len() > DEEP {
        return Err(tr!("ścieżka jest za długa", "the path is too long"));
    }
    v.iter().try_for_each(|c| ordinary(c)).map(|_| v)
}
/// Dolicza nazwę folderu albo dowiązania do tego, co czeka w pamięci.
pub(super) fn keep(sum: &mut usize, bytes: usize) -> Res<()> {
    *sum += bytes + 128;
    if *sum <= KEPT {
        return Ok(());
    }
    Err(tr!("za dużo folderów i dowiązań na jedno archiwum", "too many folders and links for one archive")
        .to_string()
        .into())
}
fn ordinary(c: &str) -> Result<(), &'static str> {
    if c.is_empty() || c == "." || c.contains('\\') {
        return Err(tr!("zła ścieżka", "bad path"));
    }
    check_name(c)
}
/// Rozszerzenia pax jednego wpisu.
pub(super) fn pax(b: &[u8]) -> Res<HashMap<String, String>> {
    let one = |x: io::Result<tar::PaxExtension>| {
        let x = x.ok()?;
        Some((x.key().ok()?.to_string(), x.value().ok()?.to_string()))
    };
    tar::PaxExtensions::new(b).map(|x| one(x).ok_or_else(damaged)).collect()
}
pub(super) fn time(s: Option<&String>) -> Option<SystemTime> {
    let (a, b) = s?.split_once('.').unwrap_or((s?, ""));
    let nano: u32 = format!("{b:0<9}").get(..9)?.parse().ok()?;
    // zakres czasu Windows, z zapasem
    let secs = a.parse::<u64>().ok().filter(|s| *s < u64::MAX / 10_000_000 / 2 - EPOCH / 10_000_000)?;
    Some(UNIX_EPOCH + Duration::new(secs, nano))
}
/// Dokąd prowadzi dowiązanie `v`, licząc od rozpakowanego folderu. None, gdy na zewnątrz.
/// `one`: na zewnątrz jest już wszystko poza jedynym elementem na wierzchu, bo tylko on zostaje.
pub(super) fn target(v: &[&str], to: &str, one: bool) -> Option<PathBuf> {
    let mut at = v[..v.len() - 1].to_vec();
    let mut down = false;
    for c in to.split('/') {
        match c {
            "." => {}
            // powrót z folderu, który sam może być dowiązaniem, prowadzi nie wiadomo dokąd
            ".." if down => return None,
            ".." => {
                at.pop()?;
            }
            c => {
                ordinary(c).ok()?;
                at.push(c);
                down = true
            }
        }
        if one && at.first().is_none_or(|x| fold(x) != fold(v[0])) {
            return None;
        }
    }
    Some(at.iter().collect())
}
