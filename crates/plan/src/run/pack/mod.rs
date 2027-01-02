//! Archiwum `.pxt`: zwykły tar w ramkach zstd po 8 MB, każda z własną sumą. Po zmianie nazwy na `.tar.zst` otworzą go inne programy.
mod belt;
mod flow;
mod names;
mod read;
mod write;

pub use read::{unpack, Unpacked};
pub use write::{pack, Packed};

use super::{
    bad,
    files::{fit, mv},
    Res,
};
use crate::{path::vp, plan::exists};
use std::path::Path;

pub const EXT: &str = ".pxt";
/// Tyle danych ma jedna ramka; ramki pakują się i rozpakowują niezależnie, więc na wielu wątkach naraz.
const BLOCK: usize = 8 << 20;
/// Poziom zstd. Na folderze 313 MB archiwum jest o 14% mniejsze niż na poziomie 3, a pakowanie trwa około 0,7 s dłużej.
const LEVEL: i32 = 9;

/// Nadaje gotowej rzeczy docelową nazwę w `dir`. Zajęta nazwa dostaje numer, nic nie jest nadpisywane.
fn place(from: &Path, dir: &str, stem: &str, ext: &str) -> Res<String> {
    let long = |s: &str| s.encode_utf16().count();
    // „rozszerzenie” dłuższe niż pół nazwy nie zostawia miejsca na numer przed sobą
    let whole = format!("{stem}{ext}");
    let (stem, ext) = if long(ext) > 127 { (&whole[..], "") } else { (stem, ext) };
    let mut i = 1;
    loop {
        let n = if i == 1 { String::new() } else { format!(" ({i})") };
        let to = format!("{}\\{}{n}{ext}", dir.trim_end_matches('\\'), fit(stem, 255 - n.len() - long(ext)));
        i += 1;
        if exists(&to) {
            continue;
        }
        match mv(from, &vp(&to), 20) {
            Err(e) if matches!(e.raw_os_error(), Some(80 | 183)) => {}
            r => return r.map(|_| to.clone()).map_err(|e| bad(e, &vp(&to))),
        }
    }
}
