//! Pakowanie. Oryginał zostaje, a archiwum dostaje swoją nazwę dopiero po odczytaniu go z dysku i porównaniu.
use super::{
    belt::belt,
    flow::frames,
    names::{keep, parts},
    place, BLOCK, EXT, LEVEL,
};
use crate::{
    path::*,
    plan::exists,
    run::{
        bad, calm,
        files::{free_name, scrapped},
        hook,
        list::{diff, list, sums, Ent, K},
        rounds::{changed, cloud},
        slot, wait, Fail, Res, FILES,
    },
    sys::fold,
    Exec, Why,
};
use blake3::{Hash, Hasher};
use px_core::{tr, trf};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;

/// Do tego rozmiaru pliki są czytane z wyprzedzeniem na wielu wątkach: przy małych czeka się głównie na ich otwarcie.
const SMALL: u64 = 1 << 20;
/// Ile małych plików najwyżej czeka w pamięci.
const AHEAD: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct Packed {
    pub path: String,
    pub before: u64,
    pub after: u64,
    pub files: u64,
    pub links: u64,
}
/// Pakuje plik albo folder do archiwum obok niego. Błąd None: zatrzymane.
pub fn pack(src: &str, p: &Exec) -> Result<Packed, Option<String>> {
    write(src, p).map_err(Fail::text)
}
fn write(src: &str, p: &Exec) -> Res<Packed> {
    let (Some(dir), false) = (parent(src), name(src).is_empty()) else {
        return Err(tr!("wskaż plik albo folder, a nie cały dysk", "choose a file or a folder, not a whole drive")
            .to_string()
            .into());
    };
    if !exists(src) {
        return Err(Fail::Msg(Why::Gone, trf!("nie ma już: {src}", "no longer there: {src}")));
    }
    *p.current.lock().unwrap() = trf!("Liczenie plików: {src}", "Counting files: {src}");
    let s = vp(src);
    let l = list(&s, p)?;
    if matches!(l[0].kind, K::Link(_)) {
        let to = fs::read_link(&s).map(|p| show(&p)).unwrap_or_default();
        return Err(trf!(
            "to jest dowiązanie, a nie folder ani plik. Spakuj to, do czego prowadzi: {to}",
            "this is a link, not a folder or a file. Compress what it points to: {to}"
        )
        .into());
    }
    fits(&l, &s, name(src), p)?;
    let (before, files) = sums(&l);
    let links = l.iter().filter(|e| matches!(e.kind, K::Link(_))).count() as u64;
    // druga połowa to odczytanie archiwum
    p.total.store(before * 2, Relaxed);
    let part = free_name(&format!("{src}{EXT}"), "pixtree-part");
    let work = || {
        let sum = archive(&l, &s, name(src), &part, p)?;
        hook("spakowane");
        *p.current.lock().unwrap() = tr!("Sprawdzanie archiwum", "Checking the archive").into();
        let after = fs::metadata(&part).map_err(|e| bad(e, &part))?.len();
        let got = frames(&part, before, p, |flow| {
            let (mut h, mut b) = (Hasher::new(), vec![0; 1 << 20]);
            loop {
                match flow.read(&mut b) {
                    Ok(0) => return Ok(h.finalize()),
                    Ok(n) => h.update(&b[..n]),
                    Err(e) => return Err(flow.why(e)),
                };
            }
        })?;
        if got != sum {
            let text =
                tr!("archiwum odczytane z dysku różni się od danych", "the archive read back differs from the data");
            return Err(Fail::Msg(Why::Differs, text.into()));
        }
        if let Some(x) = diff(&l, &list(&s, p)?, true) {
            return Err(changed(x));
        }
        Ok(Packed { path: place(&part, dir, name(src), EXT)?, before, after, files, links })
    };
    calm(work).map_err(|f| scrapped(f, &part))
}
/// Czy każdą nazwę da się potem wypakować. Lepiej nazwać taki plik teraz, niż oddać archiwum, którego nikt nie otworzy.
fn fits(l: &[Ent], s: &Path, top: &str, p: &Exec) -> Res<()> {
    let (mut seen, mut kept) = (HashSet::new(), 0);
    for e in l {
        wait(p)?;
        let at = e.at(s);
        cloud(e, &at)?;
        let n = stored(e, &at, top)?;
        let mut why = parts(&n).err();
        let same: Vec<u8> = fold(n.trim_end_matches('/')).into_iter().flat_map(u16::to_le_bytes).collect();
        if !seen.insert(blake3::hash(&same)) {
            why = Some(tr!(
                "obok jest nazwa, która różni się tylko wielkością liter",
                "a name next to it differs only in upper and lower case"
            ))
        }
        if let Some(why) = why {
            let at = show(&at);
            return Err(trf!(
                "tego nie da się zapisać w archiwum: {at} ({why})",
                "this cannot be stored: {at} ({why})"
            )
            .into());
        }
        if e.kind != K::File {
            keep(&mut kept, n.len() + e.link.len())?
        }
    }
    Ok(())
}
/// Koniec, do którego płynie tar: tnie go na ramki i liczy skrót całości.
struct Out<'a> {
    buf: Vec<u8>,
    sum: Hasher,
    put: &'a mut dyn FnMut(Vec<u8>) -> Res<()>,
    fail: Option<Fail>,
}
impl Out<'_> {
    fn cut(&mut self) -> io::Result<()> {
        let b = std::mem::replace(&mut self.buf, Vec::with_capacity(BLOCK));
        self.sum.update(&b);
        (self.put)(b).map_err(|f| {
            self.fail = Some(f);
            io::ErrorKind::BrokenPipe.into()
        })
    }
}
impl Write for Out<'_> {
    fn write(&mut self, d: &[u8]) -> io::Result<usize> {
        let n = d.len().min(BLOCK - self.buf.len());
        self.buf.extend_from_slice(&d[..n]);
        if self.buf.len() == BLOCK {
            self.cut()?
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn archive(l: &[Ent], s: &Path, top: &str, part: &Path, p: &Exec) -> Res<Hash> {
    let mut f = File::create_new(part).map_err(|e| bad(e, part))?;
    let feed = |put: &mut dyn FnMut(Vec<u8>) -> Res<()>| {
        let out = Out { buf: Vec::with_capacity(BLOCK), sum: Hasher::new(), put, fail: None };
        let mut tar = tar::Builder::new(out);
        entries(l, s, top, &mut tar, p)?;
        let out = tar.get_mut();
        let r = out.write_all(&[0; 1024]).and_then(|_| if out.buf.is_empty() { Ok(()) } else { out.cut() });
        r.map_err(|_| out.fail.take().unwrap_or(Fail::Stopped))?;
        Ok(out.sum.finalize())
    };
    let squeeze = |b: Vec<u8>| {
        let go = || {
            let mut z = zstd::bulk::Compressor::new(LEVEL)?;
            z.include_checksum(true)?;
            z.compress(&b)
        };
        let mut v = go().map_err(|e| Fail::from(e.to_string()))?;
        v.shrink_to_fit(); // w kolejce czeka kilkanaście ramek, a zapas ma każda na najgorszy wypadek
        Ok(v)
    };
    let save = |next: &mut dyn FnMut() -> Option<Res<Vec<u8>>>| {
        while let Some(b) = next() {
            let b = b?;
            let _one = slot(p)?;
            f.write_all(&b).map_err(|e| bad(e, part))?
        }
        f.sync_all().map_err(|e| bad(e, part))
    };
    belt(FILES, p, feed, squeeze, save).map(|(sum, _)| sum)
}
fn entries(l: &[Ent], s: &Path, top: &str, tar: &mut tar::Builder<Out>, p: &Exec) -> Res<()> {
    let small = |e: &Ent| e.kind == K::File && e.size <= SMALL;
    let ahead = |put: &mut dyn FnMut(usize) -> Res<()>| (0..l.len()).filter(|&i| small(&l[i])).try_for_each(|i| put(i));
    let read = |i: usize| {
        let e = &l[i];
        let at = e.at(s);
        let b = fs::read(&at).map_err(|x| bad(x, &at))?;
        if b.len() as u64 == e.size {
            Ok(b)
        } else {
            Err(changed(show(&at)))
        }
    };
    let mut buf = vec![0; 1 << 20];
    let write = |next: &mut dyn FnMut() -> Option<Res<Vec<u8>>>| {
        for e in l {
            wait(p)?;
            let at = e.at(s);
            *p.current.lock().unwrap() = show(&at);
            head(e, &at, top, tar)?;
            let out = tar.get_mut();
            let mut put = |b: &[u8]| {
                let r = out.write_all(b);
                r.map_err(|_| out.fail.take().unwrap_or(Fail::Stopped))
            };
            if small(e) {
                let b = next().unwrap_or(Err(Fail::Stopped))?;
                put(&b)?;
                p.done.fetch_add(e.size, Relaxed);
            } else if e.kind == K::File {
                let mut f = File::open(&at).map_err(|x| bad(x, &at))?;
                let mut left = e.size;
                while left > 0 {
                    let n = (buf.len() as u64).min(left) as usize;
                    let got = {
                        let _one = slot(p)?;
                        f.read(&mut buf[..n]).map_err(|x| bad(x, &at))?
                    };
                    if got == 0 {
                        return Err(changed(show(&at)));
                    }
                    put(&buf[..got])?;
                    p.done.fetch_add(got as u64, Relaxed);
                    left -= got as u64
                }
            }
            put(&[0; 512][..(e.size.next_multiple_of(512) - e.size) as usize])?;
            if e.kind == K::File {
                p.files.fetch_add(1, Relaxed);
            }
            hook("wpis")
        }
        Ok(())
    };
    belt(AHEAD, p, ahead, read, write).map(|_| ())
}
fn text(x: Option<&str>, at: &Path) -> Res<String> {
    x.map(|x| x.replace('\\', "/")).ok_or_else(|| {
        Fail::from(trf!(
            "nazwy ze znakami spoza Unicode nie da się zapisać w archiwum: {}",
            "a name with characters outside Unicode cannot be stored: {}",
            show(at)
        ))
    })
}
/// Nazwa wpisu w archiwum; folder kończy się `/`.
fn stored(e: &Ent, at: &Path, top: &str) -> Res<String> {
    let end = if e.kind == K::Dir { "/" } else { "" };
    Ok(match text(e.rel.to_str(), at)? {
        r if r.is_empty() => format!("{top}{end}"),
        r => format!("{top}/{r}{end}"),
    })
}
/// Nagłówek wpisu. Prawdziwa nazwa i dokładne czasy są w rozszerzeniu pax, bo zwykły tar mieści 100 bajtów i pełne sekundy.
fn head(e: &Ent, at: &Path, top: &str, tar: &mut tar::Builder<Out>) -> Res<()> {
    let path = stored(e, at, top)?;
    let mut h = tar::Header::new_ustar();
    let (kind, mode) = match e.kind {
        K::Dir => (tar::EntryType::Directory, 0o755),
        K::File => (tar::EntryType::Regular, 0o644),
        K::Link(_) => (tar::EntryType::Symlink, 0o777),
    };
    h.set_entry_type(kind);
    h.set_mode(mode);
    h.set_size(e.size);
    if h.set_path(&path).is_err() {
        h.set_path("file").map_err(|x| bad(x, at))?
    }
    let mut pax = vec![("path", path)];
    if let K::Link(_) = e.kind {
        let to = fs::read_link(at).map_err(|x| bad(x, at))?;
        pax.push(("linkpath", text(to.to_str(), at)?))
    }
    // czas w setkach nanosekund od 1601; starszych niż 1970 tar nie zapisze pewnie, więc wtedy go nie ma
    for (k, t) in [("mtime", e.meta.last_write_time()), ("LIBARCHIVE.creationtime", e.meta.creation_time())] {
        if let Some(t) = t.checked_sub(EPOCH) {
            pax.push((k, format!("{}.{:07}", t / 10_000_000, t % 10_000_000)));
            if k == "mtime" {
                h.set_mtime(t / 10_000_000)
            }
        }
    }
    h.set_cksum();
    let r = tar.append_pax_extensions(pax.iter().map(|(k, v)| (*k, v.as_bytes())));
    r.and_then(|_| tar.get_mut().write_all(h.as_bytes()))
        .map_err(|_| tar.get_mut().fail.take().unwrap_or(Fail::Stopped))
}
/// Rok 1970 w czasie Windows.
pub(super) const EPOCH: u64 = 116_444_736_000_000_000;
