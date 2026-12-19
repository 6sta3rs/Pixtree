#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Okno programu: pasek tytułu, dyski, ścieżka, panele i stopka.
mod app;
mod icons;
mod kit;
mod layout;
mod map;
mod menu;
mod pages;
mod pane;
mod rows;
mod script;
mod update;

use app::*;
use eframe::egui::{
    self, pos2, vec2, CursorIcon, Margin, Rect, ResizeDirection, Sense, TextEdit, Ui, ViewportBuilder, ViewportCommand,
};
use icons::Ic;
use kit::*;
use px_core::{fmt_num, fmt_size, plural, ROOT};
use rows::*;
use std::sync::atomic::Ordering::Relaxed;

const TITLE: f32 = 30.0;
const STRIP: f32 = 92.0;
const TOP: f32 = 123.0;
const FOOT: f32 = 24.0;

fn main() -> eframe::Result {
    let s = Settings::load();
    let script = script::Script::load();
    let size = if script.is_some() { (1440.0, 900.0) } else { s.size };
    let o = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("pixtree")
            .with_inner_size(vec2(size.0, size.1))
            .with_min_inner_size(vec2(900.0, 560.0))
            .with_decorations(false)
            .with_icon(icon()),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "pixtree",
        o,
        Box::new(|cc| Ok(Box::new(App::new(cc, std::env::args().skip(1).collect(), script)))),
    )
}
/// Ikona okna i paska zadań: ten sam znak co na ekranie startowym.
fn icon() -> egui::IconData {
    let (n, u) = (64usize, 4usize);
    let mut b = vec![0u8; n * n * 4];
    let mut q = |x: usize, y: usize, w: usize, h: usize, c: [u8; 3]| {
        for j in y..y + h {
            for i in x..x + w {
                let o = (j * n + i) * 4;
                b[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255])
            }
        }
    };
    q(0, 0, 16 * u, 16 * u, [0x11; 3]);
    for (x, y, w, h) in
        [(0, 0, 64, 5), (0, 59, 64, 5), (0, 0, 5, 64), (59, 0, 5, 64), (31, 0, 5, 64), (0, 39, 34, 5), (33, 25, 31, 5)]
    {
        q(x, y, w, h, [255; 3])
    }
    q(9, 9, 18, 26, [0x4D, 0xA6, 0xFF]);
    q(40, 9, 15, 12, [0xFF, 0x4D, 0xB8]);
    q(9, 48, 18, 7, [0xFF, 0xD4, 0x2A]);
    q(40, 34, 15, 21, [0x35, 0xE0, 0x7F]);
    egui::IconData { rgba: b, width: n as u32, height: n as u32 }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(mut s) = self.script.take() {
            s.busy = self.boot.is_some()
                || self.deleting
                || self.disks.iter().any(|d| d.job.is_some())
                || self.dupjob.is_some()
                || self.bench.is_some()
                || matches!(self.upd, update::State::Checking | update::State::Installing(..))
                || self.exec.as_ref().is_some_and(|e| e.report.is_none());
            s.input(ctx, raw);
            self.script = Some(s);
        }
    }
    fn ui(&mut self, ui: &mut Ui, _f: &mut eframe::Frame) {
        let t0 = std::time::Instant::now();
        self.frame(ui);
        if let Some(s) = &mut self.script {
            s.frames.push(t0.elapsed().as_secs_f32() * 1e3)
        }
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for d in &self.disks {
            if let Some(j) = &d.job {
                j.p.cancel.store(true, Relaxed)
            }
        }
        if let Some(b) = &self.bench {
            b.p.cancel.store(true, Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(400))
        }
        self.s.save()
    }
}
impl App {
    fn frame(&mut self, ui: &mut Ui) {
        let a = self;
        a.tick();
        let ctx = ui.ctx().clone();
        pane::keys(a, &ctx);
        let r = ctx.content_rect();
        fill(ui.painter(), r, BG);
        a.hover = None;
        title_bar(a, ui, r);
        let full = matches!(a.page, Page::Start | Page::Settings);
        let body;
        if full {
            body = Rect::from_min_max(pos2(r.left(), TITLE + 1.0), r.max);
            pages::draw(a, ui, body)
        } else {
            strip(a, ui, r);
            path_bar(a, ui, r);
            body = Rect::from_min_max(pos2(r.left(), TOP), pos2(r.right(), r.bottom() - FOOT));
            if a.page == Page::Tree {
                content(a, ui, body)
            } else {
                pages::draw(a, ui, body)
            }
            footer(a, ui, r);
        }
        pane::drag_end(a, &ctx);
        if a.page == Page::Tree && a.s.plan_open && !a.map_full && a.s.plan_pos != 4 {
            let mut z = body;
            if a.s.map_open {
                z.max.y -= (body.height() * a.s.map_h).round()
            }
            if a.hits.is_some() {
                z.max.y -= 48.0
            }
            pages::plan_panel(a, ui, z)
        }
        if a.agents_open && !full {
            pages::agents(a, ui, body)
        }
        menu::draw(a, ui);
        if ctx.input(|i| i.viewport().close_requested())
            && (a.deleting || a.exec.as_ref().is_some_and(|e| e.report.is_none()))
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            a.note(
                "Jeszcze pracuję na plikach",
                if a.deleting {
                    "Zamknij okno, gdy usuwanie albo cofanie się skończy."
                } else {
                    "Zatrzymaj wykonywanie planu albo poczekaj na koniec."
                },
                true,
            );
        }
        toast(a, &ctx, r);
        if !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            edges(ui, r);
            if a.script.is_none() {
                a.s.size = (r.width(), r.height())
            }
        }
        // układ i pokazane dyski zapamiętują się same
        if a.boot.is_none() {
            // dopóki dyski się nie wczytały, układ jest pusty i skasowałby zapamiętany
            a.s.shown = a.shown().iter().map(|&d| a.disks[d as usize].d.root.clone()).collect();
            a.s.lay = a.lay.clone();
        }
        for c in std::mem::take(&mut a.cmds) {
            a.run(c);
            ctx.request_repaint()
        }
    }
}

