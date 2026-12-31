//! Kopiowanie i porównywanie zawartości.
use super::{
    bad,
    files::again,
    hook,
    list::{Ent, K, SYMLINK},
    slot, wait, Fail, Res,
};
use crate::{path::*, plan::exists, sys, Exec, Why};
use px_core::trf;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::{symlink_dir, symlink_file, MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;

pub(super) fn copy_all(l: &[Ent], src: &Path, part: &Path, keep: bool, p: &Exec) -> Res<()> {
    for e in l {
        wait(p)?;
        let (a, b) = (e.at(src), e.at(part));
        match e.kind {
            K::Dir => fs::create_dir(&b).map_err(|x| bad(x, &b))?,
            K::File => {
                let _one = slot();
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
pub(super) fn same_bytes(a: &Path, b: &Path, size: u64, p: &Exec) -> Res<bool> {
    const N: usize = 1 << 20;
    let _one = slot();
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
        p.checked.fetch_add(n as u64, Relaxed);
    }
    Ok(true)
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
