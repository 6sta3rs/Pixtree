//! Współpraca z agentami: propozycje zmian, dziennik i poziom dostępu (pliki w px_core::data_dir()).
use px_core::data_dir;
use px_plan::Op;
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Mutex,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub op: Op,
    pub size: u64,
    /// krótkie uzasadnienie agenta
    pub why: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub id: String,
    pub who: String,
    pub reason: String,
    /// sekundy od 1970
    pub when: u64,
    pub items: Vec<Item>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
    pub when: u64,
    pub who: String,
    pub text: String,
    pub error: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Access {
    PlanAndSearch,
    SearchOnly,
    Off,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub access: Access,
    pub paused: bool,
    /// zablokowane nazwy agentów
    pub blocked: Vec<String>,
}
impl Default for Config {
    fn default() -> Self {
        Config { access: Access::PlanAndSearch, paused: false, blocked: vec![] }
    }
}

/// Zamknięta propozycja: co zdecydował użytkownik.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Closed {
    pub id: String,
    pub who: String,
    pub outcome: String,
    /// sekundy od 1970
    pub when: u64,
}

/// Przycinanie dziennika: powyżej `LOG_MAX` bajtów zostaje `LOG_KEEP` ostatnich wpisów.
const LOG_MAX: u64 = 512 << 10;
const LOG_KEEP: usize = 1000;
const CLOSED_KEEP: usize = 200;

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
/// Nowy identyfikator, rosnący w czasie i bezpieczny jako nazwa pliku.
pub fn new_id() -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    format!("p{ms:x}-{:x}-{:x}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}
/// Tekst od agenta do pokazania w jednej linii: bez znaków sterujących i odwracających kierunek pisma, najwyżej `max` znaków.
pub fn clean(s: &str, max: usize) -> String {
    let ok = |c: &char| {
        !c.is_control()
            && !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    let s = s.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(ok).collect::<String>();
    let s = s.trim();
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    }
}

fn dir() -> PathBuf {
    data_dir().join("propozycje")
}
fn closed_dir() -> PathBuf {
    dir().join("zamkniete")
}
fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Windows odmawia na chwilę, gdy drugi proces właśnie podmienia plik.
fn retry<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..20 {
        match f() {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32) => {
                std::thread::sleep(Duration::from_millis(5))
            }
            r => return r,
        }
    }
    f()
}
fn write_atomic(p: &Path, data: &[u8]) -> Result<(), String> {
    let tmp = p.with_extension(format!("{}.tmp", new_id()));
    let r = (|| {
        std::fs::create_dir_all(p.parent().unwrap_or(p))?;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        retry(|| std::fs::rename(&tmp, p))
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r.map_err(|e| format!("Nie udało się zapisać {}: {e}", p.display()))
}
fn json<T: Serialize>(v: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(v).map_err(|e| e.to_string())
}

/// Brak pliku = ustawienia domyślne. Plik, którego nie da się odczytać, wyłącza dostęp, a nie włącza pełny.
pub fn config() -> Config {
    match retry(|| std::fs::read(data_dir().join("config.json"))) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Config::default(),
        r => r
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(Config { access: Access::Off, ..Default::default() }),
    }
}
pub fn set_config(c: &Config) -> Result<(), String> {
    write_atomic(&data_dir().join("config.json"), &json(c)?)
}

type Seen = Vec<(PathBuf, SystemTime, u64)>;
/// Oczekujące propozycje, najstarsza pierwsza. Tanie: okno pyta co sekundę.
pub fn proposals() -> Vec<Proposal> {
    static CACHE: Mutex<(Seen, Vec<Proposal>)> = Mutex::new((vec![], vec![]));
    let mut seen: Seen = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((e.path(), m.modified().ok()?, m.len()))
        })
        .collect();
    seen.sort();
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if c.0 != seen {
        let mut v: Vec<Proposal> = seen
            .iter()
            .filter_map(|(p, ..)| {
                let x: Proposal = serde_json::from_slice(&std::fs::read(p).ok()?).ok()?;
                (id_ok(&x.id) && p.file_stem()?.to_str()? == x.id).then_some(x)
            })
            .collect();
        v.sort_by(|a, b| (a.when, &a.id).cmp(&(b.when, &b.id)));
        *c = (seen, v);
    }
    c.1.clone()
}
pub fn submit(p: &Proposal) -> Result<(), String> {
    if !id_ok(&p.id) {
        return Err("Nieprawidłowy identyfikator propozycji".into());
    }
    if p.items.is_empty() {
        return Err("Propozycja jest pusta".into());
    }
    write_atomic(&dir().join(format!("{}.json", p.id)), &json(p)?)
}
/// Użytkownik przyjął albo odrzucił; `outcome` trafia do dziennika i do agenta przy następnym pytaniu.
pub fn close(id: &str, outcome: &str) {
    if !id_ok(id) {
        return;
    }
    let p = dir().join(format!("{id}.json"));
    let Some(x) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Proposal>(&b).ok()) else { return };
    let c = Closed { id: id.into(), who: x.who, outcome: clean(outcome, 500), when: now() };
    // najpierw decyzja, potem usunięcie: przerwanie w połowie nie gubi odpowiedzi dla agenta
    if let Ok(b) = json(&c) {
        let _ = write_atomic(&closed_dir().join(format!("{id}.json")), &b);
    }
    let _ = retry(|| std::fs::remove_file(&p));
    log(&c.who, &format!("propozycja {id}: {}", c.outcome), false);
    // identyfikatory zaczynają się od czasu, więc kolejność nazw to kolejność powstania
    let mut old: Vec<_> = std::fs::read_dir(closed_dir()).into_iter().flatten().flatten().map(|e| e.path()).collect();
    old.sort();
    for f in old.iter().take(old.len().saturating_sub(CLOSED_KEEP)) {
        let _ = std::fs::remove_file(f);
    }
}
/// Decyzja użytkownika, jeśli już zapadła.
pub fn closed(id: &str) -> Option<Closed> {
    if !id_ok(id) {
        return None;
    }
    serde_json::from_slice(&retry(|| std::fs::read(closed_dir().join(format!("{id}.json")))).ok()?).ok()
}

