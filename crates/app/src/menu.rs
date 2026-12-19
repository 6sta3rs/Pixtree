//! Menu: górne, pod prawym przyciskiem, lista dysków i potwierdzenie usunięcia na stałe w samym menu.
use crate::{app::*, icons::Ic, kit::*, rows::*};
use eframe::egui::{self, pos2, vec2, Align2, Area, Color32, Key as K, Order, Pos2, Rect, Sense, Ui};
use px_core::{fmt_num, fmt_size, plural, ROOT};
use px_plan::Kind;

#[derive(Clone)]
pub struct Act {
    pub ic: Option<Ic>,
    pub label: String,
    pub key: &'static str,
    pub cmd: Cmd,
    pub sub: Vec<Item>,
    pub danger: bool,
    pub off: bool,
    pub check: Option<bool>,
    pub note: String,
}
#[derive(Clone)]
pub enum Item {
    Sep,
    Head(String),
    Act(Act),
    Info(String, String, Color32),
}
pub struct Menu {
    pub at: Pos2,
    pub items: Vec<Item>,
    pub sub: Option<usize>,
    /// rozwinięte "Usunąć na stałe?"
    pub confirm: bool,
    pub top: Option<usize>,
    pub disks: bool,
    pub cur: Option<usize>,
    pub age: u32,
    pub rect: Rect,
}
impl Menu {
    pub fn new(at: Pos2, items: Vec<Item>) -> Self {
        Menu { at, items, sub: None, confirm: false, top: None, disks: false, cur: None, age: 0, rect: Rect::NOTHING }
    }
}
pub fn act(ic: Ic, label: &str, key: &'static str, cmd: Cmd) -> Item {
    Item::Act(Act {
        ic: Some(ic),
        label: label.into(),
        key,
        cmd,
        sub: vec![],
        danger: false,
        off: false,
        check: None,
        note: String::new(),
    })
}
fn on(ok: bool, i: Item) -> Item {
    if let Item::Act(a) = i {
        Item::Act(Act { off: !ok, ..a })
    } else {
        i
    }
}
fn chk(c: bool, label: &str, key: &'static str, cmd: Cmd) -> Item {
    Item::Act(Act {
        ic: None,
        label: label.into(),
        key,
        cmd,
        sub: vec![],
        danger: false,
        off: false,
        check: Some(c),
        note: String::new(),
    })
}
fn with(i: Item, sub: Vec<Item>) -> Item {
    if let Item::Act(a) = i {
        Item::Act(Act { sub, ..a })
    } else {
        i
    }
}
fn note(i: Item, n: &str) -> Item {
    if let Item::Act(a) = i {
        Item::Act(Act { note: n.into(), key: "", ..a })
    } else {
        i
    }
}
fn forever() -> Item {
    Item::Act(Act {
        ic: Some(Ic::Trash),
        label: "Usuń na stałe…".into(),
        key: "Shift+Del",
        cmd: Cmd::Forever,
        sub: vec![],
        danger: true,
        off: false,
        check: None,
        note: String::new(),
    })
}

