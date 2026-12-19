//! Odświeżenie skanu z dziennika zmian NTFS (USN): czytamy tylko foldery, w których coś się zmieniło.
//! Działa bez administratora. `None` = trzeba zrobić pełny skan (brak dziennika, dziennik się przewinął, za dużo zmian).
use crate::{
    stopped, sys, u16_at, u32_at, u64_at,
    walk::{self, Files, Shared, Task},
    Progress,
};
use px_core::{Builder, Id, Tree, CLOUD, DENIED, LINK, ROOT};
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::Ordering::Relaxed,
};

/// Powyżej tylu folderów pełny skan jest równie szybki.
const MAX: usize = 60_000;
/// rozmiar, strumienie, utworzenie, usunięcie, zmiana nazwy, twardy link, kompresja, reparse point
const REASONS: u32 = 0x2 | 0x4 | 0x10 | 0x20 | 0x40 | 0x100 | 0x200 | 0x1000 | 0x2000 | 0x1_0000 | 0x2_0000 | 0x10_0000;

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

/// Rekordy folderów, w których coś się zmieniło od `from`.
fn changed(h: &sys::Handle, id: u64, from: i64) -> Option<HashSet<u32>> {
    let (mut out, mut at, mut b) = (HashSet::new(), from, vec![0u8; 1 << 20]);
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
            o += len;
        }
        if n <= 8 || next <= at {
            return Some(out);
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
    let h = open(&old.root)?;
    let (id, first, next) = query(&h)?;
    if id != old.journal.0 || old.journal.1 < first {
        return None;
    }
    let mut dirty: Vec<Id> = changed(&h, id, old.journal.1)?
        .into_iter()
        .filter_map(|r| Some(old.dirs[old.dirs.binary_search_by_key(&r, |d| d.0).ok()?].1))
        .filter(|&i| old.alive(i))
        .collect();
    px_core::lap(&mut lap, "usn: dziennik");
    if dirty.len() > MAX {
        return None;
    }
    dirty.sort_unstable();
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
    crate::finish(&mut t, p, t0, Some((id, next)));
    t.fast = old.fast;
    Some(Ok(t))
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
            let path = old.path(o);
            let path = match path.strip_prefix("\\\\") {
                Some(r) => format!("\\??\\UNC\\{r}"),
                None => format!("\\??\\{path}"),
            };
            tasks.push(Task { id: n, top: u32::MAX, rank: 0, rec: 0, path: path.encode_utf16().collect() });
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
                files.entry(n).or_default().insert(name.into(), (x.size, x.alloc, x.mtime, x.flags));
                continue;
            }
            let i = b.push(
                n,
                name,
                if x.is_dir() { 0 } else { x.size },
                if x.is_dir() { 0 } else { x.alloc },
                x.mtime,
                x.flags,
            );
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
    if p.cancel.load(Relaxed) {
        return Err(stopped());
    }
    let gone: Vec<Id> = s.known.values().flat_map(|m| m.values().map(|x| x.0)).collect();
    let mut t = walk::tree(s, &old.root, p);
    if !gone.is_empty() {
        for i in gone {
            t.remove(i)
        }
        // przeniesiony folder ma już nowy wpis, stary wskazywałby na usunięte miejsce
        let mut d = std::mem::take(&mut t.dirs);
        d.retain(|d| t.alive(d.1));
        t.dirs = d;
    }
    Ok(t)
}

