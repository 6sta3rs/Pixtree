//! Spis zawartości elementu, porównanie dwóch spisów i rozmiar.
use super::{bad, calm, wait, Fail, Res};
use crate::{path::*, sys, Exec};
use px_core::tr;
use std::collections::HashMap;
use std::fs::{self, Metadata};
use std::io;
use std::os::windows::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicUsize, Ordering::Relaxed},
    Mutex,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum K {
    Dir,
    File,
    /// true: dowiązanie do folderu
    Link(bool),
}
#[derive(Clone)]
pub struct Ent {
    pub rel: PathBuf,
    pub kind: K,
    pub size: u64,
    pub(super) mtime: u64,
    pub(super) meta: Metadata,
    pub(super) link: Vec<u8>,
    /// strumienie, których nie przeniesie zwykłe kopiowanie
    pub(super) ads: Vec<sys::Stream>,
}
impl Ent {
    pub(super) fn label(&self) -> String {
        let s = self.rel.to_string_lossy();
        if s.is_empty() {
            tr!("(cały element)", "(the whole item)").into()
        } else {
            s.into()
        }
    }
    pub(super) fn at(&self, root: &Path) -> PathBuf {
        if self.rel.as_os_str().is_empty() {
            root.into()
        } else {
            root.join(&self.rel)
        }
    }
}
pub(super) const SYMLINK: [u8; 4] = [0x0c, 0, 0, 0xa0];

/// Spis zawartości bez wchodzenia w dowiązania; rodzic zawsze przed dzieckiem, kolejność stała.
pub fn list(root: &Path, p: &Exec) -> Res<Vec<Ent>> {
    let (mut out, mut st) = (vec![], vec![PathBuf::new()]);
    while let Some(rel) = st.pop() {
        wait(p)?;
        let at = if rel.as_os_str().is_empty() { root.to_path_buf() } else { root.join(&rel) };
        let fail = |e| bad(e, &at);
        let meta = fs::symlink_metadata(&at).map_err(fail)?;
        let (t, mut kind, mut size, mut mtime, mut link) = (meta.file_type(), K::File, 0, 0, vec![]);
        if t.is_symlink() {
            kind = K::Link(t.is_symlink_dir());
            link = sys::reparse(&at).map_err(fail)?;
            // symlink odtwarzamy przez API (działa bez administratora), więc porównujemy sam cel
            if link.starts_with(&SYMLINK) {
                link = [&SYMLINK, fs::read_link(&at).map_err(fail)?.as_os_str().as_encoded_bytes()].concat()
            }
        } else if t.is_dir() {
            kind = K::Dir;
            let mut k = fs::read_dir(&at)
                .and_then(|d| d.map(|x| x.map(|x| x.file_name())).collect::<io::Result<Vec<_>>>())
                .map_err(fail)?;
            k.sort_unstable_by(|a, b| b.cmp(a));
            st.extend(k.iter().map(|n| rel.join(n)));
        } else {
            (size, mtime) = (meta.len(), meta.last_write_time());
        }
        out.push(Ent { rel, kind, size, mtime, meta, link, ads: vec![] });
    }
    Ok(out)
}
fn same(x: &Ent, y: &Ent, time: bool) -> bool {
    x.rel == y.rel && x.kind == y.kind && x.size == y.size && x.link == y.link && (!time || x.mtime == y.mtime)
}
/// Elementy `a`, których nie ma w `b` albo które są tam inne.
pub(super) fn only(a: &[Ent], b: &[Ent]) -> Vec<Ent> {
    let b: HashMap<&Path, &Ent> = b.iter().map(|e| (e.rel.as_path(), e)).collect();
    a.iter().filter(|x| !b.get(x.rel.as_path()).is_some_and(|y| same(x, y, true))).cloned().collect()
}
/// Pierwsza różnica między spisami; `time` porównuje też czas zmiany plików.
pub(super) fn diff(a: &[Ent], b: &[Ent], time: bool) -> Option<String> {
    let i =
        a.iter().zip(b).position(|(x, y)| !same(x, y, time)).or((a.len() != b.len()).then_some(a.len().min(b.len())))?;
    a.get(i).or(b.get(i)).map(|x| x.label())
}
pub(super) fn sums(l: &[Ent]) -> (u64, u64) {
    (l.iter().map(|e| e.size).sum(), l.iter().filter(|e| e.kind == K::File).count() as u64)
}
/// (bajty, pliki) bez wchodzenia w dowiązania; niedostępne miejsca pomija.
pub fn measure(path: &str) -> (u64, u64) {
    let (mut b, mut n, mut st) = (0, 0, vec![]);
    match fs::symlink_metadata(vp(path)) {
        Ok(m) if m.is_dir() => st.push(vp(path)),
        Ok(m) if m.is_file() => return (m.len(), 1),
        _ => {}
    }
    while let Some(d) = st.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                st.push(e.path())
            } else if m.is_file() {
                b += m.len();
                n += 1
            }
        }
    }
    (b, n)
}
/// `f` dla każdego elementu na `n` wątkach, z których jednym jest wołający. Pierwszy błąd zatrzymuje resztę.
pub(super) fn each<T: Sync>(n: usize, v: &[T], f: impl Fn(&T) -> Res<()> + Sync) -> Res<()> {
    let (next, err) = (AtomicUsize::new(0), Mutex::new(None::<Fail>));
    let work = || {
        while let Some(x) = v.get(next.fetch_add(1, Relaxed)) {
            if let Err(e) = calm(|| f(x)) {
                next.store(v.len(), Relaxed);
                err.lock().unwrap().get_or_insert(e);
            }
        }
    };
    std::thread::scope(|s| {
        for _ in 1..n.min(v.len()) {
            s.spawn(work);
        }
        work()
    });
    err.into_inner().unwrap().map_or(Ok(()), Err)
}
