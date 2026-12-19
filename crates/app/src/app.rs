//! Stan programu, praca w tle i polecenia. Rysowanie jest w pozostałych modułach.
use crate::{kit, layout::Lay, map::MapState, menu::Menu, rows::*, update};
use eframe::egui::{self, Context, Pos2, Rect};
use px_core::{fmt_size, inside, plural, Id, Tree, ROOT};
use px_plan::{Kind, Op, Plan};
use px_scan::{Drive, Mode, Progress};
use px_tools::{BenchProgress, BenchResult, DupProgress, TypeRow};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{atomic::Ordering::Relaxed, mpsc, Arc};
use std::time::Instant;
use std::{cell::RefCell, rc::Rc};

pub const ST_L: u8 = 200;
pub const ST_R: u8 = 201;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub dense: u8,
    pub plan_pos: u8,
    pub plan_open: bool,
    pub tri: bool,
    pub soft: bool,
    pub new_disk: u8,
    pub map_start: u8,
    pub map_open: bool,
    pub map_h: f32,
    pub map_plan: bool,
    /// kolumny przeciągnięte myszą, osobno dla każdego dysku: o ile px szersze niż domyślnie (Folder, Udział, Rozmiar, Pliki)
    pub cols: HashMap<String, [f32; 4]>,
    /// 0 pytaj, 1 szybki, 2 zwykły
    pub scan: u8,
    /// Del: 0 do Kosza, 1 do planu
    pub del_key: u8,
    pub hash: bool,
    pub permanent: bool,
    pub protect: Vec<String>,
    pub rules: Vec<(String, String)>,
    pub folders: Vec<String>,
    pub shown: Vec<String>,
    pub lay: Option<Lay>,
    /// duplikaty w planie: (ścieżka, rozmiar, data) i kopie, z których jedna musi zostać
    #[allow(clippy::type_complexity)]
    pub guard: Vec<((String, u64, u32), Vec<(String, u64, u32)>)>,
    pub bench: HashMap<String, Vec<BenchResult>>,
    pub known: Vec<String>,
    pub size: (f32, f32),
    pub update_check: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            dense: 0,
            plan_pos: 3,
            plan_open: true,
            tri: false,
            soft: false,
            new_disk: 0,
            map_start: 0,
            map_open: false,
            map_h: 0.42,
            map_plan: false,
            cols: HashMap::new(),
            scan: 0,
            del_key: 0,
            hash: true,
            permanent: false,
            protect: vec![],
            rules: vec![],
            folders: vec![],
            shown: vec![],
            lay: None,
            guard: vec![],
            bench: HashMap::new(),
            known: vec![],
            size: (1440.0, 900.0),
            update_check: true,
        }
    }
}
impl Settings {
    fn path() -> std::path::PathBuf {
        px_core::data_dir().join("okno.json")
    }
    pub fn load() -> Self {
        std::fs::read(Self::path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        let t = Self::path().with_extension("tmp");
        if std::fs::write(&t, serde_json::to_vec_pretty(self).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(t, Self::path());
        }
    }
}

pub struct Job {
    pub p: Arc<Progress>,
    pub mode: Mode,
    pub start: Instant,
    pub load: bool,
}
pub struct Disk {
    pub d: Drive,
    pub job: Option<Job>,
    pub err: Option<String>,
    pub map: MapState,
    pub stale: bool,
    pub gone: bool,
    pub snap: bool,
}
impl Disk {
    /// "C:", a dla dodanego folderu jego nazwa
    pub fn letter(&self) -> String {
        let r = self.d.root.trim_end_matches('\\');
        if r.len() > 2 { r.rsplit('\\').next().unwrap_or(r) } else { r }.to_string()
    }
    /// "C: Dysk lokalny"
    pub fn title(&self) -> String {
        if self.d.root.len() > 3 {
            return tail(&short(&self.d.root), 26);
        }
        let l = if !self.d.label.is_empty() {
            &self.d.label
        } else if self.d.network {
            "Dysk sieciowy"
        } else if self.d.removable {
            "Dysk wymienny"
        } else {
            "Dysk lokalny"
        };
        format!("{} {l}", self.letter())
    }
    pub fn kind(&self) -> String {
        let s = match self.d.spinning {
            Some(true) => "talerzowy",
            Some(false) => "SSD",
            None => "",
        };
        match (s, self.d.bus.as_str()) {
            ("", b) => b.to_string(),
            (s, "") => s.to_string(),
            ("talerzowy", b) => format!("talerzowy, przez {b}"),
            (s, b) => format!("{s}, {b}"),
        }
    }
}
#[derive(Default)]
pub struct View {
    pub open: HashSet<Key>,
    pub full: HashSet<Key>,
    pub sel: HashSet<Key>,
    pub active: Option<Key>,
    pub anchor: Option<Key>,
    pub scroll: f32,
    pub rows: Vec<Row>,
    pub sort: Sort,
    pub asc: bool,
    pub rev: u64,
    pub pos: HashMap<Key, f32>,
    pub rect: Rect2,
    pub reveal: bool,
    /// co było rozwinięte przed szukaniem
    pub saved: Option<HashSet<Key>>,
}
#[derive(Clone, Copy)]
pub struct Rect2(pub Rect);
impl Default for Rect2 {
    fn default() -> Self {
        Rect2(Rect::NOTHING)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Start,
    Tree,
    Struct,
    Table,
    Types,
    Dups,
    Review,
    Exec,
    Result,
    History,
    Bench,
    Settings,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Scan,
    Move,
    Copy,
    PlanLoad,
    PlanSave,
    Csv,
    Report,
    Rule(usize),
}
pub enum Msg {
    Drives(Vec<Drive>),
    Scan(String, bool, Result<Arc<Tree>, String>),
    Hits(u64, Result<Hits, String>),
    Types(u64, Vec<TypeRow>, Vec<Id>),
    Dups(Arc<DupProgress>, Vec<Vec<Id>>),
    /// (wersja drzew, węzły, ścieżki, na stałe, wynik)
    Deleted(u64, Vec<(u8, Id)>, Vec<String>, bool, px_plan::Removed),
    NeedFull(String, bool),
    Exec(Plan, px_plan::Report, Vec<(u8, Arc<Tree>)>),
    Bench(String, Result<BenchResult, String>),
    Picked(Pick, std::path::PathBuf),
    Note(String, bool),
    Undone(u64, u64, Vec<(u8, Id)>, Result<(), String>),
    Admin(Result<(), String>),
    Issues(u64, Vec<px_plan::Issue>),
    /// (sprawdzenie ciche, przy starcie; wynik)
    Update(bool, Result<Option<update::Release>, String>),
    Installed(u32, Result<(), String>),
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
}
pub struct ExecJob {
    pub p: Arc<px_plan::Exec>,
    pub plan: Plan,
    pub start: Instant,
    pub report: Option<(px_plan::Report, f32)>,
    pub free: Vec<(u64, u64)>,
    pub speed: Vec<(f32, u64)>,
    saved: usize,
}
pub struct BenchJob {
    pub root: String,
    pub quick: bool,
    pub p: Arc<BenchProgress>,
    pub start: Instant,
    pub queue: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Page(Page),
    Back,
    Scan(u8, Option<bool>),
    ScanShown(Option<bool>),
    StopScan(u8),
    PickDialog(Pick),
    LoadSnap(u8),
    Quit,
    Refresh,
    Toggle(u8),
    Only(u8),
    Columns,
    SwapLay(u8, u8, u8),
    ResetLay,
    Open,
    Explorer,
    Terminal,
    CopyPath,
    Props,
    Protect,
    Recycle,
    Forever,
    ExplorerPath(String),
    RecycleBin,
    PlanTo(Kind, String),
    PlanDrop(String),
    PlanDel,
    PlanRemove,
    Rename,
    NewDir(Option<Key>),
    Undo,
    PlanClear,
    PlanCheck,
    Junk,
    Execute,
    Retry,
    SkipFailed,
    HistUndo(u64),
    Map,
    MapFull,
    MapZoom(u8, Id),
    MapUp,
    Reveal(Key),
    Dense(u8),
    PlanPanel,
    Agents,
    Bench(Vec<String>, bool),
    BenchStop,
    Search(String),
    SelectHits,
    ClearSel,
    Accept(String, Vec<usize>),
    Reject(String),
    Block(String),
    PauseAgents,
    DupScan,
    DupSelect,
    DragTo(Vec<Key>, Key),
    SetDisk(usize, String),
    UnknownOp,
    Updates,
    CheckUpdate,
    InstallUpdate,
    Restart,
}

pub struct App {
    pub s: Settings,
    saved_json: String,
    pub disks: Vec<Disk>,
    pub trees: Trees,
    pub views: HashMap<u8, View>,
    pub focus: u8,
    pub lay: Option<Lay>,
    pub solo: Option<u8>,
    pub plan: Plan,
    pub ov: Overlay,
    pub rev: u64,
    trev: u64,
    dirty: bool,
    pub issues: Vec<px_plan::Issue>,
    pub checking: bool,
    pub page: Page,
    pub prev: Page,
    pub menu: Option<Menu>,
    pub cmds: Vec<Cmd>,
    pub toast: Option<Toast>,
    pub query: String,
    qold: String,
    qwhen: Option<Instant>,
    qseq: u64,
    pub qerr: Option<String>,
    pub qmode: u8,
    pub hits: Option<Hits>,
    pub qfocus: bool,
    pub hit_at: usize,
    pub drag: Option<Drag>,
    pub hover: Option<Key>,
    pub edit: Option<Edit>,
    pub undo: Vec<Und>,
    pub agents_open: bool,
    pub props: Vec<px_agent::Proposal>,
    pub alog: Vec<px_agent::LogLine>,
    pub acfg: px_agent::Config,
    pub picks: HashMap<String, HashSet<usize>>,
    polled: Instant,
    pub exec: Option<ExecJob>,
    pub bench: Option<BenchJob>,
    pub bquick: bool,
    pub dups: Option<(u8, Vec<Vec<Id>>)>,
    pub dupjob: Option<(u8, Arc<DupProgress>)>,
    pub dupsel: HashSet<Id>,
    pub types: Option<(u64, u8, Vec<TypeRow>, Vec<Id>)>,
    types_job: Option<(u64, u8)>,
    pub start_sel: HashSet<String>,
    pub start_mode: u8,
    pub hist: Vec<px_plan::Entry>,
    pub scroll: HashMap<&'static str, f32>,
    pub table_none: Vec<(String, u64)>,
    pub map_full: bool,
    pub settings_tab: u8,
    pub hold: f32,
    pub tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    pub ctx: Context,
    drives_at: Instant,
    drives_busy: bool,
    pub admin: bool,
    pub script: Option<crate::script::Script>,
    pub fs_seen: bool,
    /// rośnie przy każdej podmianie drzewa: stare numery węzłów przestają wtedy być ważne
    pub upd: update::State,
    epoch: u64,
    pub deleting: bool,
    pub boot: Option<Vec<String>>,
    held: Vec<Key>,
    cache: RefCell<Cache>,
}
/// Policzone raz, a nie w każdej klatce: wybrane wiersze z sumami i powody ochrony.
#[derive(Default)]
struct Cache {
    key: Option<(bool, u8, u64, Option<Key>, u64)>,
    list: Rc<Vec<Key>>,
    sum: (u64, u64),
    prot: HashMap<(u8, Id), Option<String>>,
}

pub fn home() -> String {
    std::env::var("USERPROFILE").unwrap_or_default()
}
/// "C:\Users\ja\Desktop" -> "~\Desktop"
pub fn short(p: &str) -> String {
    let h = home();
    if !h.is_empty() && inside(p, &h) && p.len() > h.len() {
        format!("~{}", &p[h.len()..])
    } else {
        p.to_string()
    }
}
/// Koniec ścieżki jest ważniejszy niż początek: "C:…\Web\CMS"
pub fn tail(p: &str, max: usize) -> String {
    if p.chars().count() <= max {
        return p.to_string();
    }
    let parts: Vec<&str> = p.split('\\').collect();
    let mut t = parts.last().unwrap_or(&"").to_string();
    for c in parts.iter().skip(1).rev().skip(1) {
        if t.chars().count() + c.chars().count() + parts[0].len() + 3 > max {
            break;
        }
        t = format!("{c}\\{t}");
    }
    format!("{}…\\{t}", parts[0])
}
/// Gdzie kładziemy plik testowy: na dysku systemowym bez administratora zostaje tylko folder użytkownika.
pub fn bench_dir(root: &str, admin: bool) -> String {
    let t = std::env::temp_dir().to_string_lossy().to_string();
    if !admin && inside(&t, root) {
        t.trim_end_matches('\\').to_string() + "\\"
    } else {
        root.to_string()
    }
}
pub fn plan_file() -> std::path::PathBuf {
    px_core::data_dir().join("plan.filemap")
}

impl App {
    pub fn new(cc: &eframe::CreationContext, args: Vec<String>, script: Option<crate::script::Script>) -> Self {
        kit::fonts(&cc.egui_ctx);
        let s = Settings::load();
        let (tx, rx) = mpsc::channel();
        let mut a = App {
            saved_json: serde_json::to_string(&s).unwrap_or_default(),
            disks: vec![],
            trees: vec![],
            views: HashMap::new(),
            focus: 0,
            lay: None,
            solo: None,
            plan: Plan::load(&plan_file()).unwrap_or_default(),
            ov: Overlay::default(),
            rev: 1,
            trev: 0,
            dirty: true,
            issues: vec![],
            checking: false,
            page: Page::Start,
            prev: Page::Tree,
            menu: None,
            cmds: vec![],
            toast: None,
            query: String::new(),
            qold: String::new(),
            qwhen: None,
            qseq: 0,
            qerr: None,
            qmode: 0,
            hits: None,
            qfocus: false,
            hit_at: 0,
            drag: None,
            hover: None,
            edit: None,
            undo: vec![],
            agents_open: false,
            props: vec![],
            alog: vec![],
            acfg: px_agent::config(),
            picks: HashMap::new(),
            polled: Instant::now(),
            exec: None,
            bench: None,
            bquick: true,
            dups: None,
            dupjob: None,
            dupsel: HashSet::new(),
            types: None,
            types_job: None,
            start_sel: HashSet::new(),
            start_mode: 0,
            hist: vec![],
            scroll: HashMap::new(),
            table_none: vec![],
            map_full: false,
            settings_tab: 0,
            hold: 0.0,
            tx,
            rx,
            ctx: cc.egui_ctx.clone(),
            drives_at: Instant::now(),
            drives_busy: false,
            admin: px_scan::is_admin(),
            script,
            fs_seen: false,
            upd: Default::default(),
            epoch: 0,
            deleting: false,
            boot: None,
            held: vec![],
            cache: Default::default(),
            s,
        };
        a.boot = Some(args);
        px_plan::set_protected(a.s.protect.clone());
        a.start_mode = if a.s.scan == 2 { 1 } else { 0 };
        if a.s.map_start == 0 {
            a.s.map_open = false
        }
        // uśpiony dysk budzi się nawet 10 s, a okno ma być od razu
        a.refresh_drives();
        update::cleanup();
        if a.s.update_check && a.script.is_none() {
            a.check_update(true)
        }
        a
    }
    fn check_update(&mut self, quiet: bool) {
        use update::State::*;
        if matches!(self.upd, Checking | Installing(..) | Ready(_)) {
            return;
        }
        self.upd = Checking;
        self.bg(move || Msg::Update(quiet, update::check()));
    }
    /// Pierwsza lista dysków: wraca układ z poprzedniego razu albo rusza skan z argumentów.
    fn restore(&mut self, args: Vec<String>) {
        let a = self;
        for f in a.s.folders.clone() {
            a.add_folder(&f);
        }
        let mut it = args.iter();
        let (mut fast, mut scan, mut also) = (false, vec![], vec![]);
        while let Some(x) = it.next() {
            match x.as_str() {
                "--fast" => fast = true,
                "--scan" => scan.extend(it.next().cloned()),
                "--show" => also.extend(it.next().cloned()),
                p if std::path::Path::new(p).is_dir() => {
                    scan.extend(std::path::absolute(p).ok().map(|p| p.to_string_lossy().to_string()))
                }
                _ => {}
            }
        }
        let shown: Vec<u8> = a.s.shown.iter().filter_map(|r| a.disk(r)).collect();
        if !scan.is_empty() {
            for r in scan {
                let d = a.disk(&r).unwrap_or_else(|| a.add_folder(&r));
                a.show(d);
                if fast && a.admin {
                    a.start_scan(d, true)
                } else {
                    a.refresh(d, false)
                }
            }
            for r in also {
                if let Some(d) = a.disk(&r) {
                    let f = a.focus;
                    a.show(d);
                    a.need(d);
                    a.focus = f
                }
            }
            a.page = Page::Tree;
        } else if !shown.is_empty() && shown.iter().all(|&d| a.disks[d as usize].snap) {
            // poprzednio oglądane dyski wracają od razu z zapisanego skanu
            for &d in &shown {
                a.show(d);
                a.load_snap(d);
            }
            if let Some(l) = a.s.lay.clone() {
                if {
                    let mut v = l.leaves();
                    v.sort();
                    let mut w = shown.clone();
                    w.sort();
                    v == w
                } {
                    a.lay = Some(l)
                }
            }
            a.focus = shown[0];
            a.page = Page::Tree;
        }
        if let Some(d) = a.disks.first() {
            a.start_sel.insert(d.d.root.clone());
        }
    }

