//! Odświeżenie skanu z dziennika zmian NTFS (USN): czytamy tylko foldery, w których coś się zmieniło.
//! Działa bez administratora. `None` = trzeba zrobić pełny skan (brak dziennika, dziennik się przewinął, za dużo zmian).
use crate::{
    mark, name_hash, rank,
    root::Root,
    sys, u16_at, u32_at, u64_at,
    walk::{self, Files, Shared, Task},
    Progress,
};
use px_core::{Builder, Id, Node, Tree, CLOUD, DENIED, LINK, ROOT};
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::Ordering::Relaxed,
};

/// Powyżej tylu folderów pełny skan jest równie szybki.
const MAX: usize = 60_000;
/// nadpisanie w miejscu, rozmiar, strumienie, utworzenie, usunięcie, zmiana nazwy, twardy link, kompresja, reparse point.
/// Nadpisanie zmienia tylko datę, ale kosztuje mało: na dysku systemowym 0,5% więcej folderów (zmierzone).
const REASONS: u32 =
    0x1 | 0x2 | 0x4 | 0x10 | 0x20 | 0x40 | 0x100 | 0x200 | 0x1000 | 0x2000 | 0x1_0000 | 0x2_0000 | 0x10_0000;

fn open(root: &str) -> Option<sys::Handle> {
    sys::open(&sys::volume_of(root), 0x8000_0000, 0x0200_0000)
}
/// (numer dziennika, pierwszy zachowany wpis, następny wpis)
fn query(h: &sys::Handle) -> Option<(u64, i64, i64)> {
    let mut b = [0; 80];
    sys::ioctl(h, 0x900F4, &[], &mut b).filter(|&n| n >= 56)?;
    Some((u64_at(&b, 0)?, u64_at(&b, 8)? as i64, u64_at(&b, 16)? as i64))
}
pub fn position(root: &str) -> Option<(u64, i64)> {
    let q = query(&open(root)?)?;
    Some((q.0, q.2))
}

/// Od `from`: rekordy folderów, w których coś się zmieniło, i zaznaczone rekordy zmienionych plików
/// oraz folderów przeniesionych albo usuniętych.
fn changed(h: &sys::Handle, id: u64, from: i64) -> Option<(HashSet<u32>, Vec<bool>)> {
    let (mut out, mut files, mut at, mut b) = (HashSet::new(), vec![], from, vec![0u8; 1 << 20]);
    loop {
        let mut q = vec![]; // READ_USN_JOURNAL_DATA_V1, tylko rekordy w wersji 2
        q.extend(at.to_le_bytes());
        q.extend(REASONS.to_le_bytes());
        q.extend([0; 20]);
        q.extend(id.to_le_bytes());
        q.extend([2, 0, 2, 0, 0, 0, 0, 0]);
        let n = sys::ioctl(h, 0x903AB, &q, &mut b)?; // FSCTL_READ_UNPRIVILEGED_USN_JOURNAL
        let next = u64_at(&b, 0)? as i64;
        let mut o = 8;
        while o < n {
            let r = &b[o..n];
            let len = u32_at(r, 0)? as usize;
            if len < 60 || len > r.len() || u16_at(r, 4)? != 2 {
                return None;
            }
            out.insert((u64_at(r, 16)? & 0xFFFF_FFFF_FFFF).min(u32::MAX as u64) as u32);
            // sam folder liczy się tylko usunięty albo pod nową nazwą, inaczej jego pliki są tam, gdzie były
            if u32_at(r, 52)? & 0x10 == 0 || u32_at(r, 40)? & (0x200 | 0x1000 | 0x2000) != 0 {
                mark(&mut files, (u64_at(r, 8)? & 0xFFFF_FFFF_FFFF) as usize);
            }
            o += len;
        }
        if n <= 8 || next <= at {
            return Some((out, files));
        }
        if out.len() > MAX * 4 {
            return None;
        }
        at = next;
    }
}

pub fn update(old: &Tree, p: &Progress) -> Option<Result<Tree, String>> {
    if old.journal.0 == 0 || old.dirs.is_empty() {
        return None;
    }
    let t0 = std::time::Instant::now();
    let mut lap = t0;
    // usunięty folder wyglądałby jak pusty
    if let Err(e) = walk::reach(&old.root) {
        return Some(Err(e));
    }
    let h = open(&old.root)?;
    let (id, first, next) = query(&h)?;
    if id != old.journal.0 || old.journal.1 < first {
        return None;
    }
    let guard = Root::new(&old.root, true);
    let rec = old.dirs.iter().find(|d| d.1 == ROOT).map(|d| d.0);
    if guard.serial != old.serial || guard.rec.is_some() && guard.rec != rec {
        return None; // pod tą samą ścieżką jest już inny dysk albo folder
    }
    let (dirs, files) = changed(&h, id, old.journal.1)?;
    let mut dirty: Vec<Id> =
        dirs.into_iter().filter_map(|r| Some(old.dirs[old.dirs.binary_search_by_key(&r, |d| d.0).ok()?].1)).collect();
    linked(old, &files, &mut dirty);
    dirty.sort_unstable();
    dirty.dedup();
    dirty.retain(|&i| old.alive(i));
    px_core::lap(&mut lap, "usn: dziennik");
    if dirty.len() > MAX {
        return None;
    }
    // nic się nie zmieniło (częste na dysku zewnętrznym): bez czytania dysku i bez przebudowy
    let mut t = if dirty.is_empty() {
        old.clone()
    } else {
        match relist(old, &dirty, p) {
            Ok(t) => t,
            Err(e) => return Some(Err(e)),
        }
    };
    p.files.store(t.get(ROOT).files as u64, Relaxed);
    p.bytes.store(t.get(ROOT).alloc, Relaxed);
    px_core::lap(&mut lap, "usn: razem relist");
    if let Err(e) = guard.check() {
        return Some(Err(e));
    }
    crate::finish(&mut t, p, t0, Some((id, next)), guard.serial);
    t.fast = old.fast;
    Some(Ok(t))
}