fn title_bar(a: &mut App, ui: &Ui, r: Rect) {
    let ctx = ui.ctx().clone();
    let p = ui.painter();
    let bar = r4(r.left(), r.top(), r.width(), TITLE);
    fill(p, bar, PAN);
    line(p, r.left(), TITLE, r.width());
    let cy = 15.0;
    let drag = ui.interact(bar, ui.scope_id().with("title"), Sense::click_and_drag());
    if drag.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag)
    }
    let maxed = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if drag.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maxed))
    }
    ic(p, Ic::Treemap, 20.0, cy, WH, 1.0);
    // zeskanowane dyski, także te ze schowanym panelem
    let names: Vec<String> =
        a.disks.iter().zip(&a.trees).filter(|(d, t)| t.is_some() || d.snap).map(|(d, _)| d.letter()).collect();
    let mut x = tb(
        p,
        34.0,
        cy,
        &if names.is_empty() {
            "pixtree".into()
        } else {
            format!(
                "{} pixtree",
                elide(&names.iter().map(|n| format!("[{n}]")).collect::<Vec<_>>().join(", "), 12.5, 280.0)
            )
        },
        WH,
        12.5,
    ) + 18.0;
    for (i, l) in menu::TOP.iter().enumerate() {
        let b = r4(x, 3.0, w(l, 12.0) + 20.0, 24.0);
        let re = ui.interact(b, ui.scope_id().with(("top", i)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *l));
        let open = a.menu.as_ref().and_then(|m| m.top) == Some(i);
        if open || re.hovered() || i == 5 && a.page == Page::Settings {
            p.rect_filled(b, 3.0, SELB);
        }
        t(p, b.left() + 10.0, cy, l, if open || re.hovered() { WH } else { TX }, 12.0);
        let show = re.clicked() || a.menu.as_ref().is_some_and(|m| m.top.is_some() && !open) && re.hovered();
        if i == 5 {
            if re.clicked() {
                a.menu = None;
                a.cmds.push(if a.page == Page::Settings { Cmd::Back } else { Cmd::Page(Page::Settings) })
            }
        } else if open && re.clicked() {
            a.menu = None
        } else if show {
            let mut m = menu::Menu::new(pos2(b.left(), TITLE), menu::top_items(a, i));
            m.top = Some(i);
            a.menu = Some(m)
        }
        x = b.right();
    }
    if matches!(a.upd, update::State::Found(_) | update::State::Ready(_)) {
        let (l, b) = ("● Nowa wersja", r4(x + 8.0, 3.0, w("● Nowa wersja", 12.0) + 16.0, 24.0));
        let re = ui.interact(b, ui.scope_id().with("upd"), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, l));
        if re.hovered() {
            p.rect_filled(b, 3.0, SELB);
        }
        t(p, b.left() + 8.0, cy, l, AD, 12.0);
        if re.clicked() {
            a.cmds.push(Cmd::Updates)
        }
    }
    for (i, n) in ["Zamknij", "Maksymalizuj", "Minimalizuj"].iter().enumerate() {
        let b = r4(r.right() - 38.0 * (i as f32 + 1.0) - 4.0, 0.0, 38.0, TITLE);
        let re = ui.interact(b, ui.scope_id().with(("win", i)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *n));
        if re.hovered() {
            fill(p, b, if i == 0 { egui::Color32::from_rgb(0xC4, 0x2B, 0x1C) } else { SELB })
        }
        let (c, q) = (b.center().round(), if re.hovered() { WH } else { TX });
        match i {
            0 => ic(p, Ic::Cross, c.x, c.y, q, 1.0),
            1 => {
                p.rect_stroke(
                    Rect::from_center_size(c, vec2(9.0, 9.0)),
                    0.0,
                    egui::Stroke::new(1.0, q),
                    egui::StrokeKind::Inside,
                );
                if maxed {
                    fill(p, r4(c.x - 2.0, c.y - 7.0, 9.0, 1.0), q);
                    fill(p, r4(c.x + 6.0, c.y - 7.0, 1.0, 9.0), q)
                }
            }
            _ => fill(p, r4(c.x - 4.0, c.y, 9.0, 1.0), q),
        }
        if re.clicked() {
            ctx.send_viewport_cmd(match i {
                0 => ViewportCommand::Close,
                1 => ViewportCommand::Maximized(!maxed),
                _ => ViewportCommand::Minimized(true),
            })
        }
    }
}
fn edges(ui: &Ui, r: Rect) {
    use ResizeDirection::*;
    let g = 4.0;
    for (i, (q, d, c)) in [
        (r4(r.left(), r.top(), r.width(), 3.0), North, CursorIcon::ResizeNorth),
        (r4(r.left(), r.bottom() - g, r.width(), g), South, CursorIcon::ResizeSouth),
        (r4(r.left(), r.top(), g, r.height()), West, CursorIcon::ResizeWest),
        (r4(r.right() - g, r.top(), g, r.height()), East, CursorIcon::ResizeEast),
        (r4(r.left(), r.top(), 8.0, 8.0), NorthWest, CursorIcon::ResizeNorthWest),
        (r4(r.right() - 8.0, r.top(), 8.0, 8.0), NorthEast, CursorIcon::ResizeNorthEast),
        (r4(r.left(), r.bottom() - 8.0, 8.0, 8.0), SouthWest, CursorIcon::ResizeSouthWest),
        (r4(r.right() - 8.0, r.bottom() - 8.0, 8.0, 8.0), SouthEast, CursorIcon::ResizeSouthEast),
    ]
    .into_iter()
    .enumerate()
    {
        let re = ui.interact(q, ui.scope_id().with(("edge", i)), Sense::drag());
        if re.hovered() {
            ui.ctx().set_cursor_icon(c)
        }
        if re.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(d))
        }
    }
}