#[cfg(test)]
mod t {
    use super::*;
    use crate::{scan, Mode};
    use std::fs;
    fn list(t: &Tree) -> Vec<(String, u64, u64)> {
        let mut v = vec![];
        t.walk(ROOT, &mut |i, n| {
            v.push((t.path(i), n.size, n.alloc));
            true
        });
        v.sort();
        v
    }
    #[test]
    fn refresh_equals_full_scan() {
        let dir = std::env::temp_dir().join(format!("pixtree-usn-{}", std::process::id()));
        for i in 0..5 {
            fs::create_dir_all(dir.join(format!("a{i}/b"))).unwrap();
            fs::write(dir.join(format!("a{i}/b/plik")), vec![1; 9000]).unwrap()
        }
        fs::hard_link(dir.join("a1/b/plik"), dir.join("a1/b/link")).unwrap();
        let root = dir.to_str().unwrap();
        let t = scan(root, Mode::Normal, &Progress::default()).unwrap();
        if t.journal.0 == 0 {
            fs::remove_dir_all(&dir).unwrap();
            return eprintln!("brak dziennika na tym dysku");
        }
        let same = update(&t, &Progress::default()).unwrap().unwrap();
        assert_eq!(list(&same), list(&t));
        fs::write(dir.join("a0/nowy ą.bin"), vec![1; 50_000]).unwrap();
        fs::write(dir.join("a1/b/obok"), vec![1; 7000]).unwrap(); // folder z twardym linkiem czytany od nowa
        fs::remove_file(dir.join("a2/b/plik")).unwrap();
        fs::rename(dir.join("a3/b"), dir.join("a4/przeniesiony")).unwrap();
        fs::create_dir_all(dir.join("nowy/gleboko")).unwrap();
        fs::write(dir.join("nowy/gleboko/x"), vec![1; 20_000]).unwrap();
        fs::remove_dir_all(dir.join("a2")).unwrap();
        let u = update(&same, &Progress::default()).unwrap().unwrap();
        let full = scan(root, Mode::Normal, &Progress::default()).unwrap();
        assert_eq!(list(&u), list(&full));
        assert!(
            u.find(&format!("{root}\\a4\\przeniesiony\\plik")).is_some() && u.find(&format!("{root}\\a2")).is_none()
        );
        // drugie odświeżenie na odświeżonym drzewie
        fs::write(dir.join("a4/przeniesiony/jeszcze"), vec![1; 30_000]).unwrap();
        let w = update(&u, &Progress::default()).unwrap().unwrap();
        assert_eq!(list(&w), list(&scan(root, Mode::Normal, &Progress::default()).unwrap()));
        // ta sama nazwa, inny folder: zamiana dwóch folderów miejscami i nowy w miejscu starego
        fs::rename(dir.join("a0"), dir.join("t")).unwrap();
        fs::rename(dir.join("a1"), dir.join("a0")).unwrap();
        fs::rename(dir.join("t"), dir.join("a1")).unwrap();
        fs::write(dir.join("nowy/tuz przed"), vec![1; 15_000]).unwrap();
        fs::rename(dir.join("nowy"), dir.join("nowy_old")).unwrap();
        fs::create_dir_all(dir.join("nowy/gleboko")).unwrap();
        fs::write(dir.join("nowy/duzy"), vec![1; 90_000]).unwrap();
        fs::write(dir.join("nowy/gleboko/x"), vec![1; 70_000]).unwrap();
        let w = update(&w, &Progress::default()).unwrap().unwrap();
        assert_eq!(list(&w), list(&scan(root, Mode::Normal, &Progress::default()).unwrap()));
        // zmiana w głębi przeniesionego folderu
        fs::write(dir.join("nowy_old/gleboko/y"), vec![1; 40_000]).unwrap();
        let w = update(&w, &Progress::default()).unwrap().unwrap();
        assert_eq!(list(&w), list(&scan(root, Mode::Normal, &Progress::default()).unwrap()));
        // folder dopisany po wykonaniu planu nie ma numeru rekordu: po zmianie obok jest czytany od nowa
        let g = w.graft(&[], &[(format!("{root}\\przybysz"), &w, w.find(&format!("{root}\\a1")).unwrap())]);
        fs::create_dir_all(dir.join("przybysz/b")).unwrap();
        fs::write(dir.join("przybysz/b/inne"), vec![1; 12_000]).unwrap();
        let w = update(&g, &Progress::default()).unwrap().unwrap();
        assert_eq!(list(&w), list(&scan(root, Mode::Normal, &Progress::default()).unwrap()));
        fs::remove_dir_all(&dir).unwrap();
    }
}
