//! Stan programu: to, co okno pamięta między klatkami. Rysowanie jest w pozostałych modułach.
mod activity;
mod disk;
mod disks;
mod page;
mod paths;
mod selection;
mod settings;
mod startup;
mod view;

pub use activity::*;
pub use disk::*;
pub use page::*;
pub use paths::*;
pub use settings::*;
pub use view::*;

use crate::system::update;
use crate::{commands::*, model::*, widgets::*, work::*};
use crate::{menu::Menu, panes::Lay};
use eframe::egui::Context;
use px_core::Id;
use px_plan::Plan;
use px_tools::{DupProgress, TypeRow};
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Arc};
use std::time::Instant;
use std::{cell::RefCell, rc::Rc};

pub const ST_L: u8 = 200;
pub const ST_R: u8 = 201;

pub struct App {
    pub s: Settings,
    /// pakowanie albo rozpakowywanie, które trwa lub właśnie się skończyło
    pub(crate) arc: Option<crate::archive::Archive>,
    pub(crate) saved_json: String,
    pub disks: Vec<Disk>,
    pub trees: Trees,
    pub views: HashMap<u8, View>,
    pub focus: u8,
    pub lay: Option<Lay>,
    pub solo: Option<u8>,
    pub plan: Plan,
    /// wszystkie zapisane plany; otwarty to `lib.active`
    pub lib: crate::planning::library::Library,
    pub plans_open: bool,
    /// zmiana nazwy planu w okienku: (id, tekst)
    pub plan_name: Option<(String, String)>,
    /// wczytany plan czeka na decyzję, bo części plików już nie ma
    pub import: Option<Import>,
    /// połączenia AI; None = jeszcze nie sprawdzone
    pub ai: Option<px_agent::ai::Status>,
    pub ai_checking: bool,
    pub chat_open: bool,
    /// folder, o którym jest rozmowa
    pub chat_at: Option<String>,
    pub chat_text: String,
    /// pole czatu ma dostać kursor w najbliższej klatce
    pub(crate) chat_focus: bool,
    /// w ostatniej klatce kursor był w polu czatu
    pub(crate) chat_typing: bool,
    /// uwaga, na którą AI właśnie odpowiada
    pub chat_busy: Option<String>,
    pub key_dlg: Option<KeyDlg>,
    pub ov: Overlay,
    pub rev: u64,
    pub(crate) trev: u64,
    pub(crate) dirty: bool,
    /// Po wczytaniu planu: rozwinąć drzewa do zmienianych folderów, gdy skan będzie gotowy.
    pub(crate) plan_reveal: bool,
    pub issues: Vec<px_plan::Issue>,
    pub checking: bool,
    /// na co czekają usunięcia z planu, policzone razem z `issues`
    pub(crate) ties: px_plan::Ties,
    /// usunięcia wycofane z planu przez trwające cofanie; powie o nich dymek na końcu
    pub(crate) spared: Vec<px_plan::Op>,
    /// problemy z `issues` razem z wyborami
    pub cards: Vec<crate::planning::problems::Card>,
    /// zlecony start planu czeka na koniec skanu, sprawdzania albo usuwania: (plan, ile operacji już wtedy stało)
    pub(crate) waiting: Option<(Plan, usize)>,
    /// polecenie, które czeka na drugie, potwierdzające kliknięcie
    pub sure: Option<(Cmd, Instant)>,
    /// rozmiary na dysku dla pytań o usunięcie na stałe: (numer liczenia, ścieżka i wynik)
    #[allow(clippy::type_complexity)]
    pub(crate) sizes: (u64, HashMap<String, Option<(u64, u64)>>),
    /// naprawę wybrano z klawiatury: po nowym sprawdzeniu fokus wraca na pierwszy problem
    pub(crate) refocus: bool,
    /// operacja, dla której otwarte jest okno wyboru
    pub(crate) fixing: Option<px_plan::Op>,
    pub page: Page,
    pub prev: Page,
    pub menu: Option<Menu>,
    pub cmds: Vec<Cmd>,
    pub toast: Option<Toast>,
    pub query: String,
    pub(crate) qold: String,
    pub(crate) qwhen: Option<Instant>,
    pub(crate) qseq: u64,
    pub qerr: Option<String>,
    pub qmode: u8,
    pub hits: Option<Hits>,
    pub qfocus: bool,
    /// Enter w polu szukania czeka na wynik dla całego wpisanego tekstu
    pub(crate) qenter: bool,
    /// numer szukania, z którego są `hits` albo `qerr`
    pub(crate) qdone: u64,
    pub hit_at: usize,
    pub drag: Option<Drag>,
    pub hover: Option<Key>,
    pub edit: Option<Edit>,
    pub undo: Vec<Und>,
    /// ostatnie Ctrl+Z cofnęło zmianę planu: następne nie może po cichu ruszyć plików
    pub(crate) undid: bool,
    pub agents_open: bool,
    pub props: Vec<px_agent::Proposal>,
    /// uwagi użytkownika dla agentów (uwagi.json)
    pub notes: Vec<px_agent::Note>,
    pub alog: Vec<px_agent::LogLine>,
    pub acfg: px_agent::Config,
    pub picks: HashMap<String, HashSet<usize>>,
    pub(crate) polled: Instant,
    pub exec: Option<ExecJob>,
    pub bench: Option<BenchJob>,
    pub bquick: bool,
    pub dups: Option<(u8, Vec<Vec<Id>>)>,
    pub dupjob: Option<(u8, Arc<DupProgress>)>,
    pub dupsel: HashSet<Id>,
    pub types: Option<(u64, u8, Vec<TypeRow>, Vec<Id>)>,
    pub(crate) types_job: Option<(u64, u8)>,
    pub start_sel: HashSet<String>,
    pub start_mode: u8,
    pub hist: Vec<px_plan::Entry>,
    pub scroll: HashMap<&'static str, f32>,
    pub table_none: Vec<(String, u64)>,
    pub map_full: bool,
    pub settings_tab: u8,
    pub hold: f32,
    pub tx: mpsc::Sender<Msg>,
    pub(crate) rx: mpsc::Receiver<Msg>,
    pub ctx: Context,
    pub(crate) drives_at: Instant,
    pub(crate) drives_busy: bool,
    pub admin: bool,
    pub script: Option<crate::system::script::Script>,
    pub fs_seen: bool,
    /// rośnie przy każdej podmianie drzewa: stare numery węzłów przestają wtedy być ważne
    pub upd: update::State,
    pub(crate) epoch: u64,
    pub deleting: bool,
    pub(crate) del_now: Option<DelNow>,
    pub(crate) del_queue: std::collections::VecDeque<DelJob>,
    pub boot: Option<Vec<String>>,
    pub(crate) held: Vec<Key>,
    pub(crate) cache: RefCell<Cache>,
}
/// Policzone raz, a nie w każdej klatce: wybrane wiersze z sumami i powody ochrony.
#[derive(Default)]
pub(crate) struct Cache {
    pub(crate) key: Option<(bool, u8, u64, Option<Key>, u64)>,
    pub(crate) list: Rc<Vec<Key>>,
    pub(crate) sum: (u64, u64),
    pub(crate) prot: HashMap<(u8, Id), Option<String>>,
}