pub const TOP: [&str; 6] = ["Plik", "Skan", "Widok", "Plan", "Narzędzia", "Ustawienia"];
pub fn top_items(a: &App, i: usize) -> Vec<Item> {
    use Cmd::*;
    let d = a.cur();
    let has = a.trees.get(d as usize).is_some_and(|t| t.is_some());
    let plan = !a.plan.ops.is_empty();
    let job = a.disks.get(d as usize).is_some_and(|x| x.job.is_some());
    match i {
        0 => vec![
            act(Ic::Folder, "Skanuj folder…", "Ctrl+O", PickDialog(Pick::Scan)),
            on(a.disks.get(d as usize).is_some_and(|x| x.snap), act(Ic::File, "Wczytaj ostatni skan", "", LoadSnap(d))),
            on(has, act(Ic::Data, "Eksportuj do CSV…", "", PickDialog(Pick::Csv))),
            Item::Sep,
            act(Ic::Trash, "Otwórz Kosz Windows", "", RecycleBin),
            Item::Sep,
            act(Ic::Cross, "Zamknij", "Alt+F4", Quit),
        ],
        1 => vec![
            on(!job, act(Ic::Scan, "Skanuj ponownie", "F5", ScanShown(None))),
            on(!job, act(Ic::Lock, "Skan szybki (administrator)", "", ScanShown(Some(true)))),
            on(!job, act(Ic::Refresh, "Skan zwykły", "", ScanShown(Some(false)))),
            on(job, act(Ic::Cross, "Zatrzymaj skan", "Esc", StopScan(d))),
            Item::Sep,
            act(Ic::Drive, "Wybierz dyski…", "", Page(crate::app::Page::Start)),
        ],
        2 => {
            let p = a.page;
            vec![
                chk(p == crate::app::Page::Tree && !a.map_full, "Drzewo folderów", "", Page(crate::app::Page::Tree)),
                chk(a.s.map_open, "Treemapa", "M", Map),
                chk(a.map_full, "Treemapa na całe okno", "F11", MapFull),
                chk(a.shown().len() > 1, "Dyski obok siebie", "Ctrl+2", Columns),
                chk(
                    p == crate::app::Page::Struct,
                    "Struktura: teraz i szkic",
                    "Ctrl+3",
                    Page(crate::app::Page::Struct),
                ),
                chk(p == crate::app::Page::Types, "Typy plików", "Ctrl+4", Page(crate::app::Page::Types)),
                chk(a.s.plan_open, "Panel planu", "", PlanPanel),
                Item::Sep,
                Item::Head("Wiersze".into()),
                chk(a.s.dense == 0, "gęste", "", Dense(0)),
                chk(a.s.dense == 1, "zwykłe", "", Dense(1)),
                chk(a.s.dense == 2, "duże", "", Dense(2)),
                Item::Sep,
                on(a.shown().len() > 1, act(Ic::Columns, "Przywróć układ paneli", "", ResetLay)),
            ]
        }
        3 => vec![
            on(plan, act(Ic::Move, "Przejrzyj plan", "Ctrl+P", Page(crate::app::Page::Review))),
            on(plan, act(Ic::Model, "Rozdziel na dyski…", "", Page(crate::app::Page::Table))),
            on(plan, act(Ic::Check, "Sprawdź plan", "", PlanCheck)),
            on(plan, act(Ic::Trash, "Usuń z przenoszonych node_modules, .next, target", "", Junk)),
            Item::Sep,
            act(Ic::Open, "Wczytaj plan…", "", PickDialog(Pick::PlanLoad)),
            on(plan, act(Ic::File, "Zapisz plan jako…", "", PickDialog(Pick::PlanSave))),
            on(plan, act(Ic::Cross, "Wyczyść plan", "", PlanClear)),
            Item::Sep,
            on(!a.undo.is_empty(), act(Ic::Undo, "Cofnij", "Ctrl+Z", Undo)),
        ],
        4 => vec![
            act(Ic::Gauge, "Testuj wydajność dysków…", "Ctrl+B", Page(crate::app::Page::Bench)),
            on(has, act(Ic::Copy, "Duplikaty", "", Page(crate::app::Page::Dups))),
            on(has, act(Ic::Data, "Największe pliki", "", Page(crate::app::Page::Types))),
            act(Ic::Undo, "Historia zmian", "Ctrl+H", Page(crate::app::Page::History)),
            act(Ic::Agent, "Agenci", "", Agents),
            Item::Sep,
            act(Ic::Refresh, "Sprawdź aktualizacje", "", CheckUpdate),
        ],
        _ => vec![],
    }
}
pub fn scan_menu(ds: &[u8]) -> Menu {
    let mut v = vec![Item::Head("Jak skanować?".into())];
    let d = ds.first().copied().unwrap_or(0);
    if ds.len() == 1 {
        v.push(note(act(Ic::Lock, "Szybko", "", Cmd::Scan(d, Some(true))), "zgoda administratora"));
        v.push(note(act(Ic::Scan, "Zwyczajnie", "", Cmd::Scan(d, Some(false))), "bez zgody, wolniej"))
    } else {
        v.push(note(act(Ic::Lock, "Szybko", "", Cmd::ScanShown(Some(true))), "zgoda administratora"));
        v.push(note(act(Ic::Scan, "Zwyczajnie", "", Cmd::ScanShown(Some(false))), "bez zgody, wolniej"))
    }
    v.push(Item::Sep);
    v.push(Item::Info("Wybór na stałe: Ustawienia, Skanowanie".into(), String::new(), DIM));
    Menu::new(pos2(190.0, 62.0), v)
}
/// Foldery, do których warto przenieść: cele z planu, potem główne foldery innych dysków.
fn targets(a: &App, kind: Kind) -> Vec<Item> {
    let mut v: Vec<Item> = vec![];
    let mut seen: Vec<String> = vec![];
    for o in a.plan.ops.iter().rev() {
        if let Some((p, _)) = o.dst.rsplit_once('\\') {
            let p = if p.len() == 2 { format!("{p}\\") } else { p.to_string() };
            if o.kind == Kind::Rename || seen.contains(&p) || seen.len() >= 8 {
                continue;
            }
            v.push(note(act(Ic::Folder, &tail(&p, 34), "", Cmd::PlanTo(kind, p.clone())), "w planie"));
            seen.push(p);
        }
    }
    let cur = a.cur();
    for (i, d) in a.disks.iter().enumerate() {
        if i as u8 == cur || d.gone || seen.contains(&d.d.root) {
            continue;
        }
        v.push(note(
            act(Ic::Drive, &d.title(), "", Cmd::PlanTo(kind, d.d.root.clone())),
            &format!("wolne {}", fmt_size(d.d.free)),
        ));
    }
    if !v.is_empty() {
        v.push(Item::Sep)
    }
    v.push(act(
        Ic::Open,
        "Wybierz folder…",
        "",
        Cmd::PickDialog(if kind == Kind::Move { Pick::Move } else { Pick::Copy }),
    ));
    v
}
/// Menu wiersza w drzewie. `map`: otwarte na treemapie.
pub fn row_menu(a: &App, k: Key, at: Pos2, map: bool) -> Menu {
    use Cmd::*;
    if k.1 == RKey::Real(ROOT) {
        return disk_menu(a, k.0, at);
    }
    let n = a.targets().len();
    let cx = a.cx();
    let real = cx.real(k);
    let virt = matches!(k.1, RKey::Virt(_));
    let here = matches!(k.1, RKey::Real(_));
    let plan =
        real.is_some_and(|(d, i)| a.ov.op_of(cx.tree(d), d, i).is_some() || a.ov.part.contains_key(&(d, i))) || virt;
    let mut v = vec![];
    if map {
        if let Some((d, i)) = real {
            v.push(note(act(Ic::Search, "Powiększ", "", MapZoom(d, i)), "Dwuklik"));
            v.push(act(Ic::Open, "Pokaż w drzewie", "", Reveal(k)))
        }
    }
    if n > 1 {
        v.push(Item::Head(format!(
            "{n} {} · {}",
            plural(n as u64, "zaznaczony", "zaznaczone", "zaznaczonych"),
            fmt_size(a.target_sum().0)
        )));
    } else if let Some((d, i)) = real {
        if !map {
            v.push(act(if cx.tree(d).get(i).is_dir() { Ic::Open } else { Ic::File }, "Otwórz", "", Open))
        }
        if virt {
            v.push(act(Ic::MoveL, "Pokaż, skąd przyjdzie", "", Reveal((d, RKey::Real(i)))))
        } else if let Some(h) = a.ov.place.get(&(d, i)) {
            v.push(act(Ic::Move, "Pokaż, dokąd trafi", "", Reveal((a.ov.virt[h].disk, RKey::Virt(*h)))))
        }
        v.push(act(Ic::Folder, "Pokaż w Eksploratorze", "Ctrl+E", Explorer));
        if !map {
            v.push(act(Ic::Term, "Otwórz terminal tutaj", "Ctrl+T", Terminal))
        }
    }
    v.push(act(Ic::Copy, if n > 1 { "Kopiuj ścieżki" } else { "Kopiuj ścieżkę" }, "Ctrl+Shift+C", CopyPath));
    if let (false, Some((d, i)), 1) = (map, real, n) {
        v.push(act(Ic::Treemap, "Pokaż w treemapie", "M", MapZoom(d, i)))
    }
    let mine = real.is_some_and(|(d, i)| {
        let p = cx.tree(d).path(i);
        a.s.protect.iter().any(|q| px_core::norm(q) == px_core::norm(&p))
    });
    if real.is_some() && here {
        v.push(act(Ic::Lock, if mine { "Zdejmij ochronę" } else { "Chroń przed usunięciem" }, "", Protect))
    }
    v.push(Item::Sep);
    v.push(Item::Head(if virt { "Plan" } else { "Dodaj do planu" }.into()));
    v.push(with(act(Ic::Move, "Przenieś do", "F6", PickDialog(Pick::Move)), targets(a, Kind::Move)));
    if !virt {
        v.push(with(act(Ic::Copy, "Kopiuj do", "", PickDialog(Pick::Copy)), targets(a, Kind::Copy)))
    }
    if n == 1 {
        v.push(act(Ic::Edit, "Zmień nazwę", "F2", Rename))
    }
    if cx.is_dir(k) && n == 1 {
        v.push(act(Ic::Plus, "Nowy folder w środku", "Ctrl+N", NewDir(Some(k))))
    }
    if here {
        v.push(act(Ic::Cross, "Usuń w planie", "P", PlanDel))
    }
    if plan {
        v.push(act(Ic::Undo, "Wycofaj z planu", "", PlanRemove))
    }
    if here && real.is_some() {
        v.push(Item::Sep);
        v.push(Item::Head("Od razu".into()));
        v.push(act(Ic::Trash, "Do Kosza", "Del", Recycle));
        v.push(forever());
        if n == 1 {
            v.push(Item::Sep);
            v.push(act(Ic::File, "Właściwości", "Alt+Enter", Props))
        }
    }
    Menu::new(at, v)
}
pub fn disk_menu(a: &App, d: u8, at: Pos2) -> Menu {
    use Cmd::*;
    let x = &a.disks[d as usize];
    let root = x.d.root.clone();
    let mut v = vec![
        act(Ic::Gauge, "Testuj wydajność…", "Ctrl+B", Bench(vec![root.clone()], true)),
        act(Ic::Scan, "Skanuj ponownie", "F5", Scan(d, None)),
        act(Ic::Folder, "Pokaż w Eksploratorze", "Ctrl+E", ExplorerPath(root.clone())),
        act(Ic::Treemap, "Pokaż treemapę dysku", "M", MapZoom(d, ROOT)),
        act(Ic::Plus, "Nowy folder na dysku", "Ctrl+N", NewDir(Some((d, RKey::Real(ROOT))))),
        Item::Sep,
    ];
    v.extend(bench_info(a, &root));
    v.push(Item::Sep);
    v.push(on(a.shown().len() > 1, act(Ic::Cross, "Zamknij panel dysku", "Ctrl+W", Toggle(d))));
    v.push(act(Ic::File, "Właściwości dysku", "Alt+Enter", Props));
    Menu::new(at, v)
}
fn bench_info(a: &App, root: &str) -> Vec<Item> {
    let i = |l: &str, r: String, c| Item::Info(l.into(), r, c);
    match a.s.bench.get(root).and_then(|b| b.first()) {
        None => vec![Item::Head("Wydajność".into()), i("jeszcze nie mierzona", String::new(), DIM)],
        Some(b) => {
            let mut v = vec![Item::Head(format!("Wydajność, test {}", when(b.when)))];
            for (k, l, c) in [
                (0, "odczyt ciągły", RD),
                (1, "zapis ciągły", WR),
                (2, "odczyt losowy 1 MB", RD),
                (3, "odczyt losowy 64 KB", RD),
            ] {
                v.push(i(l, mbs(b.mbs[k]), c))
            }
            v.push(i("czas dostępu", b.access_ms.map_or("—".into(), |m| format!("{m:.1} ms").replace('.', ",")), WH));
            v
        }
    }
}
pub fn mbs(v: Option<f32>) -> String {
    v.map_or("—".into(), |m| {
        if m >= 100.0 {
            format!("{} MB/s", fmt_num(m.round() as u64))
        } else {
            format!("{m:.1} MB/s").replace('.', ",")
        }
    })
}