    // ---------- dyski ----------
    pub fn roots(&self) -> Vec<String> {
        self.disks.iter().map(|d| d.d.root.clone()).collect()
    }
    pub fn disk(&self, root: &str) -> Option<u8> {
        self.disks.iter().position(|d| px_core::norm(&d.d.root) == px_core::norm(root)).map(|i| i as u8)
    }
    fn push_disk(&mut self, d: Drive) -> u8 {
        let snap = px_core::store::snapshot_path(&d.root).exists();
        self.disks.push(Disk { d, job: None, err: None, map: MapState::default(), stale: false, gone: false, snap });
        self.trees.push(None);
        self.dirty = true;
        self.disks.len() as u8 - 1
    }
    fn set_drives(&mut self, v: Vec<Drive>, first: bool) {
        for d in &mut self.disks {
            if d.d.root.len() <= 3 {
                d.gone = !v.iter().any(|x| x.root == d.d.root)
            }
        }
        for d in v {
            let key = format!("{}{}", d.root, d.label);
            if !self.s.known.contains(&key) {
                self.s.known.push(key);
                if !first && !d.network {
                    let l = d.root.trim_end_matches('\\').to_string();
                    self.toast = Some(Toast {
                        title: format!("Nowy dysk {l} {}", d.label),
                        text: "Zmierzyć jego prędkość?".into(),
                        btn: Some(("Testuj".into(), Cmd::Bench(vec![d.root.clone()], true))),
                        until: Instant::now() + std::time::Duration::from_secs(15),
                        err: false,
                    });
                }
            }
            match self.disk(&d.root) {
                Some(i) => {
                    let x = &mut self.disks[i as usize];
                    if !first && (x.d.serial, &x.d.fs) != (d.serial, &d.fs) && x.d.total > 0 && d.total > 0 {
                        let root = d.root.clone();
                        x.d = d;
                        let v: Vec<u8> = (0..self.disks.len() as u8)
                            .filter(|&i| inside(&self.disks[i as usize].d.root, &root))
                            .collect();
                        for i in v {
                            if let Some(j) = self.disks[i as usize].job.take() {
                                j.p.cancel.store(true, Relaxed)
                            }
                            self.swapped(i);
                            self.trees[i as usize] = None;
                            self.disks[i as usize].snap = false
                        }
                    } else {
                        x.d = d
                    }
                }
                None => {
                    self.push_disk(d);
                }
            }
        }
        // dodane foldery biorą wolne miejsce ze swojego dysku
        for i in 0..self.disks.len() {
            if self.disks[i].d.root.len() > 3 {
                if let Some(p) = self
                    .disks
                    .iter()
                    .find(|x| x.d.root.len() == 3 && inside(&self.disks[i].d.root, &x.d.root))
                    .map(|x| (x.d.total, x.d.free))
                {
                    (self.disks[i].d.total, self.disks[i].d.free) = p
                }
            }
        }
    }
    pub fn add_folder(&mut self, p: &str) -> u8 {
        let p = p.trim_end_matches('\\').to_string();
        let p = if p.len() == 2 { p + "\\" } else { p };
        if p.len() > 3 && !self.s.folders.contains(&p) {
            self.s.folders.push(p.clone())
        }
        if let Some(d) = self.disk(&p) {
            return d;
        }
        let base = self
            .disks
            .iter()
            .find(|x| x.d.root.len() == 3 && inside(&p, &x.d.root))
            .map(|x| x.d.clone())
            .unwrap_or_default();
        self.push_disk(Drive { root: p, label: String::new(), ..base })
    }
    pub fn shown(&self) -> Vec<u8> {
        self.lay.as_ref().map(|l| l.leaves()).unwrap_or_default()
    }
    pub fn show(&mut self, d: u8) {
        if self.solo.is_some_and(|s| s != d) {
            self.solo = None
        }
        if self.shown().contains(&d) {
            self.focus = d;
            return;
        }
        self.lay = Some(match self.lay.take() {
            None => Lay::Leaf(d),
            Some(l) => l.add(d, self.s.new_disk == 1),
        });
        self.focus = d;
        self.solo = None;
        self.view(d).open.insert((d, RKey::Real(ROOT)));
    }
    pub fn hide(&mut self, d: u8) {
        if self.shown().len() < 2 {
            return;
        }
        self.lay = self.lay.take().and_then(|l| l.remove(d));
        self.solo = None;
        if self.focus == d {
            self.focus = self.shown()[0]
        }
    }
    pub fn view(&mut self, v: u8) -> &mut View {
        self.views.entry(v).or_default()
    }
    /// Dysk z aktywnego panelu.
    pub fn cur(&self) -> u8 {
        if self.focus < ST_L {
            return self.focus.min(self.disks.len().max(1) as u8 - 1);
        }
        self.views
            .get(&self.focus)
            .and_then(|v| v.active)
            .map(|k| k.0)
            .unwrap_or(self.shown().first().copied().unwrap_or(0))
    }
    /// Zmienia się tylko wtedy, gdy zmieniło się drzewo albo plan (nie samo rozwinięcie folderów).
    pub fn trev(&self) -> u64 {
        self.trev
    }
    pub fn cx(&self) -> Cx<'_> {
        Cx { trees: &self.trees, ov: &self.ov, plan: &self.plan }
    }

