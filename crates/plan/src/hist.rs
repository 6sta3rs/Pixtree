//! Historia: plik tylko do dopisywania, jedna linia JSON na wpis. Nowsza linia z tym samym id zastępuje starszą.
use crate::{
    path::*,
    plan::exists,
    run::{hook, transfer, why, Fail},
    sys, Entry, Exec, Undo,
};
use px_core::{fmt_size, norm, tr, trf};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicU64, Ordering::Relaxed},
    Mutex, RwLock, TryLockError,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn now() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}
fn write(e: &Entry) -> Result<(), String> {
    let f = px_core::data_dir().join("history.jsonl");
    // pusta linia na początku oddziela wpis od ewentualnej urwanej końcówki
    let l = format!("\n{}\n", serde_json::to_string(e).map_err(|e| e.to_string())?);
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&f)
        .and_then(|mut h| h.write_all(l.as_bytes()))
        .map_err(|e| trf!("Nie zapisano historii: {}", "History not saved: {}", why(&e, &f.to_string_lossy())))
}
pub fn history() -> Vec<Entry> {
    let b = fs::read(px_core::data_dir().join("history.jsonl")).unwrap_or_default();
    let mut m: HashMap<u64, Entry> = HashMap::new();
    for e in b.split(|c| *c == b'\n').filter_map(|l| serde_json::from_slice::<Entry>(l).ok()) {
        m.insert(e.id, e);
    }
    let mut v: Vec<Entry> = m.into_values().collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.id));
    v
}

/// Wpis rosnący z kolejnymi operacjami; zapisywany też w trakcie, żeby awaria nie zgubiła drogi powrotnej.
#[derive(Clone, Copy, PartialEq)]
enum Verb {
    Binned,
    Deleted,
    Moved,
    Folder,
    Copied,
    Mixed,
}
impl Verb {
    fn text(self) -> &'static str {
        match self {
            Verb::Binned => tr!("Do Kosza", "To Recycle Bin"),
            Verb::Deleted => tr!("Usunięto na stałe", "Deleted permanently"),
            Verb::Moved => tr!("Przeniesiono", "Moved"),
            Verb::Folder => tr!("Utworzono folder", "Created folder"),
            Verb::Copied => tr!("Skopiowano", "Copied"),
            Verb::Mixed => tr!("Skopiowano lub utworzono", "Copied or created"),
        }
    }
}

pub struct Book {
    e: Entry,
    verb: Verb,
    first: String,
    n: usize,
    bytes: u64,
    saved: Option<Instant>,
    dirty: bool,
}
impl Book {
    pub fn new(who: &str) -> Book {
        Book {
            e: Entry { id: 0, when: 0, who: who.into(), text: String::new(), freed: 0, undo: Undo::Nothing },
            verb: Verb::Mixed,
            first: String::new(),
            n: 0,
            bytes: 0,
            saved: None,
            dirty: false,
        }
    }
    /// `dst`: cel, "" przy usuwaniu, "+" dla nowego folderu
    pub fn add(&mut self, src: &str, dst: &str, bytes: u64, undo: Undo, freed: u64) {
        if self.n == 0 {
            static LAST: AtomicU64 = AtomicU64::new(0);
            let t = now().as_millis() as u64;
            self.e.id = LAST.fetch_update(Relaxed, Relaxed, |l| Some(t.max(l + 1))).map_or(t, |l| t.max(l + 1));
            self.first = if dst.is_empty() || dst == "+" { src.into() } else { format!("{src} -> {dst}") };
        }
        self.n += 1;
        self.bytes += bytes;
        self.e.freed += freed;
        self.verb = match (&undo, dst) {
            (Undo::Restore(_), _) => Verb::Binned,
            (Undo::Impossible, _) => Verb::Deleted,
            (Undo::MoveBack(_), _) => Verb::Moved,
            (_, "+") if self.n == 1 || self.verb == Verb::Folder => Verb::Folder,
            (_, "+") => Verb::Mixed,
            _ if self.n == 1 || self.verb == Verb::Copied => Verb::Copied,
            _ => Verb::Mixed,
        };
        match (&mut self.e.undo, undo) {
            (Undo::MoveBack(a), Undo::MoveBack(b)) => a.extend(b),
            (Undo::Restore(a), Undo::Restore(b)) => a.extend(b),
            (a, b) => *a = b,
        }
        self.dirty = true;
    }
    /// Zwraca błąd zapisu, jeśli był.
    pub fn flush(&mut self) -> Option<String> {
        if !self.dirty {
            return None;
        }
        self.e.when = now().as_secs();
        let more = if self.n > 1 { trf!(" i {} więcej", " and {} more", self.n - 1) } else { String::new() };
        let size = if self.bytes > 0 { format!(" ({})", fmt_size(self.bytes)) } else { String::new() };
        self.e.text = format!("{}: {}{more}{size}", self.verb.text(), self.first);
        let r = write(&self.e).err();
        (self.dirty, self.saved) = (r.is_some(), Some(Instant::now()));
        r
    }
    /// Zapis przed kopiowaniem, które może długo trwać i zostać przerwane awarią.
    // ponytail: każdy zapis to cały wpis, więc powyżej 200 operacji czekamy z nim na kopię odpowiednio większą (64 KB na operację); inaczej zostaje zapis co sekundę
    pub fn ahead(&mut self, (bytes, files): (u64, u64)) -> Option<String> {
        if self.n <= 200 || bytes + (files << 16) >= (self.n as u64) << 16 {
            self.flush()
        } else {
            None
        }
    }
    /// Numer zapisanego wpisu, gdy jest co cofnąć.
    pub fn id(&self) -> Option<u64> {
        (self.n > 0 && !self.dirty && matches!(self.e.undo, Undo::MoveBack(_) | Undo::Restore(_))).then_some(self.e.id)
    }
    /// Zapis najwyżej raz na sekundę.
    pub fn tick(&mut self) -> Option<String> {
        if self.saved.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            None
        } else {
            self.flush()
        }
    }
}