/// Dziennik podaje jedną nazwę zmienionego pliku. Dokładamy foldery wszystkich jego nazw, bo po zmianie jednej
/// inna może przejąć rozmiar albo go oddać, a własny rozmiar zna tylko spis jej folderu.
fn linked(old: &Tree, changed: &[bool], dirty: &mut Vec<Id>) {
    let on = |v: &[bool], rec: u32| rec != 0 && v.get(rec as usize) == Some(&true);
    // przeniesiony albo usunięty folder: o plikach w środku dziennik milczy, a mógł na nich wisieć rozmiar
    let mut st: Vec<Id> = (1..old.nodes.len() as Id).filter(|&i| old.get(i).is_gone()).collect();
    st.extend(old.dirs.iter().filter(|d| on(changed, d.0)).map(|d| d.1));
    let (mut inside, mut held) = (vec![false; old.nodes.len()], vec![]);
    while let Some(i) = st.pop() {
        if std::mem::replace(&mut inside[i as usize], true) {
            continue;
        }
        let x = old.get(i);
        if x.rec != 0 && (x.size, x.alloc) != (0, 0) {
            mark(&mut held, x.rec as usize);
        }
        st.extend(old.kids(i))
    }
    let hit = |n: &&Node| on(changed, n.rec) || !inside[n.parent as usize] && on(&held, n.rec);
    dirty.extend(old.nodes.iter().filter(hit).map(|n| n.parent))
}

/// Kopia drzewa z na nowo odczytanymi folderami `dirty` (posortowane).
fn relist(old: &Tree, dirty: &[Id], p: &Progress) -> Result<Tree, String> {
    let mut lap = std::time::Instant::now();
    let d = sys::probe(&sys::volume_of(&old.root)).unwrap_or_default();
    px_core::lap(&mut lap, "usn: probe");
    let hot = |i: Id| dirty.binary_search(&i).is_ok();
    let mut b = Builder::new(old.nodes.len() + 1000);
    let mut map = vec![u32::MAX; old.nodes.len()];
    let mut recs = vec![u32::MAX; old.nodes.len()];
    for d in &old.dirs {
        recs[d.1 as usize] = d.0
    }
    let (mut known, mut files): (HashMap<Id, HashMap<String, (Id, u32)>>, HashMap<Id, Files>) = Default::default();
    let (mut tasks, mut st) = (vec![], vec![(ROOT, ROOT)]);
    map[ROOT as usize] = ROOT;
    b.node_mut(ROOT).flags |= old.get(ROOT).flags & DENIED;
    while let Some((o, n)) = st.pop() {
        // pod tą ścieżką może już leżeć inny folder: wtedy czyta go nowy wpis, a ten zniknie
        let h = hot(o) && sys::record(&format!("\\\\?\\{}", old.path(o))).is_none_or(|r| r == recs[o as usize]);
        if h {
            let rank = b.node_mut(n).alloc;
            tasks.push(Task { id: n, top: u32::MAX, rank, rec: 0, path: walk::nt_path(&old.path(o)) });
            b.node_mut(n).flags &= !DENIED;
        }
        for &k in old.kids(o) {
            let x = old.get(k);
            if x.is_gone() {
                continue;
            }
            let walked = x.is_dir() && x.flags & (LINK | CLOUD) == 0;
            let name = old.name(k);
            if h && !walked {
                files.entry(n).or_default().insert(name.into(), (x.size, x.alloc, x.mtime, x.flags, x.rec));
                continue;
            }
            // ranga folderu czeka w `alloc` na rozdział twardych linków, jak w pełnym skanie
            let (size, alloc) =
                if x.is_dir() { (0, rank(b.node_mut(n).alloc, name_hash(name))) } else { (x.size, x.alloc) };
            let i = b.push(n, name, size, alloc, x.mtime, x.flags);
            b.node_mut(i).rec = x.rec;
            map[k as usize] = i;
            if x.is_dir() {
                st.push((k, i))
            }
            // foldery dopisane przez szybki skan nie istnieją na dysku
            if h && !(o == ROOT && matches!(name, "$NTFS" | "$Orphans")) {
                known.entry(n).or_default().insert(name.into(), (i, recs[k as usize]));
            }
        }
    }
    px_core::lap(&mut lap, "usn: kopia drzewa");
    let dirs = old.dirs.iter().filter(|d| map[d.1 as usize] != u32::MAX).map(|d| (d.0, map[d.1 as usize])).collect();
    let hot_paths: HashSet<String> = dirty.iter().map(|&i| old.path(i)).collect();
    let denied = old.denied.iter().filter(|x| !hot_paths.contains(*x)).cloned().collect();
    let hdd = d.spinning == Some(true) || d.bus == "USB";
    let mut s = Shared { b, stack: tasks, known, files, dirs, denied, ..Default::default() };
    s = walk::run(s, if hdd { 4 } else { 16 }, if d.fs == "NTFS" { d.cluster as u64 } else { 0 }, p)?;
    px_core::lap(&mut lap, "usn: czytanie zmienionych");
    walk::tree(s, &old.root, p)
}

#[cfg(test)]
mod tests;
