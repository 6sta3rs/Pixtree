//! Przeniesienie albo kopia jednego elementu, ze sprawdzeniem.
#[cfg(test)]
use super::FAT;
use super::{
    bad, calm,
    copy::{parents, How},
    files::{del_listed, free_name, held, mv, scrapped, unmade},
    hook,
    list::{diff, list, sums, Ent},
    rounds::{changed, Copying},
    Fail, Res, FILES,
};
use crate::{
    path::*,
    plan::{exists, standing, vol_of},
    sys, Exec, Why,
};
use px_core::{fmt_size, inside, norm, tr, trf};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;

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
        m.note = rest.and_then(|(old, l)| {
            let left = calm(|| {
                hook("oryginał znika");
                Ok(del_listed(&old, &l))
            });
            left.unwrap_or_else(Fail::text).map(|e| {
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
    let up = standing(parent(dst).unwrap_or(dst));
    let vol = vol_of(&up);
    let (ntfs, named) = vol.as_ref().and_then(|v| sys::fs_kind(&v.root)).unwrap_or((false, true));
    #[cfg(test)]
    let (ntfs, named) = if FAT.load(Relaxed) { (false, false) } else { (ntfs, named) };
    // głowica talerzowego dysku traci na skakaniu między plikami więcej, niż dają wątki
    let spins = [vol_of(src), vol].iter().flatten().any(|v| sys::disk_kind(&v.root).1);
    let how =
        How { keep, safe: !keep || p.doomed.load(Relaxed), check: hash, workers: if spins { 1 } else { FILES }, ntfs };
    let part = free_name(dst, "pixtree-part");
    let mut c = Copying::new(&s, &part, dst, how, named, p)?;
    let (bytes, _) = sums(&c.l);
    if let Some(free) = sys::free_space(&vp(&up)) {
        if free < bytes + c.l.len() as u64 * 1024 {
            let text = trf!(
                "za mało miejsca na dysku docelowym: potrzeba {}, wolne {}",
                "not enough space on the target drive: needs {}, {} free",
                fmt_size(bytes),
                fmt_size(free)
            );
            return Err(Fail::Msg(Why::Space, text));
        }
    }
    loop {
        let publish = || {
            c.fill()?;
            hook("przed zmianą nazwy");
            mv(&part, &d, 20).map_err(|e| bad(e, &d))
        };
        calm(publish).map_err(|f| scrapped(f, &part))?;
        let (bytes, files) = sums(&c.l);
        if keep {
            return Ok((Moved { bytes, files, cross: false, note: None }, None));
        }

        // Kopia stoi na miejscu. Zmiana nazwy oryginału udaje się tylko, gdy nikt go nie używa, i zamyka drogę do dalszych zmian.
        // Od tego miejsca nie przerywamy, a każdy błąd, także błąd programu, oddaje oryginał na miejsce.
        let copy = std::mem::take(&mut c.copy);
        let clean = |f: Fail| match unmade(&part, &copy) {
            // usuwamy tylko to, co sami skopiowaliśmy: ktoś mógł już coś dopisać do kopii
            Some(n) => f.map(|m| format!("{m}. {n}")),
            _ => f,
        };
        let undo_copy = |f: Fail| match mv(&d, &part, 20) {
            Ok(()) => clean(f),
            _ => f.map(|m| trf!("{m}. Druga kopia została w {dst}", "{m}. A second copy is left in {dst}")),
        };
        let old = free_name(src, "pixtree-old");
        let aside = || {
            hook("kopia na miejscu");
            mv(&s, &old, 8).map_err(|e| held(e, &s))
        };
        calm(aside).map_err(undo_copy)?;
        let late = calm(|| {
            hook("oryginał odłożony");
            let x = diff(&c.l, &list(&old, &Exec::default())?, true);
            Ok(x.map_or_else(|| c.other_streams(&old), |x| Ok(Some(x)))?.map(changed))
        });
        let f = match late {
            Ok(None) => return Ok((Moved { bytes, files, cross: true, note: None }, Some((old, c.l)))),
            Ok(Some(f)) | Err(f) => f,
        };
        if mv(&old, &s, 20).is_err() {
            return Err(undo_copy(
                f.map(|m| trf!("{m}. Oryginał jest teraz w {}", "{m}. The original is now in {}", show(&old))),
            ));
        }
        // zmieniony oryginał kopiujemy w tym miejscu jeszcze raz
        if !matches!(f, Fail::Msg(Why::Changed, _)) || !c.again() || mv(&d, &part, 20).is_err() {
            return Err(undo_copy(f));
        }
        // poprawiamy tylko kopię, w której nikt niczego nie zmienił, kiedy stała na miejscu
        let ours = matches!(list(&part, &Exec::default()), Ok(n) if diff(&copy, &n, true).is_none());
        if !ours || !matches!(c.other_streams(&part), Ok(None)) {
            return Err(clean(f));
        }
    }
}