/// Plik w Koszu: (zawartość `$R...`, opis `$I...`) dla oryginalnej ścieżki usuniętej najbliżej `when`.
pub fn in_bin(path: &str, when: u64) -> Option<(PathBuf, PathBuf)> {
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
            if !want.contains(&norm(&p)) || fs::symlink_metadata(&data).is_err() {
                continue;
            }
            let far = t.abs_diff(when);
            if best.as_ref().is_none_or(|(f, _, _)| far < *f) {
                best = Some((far, data, e.path()))
            }
        }
    }
    best.map(|(_, a, b)| (a, b))
}
/// Opis z Kosza: wersja, rozmiar, czas usunięcia, (długość,) oryginalna ścieżka.
fn info(b: &[u8]) -> Option<(String, u64)> {
    let q = |i: usize| Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?));
    let name = b.get(if q(0)? >= 2 { 28 } else { 24 }..)?;
    let u: Vec<u16> = name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    Some((String::from_utf16_lossy(&u), (q(16)? / 10_000_000).saturating_sub(11_644_473_600)))
}
fn restore(path: &str, when: u64) -> Result<(), String> {
    if exists(path) {
        return Err(trf!("W tym miejscu coś już jest: {path}", "Something is already there: {path}"));
    }
    let (data, desc) =
        in_bin(path, when).ok_or(trf!("Nie ma tego w Koszu: {path}", "Not in the Recycle Bin: {path}"))?;
    if let Some(q) = parent(path) {
        fs::create_dir_all(vp(q)).map_err(|e| why(&e, q))?
    }
    sys::rename(&data, &vp(path)).map_err(|e| why(&e, path))?;
    let _ = fs::remove_file(desc);
    Ok(())
}

/// Wykonywanie planów trzyma odczyt, cofanie zapis: nigdy nie działają naraz.
pub static BUSY: RwLock<()> = RwLock::new(());
/// Cofa wpis. Gdy uda się tylko część, wpis zostaje z tym, czego jeszcze nie cofnięto.
pub fn undo(id: u64) -> Result<(), String> {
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
fn undo_one(id: u64) -> Result<(), String> {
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
    let mut e = history()
        .into_iter()
        .find(|e| e.id == id)
        .ok_or(tr!("Nie ma takiego wpisu w historii", "No such history entry"))?;
    let mut errs = vec![];
    let left = match &e.undo {
        Undo::Nothing => return Err(tr!("Tu nie ma czego cofać", "Nothing to undo here").into()),
        Undo::Impossible => {
            return Err(tr!("Usunięcia na stałe nie da się cofnąć", "A permanent deletion cannot be undone").into())
        }
        Undo::Undone => return Err(tr!("To już zostało cofnięte", "Already undone").into()),
        Undo::MoveBack(v) => {
            let mut left: Vec<(String, String)> = vec![];
            for (at, from) in v.iter().rev() {
                // po błędzie nie ruszamy dalszych: mogą zależeć od tego, który się nie udał
                if !errs.is_empty() {
                    left.push((at.clone(), from.clone()));
                    continue;
                }
                let r = match protected(at, &[]).or_else(|| protected(from, &[])) {
                    Some(w) => Err(Fail::Msg(trf!("miejsce chronione, {w}: {at}", "protected, {w}: {at}"))),
                    _ => transfer(at, from, true, false, &Exec::default()),
                };
                if let Err(f) = r {
                    errs.push(if let Fail::Msg(m) = f { m } else { tr!("zatrzymano", "stopped").into() });
                    left.push((at.clone(), from.clone()))
                }
            }
            left.reverse();
            Undo::MoveBack(left)
        }
        Undo::Restore(v) => {
            Undo::Restore(v.iter().filter(|p| restore(p, e.when).map_err(|m| errs.push(m)).is_err()).cloned().collect())
        }
    };
    e.undo = if errs.is_empty() { Undo::Undone } else { left };
    errs.extend(write(&e).err());
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs.join("\n"))
    }
}