    // ---------- praca w tle ----------
    pub fn bg(&self, f: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }
    pub fn start_scan(&mut self, d: u8, fast: bool) {
        let mode = if fast && self.disks[d as usize].d.root.len() <= 3 { Mode::Fast } else { Mode::Normal };
        let x = &mut self.disks[d as usize];
        if x.job.is_some() {
            return;
        }
        let p = Arc::new(Progress::default());
        (x.job, x.err) = (Some(Job { p: p.clone(), mode, start: Instant::now(), load: false }), None);
        let (root, tx, ctx) = (x.d.root.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = px_scan::scan(&root, mode, &p).or_else(|e| {
                if mode == Mode::Fast && !p.cancel.load(Relaxed) {
                    let _ = tx.send(Msg::Note(format!("Szybki skan się nie udał, robię zwykły. {e}"), true));
                    px_scan::scan(&root, Mode::Normal, &p)
                } else {
                    Err(e)
                }
            });
            let r = r.map(Arc::new);
            let keep = r.as_ref().ok().cloned();
            let _ = tx.send(Msg::Scan(root.clone(), true, r));
            ctx.request_repaint();
            if let Some(t) = keep {
                if let Err(e) = t.save(&px_core::store::snapshot_path(&root)) {
                    let _ = tx.send(Msg::Note(format!("Nie zapisałem skanu: {e}"), true));
                }
            }
        });
    }
    /// Tylko zmiany z dziennika NTFS (poniżej sekundy). Gdy się nie da: pełny skan, a w trybie `auto` sam znacznik "nieaktualny".
    pub fn refresh(&mut self, d: u8, auto: bool) {
        if self.disks[d as usize].job.is_some() {
            return;
        } // trwający skan i tak przyniesie świeże dane
        let root = self.disks[d as usize].d.root.clone();
        if self.trees[d as usize].is_none() && self.disks[d as usize].snap {
            return self.load_snap(d);
        } // po wczytaniu samo się odświeży
        let Some(t) = self.trees[d as usize].clone().filter(|t| t.journal.0 != 0) else {
            let _ = self.tx.send(Msg::NeedFull(root, auto));
            return;
        };
        let x = &mut self.disks[d as usize];
        if x.job.is_some() {
            return;
        }
        let p = Arc::new(Progress::default());
        (x.job, x.err) = (Some(Job { p: p.clone(), mode: Mode::Normal, start: Instant::now(), load: true }), None);
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = px_scan::update(&t, &p);
            drop(t);
            let Some(r) = r else {
                let _ = tx.send(Msg::NeedFull(root, auto));
                ctx.request_repaint();
                return;
            };
            let r = r.map(Arc::new);
            let keep = r.as_ref().ok().cloned();
            let _ = tx.send(Msg::Scan(root.clone(), true, r));
            ctx.request_repaint();
            // dziennik i tak odtworzy zmiany, więc duży plik zapisujemy najwyżej co pół godziny
            let f = px_core::store::snapshot_path(&root);
            let old = std::fs::metadata(&f)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| m.elapsed().ok())
                .is_none_or(|e| e.as_secs() > 1800);
            if let Some(t) = keep.filter(|_| old) {
                let _ = t.save(&f);
            }
        });
    }
    pub fn load_snap(&mut self, d: u8) {
        let x = &mut self.disks[d as usize];
        if x.job.is_some() {
            return;
        }
        x.job = Some(Job { p: Arc::default(), mode: Mode::Normal, start: Instant::now(), load: true });
        let root = x.d.root.clone();
        self.bg(move || {
            let r = px_scan::load(&root).map(Arc::new);
            Msg::Scan(root, false, r)
        });
    }
    /// Skan z pytaniem o uprawnienia: szybki bez administratora uruchamia program ponownie przez UAC.
    fn scan_cmd(&mut self, ds: Vec<u8>, fast: Option<bool>) {
        if self.working() {
            return;
        }
        let ntfs =
            ds.iter().any(|&d| self.disks[d as usize].d.fs == "NTFS" && self.disks[d as usize].d.root.len() <= 3);
        let fast = match fast.or(match self.s.scan {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }) {
            Some(f) => f && ntfs,
            None if self.admin || !ntfs => ntfs,
            None => {
                self.menu = Some(crate::menu::scan_menu(&ds));
                return;
            }
        };
        if fast && !self.admin {
            let mut a = vec!["--fast".to_string()];
            for &d in &ds {
                a.extend(["--scan".into(), self.disks[d as usize].d.root.clone()])
            }
            for d in self.shown() {
                if !ds.contains(&d) {
                    a.extend(["--show".into(), self.disks[d as usize].d.root.clone()])
                }
            }
            self.s.shown = self.shown().iter().map(|&d| self.disks[d as usize].d.root.clone()).collect();
            self.s.save();
            self.bg(move || Msg::Admin(px_scan::relaunch_as_admin(&a)));
            return;
        }
        self.page = Page::Tree;
        for d in ds {
            self.show(d);
            self.start_scan(d, fast)
        }
    }
    /// Trwa plan albo usuwanie: wtedy nie wolno zmieniać planu, skanować ani usuwać.
    fn working(&mut self) -> bool {
        if self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
            self.note("Trwa wykonywanie planu", "Poczekaj na koniec albo je zatrzymaj.", true);
            return true;
        }
        if self.deleting {
            self.note("Trwa usuwanie albo cofanie", "Spróbuj za chwilę.", true);
            return true;
        }
        false
    }
    pub fn refresh_drives(&mut self) {
        if self.drives_busy {
            return;
        }
        (self.drives_busy, self.drives_at) = (true, Instant::now());
        self.bg(|| Msg::Drives(px_scan::drives()));
    }
    pub fn note(&mut self, title: &str, text: &str, err: bool) {
        if title.is_empty() {
            return;
        }
        self.toast = Some(Toast {
            title: title.into(),
            text: text.into(),
            btn: None,
            until: Instant::now() + std::time::Duration::from_secs(if err { 10 } else { 5 }),
            err,
        })
    }

    pub fn tick(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            self.on_msg(m)
        }
        if self.dirty {
            self.rebuild()
        }
        // wyjście ze Struktury: klawisze mają znów dotyczyć widocznego panelu
        if self.page != Page::Struct && self.focus >= ST_L {
            self.focus = self.shown().first().copied().unwrap_or(0)
        }
        // po każdej skończonej operacji plan na dysku zawiera już tylko resztę
        if let Some(e) = self.exec.as_mut().filter(|e| e.report.is_none()) {
            let st = e.p.status.lock().unwrap().clone();
            let n = st.iter().filter(|s| **s == px_plan::Status::Done).count();
            if n != e.saved && st.len() == e.plan.ops.len() {
                e.saved = n;
                let left = Plan {
                    ops: e
                        .plan
                        .ops
                        .iter()
                        .zip(&st)
                        .filter(|x| *x.1 != px_plan::Status::Done)
                        .map(|x| x.0.clone())
                        .collect(),
                    tasks: e.plan.tasks.clone(),
                };
                let _ = left.save(&plan_file());
            }
        }
        if self.query != self.qold {
            self.qold = self.query.clone();
            self.qwhen = Some(Instant::now());
        }
        if let Some(t) = self.qwhen {
            if t.elapsed().as_millis() > 180 {
                self.qwhen = None;
                self.run_search()
            } else {
                self.ctx.request_repaint_after(std::time::Duration::from_millis(60))
            }
        }
        if self.polled.elapsed().as_millis() > 1000 {
            self.polled = Instant::now();
            let p = px_agent::proposals();
            if p.iter().any(|x| !self.props.iter().any(|y| y.id == x.id)) {
                self.agents_open = true
            }
            for x in &p {
                self.picks.entry(x.id.clone()).or_insert_with(|| (0..x.items.len()).collect());
            }
            self.props = p;
            if self.agents_open {
                self.alog = px_agent::log_tail(6)
            }
            let j = serde_json::to_string(&self.s).unwrap_or_default();
            if j != self.saved_json {
                self.saved_json = j;
                self.s.save();
                px_plan::set_protected(self.s.protect.clone())
            }
        }
        if self.drives_at.elapsed().as_secs() > 10
            && self.exec.as_ref().is_none_or(|e| e.report.is_some())
            && self.bench.is_none()
        {
            self.refresh_drives()
        }
        if self.toast.as_ref().is_some_and(|t| t.until < Instant::now()) {
            self.toast = None
        }
        let busy = matches!(self.upd, update::State::Installing(..))
            || self.boot.is_some()
            || self.deleting
            || self.disks.iter().any(|d| d.job.is_some())
            || self.bench.is_some()
            || self.dupjob.is_some()
            || self.exec.as_ref().is_some_and(|e| e.report.is_none());
        self.ctx.request_repaint_after(std::time::Duration::from_millis(if busy { 120 } else { 1000 }));
    }
    fn rebuild(&mut self) {
        self.dirty = false;
        self.rev += 1;
        self.trev = self.rev;
        self.ov = Overlay::build(&self.plan, &self.roots(), &self.trees);
        // sprawdzanie zagląda na dysk, więc nie może blokować okna
        self.issues.clear();
        self.checking = !self.plan.ops.is_empty();
        if self.checking {
            let (plan, trees, rev) = (self.plan.clone(), self.trees.clone(), self.trev);
            self.bg(move || {
                let t: Vec<&Tree> = trees.iter().flatten().map(|t| &**t).collect();
                Msg::Issues(rev, plan.validate(&t))
            });
        }
        let cx = Cx { trees: &self.trees, ov: &self.ov, plan: &self.plan };
        for v in self.views.values_mut() {
            let ok = |k: &Key| cx.trees.get(k.0 as usize).is_some_and(|t| t.is_some()) && cx.exists(*k);
            v.sel.retain(|k| ok(k));
            if v.active.is_some_and(|k| !ok(&k)) {
                v.active = None
            }
            if v.anchor.is_some_and(|k| !ok(&k)) {
                v.anchor = None
            }
        }
        if self.hover.is_some_and(|k| !cx.trees.get(k.0 as usize).is_some_and(|t| t.is_some()) || !cx.exists(k)) {
            self.hover = None
        }
        if let Some(h) = &mut self.hits {
            let t = &self.trees;
            h.list.retain(|(d, i)| t[*d as usize].as_ref().is_some_and(|t| !t.get(*i).is_gone()));
        }
    }
    fn save_plan(&mut self) {
        self.dirty = true;
        if let Err(e) = self.plan.save(&plan_file()) {
            self.note("Nie zapisałem planu", &e, true)
        }
    }
    pub fn edit_plan(&mut self, f: impl FnOnce(&mut Plan) -> Result<(), String>) -> bool {
        if self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
            self.working();
            return false;
        }
        let old = self.plan.clone();
        if let Err(e) = f(&mut self.plan) {
            self.plan = old;
            self.note("Tego nie da się dodać do planu", &e, true);
            return false;
        }
        if old != self.plan {
            self.undo.push(Und::Plan(old));
            self.save_plan();
        }
        true
    }

    /// Drzewo dysku zostaje podmienione: wszystko, co pamięta numery jego węzłów, przestaje obowiązywać.
    fn swapped(&mut self, d: u8) {
        self.epoch += 1;
        self.qseq += 1;
        self.disks[d as usize].map = MapState::default();
        if self.dupjob.as_ref().is_some_and(|j| j.0 == d) {
            if let Some(j) = self.dupjob.take() {
                j.1.cancel.store(true, Relaxed)
            }
        }
        if self.dups.as_ref().is_some_and(|g| g.0 == d) {
            self.dups = None;
            self.dupsel.clear()
        }
        (self.types, self.types_job, self.hits, self.drag, self.edit, self.hover, self.menu) =
            (None, None, None, None, None, None, None);
        self.held.clear();
        self.cache = Default::default();
        for u in &mut self.undo {
            if let Und::History(_, v) = u {
                v.retain(|x| x.0 != d)
            }
        }
        if !self.query.is_empty() {
            self.qwhen = Some(Instant::now())
        }
        self.dirty = true;
    }
    fn on_msg(&mut self, m: Msg) {
        match m {
            Msg::Drives(v) => {
                self.drives_busy = false;
                let b = self.boot.take();
                self.set_drives(v, b.is_some());
                if let Some(x) = b {
                    self.restore(x)
                }
            }
            Msg::NeedFull(root, auto) => {
                let Some(d) = self.disk(&root) else { return };
                self.disks[d as usize].job = None;
                if auto {
                    self.disks[d as usize].stale = true
                } else {
                    self.scan_cmd(vec![d], None)
                }
            }
            Msg::Scan(root, new, r) => {
                let Some(d) = self.disk(&root) else { return };
                let Some(j) = self.disks[d as usize].job.take() else { return }; // w trakcie skanu podłączono inny dysk
                let cancel = j.p.cancel.load(Relaxed);
                if r.is_ok() {
                    self.swapped(d)
                }
                let x = &mut self.disks[d as usize];
                match r {
                    Ok(t) => {
                        (x.stale, x.snap) = (false, true);
                        // rozwinięte foldery wracają po ścieżkach, bo numery węzłów są nowe
                        let old = self.trees[d as usize].take();
                        for v in self.views.values_mut() {
                            if v.sel.len() > 1000 {
                                v.sel.clear()
                            }
                            let mv = |k: Key| -> Option<Key> {
                                match (k, &old) {
                                    ((dd, RKey::Real(i)), Some(o)) if dd == d => {
                                        Some((d, RKey::Real(t.find(&o.path(i))?)))
                                    }
                                    ((_, RKey::Ghost(g, _)), _) if g == d => None,
                                    _ => Some(k),
                                }
                            };
                            v.open = v.open.drain().filter_map(mv).collect();
                            v.full = v.full.drain().filter_map(mv).collect();
                            v.sel = v.sel.drain().filter_map(mv).collect();
                            (v.active, v.anchor, v.saved) = (v.active.and_then(mv), None, None);
                        }
                        let first = old.is_none();
                        self.trees[d as usize] = Some(t.clone());
                        drop(old);
                        let v = self.view(d);
                        v.open.insert((d, RKey::Real(ROOT)));
                        if first {
                            v.active = Some((d, RKey::Real(ROOT)))
                        }
                        // zapisany skan od razu dostaje zmiany z dziennika
                        if !new {
                            self.refresh(d, true)
                        }
                    }
                    Err(e) => {
                        if !cancel {
                            x.err = Some(e.clone());
                            if !new {
                                x.snap = false
                            }
                            if self.trees[d as usize].is_some() {
                                self.note("Skan się nie udał", &e, true)
                            }
                        }
                    }
                }
                self.dirty = true;
            }
            Msg::Hits(seq, r) => {
                if seq != self.qseq {
                    return;
                }
                match r {
                    Ok(h) => {
                        self.qerr = None;
                        for d in self.shown() {
                            let up: Vec<Key> =
                                h.show.iter().filter(|u| u.0 == d).take(3000).map(|u| (d, RKey::Real(u.1))).collect();
                            let v = self.view(d);
                            if v.saved.is_none() {
                                v.saved = Some(v.open.clone())
                            }
                            v.open = up.into_iter().collect();
                            v.open.insert((d, RKey::Real(ROOT)));
                            v.scroll = 0.0;
                            // pasek działań ma dotyczyć tylko tego, co zaznaczono po wyszukaniu
                            v.sel.clear();
                        }
                        self.hits = Some(h);
                        self.hit_at = 0;
                    }
                    Err(e) => {
                        self.hits = None;
                        self.qerr = Some(e)
                    }
                }
                self.rev += 1;
            }
            Msg::Types(rev, t, l) => {
                if let Some((r, d)) = self.types_job.take() {
                    if r == rev {
                        self.types = Some((rev, d, t, l))
                    }
                }
            }
            Msg::Dups(p, mut v) => {
                if let Some((d, _)) = self.dupjob.take_if(|j| Arc::ptr_eq(&j.1, &p)) {
                    self.dupsel.clear();
                    if let Some(t) = &self.trees[d as usize] {
                        for g in &mut v {
                            g.retain(|&i| t.alive(i))
                        }
                    }
                    v.retain(|g| g.len() > 1);
                    self.dups = Some((d, v))
                }
            }
            Msg::Deleted(epoch, mut ids, paths, forever, rm) => {
                self.deleting = false;
                let r = match rm.err {
                    Some(e) => Err(e),
                    None => Ok(()),
                };
                // drzewo podmienione w trakcie: szukamy po ścieżkach
                let found: Vec<bool> = if epoch == self.epoch {
                    vec![true; ids.len()]
                } else {
                    ids.iter_mut()
                        .zip(&paths)
                        .map(|(x, p)| match self.trees[x.0 as usize].as_ref().and_then(|t| t.find(p)) {
                            Some(i) => {
                                x.1 = i;
                                true
                            }
                            None => false,
                        })
                        .collect()
                };
                let one = paths.first().map(|p| p.rsplit('\\').next().unwrap_or(p).to_string()).unwrap_or_default();
                let size: u64 = ids
                    .iter()
                    .zip(&found)
                    .filter(|x| *x.1)
                    .map(|x| x.0)
                    .map(|&(d, i)| self.cx().tree(d).get(i).size)
                    .sum();
                let gone: Vec<_> = ids
                    .iter()
                    .zip(&found)
                    .zip(&rm.gone)
                    .filter(|((_, f), g)| **f && **g)
                    .map(|((i, _), _)| *i)
                    .collect();
                for &(d, _) in &gone {
                    self.disks[d as usize].map.hold = true
                }
                for &(d, i) in &gone {
                    if let Some(t) = &mut self.trees[d as usize] {
                        Arc::make_mut(t).remove(i)
                    }
                }
                let what = if paths.len() == 1 {
                    one
                } else {
                    format!("{} {}", paths.len(), plural(paths.len() as u64, "element", "elementy", "elementów"))
                };
                if let Some(id) = rm.id {
                    self.undo.push(Und::History(id, gone.clone()))
                }
                match r {
                    Ok(()) => {
                        let n = if forever { "usunięte na stałe" } else { "w Koszu" };
                        let text = if forever {
                            format!("zwolnione {}", fmt_size(size))
                        } else {
                            format!("{} zwolni się po opróżnieniu Kosza", fmt_size(size))
                        };
                        let btn = rm.id.map(|_| ("Cofnij".to_string(), Cmd::Undo));
                        self.toast = Some(Toast {
                            title: format!("{what}: {n}"),
                            text,
                            btn,
                            until: Instant::now() + std::time::Duration::from_secs(12),
                            err: false,
                        });
                    }
                    Err(e) => self.note(&format!("Nie wszystko usunięte: {what}"), &e, true),
                }
                let del: Vec<&String> = paths.iter().zip(&rm.gone).filter(|x| *x.1).map(|x| x.0).collect();
                if self.plan.ops.iter().any(|o| del.iter().any(|p| inside(&o.src, p))) {
                    self.plan.ops.retain(|o| !del.iter().any(|p| inside(&o.src, p)));
                    self.save_plan()
                }
                self.dupsel.clear();
                if let Some((d, g)) = &mut self.dups {
                    if let Some(t) = &self.trees[*d as usize] {
                        for x in g.iter_mut() {
                            x.retain(|&i| t.alive(i))
                        }
                        g.retain(|x| x.len() > 1)
                    }
                }
                // dysk bez dziennika zmian: zapisany skan trzeba poprawić samemu
                for d in gone.iter().map(|x| x.0).collect::<HashSet<_>>() {
                    if let Some(t) = self.trees[d as usize].clone().filter(|t| t.journal.0 == 0) {
                        self.bg(move || {
                            let _ = t.save(&px_core::store::snapshot_path(&t.root));
                            Msg::Note(String::new(), false)
                        })
                    }
                }
                (self.types, self.dirty) = (None, true);
                if !self.query.is_empty() {
                    self.qwhen = Some(Instant::now())
                }
                self.refresh_drives();
            }
            Msg::Exec(left, rep, trees) => {
                if let Some(e) = &mut self.exec {
                    e.report = Some((rep.clone(), e.start.elapsed().as_secs_f32()))
                }
                for (d, t) in trees {
                    self.swapped(d);
                    self.trees[d as usize] = Some(t);
                    for v in self.views.values_mut() {
                        v.open.retain(|k| k.0 != d || matches!(k.1, RKey::Real(ROOT)));
                        v.full.retain(|k| k.0 != d);
                        v.sel.clear();
                        v.active = None;
                    }
                    self.view(d).active = Some((d, RKey::Real(ROOT)));
                }
                self.toast = None;
                self.plan = left;
                self.undo.clear();
                self.save_plan();
                self.page = Page::Result;
                self.refresh_drives();
            }
            Msg::Bench(root, r) => {
                let job = self.bench.take();
                match r {
                    Ok(b) => {
                        let v = self.s.bench.entry(root).or_default();
                        v.insert(0, b);
                        v.truncate(8)
                    }
                    Err(e) => {
                        if !job.as_ref().is_some_and(|j| j.p.cancel.load(Relaxed)) {
                            self.note("Test dysku się nie udał", &e, true)
                        }
                    }
                }
                if let Some(mut j) = job {
                    if !j.p.cancel.load(Relaxed) && !j.queue.is_empty() {
                        let r = j.queue.remove(0);
                        self.start_bench(r, j.quick, j.queue)
                    }
                }
            }
            Msg::Picked(k, p) => {
                let s = p.to_string_lossy().to_string();
                match k {
                    Pick::Scan => {
                        let d = self.add_folder(&s);
                        self.show(d);
                        self.page = Page::Tree;
                        self.start_scan(d, false)
                    }
                    Pick::Move | Pick::Copy => {
                        let t = std::mem::take(&mut self.held);
                        self.plan_to(if k == Pick::Move { Kind::Move } else { Kind::Copy }, &t, &s)
                    }
                    Pick::PlanLoad => match Plan::load(&p) {
                        Ok(n) => {
                            let c = n.ops.len() as u64;
                            self.edit_plan(|o| {
                                *o = n;
                                Ok(())
                            });
                            self.note(
                                "Plan wczytany",
                                &format!("{c} {}", plural(c, "operacja", "operacje", "operacji")),
                                false,
                            )
                        }
                        Err(e) => self.note("Nie wczytałem planu", &e, true),
                    },
                    Pick::PlanSave => {
                        let r = self.plan.save(&p);
                        match r {
                            Ok(()) => self.note("Plan zapisany", &s, false),
                            Err(e) => self.note("Nie zapisałem planu", &e, true),
                        }
                    }
                    Pick::Csv => {
                        if let Some(t) = self.trees[self.cur() as usize].clone() {
                            let at = self.active_real().map_or(ROOT, |x| x.1);
                            self.note("Zapisuję CSV…", &s, false);
                            self.bg(move || match px_tools::export_csv(&t, at, &p) {
                                Ok(n) => Msg::Note(format!("CSV gotowy: {} wierszy", px_core::fmt_num(n)), false),
                                Err(e) => Msg::Note(format!("CSV: {e}"), true),
                            })
                        }
                    }
                    Pick::Report => {
                        let t = crate::pages::bench_report(self);
                        match std::fs::write(&p, t) {
                            Ok(()) => self.note("Raport zapisany", &s, false),
                            Err(e) => self.note("Nie zapisałem raportu", &e.to_string(), true),
                        }
                    }
                    Pick::Rule(i) => {
                        let n = crate::pages::RULES[i].0;
                        self.s.rules.retain(|r| r.0 != n);
                        self.s.rules.push((n.to_string(), s))
                    }
                }
            }
            Msg::Note(t, e) => self.note(&t, "", e),
            Msg::Update(quiet, r) => {
                self.upd = match r {
                    Ok(Some(n)) => {
                        if quiet && self.toast.is_none() {
                            self.toast = Some(Toast {
                                title: format!("Jest nowa wersja {}", update::version(n.build)),
                                text: String::new(),
                                btn: Some(("Zobacz".into(), Cmd::Updates)),
                                until: Instant::now() + std::time::Duration::from_secs(15),
                                err: false,
                            })
                        }
                        update::State::Found(n)
                    }
                    Ok(None) => update::State::Latest,
                    // bez sieci przy starcie nie ma o czym mówić
                    Err(e) => {
                        if quiet {
                            update::State::Idle
                        } else {
                            update::State::Failed(e)
                        }
                    }
                }
            }
            Msg::Installed(n, r) => {
                self.upd = match r {
                    Ok(()) => update::State::Ready(n),
                    Err(e) => update::State::Failed(e),
                }
            }
            Msg::Undone(epoch, id, ids, r) => {
                if !self.query.is_empty() {
                    self.qwhen = Some(Instant::now())
                }
                self.deleting = false;
                let ids = if epoch == self.epoch { ids } else { vec![] };
                match r {
                    Ok(()) => {
                        if ids.is_empty() {
                            for d in self.shown() {
                                if self.trees[d as usize].is_some() {
                                    self.refresh(d, true)
                                }
                            }
                        }
                        for (d, i) in ids {
                            if let Some(t) = &mut self.trees[d as usize] {
                                Arc::make_mut(t).restore(i)
                            }
                        }
                        self.note("Cofnięte", "", false);
                        self.refresh_drives()
                    }
                    Err(e) => {
                        if !ids.is_empty() {
                            self.undo.push(Und::History(id, ids))
                        }
                        self.note("Nie udało się cofnąć", &e, true)
                    }
                }
                self.hist = px_plan::history();
                (self.types, self.dirty) = (None, true);
            }
            Msg::Issues(rev, v) => {
                if rev == self.trev {
                    (self.issues, self.checking) = (v, false)
                }
            }
            Msg::Admin(r) => match r {
                Ok(()) => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => self.note(
                    "Szybki skan wymaga zgody administratora",
                    &format!("{e} Możesz użyć zwykłego skanu."),
                    true,
                ),
            },
        }
    }

    // ---------- szukanie ----------
    fn run_search(&mut self) {
        self.qseq += 1;
        let q = self.query.trim().to_string();
        if q.is_empty() {
            self.end_search();
            return;
        }
        let (seq, trees, prot) = (self.qseq, self.trees.clone(), self.s.protect.clone());
        let ds = self.shown();
        self.bg(move || Msg::Hits(seq, find(&trees, &ds, &q, &prot)));
    }
    pub fn end_search(&mut self) {
        (self.hits, self.qerr, self.qmode) = (None, None, 0);
        self.query.clear();
        self.qold.clear();
        self.qwhen = None;
        self.qseq += 1;
        self.rev += 1;
        for v in self.views.values_mut() {
            if let Some(o) = v.saved.take() {
                v.open = o;
                v.reveal = true;
                v.sel.clear()
            }
        } // Del nie może ruszyć czegoś, czego już nie widać
        for d in self.shown() {
            if let Some(k) = self.view(d).active {
                self.open_to(d, k)
            }
        }
    }
    pub fn want_types(&mut self, d: u8) {
        if self.types.as_ref().is_some_and(|t| t.1 == d) || self.types_job.is_some() {
            return;
        }
        let Some(t) = self.trees.get(d as usize).cloned().flatten() else { return };
        let rev = self.rev;
        self.types_job = Some((rev, d));
        self.bg(move || Msg::Types(rev, px_tools::types(&t, ROOT), px_tools::largest(&t, ROOT, 500)));
    }
    pub fn start_bench(&mut self, root: String, quick: bool, queue: Vec<String>) {
        let p = Arc::new(BenchProgress::default());
        self.bench = Some(BenchJob { root: root.clone(), quick, p: p.clone(), start: Instant::now(), queue });
        self.page = Page::Bench;
        let dir = bench_dir(&root, self.admin);
        self.bg(move || {
            let r = px_tools::bench(&dir, quick, &p);
            Msg::Bench(root, r)
        });
    }

    // ---------- zaznaczenie ----------
    /// Zaznaczone wiersze aktywnego panelu bez tych, które leżą w innym zaznaczonym.
    pub fn targets(&self) -> Rc<Vec<Key>> {
        self.count_targets();
        self.cache.borrow().list.clone()
    }
    /// (rozmiar, pliki) zaznaczonych.
    pub fn target_sum(&self) -> (u64, u64) {
        self.count_targets();
        self.cache.borrow().sum
    }
    fn count_targets(&self) {
        let v = self.views.get(&self.focus);
        let dups = self.page == Page::Dups;
        // skrót całej zawartości, nie tylko liczba: od tej listy zależy, co zostanie usunięte
        let key = Some((
            dups,
            self.focus,
            self.rev,
            v.and_then(|v| v.active),
            if dups { digest(&self.dupsel) } else { v.map_or(0, |v| digest(&v.sel)) },
        ));
        if self.cache.borrow().key == key {
            return;
        }
        let l = self.find_targets();
        let cx = self.cx();
        let sum = l.iter().fold((0, 0), |x, &k| {
            let y = cx.size(k, false);
            (x.0 + y.0, x.1 + y.1)
        });
        let mut c = self.cache.borrow_mut();
        (c.key, c.list, c.sum) = (key, Rc::new(l), sum);
    }
    /// Coś jest naprawdę zaznaczone, a nie tylko wskazane jako bieżące miejsce.
    pub fn chosen(&self) -> bool {
        self.page == Page::Dups || self.views.get(&self.focus).is_some_and(|v| !v.sel.is_empty())
    }
    fn find_targets(&self) -> Vec<Key> {
        if self.page == Page::Dups {
            let Some((d, _)) = self.dups else { return vec![] };
            return self.dupsel.iter().map(|&i| (d, RKey::Real(i))).collect();
        }
        let Some(v) = self.views.get(&self.focus) else { return vec![] };
        let mut s: Vec<Key> = v.sel.iter().copied().collect();
        if s.is_empty() {
            s.extend(v.active)
        }
        let cx = self.cx();
        s.retain(|&k| {
            let mut p = cx.parent(k);
            while let Some(x) = p {
                if v.sel.contains(&x) {
                    return false;
                }
                p = cx.parent(x)
            }
            true
        });
        s.sort_by_key(|&k| std::cmp::Reverse(cx.size(k, false).0));
        s
    }
    pub fn reals(&self) -> Vec<(u8, Id)> {
        let cx = self.cx();
        self.targets().iter().filter(|k| k.1 != RKey::Real(ROOT)).filter_map(|&k| cx.real(k)).collect()
    }
    pub fn active_real(&self) -> Option<(u8, Id)> {
        let k = self.views.get(&self.focus)?.active?;
        self.cx().real(k)
    }
    pub fn open_to(&mut self, v: u8, k: Key) {
        let mut up = vec![];
        {
            let cx = self.cx();
            let mut p = cx.parent(k);
            let mut c = k;
            while let Some(x) = p {
                up.push((x, c));
                c = x;
                p = cx.parent(x)
            }
        }
        let folded: Vec<Key> = {
            let cx = self.cx();
            up.iter()
                .filter(|(p, c)| {
                    let t = cx.size(*p, false).0;
                    cx.size(*c, false).0 < t / 200
                })
                .map(|x| x.0)
                .collect()
        };
        let w = self.view(v);
        w.open.extend(up.iter().map(|x| x.0));
        w.full.extend(folded);
        w.reveal = true;
        self.rev += 1;
    }
    pub fn select(&mut self, v: u8, k: Key) {
        let w = self.view(v);
        w.sel.clear();
        w.sel.insert(k);
        (w.active, w.anchor) = (Some(k), Some(k));
        self.focus = v
    }
    fn warn_protected(&mut self, paths: &[String]) -> bool {
        // ponytail: przy tysiącach ścieżek tylko pierwsze; usuwanie i plan i tak sprawdzają każdą w tle
        for p in paths.iter().take(200) {
            if let Some(r) = px_plan::protected(p, &self.s.protect) {
                self.note(&format!("Chronione: {}", short(p)), &r, true);
                return true;
            }
        }
        false
    }
    pub fn prot(&self, k: Key) -> Option<String> {
        let (d, i) = self.cx().real(k)?;
        if i == ROOT {
            return Some("cały dysk".into());
        }
        // sprawdzanie zagląda na dysk, więc tylko raz na element
        if let Some(r) = self.cache.borrow().prot.get(&(d, i)) {
            return r.clone();
        }
        let r = px_plan::protected(&self.cx().tree(d).path(i), &self.s.protect);
        self.cache.borrow_mut().prot.insert((d, i), r.clone());
        r
    }

    fn plan_to(&mut self, kind: Kind, keys: &[Key], dir: &str) {
        // miejsce z planu zmienia cel operacji, prawdziwy plik dostaje nową
        let dir = dir.trim_end_matches('\\').to_string();
        let mut list = vec![];
        for &k in keys {
            let cx = self.cx();
            let name = cx.name(k);
            let to = format!("{dir}\\{name}");
            match k.1 {
                RKey::Virt(h) => {
                    let v = &self.ov.virt[&h];
                    list.push((v.path.clone(), to, true))
                }
                _ => {
                    let (d, i) = cx.real(k).unwrap();
                    if i != ROOT {
                        list.push((self.cx().tree(d).path(i), to, false))
                    }
                }
            }
        }
        let src: Vec<String> = list.iter().filter(|x| !x.2).map(|x| x.0.clone()).collect();
        if kind == Kind::Move && self.warn_protected(&src) {
            return;
        }
        let n = list.len() as u64;
        let ok = self.edit_plan(|p| {
            for (a, b, virt) in list {
                if inside(&dir, &a) {
                    return Err("Folder nie może trafić do samego siebie.".into());
                }
                if virt {
                    retarget(p, &a, &b)
                } else if px_core::norm(&a) == px_core::norm(&b) {
                    p.remove(&a)
                } else {
                    p.add(Op { kind, src: a, dst: b, task: String::new() })?
                }
            }
            Ok(())
        });
        if ok && n > 0 {
            self.note(
                &format!("W planie: {n} {} do {}", plural(n, "element", "elementy", "elementów"), tail(&dir, 40)),
                "Pliki na dysku się nie ruszają, dopóki nie wykonasz planu.",
                false,
            )
        }
        self.s.plan_open |= n > 0 && ok;
    }

    // ---------- polecenia ----------
    pub fn run(&mut self, c: Cmd) {
        match c {
            Cmd::Page(p) => {
                let p = if p == Page::Review && self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
                    Page::Exec
                } else {
                    p
                };
                if p == Page::History {
                    self.hist = px_plan::history()
                }
                if self.page != p && !matches!(self.page, Page::Start) {
                    self.prev = self.page
                }
                self.page = p;
                if p == Page::Struct {
                    self.setup_struct()
                } else if self.focus >= ST_L {
                    self.focus = self.shown().first().copied().unwrap_or(0)
                }
            }
            Cmd::Back => {
                let p = if self.prev == self.page { Page::Tree } else { self.prev };
                self.run(Cmd::Page(if self.shown().is_empty() { Page::Start } else { p }))
            }
            Cmd::Scan(d, None) => {
                if !self.working() {
                    self.refresh(d, false)
                }
            }
            Cmd::Scan(d, f) => self.scan_cmd(vec![d], f),
            Cmd::ScanShown(None) if self.page != Page::Start => {
                if !self.working() && !self.shown().is_empty() {
                    self.refresh(self.cur(), false)
                }
            }
            Cmd::ScanShown(f) => {
                let v = if self.page == Page::Start { self.start_list() } else { vec![self.cur()] };
                if !v.is_empty() {
                    self.scan_cmd(v, f)
                }
            }
            Cmd::StopScan(d) => {
                if let Some(j) = &self.disks[d as usize].job {
                    j.p.cancel.store(true, Relaxed)
                }
            }
            Cmd::PickDialog(k) => {
                if matches!(k, Pick::Move | Pick::Copy) {
                    self.held = self.targets().to_vec();
                    if self.held.is_empty() {
                        return;
                    }
                }
                self.pick(k)
            }
            Cmd::LoadSnap(d) => {
                self.show(d);
                self.page = Page::Tree;
                self.load_snap(d)
            }
            Cmd::Quit => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Refresh => self.refresh_drives(),
            Cmd::Updates => {
                self.settings_tab = 5;
                self.run(Cmd::Page(Page::Settings))
            }
            Cmd::CheckUpdate => {
                self.run(Cmd::Updates);
                self.check_update(false)
            }
            Cmd::InstallUpdate => match std::mem::take(&mut self.upd) {
                update::State::Found(n) => {
                    self.upd = update::State::Installing(n.build, n.size());
                    self.bg(move || Msg::Installed(n.build, update::dir().and_then(|d| update::install(&n, &d))))
                }
                x => self.upd = x,
            },
            Cmd::Restart => {
                if self.deleting || self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
                    return self.note("Jeszcze pracuję na plikach", "Uruchom ponownie, gdy skończę.", true);
                }
                self.s.save();
                match update::restart() {
                    Ok(()) => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(e) => self.note("Aktualizacja", &e, true),
                }
            }
            Cmd::Toggle(d) => {
                if self.shown().contains(&d) {
                    self.hide(d)
                } else {
                    self.show(d);
                    self.page = Page::Tree;
                    self.need(d)
                }
            }
            Cmd::Only(d) => {
                if self.solo.is_some_and(|s| s != d) {
                    self.solo = None
                }
                if !self.shown().contains(&d) {
                    self.lay = Some(Lay::Leaf(d));
                    self.view(d).open.insert((d, RKey::Real(ROOT)));
                    self.need(d)
                }
                self.focus = d;
                if self.page == Page::Start {
                    self.page = Page::Tree
                }
            }
            Cmd::Columns => {
                self.page = Page::Tree;
                if self.shown().len() > 1 {
                    let f = self.cur();
                    self.lay = Some(Lay::Leaf(f));
                    self.focus = f
                } else {
                    let next = self
                        .ov
                        .targets
                        .iter()
                        .copied()
                        .chain(
                            (0..self.disks.len() as u8)
                                .filter(|&d| self.trees[d as usize].is_some() || self.disks[d as usize].snap),
                        )
                        .find(|d| !self.shown().contains(d))
                        .or_else(|| {
                            (0..self.disks.len() as u8)
                                .find(|d| !self.shown().contains(d) && !self.disks[*d as usize].gone)
                        });
                    match next {
                        Some(d) => {
                            let f = self.focus;
                            self.show(d);
                            self.need(d);
                            self.focus = f
                        }
                        None => self.note("Nie ma drugiego dysku", "Dodaj folder przez listę dysków.", false),
                    }
                }
            }
            Cmd::SwapLay(a, b, side) => {
                if let Some(l) = self.lay.take() {
                    self.lay = Some(l.drop_on(a, b, side))
                }
            }
            Cmd::ResetLay => {
                let v = self.shown();
                self.lay = None;
                for d in v {
                    self.show(d)
                }
            }
            Cmd::Open => {
                for &k in self.targets().iter().take(10) {
                    if let Some((d, i)) = self.cx().real(k) {
                        let p = self.cx().tree(d).path(i);
                        self.later("Nie otworzyłem", move || px_plan::open(&p))
                    }
                }
            }
            Cmd::Explorer => {
                if let Some(p) = self.first_path() {
                    self.run(Cmd::ExplorerPath(p))
                }
            }
            Cmd::ExplorerPath(p) => self.later("Eksplorator", move || px_plan::show_in_explorer(&p)),
            Cmd::RecycleBin => self.err("Kosz", px_plan::open("shell:RecycleBinFolder")),
            Cmd::Terminal => {
                if let Some((d, i)) = self.targets().first().and_then(|&k| self.cx().real(k)) {
                    let t = self.cx().tree(d);
                    let i = if t.get(i).is_dir() { i } else { t.get(i).parent };
                    let p = t.path(i);
                    self.err("Terminal", px_plan::open_terminal(&p))
                }
            }
            Cmd::CopyPath => {
                let v: Vec<String> = {
                    let cx = self.cx();
                    self.targets().iter().map(|&k| cx.path(k)).collect()
                };
                let n = v.len() as u64;
                self.ctx.copy_text(v.join("\r\n"));
                self.note(
                    &if n == 1 { "Ścieżka skopiowana".to_string() } else { format!("Skopiowane ścieżki: {n}") },
                    "",
                    false,
                )
            }
            Cmd::Props => {
                if let Some(p) = self.first_path() {
                    self.err("Właściwości", px_plan::properties(&p))
                }
            }
            Cmd::Protect => {
                for (d, i) in self.reals() {
                    let p = self.cx().tree(d).path(i);
                    if let Some(x) = self.s.protect.iter().position(|q| px_core::norm(q) == px_core::norm(&p)) {
                        self.s.protect.remove(x);
                    } else {
                        self.s.protect.push(p)
                    }
                }
                px_plan::set_protected(self.s.protect.clone());
                self.cache.borrow_mut().prot.clear();
                if !self.query.is_empty() {
                    self.qwhen = Some(Instant::now())
                }
                self.note("Lista chronionych zmieniona", "Zobaczysz ją w ustawieniach, w części Usuwanie.", false);
            }
            Cmd::Recycle | Cmd::Forever => {
                let forever = c == Cmd::Forever;
                if !self.chosen() || self.targets().is_empty() || self.working() {
                    return;
                }
                // wiersz z planu nie jest plikiem: usunięcie go stąd znaczy wycofanie z planu, nigdy skasowanie oryginału
                let real = self.targets().iter().filter(|k| matches!(k.1, RKey::Real(_))).count();
                if real == 0 {
                    return self.run(Cmd::PlanRemove);
                }
                if real < self.targets().len() {
                    return self.note(
                        "Zaznaczone są też miejsca z planu",
                        "Zaznacz same pliki, które są już na dysku.",
                        true,
                    );
                }
                let keep = match self.keepers() {
                    Ok(k) => k,
                    Err(e) => return self.note("Zostałby plik bez żadnej kopii", &e, true),
                };
                let ids = self.reals();
                let was: Vec<(u64, u32)> = if self.page == Page::Dups {
                    ids.iter()
                        .map(|&(d, i)| {
                            let n = self.cx().tree(d).get(i);
                            (n.size, n.mtime)
                        })
                        .collect()
                } else {
                    vec![]
                };
                let paths: Vec<String> = ids.iter().map(|&(d, i)| self.cx().tree(d).path(i)).collect();
                if paths.is_empty() || self.warn_protected(&paths) {
                    return;
                }
                self.note(if forever { "Usuwam na stałe…" } else { "Przenoszę do Kosza…" }, "", false);
                self.deleting = true;
                let epoch = self.epoch;
                self.bg(move || {
                    // od szukania duplikatów pliki mogły się zmienić
                    let bad = keep
                        .iter()
                        .find(|(_, g)| !g.iter().any(|(p, s, m)| same(p, *s, *m)))
                        .map(|x| &x.0)
                        .or_else(|| paths.iter().zip(&was).find(|(p, w)| !same(p, w.0, w.1)).map(|x| x.0));
                    let no = |e: String| px_plan::Removed { gone: vec![false; paths.len()], id: None, err: Some(e) };
                    let r = if let Some(p) = bad {
                        no(format!("Plik zmienił się albo zniknął: {p}. Poszukaj duplikatów jeszcze raz."))
                    } else {
                        safe(|| {
                            if forever {
                                px_plan::delete_forever(&paths, "Ty")
                            } else {
                                px_plan::recycle(&paths, "Ty")
                            }
                        })
                        .unwrap_or_else(|| no(CRASH.into()))
                    };
                    Msg::Deleted(epoch, ids, paths, forever, r)
                });
            }
            Cmd::PlanTo(k, dir) => {
                let t = self.targets();
                self.plan_to(k, &t, &dir)
            }
            Cmd::DragTo(keys, to) => {
                let cx = self.cx();
                let to = if cx.is_dir(to) { to } else { cx.parent(to).unwrap_or(to) };
                let dir = cx.path(to);
                self.plan_to(Kind::Move, &keys, &dir);
                for v in [to.0, self.focus] {
                    if let Some(w) = self.views.get_mut(&v) {
                        w.open.insert(to);
                    }
                }
            }
            Cmd::SetDisk(i, root) => {
                let Some(op) = self.plan.ops.get(i).cloned() else { return };
                let dst = crate::pages::on_disk(self, &op, &root);
                self.edit_plan(|p| {
                    p.ops[i].dst = dst;
                    Ok(())
                });
            }
            Cmd::PlanDel => {
                if !self.chosen() {
                    return;
                }
                if self.targets().iter().any(|k| !matches!(k.1, RKey::Real(_))) {
                    return self.run(Cmd::PlanRemove);
                }
                let keep = match self.keepers() {
                    Ok(k) => k,
                    Err(e) => return self.note("Zostałby plik bez żadnej kopii", &e, true),
                };
                // pilnujemy, żeby w chwili wykonania planu kopia nadal istniała
                if let (false, Some((d, g))) = (keep.is_empty(), &self.dups) {
                    let t = self.trees[*d as usize].as_ref().unwrap();
                    let kept: HashMap<&str, &Vec<_>> = keep.iter().map(|k| (k.0.as_str(), &k.1)).collect();
                    let mut new = vec![];
                    for v in g.iter().filter(|v| v.iter().any(|i| self.dupsel.contains(i))) {
                        let Some(k) =
                            v.iter().filter(|i| !self.dupsel.contains(i)).find_map(|&i| kept.get(t.path(i).as_str()))
                        else {
                            continue;
                        };
                        for &i in v.iter().filter(|i| self.dupsel.contains(i)) {
                            new.push(((t.path(i), t.get(i).size, t.get(i).mtime), (*k).clone()))
                        }
                    }
                    let had: HashSet<&str> = new.iter().map(|x| x.0 .0.as_str()).collect();
                    self.s.guard.retain(|x| !had.contains(x.0 .0.as_str()));
                    self.s.guard.append(&mut new);
                    self.s.save();
                }
                let v: Vec<String> = self.reals().iter().map(|&(d, i)| self.cx().tree(d).path(i)).collect();
                if v.is_empty() || self.warn_protected(&v) {
                    return;
                }
                if self.page != Page::Dups {
                    self.s.guard.retain(|g| !v.contains(&g.0 .0))
                } // świadome usunięcie z drzewa
                let del: HashSet<String> =
                    self.plan.ops.iter().filter(|o| o.kind == Kind::Delete).map(|o| px_core::norm(&o.src)).collect();
                let all = v.iter().all(|p| del.contains(&px_core::norm(p)));
                self.edit_plan(|p| {
                    if all {
                        let v: HashSet<String> = v.iter().map(|x| px_core::norm(x)).collect();
                        p.ops.retain(|o| !v.contains(&px_core::norm(&o.src)));
                        Ok(())
                    } else {
                        p.add_many(
                            v.into_iter()
                                .map(|x| Op { kind: Kind::Delete, src: x, dst: String::new(), task: String::new() })
                                .collect(),
                        )
                    }
                });
                self.s.plan_open = true;
            }
            Cmd::PlanDrop(p) => {
                self.edit_plan(|q| {
                    q.remove(&p);
                    Ok(())
                });
            }
            Cmd::PlanRemove => {
                let cx = self.cx();
                let mut v: Vec<String> = vec![];
                for &k in self.targets().iter() {
                    match k.1 {
                        RKey::Virt(h) => {
                            let p = self.ov.virt[&h].path.clone();
                            v.extend(
                                self.plan
                                    .ops
                                    .iter()
                                    .filter(|o| {
                                        inside(if o.kind == Kind::NewDir { &o.src } else { &o.dst }, &p)
                                            && !o.dst.is_empty()
                                            || o.kind == Kind::NewDir && inside(&o.src, &p)
                                    })
                                    .map(|o| o.src.clone()),
                            )
                        }
                        _ => {
                            if let Some((d, i)) = cx.real(k) {
                                let t = cx.tree(d);
                                if let Some((o, _)) = self.ov.op_of(t, d, i) {
                                    v.push(self.plan.ops[o].src.clone())
                                } else {
                                    let p = t.path(i);
                                    v.extend(self.plan.ops.iter().filter(|o| inside(&o.src, &p)).map(|o| o.src.clone()))
                                }
                            }
                        }
                    }
                }
                self.edit_plan(|p| {
                    for x in v {
                        p.remove(&x)
                    }
                    Ok(())
                });
            }
            Cmd::Rename => {
                if let Some(&k) = self.targets().first() {
                    if k.1 != RKey::Real(ROOT) {
                        let text = {
                            let cx = self.cx();
                            match cx.real(k).and_then(|r| self.ov.mark.get(&r)).map(|&i| &self.plan.ops[i]) {
                                Some(o) if o.kind == Kind::Rename => {
                                    o.dst.rsplit('\\').next().unwrap_or("").to_string()
                                }
                                _ => cx.name(k),
                            }
                        };
                        let view = self.focus;
                        self.map_full = false;
                        self.edit = Some(Edit { key: k, view, text, fresh: true })
                    }
                }
            }
            Cmd::NewDir(at) => {
                let at = at.or_else(|| self.targets().first().copied()).unwrap_or((self.cur(), RKey::Real(ROOT)));
                let cx = self.cx();
                if cx.trees.get(at.0 as usize).is_none_or(|t| t.is_none()) {
                    return;
                }
                let at = if cx.is_dir(at) { at } else { cx.parent(at).unwrap_or(at) };
                let dir = cx.path(at).trim_end_matches('\\').to_string();
                let mut n = 1;
                let p = loop {
                    let p = format!("{dir}\\Nowy folder{}", if n == 1 { String::new() } else { format!(" {n}") });
                    if cx.at(&p).is_none() {
                        break p;
                    }
                    n += 1
                };
                let path = p.clone();
                if !self
                    .edit_plan(|q| q.add(Op { kind: Kind::NewDir, src: p, dst: String::new(), task: String::new() }))
                {
                    return;
                }
                self.rebuild();
                let v = if self.page == Page::Struct { ST_R } else { at.0 };
                self.map_full = false;
                if let Some(k) = self.cx().at(&path) {
                    self.open_to(v, k);
                    self.select(v, k);
                    self.edit = Some(Edit { key: k, view: v, text: "Nowy folder".into(), fresh: true })
                }
            }
            Cmd::Undo => {
                if !self.working() {
                    match self.undo.pop() {
                        Some(Und::Plan(p)) => {
                            self.plan = p;
                            self.save_plan()
                        }
                        Some(Und::History(id, ids)) => self.undo_hist(id, ids),
                        None => self.note("Nie ma czego cofać", "Starsze zmiany cofniesz w Historii.", false),
                    }
                }
            }
            Cmd::HistUndo(id) => {
                if self.working() {
                    return;
                }
                let at = self.undo.iter().position(|u| matches!(u, Und::History(i, _) if *i == id));
                let ids = match at.map(|i| self.undo.remove(i)) {
                    Some(Und::History(_, v)) => v,
                    _ => vec![],
                };
                self.undo_hist(id, ids)
            }
            Cmd::PlanClear => {
                self.edit_plan(|p| {
                    p.ops.clear();
                    Ok(())
                });
                self.note("Plan wyczyszczony", "Ctrl+Z przywraca.", false)
            }
            Cmd::PlanCheck => {
                self.dirty = true;
                self.run(Cmd::Page(Page::Review))
            }
            Cmd::Junk => self.junk(),
            Cmd::Execute => self.execute(),
            Cmd::Retry => self.execute(),
            Cmd::SkipFailed => {
                if let Some(r) = self.exec.as_ref().and_then(|e| e.report.as_ref()) {
                    let f: Vec<String> = r.0.failed.iter().map(|x| x.0.clone()).collect();
                    self.edit_plan(|p| {
                        for x in f {
                            p.remove(&x)
                        }
                        Ok(())
                    });
                }
                if let Some(e) = &mut self.exec {
                    if let Some(r) = &mut e.report {
                        r.0.failed.clear()
                    }
                }
            }
            Cmd::Map => {
                self.s.map_open = !self.s.map_open;
                self.map_full = false;
                self.page = Page::Tree
            }
            Cmd::MapFull => {
                (self.s.map_open, self.map_full, self.page) = (true, !self.map_full || !self.s.map_open, Page::Tree)
            }
            Cmd::MapZoom(d, i) => {
                if self.trees[d as usize].is_none() {
                    self.need(d);
                    return self.note("Najpierw przeskanuj ten dysk", "", true);
                }
                let i = {
                    let t = self.cx().tree(d);
                    if t.get(i).is_dir() {
                        i
                    } else {
                        t.get(i).parent
                    }
                };
                self.disks[d as usize].map.root = i;
                self.s.map_open = true;
                self.page = Page::Tree
            }
            Cmd::MapUp => {
                let d = self.cur() as usize;
                if let Some(t) = &self.trees[d] {
                    let r = self.disks[d].map.root;
                    self.disks[d].map.root = t.get(r).parent
                }
            }
            Cmd::Reveal(k) => {
                self.page = Page::Tree;
                self.map_full = false;
                if self.hits.is_some() && self.qmode != 0 {
                    self.qmode = 0
                }
                if !self.shown().contains(&k.0) {
                    self.show(k.0)
                }
                self.open_to(k.0, k);
                self.select(k.0, k)
            }
            Cmd::Dense(n) => {
                self.s.dense = n;
                for v in self.views.values_mut() {
                    v.reveal = true
                }
            }
            Cmd::PlanPanel => {
                self.s.plan_open = !self.s.plan_open;
                self.page = Page::Tree
            }
            Cmd::Agents => {
                self.agents_open = !self.agents_open;
                self.alog = px_agent::log_tail(6)
            }
            Cmd::Bench(mut r, q) => {
                if self.bench.is_some() || r.is_empty() {
                    return;
                }
                if self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
                    self.note("Trwa wykonywanie planu", "Test zmierzyłby prędkość kopiowania, nie dysku.", true);
                    return;
                }
                let f = r.remove(0);
                self.start_bench(f, q, r)
            }
            Cmd::BenchStop => {
                if let Some(b) = &self.bench {
                    b.p.cancel.store(true, Relaxed)
                }
            }
            Cmd::Search(q) => {
                self.query = q;
                self.page = Page::Tree
            }
            Cmd::SelectHits => {
                let f = self.cur();
                let Some(h) = &self.hits else { return };
                let v: HashSet<Key> = h
                    .list
                    .iter()
                    .filter(|x| x.0 == f && !h.prot.contains_key(x))
                    .map(|&(d, i)| (d, RKey::Real(i)))
                    .collect();
                let w = self.view(f);
                w.sel = if w.sel == v { HashSet::new() } else { v };
                self.focus = f
            }
            Cmd::ClearSel => {
                if let Some(v) = self.views.get_mut(&self.focus) {
                    v.sel.clear()
                }
                self.dupsel.clear()
            }
            Cmd::Accept(id, pick) => {
                let Some(p) = self.props.iter().find(|p| p.id == id).cloned() else { return };
                let n = pick.len() as u64;
                let task = p.who.clone();
                let ops: Vec<Op> = pick
                    .iter()
                    .filter_map(|&i| p.items.get(i))
                    .map(|i| Op { task: task.clone(), ..i.op.clone() })
                    .collect();
                if self.edit_plan(|q| {
                    if !task.is_empty() && !q.tasks.iter().any(|t| t.0 == task) {
                        q.tasks.push((task.clone(), format!("Agent {task}")))
                    }
                    for o in ops {
                        if let Some(x) = q.ops.iter().find(|x| px_core::norm(&x.src) == px_core::norm(&o.src)) {
                            return Err(format!(
                                "Masz już w planie własną zmianę: {}. Odznacz tę pozycję albo wycofaj swoją.",
                                x.src
                            ));
                        }
                        q.add(o)?
                    }
                    Ok(())
                }) {
                    px_agent::close(&id, &format!("przyjęte {n} z {}", p.items.len()));
                    self.props.retain(|p| p.id != id);
                    self.s.plan_open = true;
                    self.agents_open = !self.props.is_empty()
                }
            }
            Cmd::Reject(id) => {
                px_agent::close(&id, "odrzucone");
                self.props.retain(|p| p.id != id);
                self.agents_open = !self.props.is_empty()
            }
            Cmd::Block(who) => {
                self.acfg = px_agent::config();
                if let Some(i) = self.acfg.blocked.iter().position(|b| *b == who) {
                    self.acfg.blocked.remove(i);
                } else {
                    self.acfg.blocked.push(who.clone());
                    for p in self.props.iter().filter(|p| p.who == who) {
                        px_agent::close(&p.id, "odrzucone, agent zablokowany")
                    }
                    self.props.retain(|p| p.who != who)
                }
                let r = px_agent::set_config(&self.acfg);
                self.err("Agenci", r)
            }
            Cmd::PauseAgents => {
                self.acfg = px_agent::config();
                self.acfg.paused = !self.acfg.paused;
                let r = px_agent::set_config(&self.acfg);
                self.err("Agenci", r)
            }
            Cmd::DupScan => {
                let d = self.cur();
                let Some(t) = self.trees[d as usize].clone() else { return };
                let p = Arc::new(DupProgress::default());
                (self.dupjob, self.dups) = (Some((d, p.clone())), None);
                self.dupsel.clear();
                self.bg(move || {
                    let v = px_tools::duplicates(&t, ROOT, 1 << 20, &p);
                    Msg::Dups(p, v)
                })
            }
            Cmd::DupSelect => {
                if let Some((d, g)) = &self.dups {
                    let s: HashSet<Id> = g
                        .iter()
                        .flat_map(|v| v.iter().skip(1))
                        .copied()
                        .filter(|&i| self.prot((*d, RKey::Real(i))).is_none())
                        .collect();
                    self.dupsel = if self.dupsel == s { HashSet::new() } else { s }
                }
            }
            Cmd::UnknownOp => {}
        }
    }
    /// Dla każdej grupy duplikatów, z której coś znika: kopie, które zostają (ścieżka, rozmiar, data).
    #[allow(clippy::type_complexity)]
    fn keepers(&self) -> Result<Vec<(String, Vec<(String, u64, u32)>)>, String> {
        let mut out = vec![];
        let (Page::Dups, Some((d, g))) = (self.page, &self.dups) else { return Ok(out) };
        let (t, ix) = (self.cx().tree(*d), self.plan.index());
        for v in g.iter().filter(|v| v.iter().any(|i| self.dupsel.contains(i))) {
            let k: Vec<_> = v
                .iter()
                .filter(|i| !self.dupsel.contains(i))
                .map(|&i| (t.path(i), t.get(i).size, t.get(i).mtime))
                .filter(|x| !matches!(ix.state(&x.0), px_plan::State::Delete(_)))
                .collect();
            if k.is_empty() {
                return Err(format!("{}: pozostałe kopie są zaznaczone albo w planie do usunięcia.", t.name(v[0])));
            }
            out.push((k[0].0.clone(), k));
        }
        Ok(out)
    }
    /// Rzecz, która może czekać na uśpiony dysk: w tle, z komunikatem tylko po błędzie.
    fn later(&self, t: &'static str, f: impl FnOnce() -> Result<(), String> + Send + 'static) {
        self.bg(move || Msg::Note(f().err().map_or(String::new(), |e| format!("{t}: {e}")), true))
    }
    fn err(&mut self, t: &str, r: Result<(), String>) {
        if let Err(e) = r {
            self.note(t, &e, true)
        }
    }
    pub fn start_list(&self) -> Vec<u8> {
        (0..self.disks.len() as u8)
            .filter(|&d| self.start_sel.contains(&self.disks[d as usize].d.root) && !self.disks[d as usize].gone)
            .collect()
    }
    /// Panel bez drzewa: wczytaj ostatni skan, jeśli jest.
    fn need(&mut self, d: u8) {
        if self.trees[d as usize].is_none() && self.disks[d as usize].snap {
            self.load_snap(d)
        }
    }
    fn first_path(&self) -> Option<String> {
        let (d, i) = self.targets().first().and_then(|&k| self.cx().real(k))?;
        Some(self.cx().tree(d).path(i))
    }
    pub fn count_issues(&self) -> (u64, u64) {
        let e = self.issues.iter().filter(|i| i.level == px_plan::Level::Error).count() as u64;
        (e, self.issues.len() as u64 - e)
    }
    fn pick(&mut self, k: Pick) {
        let d = rfd::FileDialog::new();
        self.bg(move || {
            let r = match k {
                Pick::Scan | Pick::Move | Pick::Copy | Pick::Rule(_) => d.pick_folder(),
                Pick::PlanLoad => d.add_filter("Plan", &["filemap", "txt"]).pick_file(),
                Pick::PlanSave => d.add_filter("Plan", &["filemap"]).set_file_name("plan.filemap").save_file(),
                Pick::Csv => d.add_filter("CSV", &["csv"]).set_file_name("pixtree.csv").save_file(),
                Pick::Report => d.add_filter("Tekst", &["txt"]).set_file_name("wydajnosc-dyskow.txt").save_file(),
            };
            r.map_or(Msg::Note(String::new(), false), |p| Msg::Picked(k, p))
        });
    }
    fn setup_struct(&mut self) {
        let f = self.shown().first().copied().unwrap_or(0);
        let open = self.views.get(&f).map(|v| v.open.clone()).unwrap_or_default();
        self.view(ST_L).open.extend(open.iter().copied());
        let mut r: HashSet<Key> = open;
        // miejsca docelowe od razu widać
        for (h, v) in &self.ov.virt {
            let mut k = Some((v.disk, RKey::Virt(*h)));
            while let Some(x) = k {
                let p = self.cx().parent(x);
                if let Some(p) = p {
                    r.insert(p);
                }
                k = p
            }
        }
        self.view(ST_R).open.extend(r);
        for d in self.ov.targets.clone() {
            self.need(d);
            self.view(ST_R).open.insert((d, RKey::Real(ROOT)));
        }
        self.focus = ST_R;
    }
    /// Koniec edycji nazwy: zmiana trafia do planu, nie na dysk.
    pub fn finish_edit(&mut self, ok: bool) {
        let Some(e) = self.edit.take() else { return };
        let name = e.text.trim().to_string();
        if !ok || name.is_empty() || !self.cx().exists(e.key) {
            return;
        }
        if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) || name.ends_with('.') {
            self.note(
                "Tej nazwy Windows nie przyjmie",
                "Nie może mieć znaków \\ / : * ? \" < > | ani kropki na końcu.",
                true,
            );
            return;
        }
        let cx = self.cx();
        let path = match e.key.1 {
            RKey::Virt(_) => cx.path(e.key),
            _ => {
                let (d, i) = cx.real(e.key).unwrap();
                cx.tree(d).path(i)
            }
        };
        let new = format!("{}\\{name}", path.rsplit_once('\\').map_or("", |x| x.0));
        let virt = matches!(e.key.1, RKey::Virt(_));
        if new != path && px_core::norm(&new) != px_core::norm(&path) && cx.at(&new).is_some() {
            self.note("Taka nazwa już tu jest", &new, true);
            return;
        }
        let v = e.view;
        let ok =
            self.edit_plan(|p| {
                if virt {
                    retarget(p, &path, &new);
                    Ok(())
                } else if let Some(o) = p.ops.iter_mut().find(|o| {
                    matches!(o.kind, Kind::Move | Kind::Copy) && px_core::norm(&o.src) == px_core::norm(&path)
                }) {
                    let d = format!("{}\\{name}", o.dst.rsplit_once('\\').map_or("", |x| x.0));
                    o.dst = d;
                    Ok(())
                } else if new == path {
                    p.remove(&path);
                    Ok(())
                } else {
                    p.add(Op { kind: Kind::Rename, src: path.clone(), dst: new.clone(), task: String::new() })
                }
            });
        if ok && virt {
            self.rebuild();
            if let Some(k) = self.cx().at(&new) {
                self.open_to(v, k);
                self.select(v, k)
            }
        }
    }
    /// Katalogi, które odtwarza instalacja albo kompilacja, w przenoszonych folderach.
    fn junk(&mut self) {
        let mut add = vec![];
        for (&(d, id), &i) in &self.ov.mark {
            if self.plan.ops[i].kind != Kind::Move {
                continue;
            }
            let t = self.trees[d as usize].as_ref().unwrap();
            t.walk(id, &mut |k, n| {
                if k != id && self.ov.mark.contains_key(&(d, k)) {
                    return false;
                }
                if !n.is_dir() {
                    return false;
                }
                let has = |p: Id, f: &str| t.kids(p).iter().any(|&c| t.name(c).eq_ignore_ascii_case(f));
                let hit = match t.name(k) {
                    "node_modules" => true,
                    ".next" | ".nuxt" | ".turbo" => has(n.parent, "package.json"),
                    "target" => has(n.parent, "Cargo.toml"),
                    "__pycache__" => true,
                    _ => false,
                };
                if hit {
                    add.push((t.path(k), n.size))
                }
                !hit
            });
        }
        add.retain(|(p, _)| px_plan::protected(p, &self.s.protect).is_none());
        let (n, s) = (add.len() as u64, add.iter().map(|x| x.1).sum());
        if n == 0 {
            self.note("Nic do dodania", "W przenoszonych folderach nie ma node_modules, .next ani target.", false);
            return;
        }
        if self.edit_plan(|p| {
            p.add_many(
                add.into_iter()
                    .map(|(x, _)| Op { kind: Kind::Delete, src: x, dst: String::new(), task: String::new() })
                    .collect(),
            )
        }) {
            self.note(
                &format!("Do usunięcia: {n} {}, {}", plural(n, "folder", "foldery", "folderów"), fmt_size(s)),
                "Odtworzy je instalacja albo kompilacja. Ctrl+Z cofa.",
                false,
            )
        }
    }
    fn undo_hist(&mut self, id: u64, ids: Vec<(u8, Id)>) {
        self.note("Cofam zmianę…", "Przy dużych folderach to potrwa. Nie wyłączaj komputera.", false);
        self.deleting = true;
        let e = self.epoch;
        self.bg(move || Msg::Undone(e, id, ids, safe(|| px_plan::undo(id)).unwrap_or_else(|| Err(CRASH.into()))));
    }
    fn execute(&mut self) {
        if self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
            return;
        }
        if self.working() {
            return;
        }
        if self.disks.iter().any(|d| d.job.is_some()) {
            self.note("Trwa skan", "Wykonaj plan, gdy się skończy.", true);
            return;
        }
        if self.checking || self.dirty {
            self.note("Jeszcze sprawdzam plan", "Spróbuj za chwilę.", false);
            return;
        }
        let (e, _) = self.count_issues();
        if e > 0 || self.plan.ops.is_empty() {
            self.page = Page::Review;
            self.note("Plan ma błędy", "Popraw je przed startem.", true);
            return;
        }
        // duplikat wolno usunąć tylko wtedy, gdy ani on, ani kopia się nie zmieniły i kopia sama nie znika
        self.s.guard.retain(|g| self.plan.ops.iter().any(|o| o.kind == Kind::Delete && o.src == g.0 .0));
        let ix = self.plan.index();
        let bad = self
            .s
            .guard
            .iter()
            .find(|(a, k)| {
                !same(&a.0, a.1, a.2)
                    || !k.iter().any(|k| same(&k.0, k.1, k.2) && !matches!(ix.state(&k.0), px_plan::State::Delete(_)))
            })
            .map(|x| x.0 .0.clone());
        if let Some(p) = bad {
            self.page = Page::Review;
            return self.note(
                "Duplikat albo jego kopia się zmieniły",
                &format!("Wycofaj z planu i poszukaj jeszcze raz: {}", tail(&p, 44)),
                true,
            );
        }
        let p = Arc::new(px_plan::Exec::default());
        let free = self.disks.iter().enumerate().map(|(i, d)| (d.d.free, self.ov.free_after(i, d.d.free).0)).collect();
        self.exec = Some(ExecJob {
            p: p.clone(),
            plan: self.plan.clone(),
            start: Instant::now(),
            report: None,
            free,
            speed: vec![],
            saved: 0,
        });
        self.page = Page::Exec;
        let (plan, o, trees, roots) = (
            self.plan.clone(),
            px_plan::Opts { hash: self.s.hash, permanent: self.s.permanent },
            self.trees.clone(),
            self.roots(),
        );
        self.bg(move || {
            let r = safe(|| px_plan::execute(&plan, o, &p)).unwrap_or_else(|| px_plan::Report {
                failed: vec![(String::new(), CRASH.into())],
                ..Default::default()
            });
            let st = p.status.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let (left, t) = after_exec(&plan, &st, &trees, &roots);
            Msg::Exec(left, r, t)
        });
    }
}