fn strip(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter();
    line(p, r.left(), STRIP, r.width());
    let shown = a.shown();
    let cur = a.cur();
    // wybór dysków
    let b = r4(10.0, 36.0, 174.0, 24.0);
    let re = ui.interact(b, ui.scope_id().with("drives"), Sense::click());
    re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Wybierz dyski"));
    let open = a.menu.as_ref().is_some_and(|m| m.disks);
    boxed(p, b, if re.hovered() { EDGE } else { BTN }, if open { WH } else { EDGE });
    ic(p, Ic::Drive, 24.0, 48.0, WH, 1.0);
    let l = match shown.len() {
        0 => "Wybierz dyski".into(),
        1 => a.disks[shown[0] as usize].title(),
        2 => format!(
            "{} {}: 2 dyski",
            a.disks[shown[0] as usize].letter(),
            a.disks[shown[1] as usize].letter().trim_end_matches(':')
        ),
        n => format!("{n} {}", plural(n as u64, "dysk", "dyski", "dysków")),
    };
    tm(p, 38.0, 48.0, &l, WH, 12.0, 120.0);
    ic(p, Ic::Caret, 171.0, 48.0, TX, 1.0);
    if re.clicked() {
        if open {
            a.menu = None
        } else {
            let mut m = menu::Menu::new(pos2(10.0, 62.0), vec![]);
            m.disks = true;
            a.menu = Some(m);
            a.cmds.push(Cmd::Refresh)
        }
    }
    // skan
    let Some(d) = a.disks.get(cur as usize) else { return };
    let job = d
        .job
        .as_ref()
        .map(|j| (j.start.elapsed().as_secs_f32(), j.p.bytes.load(Relaxed), j.p.files.load(Relaxed), j.load, j.mode));
    if job.is_some_and(|j| !j.3) {
        if button(ui, r4(190.0, 36.0, 84.0, 24.0), "Stop", Some(Ic::Cross), St::Plain) {
            a.cmds.push(Cmd::StopScan(cur))
        }
    } else if button(ui, r4(190.0, 36.0, 84.0, 24.0), "Skanuj", Some(Ic::Scan), St::Plain) {
        a.cmds.push(Cmd::ScanShown(None))
    }
    let d = &a.disks[cur as usize];
    let used = d.d.total.saturating_sub(d.d.free).max(1);
    let (tx, right, f) = match (job, &a.trees[cur as usize]) {
        (Some((_, _, _, true, _)), _) => ("wczytuję skan".into(), String::new(), 0.5),
        (Some((s, b, _, _, _)), _) => {
            let f = (b as f32 / used as f32).min(0.99);
            (
                if d.d.root.len() <= 3 { format!("skanowanie {:.0}%", f * 100.0) } else { "skanowanie".into() },
                format!("{s:.1} s").replace('.', ","),
                f,
            )
        }
        (None, Some(t)) => (
            if d.stale {
                "skan nieaktualny, F5".into()
            } else {
                format!("skan gotowy w {}", format!("{:.1} s", t.secs).replace('.', ","))
            },
            when(t.scanned_at),
            1.0,
        ),
        _ => ("bez skanu".into(), String::new(), 0.0),
    };
    t(
        p,
        10.0,
        71.0,
        &tx,
        if job.is_some() {
            WH
        } else if d.stale {
            HIT
        } else {
            DIM
        },
        11.0,
    );
    tr(p, 274.0, 71.0, &right, DIM, 11.0);
    bar(p, 10.0, 83.0, f, if job.is_some() { WH } else { GD }, 53, 5.0);
    // statystyki dysków: dwa, gdy się mieszczą, inaczej aktywny
    let list = if shown.len() == 2 && r.width() > 1200.0 { shown.clone() } else { vec![cur] };
    let mut x = 282.0;
    for i in list {
        let d = &a.disks[i as usize];
        fill(p, r4(x, 38.0, 1.0, 48.0), LN);
        ic(p, if d.d.root.len() > 3 { Ic::Folder } else { Ic::Drive }, x + 15.0, 45.0, WH, 1.0);
        tb(p, x + 28.0, 45.0, &elide(&d.title(), 12.0, 160.0), WH, 12.0);
        tr(p, x + 266.0, 45.0, &fmt_size(d.d.total), DIM, 12.0);
        bar(p, x + 8.0, 61.0, d.d.total.saturating_sub(d.d.free) as f32 / d.d.total.max(1) as f32, BAR, 52, 10.0);
        t(p, x + 8.0, 79.0, &format!("zajęte {}", fmt_size(d.d.total.saturating_sub(d.d.free))), TX, 12.0);
        trb(p, x + 266.0, 79.0, &format!("wolne {}", fmt_size(d.d.free)), WH, 12.0);
        x += 276.0;
    }
    fill(p, r4(x, 38.0, 1.0, 48.0), LN);
    // gdzie jestem
    let x = x + 9.0;
    let room = r.right() - x - 60.0;
    let sel = a.targets();
    if sel.len() > 1 {
        let s = a.target_sum().0;
        ic(p, Ic::Check, x + 6.0, 45.0, WH, 1.0);
        tb(
            p,
            x + 20.0,
            45.0,
            &format!("{} {}", sel.len(), plural(sel.len() as u64, "zaznaczony", "zaznaczone", "zaznaczonych")),
            WH,
            12.0,
        );
        t(p, x, 62.0, &fmt_size(s), TX, 12.0);
        tm(
            p,
            x,
            79.0,
            &format!(
                "{} zajętego miejsca na {}",
                format!("{:.1}%", s as f32 / used as f32 * 100.0).replace('.', ","),
                d.letter()
            ),
            DIM,
            12.0,
            room,
        );
    } else if let Some(&k) = sel.first() {
        let cx = a.cx();
        let (s, f) = cx.size(k, false);
        ic(p, if cx.is_dir(k) { Ic::Open } else { Ic::File }, x + 6.0, 45.0, WH, 1.0);
        tb(
            p,
            x + 20.0,
            45.0,
            &elide(
                &format!(
                    "Jesteś w: {}",
                    if k.1 == RKey::Real(ROOT) { a.disks[k.0 as usize].letter() } else { cx.name(k) }
                ),
                12.0,
                room,
            ),
            WH,
            12.0,
        );
        t(p, x, 62.0, &format!("{} · {} {}", fmt_size(s), fmt_num(f), plural(f, "plik", "pliki", "plików")), TX, 12.0);
        let l = match k.1 {
            RKey::Virt(h) => match a.ov.virt[&h].src {
                Some((d, _)) => format!("przyjdzie z {}", a.disks[d as usize].letter()),
                None => format!("nowy folder na {}", a.disks[k.0 as usize].letter()),
            },
            RKey::Ghost(d, _) => format!("przyjdzie z {}", a.disks[d as usize].letter()),
            RKey::Real(ROOT) => if d.d.root.len() > 3 { "cały folder" } else { "cały dysk" }.into(),
            _ => format!(
                "{} zajętego miejsca na {}",
                format!("{:.1}%", s as f32 / used as f32 * 100.0).replace('.', ","),
                d.letter()
            ),
        };
        tm(p, x, 79.0, &l, DIM, 12.0, room);
    }
    // dodaj dysk
    let b = r4(r.right() - 36.0, 50.0, 24.0, 24.0);
    let re = ui.interact(b, ui.scope_id().with("add"), Sense::click());
    re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Pokaż kolejny dysk"));
    boxed(p, b, if re.hovered() { EDGE } else { BTN }, EDGE);
    ic(p, Ic::Plus, b.center().x, b.center().y, if re.hovered() { WH } else { TX }, 1.0);
    if re.clicked() {
        let v: Vec<menu::Item> = (0..a.disks.len() as u8)
            .filter(|d| !shown.contains(d) && !a.disks[*d as usize].gone)
            .map(|d| menu::act(Ic::Drive, &a.disks[d as usize].title(), "", Cmd::Toggle(d)))
            .chain([
                menu::Item::Sep,
                menu::act(Ic::Folder, "Dodaj folder albo dysk sieciowy…", "", Cmd::PickDialog(Pick::Scan)),
            ])
            .collect();
        a.menu = Some(menu::Menu::new(pos2(r.right() - 12.0, 78.0), v));
    }
}