fn height(i: &Item) -> f32 {
    match i {
        Item::Sep => 9.0,
        Item::Head(_) => 21.0,
        Item::Act(_) => 22.0,
        Item::Info(..) => 18.0,
    }
}
fn width(v: &[Item]) -> f32 {
    v.iter()
        .map(|i| match i {
            Item::Act(a) => {
                w(&a.label, 12.0)
                    + 34.0
                    + w(if a.note.is_empty() { a.key } else { &a.note }, 11.0)
                    + if a.sub.is_empty() { 40.0 } else { 50.0 }
            }
            Item::Info(l, r, _) => w(l, 12.0) + w(r, 12.0) + 60.0,
            Item::Head(s) => w(s, 11.0) + 24.0,
            _ => 0.0,
        })
        .fold(230.0, f32::max)
        .ceil()
}
fn place(ctx: &egui::Context, at: Pos2, s: egui::Vec2) -> Pos2 {
    let r = ctx.content_rect();
    let x = if at.x + s.x > r.right() - 4.0 { (at.x - s.x).max(4.0) } else { at.x };
    pos2(x.round(), at.y.min(r.bottom() - s.y - 4.0).max(4.0).round())
}
/// Rysuje listę; zwraca (kliknięty, najechany).
fn list(
    ui: &mut Ui,
    r: Rect,
    v: &[Item],
    cur: Option<usize>,
    confirm: Option<&(String, String, String)>,
    hold: &mut f32,
) -> (Option<usize>, Option<usize>, bool) {
    let p = ui.painter().clone();
    p.add(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) }.as_shape(r, 3.0));
    boxed(&p, r, CARD, EDGE2);
    let (mut y, mut hit, mut hov, mut cancel) = (r.top() + 5.0, None, None, false);
    let mut done = false;
    for (i, it) in v.iter().enumerate() {
        let hh = height(it);
        let row = r4(r.left() + 1.0, y, r.width() - 2.0, hh);
        let cy = row.center().y;
        match it {
            Item::Sep => line(&p, r.left() + 1.0, cy.round(), r.width() - 2.0),
            Item::Head(s) => {
                t(&p, r.left() + 12.0, cy, s, DIM, 11.0);
            }
            Item::Info(l, v, c) => {
                t(&p, r.left() + 34.0, cy, l, DIM, 12.0);
                tr(&p, r.right() - 12.0, cy, v, *c, 12.0);
            }
            Item::Act(a) if a.danger && confirm.is_some() => {
                let (path, info, warn) = confirm.unwrap();
                let b = r4(r.left() + 3.0, y, r.width() - 6.0, CONF);
                p.rect(
                    b,
                    3.0,
                    Color32::from_rgb(0x2A, 0x17, 0x17),
                    egui::Stroke::new(1.0, RM),
                    egui::StrokeKind::Inside,
                );
                ic(&p, Ic::Trash, b.left() + 14.0, y + 13.0, RM, 1.0);
                t(&p, r.left() + 34.0, y + 13.0, "Usunąć na stałe?", RM, 12.0);
                let mw = b.width() - 18.0;
                tm(&p, b.left() + 9.0, y + 35.0, path, WH, 12.0, mw);
                tm(&p, b.left() + 9.0, y + 53.0, info, TX, 12.0, mw);
                tm(&p, b.left() + 9.0, y + 71.0, warn, TX, 12.0, mw);
                if button(ui, r4(b.left() + 9.0, y + 84.0, mw, 23.0), "Anuluj", None, St::Plain) {
                    cancel = true
                }
                let h = r4(b.left() + 9.0, y + 113.0, mw, 23.0);
                let re = ui.interact(h, ui.scope_id().with("hold"), Sense::click_and_drag());
                re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Przytrzymaj, żeby usunąć"));
                let down = re.is_pointer_button_down_on() || re.has_focus() && ui.input(|i| i.key_down(K::Space));
                *hold = if down { *hold + ui.input(|i| i.stable_dt).min(0.1) } else { 0.0 };
                if down {
                    ui.ctx().request_repaint()
                }
                p.rect_filled(h, 3.0, Color32::from_rgb(0x1A, 0x11, 0x11));
                p.rect_filled(
                    Rect::from_min_size(h.min, vec2(h.width() * (*hold / 1.0).min(1.0), h.height())),
                    3.0,
                    Color32::from_rgb(0x8A, 0x35, 0x35),
                );
                p.rect_stroke(h, 3.0, egui::Stroke::new(1.0, RM), egui::StrokeKind::Inside);
                tc(&p, h, "Przytrzymaj, żeby usunąć", WH, 12.0);
                if *hold >= 1.0 {
                    *hold = 0.0;
                    done = true;
                    hit = Some(i)
                }
                y += CONF - hh;
            }
            Item::Act(a) => {
                let re = ui.interact(row, ui.scope_id().with(i), if a.off { Sense::hover() } else { Sense::click() });
                re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !a.off, &a.label));
                let h = re.hovered() || cur == Some(i);
                if h && !a.off {
                    fill(&p, row, EDGE)
                }
                if re.hovered() {
                    hov = Some(i)
                }
                let c = if a.off {
                    GD
                } else if a.danger {
                    RM
                } else if h {
                    WH
                } else {
                    TX
                };
                if let Some(x) = a.ic {
                    ic(&p, x, r.left() + 17.0, cy, c, 1.0)
                }
                if a.check == Some(true) {
                    ic(&p, Ic::Check, r.left() + 17.0, cy, WH, 1.0)
                }
                t(&p, r.left() + 34.0, cy, &a.label, c, 12.0);
                if !a.sub.is_empty() {
                    ic(&p, Ic::TriR, r.right() - 14.0, cy, DIM, 1.0);
                }
                tr(
                    &p,
                    r.right() - if a.sub.is_empty() { 12.0 } else { 26.0 },
                    cy,
                    if a.note.is_empty() { a.key } else { &a.note },
                    DIM,
                    11.0,
                );
                if re.clicked() {
                    hit = Some(i)
                }
            }
        }
        y += hh;
    }
    let _ = done;
    (if cancel { Some(usize::MAX) } else { hit }, hov, done)
}
const CONF: f32 = 142.0;

