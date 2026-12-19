//! Propozycje oczekujące i zamknięte.
use crate::{
    clean,
    files::{closed_dir, dir, id_ok, json, retry, write_atomic},
    log, now, same_agent, Closed, Proposal,
};
use px_core::{tr, trf};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

const CLOSED_KEEP: usize = 200;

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
        return Err(tr!("Nieprawidłowy identyfikator propozycji", "Invalid proposal id").into());
    }
    if p.items.is_empty() {
        return Err(tr!("Propozycja jest pusta", "The proposal is empty").into());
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
    log(&c.who, &trf!("propozycja {id}: {}", "proposal {id}: {}", c.outcome), false);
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
    f.iter()
        .rev()
        .filter_map(|p| closed(p.file_stem()?.to_str()?))
        .filter(|c| same_agent(&c.who, who))
        .take(n)
        .collect()
}
