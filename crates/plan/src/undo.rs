//! Cofanie wpisów Historii.
use crate::{
    hist::{history, now, write, BUSY},
    path::*,
    plan::exists,
    run::{bin, drop_dirs, hook, transfer, why},
    sys, Entry, Exec, Step, Undo,
};
use px_core::{inside, norm, tr, trf};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, TryLockError};
use std::time::{Duration, Instant};

/// Plik w Koszu: (zawartość `$R...`, opis `$I...`) dla ścieżki usuniętej między `from` a `to` (sekundy), najpóźniejszy.
pub fn in_bin(path: &str, from: u64, to: u64) -> Option<(PathBuf, PathBuf)> {
    let v = parent(path).and_then(crate::plan::vol_of)?;
    // ten sam element mógł zostać usunięty przez dowiązanie, więc porównujemy też postać rzeczywistą
    let want = [norm(path), norm(&real(path))];
    let mut best = None;
    for d in fs::read_dir(vp(&format!("{}$Recycle.Bin", v.root))).ok()?.flatten() {
        for e in fs::read_dir(d.path()).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let Some(tail) = n.strip_prefix("$I") else { continue };
            let Some((p, t)) = fs::read(e.path()).ok().and_then(|b| info(&b)) else { continue };
            let data = d.path().join(format!("$R{tail}"));
            // sekunda zapasu: zegar powłoki bywa o ułamek za naszym
            let then = t + 1 >= from && t <= to.saturating_add(1);
            if !then || !want.contains(&norm(&p)) || fs::symlink_metadata(&data).is_err() {
                continue;
            }
            if best.as_ref().is_none_or(|(b, _, _)| t > *b) {
                best = Some((t, data, e.path()))
            }
        }
    }
    best.map(|(_, a, b)| (a, b))
}
/// Opis z Kosza: wersja, rozmiar, czas usunięcia, (długość,) oryginalna ścieżka.
pub(crate) fn info(b: &[u8]) -> Option<(String, u64)> {
    let q = |i: usize| Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?));
    let name = b.get(if q(0)? >= 2 { 28 } else { 24 }..)?;
    let u: Vec<u16> = name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    Some((String::from_utf16_lossy(&u), (q(16)? / 10_000_000).saturating_sub(11_644_473_600)))
}
fn restore(path: &str, from: u64, to: u64) -> Result<(), String> {
    let found = in_bin(path, from, to);
    if exists(path) {
        return Err(trf!("W tym miejscu coś już jest: {path}", "Something is already there: {path}"));
    }
    let (data, desc) = found.ok_or(trf!("Nie ma tego w Koszu: {path}", "Not in the Recycle Bin: {path}"))?;
    if let Some(q) = parent(path) {
        fs::create_dir_all(vp(q)).map_err(|e| why(&e, q))?
    }
    sys::rename(&data, &vp(path)).map_err(|e| why(&e, path))?;
    let _ = fs::remove_file(desc);
    Ok(())
}