fn path_bar(a: &mut App, ui: &mut Ui, r: Rect) {
    let p = &ui.painter().clone();
    line(p, r.left(), TOP - 1.0, r.width());
    let cy = 107.0;
    let sw = 360.0f32.min(r.width() * 0.34);
    let s = r4(r.right() - sw - 12.0, 96.0, sw, 23.0);
    // ścieżka: każdy człon klikalny
    let k =
        a.views.get(&a.focus).and_then(|v| v.active).filter(|k| a.trees.get(k.0 as usize).is_some_and(|t| t.is_some()));
    if let Some(k) = k {
        let cx = a.cx();
        let mut chain = vec![k];
        let mut q = cx.parent(k);
        while let Some(x) = q {
            chain.push(x);
            q = cx.parent(x)
        }
        chain.reverse();
        let names: Vec<String> = chain
            .iter()
            .map(|&k| {
                let n = cx.name(k);
                if k.1 == RKey::Real(ROOT) {
                    tail(&n, 40)
                } else {
                    n
                }
            })
            .collect();
        let room = s.left() - 30.0;
        let wide = |from: usize| names[from..].iter().map(|n| w(n, 12.0) + 21.0).sum::<f32>();
        let mut from = 0;
        while from + 1 < names.len() && wide(from) > room - if from > 0 { 24.0 } else { 0.0 } {
            from += 1
        }
        let mut x = 12.0;
        if from > 0 {
            x = t(p, x, cy, "… ", DIM, 12.0)
        }
        for i in from..names.len() {
            let last = i + 1 == names.len();
            let nm = elide(&names[i], 12.0, room - x);
            let re = ui.interact(r4(x, 96.0, w(&nm, 12.0), 22.0), ui.scope_id().with(("crumb", i)), Sense::click());
            x = t(p, x, cy, &nm, if last || re.hovered() { WH } else { DIM }, 12.0);
            if re.clicked() {
                let k = chain[i];
                let v = a.focus;
                a.select(v, k);
                a.open_to(v, k)
            }
            if !last {
                x = t(p, x + 7.0, cy, "›", GD, 12.0) + 7.0
            }
        }
    }
    // szukanie
    let on = !a.query.is_empty();
    boxed(
        p,
        s,
        PAN,
        if a.qerr.is_some() {
            RM
        } else if on {
            HIT
        } else {
            EDGE
        },
    );
    ic(p, Ic::Search, s.left() + 14.0, cy, if on { HIT } else { DIM }, 1.0);
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(s).id_salt("search"));
    let e = ui2.put(
        Rect::from_min_max(s.min + vec2(28.0, 2.0), s.max - vec2(58.0, 2.0)),
        TextEdit::singleline(&mut a.query)
            .id(egui::Id::unique("q"))
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .font(egui::FontId::monospace(12.0))
            .text_color(WH)
            .desired_width(sw - 90.0)
            .align(egui::Align2::LEFT_CENTER)
            .hint_text(egui::RichText::new("Szukaj, np. node_modules").color(GREY).monospace().size(12.0)),
    );
    if std::mem::take(&mut a.qfocus) {
        e.request_focus()
    }
    if e.has_focus() && a.page != Page::Tree && on {
        a.page = Page::Tree
    }
    if e.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        // kolejny Enter idzie do następnego trafienia
        let d = a.cur();
        if let Some(h) = &a.hits {
            let n = h.list.iter().filter(|h| h.0 == d).count();
            if n > 0 {
                let &(d, i) = h.list.iter().filter(|h| h.0 == d).nth(a.hit_at % n).unwrap();
                a.hit_at += 1;
                a.cmds.push(Cmd::Reveal((d, RKey::Real(i))));
                a.qfocus = true
            }
        }
    }
    if on {
        let b = r4(s.right() - 24.0, s.top(), 24.0, s.height());
        let re = ui.interact(b, ui.scope_id().with("qx"), Sense::click());
        ic(p, Ic::Cross, b.center().x, cy, if re.hovered() { WH } else { DIM }, 1.0);
        if re.clicked() {
            a.end_search()
        }
    } else {
        tr(p, s.right() - 10.0, cy, "Ctrl+F", DIM, 11.0);
    }
}