/// Ostatnie decyzje w sprawie propozycji agenta `who`, najnowsza pierwsza.
pub fn recent_closed(who: &str, n: usize) -> Vec<Closed> {
    let mut f: Vec<_> = std::fs::read_dir(closed_dir()).into_iter().flatten().flatten().map(|e| e.path()).collect();
    f.sort();
    f.iter().rev().filter_map(|p| closed(p.file_stem()?.to_str()?)).filter(|c| c.who == who).take(n).collect()
}

/// Dopisuje wiersz dziennika. Błąd zapisu jest pomijany: dziennik nie może zatrzymać pracy.
pub fn log(who: &str, text: &str, error: bool) {
    let l = LogLine { when: now(), who: clean(who, 64), text: clean(text, 400), error };
    let _ = (|| -> io::Result<()> {
        // blokada między procesami, żeby przycinanie nie zgubiło cudzego wpisu; zwalnia się z zamknięciem pliku
        let lock = std::fs::File::create(data_dir().join("dziennik.lock"))?;
        lock.lock()?;
        let p = log_path();
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p)?;
        f.write_all((serde_json::to_string(&l)? + "\n").as_bytes())?;
        let big = f.metadata()?.len() > LOG_MAX;
        drop(f);
        if big {
            let s = String::from_utf8_lossy(&std::fs::read(&p)?).into_owned();
            let v: Vec<&str> = s.lines().collect();
            let _ = write_atomic(&p, (v[v.len().saturating_sub(LOG_KEEP)..].join("\n") + "\n").as_bytes());
        }
        Ok(())
    })();
}
fn log_path() -> PathBuf {
    data_dir().join("dziennik.jsonl")
}
/// Ostatnie `n` wpisów, najstarszy pierwszy.
pub fn log_tail(n: usize) -> Vec<LogLine> {
    let b = retry(|| std::fs::read(log_path())).unwrap_or_default();
    let mut v: Vec<LogLine> =
        String::from_utf8_lossy(&b).lines().rev().filter_map(|l| serde_json::from_str(l).ok()).take(n).collect();
    v.reverse();
    v
}

#[cfg(test)]
mod t {
    use super::*;
    use px_plan::Kind;
    /// Jeden test, bo PIXTREE_HOME jest wspólne dla całego procesu.
    #[test]
    fn round_trips() {
        let home = std::env::temp_dir().join(format!("px-agent-lib-{}", std::process::id()));
        std::env::set_var("PIXTREE_HOME", &home);

        assert_eq!(config(), Config::default());
        let c = Config { access: Access::SearchOnly, paused: true, blocked: vec!["Zły agent".into()] };
        set_config(&c).unwrap();
        assert_eq!(config(), c);
        std::fs::write(home.join("config.json"), "{zepsute").unwrap();
        assert_eq!(config().access, Access::Off, "uszkodzony plik nie może dać pełnego dostępu");

        assert!(proposals().is_empty());
        let item = Item {
            op: Op { kind: Kind::Delete, src: "C:\\x\\ą".into(), dst: String::new(), task: String::new() },
            size: 5,
            why: "stare".into(),
        };
        let p = |id: &str, when| Proposal {
            id: id.into(),
            who: "Codex".into(),
            reason: "r".into(),
            when,
            items: vec![item.clone()],
        };
        let (a, b) = (p(&new_id(), 20), p(&new_id(), 10));
        submit(&a).unwrap();
        submit(&b).unwrap();
        assert_eq!(proposals(), [b.clone(), a.clone()]);
        std::fs::write(dir().join("zepsuty.json"), "{").unwrap();
        std::fs::write(dir().join("inna.json"), serde_json::to_vec(&a).unwrap()).unwrap();
        assert_eq!(proposals().len(), 2);
        assert!(submit(&p("..\\..\\x", 1)).is_err() && submit(&Proposal { items: vec![], ..a.clone() }).is_err());
        close("..\\config", "x");
        close(&a.id, "odrzucone");
        assert_eq!(proposals(), [b]);
        assert_eq!(closed(&a.id).unwrap().outcome, "odrzucone");
        assert_eq!((recent_closed("Codex", 9).len(), recent_closed("inny", 9).len()), (1, 0));
        assert!(closed("nie-ma").is_none());

        let last = log_tail(1).remove(0);
        assert!(last.who == "Codex" && last.text.contains("odrzucone") && !last.error);
        std::thread::scope(|s| {
            for i in 0..4 {
                s.spawn(move || {
                    for j in 0..700 {
                        log("w\u{202e}ą\n", &format!("{i}/{j} {}", "x".repeat(300)), true)
                    }
                });
            }
        });
        let v = log_tail(usize::MAX);
        assert!(v.len() >= LOG_KEEP && std::fs::metadata(log_path()).unwrap().len() <= LOG_MAX + 1000, "{}", v.len());
        assert!(v.iter().all(|l| l.who == "wą" || l.who == "Codex"));
        assert_eq!(clean("a\tb\r\nc", 9), "a b  c");
        assert_eq!(clean("abcdef", 4), "abc…");
        std::fs::remove_dir_all(home).unwrap();
    }
}