pub fn draw(a: &mut App, ui: &mut Ui) {
    let Some(mut m) = a.menu.take() else { return };
    let ctx = ui.ctx().clone();
    m.age += 1;
    if m.disks {
        return disks(a, &ctx, m);
    }
    let conf = m.confirm.then(|| confirm_text(a));
    let extra = if m.confirm { CONF - 22.0 } else { 0.0 };
    let size = vec2(width(&m.items), m.items.iter().map(height).sum::<f32>() + 10.0 + extra);
    let at = if m.top.is_some() { m.at } else { place(&ctx, m.at, size) };
    let r = Rect::from_min_size(at, size);
    m.rect = r;
    // klawiatura
    let acts: Vec<usize> =
        m.items.iter().enumerate().filter(|(_, i)| matches!(i, Item::Act(a) if !a.off)).map(|x| x.0).collect();
    let (up, down, enter, esc, right) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, K::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, K::ArrowDown),
            !m.confirm && i.consume_key(egui::Modifiers::NONE, K::Enter),
            i.consume_key(egui::Modifiers::NONE, K::Escape),
            i.consume_key(egui::Modifiers::NONE, K::ArrowRight),
        )
    });
    if (up || down) && !acts.is_empty() {
        let at = m.cur.and_then(|c| acts.iter().position(|&x| x == c));
        m.cur = Some(
            acts[match at {
                None => {
                    if down {
                        0
                    } else {
                        acts.len() - 1
                    }
                }
                Some(i) => (i + if down { 1 } else { acts.len() - 1 }) % acts.len(),
            }],
        );
    }
    if right {
        m.sub = m.cur.filter(|&c| matches!(&m.items[c], Item::Act(a) if !a.sub.is_empty()))
    }
    let mut hold = a.hold;
    let (hit, hov, done) = Area::new(egui::Id::unique("menu"))
        .order(Order::Foreground)
        .fixed_pos(r.min)
        .constrain(false)
        .show(&ctx, |ui| {
            ui.allocate_space(size);
            list(ui, r, &m.items, m.cur.or(m.sub), conf.as_ref(), &mut hold)
        })
        .inner;
    a.hold = hold;
    if let Some(h) = hov {
        m.cur = None;
        m.sub = matches!(&m.items[h], Item::Act(x) if !x.sub.is_empty()).then_some(h)
    }
    let mut hit = hit.or(if enter { m.cur } else { None });
    let mut inside = r;
    let mut run = None;
    if let Some(Item::Act(x)) = m.sub.map(|s| m.items[s].clone()) {
        let y = r.top() + 5.0 + m.items[..m.sub.unwrap()].iter().map(height).sum::<f32>() - 5.0;
        let s = vec2(width(&x.sub), x.sub.iter().map(height).sum::<f32>() + 10.0);
        let w = ctx.content_rect();
        let px = if r.right() + s.x > w.right() { r.left() - s.x + 2.0 } else { r.right() - 2.0 };
        let q = Rect::from_min_size(pos2(px, y.min(w.bottom() - s.y - 4.0).max(4.0)), s);
        let (h, _, _) = Area::new(egui::Id::unique("submenu"))
            .order(Order::Foreground)
            .fixed_pos(q.min)
            .constrain(false)
            .show(&ctx, |ui| {
                ui.allocate_space(s);
                list(ui, q, &x.sub, None, None, &mut 0.0)
            })
            .inner;
        if let Some(Item::Act(b)) = h.and_then(|h| x.sub.get(h)) {
            run = Some(b.cmd.clone())
        }
        inside = inside.union(q);
        if hit == m.sub {
            hit = None
        }
    }
    if hit == Some(usize::MAX) {
        m.confirm = false;
        hit = None
    }
    if let Some(Item::Act(x)) = hit.and_then(|h| m.items.get(h)) {
        if x.danger && !done {
            m.confirm = true;
            m.sub = None
        } else {
            run = Some(x.cmd.clone())
        }
    }
    let out = m.age > 1
        && ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer.interact_pos().is_some_and(|p| !inside.contains(p) && !(m.top.is_some() && p.y < 30.0))
        });
    match run {
        Some(c) => {
            a.hold = 0.0;
            a.cmds.push(c)
        }
        None if esc || out => a.hold = 0.0,
        None => a.menu = Some(m),
    }
}
fn confirm_text(a: &App) -> (String, String, String) {
    let t = a.targets();
    let cx = a.cx();
    let (s, f) = a.target_sum();
    let one = if t.len() == 1 {
        tail(&short(&cx.path(t[0])), 27)
    } else {
        format!("{} {}", t.len(), plural(t.len() as u64, "zaznaczony", "zaznaczone", "zaznaczonych"))
    };
    let back = !t.is_empty()
        && t.iter().all(|&k| matches!(cx.name(k).as_str(), "node_modules" | ".next" | "target" | "__pycache__"));
    (
        one,
        format!("{} · {} {}", fmt_size(s), fmt_num(f), plural(f, "plik", "pliki", "plików")),
        if back { "Wrócą po instalacji zależności." } else { "Nie można tego cofnąć." }.into(),
    )
}

