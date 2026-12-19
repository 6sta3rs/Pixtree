//! Plan zmian, jego sprawdzanie i wykonanie, operacje "od razu" i historia.
use px_core::Tree;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{atomic::{AtomicBool, AtomicU64}, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind { Move, Copy, Rename, Delete, NewDir }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Op { pub kind: Kind, /// pełna ścieżka; dla NewDir tworzony folder
    pub src: String, /// puste dla Delete i NewDir
    pub dst: String, pub task: String }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan { pub ops: Vec<Op>, /// (id, tytuł)
    pub tasks: Vec<(String, String)> }
#[derive(Clone, Debug, PartialEq)]
pub enum State<'a> {
    None,
    /// trafi pod tę ścieżkę (pełna, także dla plików wewnątrz przenoszonego folderu)
    Move(String, &'a Op), Copy(String, &'a Op), Rename(String, &'a Op), Delete(&'a Op),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Level { Error, Warn }
#[derive(Clone, Debug, PartialEq)]
pub struct Issue { pub level: Level, /// indeks operacji, jeśli dotyczy jednej
    pub op: Option<usize>, pub title: String, pub text: String }

impl Plan {
    pub fn parse(_text: &str, _base: &Path) -> Result<Plan, String> { Ok(Plan::default()) }
    pub fn to_text(&self) -> String { String::new() }
    pub fn load(_p: &Path) -> Result<Plan, String> { Ok(Plan::default()) }
    pub fn save(&self, _p: &Path) -> Result<(), String> { Ok(()) }
    /// Dodaje albo zastępuje operację na tej samej ścieżce; operacje wewnątrz usuwanego folderu znikają.
    pub fn add(&mut self, op: Op) -> Result<(), String> { self.ops.push(op); Ok(()) }
    pub fn remove(&mut self, _path: &str) {}
    /// Stan ścieżki w planie: najdłuższy pasujący prefiks wygrywa.
    pub fn state(&self, _path: &str) -> State<'_> { State::None }
    pub fn validate(&self, _trees: &[&Tree]) -> Vec<Issue> { vec![] }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opts { /// suma kontrolna zamiast samego rozmiaru
    pub hash: bool, /// usuwanie z planu na stałe zamiast do Kosza
    pub permanent: bool }
#[derive(Clone, Debug, PartialEq)]
pub enum Status { Waiting, Running, Done, Failed(String), Skipped }
#[derive(Default)]
pub struct Exec {
    pub total: AtomicU64, pub done: AtomicU64, pub files: AtomicU64, pub errors: AtomicU64,
    pub pause: AtomicBool, /// po bieżącej operacji
    pub stop: AtomicBool,
    pub current: Mutex<String>, pub status: Mutex<Vec<Status>>,
    /// (godzina HH:MM:SS, tekst, czy błąd)
    pub log: Mutex<Vec<(String, String, bool)>>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Report { pub done: usize, pub failed: Vec<(String, String)>, pub freed: u64, pub secs: f32 }
/// Najpierw kopia, potem sprawdzenie, dopiero potem usunięcie oryginału. Błąd jednej operacji nie przerywa reszty.
pub fn execute(_plan: &Plan, _o: Opts, _p: &Exec) -> Report { Report::default() }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry { pub id: u64, /// sekundy od 1970
    pub when: u64, /// "Ty" albo "Agent: nazwa"
    pub who: String, pub text: String, pub freed: u64, pub undo: Undo }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Undo { Nothing, Impossible, Undone, /// (gdzie jest teraz, skąd przyszło)
    MoveBack(Vec<(String, String)>), /// oryginalne ścieżki w Koszu
    Restore(Vec<String>) }
pub fn history() -> Vec<Entry> { vec![] }
pub fn undo(_id: u64) -> Result<(), String> { Ok(()) }

/// Powód, dla którego ścieżki nie wolno usuwać ani przenosić (system, pliki programu).
pub fn protected(_path: &str, _extra: &[String]) -> Option<String> { None }
pub fn recycle(_paths: &[String], _who: &str) -> Result<(), String> { Ok(()) }
pub fn delete_forever(_paths: &[String], _who: &str) -> Result<(), String> { Ok(()) }
pub fn open(_path: &str) -> Result<(), String> { Ok(()) }
pub fn show_in_explorer(_path: &str) -> Result<(), String> { Ok(()) }
pub fn open_terminal(_dir: &str) -> Result<(), String> { Ok(()) }
pub fn properties(_path: &str) -> Result<(), String> { Ok(()) }
