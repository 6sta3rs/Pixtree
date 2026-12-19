//! Odczyt woluminu: gdzie leży $MFT i które jej kawałki czytać.
use super::{attrs, fixup, resident, runs, CHUNK, REF};
use crate::{u16_at, u32_at, u64_at};
use px_core::tr;

pub struct Geometry {
    pub cluster: u64,
    pub record: usize,
    pub mft_lcn: u64,
    pub mft_len: u64,
}
/// Czyta z woluminu od podanego bajtu; offset i długość są wielokrotnością klastra albo 4 KB.
pub(super) type Pread<'a> = dyn Fn(u64, &mut [u8]) -> Result<(), String> + Sync + 'a;
pub(super) fn bad_table() -> &'static str {
    tr!("Nie rozumiem tabeli plików na tym dysku", "Cannot read the file table of this drive")
}

#[derive(Clone, Copy)]
#[repr(C, align(4096))]
struct Page([u8; 4096]);
/// Bufor wyrównany do strony (odczyt z pominięciem pamięci podręcznej tego wymaga).
pub(super) struct Buf(Vec<Page>);
impl Buf {
    pub(super) fn new(n: usize) -> Self {
        Buf(vec![Page([0; 4096]); n.div_ceil(4096)])
    }
    pub(super) fn bytes(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.0.as_mut_ptr() as *mut u8, self.0.len() * 4096) }
    }
}

/// Kolejne kawałki pliku na dysku: (bajt w pliku, bajt na woluminie, długość)
#[derive(Default)]
pub(super) struct Extents(Vec<(u64, u64, u64)>);
impl Extents {
    pub(super) fn len(&self) -> u64 {
        self.0.last().map_or(0, |e| e.0 + e.2)
    }
    fn add(&mut self, r: Vec<(u64, Option<u64>)>, cluster: u64) -> Option<()> {
        for (n, lcn) in r {
            self.0.push((
                self.len(),
                lcn?.checked_mul(cluster)?,
                n.checked_mul(cluster).filter(|&n| self.len() + n < 1 << 62)?,
            ))
        }
        Some(())
    }
    /// `at` i długość bufora wyrównane do klastra; poza końcem pliku zostają zera.
    pub(super) fn read(&self, at: u64, buf: &mut [u8], pread: &Pread) -> Result<(), String> {
        let end = at + buf.len() as u64;
        let i = self.0.partition_point(|e| e.0 + e.2 <= at);
        for &(f, v, n) in self.0[i..].iter().take_while(|e| e.0 < end) {
            let (a, b) = (at.max(f), end.min(f + n));
            pread(v + a - f, &mut buf[(a - at) as usize..(b - at) as usize])?;
        }
        Ok(())
    }
}

/// Gdzie leży $MFT: z rekordu 0, a gdy tabela jest mocno pofragmentowana, także z jego listy atrybutów.
/// Druga część wyniku: bitmapa zajętych rekordów (pusta, gdy nie da się jej prosto odczytać).
pub(super) fn mft_extents(g: &Geometry, pread: &Pread) -> Option<(Extents, Vec<u8>)> {
    let unit = g.cluster.max(4096) as usize;
    let mut b = Buf::new(unit.max(g.record));
    pread(g.mft_lcn.checked_mul(g.cluster)?, b.bytes()).ok()?;
    let r0 = &mut b.bytes()[..g.record];
    fixup(r0)?;
    let data = |r: &[u8], vcn: u64| {
        attrs(r)
            .find(|(t, a)| *t == 0x80 && a[8] != 0 && a[9] == 0 && u64_at(a, 16) == Some(vcn))
            .and_then(|(_, a)| runs(a))
    };
    let mut x = Extents::default();
    x.add(data(r0, 0)?, g.cluster)?;
    let bits = attrs(r0)
        .find(|(t, a)| *t == 0xB0 && a[8] != 0)
        .and_then(|(_, a)| load(a, g, pread, 1 << 26))
        .unwrap_or_default();
    let Some((_, a)) = attrs(r0).find(|(t, _)| *t == 0x20) else { return Some((x, bits)) };
    let list = match resident(a) {
        Some(v) => v.to_vec(),
        None => load(a, g, pread, 1 << 20)?,
    };
    let (mut parts, mut o) = (vec![], 0);
    while let (Some(t), Some(n)) = (u32_at(&list, o), u16_at(&list, o + 4)) {
        if n < 26 {
            break;
        }
        let (vcn, rec) = (u64_at(&list, o + 8)?, u64_at(&list, o + 16)? & REF);
        if t == 0x80 && list[o + 6] == 0 && vcn > 0 {
            parts.push((vcn, rec))
        }
        o += n as usize;
    }
    parts.sort_unstable();
    for (vcn, rec) in parts {
        if vcn.checked_mul(g.cluster) != Some(x.len()) {
            return None;
        }
        // rekord z dalszym ciągiem mapy leży w już znanej części tabeli
        let at = rec.checked_mul(g.record as u64)?;
        if at >= x.len() {
            return None;
        }
        let start = at / unit as u64 * unit as u64;
        x.read(start, b.bytes(), pread).ok()?;
        let r = b.bytes().get_mut((at - start) as usize..)?.get_mut(..g.record)?;
        fixup(r)?;
        x.add(data(r, vcn)?, g.cluster)?;
    }
    Some((x, bits))
}
/// Treść małego atrybutu leżącego poza rekordem.
fn load(a: &[u8], g: &Geometry, pread: &Pread, max: u64) -> Option<Vec<u8>> {
    let mut e = Extents::default();
    e.add(runs(a)?, g.cluster)?;
    let n = u64_at(a, 48).filter(|&n| n <= max.min(e.len()))? as usize;
    let mut l = Buf::new(n.next_multiple_of(g.cluster.max(4096) as usize));
    e.read(0, l.bytes(), pread).ok()?;
    Some(l.bytes()[..n].to_vec())
}
/// Kawałki tabeli do przeczytania: (bajt, długość). Pomija miejsca bez żadnego zajętego rekordu.
pub(super) fn jobs(bits: &[u8], record: usize, unit: u64, len: u64) -> Vec<(u64, u64)> {
    let block = (record as u64 * 8).max(unit).max(64 << 10); // tyle bajtów tabeli opisuje całkowita liczba bajtów bitmapy
    let step = (block / record as u64 / 8) as usize;
    let mut v: Vec<(u64, u64)> = vec![];
    for i in 0..len.div_ceil(block) {
        // brak bitmapy albo za krótka: czytamy wszystko
        if bits.get(i as usize * step..(i as usize + 1) * step).is_some_and(|b| b.iter().all(|&x| x == 0)) {
            continue;
        }
        let (at, n) = (i * block, block.min(len - i * block));
        match v.last_mut() {
            // krótką przerwę taniej przeczytać niż przeskoczyć
            Some(l) if at - (l.0 + l.1) <= 256 << 10 && at + n - l.0 <= CHUNK as u64 => l.1 = at + n - l.0,
            _ => v.push((at, n)),
        }
    }
    v
}
