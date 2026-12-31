//! Przeniesienie albo kopia jednego elementu, ze sprawdzeniem.
#[cfg(test)]
use super::FAT;
use super::{
    bad,
    copy::{copy_all, parents, same_bytes},
    files::{del_listed, free_name, held, mv, scrapped, unmade},
    hook,
    list::{diff, list, sums, Ent, K},
    Fail, Res,
};
use crate::{
    path::*,
    plan::{exists, standing, vol_of},
    sys, Exec, Why,
};
use px_core::{fmt_size, inside, norm, tr, trf};
use std::ffi::OsString;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub struct Moved {
    pub bytes: u64,
    pub files: u64,
    /// skopiowano na inny dysk i usunięto oryginał
    pub cross: bool,
    /// uwaga, mimo której operacja się udała
    pub note: Option<String>,
}
/// Przenosi (albo kopiuje przy `keep`). Błąd zawsze oznacza nietknięty oryginał.
/// `done` dostaje wynik raz, gdy sprawdzona kopia już stoi, a odłożony oryginał dopiero ma zniknąć.
pub fn transfer(src: &str, dst: &str, hash: bool, keep: bool, p: &Exec, done: &mut dyn FnMut(&Moved)) -> Res<Moved> {
    if !exists(src) {
        return Err(Fail::Msg(Why::Gone, trf!("nie ma już: {src}", "no longer there: {src}")));
    }
    let recase = !keep && norm(src) == norm(dst) && src != dst;
    if !recase {
        if exists(dst) {
            return Err(Fail::Msg(Why::Exists, trf!("cel już istnieje: {dst}", "the target already exists: {dst}")));
        }
        if inside(&key(dst), &key(src)) {
            return Err(tr!("cel leży w przenoszonym folderze", "the target is inside the moved folder")
                .to_string()
                .into());
        }
    }
    parents(dst, p)?;
    transfer_in(src, dst, hash, keep, p).map(|(mut m, rest)| {
        done(&m);
        hook("oryginał znika");
        m.note = rest.and_then(|(old, l)| {
            del_listed(&old, &l).map(|e| {
                trf!(
                    "Kopia jest kompletna, ale resztki oryginału zostały w {}: {e}",
                    "The copy is complete, but leftovers of the original remain in {}: {e}",
                    show(&old)
                )
            })
        });
        m
    })
}
fn changed(x: String) -> Fail {
    Fail::Msg(
        Why::Changed,
        trf!("oryginał zmienił się w trakcie kopiowania: {x}", "the original changed during copying: {x}"),
    )
}
fn lost(at: &Path, ads: &[(OsString, u64)]) -> Fail {
    let n = ads
        .iter()
        .map(|x| x.0.to_string_lossy().trim_start_matches(':').trim_end_matches(":$DATA").to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let text = trf!(
        "dysk docelowy nie zachowa dodatkowych danych ({n}) zapisanych w: {}. Przenieś to na dysk NTFS",
        "the target drive cannot keep the extra data ({n}) stored in: {}. Move it to an NTFS drive",
        show(at)
    );
    Fail::Msg(Why::Unfit, text)
}
/// Wynik i odłożony oryginał do usunięcia razem z jego spisem.
fn transfer_in(src: &str, dst: &str, hash: bool, keep: bool, p: &Exec) -> Res<(Moved, Option<(PathBuf, Vec<Ent>)>)> {
    let (s, d) = (vp(src), vp(dst));
    if !keep {
        match mv(&s, &d, 4) {
            Ok(()) => return Ok((Moved { bytes: 0, files: 1, cross: false, note: None }, None)),
            Err(e) if e.raw_os_error() == Some(17) => {}
            Err(e) if matches!(e.raw_os_error(), Some(80 | 183)) => return Err(bad(e, &d)),
            Err(e) => return Err(held(e, &s)),
        }
    }
    *p.current.lock().unwrap() = trf!("Liczenie plików: {src}", "Counting files: {src}");
    let mut l = list(&s, p)?;
    let up = standing(parent(dst).unwrap_or(dst));
    let (ntfs, named) = vol_of(&up).and_then(|v| sys::fs_kind(&v.root)).unwrap_or((false, true));
    #[cfg(test)]
    let (ntfs, named) = if FAT.load(std::sync::atomic::Ordering::Relaxed) { (false, false) } else { (ntfs, named) };
    for e in &mut l {
        let at = e.at(&s);
        if e.kind == K::File && e.meta.file_attributes() & 0x0044_1000 != 0 {
            let text = trf!(
                "plik jest tylko w chmurze, najpierw pobierz go na dysk: {}",
                "the file is only in the cloud, download it first: {}",
                show(&at)
            );
            return Err(Fail::Msg(Why::Cloud, text));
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
            let text = trf!(
                "za mało miejsca na dysku docelowym: potrzeba {}, wolne {}",
                "not enough space on the target drive: needs {}, {} free",
                fmt_size(bytes),
                fmt_size(free)
            );
            return Err(Fail::Msg(Why::Space, text));
        }
    }
    let part = free_name(dst, "pixtree-part");

    let mut copy = vec![];
    let mut work = || -> Res<()> {
        copy_all(&l, &s, &part, keep, p)?;
        hook("skopiowane");
        *p.current.lock().unwrap() = trf!("Sprawdzanie kopii: {dst}", "Checking the copy: {dst}");
        copy = list(&part, p)?;
        if let Some(x) = diff(&l, &copy, false) {
            let text = trf!("kopia różni się od oryginału: {x}", "the copy differs from the original: {x}");
            return Err(Fail::Msg(Why::Differs, text));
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
                *p.current.lock().unwrap() = trf!("Sprawdzanie: {}", "Checking: {}", show(&a));
                if !same_bytes(&a, &e.at(&part), e.size, p)? {
                    if let Some(x) = diff(&l, &list(&s, p)?, true) {
                        return Err(changed(x));
                    }
                    let text = trf!(
                        "zawartość kopii różni się od oryginału: {}",
                        "the content of the copy differs from the original: {}",
                        show(&a)
                    );
                    return Err(Fail::Msg(Why::Differs, text));
                }
            }
        }
        if let Some(x) = diff(&l, &list(&s, p)?, true) {
            return Err(changed(x));
        }
        hook("przed zmianą nazwy");
        mv(&part, &d, 20).map_err(|e| bad(e, &d))
    };
    work().map_err(|f| scrapped(f, &part))?;
    if keep {
        return Ok((Moved { bytes, files, cross: false, note: None }, None));
    }

    // Kopia stoi na miejscu. Zmiana nazwy oryginału udaje się tylko, gdy nikt go nie używa, i zamyka drogę do dalszych zmian.
    hook("kopia na miejscu");
    let undo_copy = |f: Fail| match mv(&d, &part, 20) {
        // usuwamy tylko to, co sami skopiowaliśmy: ktoś mógł już coś dopisać do kopii
        Ok(()) => match unmade(&part, &copy) {
            Some(n) => f.map(|m| format!("{m}. {n}")),
            _ => f,
        },
        _ => f.map(|m| trf!("{m}. Druga kopia została w {dst}", "{m}. A second copy is left in {dst}")),
    };
    let old = free_name(src, "pixtree-old");
    if let Err(e) = mv(&s, &old, 8) {
        return Err(undo_copy(held(e, &s)));
    }
    hook("oryginał odłożony");
    // od tego miejsca nie przerywamy
    let late = match list(&old, &Exec::default()) {
        Ok(n) => diff(&l, &n, true).map(changed),
        Err(f) => Some(f),
    };
    if let Some(f) = late {
        return Err(undo_copy(match mv(&old, &s, 20) {
            Ok(()) => f,
            _ => f.map(|m| trf!("{m}. Oryginał jest teraz w {}", "{m}. The original is now in {}", show(&old))),
        }));
    }
    Ok((Moved { bytes, files, cross: true, note: None }, Some((old, l))))
}