/// Lista dysków pod przyciskiem wyboru: klik przechodzi, pole pokazuje obok.
fn disks(a: &mut App, ctx: &egui::Context, mut m: Menu) {
    let list: Vec<u8> = (0..a.disks.len() as u8).filter(|&d| !a.disks[d as usize].gone).collect();
    let size = vec2(680.0, 34.0 + list.len() as f32 * 30.0 + 13.0 + 3.0 * 24.0 + 6.0);
    let r = Rect::from_min_size(m.at, size);
    m.rect = r;
    let mut run = None;
    let mut over = None;
    Area::new(egui::Id::unique("dyski")).order(Order::Foreground).fixed_pos(r.min).constrain(false).show(ctx, |ui| {
        ui.allocate_space(size);
        let p = ui.painter().clone();
        p.add(
            egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) }
                .as_shape(r, 3.0),
        );
        boxed(&p, r, CARD, EDGE2);
        let x = r.left();
        t(&p, x + 12.0, r.top() + 17.0, "Pokaż dyski", DIM, 11.0);
        for (s, at) in [("skan", 330.0), ("wolne", 450.0), ("odczyt", 560.0), ("zapis", 668.0)] {
            tr(&p, x + at, r.top() + 17.0, s, DIM, 11.0);
        }
        for (i, &d) in list.iter().enumerate() {
            let k = &a.disks[d as usize];
            let row = r4(x + 1.0, r.top() + 32.0 + i as f32 * 30.0, size.x - 2.0, 30.0);
            let re = ui.interact(row, ui.scope_id().with(("d", d)), Sense::click());
            let cb = ui.interact(r4(x + 6.0, row.top(), 28.0, 30.0), ui.scope_id().with(("c", d)), Sense::click());
            re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, k.title()));
            cb.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::CheckBox,
                    true,
                    a.shown().contains(&d),
                    format!("Pokaż {}", k.letter()),
                )
            });
            if re.hovered() || cb.hovered() {
                fill(&p, row, EDGE);
                over = Some((d, row))
            }
            let cy = row.center().y;
            check(&p, x + 14.0, cy, a.shown().contains(&d));
            ic(&p, if k.d.root.len() > 3 { Ic::Folder } else { Ic::Drive }, x + 43.0, cy, TX, 1.0);
            tm(&p, x + 58.0, cy, &k.title(), WH, 12.0, 160.0);
            let st = if k.job.is_some() {
                "trwa".to_string()
            } else if let Some(t) = &a.trees[d as usize] {
                when(t.scanned_at)
            } else if k.snap {
                "zapisany".into()
            } else {
                "brak".into()
            };
            tr(&p, x + 330.0, cy, &st, DIM, 11.0);
            tr(&p, x + 450.0, cy, &fmt_size(k.d.free), WH, 12.0);
            let b = a.s.bench.get(&k.d.root).and_then(|b| b.first());
            tr(&p, x + 560.0, cy, &mbs(b.and_then(|b| b.mbs[0])), if b.is_some() { RD } else { GD }, 12.0);
            tr(&p, x + 668.0, cy, &mbs(b.and_then(|b| b.mbs[1])), if b.is_some() { WR } else { GD }, 12.0);
            if cb.clicked() {
                run = Some((Cmd::Toggle(d), false))
            } else if re.clicked() {
                run = Some((Cmd::Only(d), true))
            }
        }
        let y = r.top() + 32.0 + list.len() as f32 * 30.0 + 6.0;
        line(&p, x + 1.0, y, size.x - 2.0);
        for (i, (c, l, key, cmd)) in [
            (Ic::Gauge, "Testuj wydajność dysków…", "Ctrl+B", Cmd::Page(Page::Bench)),
            (Ic::Folder, "Dodaj folder albo dysk sieciowy…", "", Cmd::PickDialog(Pick::Scan)),
            (Ic::Refresh, "Odśwież listę dysków", "", Cmd::Refresh),
        ]
        .into_iter()
        .enumerate()
        {
            let row = r4(x + 1.0, y + 5.0 + i as f32 * 24.0, size.x - 2.0, 24.0);
            let re = ui.interact(row, ui.scope_id().with(("a", i)), Sense::click());
            re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, l));
            if re.hovered() {
                fill(&p, row, EDGE)
            }
            ic(&p, c, x + 20.0, row.center().y, TX, 1.0);
            t(&p, x + 36.0, row.center().y, l, TX, 12.0);
            tr(&p, x + 668.0, row.center().y, key, DIM, 11.0);
            if re.clicked() {
                run = Some((cmd, true))
            }
        }
        if let Some((d, row)) = over {
            disk_card(a, &p.with_clip_rect(ui.ctx().content_rect()), pos2(r.right() + 6.0, row.top()), d)
        }
    });
    let (esc, out) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, K::Escape),
            m.age > 1 && i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p)),
        )
    });
    let close = run.as_ref().is_some_and(|r| r.1) || esc || out;
    if let Some((c, _)) = run {
        a.cmds.push(c)
    }
    if !close {
        a.menu = Some(m)
    }
}
/// Parametry dysku: zmierzone prędkości i dane z systemu.
pub fn disk_card(a: &App, p: &egui::Painter, at: Pos2, d: u8) {
    let k = &a.disks[d as usize];
    let mut v: Vec<(String, String, Color32)> = vec![];
    for i in bench_info(a, &k.d.root) {
        if let Item::Info(l, r, c) = i {
            v.push((l, r, c))
        }
    }
    let n = v.len();
    for (l, r) in [
        ("model", k.d.model.clone()),
        ("typ", k.kind()),
        (
            "system plików",
            if k.d.cluster > 0 { format!("{}, klaster {} KB", k.d.fs, k.d.cluster / 1024) } else { k.d.fs.clone() },
        ),
        ("pojemność", fmt_size(k.d.total)),
    ] {
        if !r.is_empty() {
            v.push((l.into(), r, TX))
        }
    }
    let width = v.iter().map(|(a, b, _)| w(a, 12.0) + w(b, 12.0) + 48.0).fold(290.0, f32::max);
    let b = a.s.bench.get(&k.d.root).and_then(|b| b.first()).map(|b| format!("test {}", when(b.when)));
    let h = 34.0 + v.len() as f32 * 18.0 + 14.0 + if b.is_some() { 22.0 } else { 0.0 };
    let r = Rect::from_min_size(place(p.ctx(), at, vec2(width, h)), vec2(width, h));
    boxed(p, r, CARD, EDGE2);
    ic(p, Ic::Drive, r.left() + 19.0, r.top() + 17.0, WH, 1.0);
    tb(p, r.left() + 34.0, r.top() + 17.0, &k.title(), WH, 12.0);
    line(p, r.left() + 1.0, r.top() + 32.0, width - 2.0);
    let mut y = r.top() + 46.0;
    for (i, (l, s, c)) in v.iter().enumerate() {
        if i == n {
            line(p, r.left() + 1.0, y - 7.0, width - 2.0);
            y += 6.0
        }
        t(p, r.left() + 12.0, y, l, DIM, 12.0);
        tr(p, r.right() - 12.0, y, s, *c, 12.0);
        y += 18.0;
    }
    if let Some(b) = b {
        t(p, r.left() + 12.0, y + 3.0, &b, DIM, 11.0);
    }
    let _ = Align2::LEFT_TOP;
}
