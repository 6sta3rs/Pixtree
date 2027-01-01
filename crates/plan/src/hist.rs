//! Historia: plik tylko do dopisywania, jedna linia JSON na wpis. Nowsza linia z tym samym id zastępuje starszą.
use crate::{run::why, Entry, Undo};
use px_core::{fmt_size, tr, trf};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::{
    atomic::{AtomicU64, Ordering::Relaxed},
    RwLock,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(crate) fn now() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}
pub(crate) fn write(e: &Entry) -> Result<(), String> {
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

/// Wykonywanie planów trzyma odczyt, cofanie zapis: nigdy nie działają naraz.
pub static BUSY: RwLock<()> = RwLock::new(());

/// Wpis rosnący z kolejnymi operacjami; zapisywany też w trakcie, żeby awaria nie zgubiła drogi powrotnej.
#[derive(Clone, Copy, PartialEq)]
enum Verb {
    Binned,
    Deleted,
    Moved,
    /// przeniesienia i Kosz w jednym wpisie
    Changed,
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
            Verb::Changed => tr!("Przeniesienia i Kosz", "Moves and Recycle Bin"),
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
            e: Entry {
                id: 0,
                when: 0,
                who: who.into(),
                text: String::new(),
                freed: 0,
                undo: Undo::Nothing,
                back: vec![],
            },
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
        let one = match (&undo, dst) {
            (Undo::Impossible, _) => Verb::Deleted,
            (Undo::Steps(_), "") => Verb::Binned,
            (Undo::Steps(_), _) => Verb::Moved,
            (_, "+") => Verb::Folder,
            _ => Verb::Copied,
        };
        let steps = matches!(undo, Undo::Steps(_));
        self.verb = match self.verb {
            v if self.n == 1 || v == one => one,
            _ if steps => Verb::Changed,
            _ => Verb::Mixed,
        };
        match (&mut self.e.undo, undo) {
            (Undo::Steps(a), Undo::Steps(b)) => a.extend(b),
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
        (self.n > 0 && !self.dirty && matches!(self.e.undo, Undo::Steps(_))).then_some(self.e.id)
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