impl Step {
    fn paths(&self) -> Vec<&str> {
        match self {
            Step::Back(at, from) => vec![at, from],
            Step::Bin(p, ..) | Step::Made(p, ..) => vec![p],
        }
    }
    /// Co po cofnięciu tego kroku ma leżeć na swoim miejscu i nie wolno tego usunąć. Cofnięta kopia znika, więc jej oryginał też.
    fn brings(&self) -> Option<&String> {
        let (Step::Back(_, p) | Step::Bin(p, ..) | Step::Made(_, _, p)) = self;
        Some(p).filter(|p| !p.is_empty())
    }
    /// Czy cofnięcie jednego może zależeć od drugiego: któraś ścieżka leży w ścieżce drugiego.
    fn meets(&self, o: &Step) -> bool {
        self.paths().iter().any(|a| o.paths().iter().any(|b| inside(a, b) || inside(b, a)))
    }
    /// Tekst: uwaga, o której trzeba powiedzieć, choć się udało.
    fn undo(&self) -> Result<Option<String>, String> {
        let stopped = || tr!("zatrzymano", "stopped").to_string();
        let guard = |a: &str, b: &str| {
            protected(a, &[])
                .or_else(|| protected(b, &[]))
                .map_or(Ok(()), |w| Err(trf!("miejsce chronione, {w}: {a}", "protected, {w}: {a}")))
        };
        match self {
            Step::Bin(p, from, to) => restore(p, *from, *to).map(|_| None),
            Step::Made(p, when, _) => {
                if !exists(p) {
                    return Ok(None);
                }
                guard(p, p)?;
                // Kosz rozróżnia wersje co do sekundy: nowa musi trafić do niego później niż stara, która zaraz wróci
                while now().as_secs() <= when + 1 {
                    std::thread::sleep(Duration::from_millis(100))
                }
                bin(p, true, &Exec::default()).map_err(|f| f.text().unwrap_or_else(stopped))?;
                Ok(Some(trf!(
                    "Do Kosza trafiło to, co zajęło stare miejsce: {p}",
                    "What took the old place is now in the Recycle Bin: {p}"
                )))
            }
            Step::Back(at, from) => {
                // już wróciło: ręcznie albo w cofaniu przerwanym awarią (odłączony dysk to nie to samo)
                if !exists(at) && exists(from) && at.get(..3).is_some_and(exists) {
                    return Ok(None);
                }
                guard(at, from)?;
                let p = Exec::default();
                let r = transfer(at, from, true, false, &p, &mut |_| {});
                drop_dirs(&p);
                r.map(|m| m.note).map_err(|f| f.text().unwrap_or_else(stopped))
            }
        }
    }
}
/// Cofa wpis i zwraca uwagi (pusty tekst: nie ma o czym mówić). Gdy uda się tylko część, wpis zostaje z tym, czego jeszcze nie cofnięto.
pub fn undo(id: u64) -> Result<String, String> {
    static NOW: Mutex<Vec<u64>> = Mutex::new(vec![]);
    let now = || NOW.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut v = now();
        if v.contains(&id) {
            return Err(tr!("Ten wpis jest już cofany", "This entry is already being undone").into());
        }
        v.push(id);
    }
    let r = undo_one(id);
    now().retain(|x| *x != id);
    r
}
fn undo_one(id: u64) -> Result<String, String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _g = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let _busy = match BUSY.try_write() {
        Err(TryLockError::WouldBlock) => {
            return Err(tr!("Najpierw poczekaj na koniec planu", "Wait for the plan to finish first").into())
        }
        Err(TryLockError::Poisoned(e)) => e.into_inner(),
        Ok(g) => g,
    };
    hook("cofanie");
    let e = history()
        .into_iter()
        .find(|e| e.id == id)
        .ok_or(tr!("Nie ma takiego wpisu w historii", "No such history entry"))?;
    let steps = match &e.undo {
        Undo::Nothing => return Err(tr!("Tu nie ma czego cofać", "Nothing to undo here").into()),
        Undo::Impossible => {
            return Err(tr!("Usunięcia na stałe nie da się cofnąć", "A permanent deletion cannot be undone").into())
        }
        Undo::Undone => return Err(tr!("To już zostało cofnięte", "Already undone").into()),
        _ => steps(&e),
    };
    run(e, steps)
}
fn steps(e: &Entry) -> Vec<Step> {
    match &e.undo {
        Undo::Steps(v) => v.clone(),
        // wpisy sprzed wersji z jedną listą kroków
        Undo::MoveBack(v) => v.iter().map(|(a, b)| Step::Back(a.clone(), b.clone())).collect(),
        Undo::Restore(v) => v.iter().map(|p| Step::Bin(p.clone(), 0, e.when)).collect(),
        _ => vec![],
    }
}
/// Ścieżki, które ruszy cofnięcie wpisu.
pub fn undo_paths(id: u64) -> Vec<String> {
    let e = history().into_iter().find(|e| e.id == id);
    e.iter().flat_map(steps).flat_map(|s| s.paths().into_iter().map(String::from).collect::<Vec<_>>()).collect()
}
/// Co cofnięcie wpisu oddaje: już oddane i to, co dopiero ma wrócić.
pub fn undo_brings(id: u64) -> Vec<String> {
    let Some(e) = history().into_iter().find(|e| e.id == id) else { return vec![] };
    let more: Vec<String> = steps(&e).iter().filter_map(Step::brings).cloned().collect();
    e.back.into_iter().chain(more).collect()
}
/// Od ostatniego kroku. Po błędzie czekają tylko kroki, które mogą zależeć od nieudanego.
fn run(mut e: Entry, mut steps: Vec<Step>) -> Result<String, String> {
    let mut notes = vec![];
    let (mut errs, mut stuck, mut saved) = (vec![], Vec::<Step>::new(), Instant::now());
    for i in (0..steps.len()).rev() {
        if stuck.iter().any(|s| s.meets(&steps[i])) {
            stuck.push(steps[i].clone());
            continue;
        }
        match steps[i].undo() {
            Ok(note) => {
                notes.extend(note);
                e.back.extend(steps.remove(i).brings().cloned())
            }
            Err(m) => {
                errs.push(m);
                stuck.push(steps[i].clone())
            }
        }
        // awaria w trakcie długiego cofania: zostaje zapisane, co już wróciło
        if saved.elapsed().as_secs() >= 1 {
            e.undo = Undo::Steps(steps.clone());
            let _ = write(&e);
            saved = Instant::now()
        }
    }
    e.undo = if errs.is_empty() { Undo::Undone } else { Undo::Steps(steps) };
    errs.extend(write(&e).err());
    if errs.is_empty() {
        Ok(notes.join("\n"))
    } else {
        errs.extend(notes);
        Err(errs.join("\n"))
    }
}
/// Uruchamia `f` (usunięcie do Kosza) i zwraca krok z czasem, po którym Kosz odróżni tę wersję od innych.
/// `f` dostaje prawdziwą ścieżkę: nazwy 8.3 ani dowiązania nie da się rozwinąć, gdy elementu już nie ma.
pub fn binned<T, E>(path: &str, f: impl FnOnce(&str) -> Result<T, E>) -> Result<(T, Step), E> {
    let (t, path) = (now().as_secs(), own(path));
    let r = f(&path)?;
    Ok((r, Step::Bin(path, t, now().as_secs())))
}
