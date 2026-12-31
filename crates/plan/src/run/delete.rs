//! Usuwanie: na stałe i do Kosza.
use super::{
    bad,
    files::{del_listed, free_name, held, mv},
    list::{list, sums, Ent},
    reason, why, Fail, Res,
};
use crate::{
    hist::{Book, BUSY},
    path::*,
    plan::{exists, gone, vol_of},
    sys,
    undo::binned,
    Exec, Removed, Undo, Why,
};
use px_core::{fmt_size, norm, tr, trf};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Spis elementu do usunięcia razem z próbą dostępu do każdego wpisu.
/// `spare`: nie rusza folderu, w którym po przeniesieniu zostało coś z oryginału, bo może to być coś, czego kopia nie ma.
/// Poznaje to po nazwie, więc działa też w następnym wykonaniu, które o przeniesieniu już nie wie.
fn doomed(s: &Path, spare: bool, p: &Exec) -> Res<Vec<Ent>> {
    let l = list(s, p)?;
    let rest = |e: &&Ent| e.rel.file_name().is_some_and(|n| n.to_string_lossy().contains(".pixtree-old"));
    if let Some(e) = l.iter().find(rest).filter(|_| spare) {
        let text = trf!(
            "w środku zostało coś z przeniesionego oryginału, sprawdź to i usuń osobno: {}",
            "a part of a moved original is still inside, check it and delete it separately: {}",
            show(&e.at(s))
        );
        return Err(Fail::Msg(Why::Leftover, text));
    }
    for e in &l {
        let at = e.at(s);
        sys::probe(&at).map_err(|x| bad(x, &at))?
    }
    Ok(l)
}
/// Usuwa na stałe. Najpierw zmiana nazwy: jeśli coś w środku jest używane, nic nie ginie.
pub fn destroy(path: &str, spare: bool, p: &Exec) -> Res<(u64, u64)> {
    let s = vp(path);
    doomed(&s, spare, p)?;
    let old = free_name(path, "pixtree-del");
    mv(&s, &old, 4).map_err(|e| held(e, &s))?;
    let l = match list(&old, &Exec::default()) {
        Ok(n) => n,
        Err(f) => {
            let _ = mv(&old, &s, 8);
            return Err(f);
        }
    };
    if let Some(e) = del_listed(&old, &l) {
        let text = trf!(
            "usunięto tylko część, reszta jest w {}: {e}",
            "only partly deleted, the rest is in {}: {e}",
            show(&old)
        );
        return Err(Fail::Msg(Why::Part, text));
    }
    Ok(sums(&l))
}
/// Powód, dla którego Kosz tego nie przyjmie. Gdy brakuje miejsca, powłoka po cichu kasuje z niego najstarsze rzeczy.
pub fn refuse(room: u64, cap: u64, used: Option<u64>) -> Option<String> {
    if room >= cap {
        return Some(trf!(
            "nie zmieści się w Koszu ({}, a Kosz mieści {}). Usuń na stałe, jeśli na pewno tego chcesz",
            "does not fit in the Recycle Bin ({}, it holds {}). Delete permanently if you are sure",
            fmt_size(room),
            fmt_size(cap)
        ));
    }
    let Some(used) = used else {
        return Some(tr!("nie mogę sprawdzić, ile miejsca zostało w Koszu. Opróżnij Kosz albo usuń na stałe, jeśli na pewno tego chcesz", "cannot check how much room the Recycle Bin has left. Empty it, or delete permanently if you are sure").into());
    };
    (used.saturating_add(room) >= cap).then(|| trf!("nie zmieści się w Koszu ({}, a w Koszu zajęte jest {} z {}). Opróżnij Kosz albo usuń na stałe, jeśli na pewno tego chcesz", "does not fit in the Recycle Bin ({}, it already holds {} of {}). Empty it, or delete permanently if you are sure", fmt_size(room), fmt_size(used), fmt_size(cap)))
}
/// Do Kosza; nigdy po cichu na stałe.
pub fn bin(path: &str, spare: bool, p: &Exec) -> Res<(u64, u64)> {
    let no = |m: String| Fail::Msg(Why::Bin, m);
    let l = doomed(&vp(path), spare, p)?;
    let (size, files) = sums(&l);
    // z zapasem: miejsce liczone klastrami i 2% marginesu
    let room = l.iter().map(|e| e.size.next_multiple_of(4096) + 4096).sum::<u64>() / 100 * 102;
    let v = parent(path)
        .and_then(vol_of)
        .ok_or(no(trf!("nie mogę rozpoznać dysku: {path}", "cannot identify the drive: {path}")))?;
    let cap = sys::bin_capacity(&v).ok_or(no(trf!(
        "dysk {} nie ma Kosza. Usuń na stałe, jeśli na pewno tego chcesz: {path}",
        "drive {} has no Recycle Bin. Delete permanently if you are sure: {path}",
        v.root
    )))?;
    if path.encode_utf16().count() >= 260 {
        return Err(no(trf!(
            "ścieżka jest za długa dla Kosza: {path}",
            "the path is too long for the Recycle Bin: {path}"
        )));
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
        return Err(no(format!("{w}: {path}")));
    }
    m.insert(v.id, (at, used.unwrap_or(0) + room));
    sys::to_bin(path).map_err(|e| match e {
        sys::BinErr::Refused => no(trf!(
            "Windows nie może dać tego do Kosza, nic nie usunięto: {path}",
            "Windows cannot put this in the Recycle Bin, nothing was deleted: {path}"
        )),
        sys::BinErr::Gone => Fail::Msg(
            Why::Gone,
            trf!(
                "zniknęło, ale Windows nie potwierdził, że trafiło do Kosza: {path}",
                "it is gone, but Windows did not confirm it reached the Recycle Bin: {path}"
            ),
        ),
        sys::BinErr::Io(x) => Fail::Msg(
            reason(&x),
            trf!("nie udało się przenieść do Kosza: {}", "could not move to the Recycle Bin: {}", why(&x, path)),
        ),
    })?;
    Ok((size, files))
}

fn each(paths: &[String], who: &str, forever: bool) -> Removed {
    let _busy = BUSY.read().unwrap_or_else(|e| e.into_inner()); // nie w trakcie cofania
    let mut b = Book::new(who);
    let err = each_in(paths, &mut b, forever).err();
    Removed { gone: paths.iter().map(|p| clean(p).is_ok_and(|c| gone(&c))).collect(), id: b.id(), err }
}
fn each_in(paths: &[String], b: &mut Book, forever: bool) -> Result<(), String> {
    let mut keys = HashSet::new();
    let mut v: Vec<String> = vec![];
    for p in paths {
        let c = clean(p)?;
        if let Some(w) = protected(&c, &[]) {
            return Err(trf!("Nie można usunąć {c}: {w}", "Cannot delete {c}: {w}"));
        }
        if !exists(&c) {
            return Err(trf!("Nie ma już: {c}", "No longer there: {c}"));
        }
        if keys.insert(norm(&c)) {
            v.push(c)
        }
    }
    v.retain(|p| !ups(&norm(p)).any(|u| keys.contains(u)));
    let (p, mut errs) = (Exec::default(), vec![]);
    for x in &v {
        let r = if forever {
            destroy(x, false, &p).map(|(n, _)| (n, Undo::Impossible, n))
        } else {
            binned(x, |x| bin(x, false, &p)).map(|((n, _), s)| (n, Undo::Steps(vec![s]), 0))
        };
        match r {
            Ok((n, undo, freed)) => b.add(x, "", n, undo, freed),
            Err(f) => errs.extend(f.text()),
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
