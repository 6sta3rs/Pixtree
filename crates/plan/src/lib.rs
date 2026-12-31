//! Plan zmian, jego sprawdzanie i wykonanie, operacje "od razu" i historia.
//! `path` ścieżki i miejsca chronione, `plan` format i sprawdzanie, `run` wykonanie, `hist` historia i cofanie, `sys` Win32.
mod explorer;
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
    atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    Arc, Mutex,
};

pub use explorer::{in_explorer, mend_explorer, set_in_explorer};
pub use hist::history;
pub use path::{key, protected, real, set_protected};
pub use plan::{exists, follow, spare, Index, Ties};
#[doc(hidden)]
pub use run::LANES;
pub use run::{delete_forever, execute, measure, pack, recycle, unpack, Packed, Unpacked, EXT};
pub use undo::{undo, undo_brings, undo_paths};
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
/// Powód problemu, który czyta program: od niego zależą ponawianie i wybory w oknie.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Why {
    #[default]
    Other,
    /// pliku używa inny program
    Locked,
    /// oryginał zmienił się w trakcie
    Changed,
    Space,
    /// Kosz tego nie przyjmie
    Bin,
    /// cel już stoi
    Exists,
    /// źródła nie ma
    Gone,
    /// dysk nie odpowiada albo jest odłączony
    Drive,
    /// brak uprawnień, ochrona przed zapisem, antywirus
    Rights,
    /// plik jest tylko w chmurze
    Cloud,
    /// dysk docelowy nie przechowa tych danych
    Unfit,
    /// kopia różni się od oryginału
    Differs,
    /// usunięta tylko część
    Part,
    /// w folderze zostało coś z oryginału, który przeniosło wcześniejsze wykonanie
    Leftover,
    /// zła ścieżka
    Path,
    /// dwie operacje na jednym elemencie
    Twice,
    SameTarget,
    /// cel w usuwanym folderze
    Doomed,
    /// cel w przenoszonym folderze
    Inside,
    /// cel pod czymś, co jest plikiem
    UnderFile,
    /// operacje czekają na siebie nawzajem
    Loop,
    Protected,
    /// źródła nie ma, ale cel już stoi
    Arrived,
    /// cel zajmie coś, co przyjedzie z innym folderem, albo plik stojący w miejscu nowego folderu
    Taken,
    /// duplikat, którego kopia się zmieniła
    Duplicate,
    /// czeka na operację, która się nie wykona
    Held,
    /// nie ma nic do zrobienia
    Done,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub level: Level,
    pub why: Why,
    /// indeks operacji, jeśli dotyczy jednej; przy braku miejsca największa z tych, które mogą się nie zmieścić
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
    Failed(Why, String),
    Skipped,
}
#[derive(Default)]
pub struct Exec {
    pub total: AtomicU64,
    pub done: AtomicU64,
    pub files: AtomicU64,
    pub errors: AtomicU64,
    /// działa też w trakcie kopiowania i porównywania
    pub pause: Arc<AtomicBool>,
    /// trwające kopiowanie jest przerywane i sprzątane
    pub stop: Arc<AtomicBool>,
    /// bajty porównane z oryginałem (przy sumie kontrolnej)
    pub checked: AtomicU64,
    /// trwające operacje i ich własne liczniki; `done`, `files` i `checked` wyżej liczą tylko skończone, razem liczy je `now`
    pub lanes: Mutex<Vec<(usize, Arc<Exec>)>>,
    /// rozmiar i dysk każdej operacji, znane po starcie
    pub jobs: Mutex<Vec<Job>>,
    /// operacje, których nie wolno zacząć: powód ustalony przed wykonaniem, poza planem
    pub hold: Mutex<Vec<(usize, Why, String)>>,
    /// foldery utworzone po drodze; puste znikają na końcu
    pub(crate) made: Mutex<Vec<std::path::PathBuf>>,
    pub current: Mutex<String>,
    /// po tej kopii ten sam plan usuwa oryginał na stałe
    pub(crate) doomed: AtomicBool,
    /// wykonane przeniesienia po kolei: (operacja, skąd, dokąd); wpis pojawia się przed `Status::Done`
    pub went: Mutex<Vec<(usize, String, String)>>,
    pub status: Mutex<Vec<Status>>,
    /// (godzina HH:MM:SS, tekst, czy błąd)
    pub log: Mutex<Vec<(String, String, bool)>>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Job {
    pub bytes: u64,
    pub files: u64,
    /// najwolniejszy z używanych dysków; operacje z tą samą wartością się nim dzielą
    pub disk: String,
    pub delete: bool,
}
/// Stan jednej trwającej operacji.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lane {
    pub op: usize,
    pub done: u64,
    pub files: u64,
    pub checked: u64,
    pub current: String,
}
/// Suma skończonych i trwających operacji.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub done: u64,
    pub files: u64,
    pub checked: u64,
    pub lanes: Vec<Lane>,
}
impl Exec {
    /// Liczniki jednej operacji; pauza i stop wspólne.
    pub(crate) fn lane(&self) -> Exec {
        Exec { pause: self.pause.clone(), stop: self.stop.clone(), ..Default::default() }
    }
    pub fn now(&self) -> Now {
        let l = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        let n = |c: &AtomicU64| c.load(Relaxed);
        let lanes: Vec<Lane> = l
            .iter()
            .map(|(op, e)| Lane {
                op: *op,
                done: n(&e.done),
                files: n(&e.files),
                checked: n(&e.checked),
                current: e.current.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            })
            .collect();
        let sum = |c: &AtomicU64, f: fn(&Lane) -> u64| n(c) + lanes.iter().map(f).sum::<u64>();
        Now {
            done: sum(&self.done, |l| l.done),
            files: sum(&self.files, |l| l.files),
            checked: sum(&self.checked, |l| l.checked),
            lanes,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Report {
    pub done: usize,
    pub failed: Vec<(String, String)>,
    pub freed: u64,
    pub secs: f32,
    /// wpis w historii, który da się cofnąć (przeniesienia, Kosz i to, co zajęło miejsce usuniętego); kopie i usunięcia na stałe go nie mają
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
    /// co cofnięcie już oddało na stare miejsce
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub back: Vec<String>,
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
    /// kopia albo nowy folder w miejscu tego, co poszło do Kosza: (ścieżka, kiedy powstała, skąd kopia albo "")
    Made(String, u64, String),
}
