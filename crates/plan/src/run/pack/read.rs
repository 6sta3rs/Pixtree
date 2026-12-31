//! Rozpakowanie. Archiwum mogło przyjść z sieci, więc żadna nazwa, dowiązanie ani rozmiar z niego nie jest brany na wiarę.
use super::{
    flow::{damaged, frames, Flow},
    names::{keep, long, parts, pax, target, time},
    place, EXT,
};
use crate::{
    path::*,
    plan::exists,
    run::{
        bad, calm,
        files::{again, free_name, scrapped},
        hook, slot, wait, Fail, Res,
    },
    sys::{self, fold},
    Exec, Why,
};
use px_core::{fmt_size, trf};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, FileTimes};
use std::io::{Read, Write};
use std::os::windows::fs::{symlink_dir, symlink_file, FileTimesExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

#[derive(Clone, Debug, PartialEq)]
pub struct Unpacked {
    /// nowy folder albo plik obok archiwum
    pub path: String,
    pub files: u64,
    pub bytes: u64,
    /// dowiązania, których nie utworzono: prowadzą poza rozpakowany folder albo Windows na nie nie pozwala
    pub links: Vec<String>,
}
/// Rozpakowuje archiwum obok niego, zawsze pod nową nazwą. Błąd None: zatrzymane.
pub fn unpack(arc: &str, p: &Exec) -> Result<Unpacked, Option<String>> {
    read(arc, p).map_err(Fail::text)
}
fn read(arc: &str, p: &Exec) -> Res<Unpacked> {
    let (a, dir) = (vp(arc), parent(arc).unwrap_or(arc));
    let size = fs::metadata(&a).map_err(|e| bad(e, &a))?.len();
    p.total.store(size, Relaxed);
    let n = name(arc);
    let cut = n.len().saturating_sub(EXT.len());
    let stem = if n.get(cut..).is_some_and(|x| x.eq_ignore_ascii_case(EXT)) { &n[..cut] } else { n };
    let stem = Some(stem.trim_end_matches(['.', ' '])).filter(|s| !s.is_empty()).unwrap_or("pixtree");
    // znacznik pobrania z sieci przechodzi na każdy plik, żeby Windows dalej przed nim ostrzegał
    let mut mark = vec![];
    if let Ok(f) = File::open(zone(&a)) {
        f.take(1 << 16).read_to_end(&mut mark).map_err(|e| bad(e, &a))?;
    }
    let part = free_name(&format!("{}\\{stem}", dir.trim_end_matches('\\')), "pixtree-part");
    fs::create_dir(&part).map_err(|e| bad(e, &part))?;
    let work = || {
        let (mut out, top) = frames(&a, size, p, |flow| extract(flow, &part, &mark, p))?;
        hook("rozpakowane");
        // jeden element na wierzchu staje obok archiwum pod własną nazwą, bez folderu dookoła
        let Some(top) = top else {
            out.path = place(&part, dir, stem, "")?;
            return Ok(out);
        };
        let from = part.join(&top);
        let (stem, ext) = match top.rfind('.') {
            Some(i) if i > 0 && !from.is_dir() => top.split_at(i),
            _ => (&top[..], ""),
        };
        out.path = place(&from, dir, stem, ext)?;
        Ok(out)
    };
    let out = calm(work).map_err(|f| scrapped(f, &part))?;
    if exists(&show(&part)) {
        again(8, || fs::remove_dir(&part)).map_err(|e| {
            let (to, left) = (&out.path, show(&part));
            trf!(
                "wypakowane do {to}, ale obok został folder {left}: {e}",
                "extracted to {to}, but the folder {left} is left next to it: {e}"
            )
        })?
    }
    Ok(out)
}
fn zone(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(":Zone.Identifier");
    s.into()
}
/// Zapisuje zawartość do `part`. Zwraca też nazwę, gdy na wierzchu naprawdę stoi jeden element.
fn extract(flow: &mut Flow, part: &Path, mark: &[u8], p: &Exec) -> Res<(Unpacked, Option<String>)> {
    let free = sys::free_space(part).unwrap_or(u64::MAX);
    let mut out = Unpacked { path: String::new(), files: 0, bytes: 0, links: vec![] };
    let (mut dirs, mut last, mut links, mut kept) = (vec![], PathBuf::new(), vec![], 0);
    let (mut tops, mut top) = (HashSet::new(), None);
    let (mut need, mut end, mut ext, mut buf) = (0u64, 0u64, HashMap::new(), vec![0; 1 << 20]);
    // archiwum trzyma strumień na czas chodzenia po wpisach, a powód błędu jest w strumieniu
    let mut a = tar::Archive::new(&mut *flow);
    let mut cause = None;
    let mut walk = || -> Res<()> {
        for e in a.entries().map_err(|_| damaged())?.raw(true) {
            wait(p)?;
            let mut e = e.map_err(|_| damaged())?;
            let (h, size) = (e.header().clone(), e.size());
            end = e.raw_file_position() + size.next_multiple_of(512);
            let kind = h.entry_type();
            if kind.is_pax_local_extensions() && size <= 1 << 20 {
                let mut b = vec![];
                e.read_to_end(&mut b).map_err(|_| damaged())?;
                ext = pax(&b)?;
                continue;
            }
            let x = std::mem::take(&mut ext);
            let n = match x.get("path") {
                Some(n) => n.clone(),
                _ => String::from_utf8(h.path_bytes().into_owned()).map_err(|_| damaged())?,
            };
            let v = parts(&n).map_err(|e| {
                let n: String = n.chars().take(300).collect();
                Fail::from(trf!(
                    "archiwum zawiera niebezpieczną nazwę „{n}”: {e}",
                    "the archive has an unsafe name “{n}”: {e}"
                ))
            })?;
            if !(kind.is_file() || kind.is_dir() || kind.is_symlink()) || x.contains_key("size") {
                return Err(trf!(
                    "archiwum zawiera nieobsługiwany element: {n}",
                    "the archive has an unsupported item: {n}"
                )
                .into());
            }
            if tops.insert(fold(v[0])) {
                top = Some(v[0].to_string())
            }
            // zanim cokolwiek zapiszemy: mały plik archiwum może obiecywać dowolnie dużo danych
            need = need.saturating_add(size).saturating_add(4096);
            if need > free {
                let text = trf!(
                    "za mało miejsca na dysku: archiwum potrzebuje co najmniej {}, wolne {}",
                    "not enough disk space: the archive needs at least {}, {} free",
                    fmt_size(need),
                    fmt_size(free)
                );
                return Err(Fail::Msg(Why::Space, text));
            }
            let to = part.join(v.join("\\"));
            *p.current.lock().unwrap() = n.clone();
            // za długiego celu żadne dowiązanie nie przyjmie, więc nie czeka on w pamięci na pominięcie
            let link = x.get("linkpath").filter(|l| !long(l));
            if !kind.is_file() {
                keep(&mut kept, n.len() + link.map_or(0, |l| l.len()))?
            }
            if kind.is_symlink() {
                links.push((v.join("/"), link.cloned()));
                continue;
            }
            let dir = if kind.is_dir() { &to } else { to.parent().unwrap() };
            if last != *dir {
                fs::create_dir_all(dir).map_err(|x| bad(x, dir))?;
                last = dir.to_path_buf()
            }
            let mut t = FileTimes::new();
            if let Some(m) = time(x.get("mtime")) {
                t = t.set_modified(m)
            }
            if let Some(c) = time(x.get("LIBARCHIVE.creationtime")) {
                t = t.set_created(c)
            }
            if kind.is_dir() {
                dirs.push((to, t));
                continue;
            }
            // nigdy nie otwiera istniejącego pliku, więc dwa wpisy o tej samej nazwie nie nadpiszą się po cichu
            let mut f = File::create_new(&to).map_err(|x| match x.raw_os_error() {
                Some(80 | 183) => {
                    trf!("archiwum zawiera dwa razy to samo: {n}", "the archive has the same item twice: {n}").into()
                }
                _ => bad(x, &to),
            })?;
            let mut left = size;
            while left > 0 {
                let k = (buf.len() as u64).min(left) as usize;
                let k = e.read(&mut buf[..k]).map_err(|_| damaged())?;
                if k == 0 {
                    return Err(damaged());
                }
                let _one = slot(p)?;
                f.write_all(&buf[..k]).map_err(|x| bad(x, &to))?;
                left -= k as u64
            }
            if !mark.is_empty() {
                fs::write(zone(&to), mark).map_err(|x| bad(x, &to))?
            }
            f.set_times(t).map_err(|x| bad(x, &to))?;
            out.files += 1;
            out.bytes += size;
            p.files.fetch_add(1, Relaxed);
            hook("wpis")
        }
        Ok(())
    };
    if let Err(f) = walk() {
        cause = Some(f)
    }
    let flow = a.into_inner();
    if let Some(f) = cause {
        // błąd odczytu z taśmy jest dokładniejszy niż „uszkodzone”
        return Err(flow.fail.take().unwrap_or(f));
    }
    // do samego końca, bo dopiero wtedy każda ramka jest sprawdzona
    loop {
        match flow.read(&mut buf) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => return Err(flow.why(e)),
        }
    }
    // Koniec tar oznaczają puste bloki. Bez nich plik ucięto równo na granicy ramki i części danych brakuje.
    if flow.seen < end + 512 {
        return Err(damaged());
    }
    let alone = fs::read_dir(part).map_err(|e| bad(e, part))?.count() == 1;
    let top = top.filter(|_| tops.len() == 1 && alone);
    // Dowiązania na końcu, żeby nic nie powstało przez dowiązanie. Dotyczy to także następnych dowiązań: ścieżka celu
    // jest sprawdzana według nazw, a pod innym dowiązaniem prowadziłaby skądinąd.
    let through = |at: &Path| {
        let up = at.ancestors().skip(1).take_while(|d| *d != part);
        up.into_iter().any(|d| fs::symlink_metadata(d).is_ok_and(|m| m.is_symlink()))
    };
    hook("dowiązania");
    for (n, to) in links {
        wait(p)?;
        let v: Vec<&str> = n.split('/').collect();
        let (n, at) = (n.replace('/', "\\"), part.join(v.join("\\")));
        let made = to.as_deref().and_then(|to| target(&v, to, top.is_some())).is_some_and(|inside| {
            let to = to.unwrap_or_default().replace('/', "\\");
            if through(&at) {
                return false;
            }
            let go = || {
                fs::create_dir_all(at.parent().unwrap())?;
                if part.join(inside).is_dir() {
                    symlink_dir(&to, &at)
                } else {
                    symlink_file(&to, &at)
                }
            };
            go().is_ok()
        });
        if !made {
            out.links.push(n)
        }
    }
    for (d, t) in dirs.into_iter().rev() {
        wait(p)?;
        // sama data folderu nie jest warta przerwania
        let _ = sys::open_raw(&d, 0x100).and_then(|f| f.set_times(t));
    }
    Ok((out, top))
}
