//! Nazwy, dowiązania i czasy z archiwum: przechodzi tylko to, co zostaje w rozpakowanym folderze.
use super::{flow::damaged, write::EPOCH};
use crate::{
    path::check_name,
    run::{Fail, Res},
};
use px_core::{norm, tr, trf};
use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Części nazwy z archiwum, gdy wszystkie są zwykłymi nazwami Windows.
pub(super) fn parts(n: &str) -> Result<Vec<&str>, Fail> {
    let v: Vec<&str> = n.strip_suffix('/').unwrap_or(n).split('/').collect();
    match v.iter().find_map(|c| ordinary(c).err()) {
        Some(e) => {
            Err(trf!("archiwum zawiera niebezpieczną nazwę „{n}”: {e}", "the archive has an unsafe name “{n}”: {e}")
                .into())
        }
        _ => Ok(v),
    }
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
pub(super) fn target(v: &[String], to: &str, one: bool) -> Option<PathBuf> {
    let mut at: Vec<&str> = v[..v.len() - 1].iter().map(|x| x.as_str()).collect();
    for c in to.split('/') {
        match c {
            "." => {}
            ".." => {
                at.pop()?;
            }
            c => {
                ordinary(c).ok()?;
                at.push(c)
            }
        }
        if one && at.first().is_none_or(|x| norm(x) != norm(&v[0])) {
            return None;
        }
    }
    Some(at.iter().collect())
}
