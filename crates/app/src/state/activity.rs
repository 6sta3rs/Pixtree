//! To, co właśnie trwa na ekranie: dymek, przeciąganie, edycja nazwy, plan, test dysku.
use crate::{model::*, state::*};
use eframe::egui::Pos2;
use px_core::Id;
use px_plan::Plan;
use px_tools::BenchProgress;
use std::sync::Arc;
use std::time::Instant;

/// Okno dodawania klucza API.
pub struct KeyDlg {
    pub prov: usize,
    pub key: String,
    /// wynik „Sprawdź”: liczba modeli albo błąd; None = jeszcze nie sprawdzony
    pub test: Option<Result<usize, String>>,
    pub busy: bool,
}
pub struct Import {
    pub name: String,
    pub plan: Plan,
    /// numery operacji bez źródła na dysku
    pub missing: Vec<usize>,
}
/// Usuwanie od razu: czeka w kolejce, aż skończy się poprzednie.
pub struct DelJob {
    pub ids: Vec<(u8, Id)>,
    pub paths: Vec<String>,
    pub forever: bool,
    pub epoch: u64,
    /// rozmiar i data każdego pliku na stronie duplikatów, sprawdzane tuż przed usunięciem
    pub was: Vec<(u64, u32)>,
    pub keep: Vec<(String, Vec<(String, u64, u32)>)>,
    pub label: String,
}
/// Usuwanie, które właśnie trwa (do stopki i do sprawdzania, czy coś już się usuwa).
pub struct DelNow {
    pub paths: Vec<String>,
    pub label: String,
    pub forever: bool,
    pub at: Instant,
    /// na co czekały usunięcia z planu, zanim cokolwiek zniknęło z dysku
    pub ties: px_plan::Ties,
}
pub enum Und {
    Plan(Plan),
    History(u64, Vec<(u8, Id)>),
}
pub struct Toast {
    pub title: String,
    pub text: String,
    pub btn: Option<(String, Cmd)>,
    pub until: Instant,
    pub err: bool,
}
pub enum Drag {
    Rows { keys: Vec<Key>, at: Pos2, live: bool },
    Pane { disk: u8 },
}
pub struct Edit {
    pub key: Key,
    pub view: u8,
    pub text: String,
    pub fresh: bool,
    /// pole uwagi dla agenta zamiast zmiany nazwy
    pub note: bool,
}
pub struct ExecJob {
    pub p: Arc<px_plan::Exec>,
    pub plan: Plan,
    pub start: Instant,
    pub report: Option<(px_plan::Report, f32)>,
    pub free: Vec<(u64, u64)>,
    pub o: px_plan::Opts,
    pub eta: crate::planning::eta::Eta,
    /// szacunek pokazany przed startem
    pub before: crate::planning::eta::Before,
    pub sizes: Vec<u64>,
    /// co zatrzymało część planu i co z tym zrobić
    pub cards: Vec<crate::planning::problems::Card>,
    /// to wykonanie zostało potem cofnięte
    pub undone: bool,
    pub(crate) saved: usize,
}
pub struct BenchJob {
    pub root: String,
    pub quick: bool,
    pub p: Arc<BenchProgress>,
    pub start: Instant,
    pub queue: Vec<String>,
}
