//! Kopiowanie i porównywanie zawartości.
use super::{
    bad,
    files::{again, del_one},
    hook,
    list::{each, Ent, K, SYMLINK},
    slot, wait, Fail, Res,
};
use crate::{path::*, plan::exists, sys, Exec, Why};
use blake3::{Hash, Hasher};
use px_core::trf;
use std::cell::Cell;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::{symlink_dir, symlink_file, MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;

/// Jak kopiować: `check` porównuje każdy plik zaraz po zapisie, gdy oryginał jest jeszcze w pamięci systemu.
pub(super) struct How {
    pub keep: bool,
    /// oryginał zniknie, teraz albo później w tym samym planie, więc kopia nie może zostać tylko w pamięci podręcznej
    pub safe: bool,
    pub check: bool,
    pub workers: usize,
    /// zapis bez opróżniania pamięci dysku przy każdym pliku; sprawdzone tylko dla NTFS
    pub ntfs: bool,
}
/// Od tego rozmiaru oryginał mógł już wypaść z pamięci systemu, więc zamiast czytać go drugi raz z dysku,
/// liczymy skrót w trakcie kopiowania. W testach próg jest niski, żeby działały obie drogi.
const BIG: u64 = if cfg!(test) { 1 << 20 } else { 128 << 20 };
/// Od tego rozmiaru pliki idą po jednym: naraz przeszkadzają sobie na dysku (7 × 32 MB na USB: 5,7 s zamiast 4,6 s),
/// a na antywirusa czeka się przy nich krótko w porównaniu z zapisem.
const ALONE: u64 = 16 << 20;
/// Ile jeden plik dodał już do `done` i `checked`.
pub(super) type Counted = (Cell<u64>, Cell<u64>);

/// Kopiuje wpisy z `l`. Foldery najpierw i po kolei, reszta na kilku wątkach.
pub(super) fn copy_all(l: &[Ent], src: &Path, part: &Path, how: &How, p: &Exec) -> Res<()> {
    let (dirs, rest): (Vec<&Ent>, Vec<&Ent>) = l.iter().partition(|e| e.kind == K::Dir);
    for e in dirs {
        wait(p)?;
        let b = e.at(part);
        fs::create_dir(&b).map_err(|x| bad(x, &b))?
    }
    let one = |e: &&Ent| {
        let (a, b, n) = (e.at(src), e.at(part), Counted::default());
        match copy_one(e, &a, &b, how, &n, p) {
            // Plik zmienił się albo zniknął w trakcie: skopiuje go następna runda. Tej kopii nie może zostawić ani liczyć.
            Err(Fail::Msg(..)) if moved_on(e, &a) && gone(&b) => {
                p.done.fetch_sub(n.0.get(), Relaxed);
                p.checked.fetch_sub(n.1.get(), Relaxed);
                Ok(())
            }
            r => r,
        }
    };
    let (big, small): (Vec<&Ent>, Vec<&Ent>) = rest.into_iter().partition(|e| e.size >= ALONE);
    each(how.workers, &small, one)?;
    each(1, &big, one)
}
/// Czy plik oryginału jest już inny niż w spisie albo zniknął.
fn moved_on(e: &Ent, a: &Path) -> bool {
    match fs::symlink_metadata(a) {
        Ok(m) => e.kind == K::File && (m.len(), m.last_write_time()) != (e.size, e.mtime),
        Err(x) => matches!(x.raw_os_error(), Some(2 | 3)),
    }
}
fn gone(b: &Path) -> bool {
    let _ = again(8, || del_one(b, K::File));
    fs::symlink_metadata(b).is_err()
}
pub(super) fn flush(b: &Path, full: bool) -> Res<()> {
    if full {
        hook("pełny zapis")
    }
    again(8, || sys::flush(b, full)).map_err(|x| bad(x, b))
}
/// Cechy folderów, na końcu: dopisywanie plików zmienia ich daty.
pub(super) fn finish_dirs(l: &[Ent], src: &Path, part: &Path) -> Res<()> {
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
fn copy_one(e: &Ent, a: &Path, b: &Path, how: &How, n: &Counted, p: &Exec) -> Res<()> {
    wait(p)?;
    match e.kind {
        K::Dir => {}
        K::File => {
            let _one = slot(p)?;
            *p.current.lock().unwrap() = show(a);
            let mut sum = (how.check && e.size >= BIG)
                .then(|| fs::File::open(a).map(|f| (f, Hasher::new(), vec![0; N])))
                .transpose()
                .map_err(|x| bad(x, a))?;
            // najwyżej tyle, ile zmierzono: strumienie i to, co ktoś właśnie dopisał, nie przesuwają postępu za koniec
            let count = |k: u64| {
                let k = k.min(e.size - n.0.get());
                n.0.set(n.0.get() + k);
                p.done.fetch_add(k, Relaxed);
            };
            let r = sys::copy_file(a, b, &mut |k| {
                count(k);
                if let Some((f, h, buf)) = &mut sum {
                    // system właśnie wczytał ten kawałek, więc idzie z pamięci; błąd odczytu wyjdzie jako różnica
                    let mut k = k as usize;
                    while k > 0 {
                        let m = k.min(N);
                        if f.read_exact(&mut buf[..m]).is_err() {
                            break;
                        }
                        h.update(&buf[..m]);
                        k -= m
                    }
                }
                hook("bajty");
                wait(p).is_ok()
            });
            if p.stop.load(Relaxed) {
                return Err(Fail::Stopped);
            }
            r.map_err(|x| bad(x, a))?;
            count(e.size);
            sys::set_times(b, &e.meta).map_err(|x| bad(x, b))?;
            if how.safe {
                flush(b, !how.ntfs)?
            }
            hook("zapisany");
            let same = match &sum {
                _ if !how.check => true,
                Some((_, h, _)) => h.finalize() == on_disk(b, e.size, n, p)?,
                _ => same_bytes(a, b, e.size, n, p)?,
            };
            if !same {
                let text = trf!(
                    "zawartość kopii różni się od oryginału: {}",
                    "the content of the copy differs from the original: {}",
                    show(a)
                );
                return Err(Fail::Msg(Why::Differs, text));
            }
            p.files.fetch_add(1, Relaxed);
        }
        K::Link(dir) => {
            if e.link.starts_with(&SYMLINK) {
                let to = fs::read_link(a).map_err(|x| bad(x, a))?;
                if dir { symlink_dir(to, b) } else { symlink_file(to, b) }.map_err(|x| bad(x, b))?;
            } else {
                if dir { fs::create_dir(b) } else { fs::File::create_new(b).map(drop) }.map_err(|x| bad(x, b))?;
                sys::set_reparse(b, &e.link).map_err(|x| bad(x, b))?;
            }
            let _ = sys::set_times(b, &e.meta);
        }
    }
    hook("plik");
    Ok(())
}
const N: usize = 1 << 20;
/// Czyta plik z pominięciem pamięci podręcznej, czyli naprawdę z dysku. `f` zwraca false, by przerwać.
pub(super) fn from_disk(
    b: &Path,
    size: u64,
    c: &Counted,
    p: &Exec,
    f: &mut dyn FnMut(&[u8]) -> Res<bool>,
) -> Res<bool> {
    let plain = || OpenOptions::new().read(true).open(b);
    let mut fb =
        OpenOptions::new().read(true).custom_flags(0x2000_0000).open(b).or_else(|_| plain()).map_err(|x| bad(x, b))?;
    // wielokrotność sektora, a dla małego pliku mały bufor: zerowanie całego trwa dłużej niż odczyt
    let n = size.next_multiple_of(4096).clamp(4096, N as u64) as usize;
    let mut y = vec![0u8; n + 4096];
    let o = y.as_ptr().align_offset(4096);
    let y = &mut y[o..o + n];
    let mut at = 0u64;
    while at < size {
        wait(p)?;
        let got = match fb.read(y) {
            Err(e) if at == 0 && e.raw_os_error() == Some(87) => {
                fb = plain().map_err(|x| bad(x, b))?;
                fb.read(y)
            }
            r => r,
        }
        .map_err(|x| bad(x, b))?;
        if (got as u64) < (n as u64).min(size - at) || !f(&y[..got])? {
            return Ok(false);
        }
        let k = (got as u64).min(size - at);
        c.1.set(c.1.get() + k);
        p.checked.fetch_add(k, Relaxed);
        at += got as u64;
    }
    Ok(true)
}
fn on_disk(b: &Path, size: u64, n: &Counted, p: &Exec) -> Res<Hash> {
    let mut h = Hasher::new();
    from_disk(b, size, n, p, &mut |y| {
        h.update(y);
        Ok(true)
    })?;
    Ok(h.finalize())
}
/// Porównanie bajt po bajcie. Oryginał jest jeszcze w pamięci systemu, kopia idzie z dysku.
fn same_bytes(a: &Path, b: &Path, size: u64, n: &Counted, p: &Exec) -> Res<bool> {
    let mut fa = OpenOptions::new().read(true).custom_flags(0x0800_0000).open(a).map_err(|x| bad(x, a))?;
    let mut x = vec![0u8; size.next_multiple_of(4096).clamp(4096, N as u64) as usize];
    from_disk(b, size, n, p, &mut |y| match fa.read_exact(&mut x[..y.len()]) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        r => r.map(|_| x[..y.len()] == *y).map_err(|x| bad(x, a)),
    })
}

/// Tworzy brakujące foldery nad celem i zapisuje je w `made`, żeby na końcu planu puste dało się sprzątnąć.
pub(super) fn parents(dst: &str, p: &Exec) -> Res<()> {
    let (mut need, mut up) = (vec![], parent(dst));
    while let Some(q) = up {
        if exists(q) {
            if !vp(q).is_dir() {
                return Err(Fail::Msg(
                    Why::UnderFile,
                    trf!("{q} jest plikiem, a nie folderem", "{q} is a file, not a folder"),
                ));
            }
            break;
        }
        need.push(vp(q));
        up = parent(q)
    }
    for d in need.into_iter().rev() {
        match fs::create_dir(&d) {
            Ok(()) => p.made.lock().unwrap().push(d),
            // zdążyła go utworzyć operacja z drugiego toru
            Err(e) if e.raw_os_error() == Some(183) && d.is_dir() => {}
            Err(e) => return Err(bad(e, &d)),
        }
    }
    Ok(())
}
/// Usuwa te z utworzonych folderów, które zostały puste.
pub(crate) fn drop_dirs(p: &Exec) {
    let mut made = std::mem::take(&mut *p.made.lock().unwrap());
    made.sort_by_key(|d| std::cmp::Reverse(d.as_os_str().len())); // tory dopisują na przemian, a wnętrze musi zniknąć pierwsze
    for d in made {
        let _ = fs::remove_dir(d);
    }
}