const CRASH: &str = "Błąd programu. Odśwież skan (F5) i sprawdź Historię.";
/// Błąd w wątku nie może zablokować okna na zawsze.
fn safe<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}
/// Skrót zbioru niezależny od kolejności.
fn digest<T: std::hash::Hash>(s: &HashSet<T>) -> u64 {
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
    let b = BuildHasherDefault::<DefaultHasher>::default();
    s.iter().fold(s.len() as u64, |a, x| a.wrapping_add(b.hash_one(x)))
}
/// Plik jest taki sam jak przy skanie.
fn same(p: &str, size: u64, mtime: u32) -> bool {
    std::fs::metadata(p).is_ok_and(|x| {
        x.len() == size
            && x.modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .is_none_or(|t| (t.as_secs() as i64 - mtime as i64).abs() <= 2)
    })
}
/// Zmienia cel wszystkich operacji prowadzących do `old` (albo w głąb) na `new`.
pub fn retarget(p: &mut Plan, old: &str, new: &str) {
    for o in &mut p.ops {
        let f = if o.kind == Kind::NewDir { &mut o.src } else { &mut o.dst };
        if !f.is_empty() && inside(f, old) {
            *f = format!(
                "{}{}",
                new.trim_end_matches('\\'),
                &f.trim_end_matches('\\')[old.trim_end_matches('\\').len()..]
            )
        }
    }
    let gone: Vec<String> = p
        .ops
        .iter()
        .filter(|o| o.kind == Kind::Move && px_core::norm(&o.src) == px_core::norm(&o.dst))
        .map(|o| o.src.clone())
        .collect();
    for g in gone {
        p.remove(&g)
    }
}
/// Plan bez wykonanych operacji i drzewa po zmianach.
fn after_exec(plan: &Plan, st: &[px_plan::Status], trees: &Trees, roots: &[String]) -> (Plan, Vec<(u8, Arc<Tree>)>) {
    let done: Vec<&Op> = plan
        .ops
        .iter()
        .enumerate()
        .filter(|(i, _)| st.get(*i) == Some(&px_plan::Status::Done))
        .map(|(_, o)| o)
        .collect();
    let mut left = plan.clone();
    left.ops = plan
        .ops
        .iter()
        .enumerate()
        .filter(|(i, _)| st.get(*i) != Some(&px_plan::Status::Done))
        .map(|(_, o)| o.clone())
        .collect();
    // najpierw usunięcia, żeby nie jechały razem z folderem
    let mut cut: Trees = trees.clone();
    let rm = |o: &&Op, cut: &mut Trees| {
        if let Some(d) = disk_of(roots, &o.src) {
            if let Some(t) = &mut cut[d] {
                if let Some(id) = t.find(&o.src) {
                    Arc::make_mut(t).remove(id)
                }
            }
        }
    };
    for o in done.iter().filter(|o| o.kind == Kind::Delete) {
        rm(o, &mut cut)
    }
    let mut add: HashMap<usize, (Vec<String>, Vec<(String, usize, Id)>)> = HashMap::new();
    let mut touched: HashSet<usize> = done.iter().filter_map(|o| disk_of(roots, &o.src)).collect();
    // od najgłębszych: to, co wyszło z folderu osobno, nie może pojechać też razem z nim
    let mut order = done.clone();
    order.sort_by_key(|o| std::cmp::Reverse(o.src.matches('\\').count()));
    let src = cut.clone();
    let mut inner: HashMap<(usize, Id), bool> = HashMap::new();
    for o in order {
        match o.kind {
            Kind::NewDir => {
                if let Some(d) = disk_of(roots, &o.src) {
                    add.entry(d).or_default().0.push(o.src.clone())
                }
            }
            Kind::Delete => {}
            k => {
                let Some((s, id)) = disk_of(roots, &o.src).and_then(|s| Some((s, cut[s].as_ref()?.find(&o.src)?)))
                else {
                    continue;
                };
                if let Some(d) = disk_of(roots, &o.dst) {
                    touched.insert(d);
                    add.entry(d).or_default().1.push((o.dst.clone(), s, id))
                }
                if k != Kind::Copy {
                    inner.insert((s, id), true);
                }
            }
        }
    }
    let mut out = vec![];
    for (&(s, id), _) in &inner {
        if let Some(t) = &mut cut[s] {
            Arc::make_mut(t).remove(id)
        }
    }
    for d in touched {
        let Some(t) = &cut[d] else { continue };
        let (dirs, list) = add.remove(&d).unwrap_or_default();
        // źródła bierzemy z drzewa sprzed wycięcia, pomijając węzły z własną operacją
        let srcs: Vec<(String, Tree, Id)> = list
            .iter()
            .filter_map(|(p, s, id)| {
                let t = src[*s].as_ref()?;
                let mut sub = part_of(t, *id, &|k| k != *id && inner.contains_key(&(*s, k)));
                sub.root = p.clone();
                Some((p.clone(), sub, if t.get(*id).is_dir() { ROOT } else { 1 }))
            })
            .collect();
        let refs: Vec<(String, &Tree, Id)> = srcs.iter().map(|(p, t, i)| (p.clone(), t, *i)).collect();
        let n = if dirs.is_empty() && refs.is_empty() { t.clone() } else { Arc::new(t.graft(&dirs, &refs)) };
        if let Err(e) = n.save(&px_core::store::snapshot_path(&roots[d])) {
            eprintln!("{e}")
        }
        out.push((d as u8, n));
    }
    (left, out)
}
/// Samo poddrzewo jako osobne drzewo, bez węzłów wskazanych przez `skip`. Plik zostaje węzłem 1.
pub fn part_of(t: &Tree, id: Id, skip: &dyn Fn(Id) -> bool) -> Tree {
    let mut b = px_core::Builder::new(64);
    let n = t.get(id);
    if !n.is_dir() {
        b.push(ROOT, t.name(id), n.size, n.alloc, n.mtime, n.flags);
        return b.finish("X:\\");
    }
    let mut st = vec![(id, ROOT)];
    while let Some((o, p)) = st.pop() {
        for &k in t.kids(o) {
            let x = t.get(k);
            if x.is_gone() || skip(k) {
                continue;
            }
            let d = x.is_dir();
            let i = b.push(p, t.name(k), if d { 0 } else { x.size }, if d { 0 } else { x.alloc }, x.mtime, x.flags);
            if d {
                st.push((k, i))
            }
        }
    }
    b.finish("X:\\")
}
pub fn find(trees: &Trees, ds: &[u8], q: &str, prot: &[String]) -> Result<Hits, String> {
    let mut h = Hits::default();
    for &d in ds {
        let Some(t) = &trees[d as usize] else { continue };
        for id in px_tools::search(t, q)? {
            if id == ROOT {
                continue;
            }
            h.ids.insert((d, id));
            h.list.push((d, id));
            h.size += t.get(id).size;
        }
    }
    h.list.sort_by_key(|&(d, i)| std::cmp::Reverse(trees[d as usize].as_ref().unwrap().get(i).size));
    // foldery nad trafieniami, od największych trafień
    for &(d, id) in &h.list {
        let t = trees[d as usize].as_ref().unwrap();
        let mut p = t.get(id).parent;
        while h.up.insert((d, p)) {
            h.show.push((d, p));
            if p == ROOT {
                break;
            }
            p = t.get(p).parent
        }
    }
    // ponytail: ochronę sprawdzamy dla 20 000 największych; usuwanie i tak sprawdza każdą ścieżkę ponownie
    for &(d, i) in h.list.iter().take(20000) {
        if let Some(r) = px_plan::protected(&trees[d as usize].as_ref().unwrap().path(i), prot) {
            h.prot_size += trees[d as usize].as_ref().unwrap().get(i).size;
            h.prot.insert((d, i), r);
        }
    }
    for x in &h.list {
        if !h.prot.contains_key(x) {
            *h.free.entry(x.0).or_insert(0) += 1
        }
    }
    Ok(h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rows::tests::{op, two};
    #[test]
    fn trees_after_execution() {
        let (roots, trees) = two();
        std::env::set_var("PIXTREE_HOME", std::env::temp_dir().join("pixtree-test-app"));
        let plan = Plan {
            ops: vec![
                op(Kind::Move, "C:\\A\\proj", "D:\\Nowy\\proj"),
                op(Kind::Delete, "C:\\A\\proj\\node_modules", ""),
                op(Kind::Move, "C:\\A\\inne", "D:\\inne2"),
                op(Kind::Move, "C:\\A\\proj\\film.mp4", "C:\\film.mp4"),
            ],
            tasks: vec![],
        };
        use px_plan::Status::*;
        let (left, t) = after_exec(&plan, &[Done, Done, Failed("x".into()), Done], &trees, &roots);
        assert_eq!(left.ops.len(), 1);
        let c = &t.iter().find(|x| x.0 == 0).unwrap().1;
        let d = &t.iter().find(|x| x.0 == 1).unwrap().1;
        assert_eq!((c.get(ROOT).size, d.get(ROOT).size), (107, 10));
        assert!(c.find("C:\\film.mp4").is_some() && c.find("C:\\A\\inne").is_some() && c.find("C:\\A\\proj").is_none());
        assert!(d.find("D:\\Nowy\\proj").is_some() && d.find("D:\\Nowy\\proj\\film.mp4").is_none());
    }
    #[test]
    fn retarget_moves_whole_branch() {
        let mut p = Plan {
            ops: vec![
                op(Kind::Move, "C:\\a", "D:\\x\\a"),
                op(Kind::NewDir, "D:\\x\\n", ""),
                op(Kind::Move, "C:\\b", "D:\\xy"),
            ],
            tasks: vec![],
        };
        retarget(&mut p, "D:\\x", "E:\\");
        assert_eq!((p.ops[0].dst.as_str(), p.ops[1].src.as_str(), p.ops[2].dst.as_str()), ("E:\\a", "E:\\n", "D:\\xy"));
        assert_eq!(tail("C:\\Users\\ja\\Web\\CMS", 12), "C:…\\Web\\CMS");
    }
}
