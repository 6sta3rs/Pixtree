//! Wykonanie. Zasada: oryginał znika dopiero, gdy sprawdzona kopia stoi pod docelową nazwą.
use crate::{
    hist::{Book, BUSY},
    path::*,
    plan::{exists, graph, standing, vol_of},
    sys, Exec, Kind, Level, Op, Opts, Plan, Removed, Report, Status, Undo,
};
use px_core::{fmt_size, inside, norm};
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::{symlink_dir, symlink_file, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{atomic::Ordering::Relaxed, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq)]
pub enum Fail {
    Stopped,
    Msg(String),
}
impl From<String> for Fail {
    fn from(s: String) -> Self {
        Fail::Msg(s)
    }
}
type Res<T> = Result<T, Fail>;

#[cfg(test)]
thread_local! {
    pub static HOOK: std::cell::RefCell<Option<Box<dyn FnMut(&str)>>> = const { std::cell::RefCell::new(None) };
    /// udaje, że dysk docelowy to FAT
    pub static FAT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
#[cfg(test)]
pub fn hook(s: &str) {
    HOOK.with(|h| {
        if let Some(f) = h.borrow_mut().as_mut() {
            f(s)
        }
    })
}
#[cfg(not(test))]
pub fn hook(_: &str) {}
/// Przeczekuje pauzę; błąd, gdy kazano przerwać.
fn wait(p: &Exec) -> Res<()> {
    while p.pause.load(Relaxed) && !p.stop.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(50))
    }
    if p.stop.load(Relaxed) {
        Err(Fail::Stopped)
    } else {
        Ok(())
    }
}

