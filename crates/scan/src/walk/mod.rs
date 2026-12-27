//! Zwykły skan: wiele wątków czyta foldery przez NtQueryDirectoryFile (rozmiary bez otwierania plików).
mod entries;
mod links;
#[cfg(test)]
mod tests;
mod win;
mod worker;

use crate::{stopped, sys, Progress};
use px_core::{fmt_num, trf, Builder, Id, Tree, ROOT};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{atomic::Ordering::Relaxed, Condvar, Mutex},
    time::Duration,
};
use win::show;
use windows_sys::Win32::Foundation::{NTSTATUS, STATUS_ACCESS_DENIED};
use worker::worker;

pub struct Task {
    pub id: Id,
    pub top: u32,
    pub rank: u64,
    pub rec: u32,
    pub path: Box<[u16]>,
}
/// Pliki folderu sprzed odświeżenia: nazwa -> (rozmiar, na dysku, data, znaczniki, numer rekordu)
pub type Files = HashMap<String, (u64, u64, u32, u16, u32)>;
#[derive(Default)]
pub struct Shared {
    pub b: Builder,
    pub stack: Vec<Task>,
    /// dysk talerzowy: foldery w kolejności położenia, głowica jedzie w jedną stronę
    pub sweep: Option<(BTreeMap<(u32, Id), Task>, (u32, Id))>,
    /// odświeżanie: podfoldery już znane (nie wchodzimy) i stare pliki; na końcu zostają te, których już nie ma
    pub known: HashMap<Id, HashMap<String, (Id, u32)>>,
    pub files: HashMap<Id, Files>,
    pub dirs: Vec<(u32, Id)>,
    pub busy: usize,
    pub top: Vec<(String, u64, u64)>,
    /// NTFS: rekordy plików już policzonych, żeby licznik postępu nie liczył twardych linków dwa razy
    pub seen: Vec<bool>,
    pub denied: Vec<String>,
    pub root_error: Option<NTSTATUS>,
}
impl Shared {
    pub(super) fn put(&mut self, t: Task) {
        match &mut self.sweep {
            Some((m, _)) => {
                m.insert((t.rec, t.id), t);
            }
            None => self.stack.push(t),
        }
    }
    pub(super) fn pop(&mut self) -> Option<Task> {
        let Some((m, at)) = &mut self.sweep else { return self.stack.pop() };
        let k = *m.range(*at..).next().or_else(|| m.iter().next())?.0;
        *at = k;
        m.remove(&k)
    }
}

/// Ścieżka dla NtOpenFile.
pub fn nt_path(path: &str) -> Box<[u16]> {
    match path.strip_prefix("\\\\") {
        Some(r) => format!("\\??\\UNC\\{r}"),
        None => format!("\\??\\{path}"),
    }
    .encode_utf16()
    .collect()
}
fn root_err(root: &str, e: NTSTATUS) -> String {
    match e as u32 {
        0xC000_0022 => trf!("Brak dostępu do {root}", "Access denied: {root}"),
        0xC000_0034 | 0xC000_003A | 0xC000_0056 | 0xC000_0103 => {
            trf!("Nie ma takiego folderu: {root}", "No such folder: {root}")
        }
        e => trf!("Nie można otworzyć {root} (błąd {e:08X})", "Cannot open {root} (error {e:08X})"),
    }
}
/// Błąd, gdy korzenia już nie ma. Sam brak dostępu nim nie jest: szybki skan go nie potrzebuje.
pub fn reach(root: &str) -> Result<(), String> {
    match win::open_dir(&nt_path(root)) {
        Err(e) if e != STATUS_ACCESS_DENIED => Err(root_err(root, e)),
        _ => Ok(()),
    }
}

pub fn scan(root: &str, p: &Progress) -> Result<Tree, String> {
    let d = sys::probe(&sys::volume_of(root)).unwrap_or_default();
    let cpus = std::thread::available_parallelism().map_or(4, |n| n.get());
    // zimny dysk: wątki czekają na odczyt i dwa razy więcej niż rdzeni pomaga; rozgrzany: 16, 24 i 32 wątki dają to samo (zmierzone)
    let threads = if d.spinning == Some(true) || d.bus == "USB" { 4 } else { (cpus * 2).clamp(8, 32) };
    let cap = if root.len() == 3 { (d.total.saturating_sub(d.free) / 128_000).min(4_000_000) as usize } else { 1000 };
    let task = Task { id: ROOT, top: u32::MAX, rank: 0, rec: 0, path: nt_path(root) };
    let hdd = threads == 4;
    let s = Shared {
        b: Builder::new(cap),
        stack: vec![task],
        sweep: hdd.then(Default::default),
        dirs: sys::record(root).map(|r| (r, ROOT)).into_iter().collect(),
        ..Default::default()
    };
    let mut lap = std::time::Instant::now();
    let s = run(s, threads, if d.fs == "NTFS" && !d.network { d.cluster as u64 } else { 0 }, p)?;
    px_core::lap(&mut lap, "skan: czytanie folderów");
    tree(s, root, p)
}
/// Kończy zadania z kolejki. `cluster` > 0: lokalny NTFS, rozpoznajemy twarde linki i pliki w MFT.
pub fn run(mut s: Shared, threads: usize, cluster: u64, p: &Progress) -> Result<Shared, String> {
    if s.sweep.is_some() {
        for t in std::mem::take(&mut s.stack) {
            s.put(t)
        }
    }
    let m = Mutex::new(s);
    let cv = Condvar::new();
    std::thread::scope(|sc| {
        let w: Vec<_> = (0..threads).map(|_| sc.spawn(|| worker(&m, &cv, p, cluster))).collect();
        while w.iter().any(|w| !w.is_finished()) {
            let (top, cur) = {
                let s = m.lock().unwrap();
                (s.top.clone(), s.sweep.as_ref().map_or(s.stack.last(), |x| x.0.values().next()).map(|t| show(&t.path)))
            };
            *p.top.lock().unwrap() = top;
            if let Some(c) = cur {
                *p.current.lock().unwrap() = c
            }
            for _ in 0..10 {
                if w.iter().all(|w| w.is_finished()) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10))
            }
        }
    });
    if p.cancel.load(Relaxed) {
        return Err(stopped());
    }
    Ok(m.into_inner().unwrap())
}
/// Drzewo z przeczytanych folderów. W `known` zostały już tylko foldery, których nie ma na dysku.
pub fn tree(s: Shared, root: &str, p: &Progress) -> Result<Tree, String> {
    if let Some(e) = s.root_error {
        return Err(root_err(root, e));
    }
    let Shared { mut b, mut denied, mut dirs, known, .. } = s;
    let gone: Vec<Id> = known.values().flat_map(|m| m.values().map(|x| x.0)).collect();
    *p.current.lock().unwrap() = trf!("Układam {} plików", "Sorting {} files", fmt_num(p.files.load(Relaxed)));
    links::settle(&mut b, &gone);
    for i in 0..b.len() as Id {
        let n = b.node_mut(i);
        if n.is_dir() {
            n.alloc = 0
        }
    }
    let mut t = b.finish(root);
    if !gone.is_empty() {
        for i in gone {
            t.remove(i)
        }
        // przeniesiony folder ma już nowy wpis, stary wskazywałby na usunięte miejsce
        dirs.retain(|d| t.alive(d.1));
    }
    denied.sort_unstable();
    dirs.sort_unstable();
    (t.denied, t.dirs) = (denied, dirs);
    Ok(t)
}
