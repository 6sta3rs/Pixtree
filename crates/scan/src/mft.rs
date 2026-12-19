//! Szybki skan NTFS: cała tabela MFT czytana wprost z woluminu (tylko odczyt, wymaga administratora).
//! Parsowanie to czyste funkcje na bajtach: uszkodzone dane dają None, nigdy panikę.
use crate::{flags, name_hash, rank, sys, u16_at, u32_at, u64_at, unix, utf8, Progress, STOP};
use px_core::{Builder, Id, Tree, DIR, ROOT};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Mutex,
    },
};

const NONE: u32 = u32::MAX;
/// rodzic plików systemowych NTFS (rekordy 0-15)
const META: u32 = u32::MAX - 1;
const ROOT_REC: usize = 5;
const CHUNK: usize = 4 << 20;
const REF: u64 = 0xFFFF_FFFF_FFFF;

// --- parser ---

/// Sprawdza nagłówek i przywraca końcówki sektorów (update sequence array).
fn fixup(r: &mut [u8]) -> Option<()> {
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
fn attrs(r: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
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
fn resident(a: &[u8]) -> Option<&[u8]> {
    if a[8] != 0 {
        return None;
    }
    let o = u16_at(a, 20)? as usize;
    a.get(o..o.checked_add(u32_at(a, 16)? as usize)?)
}
/// Mapa klastrów atrybutu: (liczba klastrów, LCN albo None dla dziury)
fn runs(a: &[u8]) -> Option<Vec<(u64, Option<u64>)>> {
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
struct Rec {
    base: u64,
    seq: u16,
    dir: bool,
    /// ma $ATTRIBUTE_LIST, czyli reszta danych jest w innych rekordach
    list: bool,
    mtime: u32,
    attr: u32,
    tag: u32,
    size: u64,
    alloc: u64,
    /// (odwołanie do folderu, czy to krótka nazwa DOS, nazwa)
    names: Vec<(u64, bool, String)>,
}
fn parse(r: &mut [u8]) -> Option<Rec> {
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
fn merge(parts: Vec<Rec>) -> Option<Rec> {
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

// --- odczyt ---

pub struct Geometry {
    pub cluster: u64,
    pub record: usize,
    pub mft_lcn: u64,
    pub mft_len: u64,
}
/// Czyta z woluminu od podanego bajtu; offset i długość są wielokrotnością klastra albo 4 KB.
type Pread<'a> = dyn Fn(u64, &mut [u8]) -> Result<(), String> + Sync + 'a;
const BAD: &str = "Nie rozumiem tabeli plików na tym dysku";

#[derive(Clone, Copy)]
#[repr(C, align(4096))]
struct Page([u8; 4096]);
/// Bufor wyrównany do strony (odczyt z pominięciem pamięci podręcznej tego wymaga).
struct Buf(Vec<Page>);
impl Buf {
    fn new(n: usize) -> Self {
        Buf(vec![Page([0; 4096]); n.div_ceil(4096)])
    }
    fn bytes(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.0.as_mut_ptr() as *mut u8, self.0.len() * 4096) }
    }
}

/// Kolejne kawałki pliku na dysku: (bajt w pliku, bajt na woluminie, długość)
#[derive(Default)]
struct Extents(Vec<(u64, u64, u64)>);
impl Extents {
    fn len(&self) -> u64 {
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
    fn read(&self, at: u64, buf: &mut [u8], pread: &Pread) -> Result<(), String> {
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
fn mft_extents(g: &Geometry, pread: &Pread) -> Option<(Extents, Vec<u8>)> {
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
fn jobs(bits: &[u8], record: usize, unit: u64, len: u64) -> Vec<(u64, u64)> {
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

// --- składanie drzewa ---

struct Acc {
    b: Builder,
    /// numer kolejny rodzica dla każdego węzła (wykrywa odwołania do folderu, którego już nie ma)
    pseq: Vec<u16>,
    /// rekord -> węzeł folderu / numer kolejny rekordu
    node: Vec<Id>,
    seq: Vec<u16>,
    /// pliki z kilkoma nazwami: (pierwszy węzeł, liczba nazw), węzły obok siebie
    links: Vec<(Id, u32)>,
    parts: HashMap<u32, Vec<Rec>>,
}
impl Acc {
    fn new(records: usize) -> Self {
        Acc {
            b: Builder::new(records),
            pseq: vec![0],
            node: vec![NONE; records],
            seq: vec![0; records],
            links: vec![],
            parts: HashMap::new(),
        }
    }
    /// Przyjmuje rekord; zwraca (pliki, bajty) do licznika.
    fn add(&mut self, no: usize, r: Rec) -> (u64, u64) {
        if r.base != 0 || r.list {
            let key = if r.base != 0 { (r.base & REF).min(NONE as u64) as u32 } else { no as u32 };
            self.parts.entry(key).or_default().push(r);
            return (0, 0);
        }
        self.emit(no, r)
    }
    fn emit(&mut self, no: usize, mut r: Rec) -> (u64, u64) {
        if no >= self.node.len() {
            return (0, 0);
        }
        if no == ROOT_REC {
            (self.node[no], self.seq[no]) = (ROOT, r.seq);
            return (0, 0);
        }
        if r.names.iter().any(|n| !n.1) {
            r.names.retain(|n| !n.1)
        } else {
            r.names.truncate(1)
        }
        if r.names.is_empty() {
            if no < 24 {
                return (0, 0);
            } // zarezerwowane przez NTFS
            r.names.push((0, false, format!("#{no}")));
        }
        let f = flags(r.dir, r.attr, r.tag);
        if no < 16 {
            if no == 8 {
                r.alloc = 0
            } // $BadClus udaje plik wielkości dysku
            r.size = r.alloc;
        }
        let (mut size, mut alloc) = if r.dir { (0, 0) } else { (r.size, r.alloc) };
        let out = (if r.dir { 0 } else { r.names.len() as u64 }, alloc);
        let first = self.b.len() as Id;
        if r.dir {
            r.names.truncate(1);
            (self.node[no], self.seq[no]) = (first, r.seq)
        } else if r.names.len() > 1 {
            self.links.push((first, r.names.len() as u32))
        }
        for (p, _, name) in &r.names {
            let parent = if no < 16 { META } else { (p & REF).min(NONE as u64) as u32 };
            // skrót nazwy folderu czeka w `size` na liczenie rang, potem jest zerowany
            self.b.push(parent, name, if r.dir { name_hash(name) } else { size }, alloc, r.mtime, f);
            self.pseq.push((p >> 48) as u16);
            (size, alloc) = (0, 0);
        }
        out
    }
    fn finish(mut self, root: &str, p: &Progress) -> Tree {
        for (no, parts) in std::mem::take(&mut self.parts) {
            let Some(r) = merge(parts) else { continue };
            let (f, by) = self.emit(no as usize, r);
            p.files.fetch_add(f, Relaxed);
            p.bytes.fetch_add(by, Relaxed);
        }
        let Acc { mut b, pseq, node, seq, links, .. } = self;
        let n = b.len() as Id;
        let meta = b.push(ROOT, "$NTFS", 0, 0, 0, DIR);
        let mut lost = vec![];
        for i in 1..n {
            let x = b.node_mut(i);
            let p = x.parent as usize;
            x.parent = match node.get(p) {
                _ if x.parent == META => meta,
                Some(&d) if d != NONE && (seq[p] == pseq[i as usize] || pseq[i as usize] == 0) => d,
                _ => {
                    lost.push(i);
                    ROOT
                }
            };
        }
        drop((pseq, seq));
        // foldery wskazujące na siebie nawzajem (uszkodzony dysk) też są zgubione
        let mut seen = vec![0u32; n as usize + 1];
        for &d in node.iter().filter(|&&d| d != NONE && d != ROOT) {
            let mut i = d;
            while i != ROOT && seen[i as usize] == 0 {
                seen[i as usize] = d;
                i = b.node_mut(i).parent
            }
            if i != ROOT && seen[i as usize] == d {
                // wróciliśmy do węzła z tego samego przejścia
                b.node_mut(i).parent = ROOT;
                lost.push(i);
            }
        }
        drop(seen);
        let dirs: Vec<(u32, Id)> = node
            .iter()
            .enumerate()
            .filter(|&(i, &d)| d != NONE && i >= 16 || i == ROOT_REC)
            .map(|(i, &d)| (i as u32, if i == ROOT_REC { ROOT } else { d }))
            .collect();
        drop(node);
        if !lost.is_empty() {
            let o = b.push(ROOT, "$Orphans", 0, 0, 0, DIR);
            for i in lost {
                b.node_mut(i).parent = o
            }
        }
        for (first, k) in links {
            let best = (first..first + k)
                .min_by_key(|&i| {
                    let (mut p, mut v) = (b.node_mut(i).parent, vec![]);
                    while p != ROOT {
                        let x = b.node_mut(p);
                        v.push(x.size);
                        p = x.parent
                    }
                    v.iter().rev().fold(0, |r, &h| rank(r, h))
                })
                .unwrap();
            let x = b.node_mut(first);
            let s = (std::mem::take(&mut x.size), std::mem::take(&mut x.alloc));
            let x = b.node_mut(best);
            (x.size, x.alloc) = s;
        }
        for i in 0..b.len() as Id {
            let x = b.node_mut(i);
            if x.is_dir() {
                x.size = 0
            }
        }
        let mut t = b.finish(root);
        t.dirs = dirs;
        t.dirs.retain(|d| t.nodes[d.1 as usize].flags & px_core::LINK == 0);
        t.dirs.shrink_to_fit();
        t
    }
}

/// Całość na dowolnym źródle bajtów (wolumin albo obraz w testach).
fn build(root: &str, g: &Geometry, pread: &Pread, p: &Progress) -> Result<Tree, String> {
    if !matches!(g.record, 512..=65536)
        || !g.record.is_power_of_two()
        || !g.cluster.is_power_of_two()
        || g.cluster < 512
    {
        return Err(BAD.into());
    }
    let (ext, bits) = mft_extents(g, pread).ok_or(BAD)?;
    let len = g.mft_len.min(ext.len());
    let records = (len / g.record as u64).min(META as u64) as usize;
    let jobs = jobs(&bits, g.record, g.cluster.max(4096), len);
    drop(bits);
    let acc = Mutex::new(Acc::new(records));
    let (next, stop, err) = (AtomicU64::new(0), AtomicBool::new(false), Mutex::new(None));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8) {
            s.spawn(|| {
                let mut buf = Buf::new(CHUNK);
                let mut list = Vec::with_capacity(CHUNK / g.record);
                while !stop.load(Relaxed) && !p.cancel.load(Relaxed) {
                    let j = next.fetch_add(1, Relaxed) as usize;
                    let Some(&(at, n)) = jobs.get(j) else { return };
                    let n = n as usize;
                    let b = &mut buf.bytes()[..n.next_multiple_of(g.cluster.max(4096) as usize)];
                    if let Err(e) = ext.read(at, b, pread) {
                        *err.lock().unwrap() = Some(e);
                        stop.store(true, Relaxed);
                        return;
                    }
                    let first = (at / g.record as u64) as usize;
                    list.extend(
                        b[..n].chunks_exact_mut(g.record).enumerate().filter_map(|(i, r)| Some((first + i, parse(r)?))),
                    );
                    let mut a = acc.lock().unwrap();
                    let (f, by) = list.drain(..).fold((0, 0), |s, (no, r)| {
                        let x = a.add(no, r);
                        (s.0 + x.0, s.1 + x.1)
                    });
                    drop(a);
                    p.files.fetch_add(f, Relaxed);
                    p.bytes.fetch_add(by, Relaxed);
                    *p.current.lock().unwrap() = format!("Czytam spis plików: {}%", (j + 1) * 100 / jobs.len());
                }
            });
        }
    });
    if p.cancel.load(Relaxed) {
        return Err(STOP.into());
    }
    if let Some(e) = err.into_inner().unwrap() {
        return Err(e);
    }
    *p.current.lock().unwrap() = "Układam pliki w foldery".into();
    Ok(acc.into_inner().unwrap().finish(root, p))
}

pub fn scan(root: &str, p: &Progress) -> Result<Tree, String> {
    if root.len() != 3 || !root.ends_with(":\\") {
        return Err("Szybki skan działa tylko dla całego dysku".into());
    }
    let d = sys::probe(root).ok_or("Nie ma takiego dysku")?;
    if d.fs != "NTFS" || d.network {
        return Err("Szybki skan działa tylko na dyskach NTFS".into());
    }
    if !sys::is_admin() {
        return Err("Szybki skan wymaga uprawnień administratora".into());
    }
    let v = sys::Volume::open(&root[..2]).ok_or("Nie udało się otworzyć dysku do szybkiego skanu")?;
    build(root, &v.geometry(), &|at, b| v.read(at, b), p)
}

#[cfg(test)]
mod t {
    use super::*;
    const DAY: u64 = 133_000_000_000_000_000; // FILETIME, rok 2022

    fn pad8(mut v: Vec<u8>) -> Vec<u8> {
        v.resize(v.len().next_multiple_of(8), 0);
        v
    }
    fn res(t: u32, name: &str, val: &[u8]) -> Vec<u8> {
        let n: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let off = (24 + n.len()).next_multiple_of(8);
        let mut a = vec![0; off];
        a[0..4].copy_from_slice(&t.to_le_bytes());
        a[9] = (n.len() / 2) as u8;
        a[10] = 24;
        a[16..20].copy_from_slice(&(val.len() as u32).to_le_bytes());
        a[20..22].copy_from_slice(&(off as u16).to_le_bytes());
        a[24..24 + n.len()].copy_from_slice(&n);
        a.extend(val);
        let mut a = pad8(a);
        let l = a.len() as u32;
        a[4..8].copy_from_slice(&l.to_le_bytes());
        a
    }
    /// total: Some = plik z dziurami/skompresowany (nagłówek 72 bajty)
    fn nonres(t: u32, name: &str, vcn: u64, real: u64, alloc: u64, total: Option<u64>, runs: &[u8]) -> Vec<u8> {
        let n: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let h = if total.is_some() { 72 } else { 64 };
        let off = (h + n.len()).next_multiple_of(8);
        let mut a = vec![0; off];
        a[0..4].copy_from_slice(&t.to_le_bytes());
        (a[8], a[9], a[10], a[32]) = (1, (n.len() / 2) as u8, h as u8, off as u8);
        a[16..24].copy_from_slice(&vcn.to_le_bytes());
        a[40..48].copy_from_slice(&alloc.to_le_bytes());
        a[48..56].copy_from_slice(&real.to_le_bytes());
        if let Some(x) = total {
            a[13] = 0x80;
            a[64..72].copy_from_slice(&x.to_le_bytes())
        }
        a[h..h + n.len()].copy_from_slice(&n);
        a.extend(runs);
        a.push(0);
        let mut a = pad8(a);
        let l = a.len() as u32;
        a[4..8].copy_from_slice(&l.to_le_bytes());
        a
    }
    fn std_info(attr: u32) -> Vec<u8> {
        let mut v = vec![0; 72];
        v[8..16].copy_from_slice(&DAY.to_le_bytes());
        v[32..36].copy_from_slice(&attr.to_le_bytes());
        res(0x10, "", &v)
    }
    fn mref(no: u64, seq: u64) -> u64 {
        no | seq << 48
    }
    fn fname(parent: u64, ns: u8, name: &str) -> Vec<u8> {
        let u: Vec<u16> = name.encode_utf16().collect();
        let mut v = vec![0; 66];
        v[..8].copy_from_slice(&parent.to_le_bytes());
        (v[64], v[65]) = (u.len() as u8, ns);
        v.extend(u.iter().flat_map(|c| c.to_le_bytes()));
        res(0x30, "", &v)
    }
    /// rekord 1024 B z poprawnymi końcówkami sektorów
    fn rec(seq: u16, fl: u16, base: u64, attrs: &[Vec<u8>]) -> Vec<u8> {
        let mut r = vec![0u8; 1024];
        r[..4].copy_from_slice(b"FILE");
        (r[4], r[6], r[20]) = (48, 3, 56);
        r[16..18].copy_from_slice(&seq.to_le_bytes());
        r[22..24].copy_from_slice(&fl.to_le_bytes());
        r[32..40].copy_from_slice(&base.to_le_bytes());
        let mut b: Vec<u8> = attrs.concat();
        b.extend([0xFF; 4]);
        b.extend([0; 4]);
        assert!(56 + b.len() <= 1024);
        r[56..56 + b.len()].copy_from_slice(&b);
        r[24..28].copy_from_slice(&(56 + b.len() as u32).to_le_bytes());
        r[48..50].copy_from_slice(&[0xAB, 0xCD]);
        for i in 1..3 {
            let e = i * 512 - 2;
            let x = [r[e], r[e + 1]];
            r[48 + i * 2..50 + i * 2].copy_from_slice(&x);
            r[e..e + 2].copy_from_slice(&[0xAB, 0xCD]);
        }
        r
    }
    fn list_entry(t: u32, vcn: u64, r: u64) -> Vec<u8> {
        let mut e = vec![0; 32];
        e[..4].copy_from_slice(&t.to_le_bytes());
        (e[4], e[7]) = (32, 26);
        e[8..16].copy_from_slice(&vcn.to_le_bytes());
        e[16..24].copy_from_slice(&r.to_le_bytes());
        e
    }

    #[test]
    fn single_records() {
        let root = mref(5, 5);
        // zawartość wychodzi poza pierwszy sektor, więc bez przywrócenia końcówek nazwa byłaby zepsuta
        let long = "ż".repeat(250);
        let mut r =
            rec(3, 1, 0, &[std_info(0x20), fname(root, 1, &long), fname(root, 2, "KROTKA~1"), res(0x80, "", &[7; 33])]);
        let x = parse(&mut r).unwrap();
        assert_eq!((x.size, x.alloc, x.seq, x.dir, x.mtime), (33, 0, 3, false, unix(DAY)));
        assert_eq!(x.names, [(root, false, long), (root, true, "KROTKA~1".into())]);
        // dziurawy plik: liczy się pole "total allocated"; strumień nazwany dokłada miejsce, nie rozmiar
        let mut r = rec(
            1,
            1,
            0,
            &[
                fname(root, 3, "a"),
                nonres(0x80, "", 0, 1 << 30, 1 << 30, Some(8192), &[0x01, 5]),
                nonres(0x80, "WofCompressedData", 0, 5000, 8192, None, &[0x11, 2, 9]),
            ],
        );
        let x = parse(&mut r).unwrap();
        assert_eq!((x.size, x.alloc), (1 << 30, 16384));
        // junction
        let mut r = rec(1, 3, 0, &[std_info(0x400), fname(root, 3, "j"), res(0xC0, "", &0xA000_0003u32.to_le_bytes())]);
        let x = parse(&mut r).unwrap();
        assert_eq!(flags(x.dir, x.attr, x.tag), DIR | px_core::LINK);
        assert_eq!(flags(false, 0x400 | 0x1000, 0x9000_601A), px_core::CLOUD);
        assert_eq!(flags(true, 0x10 | 0x400, 0x9000_601A), DIR);
        // usunięty, rozdarty zapis, zły podpis, ucięty
        let ok = rec(1, 1, 0, &[fname(root, 3, "a")]);
        assert!(parse(&mut rec(1, 0, 0, &[fname(root, 3, "a")])).is_none());
        for (i, v) in [(1022, 0), (0, b'B'), (6, 9)] {
            let mut r = ok.clone();
            r[i] = v;
            assert!(parse(&mut r).is_none())
        }
        for n in 0..1024 {
            assert!(parse(&mut ok[..n].to_vec()).is_none())
        }
    }
    #[test]
    fn empty_parts_are_skipped() {
        let mb = 1 << 20;
        let mut bits = vec![0u8; 16 << 10]; // 128 tys. rekordów po 1 KB = 128 MB tabeli
        bits[0] = 1;
        bits[10 << 10] = 8; // rekord w 80. megabajcie
        assert_eq!(jobs(&bits, 1024, 4096, 128 * mb), [(0, 64 << 10), (80 * mb, 64 << 10)]);
        let all = |v: Vec<(u64, u64)>| {
            v.iter().fold(0, |at, j| {
                assert!(j.0 == at && j.1 <= CHUNK as u64);
                at + j.1
            })
        };
        assert_eq!(all(jobs(&[], 1024, 4096, 9 * mb + 4096)), 9 * mb + 4096);
        assert_eq!(all(jobs(&bits[..0], 4096, 65536, 9 * mb)), 9 * mb);
        assert_eq!(all(jobs(&[255; 8 << 10], 1024, 4096, 70 * mb)), 70 * mb); // końcówki bez bitmapy nie wolno zgubić
    }
    #[test]
    fn data_runs() {
        let r = |b: &[u8]| runs(&nonres(0x80, "", 0, 0, 0, None, b));
        assert_eq!(
            r(&[0x21, 0x18, 0x34, 0x56, 0x11, 4, 0xF0, 0x01, 9]),
            Some(vec![(0x18, Some(0x5634)), (4, Some(0x5624)), (9, None)])
        );
        assert_eq!(r(&[0x11, 4, 0xF0]), None); // ujemny klaster
        assert_eq!(r(&[0xF1, 1]), None);
        assert_eq!(r(&[0x10, 1]), None);
    }

    const G: Geometry = Geometry { cluster: 4096, record: 1024, mft_lcn: 4, mft_len: 56 << 10 };
    /// Wolumin 40 klastrów; MFT w trzech kawałkach, dwa ostatnie opisane w rekordzie 15 przez listę atrybutów.
    fn image() -> Vec<u8> {
        let root = mref(5, 5);
        let file = |p: u64, n: &str, size: u64| {
            rec(
                1,
                1,
                0,
                &[
                    std_info(0x20),
                    fname(p, 3, n),
                    nonres(0x80, "", 0, size, size.next_multiple_of(4096), None, &[0x11, 1, 1]),
                ],
            )
        };
        let dir = |seq: u16, p: u64, n: &str| rec(seq, 3, 0, &[std_info(0), fname(p, 3, n)]);
        let mut m = vec![vec![0u8; 1024]; 56];
        let list = [list_entry(0x80, 0, mref(0, 1)), list_entry(0x80, 4, mref(15, 1))].concat();
        m[0] = rec(
            1,
            1,
            0,
            &[
                std_info(6),
                res(0x20, "", &list),
                fname(root, 3, "$MFT"),
                nonres(0x80, "", 0, 56 << 10, 56 << 10, None, &[0x11, 4, 4]),
            ],
        );
        m[15] = rec(1, 1, mref(0, 1), &[nonres(0x80, "", 4, 0, 0, None, &[0x11, 8, 20, 0x11, 2, 0xF8])]);
        m[5] = dir(5, root, ".");
        m[8] = rec(8, 1, 0, &[fname(root, 3, "$BadClus"), nonres(0x80, "$Bad", 0, 1 << 39, 1 << 39, None, &[0x01, 1])]);
        m[11] = dir(11, root, "$Extend");
        m[24] = rec(
            1,
            1,
            0,
            &[fname(mref(11, 11), 3, "$UsnJrnl"), nonres(0x80, "$J", 0, 1 << 33, 1 << 33, Some(32768), &[0x01, 1])],
        );
        m[30] = dir(2, root, "Folder");
        m[31] = dir(1, mref(30, 2), "WinSxS");
        m[32] = file(mref(30, 2), "duży.bin", 10_000);
        m[33] = file(mref(30, 1), "zgubiony", 5000); // stary numer folderu
        m[34] = file(mref(33, 1), "w pliku", 100); // rodzic nie jest folderem
        m[35] = rec(
            1,
            1,
            0,
            &[
                std_info(0x20),
                fname(mref(31, 1), 1, "lib.dll"),
                fname(mref(30, 2), 1, "lib.dll"),
                nonres(0x80, "", 0, 4096, 4096, None, &[0x11, 1, 1]),
            ],
        );
        // plik rozbity: nazwa i pierwszy kawałek danych w innych rekordach
        m[36] = rec(4, 1, 0, &[std_info(0x20), res(0x20, "", &list_entry(0x30, 0, mref(50, 1)))]);
        m[50] = rec(
            1,
            1,
            mref(36, 4),
            &[fname(root, 3, "rozbity"), nonres(0x80, "", 0, 70_000, 73_728, None, &[0x11, 1, 1])],
        );
        m[51] = rec(1, 1, mref(36, 4), &[nonres(0x80, "", 1, 0, 0, None, &[0x11, 17, 1])]);
        m[52] = rec(1, 1, mref(36, 3), &[nonres(0x80, "", 0, 9 << 30, 9 << 30, None, &[0x11, 17, 1])]); // po innym pliku
        m[40] = dir(1, mref(41, 1), "pętla1");
        m[41] = dir(1, mref(40, 1), "pętla2");
        m[42] = file(mref(40, 1), "w pętli", 1);
        m[55] = file(root, "ostatni", 8192);
        let m = m.concat();
        let mut v = vec![0xEEu8; 40 * 4096];
        for (file, lcn, n) in [(0, 4, 4), (4, 20, 8), (12, 12, 2)] {
            v[lcn * 4096..(lcn + n) * 4096].copy_from_slice(&m[file * 4096..(file + n) * 4096])
        }
        v
    }
    fn run(v: &[u8], p: &Progress) -> Result<Tree, String> {
        build(
            "C:\\",
            &G,
            &|at, b| {
                b.copy_from_slice(
                    at.try_into().ok().and_then(|a: usize| v.get(a..a.checked_add(b.len())?)).ok_or("odczyt")?,
                );
                Ok(())
            },
            p,
        )
    }
    #[test]
    fn whole_volume() {
        let p = Progress::default();
        let t = run(&image(), &p).unwrap();
        let n = |s: &str| t.get(t.find(s).unwrap_or_else(|| panic!("brak {s}")));
        assert_eq!((n("C:\\Folder").size, n("C:\\Folder").files), (14_096, 3));
        assert_eq!(n("C:\\Folder\\duży.bin").alloc, 12_288);
        assert_eq!((n("C:\\Folder\\lib.dll").size, n("C:\\Folder\\WinSxS\\lib.dll").size), (4096, 0));
        assert_eq!(
            (n("C:\\rozbity").size, n("C:\\rozbity").alloc, n("C:\\rozbity").mtime),
            (70_000, 73_728, unix(DAY))
        );
        assert_eq!(n("C:\\ostatni").size, 8192);
        assert_eq!((n("C:\\$NTFS\\$MFT").alloc, n("C:\\$NTFS\\$Extend\\$UsnJrnl").alloc), (56 << 10, 32768));
        assert_eq!(n("C:\\$NTFS").alloc, (56 << 10) + 32768);
        assert_eq!((n("C:\\$Orphans").files, n("C:\\$Orphans").size), (3, 5101));
        let (r, files) = (t.get(ROOT), t.nodes.iter().filter(|n| !n.is_dir()).count() as u32);
        assert_eq!(r.files, files); // nic nie wypadło z drzewa
        assert_eq!((p.files.load(Relaxed), p.bytes.load(Relaxed)), (files as u64, r.alloc));
        p.cancel.store(true, Relaxed);
        assert_eq!(run(&image(), &p).err().unwrap(), STOP);
    }
    /// Sam koszt procesora przy 4 mln rekordów: cargo test --release -p px-scan -- --ignored --nocapture cpu
    #[test]
    #[ignore]
    fn cpu() {
        const N: u64 = 4 << 20;
        let root = mref(5, 5);
        let tpl = |dir: bool, multi: bool| {
            let mut a =
                vec![std_info(0x20), fname(root, 2, "ABCDEF~1.TXT"), fname(root, 1, "nazwa-pliku-00000000.json")];
            if multi {
                a.push(res(0x20, "", &list_entry(0x30, 0, 1)))
            }
            if !dir {
                a.push(nonres(0x80, "", 0, 5000, 8192, None, &[0x11, 1, 1]))
            }
            rec(1, if dir { 3 } else { 1 }, 0, &a)
        };
        let t = [tpl(false, false), tpl(true, false), tpl(false, true)];
        let find =
            |r: &[u8], x: &[u8]| r.windows(x.len()).enumerate().filter(|w| w.1 == x).map(|w| w.0).collect::<Vec<_>>();
        let zeros: Vec<u8> = "00000000".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let at: Vec<_> = t.iter().map(|r| (find(r, &root.to_le_bytes()), find(r, &zeros)[0])).collect();
        let mut r0 = rec(
            1,
            1,
            0,
            &[fname(root, 3, "$MFT"), nonres(0x80, "", 0, N << 10, N << 10, None, &[0x33, 0, 0, 0x10, 0, 0, 0x10])],
        );
        r0[40] = 0;
        let g = Geometry { cluster: 4096, record: 1024, mft_lcn: 0x10_0000, mft_len: N << 10 };
        let p = Progress::default();
        let t0 = std::time::Instant::now();
        let x = build(
            "C:\\",
            &g,
            &|o, b| {
                let first = (o - (0x10_0000 << 12)) / 1024;
                for (i, r) in b.chunks_exact_mut(1024).enumerate() {
                    let no = first + i as u64;
                    if no == 0 {
                        r.copy_from_slice(&r0);
                        continue;
                    }
                    if no == 5 {
                        r.copy_from_slice(&rec(5, 3, 0, &[fname(root, 3, ".")]));
                        continue;
                    }
                    let k = if no % 8 == 0 {
                        1
                    } else if no % 7 == 0 {
                        2
                    } else {
                        0
                    };
                    r.copy_from_slice(&t[k]);
                    let parent = if no < 4096 {
                        root
                    } else {
                        mref((no.wrapping_mul(2_654_435_761) % no) / 8 * 8 | (no < 80) as u64 * 5, 1)
                    };
                    for &q in &at[k].0 {
                        r[q..q + 8].copy_from_slice(&parent.to_le_bytes())
                    }
                    for (j, c) in format!("{no:08}").bytes().enumerate() {
                        r[at[k].1 + j * 2] = c
                    }
                }
                Ok(())
            },
            &p,
        )
        .unwrap();
        println!("{:.2?}: {} węzłów", t0.elapsed(), x.nodes.len());
    }
    #[test]
    fn garbage_never_panics() {
        let mut x = 0x1234_5678_9ABC_DEFFu64;
        let mut rnd = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let good = image();
        for _ in 0..3000 {
            let mut v = good.clone();
            for _ in 0..1 + rnd() % 60 {
                // tylko obszar MFT: klastry 4-7, 12-13, 20-27
                let c = [4, 5, 6, 7, 12, 13, 20, 21, 22, 23, 24, 25, 26, 27][rnd() as usize % 14];
                let rec = c * 4096 + rnd() as usize % 4 * 1024;
                v[rec + (rnd() as usize % if rnd() % 2 == 0 { 120 } else { 1024 })] = match rnd() % 3 {
                    0 => 0xFF,
                    1 => 0,
                    _ => rnd() as u8,
                };
            }
            if let Ok(t) = run(&v, &Progress::default()) {
                for i in 0..t.nodes.len() as Id {
                    t.path(i);
                }
            }
        }
        for i in 0..200_000 {
            let mut r: Vec<u8> = (0..128).flat_map(|_| rnd().to_le_bytes()).collect();
            if i % 2 == 0 {
                r[..56].copy_from_slice(&good[4 * 4096..][..56]);
                let u = [r[48], r[49]];
                r[510..512].copy_from_slice(&u);
                r[1022..].copy_from_slice(&u)
            }
            let _ = parse(&mut r);
            let _ = runs(&r);
        }
    }
}