/// Błąd systemu prostymi słowami, z nazwą pliku i programem, który go trzyma.
pub fn why(e: &io::Error, path: &str) -> String {
    let p = path.strip_prefix(r"\\?\").unwrap_or(path);
    match e.raw_os_error().unwrap_or(0) {
        2 | 3 => format!("nie znaleziono: {p}"),
        5 => format!("brak uprawnień do: {p}"),
        19 => format!("dysk jest zabezpieczony przed zapisem: {p}"),
        32 | 33 | 1224 => {
            let w = sys::who_locks(&[vp(p)]);
            if w.is_empty() {
                format!("używa tego inny program: {p}")
            } else {
                format!("plik {p} jest używany przez: {}", w.join(", "))
            }
        }
        39 | 112 => format!("zabrakło miejsca na dysku przy: {p}"),
        80 | 183 => format!("już istnieje: {p}"),
        206 | 111 => format!("ścieżka jest za długa: {p}"),
        223 => format!("plik jest za duży dla tego dysku: {p}"),
        1314 => format!("utworzenie dowiązania wymaga trybu programisty w Windows: {p}"),
        21 | 23 | 55 | 433 | 1006 | 1117 | 1167 => format!("dysk przestał odpowiadać lub został odłączony: {p}"),
        225 | 226 => format!("antywirus zablokował plik: {p}"),
        _ => format!("{p}: {e}"),
    }
}
fn bad(e: io::Error, p: &Path) -> Fail {
    Fail::Msg(why(&e, &p.to_string_lossy()))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum K {
    Dir,
    File,
    /// true: dowiązanie do folderu
    Link(bool),
}
pub struct Ent {
    pub rel: PathBuf,
    pub kind: K,
    pub size: u64,
    mtime: u64,
    meta: Metadata,
    link: Vec<u8>,
    /// strumienie, których nie przeniesie zwykłe kopiowanie
    ads: Vec<(OsString, u64)>,
}
impl Ent {
    fn at(&self, root: &Path) -> PathBuf {
        if self.rel.as_os_str().is_empty() {
            root.into()
        } else {
            root.join(&self.rel)
        }
    }
}
const SYMLINK: [u8; 4] = [0x0c, 0, 0, 0xa0];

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
/// Pierwsza różnica między spisami; `time` porównuje też czas zmiany plików.
fn diff(a: &[Ent], b: &[Ent], time: bool) -> Option<String> {
    let same = |x: &Ent, y: &Ent| {
        x.rel == y.rel && x.kind == y.kind && x.size == y.size && x.link == y.link && (!time || x.mtime == y.mtime)
    };
    let i = a.iter().zip(b).position(|(x, y)| !same(x, y)).or((a.len() != b.len()).then_some(a.len().min(b.len())))?;
    let s = a.get(i).or(b.get(i)).map(|x| x.rel.to_string_lossy().into_owned()).unwrap_or_default();
    Some(if s.is_empty() { "(cały element)".into() } else { s })
}
fn sums(l: &[Ent]) -> (u64, u64) {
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

/// Krótkie ponawianie (antywirus i indeksowanie chwilowo trzymają świeże pliki).
fn mv(a: &Path, b: &Path, tries: u32) -> io::Result<()> {
    again(tries, || sys::rename(a, b))
}
fn again(tries: u32, f: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let mut n = 0;
    loop {
        let r = f();
        n += 1;
        match &r {
            Err(e) if n < tries && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                std::thread::sleep(Duration::from_millis(150))
            }
            _ => return r,
        }
    }
}
/// Powód nieudanej zmiany nazwy; dla folderu szuka programu, który trzyma coś w środku.
fn held(e: io::Error, src: &Path) -> Fail {
    if !matches!(e.raw_os_error(), Some(5 | 32 | 33)) {
        return bad(e, src);
    }
    let l = list(src, &Exec::default()).unwrap_or_default();
    let files: Vec<PathBuf> = l.iter().filter(|x| x.kind == K::File).map(|x| x.at(src)).collect();
    let w = files.chunks(500).take(40).map(sys::who_locks).find(|w| !w.is_empty()).unwrap_or_default();
    let p = show(src);
    Fail::Msg(if w.is_empty() {
        format!("{p} jest używany przez jakiś program (np. terminal lub edytor) albo brakuje uprawnień")
    } else {
        format!("{p} jest używany przez: {}", w.join(", "))
    })
}
fn free_name(base: &str, ext: &str) -> PathBuf {
    (1..)
        .map(|i| format!("{base}.{ext}{}", if i == 1 { String::new() } else { i.to_string() }))
        .find(|p| !exists(p))
        .map(|p| vp(&p))
        .unwrap()
}
fn del_one(p: &Path, k: K) -> io::Result<()> {
    let go = || if matches!(k, K::Dir | K::Link(true)) { fs::remove_dir(p) } else { fs::remove_file(p) };
    go().or_else(|e| match e.raw_os_error() {
        Some(5) => {
            if let Ok(m) = fs::symlink_metadata(p) {
                if m.file_attributes() & 1 != 0 {
                    let _ = sys::set_attrs(p, m.file_attributes() & 0x26);
                }
            }
            go()
        }
        Some(32 | 145) => {
            std::thread::sleep(Duration::from_millis(50));
            go()
        }
        _ => Err(e),
    })
}
/// Usuwa dokładnie to, co jest w spisie (nic, co pojawiło się później). Zwraca pierwszy błąd.
fn del_listed(root: &Path, l: &[Ent]) -> Option<String> {
    let mut first = None;
    for e in l.iter().rev() {
        let p = e.at(root);
        let ok = match fs::symlink_metadata(&p) {
            Ok(m) if e.kind == K::File && (m.len(), m.last_write_time()) != (e.size, e.mtime) => {
                Err(format!("plik zmienił się w ostatniej chwili: {}", show(&p)))
            }
            Ok(_) => del_one(&p, e.kind).map_err(|x| why(&x, &p.to_string_lossy())),
            Err(x) => Err(why(&x, &p.to_string_lossy())),
        };
        if let Err(x) = ok {
            first.get_or_insert(x);
        }
    }
    first
}
/// Sprząta naszą własną kopię; tekst, gdy coś zostało.
fn scrap(part: &Path) -> Option<String> {
    for _ in 0..5 {
        if fs::symlink_metadata(part).is_err() {
            return None;
        }
        del_listed(part, &list(part, &Exec::default()).unwrap_or_default());
        if fs::symlink_metadata(part).is_err() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Some(format!("Niepełna kopia została w {}, można ją usunąć", show(part)))
}
fn scrapped(f: Fail, part: &Path) -> Fail {
    match (scrap(part), f) {
        (Some(n), Fail::Msg(m)) => Fail::Msg(format!("{m}. {n}")),
        (Some(n), _) => Fail::Msg(format!("Zatrzymano. {n}")),
        (_, f) => f,
    }
}

fn copy_all(l: &[Ent], src: &Path, part: &Path, keep: bool, p: &Exec) -> Res<()> {
    for e in l {
        wait(p)?;
        let (a, b) = (e.at(src), e.at(part));
        match e.kind {
            K::Dir => fs::create_dir(&b).map_err(|x| bad(x, &b))?,
            K::File => {
                *p.current.lock().unwrap() = show(&a);
                let r = sys::copy_file(&a, &b, &mut |n| {
                    p.done.fetch_add(n, Relaxed);
                    hook("bajty");
                    wait(p).is_ok()
                });
                if p.stop.load(Relaxed) {
                    return Err(Fail::Stopped);
                }
                r.map_err(|x| bad(x, &a))?;
                // oryginał zniknie, więc kopia nie może zostać tylko w pamięci podręcznej
                if !keep {
                    again(8, || sys::flush(&b)).map_err(|x| bad(x, &b))?
                }
                sys::set_times(&b, &e.meta).map_err(|x| bad(x, &b))?;
                p.files.fetch_add(1, Relaxed);
            }
            K::Link(dir) => {
                if e.link.starts_with(&SYMLINK) {
                    let to = fs::read_link(&a).map_err(|x| bad(x, &a))?;
                    if dir { symlink_dir(to, &b) } else { symlink_file(to, &b) }.map_err(|x| bad(x, &b))?;
                } else {
                    if dir { fs::create_dir(&b) } else { fs::File::create_new(&b).map(drop) }
                        .map_err(|x| bad(x, &b))?;
                    sys::set_reparse(&b, &e.link).map_err(|x| bad(x, &b))?;
                }
                let _ = sys::set_times(&b, &e.meta);
            }
        }
        hook("plik");
    }
    // foldery na końcu: dopisywanie plików zmienia ich daty
    for e in l.iter().rev().filter(|e| e.kind == K::Dir) {
        let b = e.at(part);
        for (n, _) in &e.ads {
            sys::copy_stream(&e.at(src), &b, n).map_err(|x| bad(x, &b))?
        }
        let a = e.meta.file_attributes() & 0x2027; // tylko do odczytu, ukryty, systemowy, archiwalny, bez indeksowania
        if a != 0 {
            let _ = sys::set_attrs(&b, a);
        }
        let _ = sys::set_times(&b, &e.meta);
    }
    Ok(())
}
/// Porównanie bajt po bajcie. Kopia czytana z pominięciem pamięci podręcznej, czyli naprawdę z dysku.
fn same_bytes(a: &Path, b: &Path, size: u64, p: &Exec) -> Res<bool> {
    const N: usize = 1 << 20;
    let mut fa = OpenOptions::new().read(true).custom_flags(0x0800_0000).open(a).map_err(|x| bad(x, a))?;
    let plain = || OpenOptions::new().read(true).open(b);
    let mut fb =
        OpenOptions::new().read(true).custom_flags(0x2000_0000).open(b).or_else(|_| plain()).map_err(|x| bad(x, b))?;
    let (mut x, mut y) = (vec![0u8; N], vec![0u8; N + 4096]);
    let o = y.as_ptr().align_offset(4096);
    let y = &mut y[o..o + N];
    let mut at = 0u64;
    while at < size {
        wait(p)?;
        let n = match fb.read(y) {
            Err(e) if at == 0 && e.raw_os_error() == Some(87) => {
                fb = plain().map_err(|x| bad(x, b))?;
                fb.read(y)
            }
            r => r,
        }
        .map_err(|x| bad(x, b))?;
        if (n as u64) < (N as u64).min(size - at) {
            return Ok(false);
        }
        match fa.read_exact(&mut x[..n]) {
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
            r => r.map_err(|x| bad(x, a))?,
        }
        if x[..n] != y[..n] {
            return Ok(false);
        }
        at += n as u64;
    }
    Ok(true)
}

/// Tworzy brakujące foldery nad celem; zwraca utworzone, żeby dało się je sprzątnąć.
fn parents(dst: &str) -> Res<Vec<PathBuf>> {
    let (mut need, mut p) = (vec![], parent(dst));
    while let Some(q) = p {
        if exists(q) {
            break;
        }
        need.push(vp(q));
        p = parent(q)
    }
    let mut made = vec![];
    for d in need.into_iter().rev() {
        if let Err(e) = fs::create_dir(&d) {
            drop_dirs(&made);
            return Err(bad(e, &d));
        }
        made.push(d);
    }
    Ok(made)
}
fn drop_dirs(made: &[PathBuf]) {
    for d in made.iter().rev() {
        let _ = fs::remove_dir(d);
    }
}

pub struct Moved {
    pub bytes: u64,
    pub files: u64,
    /// skopiowano na inny dysk i usunięto oryginał
    pub cross: bool,
    /// uwaga, mimo której operacja się udała
    pub note: Option<String>,
}
/// Przenosi (albo kopiuje przy `keep`). Błąd zawsze oznacza nietknięty oryginał.
pub fn transfer(src: &str, dst: &str, hash: bool, keep: bool, p: &Exec) -> Res<Moved> {
    if !exists(src) {
        return Err(format!("nie ma już: {src}").into());
    }
    let recase = !keep && norm(src) == norm(dst) && src != dst;
    if !recase {
        if exists(dst) {
            return Err(format!("cel już istnieje: {dst}").into());
        }
        if inside(&key(dst), &key(src)) {
            return Err("cel leży w przenoszonym folderze".to_string().into());
        }
    }
    let made = parents(dst)?;
    let r = transfer_in(src, dst, hash, keep, p);
    if r.is_err() {
        drop_dirs(&made)
    }
    r
}
fn lost(at: &Path, ads: &[(OsString, u64)]) -> Fail {
    let n = ads
        .iter()
        .map(|x| x.0.to_string_lossy().trim_start_matches(':').trim_end_matches(":$DATA").to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Fail::Msg(format!(
        "dysk docelowy nie zachowa dodatkowych danych ({n}) zapisanych w: {}. Przenieś to na dysk NTFS",
        show(at)
    ))
}
fn transfer_in(src: &str, dst: &str, hash: bool, keep: bool, p: &Exec) -> Res<Moved> {
    let (s, d) = (vp(src), vp(dst));
    if !keep {
        match mv(&s, &d, 4) {
            Ok(()) => return Ok(Moved { bytes: 0, files: 1, cross: false, note: None }),
            Err(e) if e.raw_os_error() == Some(17) => {}
            Err(e) if matches!(e.raw_os_error(), Some(80 | 183)) => return Err(bad(e, &d)),
            Err(e) => return Err(held(e, &s)),
        }
    }
    *p.current.lock().unwrap() = format!("Liczenie plików: {src}");
    let mut l = list(&s, p)?;
    let up = standing(parent(dst).unwrap_or(dst));
    let (ntfs, named) = vol_of(&up).and_then(|v| sys::fs_kind(&v.root)).unwrap_or((false, true));
    #[cfg(test)]
    let (ntfs, named) = if FAT.get() { (false, false) } else { (ntfs, named) };
    for e in &mut l {
        let at = e.at(&s);
        if e.kind == K::File && e.meta.file_attributes() & 0x0044_1000 != 0 {
            return Err(format!("plik jest tylko w chmurze, najpierw pobierz go na dysk: {}", show(&at)).into());
        }
        // lepiej dowiedzieć się o blokadzie przed kopiowaniem niż po godzinie
        if !keep {
            sys::probe(&at).map_err(|x| bad(x, &at))?
        }
        // na NTFS strumienie plików kopiuje sam system, strumienie folderów zawsze my
        if e.kind == K::Dir && (named || !keep) || e.kind == K::File && !ntfs && !keep {
            e.ads = sys::streams(&at).map_err(|x| bad(x, &at))?;
            if !named && !e.ads.is_empty() {
                return Err(lost(&at, &e.ads));
            }
        }
    }
    let (bytes, files) = sums(&l);
    if let Some(free) = sys::free_space(&vp(&up)) {
        if free < bytes + l.len() as u64 * 1024 {
            return Err(format!(
                "za mało miejsca na dysku docelowym: potrzeba {}, wolne {}",
                fmt_size(bytes),
                fmt_size(free)
            )
            .into());
        }
    }
    let part = free_name(dst, "pixtree-part");

    let work = || -> Res<()> {
        copy_all(&l, &s, &part, keep, p)?;
        hook("skopiowane");
        *p.current.lock().unwrap() = format!("Sprawdzanie kopii: {dst}");
        if let Some(x) = diff(&l, &list(&part, p)?, false) {
            return Err(format!("kopia różni się od oryginału: {x}").into());
        }
        for e in l.iter().filter(|e| !e.ads.is_empty()) {
            let b = e.at(&part);
            let got = sys::streams(&b).map_err(|x| bad(x, &b))?;
            if !e.ads.iter().all(|x| got.contains(x)) {
                return Err(lost(&e.at(&s), &e.ads));
            }
        }
        if hash {
            for e in l.iter().filter(|e| e.kind == K::File) {
                let a = e.at(&s);
                *p.current.lock().unwrap() = format!("Sprawdzanie: {}", show(&a));
                if !same_bytes(&a, &e.at(&part), e.size, p)? {
                    if let Some(x) = diff(&l, &list(&s, p)?, true) {
                        return Err(format!("oryginał zmienił się w trakcie kopiowania: {x}").into());
                    }
                    return Err(format!("zawartość kopii różni się od oryginału: {}", show(&a)).into());
                }
            }
        }
        if let Some(x) = diff(&l, &list(&s, p)?, true) {
            return Err(format!("oryginał zmienił się w trakcie kopiowania: {x}").into());
        }
        hook("przed zmianą nazwy");
        mv(&part, &d, 20).map_err(|e| bad(e, &d))
    };
    work().map_err(|f| scrapped(f, &part))?;
    if keep {
        return Ok(Moved { bytes, files, cross: false, note: None });
    }

    // Kopia stoi na miejscu. Zmiana nazwy oryginału udaje się tylko, gdy nikt go nie używa, i zamyka drogę do dalszych zmian.
    hook("kopia na miejscu");
    let undo_copy = |m: String| match mv(&d, &part, 20) {
        Ok(()) => scrapped(Fail::Msg(m), &part),
        _ => Fail::Msg(format!("{m}. Druga kopia została w {dst}")),
    };
    let old = free_name(src, "pixtree-old");
    if let Err(e) = mv(&s, &old, 8) {
        let Fail::Msg(m) = held(e, &s) else { unreachable!() };
        return Err(undo_copy(m));
    }
    hook("oryginał odłożony");
    let changed = match list(&old, &Exec::default()) {
        // od tego miejsca nie przerywamy
        Ok(n) => diff(&l, &n, true).map(|x| format!("oryginał zmienił się w trakcie kopiowania: {x}")),
        Err(Fail::Msg(m)) => Some(m),
        _ => None,
    };
    if let Some(m) = changed {
        return Err(undo_copy(match mv(&old, &s, 20) {
            Ok(()) => m,
            _ => format!("{m}. Oryginał jest teraz w {}", show(&old)),
        }));
    }
    let note = del_listed(&old, &l)
        .map(|e| format!("Kopia jest kompletna, ale resztki oryginału zostały w {}: {e}", show(&old)));
    Ok(Moved { bytes, files, cross: true, note })
}

/// Spis elementu do usunięcia razem z próbą dostępu do każdego wpisu.
fn doomed(s: &Path, p: &Exec) -> Res<Vec<Ent>> {
    let l = list(s, p)?;
    for e in &l {
        let at = e.at(s);
        sys::probe(&at).map_err(|x| bad(x, &at))?
    }
    Ok(l)
}
/// Usuwa na stałe. Najpierw zmiana nazwy: jeśli coś w środku jest używane, nic nie ginie.
pub fn destroy(path: &str, p: &Exec) -> Res<(u64, u64)> {
    let s = vp(path);
    doomed(&s, p)?;
    let old = free_name(path, "pixtree-old");
    mv(&s, &old, 4).map_err(|e| held(e, &s))?;
    let l = match list(&old, &Exec::default()) {
        Ok(n) => n,
        Err(f) => {
            let _ = mv(&old, &s, 8);
            return Err(f);
        }
    };
    if let Some(e) = del_listed(&old, &l) {
        return Err(format!("usunięto tylko część, reszta jest w {}: {e}", show(&old)).into());
    }
    Ok(sums(&l))
}
/// Powód, dla którego Kosz tego nie przyjmie. Gdy brakuje miejsca, powłoka po cichu kasuje z niego najstarsze rzeczy.
pub fn refuse(room: u64, cap: u64, used: Option<u64>) -> Option<String> {
    if room >= cap {
        return Some(format!(
            "nie zmieści się w Koszu ({}, a Kosz mieści {}). Usuń na stałe, jeśli na pewno tego chcesz",
            fmt_size(room),
            fmt_size(cap)
        ));
    }
    let Some(used) = used else {
        return Some("nie mogę sprawdzić, ile miejsca zostało w Koszu. Opróżnij Kosz albo usuń na stałe, jeśli na pewno tego chcesz".into());
    };
    (used.saturating_add(room) >= cap).then(|| format!("nie zmieści się w Koszu ({}, a w Koszu zajęte jest {} z {}). Opróżnij Kosz albo usuń na stałe, jeśli na pewno tego chcesz", fmt_size(room), fmt_size(used), fmt_size(cap)))
}
/// Do Kosza; nigdy po cichu na stałe.
pub fn bin(path: &str, p: &Exec) -> Res<(u64, u64)> {
    let l = doomed(&vp(path), p)?;
    let (size, files) = sums(&l);
    // z zapasem: miejsce liczone klastrami i 2% marginesu
    let room = l.iter().map(|e| e.size.next_multiple_of(4096) + 4096).sum::<u64>() / 100 * 102;
    let v = parent(path).and_then(vol_of).ok_or(format!("nie mogę rozpoznać dysku: {path}"))?;
    let cap = sys::bin_capacity(&v)
        .ok_or(format!("dysk {} nie ma Kosza. Usuń na stałe, jeśli na pewno tego chcesz: {path}", v.root))?;
    if path.encode_utf16().count() >= 260 {
        return Err(format!("ścieżka jest za długa dla Kosza: {path}").into());
    }
    // zajętość Kosza: odczyt trwa przy pełnym Koszu, więc pamiętamy go chwilę i doliczamy własne elementy; blokada, bo paczek może być kilka naraz
    static USED: Mutex<BTreeMap<String, (Instant, u64)>> = Mutex::new(BTreeMap::new());
    let mut m = USED.lock().unwrap_or_else(|e| e.into_inner());
    let (mut at, mut used) = m
        .get(&v.id)
        .filter(|x| x.0.elapsed() < Duration::from_secs(5))
        .map_or((Instant::now(), None), |x| (x.0, Some(x.1)));
    if refuse(room, cap, used).is_some() {
        (at, used) = (Instant::now(), sys::bin_used(&v))
    }
    if let Some(w) = refuse(room, cap, used) {
        return Err(format!("{w}: {path}").into());
    }
    m.insert(v.id, (at, used.unwrap_or(0) + room));
    sys::to_bin(path).map_err(|e| match e {
        sys::BinErr::Refused => format!("Windows nie może dać tego do Kosza, nic nie usunięto: {path}"),
        sys::BinErr::Gone => format!("zniknęło, ale Windows nie potwierdził, że trafiło do Kosza: {path}"),
        sys::BinErr::Io(x) => format!("nie udało się przenieść do Kosza: {}", why(&x, path)),
    })?;
    Ok((size, files))
}

fn each(paths: &[String], who: &str, forever: bool) -> Removed {
    let _busy = BUSY.read().unwrap_or_else(|e| e.into_inner()); // nie w trakcie cofania
    let mut b = Book::new(who);
    let err = each_in(paths, &mut b, forever).err();
    // brak odpowiedzi dysku to nie to samo co brak pliku
    let gone = |p: &String| {
        clean(p).is_ok_and(|c| {
            exists(&c[..3]) && fs::symlink_metadata(vp(&c)).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        })
    };
    Removed { gone: paths.iter().map(gone).collect(), id: b.id(), err }
}
fn each_in(paths: &[String], b: &mut Book, forever: bool) -> Result<(), String> {
    let mut keys = HashSet::new();
    let mut v: Vec<String> = vec![];
    for p in paths {
        let c = clean(p)?;
        if let Some(w) = protected(&c, &[]) {
            return Err(format!("Nie można usunąć {c}: {w}"));
        }
        if !exists(&c) {
            return Err(format!("Nie ma już: {c}"));
        }
        if keys.insert(norm(&c)) {
            v.push(c)
        }
    }
    v.retain(|p| !ups(&norm(p)).any(|u| keys.contains(u)));
    let (p, mut errs) = (Exec::default(), vec![]);
    for x in &v {
        match if forever { destroy(x, &p) } else { bin(x, &p) } {
            Ok((n, _)) => b.add(
                x,
                "",
                n,
                if forever { Undo::Impossible } else { Undo::Restore(vec![x.clone()]) },
                if forever { n } else { 0 },
            ),
            Err(Fail::Msg(m)) => errs.push(m),
            Err(Fail::Stopped) => {}
        }
        errs.extend(b.tick());
    }
    errs.extend(b.flush());
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs.join("\n"))
    }
}
pub fn recycle(paths: &[String], who: &str) -> Removed {
    each(paths, who, false)
}
pub fn delete_forever(paths: &[String], who: &str) -> Removed {
    each(paths, who, true)
}

/// Najpierw kopia, potem sprawdzenie, dopiero potem usunięcie oryginału. Błąd jednej operacji nie przerywa reszty.
pub fn execute(plan: &Plan, o: Opts, p: &Exec) -> Report {
    let t0 = Instant::now();
    let (ops, n) = (&plan.ops, plan.ops.len());
    let mut rep = Report::default();
    let say = |t: String, e: bool| p.log.lock().unwrap().push((sys::clock(), t, e));
    let set = |i: usize, s: Status| p.status.lock().unwrap()[i] = s;
    *p.status.lock().unwrap() = vec![Status::Waiting; n];
    *p.current.lock().unwrap() = "Sprawdzanie planu".into();
    let _busy = BUSY.read().unwrap_or_else(|e| e.into_inner()); // czeka na koniec cofania
    for c in [&p.total, &p.done, &p.files, &p.errors] {
        c.store(0, Relaxed)
    }
    let g = graph(ops);
    let mut broken: Vec<Option<String>> = vec![None; n];
    for i in &g.issues {
        if let (Level::Error, Some(k)) = (&i.level, i.op) {
            broken[k].get_or_insert(i.text.clone());
        }
    }
    let fail = |i: usize, m: String, rep: &mut Report| {
        p.errors.fetch_add(1, Relaxed);
        say(format!("Błąd: {m}"), true);
        rep.failed.push((ops[i].src.clone(), m.clone()));
        set(i, Status::Failed(m));
    };
    let weight: Vec<(u64, u64)> = ops.iter().enumerate().map(|(i, o)| {
        if broken[i].is_some() || p.stop.load(Relaxed) { return (0, 0) }
        match o.kind {
            Kind::NewDir => (0, 0),
            Kind::Move | Kind::Rename if matches!((vol_of(&o.src), vol_of(&o.dst)), (Some(a), Some(b)) if a.id == b.id) => (0, 0),
            _ => measure(&o.src),
        }
    }).collect();
    p.total.store(weight.iter().map(|w| w.0).sum(), Relaxed);
    let (mut ok, mut went): (HashSet<usize>, Vec<(String, String)>) = Default::default();
    let mut books: Vec<Book> = (0..4).map(|_| Book::new("Ty")).collect(); // kopie i foldery, usunięte na stałe, Kosz, przeniesienia
    for (i, b) in broken.iter().enumerate() {
        if let Some(m) = b {
            fail(i, m.clone(), &mut rep)
        }
    }
    for &i in g.order.iter().filter(|&&i| broken[i].is_none()) {
        if p.pause.load(Relaxed) {
            *p.current.lock().unwrap() = "Pauza".into()
        }
        if wait(p).is_err() {
            break;
        }
        if let Some(&j) = g.hard[i].iter().find(|j| !ok.contains(j)) {
            fail(
                i,
                format!("pominięto {}, bo nie udała się wcześniejsza operacja na {}", ops[i].src, ops[j].src),
                &mut rep,
            );
            continue;
        }
        set(i, Status::Running);
        // gdzie źródło jest teraz, po już wykonanych przeniesieniach
        let src = went
            .iter()
            .fold(ops[i].src.clone(), |s, (a, b)| if inside(&s, a) { format!("{b}{}", &s[a.len()..]) } else { s });
        let Op { kind, dst, .. } = &ops[i];
        *p.current.lock().unwrap() = src.clone();
        let base = p.done.load(Relaxed);
        if *kind != Kind::Delete && weight[i] != (0, 0) {
            for b in &mut books {
                if let Some(e) = b.ahead(weight[i]) {
                    say(e, true)
                }
            }
        }
        hook("operacja");
        let guard = |path: &str| {
            protected(path, &[]).map_or(Ok(()), |w| Err(Fail::Msg(format!("miejsce chronione, {w}: {path}"))))
        };
        // (opis, bajty, pliki do doliczenia, zwolnione miejsce)
        let r: Res<(String, u64, u64, u64)> = (|| match kind {
            Kind::NewDir => {
                guard(&src)?;
                fs::create_dir_all(vp(&src)).map_err(|e| bad(e, &vp(&src)))?;
                books[0].add(&src, "+", 0, Undo::Nothing, 0);
                Ok((format!("Utworzono folder {src}"), 0, 0, 0))
            }
            Kind::Delete => {
                guard(&src)?;
                let (b, f) = if o.permanent { destroy(&src, p)? } else { bin(&src, p)? };
                if o.permanent {
                    books[1].add(&src, "", b, Undo::Impossible, b)
                } else {
                    books[2].add(&src, "", b, Undo::Restore(vec![src.clone()]), 0)
                }
                Ok((
                    format!("{} {src} ({})", if o.permanent { "Usunięto na stałe:" } else { "Do Kosza:" }, fmt_size(b)),
                    b,
                    f,
                    if o.permanent { b } else { 0 },
                ))
            }
            _ => {
                let keep = *kind == Kind::Copy;
                if !keep {
                    guard(&src)?
                }
                guard(dst)?;
                let m = transfer(&src, dst, o.hash, keep, p)?;
                let freed = if m.cross { m.bytes } else { 0 };
                if keep {
                    books[0].add(&src, dst, m.bytes, Undo::Nothing, 0)
                } else {
                    books[3].add(&src, dst, m.bytes, Undo::MoveBack(vec![(dst.clone(), src.clone())]), freed);
                    went.push((src.clone(), dst.clone()));
                }
                if let Some(t) = m.note {
                    say(t, true)
                }
                Ok((
                    format!("{}: {src} -> {dst}", if keep { "Skopiowano" } else { "Przeniesiono" }),
                    m.bytes,
                    if m.cross || keep { 0 } else { m.files },
                    freed,
                ))
            }
        })();
        let mut real = weight[i].0;
        match r {
            Ok((t, b, f, freed)) => {
                rep.done += 1;
                rep.freed += freed;
                real = b;
                ok.insert(i);
                p.files.fetch_add(f, Relaxed);
                say(t, false);
                set(i, Status::Done);
            }
            Err(Fail::Msg(m)) => fail(i, m, &mut rep),
            Err(Fail::Stopped) => {
                say(format!("Zatrzymano: {src}. Oryginał jest nietknięty"), true);
                set(i, Status::Skipped)
            }
        }
        // rozmiary mogły się zmienić od początku (np. usunięty wcześniej podfolder)
        p.total.fetch_add(real, Relaxed);
        p.total.fetch_sub(weight[i].0, Relaxed);
        p.done.store(base + real, Relaxed);
        for b in &mut books {
            if let Some(e) = b.tick() {
                say(e, true)
            }
        }
    }
    for b in &mut books {
        if let Some(e) = b.flush() {
            say(e, true)
        }
    }
    for s in p.status.lock().unwrap().iter_mut().filter(|s| **s == Status::Waiting) {
        *s = Status::Skipped
    }
    p.current.lock().unwrap().clear();
    rep.secs = t0.elapsed().as_secs_f32();
    rep
}
