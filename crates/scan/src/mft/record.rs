//! Parser rekordu MFT: czyste funkcje na bajtach, uszkodzone dane dają None.
use super::NONE;
use crate::{u16_at, u32_at, u64_at, unix, utf8};

/// Sprawdza nagłówek i przywraca końcówki sektorów (update sequence array).
pub(super) fn fixup(r: &mut [u8]) -> Option<()> {
    if r.get(..4)? != b"FILE" {
        return None;
    }
    let (off, n) = (u16_at(r, 4)? as usize, u16_at(r, 6)? as usize);
    if n < 2 || (n - 1) * 512 != r.len() {
        return None;
    }
    let usn = u16_at(r, off)?;
    for i in 1..n {
        let (src, end) = (off + i * 2, i * 512 - 2);
        let v = u16_at(r, src)?;
        if u16_at(r, end)? != usn {
            return None;
        } // rekord zapisany w połowie
        r[end..end + 2].copy_from_slice(&v.to_le_bytes());
    }
    Some(())
}
/// Atrybuty rekordu: (typ, bajty atrybutu z nagłówkiem)
pub(super) fn attrs(r: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut o = u16_at(r, 20).unwrap_or(0) as usize;
    let end = (u32_at(r, 24).unwrap_or(0) as usize).min(r.len());
    std::iter::from_fn(move || {
        let (t, n) = (u32_at(r, o)?, u32_at(r, o + 4)? as usize);
        if t == NONE || n < 24 || o + n > end {
            return None;
        }
        let a = &r[o..o + n];
        o += n;
        Some((t, a))
    })
}
pub(super) fn resident(a: &[u8]) -> Option<&[u8]> {
    if a[8] != 0 {
        return None;
    }
    let o = u16_at(a, 20)? as usize;
    a.get(o..o.checked_add(u32_at(a, 16)? as usize)?)
}
/// Mapa klastrów atrybutu: (liczba klastrów, LCN albo None dla dziury)
pub(super) fn runs(a: &[u8]) -> Option<Vec<(u64, Option<u64>)>> {
    let (mut o, mut lcn, mut v) = (u16_at(a, 32)? as usize, 0i64, vec![]);
    loop {
        let h = *a.get(o)?;
        if h == 0 {
            return Some(v);
        }
        let (nl, no) = ((h & 15) as usize, (h >> 4) as usize);
        if nl == 0 || nl > 8 || no > 8 {
            return None;
        }
        let b = a.get(o + 1..o + 1 + nl + no)?;
        let num = |b: &[u8]| b.iter().rev().fold(0u64, |x, &c| x << 8 | c as u64);
        let len = num(&b[..nl]);
        if len == 0 || len >> 48 != 0 {
            return None;
        }
        if no == 0 {
            v.push((len, None))
        } else {
            let sh = 64 - 8 * no as u32;
            lcn = lcn.checked_add((num(&b[nl..]) << sh) as i64 >> sh)?;
            if !(0..1 << 48).contains(&lcn) {
                return None;
            }
            v.push((len, Some(lcn as u64)));
        }
        o += 1 + nl + no;
    }
}

/// Rekord pliku albo jego dalszy ciąg (`base` != 0).
#[derive(Default, Debug, Clone, PartialEq)]
pub(super) struct Rec {
    pub(super) base: u64,
    pub(super) seq: u16,
    pub(super) dir: bool,
    /// ma $ATTRIBUTE_LIST, czyli reszta danych jest w innych rekordach
    pub(super) list: bool,
    pub(super) mtime: u32,
    pub(super) attr: u32,
    pub(super) tag: u32,
    pub(super) size: u64,
    pub(super) alloc: u64,
    /// (odwołanie do folderu, czy to krótka nazwa DOS, nazwa)
    pub(super) names: Vec<(u64, bool, String)>,
}
pub(super) fn parse(r: &mut [u8]) -> Option<Rec> {
    fixup(r)?;
    let r = &*r;
    let fl = u16_at(r, 22)?;
    if fl & 1 == 0 {
        return None;
    } // usunięty
    let mut x = Rec { base: u64_at(r, 32)?, seq: u16_at(r, 16)?, dir: fl & 2 != 0, ..Default::default() };
    for (t, a) in attrs(r) {
        match t {
            0x10 => {
                if let Some(v) = resident(a) {
                    x.mtime = unix(u64_at(v, 8).unwrap_or(0));
                    x.attr = u32_at(v, 32).unwrap_or(0);
                }
            }
            0x20 => x.list = true,
            0x30 => {
                if let Some((v, n)) = resident(a).and_then(|v| Some((v, *v.get(64)? as usize))) {
                    let (Some(p), Some(b)) = (u64_at(v, 0), v.get(66..66 + n * 2)) else { continue };
                    let mut s = String::with_capacity(n);
                    utf8(b, &mut s);
                    // '\' w uszkodzonej nazwie zepsułby ścieżki
                    if s.contains(['\\', '/', '\0']) {
                        s = s.replace(['\\', '/', '\0'], "?")
                    }
                    if !s.is_empty() {
                        x.names.push((p, v[65] == 2, s))
                    }
                }
            }
            0x80 => {
                let main = a[9] == 0; // strumień bez nazwy = treść pliku; nazwane zajmują miejsce, ale nie zmieniają rozmiaru
                if a[8] == 0 {
                    if main {
                        x.size = u32_at(a, 16)? as u64
                    }
                } else if u64_at(a, 16) == Some(0) {
                    // rozmiary są tylko w pierwszym kawałku
                    let packed = u16_at(a, 12)? & 0x8001 != 0 && u16_at(a, 32)? >= 72; // skompresowany lub z dziurami
                    x.alloc = x.alloc.saturating_add(u64_at(a, if packed { 64 } else { 40 }).unwrap_or(0).min(1 << 48));
                    if main {
                        x.size = u64_at(a, 48).unwrap_or(0).min(1 << 48)
                    }
                }
            }
            0xC0 => x.tag = resident(a).and_then(|v| u32_at(v, 0)).unwrap_or(0),
            _ => {}
        }
    }
    Some(x)
}
/// Skleja rekord główny z dalszymi; None, gdy główny zniknął.
pub(super) fn merge(parts: Vec<Rec>) -> Option<Rec> {
    let (main, ext): (Vec<_>, Vec<_>) = parts.into_iter().partition(|r| r.base == 0);
    let mut x = main.into_iter().next()?;
    for e in ext.into_iter().filter(|e| (e.base >> 48) as u16 == x.seq) {
        if x.mtime == 0 {
            x.mtime = e.mtime
        }
        x.attr |= e.attr;
        x.tag |= e.tag;
        x.size = x.size.max(e.size);
        x.alloc = x.alloc.saturating_add(e.alloc);
        x.names.extend(e.names);
    }
    Some(x)
}