fn content(a: &mut App, ui: &Ui, body: Rect) {
    let p = ui.painter();
    let mut b = body;
    if !a.query.is_empty() {
        b.min.y += 33.0;
        hit_bar(a, ui, Rect::from_min_max(body.min, pos2(body.right(), b.min.y)))
    }
    if a.s.plan_open && a.s.plan_pos == 4 && b.width() > 900.0 {
        b.max.x -= 264.0;
        pages::plan_panel(a, ui, Rect::from_min_max(b.min, body.max))
    }
    let n = if a.map_full || a.hits.is_some() { a.targets().len() } else { 0 };
    if (a.hits.is_some() || a.map_full && n > 1) && a.lay.is_some() {
        b.max.y -= 44.0;
        bulk(a, ui, Rect::from_min_max(pos2(b.left(), b.max.y), pos2(b.right(), body.bottom())))
    }
    if a.s.map_open {
        let h = if a.map_full { b.height() } else { (b.height() * a.s.map_h).round().min(b.height() - 60.0) };
        let m = Rect::from_min_max(pos2(b.left(), b.bottom() - h), b.max);
        map::head(a, ui, Rect::from_min_size(m.min, vec2(m.width(), 29.0)), b);
        let q = Rect::from_min_max(pos2(m.left(), m.top() + 29.0), m.max);
        if a.map_full {
            pane::panes(a, ui, q);
            return;
        }
        let d = a.cur();
        map::draw(a, ui, q, d);
        b.max.y = m.top();
    }
    if a.lay.is_none() {
        t(p, b.left() + 34.0, b.top() + 40.0, "Wybierz dysk z listy w lewym górnym rogu.", DIM, 12.0);
        return;
    }
    pane::panes(a, ui, b);
    // brak dostępu: ile i co z tym zrobić
    let d = a.cur();
    let denied = a.trees[d as usize].as_ref().map_or(0, |t| t.denied.len()) as u64;
    if denied > 0 && !a.admin && !a.fs_seen && a.hits.is_none() && !a.s.map_open && a.disks[d as usize].job.is_none() {
        let full = b.width() > 900.0 && !(a.s.plan_open && a.s.plan_pos == 3);
        let c = r4(
            b.left() + 12.0,
            b.bottom() - 70.0,
            if full { b.width() - 30.0 } else { (b.width() - 320.0).clamp(420.0, 860.0) },
            58.0,
        );
        let l = a.trees[d as usize]
            .as_ref()
            .unwrap()
            .denied
            .iter()
            .take(5)
            .map(|p| p.rsplit('\\').next().unwrap_or(p).to_string())
            .collect::<Vec<_>>()
            .join(", ");
        egui::Area::new(egui::Id::unique("denied")).order(egui::Order::Middle).fixed_pos(c.min).constrain(false).show(
            ui.ctx(),
            |ui| {
                ui.allocate_space(c.size());
                let p = ui.painter().clone();
                boxed(&p, c, egui::Color32::from_rgb(0x17, 0x16, 0x10), egui::Color32::from_rgb(0x6A, 0x5C, 0x1C));
                ic(&p, Ic::Warn, c.left() + 20.0, c.center().y, HIT, 1.0);
                tb(
                    &p,
                    c.left() + 40.0,
                    c.top() + 20.0,
                    &elide(
                        &format!(
                            "{} {} bez dostępu, rozmiar nie jest policzony",
                            fmt_num(denied),
                            plural(denied, "folder", "foldery", "folderów")
                        ),
                        12.0,
                        c.width() - 310.0,
                    ),
                    WH,
                    12.0,
                );
                tm(&p, c.left() + 40.0, c.top() + 39.0, &l, DIM, 11.0, c.width() - 310.0);
                if button(
                    ui,
                    r4(c.right() - 254.0, c.center().y - 13.0, 206.0, 26.0),
                    "Skanuj jako administrator",
                    Some(Ic::Lock),
                    St::Plain,
                ) {
                    a.cmds.push(Cmd::Scan(d, Some(true)))
                }
                let x = ui.interact(
                    r4(c.right() - 38.0, c.top(), 34.0, c.height()),
                    ui.scope_id().with("x"),
                    Sense::click(),
                );
                ic(&p, Ic::Cross, c.right() - 21.0, c.center().y, if x.hovered() { WH } else { DIM }, 1.0);
                if x.clicked() {
                    a.fs_seen = true
                }
            },
        );
    }
}
fn hit_bar(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter();
    fill(p, r, egui::Color32::from_rgb(0x1C, 0x1A, 0x10));
    line(p, r.left(), r.bottom() - 1.0, r.width());
    let cy = r.center().y;
    if let Some(e) = &a.qerr {
        tm(p, 12.0, cy, e, RM, 12.0, r.width() - 24.0);
        return;
    }
    let Some(h) = &a.hits else {
        t(p, 12.0, cy, "Szukam…", DIM, 12.0);
        return;
    };
    let n = h.list.len() as u64;
    tb(
        p,
        12.0,
        cy,
        &format!("{} {} · {}", fmt_num(n), plural(n, "trafienie", "trafienia", "trafień"), fmt_size(h.size)),
        HIT,
        12.5,
    );
    let c = a.cur();
    let free = h.free.get(&c).copied().unwrap_or(0);
    let segs = ["reszta na szaro", "tylko trafienia", "zaznaczone"];
    let sw: f32 = segs.iter().map(|s| (w(s, 12.0) + 18.0).round() + 4.0).sum();
    let x = r.right() - 12.0 - sw;
    let (s, _) = seg(ui, x, cy, &segs, a.qmode as usize);
    if let Some(i) = s {
        a.qmode = i as u8;
        a.rev += 1;
        for d in a.shown() {
            a.view(d).scroll = 0.0
        }
    }
    let l = format!("Zaznacz niechronione ({})", fmt_num(free as u64));
    let bw = w(&l, 12.0) + 40.0;
    if button(
        ui,
        r4(x - bw - 12.0, cy - 11.0, bw, 22.0),
        &l,
        Some(Ic::Check),
        if free > 0 { St::Plain } else { St::Off },
    ) {
        a.cmds.push(Cmd::SelectHits)
    }
}
/// Dolny pasek działań na wielu zaznaczonych.
fn bulk(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter();
    fill(p, r, PAN);
    line(p, r.left(), r.top(), r.width());
    let sel = a.views.get(&a.cur()).map_or(0, |v| v.sel.len());
    let v = if sel > 0 { a.targets() } else { Default::default() };
    let (s, f) = if sel > 0 { a.target_sum() } else { (0, 0) };
    let n = v.len() as u64;
    tb(
        p,
        12.0,
        r.top() + 15.0,
        &if n == 0 {
            "Nic nie zaznaczono".into()
        } else {
            format!("Zaznaczone: {n} {} · {}", plural(n, "element", "elementy", "elementów"), fmt_size(s))
        },
        WH,
        12.0,
    );
    let sub = match &a.hits {
        Some(h) if !h.prot.is_empty() => {
            let n = h.prot.len() as u64;
            format!(
                "{} {} ({})",
                fmt_num(n),
                plural(
                    n,
                    "chroniony zostaje na miejscu",
                    "chronione zostają na miejscu",
                    "chronionych zostaje na miejscu"
                ),
                fmt_size(h.prot_size)
            )
        }
        _ if n > 0 => format!("{} {}", fmt_num(f), plural(f, "plik", "pliki", "plików")),
        _ => String::new(),
    };
    t(p, 12.0, r.top() + 31.0, &sub, DIM, 11.0);
    let on = n > 0;
    let y = r.top() + 9.0;
    let o = |s: St| if on { s } else { St::Off };
    let z = r.right() - 12.0;
    if button(ui, r4(z - 140.0, y, 140.0, 26.0), "Usuń na stałe…", None, o(St::Danger)) {
        if let Some(&k) = v.first() {
            let mut m = menu::row_menu(a, k, pos2(z - 250.0, y - 170.0), false);
            m.items.retain(|i| matches!(i, menu::Item::Act(a) if a.danger));
            m.confirm = true;
            a.menu = Some(m)
        }
    }
    if button(ui, r4(z - 268.0, y, 120.0, 26.0), "Do Kosza", Some(Ic::Trash), o(St::Plain)) {
        a.cmds.push(Cmd::Recycle)
    }
    if button(ui, r4(z - 416.0, y, 140.0, 26.0), "Dodaj do planu", Some(Ic::Plus), o(St::Primary)) {
        a.cmds.push(Cmd::PlanDel)
    }
    if button(ui, r4(z - 544.0, y, 120.0, 26.0), "Odznacz", Some(Ic::Cross), o(St::Plain)) {
        a.cmds.push(Cmd::ClearSel)
    }
}

