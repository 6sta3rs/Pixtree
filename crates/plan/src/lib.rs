//! Plan zmian, jego sprawdzanie i wykonanie, operacje "od razu" i historia.
//! `path` ścieżki i miejsca chronione, `plan` format i sprawdzanie, `run` wykonanie, `hist` historia i cofanie, `sys` Win32.
mod hist;
mod path;
mod plan;
mod run;
mod sys;
#[cfg(test)]
mod tests;
mod undo;
mod verbs;

use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, AtomicU64},
    Mutex,
};

pub use hist::history;
pub use path::{protected, set_protected};
pub use plan::{exists, follow, Index};
pub use run::{delete_forever, execute, recycle};
pub use undo::undo;
pub use verbs::{open, open_recycle_bin, open_terminal, properties, show_in_explorer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Move,
    Copy,
    Rename,
    Delete,
    NewDir,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Op {
    pub kind: Kind,
    /// pełna ścieżka; dla NewDir tworzony folder
    pub src: String,
    /// puste dla Delete i NewDir
    pub dst: String,
    pub task: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub ops: Vec<Op>,
    /// (id, tytuł)
    pub tasks: Vec<(String, String)>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum State<'a> {
    None,
    /// trafi pod tę ścieżkę (pełna, także dla plików wewnątrz przenoszonego folderu)
    Move(String, &'a Op),
    Copy(String, &'a Op),
    Rename(String, &'a Op),
    Delete(&'a Op),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Level {
    Error,
    Warn,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub level: Level,
    /// indeks operacji, jeśli dotyczy jednej
    pub op: Option<usize>,
    pub title: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opts {
    /// porównanie całej zawartości zamiast samego rozmiaru
    pub hash: bool,
    /// usuwanie z planu na stałe zamiast do Kosza
    pub permanent: bool,
}
/// Operacja zatrzymana w trakcie kończy jako Skipped (oryginał nietknięty).
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Waiting,
    Running,
    Done,
    Failed(String),
    Skipped,
}
#[derive(Default)]
pub struct Exec {
    pub total: AtomicU64,
    pub done: AtomicU64,
    pub files: AtomicU64,
    pub errors: AtomicU64,
    /// działa też w trakcie kopiowania i porównywania
    pub pause: AtomicBool,
    /// trwające kopiowanie jest przerywane i sprzątane
    pub stop: AtomicBool,
    pub current: Mutex<String>,
    /// wykonane przeniesienia po kolei: (operacja, skąd, dokąd); wpis pojawia się przed `Status::Done`
    pub went: Mutex<Vec<(usize, String, String)>>,
    pub status: Mutex<Vec<Status>>,
    /// (godzina HH:MM:SS, tekst, czy błąd)
    pub log: Mutex<Vec<(String, String, bool)>>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Report {
    pub done: usize,
    pub failed: Vec<(String, String)>,
    pub freed: u64,
    pub secs: f32,
    /// wpis w historii, który da się cofnąć (przeniesienia i Kosz); kopie i usunięcia na stałe go nie mają
    #[serde(default)]
    pub id: Option<u64>,
}

/// Wynik `recycle` i `delete_forever`, prawdziwy także po częściowym niepowodzeniu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Removed {
    /// dla każdej podanej ścieżki: czy naprawdę już jej nie ma
    pub gone: Vec<bool>,
    /// wpis w historii, jeśli jest co cofnąć
    pub id: Option<u64>,
    pub err: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    /// sekundy od 1970
    pub when: u64,
    /// "Ty" albo "Agent: nazwa"
    pub who: String,
    pub text: String,
    pub freed: u64,
    pub undo: Undo,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Undo {
    Nothing,
    Impossible,
    Undone,
    /// kroki w kolejności wykonania; cofane od ostatniego
    Steps(Vec<Step>),
    /// starsze wpisy: (gdzie jest teraz, skąd przyszło), w kolejności wykonania
    MoveBack(Vec<(String, String)>),
    /// starsze wpisy: oryginalne ścieżki w Koszu
    Restore(Vec<String>),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Step {
    /// (gdzie jest teraz, skąd przyszło)
    Back(String, String),
    /// (oryginalna ścieżka, początek i koniec usuwania w sekundach od 1970)
    Bin(String, u64, u64),
}