fn footer(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter();
    let y = r.bottom() - FOOT;
    fill(p, r4(r.left(), y, r.width(), FOOT), PAN);
    line(p, r.left(), y, r.width());
    let cy = y + 12.5;
    let mut x = r.right() - 12.0;
    let page = a.page;
    let np = a.props.len();
    for (l, i, on, c) in [
        (
            "Plan".to_string(),
            Ic::Panel,
            page == Page::Tree && a.s.plan_open && !a.map_full
                || matches!(page, Page::Review | Page::Exec | Page::Result | Page::Table),
            Cmd::PlanPanel,
        ),
        ("Treemapa".into(), Ic::Treemap, page == Page::Tree && a.s.map_open, Cmd::Map),
        ("Kolumny".into(), Ic::Columns, page == Page::Tree && a.shown().len() > 1, Cmd::Columns),
        (
            "Struktura".into(),
            Ic::Model,
            page == Page::Struct,
            Cmd::Page(if page == Page::Struct { Page::Tree } else { Page::Struct }),
        ),
        (if np > 0 { format!("Agenci {np}") } else { "Agenci".into() }, Ic::Agent, a.agents_open, Cmd::Agents),
    ] {
        let bw = w(&l, 12.0) + 34.0;
        let b = r4(x - bw, y + 2.0, bw, 20.0);
        let re = ui.interact(b, ui.scope_id().with(("ft", i as u8)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &l));
        if on || re.hovered() {
            p.rect_filled(b, 3.0, if on { SELB } else { SOFT });
        }
        let c2 = if np > 0 && i == Ic::Agent {
            HIT
        } else if on || re.hovered() {
            WH
        } else {
            DIM
        };
        ic(p, i, b.left() + 13.0, cy, c2, 1.0);
        t(p, b.left() + 25.0, cy, &l, c2, 12.0);
        if re.clicked() {
            a.cmds.push(c)
        }
        x -= bw + 4.0;
    }
    let room = x - 24.0;
    if let Some(d) = a.shown().into_iter().find(|&d| a.disks[d as usize].job.as_ref().is_some_and(|j| !j.load)) {
        let c = a.disks[d as usize].job.as_ref().unwrap().p.current.lock().unwrap().clone();
        t(p, 12.0, cy, &format!("Czytam: {}", tail(&c, (room / (12.0 * CW)) as usize - 8)), TX, 12.0);
        return;
    }
    let hint = match page {
        Page::Tree if !a.query.is_empty() && a.hover.is_none() => {
            Some("Enter: pierwsze trafienie   Spacja: zaznacz   Esc: zamknij szukanie")
        }
        Page::Tree if a.map_full && a.hover.is_none() => {
            Some("Dwuklik: wejdź   Backspace: wyżej   Kółko: przybliż   Przeciągnij: zaznacz ramką")
        }
        Page::Struct if a.hover.is_none() => {
            Some("Przeciągnij, żeby przenieść   F2: zmień nazwę   Ctrl+N: nowy folder   Del: usuń w planie")
        }
        Page::Review => Some("Dwuklik pokazuje pozycję w drzewie, prawy przycisk wycofuje ją z planu"),
        Page::Exec => Some("Oryginały są usuwane dopiero po sprawdzeniu kopii"),
        Page::Result => Some("Raport jest w Historii. Cofnięcie przenosi foldery z powrotem"),
        Page::History => Some("Historia obejmuje tylko zmiany zrobione w pixtree"),
        Page::Types | Page::Dups => Some("~ oznacza Twój folder użytkownika"),
        Page::Table => Some("Litera wybiera dysk, brak zostawia folder na miejscu"),
        Page::Bench => Some(if a.bench.is_some() {
            "Esc zatrzymuje test"
        } else {
            "Wartości są zmierzone przez pixtree na Twoich dyskach"
        }),
        _ => None,
    };
    if let Some(h) = hint {
        tm(p, 12.0, cy, h, DIM, 12.0, room);
        return;
    }
    let k = a
        .hover
        .or_else(|| a.views.get(&a.focus).and_then(|v| v.active))
        .filter(|k| a.trees.get(k.0 as usize).is_some_and(|t| t.is_some()));
    let Some(k) = k else { return };
    let cx = a.cx();
    let here = cx.path(k);
    let (from, arrow, to, c) = match k.1 {
        RKey::Real(i) => match cx.planned(k.0, i) {
            Some(t) => {
                let d = a.ov.op_of(cx.tree(k.0), k.0, i).and_then(|o| a.ov.dst.get(&o.0).copied());
                (here, "→", t, pane::disk_color(a, d))
            }
            None => (here, "", String::new(), TX),
        },
        _ => match cx.real(k) {
            Some((d, i)) => (here, "←", cx.tree(d).path(i), pane::disk_color(a, Some(k.0))),
            None => (here, "", "nowy folder w planie".into(), AD),
        },
    };
    let half = if to.is_empty() { room } else { (room * 0.5).max(room - w(&to, 12.0) - 40.0) };
    let x = t(p, 12.0, cy, &tail(&from, (half / (12.0 * CW)) as usize), WH, 12.0);
    let x = t(p, x + 14.0, cy, arrow, DIM, 12.0);
    t(p, x + 14.0, cy, &tail(&to, ((room - x) / (12.0 * CW)).max(0.0) as usize), c, 12.0);
}

fn toast(a: &mut App, ctx: &egui::Context, r: Rect) {
    let Some(x) = &a.toast else { return };
    if x.title.is_empty() {
        a.toast = None;
        return;
    }
    let bw = x.btn.as_ref().map_or(0.0, |b| w(&b.0, 12.0) + 44.0);
    let wd =
        (w(&x.title, 12.0).max(w(&x.text, 12.0)) + bw + 84.0).clamp(280.0, (r.width() - 600.0).clamp(400.0, 860.0));
    let h = if x.text.is_empty() { 34.0 } else { 46.0 };
    let q = r4(
        (r.center().x - wd / 2.0).round(),
        r.bottom()
            - FOOT
            - h
            - if a.page == Page::Tree && (a.hits.is_some() || a.map_full) || a.page == Page::Dups {
                58.0
            } else {
                14.0
            },
        wd,
        h,
    );
    let (mut run, mut shut) = (None, false);
    egui::Area::new(egui::Id::unique("toast")).order(egui::Order::Foreground).fixed_pos(q.min).constrain(false).show(
        ctx,
        |ui| {
            ui.allocate_space(q.size());
            let p = ui.painter().clone();
            boxed(&p, q, CARD, if x.err { RM } else { GD });
            ic(
                &p,
                if x.err { Ic::Warn } else { Ic::Check },
                q.left() + 20.0,
                q.center().y,
                if x.err { RM } else { AD },
                1.0,
            );
            let m = wd - bw - 78.0;
            tb(
                &p,
                q.left() + 40.0,
                if x.text.is_empty() { q.center().y } else { q.top() + 15.0 },
                &elide(&x.title, 12.0, m),
                WH,
                12.0,
            );
            tm(&p, q.left() + 40.0, q.top() + 31.0, &x.text, DIM, 12.0, m);
            if let Some((l, c)) = &x.btn {
                if button(ui, r4(q.right() - bw - 30.0, q.center().y - 12.0, bw, 24.0), l, None, St::Plain) {
                    run = Some(c.clone())
                }
            }
            let re = ui.interact(r4(q.right() - 26.0, q.top(), 24.0, h), ui.scope_id().with("x"), Sense::click());
            ic(&p, Ic::Cross, q.right() - 15.0, q.center().y, if re.hovered() { WH } else { DIM }, 1.0);
            shut = re.clicked();
        },
    );
    if let Some(c) = run {
        a.toast = None;
        a.cmds.push(c)
    } else if shut {
        a.toast = None
    }
}
