//! Ekrany poza drzewem: start, przegląd i wykonanie planu, historia, typy, duplikaty, testy dysków, ustawienia.
use crate::{app::*, icons::Ic, kit::*, menu, pane, rows::*};
use eframe::egui::{self, pos2, vec2, Color32, Painter, Rect, Sense, Stroke, StrokeKind, Ui};
use px_core::{fmt_num, fmt_size, plural, ROOT};
use px_plan::{Kind, Level, Op, Status};
use px_tools::{Cat, TESTS};
use std::sync::atomic::Ordering::Relaxed;

pub fn draw(a: &mut App, ui: &Ui, r: Rect) {
    match a.page {
        Page::Start => start(a, ui, r),
        Page::Tree => {}
        Page::Struct => structure(a, ui, r),
        Page::Table => table(a, ui, r),
        Page::Types => types(a, ui, r),
        Page::Dups => dups(a, ui, r),
        Page::Review => review(a, ui, r),
        Page::Exec => exec(a, ui, r),
        Page::Result => result(a, ui, r),
        Page::History => history(a, ui, r),
        Page::Bench => bench(a, ui, r),
        Page::Settings => settings(a, ui, r),
    }
}
/// Przewijana lista: zwraca przesunięcie w pikselach.
fn scroll(a: &mut App, ui: &Ui, r: Rect, name: &'static str, total: f32) -> f32 {
    let max = (total - r.height()).max(0.0);
    let s = a.scroll.entry(name).or_insert(0.0);
    let ctx = ui.ctx();
    if a.menu.is_none() && ctx.pointer_hover_pos().is_some_and(|p| r.contains(p)) {
        *s -= ctx.input(|i| i.smooth_scroll_delta().y)
    }
    if max > 0.0 {
        let th = (r.height() * r.height() / total).max(24.0);
        let b = ui.interact(
            r4(r.right() - 9.0, r.top(), 9.0, r.height()),
            ui.scope_id().with(("ps", name)),
            Sense::click_and_drag(),
        );
        if let (true, Some(q)) = (b.dragged() || b.clicked(), b.interact_pointer_pos()) {
            *s = (q.y - r.top() - th / 2.0) / (r.height() - th) * max
        }
        *s = s.clamp(0.0, max);
        ui.painter().rect_filled(
            r4(r.right() - 6.0, r.top() + (r.height() - th) * *s / max, 4.0, th),
            2.0,
            if b.hovered() || b.dragged() { DIM } else { EDGE },
        );
    }
    *s = s.clamp(0.0, max);
    *s
}
/// Pasek tytułu ekranu; zwraca prawą krawędź tekstu.
fn title(p: &Painter, r: Rect, i: Option<Ic>, s: &str, sub: &str) -> f32 {
    fill(p, r4(r.left(), r.top(), r.width(), 34.0), PAN);
    line(p, r.left(), r.top() + 33.0, r.width());
    let cy = r.top() + 17.0;
    let mut x = r.left() + 12.0;
    if let Some(i) = i {
        ic(p, i, x + 6.0, cy, WH, 1.0);
        x += 20.0
    }
    x = tb(p, x, cy, s, WH, 13.0);
    t(p, x + 18.0, cy, sub, DIM, 12.0)
}
fn cut(r: Rect, top: f32) -> Rect {
    Rect::from_min_max(pos2(r.left(), r.top() + top), r.max)
}
fn side(p: &Painter, r: Rect, w: f32) -> (Rect, Rect) {
    let x = (r.right() - w).round();
    let s = Rect::from_min_max(pos2(x, r.top()), r.max);
    fill(p, s, PAN);
    fill(p, r4(x, r.top(), 1.0, r.height()), LN);
    (Rect::from_min_max(r.min, pos2(x, r.bottom())), s)
}
fn hour(s: f32) -> String {
    let s = s.max(0.0) as u64;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min", (s + 30) / 60)
    } else {
        format!("{} h {} min", s / 3600, s % 3600 / 60)
    }
}

// ---------- start ----------
fn start(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let list: Vec<u8> = (0..a.disks.len() as u8).filter(|&d| !a.disks[d as usize].gone).collect();
    let y = scroll(a, ui, r, "start", 430.0 + list.len() as f32 * 58.0);
    let wd = 638.0f32.min(r.width() - 40.0);
    let x = (r.left() + (r.width() - wd) / 2.0).round();
    let mut y = r.top() + 80.0 - y;
    logo(&p, x, y, 48.0);
    tb(&p, x + 62.0, y + 24.0, "pixtree", WH, 24.0);
    y += 88.0;
    tb(&p, x, y, "Które dyski przeskanować?", WH, 15.0);
    if list.is_empty() {
        t(&p, x, y + 30.0, "Szukam dysków… Uśpiony dysk może potrzebować kilku sekund.", DIM, 12.0);
        y += 34.0
    }
    y += 18.0;
    for &d in &list {
        let k = &a.disks[d as usize];
        let c = r4(x, y, wd, 50.0);
        let re = ui.interact(c, ui.scope_id().with(("sd", d)), Sense::click());
        let on = a.start_sel.contains(&k.d.root);
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, k.title()));
        boxed(&p, c, if on || re.hovered() { CARD } else { BG }, if on { WH } else { EDGE });
        check(&p, x + 14.0, c.center().y, on);
        ic(&p, if k.d.root.len() > 3 { Ic::Folder } else { Ic::Drive }, x + 46.0, y + 17.0, WH, 1.0);
        tb(&p, x + 62.0, y + 17.0, &elide(&k.title(), 12.0, wd * 0.45), WH, 12.0);
        let model = [k.d.model.as_str(), k.d.fs.as_str(), if k.snap { "jest zapisany skan" } else { "" }]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" · ");
        tm(&p, x + 62.0, y + 35.0, &model, DIM, 11.0, wd - 250.0);
        let n = 50.min(((wd - 380.0) / 5.0) as usize);
        bar(
            &p,
            x + wd - 14.0 - n as f32 * 5.0,
            y + 17.0,
            1.0 - k.d.free as f32 / k.d.total.max(1) as f32,
            BAR,
            n,
            10.0,
        );
        tr(&p, x + wd - 14.0, y + 35.0, &format!("wolne {} z {}", fmt_size(k.d.free), fmt_size(k.d.total)), TX, 11.0);
        if re.clicked() {
            let root = k.d.root.clone();
            if !a.start_sel.remove(&root) {
                a.start_sel.insert(root);
            }
        }
        y += 58.0;
    }
    y += 30.0;
    tb(&p, x, y, "Sposób skanowania", WH, 15.0);
    y += 18.0;
    for (i, (l, s)) in [
        (
            "Szybki",
            if a.admin {
                "Czyta tabelę plików NTFS. Program ma już zgodę administratora."
            } else {
                "Czyta tabelę plików NTFS. Windows zapyta o zgodę administratora."
            },
        ),
        ("Zwykły", "Bez zgody administratora i bez części folderów systemowych. Dysk talerzowy: kilka minut."),
    ]
    .iter()
    .enumerate()
    {
        let c = r4(x, y, wd, 50.0);
        let re = ui.interact(c, ui.scope_id().with(("sm", i)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, a.start_mode == i as u8, *l));
        let on = a.start_mode == i as u8;
        boxed(&p, c, if on || re.hovered() { CARD } else { BG }, if on { WH } else { EDGE });
        p.circle_stroke(pos2(x + 20.0, c.center().y), 6.0, Stroke::new(1.0, if on { WH } else { DIM }));
        if on {
            p.circle_filled(pos2(x + 20.0, c.center().y), 3.0, WH);
        }
        tb(&p, x + 42.0, y + 17.0, l, WH, 12.0);
        tm(&p, x + 42.0, y + 35.0, s, DIM, 11.0, wd - 50.0);
        if re.clicked() {
            a.start_mode = i as u8
        }
        y += 58.0;
    }
    y += 14.0;
    let sel = a.start_list();
    let l = match sel.len() {
        0 => "Wybierz dysk".to_string(),
        1 => format!("Skanuj {}", elide(&a.disks[sel[0] as usize].letter(), 12.0, 90.0)),
        n => format!("Skanuj {n} {}", plural(n as u64, "dysk", "dyski", "dysków")),
    };
    let bw = (wd - 20.0) / 3.0;
    if button(ui, r4(x, y, bw, 32.0), &l, Some(Ic::Scan), if sel.is_empty() { St::Off } else { St::Primary }) {
        a.cmds.push(Cmd::ScanShown(Some(a.start_mode == 0)))
    }
    if button(ui, r4(x + bw + 10.0, y, bw, 32.0), "Wybierz folder…", Some(Ic::Folder), St::Plain) {
        a.cmds.push(Cmd::PickDialog(Pick::Scan))
    }
    let snap: Vec<u8> = sel.iter().copied().filter(|&d| a.disks[d as usize].snap).collect();
    if button(
        ui,
        r4(x + 2.0 * bw + 20.0, y, bw, 32.0),
        "Wczytaj ostatni skan",
        Some(Ic::File),
        if snap.is_empty() { St::Off } else { St::Plain },
    ) {
        for d in snap {
            a.cmds.push(Cmd::LoadSnap(d))
        }
    }
}
pub fn logo(p: &Painter, x: f32, y: f32, s: f32) {
    let u = s / 16.0;
    let q = |a: f32, b: f32, c: f32, d: f32, k: Color32| fill(p, r4(x + a * u, y + b * u, c * u, d * u), k);
    for (a, b, c, d) in [
        (0.0, 0.0, 16.0, 1.5),
        (0.0, 14.5, 16.0, 1.5),
        (0.0, 0.0, 1.5, 16.0),
        (14.5, 0.0, 1.5, 16.0),
        (8.0, 0.0, 1.5, 16.0),
        (0.0, 10.0, 8.0, 1.5),
        (8.0, 6.0, 8.0, 1.5),
    ] {
        q(a, b, c, d, WH)
    }
    q(2.5, 2.5, 4.5, 6.5, MV);
    q(10.5, 2.5, 3.0, 2.5, Color32::from_rgb(0xFF, 0x4D, 0xB8));
    q(2.5, 12.5, 4.5, 1.0, HIT);
    q(10.5, 8.5, 3.0, 5.0, AD);
}

// ---------- plan: przegląd, wykonanie, wynik ----------
fn op_size(a: &App, i: usize) -> u64 {
    a.ov.net.get(&i).map_or(0, |x| x.0)
}
fn op_color(a: &App, o: &Op) -> Color32 {
    match o.kind {
        Kind::Delete => RM,
        Kind::Rename => RN,
        Kind::NewDir => AD,
        _ => pane::disk_color(a, disk_of(&a.roots(), &o.dst).map(|d| d as u8)),
    }
}
fn op_rows(
    a: &mut App,
    ui: &Ui,
    r: Rect,
    name: &'static str,
    rows: &[(Op, u64, String, Color32, Ic)],
) -> Option<(usize, bool)> {
    let p = ui.painter().with_clip_rect(r);
    let (x, w0) = (r.left(), r.width());
    let cols = [x + w0 * 0.46, r.right() - 170.0, r.right() - 152.0];
    fill(&p, r4(x, r.top(), w0, 21.0), THEAD);
    line(&p, x, r.top() + 20.0, w0);
    let cy = r.top() + 10.0;
    t(&p, x + 12.0, cy, "Co", DIM, 11.0);
    t(&p, cols[0], cy, "Dokąd", DIM, 11.0);
    tr(&p, cols[1], cy, "Rozmiar", DIM, 11.0);
    t(&p, cols[2], cy, "Stan", DIM, 11.0);
    let b = cut(r, 21.0);
    let s = scroll(a, ui, b, name, rows.len() as f32 * 19.0 + 8.0);
    let p = p.with_clip_rect(b);
    let mut hit = None;
    let first = (s / 19.0) as usize;
    for (i, (o, size, st, c, icon)) in rows.iter().enumerate().skip(first).take((b.height() / 19.0) as usize + 2) {
        let y = b.top() + 2.0 + i as f32 * 19.0 - s;
        let rr = r4(x, y, w0 - 10.0, 19.0);
        let re = ui.interact(rr.intersect(b), ui.scope_id().with((name, i)), Sense::click());
        if re.hovered() {
            fill(&p, rr, SOFT)
        }
        let cy = y + 9.5;
        ic(&p, *icon, x + 18.0, cy, *c, 1.0);
        let col = op_color(a, o);
        let room = cols[0] - x - 46.0;
        t(
            &p,
            x + 32.0,
            cy,
            &tail(&short(&o.src), (room / (12.0 * CW)) as usize),
            if o.kind == Kind::Delete { RM } else { WH },
            12.0,
        );
        let to = match o.kind {
            Kind::Delete => "usuń".to_string(),
            Kind::NewDir => "nowy folder".into(),
            Kind::Rename => format!("nazwa → {}", o.dst.rsplit('\\').next().unwrap_or("")),
            Kind::Copy => format!("kopia {}", o.dst),
            _ => o.dst.clone(),
        };
        t(&p, cols[0], cy, &tail(&to, ((cols[1] - cols[0] - 80.0) / (12.0 * CW)) as usize), col, 12.0);
        if *size > 0 {
            tr(&p, cols[1], cy, &fmt_size(*size), WH, 12.0);
        }
        tm(&p, cols[2], cy, st, *c, 12.0, r.right() - cols[2] - 12.0);
        if re.double_clicked() {
            hit = Some((i, false))
        }
        if re.secondary_clicked() {
            hit = Some((i, true))
        }
    }
    hit
}
fn reveal(a: &mut App, path: &str) {
    if let Some(k) = a.cx().at(path) {
        a.cmds.push(Cmd::Reveal(k))
    }
}
fn review(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let (l, s) = side(&p, r, 400.0f32.min(r.width() * 0.42));
    let n = |k: Kind| a.plan.ops.iter().filter(|o| o.kind == k).count() as u64;
    let (mv, rm, rest) = (n(Kind::Move), n(Kind::Delete), n(Kind::Copy) + n(Kind::Rename) + n(Kind::NewDir));
    let mut what = vec![];
    if mv > 0 {
        what.push(format!("{mv} {}", plural(mv, "przeniesienie", "przeniesienia", "przeniesień")))
    }
    if rm > 0 {
        what.push(format!("{rm} {}", plural(rm, "usunięcie", "usunięcia", "usunięć")))
    }
    if rest > 0 {
        what.push(format!("{rest} {}", plural(rest, "inna zmiana", "inne zmiany", "innych zmian")))
    }
    title(
        &p,
        l,
        None,
        &format!("Przegląd planu: {}", if what.is_empty() { "pusty".into() } else { what.join(", ") }),
        "",
    );
    let mut order: Vec<usize> = (0..a.plan.ops.len()).collect();
    order.sort_by_key(|&i| (a.plan.ops[i].kind == Kind::Delete, std::cmp::Reverse(op_size(a, i))));
    let rows: Vec<_> = order
        .iter()
        .map(|&i| {
            let o = a.plan.ops[i].clone();
            let is = a.issues.iter().filter(|x| x.op == Some(i)).min_by_key(|x| x.level == Level::Warn);
            let (st, c, ic) = match is {
                Some(x) if x.level == Level::Error => (x.title.clone(), RM, Ic::Cross),
                Some(x) => (x.title.clone(), HIT, Ic::Warn),
                None if o.kind == Kind::Delete => ("usuwane".into(), RM, Ic::Trash),
                None => ("gotowy".into(), AD, Ic::Check),
            };
            (o, op_size(a, i), st, c, ic)
        })
        .collect();
    if rows.is_empty() {
        tm(&p, l.left() + 34.0, l.top() + 70.0, "Plan jest pusty.", WH, 12.0, l.width() - 46.0);
        tm(
            &p,
            l.left() + 34.0,
            l.top() + 90.0,
            "W drzewie kliknij folder prawym przyciskiem.",
            DIM,
            12.0,
            l.width() - 46.0,
        );
    } else if let Some((i, rc)) = op_rows(a, ui, cut(l, 34.0), "rev", &rows) {
        let src = a.plan.ops[order[i]].src.clone();
        if rc {
            if let Some(k) = a.cx().at(&src) {
                let d = k.0;
                a.show(d);
                a.select(d, k);
                let at = ui.ctx().pointer_interact_pos().unwrap_or(l.center());
                a.menu = Some(menu::Menu::new(
                    at,
                    vec![
                        menu::act(Ic::Open, "Pokaż w drzewie", "", Cmd::Reveal(k)),
                        menu::act(Ic::Undo, "Wycofaj z planu", "", Cmd::PlanRemove),
                    ],
                ))
            } else {
                let at = ui.ctx().pointer_interact_pos().unwrap_or(l.center());
                a.menu = Some(menu::Menu::new(at, vec![menu::act(Ic::Undo, "Wycofaj z planu", "", Cmd::PlanDrop(src))]))
            }
        } else {
            reveal(a, &src)
        }
    }
    // prawa strona
    let (x, e) = (s.left() + 20.0, s.right() - 20.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, "Po wykonaniu", WH, 13.0);
    y += 26.0;
    for (i, d) in a.disks.iter().enumerate() {
        let q = a.ov.sum.get(i).copied().unwrap_or_default();
        if q == Sum::default() {
            continue;
        }
        let (now, full) = a.ov.free_after(i, d.d.free);
        let after = if a.s.permanent { full } else { now };
        t(&p, x, y, &format!("{} wolne", d.letter()), DIM, 12.0);
        trb(
            &p,
            e,
            y,
            &format!("{} → {}", fmt_size(d.d.free), fmt_size(after)),
            if q.inn > d.d.free + q.out { RM } else { WH },
            12.0,
        );
        y += 19.0;
        if !a.s.permanent && q.del > 0 {
            t(&p, x, y, "po opróżnieniu Kosza", DIM, 12.0);
            tr(&p, e, y, &fmt_size(full), TX, 12.0);
            y += 19.0
        }
    }
    y += 12.0;
    let (er, wa) = a.count_issues();
    let foot = s.bottom() - 100.0;
    if er + wa > 0 {
        tb(&p, x, y, &if er > 0 { format!("Błędy ({er}) i uwagi ({wa})") } else { format!("Uwagi ({wa})") }, WH, 13.0);
        y += 22.0;
        let room = ((foot - 200.0 - y) / 34.0).max(1.0) as usize;
        let mut is: Vec<_> = a.issues.iter().collect();
        is.sort_by_key(|i| i.level == Level::Warn);
        for i in is.iter().take(room) {
            let c = if i.level == Level::Error { RM } else { HIT };
            ic(&p, if i.level == Level::Error { Ic::Cross } else { Ic::Warn }, x + 6.0, y, c, 1.0);
            let name =
                i.op.and_then(|o| a.plan.ops.get(o)).map(|o| o.src.rsplit('\\').next().unwrap_or("").to_string());
            tm(&p, x + 22.0, y, &name.map_or(i.title.clone(), |n| format!("{n}: {}", i.title)), WH, 12.0, e - x - 22.0);
            tm(&p, x + 22.0, y + 15.0, &i.text, DIM, 11.0, e - x - 22.0);
            let re = ui
                .interact(r4(x, y - 9.0, e - x, 32.0), ui.scope_id().with(("iss", y as i32)), Sense::click())
                .on_hover_text(&i.text);
            if re.clicked() {
                if let Some(o) = i.op {
                    a.cmds.push(a.cx().at(&a.plan.ops[o].src).map_or(Cmd::UnknownOp, Cmd::Reveal))
                }
            }
            y += 34.0;
        }
        if is.len() > room {
            t(&p, x + 22.0, y, &format!("i {} więcej", is.len() - room), DIM, 11.0);
            y += 20.0
        }
        y += 8.0;
    }
    tb(&p, x, y, "Sprawdzanie kopii", WH, 13.0);
    if let (Some(i), _) = seg(ui, x, y + 26.0, &["suma kontrolna", "rozmiar"], !a.s.hash as usize) {
        a.s.hash = i == 0
    }
    t(&p, x, y + 50.0, "Oryginał znika dopiero po sprawdzeniu kopii.", DIM, 11.0);
    y += 78.0;
    tb(&p, x, y, "Usuwane foldery", WH, 13.0);
    if let (Some(i), _) = seg(ui, x, y + 26.0, &["do Kosza", "na stałe"], a.s.permanent as usize) {
        a.s.permanent = i == 1
    }
    let del: u64 = a.ov.sum.iter().map(|s| s.del).sum();
    t(
        &p,
        x,
        y + 50.0,
        &if a.s.permanent {
            format!("{} zniknie bez możliwości cofnięcia.", fmt_size(del))
        } else {
            format!("W Koszu nadal zajmują {}, do opróżnienia.", fmt_size(del))
        },
        if a.s.permanent { RM } else { DIM },
        11.0,
    );
    let go = !a.checking && !a.plan.ops.is_empty() && er == 0 && a.exec.as_ref().is_none_or(|e| e.report.is_some());
    if button(
        ui,
        r4(x, foot + 10.0, e - x, 34.0),
        if a.checking { "Sprawdzam plan…" } else { "Wykonaj plan" },
        Some(Ic::Move),
        if go { St::Primary } else { St::Off },
    ) {
        a.cmds.push(Cmd::Execute)
    }
    if button(ui, r4(x, foot + 54.0, e - x, 28.0), "Wróć do edycji", Some(Ic::Undo), St::Plain) {
        a.cmds.push(Cmd::Page(Page::Tree))
    }
}
fn exec(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let Some(e) = &mut a.exec else {
        t(&p, r.left() + 34.0, r.top() + 40.0, "Nic się teraz nie wykonuje.", DIM, 12.0);
        return;
    };
    let (tot, done, files, err) =
        (e.p.total.load(Relaxed), e.p.done.load(Relaxed), e.p.files.load(Relaxed), e.p.errors.load(Relaxed));
    let st = e.p.status.lock().unwrap().clone();
    let cur = e.p.current.lock().unwrap().clone();
    let log: Vec<_> = e.p.log.lock().unwrap().iter().rev().take(20).cloned().collect();
    let el = e.start.elapsed().as_secs_f32();
    // prędkość z ostatnich 5 sekund
    if e.speed.last().is_none_or(|s| el - s.0 > 0.5) {
        e.speed.push((el, done));
        if e.speed.len() > 11 {
            e.speed.remove(0);
        }
    }
    let (f, l) = (e.speed[0], *e.speed.last().unwrap());
    let v = if l.0 > f.0 { (l.1.saturating_sub(f.1)) as f32 / (l.0 - f.0) } else { 0.0 };
    let (paused, stop) = (e.p.pause.load(Relaxed), e.p.stop.load(Relaxed));
    let job = e.p.clone();
    let ops = e.plan.ops.clone();
    let (lft, s) = side(&p, r, 400.0f32.min(r.width() * 0.42));
    let n = st.iter().filter(|s| matches!(s, Status::Done | Status::Failed(_) | Status::Skipped)).count();
    let x = lft.left() + 12.0;
    let w0 = lft.width() - 24.0;
    tb(
        &p,
        x,
        r.top() + 17.0,
        &format!("{} {} z {}", if paused { "Wstrzymane na" } else { "Wykonuję" }, (n + 1).min(ops.len()), ops.len()),
        WH,
        13.0,
    );
    trb(&p, x + w0, r.top() + 17.0, &format!("{} z {}", fmt_size(done), fmt_size(tot)), WH, 12.0);
    bar(
        &p,
        x,
        r.top() + 36.0,
        if tot > 0 { done as f32 / tot as f32 } else { n as f32 / ops.len().max(1) as f32 },
        WH,
        (w0 / 5.0) as usize,
        10.0,
    );
    tm(&p, x, r.top() + 54.0, &tail(&cur, (w0 / (12.0 * CW)) as usize), DIM, 12.0, w0);
    let rows: Vec<_> = ops
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let (t, c, ic) = match st.get(i) {
                Some(Status::Done) => (
                    if matches!(o.kind, Kind::Move | Kind::Copy) { "sprawdzony" } else { "gotowe" }.to_string(),
                    AD,
                    Ic::Check,
                ),
                Some(Status::Running) => ("trwa".into(), WH, Ic::Move),
                Some(Status::Failed(e)) => (e.clone(), RM, Ic::Cross),
                Some(Status::Skipped) => ("pominięty".into(), DIM, Ic::Cross),
                _ => ("czeka".into(), DIM, Ic::Move),
            };
            (o.clone(), op_size(a, i), t, c, ic)
        })
        .collect();
    op_rows(a, ui, cut(lft, 68.0), "exec", &rows);
    let (x, e) = (s.left() + 20.0, s.right() - 20.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, "Teraz", WH, 13.0);
    y += 26.0;
    for (l, v, c) in [
        ("prędkość", if v > 0.0 { format!("{} MB/s", fmt_num((v / 1e6) as u64)) } else { "—".into() }, WH),
        ("zostało", if v > 1e5 { format!("ok. {}", hour((tot - done.min(tot)) as f32 / v)) } else { "—".into() }, WH),
        ("skopiowane pliki", fmt_num(files), WH),
        ("błędy", err.to_string(), if err > 0 { RM } else { WH }),
        ("trwa", hour(el), WH),
    ] {
        t(&p, x, y, l, DIM, 12.0);
        tr(&p, e, y, &v, c, 12.0);
        y += 19.0
    }
    y += 14.0;
    tb(&p, x, y, "Dziennik", WH, 13.0);
    y += 24.0;
    for (h, l, bad) in log {
        if y > s.bottom() - 150.0 {
            break;
        }
        t(&p, x, y, &h, DIM, 12.0);
        tm(&p, x + 72.0, y, &l, if bad { RM } else { TX }, 12.0, e - x - 72.0);
        y += 19.0
    }
    let b = s.bottom();
    t(&p, x, b - 124.0, "Po zatrzymaniu oryginał bieżącego folderu", DIM, 11.0);
    t(&p, x, b - 108.0, "zostaje na miejscu, a niepełna kopia znika.", DIM, 11.0);
    if button(
        ui,
        r4(x, b - 90.0, e - x, 32.0),
        if paused { "Wznów" } else { "Wstrzymaj" },
        Some(if paused { Ic::Move } else { Ic::Pause }),
        if stop { St::Off } else { St::Plain },
    ) {
        job.pause.store(!paused, Relaxed)
    }
    if button(
        ui,
        r4(x, b - 50.0, e - x, 32.0),
        if stop { "Zatrzymuję…" } else { "Zatrzymaj" },
        Some(Ic::Cross),
        if stop { St::Off } else { St::Plain },
    ) {
        job.stop.store(true, Relaxed);
        job.pause.store(false, Relaxed)
    }
}
fn result(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let Some((rep, secs)) = a.exec.as_ref().and_then(|e| e.report.clone()) else {
        t(&p, r.left() + 34.0, r.top() + 40.0, "Plan nie był jeszcze wykonywany.", DIM, 12.0);
        return;
    };
    let e = a.exec.as_ref().unwrap();
    let st = e.p.status.lock().unwrap().clone();
    let all = e.plan.ops.len();
    let ops = e.plan.ops.clone();
    let free: Vec<String> = a
        .disks
        .iter()
        .enumerate()
        .filter_map(|(i, d)| {
            let f = e.free.get(i)?;
            (f.0 != f.1).then(|| format!("wolne na {} {} → {}", d.letter(), fmt_size(f.0), fmt_size(d.d.free)))
        })
        .collect();
    fill(&p, r4(r.left(), r.top(), r.width(), 58.0), PAN);
    line(&p, r.left(), r.top() + 57.0, r.width());
    let bad = rep.failed.len();
    ic(
        &p,
        if bad > 0 { Ic::Warn } else { Ic::Check },
        r.left() + 22.0,
        r.top() + 28.0,
        if bad > 0 { HIT } else { AD },
        1.0,
    );
    tb(
        &p,
        r.left() + 42.0,
        r.top() + 20.0,
        &if bad == 0 {
            if rep.done == all {
                format!("Wykonane: {all} {}", plural(all as u64, "zmiana", "zmiany", "zmian"))
            } else {
                format!("Zatrzymane po {} z {all} zmian", rep.done)
            }
        } else {
            format!(
                "Wykonane {} z {all}, {bad} {} decyzji",
                rep.done,
                plural(bad as u64, "wymaga", "wymagają", "wymaga")
            )
        },
        WH,
        14.0,
    );
    tm(
        &p,
        r.left() + 42.0,
        r.top() + 40.0,
        &format!("Trwało {}. {}", hour(secs), free.join(", ")),
        DIM,
        12.0,
        r.width() - 400.0,
    );
    if button(ui, r4(r.right() - 250.0, r.top() + 15.0, 112.0, 28.0), "Historia", Some(Ic::Undo), St::Plain) {
        a.cmds.push(Cmd::Page(Page::History))
    }
    if button(ui, r4(r.right() - 130.0, r.top() + 15.0, 118.0, 28.0), "Do drzewa", Some(Ic::Open), St::Primary) {
        a.cmds.push(Cmd::Page(Page::Tree))
    }
    let mut y = r.top() + 70.0;
    for (src, why) in rep.failed.iter().take(4) {
        let c = r4(r.left() + 12.0, y, r.width() - 24.0, 62.0);
        boxed(&p, c, Color32::from_rgb(0x17, 0x16, 0x10), Color32::from_rgb(0x6A, 0x5C, 0x1C));
        ic(&p, Ic::Cross, c.left() + 18.0, y + 20.0, RM, 1.0);
        tb(&p, c.left() + 36.0, y + 20.0, &short(src), WH, 12.0);
        tm(&p, c.left() + 36.0, y + 41.0, why, TX, 12.0, c.width() - 230.0);
        if button(ui, r4(c.right() - 180.0, y + 18.0, 166.0, 26.0), "Pokaż w Eksploratorze", None, St::Plain) {
            a.cmds.push(Cmd::ExplorerPath(src.clone()))
        }
        y += 70.0;
    }
    if bad > 4 {
        t(&p, r.left() + 48.0, y + 6.0, &format!("i {} więcej, czerwone na liście", bad - 4), DIM, 12.0);
        y += 22.0
    }
    if bad > 0 {
        if button(ui, r4(r.left() + 12.0, y, 160.0, 28.0), "Spróbuj ponownie", Some(Ic::Refresh), St::Primary) {
            a.cmds.push(Cmd::Retry)
        }
        if button(ui, r4(r.left() + 180.0, y, 190.0, 28.0), "Pomiń i usuń z planu", None, St::Plain) {
            a.cmds.push(Cmd::SkipFailed)
        }
        y += 42.0;
    }
    let rows: Vec<_> = ops
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let (t, c, ic) = match st.get(i) {
                Some(Status::Done) => (
                    if matches!(o.kind, Kind::Move | Kind::Copy) { "sprawdzony" } else { "gotowe" }.to_string(),
                    AD,
                    Ic::Check,
                ),
                Some(Status::Failed(e)) => (e.clone(), RM, Ic::Cross),
                _ => ("pominięty".into(), DIM, Ic::Cross),
            };
            (o.clone(), 0, t, c, ic)
        })
        .collect();
    op_rows(a, ui, Rect::from_min_max(pos2(r.left(), y), r.max), "res", &rows);
}
fn history(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    title(&p, r, Some(Ic::Undo), "Historia", "co program zrobił na dyskach");
    let w0 = r.width();
    let c = [12.0, 170.0, 290.0, w0 * 0.69, w0 * 0.7 + 10.0].map(|x| x + r.left());
    let y = r.top() + 44.0;
    for (i, l) in ["Kiedy", "Kto", "Co"].iter().enumerate() {
        t(&p, c[i], y, l, DIM, 11.0);
    }
    tr(&p, c[3], y, "Zwolnione", DIM, 11.0);
    t(&p, c[4], y, "Cofanie", DIM, 11.0);
    line(&p, r.left(), r.top() + 54.0, w0);
    let b = cut(r, 55.0);
    let h: Vec<_> = {
        let mut v = a.hist.clone();
        v.sort_by_key(|e| std::cmp::Reverse(e.id));
        v
    };
    if h.is_empty() {
        t(
            &p,
            r.left() + 34.0,
            b.top() + 30.0,
            "Jeszcze nic tu nie ma. Wpis pojawi się po pierwszej zmianie.",
            DIM,
            12.0,
        );
        return;
    }
    let s = scroll(a, ui, b, "hist", h.len() as f32 * 34.0);
    let p = p.with_clip_rect(b);
    for (i, e) in h.iter().enumerate() {
        let y = b.top() + i as f32 * 34.0 - s;
        if y > b.bottom() || y < b.top() - 34.0 {
            continue;
        }
        let cy = y + 17.0;
        t(&p, c[0], cy, &when(e.when), TX, 12.0);
        t(&p, c[1], cy, &elide(&e.who, 12.0, 112.0), TX, 12.0);
        let tx = e.text.replace(&home(), "~");
        let (head, rest) = tx.split_once(": ").unwrap_or(("", &tx));
        let v: Vec<&str> = rest.split(" -> ").collect();
        let max = (((c[3] - c[2] - 90.0) / w("0", 12.0)) as usize)
            .saturating_sub(head.chars().count() + 2 + (v.len() - 1) * 3)
            / v.len();
        let v: Vec<String> = v.iter().map(|x| tail(x, max)).collect(); // koniec ścieżki mówi więcej niż początek
        tm(
            &p,
            c[2],
            cy,
            &if head.is_empty() { v.join(" → ") } else { format!("{head}: {}", v.join(" → ")) },
            WH,
            12.0,
            c[3] - c[2] - 90.0,
        );
        tr(&p, c[3], cy, &if e.freed > 0 { fmt_size(e.freed) } else { "–".into() }, TX, 12.0);
        match &e.undo {
            px_plan::Undo::MoveBack(_) | px_plan::Undo::Restore(_) => {
                if button(
                    ui,
                    r4(c[4], y + 5.0, 106.0, 24.0),
                    if matches!(e.undo, px_plan::Undo::Restore(_)) { "Przywróć" } else { "Cofnij" },
                    Some(Ic::Undo),
                    St::Plain,
                ) {
                    a.cmds.push(Cmd::HistUndo(e.id))
                }
            }
            u => {
                t(
                    &p,
                    c[4],
                    cy,
                    match u {
                        px_plan::Undo::Impossible => "nie da się cofnąć",
                        px_plan::Undo::Undone => "cofnięte",
                        _ => "nic do cofnięcia",
                    },
                    DIM,
                    12.0,
                );
            }
        }
        line(&p, r.left(), y + 33.0, w0);
    }
}

// ---------- typy plików, duplikaty ----------
fn tabs(a: &mut App, ui: &Ui, r: Rect, sel: usize, right: &str) {
    let p = ui.painter();
    fill(p, r4(r.left(), r.top(), r.width(), 34.0), PAN);
    line(p, r.left(), r.top() + 33.0, r.width());
    let (s, x) = seg(ui, r.left() + 12.0, r.top() + 17.0, &["foldery", "typy plików", "duplikaty"], sel);
    if let Some(i) = s {
        a.cmds.push(Cmd::Page([Page::Tree, Page::Types, Page::Dups][i]))
    }
    if w(right, 12.0) + x + 30.0 < r.right() {
        tr(p, r.right() - 12.0, r.top() + 17.0, right, DIM, 12.0);
    }
}
fn types(a: &mut App, ui: &Ui, r: Rect) {
    let d = a.cur();
    tabs(a, ui, r, 1, "klik w typ podświetla go w drzewie");
    a.want_types(d);
    let p = ui.painter().with_clip_rect(r);
    let b = cut(r, 34.0);
    let Some((_, _, ty, big)) = a.types.take().filter(|t| t.1 == d) else {
        t(
            &p,
            b.left() + 34.0,
            b.top() + 30.0,
            if a.trees.get(d as usize).is_some_and(|t| t.is_some()) {
                "Liczę typy plików…"
            } else {
                "Najpierw przeskanuj dysk."
            },
            DIM,
            12.0,
        );
        return;
    };
    let x1 = (b.left() + b.width() * 0.4).round();
    let (l, g) = (Rect::from_min_max(b.min, pos2(x1, b.bottom())), Rect::from_min_max(pos2(x1 + 1.0, b.top()), b.max));
    fill(&p, r4(x1, b.top(), 1.0, b.height()), LN);
    fill(&p, r4(b.left(), b.top(), b.width(), 21.0), THEAD);
    line(&p, b.left(), b.top() + 20.0, b.width());
    let cy = b.top() + 10.0;
    let n = if l.width() > 520.0 { 20 } else { 8 };
    let c = [
        l.left() + 12.0,
        l.left() + l.width() * 0.3,
        l.left() + l.width() * 0.3 + n as f32 * 5.0 + 50.0,
        l.right() - 110.0,
        l.right() - 18.0,
    ];
    for (i, s) in [(0, "Typ"), (1, "Udział")] {
        t(&p, c[i], cy, s, DIM, 11.0);
    }
    for (i, s) in [(3, "Rozmiar ▾"), (4, "Pliki")] {
        tr(&p, c[i], cy, s, DIM, 11.0);
    }
    t(&p, g.left() + 14.0, cy, &format!("Największe pliki na {}", a.disks[d as usize].letter()), DIM, 11.0);
    let total = ty.iter().map(|t| t.size).sum::<u64>().max(1) as f32;
    let top = ty.first().map_or(1, |t| t.size).max(1) as f32;
    let h = 19.0;
    let lb = cut(l, 21.0);
    let s = scroll(a, ui, lb, "types", ty.len() as f32 * h + 6.0);
    let q = p.with_clip_rect(lb);
    for (i, x) in ty.iter().enumerate().skip((s / h) as usize).take((lb.height() / h) as usize + 2) {
        let y = lb.top() + 2.0 + i as f32 * h - s;
        let re = ui.interact(
            r4(lb.left(), y, lb.width() - 10.0, h).intersect(lb),
            ui.scope_id().with(("ty", i)),
            Sense::click(),
        );
        if re.hovered() {
            fill(&q, re.rect, SOFT)
        }
        let cy = y + h / 2.0;
        let k = cat_color(x.cat);
        ic(&q, cat_icon(x.cat), c[0] + 6.0, cy, k, 1.0);
        tm(
            &q,
            c[0] + 22.0,
            cy,
            &if x.ext.is_empty() { "bez rozszerzenia".to_string() } else { format!(".{}", x.ext) },
            WH,
            12.0,
            c[1] - c[0] - 28.0,
        );
        bar(&q, c[1], cy, x.size as f32 / top, k, n, 10.0);
        tr(&q, c[2], cy, &format!("{:.1}%", x.size as f32 / total * 100.0).replace('.', ","), DIM, 12.0);
        tr(&q, c[3], cy, &fmt_size(x.size), WH, 12.0);
        tr(&q, c[4], cy, &fmt_num(x.files), DIM, 12.0);
        if re.clicked() && !x.ext.is_empty() {
            a.cmds.push(Cmd::Search(format!("ext:{}", x.ext)))
        }
    }
    if let Some(tree) = a.trees[d as usize].clone() {
        let gb = cut(g, 21.0);
        let s = scroll(a, ui, gb, "big", big.len() as f32 * h + 6.0);
        let q = p.with_clip_rect(gb);
        let cs = gb.left() + gb.width() * 0.46;
        for (i, &id) in big.iter().enumerate().skip((s / h) as usize).take((gb.height() / h) as usize + 2) {
            let y = gb.top() + 2.0 + i as f32 * h - s;
            let n = tree.get(id);
            let re = ui.interact(
                r4(gb.left(), y, gb.width() - 10.0, h).intersect(gb),
                ui.scope_id().with(("bg", i)),
                Sense::click(),
            );
            let k = (d, RKey::Real(id));
            if a.views.get(&d).is_some_and(|v| v.sel.contains(&k)) {
                fill(&q, re.rect, SELB)
            } else if re.hovered() {
                fill(&q, re.rect, SOFT)
            }
            let cy = y + h / 2.0;
            let nm = tree.name(id);
            let cat = px_tools::category(nm);
            ic(&q, cat_icon(cat), gb.left() + 20.0, cy, cat_color(cat), 1.0);
            tm(&q, gb.left() + 36.0, cy, nm, if n.is_gone() { GD } else { WH }, 12.0, cs - gb.left() - 120.0);
            tr(&q, cs, cy, &fmt_size(n.size), WH, 12.0);
            let dir = tree.path(n.parent);
            t(&q, cs + 16.0, cy, &tail(&short(&dir), ((gb.right() - cs - 34.0) / (12.0 * CW)) as usize), DIM, 12.0);
            if n.is_gone() {
                continue;
            }
            if re.clicked() {
                a.select(d, k)
            }
            if re.double_clicked() {
                a.cmds.push(Cmd::Reveal(k))
            }
            if re.secondary_clicked() {
                a.select(d, k);
                if let Some(q) = re.interact_pointer_pos() {
                    a.menu = Some(menu::row_menu(a, k, q, true))
                }
            }
        }
    }
    if a.types.is_none() {
        a.types = Some((a.rev, d, ty, big))
    }
}
fn dups(a: &mut App, ui: &Ui, r: Rect) {
    let d = a.cur();
    let waste: u64 = match (&a.dups, &a.trees[d as usize]) {
        (Some((x, g)), Some(t)) if *x == d => g.iter().map(|g| t.get(g[0]).size * (g.len() as u64 - 1)).sum(),
        _ => 0,
    };
    let info = a
        .dups
        .as_ref()
        .filter(|g| g.0 == d)
        .map(|(_, g)| {
            format!(
                "{} {} · do odzyskania {}",
                g.len(),
                plural(g.len() as u64, "grupa", "grupy", "grup"),
                fmt_size(waste)
            )
        })
        .unwrap_or_default();
    tabs(a, ui, r, 2, &info);
    let p = ui.painter().with_clip_rect(r);
    let b = cut(r, 34.0);
    if let Some((_, j)) = a.dupjob.clone() {
        let (x, y) = (j.done.load(Relaxed), j.total.load(Relaxed));
        t(
            &p,
            b.left() + 34.0,
            b.top() + 34.0,
            &format!("Porównuję zawartość plików: {} z {}", fmt_size(x), fmt_size(y)),
            TX,
            12.0,
        );
        bar(&p, b.left() + 34.0, b.top() + 56.0, x as f32 / y.max(1) as f32, WH, 100, 10.0);
        if button(ui, r4(b.left() + 34.0, b.top() + 74.0, 100.0, 26.0), "Stop", Some(Ic::Cross), St::Plain) {
            j.cancel.store(true, Relaxed)
        }
        return;
    }
    let (Some((_, g)), Some(tree)) = (a.dups.take_if(|g| g.0 == d), a.trees[d as usize].clone()) else {
        t(
            &p,
            b.left() + 34.0,
            b.top() + 34.0,
            &format!(
                "Szuka plików o identycznej zawartości na {}, od 1 MB w górę. Tylko czyta.",
                a.disks[d as usize].letter()
            ),
            DIM,
            12.0,
        );
        if button(
            ui,
            r4(b.left() + 34.0, b.top() + 54.0, 160.0, 28.0),
            "Szukaj duplikatów",
            Some(Ic::Search),
            if a.trees[d as usize].is_some() { St::Primary } else { St::Off },
        ) {
            a.cmds.push(Cmd::DupScan)
        }
        return;
    };
    a.focus = d;
    let foot = 44.0;
    let lb = Rect::from_min_max(b.min, pos2(b.right(), b.bottom() - foot));
    let h = 19.0;
    let rows: usize = g.iter().map(|g| g.len() + 1).sum();
    let s = scroll(a, ui, lb, "dups", rows as f32 * h + 10.0);
    let q = p.with_clip_rect(lb);
    let mut y = lb.top() + 4.0 - s;
    if g.is_empty() {
        t(&q, b.left() + 34.0, b.top() + 34.0, "Nie ma duplikatów większych niż 1 MB.", DIM, 12.0);
    }
    for (gi, v) in g.iter().enumerate() {
        if y > lb.bottom() {
            break;
        }
        if y + (v.len() + 1) as f32 * h < lb.top() {
            y += (v.len() + 1) as f32 * h;
            continue;
        }
        let size = tree.get(v[0]).size;
        let nm = tree.name(v[0]);
        let cat = px_tools::category(nm);
        fill(&q, r4(lb.left(), y, lb.width() - 10.0, h), THEAD);
        ic(&q, cat_icon(cat), lb.left() + 20.0, y + h / 2.0, cat_color(cat), 1.0);
        tb(&q, lb.left() + 36.0, y + h / 2.0, &elide(nm, 12.0, lb.width() * 0.5), WH, 12.0);
        tr(
            &q,
            lb.right() - 20.0,
            y + h / 2.0,
            &format!("{} × {}, nadmiar {}", v.len(), fmt_size(size), fmt_size(size * (v.len() as u64 - 1))),
            DIM,
            12.0,
        );
        y += h;
        for (i, &id) in v.iter().enumerate() {
            let re = ui.interact(
                r4(lb.left(), y, lb.width() - 10.0, h).intersect(lb),
                ui.scope_id().with(("du", gi, i)),
                Sense::click(),
            );
            let on = a.dupsel.contains(&id);
            if re.hovered() {
                fill(&q, re.rect, SOFT)
            }
            let prot = a.prot((d, RKey::Real(id)));
            if prot.is_some() {
                ic(&q, Ic::Lock, lb.left() + 42.0, y + h / 2.0, DIM, 1.0)
            } else {
                check(&q, lb.left() + 36.0, y + h / 2.0, on)
            }
            tm(
                &q,
                lb.left() + 58.0,
                y + h / 2.0,
                &short(&tree.path(id)),
                if on { RM } else { TX },
                12.0,
                lb.width() - 240.0,
            );
            tr(&q, lb.right() - 20.0, y + h / 2.0, &date(tree.get(id).mtime as u64), DIM, 12.0);
            if re.clicked() && prot.is_none() {
                if !a.dupsel.remove(&id) {
                    a.dupsel.insert(id);
                }
            }
            if re.secondary_clicked() {
                let k = (d, RKey::Real(id));
                a.menu = re.interact_pointer_pos().map(|at| {
                    menu::Menu::new(
                        at,
                        vec![
                            menu::act(Ic::Open, "Pokaż w drzewie", "", Cmd::Reveal(k)),
                            menu::act(Ic::Folder, "Pokaż w Eksploratorze", "", Cmd::ExplorerPath(tree.path(id))),
                        ],
                    )
                })
            }
            y += h;
        }
    }
    // co najmniej jedna kopia z każdej grupy musi zostać
    let whole = g.iter().filter(|v| v.iter().all(|i| a.dupsel.contains(i))).count();
    let sel: u64 = a.dupsel.iter().map(|&i| tree.get(i).size).sum();
    let n = a.dupsel.len() as u64;
    let f = r4(b.left(), b.bottom() - foot, b.width(), foot);
    fill(&p, f, PAN);
    line(&p, f.left(), f.top(), f.width());
    tb(
        &p,
        f.left() + 12.0,
        f.center().y,
        &if whole > 0 {
            format!(
                "W {whole} {} zaznaczone są wszystkie kopie. Zostaw jedną.",
                plural(whole as u64, "grupie", "grupach", "grupach")
            )
        } else if n == 0 {
            "Nic nie zaznaczono".into()
        } else {
            format!("Zaznaczone: {n} {} · {}", plural(n, "plik", "pliki", "plików"), fmt_size(sel))
        },
        if whole > 0 { RM } else { WH },
        12.0,
    );
    let ok = if n > 0 && whole == 0 { St::Plain } else { St::Off };
    if button(
        ui,
        r4(f.right() - 494.0, f.top() + 9.0, 210.0, 26.0),
        "Zaznacz nadmiarowe kopie",
        Some(Ic::Check),
        St::Plain,
    ) {
        a.cmds.push(Cmd::DupSelect)
    }
    if button(ui, r4(f.right() - 276.0, f.top() + 9.0, 140.0, 26.0), "Dodaj do planu", Some(Ic::Plus), ok) {
        a.cmds.push(Cmd::PlanDel)
    }
    if button(ui, r4(f.right() - 128.0, f.top() + 9.0, 116.0, 26.0), "Do Kosza", Some(Ic::Trash), ok) {
        a.cmds.push(Cmd::Recycle)
    }
    a.dups = Some((d, g));
}

// ---------- test wydajności ----------
const TNAME: [(&str, &str); 6] = [
    ("Odczyt ciągły", "duże pliki, wideo"),
    ("Zapis ciągły", "kopiowanie dużych plików"),
    ("Odczyt losowy 1 MB", "średnie pliki"),
    ("Odczyt losowy 64 KB", "programy, projekty"),
    ("Odczyt losowy 4 KB", "mnóstwo drobnych plików"),
    ("Zapis losowy 4 KB", "node_modules, kompilacja"),
];
fn rw(i: usize) -> Color32 {
    if matches!(TESTS[i], px_tools::Test::SeqWrite | px_tools::Test::RandWrite4K) {
        WR
    } else {
        RD
    }
}
pub fn bench_report(a: &App) -> String {
    let mut s = String::from("pixtree, wydajność dysków (MB = 1 000 000 bajtów)\r\n");
    for d in &a.disks {
        for b in a.s.bench.get(&d.d.root).into_iter().flatten() {
            s += &format!("\r\n{} {}\r\ntest {} {}\r\n", d.title(), d.d.model, date(b.when), when(b.when));
            for (i, (n, _)) in TNAME.iter().enumerate() {
                s += &format!("  {n:<22}{}\r\n", menu::mbs(b.mbs[i]))
            }
            if let Some(m) = b.access_ms {
                s += &format!("  {:<22}{m:.2} ms\r\n", "Czas dostępu 64 KB")
            }
        }
    }
    s
}
fn bench(a: &mut App, ui: &Ui, r: Rect) {
    if a.bench.is_some() {
        return bench_run(a, ui, r);
    }
    let p = ui.painter().with_clip_rect(r);
    title(&p, r, Some(Ic::Gauge), "Wydajność dysków", "");
    let mut ds: Vec<u8> = a.shown().into_iter().filter(|&d| a.disks[d as usize].d.root.len() <= 3).collect();
    for d in 0..a.disks.len() as u8 {
        if !ds.contains(&d) && a.disks[d as usize].d.root.len() <= 3 && !a.disks[d as usize].gone {
            ds.push(d)
        }
    }
    ds.truncate(4);
    let cy = r.top() + 17.0;
    let mut x = r.right() - 12.0;
    let any = ds.iter().any(|&d| a.s.bench.contains_key(&a.disks[d as usize].d.root));
    if button(
        ui,
        r4(x - 136.0, cy - 12.0, 136.0, 24.0),
        "Zapisz raport",
        Some(Ic::File),
        if any { St::Plain } else { St::Off },
    ) {
        a.cmds.push(Cmd::PickDialog(Pick::Report))
    }
    x -= 146.0;
    if button(
        ui,
        r4(x - 160.0, cy - 12.0, 160.0, 24.0),
        "Testuj wszystkie",
        Some(Ic::Gauge),
        if ds.is_empty() { St::Off } else { St::Primary },
    ) {
        a.cmds.push(Cmd::Bench(ds.iter().map(|&d| a.disks[d as usize].d.root.clone()).collect(), a.bquick))
    }
    x -= 420.0;
    if let (Some(i), _) = seg(ui, x, cy, &["szybki test, 30 s", "pełny, 3 min"], !a.bquick as usize) {
        a.bquick = i == 0
    }
    let (l, s) = side(&p, cut(r, 34.0), 400.0f32.min(r.width() * 0.3));
    let pad = 12.0;
    let n = ds.len().max(1) as f32;
    let cw = ((l.width() - pad * (n + 1.0)) / n).min(508.0);
    let res: Vec<Option<px_tools::BenchResult>> =
        ds.iter().map(|&d| a.s.bench.get(&a.disks[d as usize].d.root).and_then(|b| b.first()).cloned()).collect();
    for (i, &d) in ds.iter().enumerate() {
        let k = &a.disks[d as usize];
        let c = r4(l.left() + pad + i as f32 * (cw + pad), l.top() + 12.0, cw, 178.0);
        let low = cw < 400.0; // przycisk nie mieści się obok tekstu
        boxed(&p, c, PAN, EDGE);
        ic(&p, Ic::Drive, c.left() + 19.0, c.top() + 20.0, WH, 1.0);
        tb(&p, c.left() + 34.0, c.top() + 20.0, &elide(&k.title(), 12.0, cw - 190.0), WH, 12.0);
        let b = &res[i];
        if let Some(b) = b.as_ref().filter(|_| !low) {
            tr(&p, c.right() - 12.0, c.top() + 20.0, &format!("test {}", when(b.when)), DIM, 11.0);
        }
        let hx = c.left() + cw * 0.5;
        for (x, l, v, col) in [
            (c.left() + 14.0, "ODCZYT", b.as_ref().and_then(|b| b.mbs[0]), RD),
            (hx, "ZAPIS", b.as_ref().and_then(|b| b.mbs[1]), WR),
        ] {
            t(&p, x, c.top() + 46.0, l, DIM, 10.0);
            tb(
                &p,
                x,
                c.top() + 69.0,
                &menu::mbs(v),
                if v.is_some() { col } else { GD },
                if cw > 380.0 { 20.0 } else { 15.0 },
            );
        }
        line(&p, c.left() + 1.0, c.top() + 92.0, cw - 2.0);
        for (j, (l, v)) in [
            ("model", k.d.model.clone()),
            ("typ", k.kind()),
            ("system plików", format!("{}, klaster {} KB", k.d.fs, k.d.cluster / 1024)),
        ]
        .iter()
        .enumerate()
        {
            let y = c.top() + 108.0 + j as f32 * 18.0;
            t(&p, c.left() + 14.0, y, l, DIM, 11.0);
            tm(&p, c.left() + 120.0, y, if v.is_empty() { "nieznany" } else { v }, TX, 11.0, cw - 130.0);
        }
        if button_sz(
            ui,
            r4(c.right() - 92.0, if low { c.top() + 8.0 } else { c.bottom() - 29.0 }, 82.0, 21.0),
            "Testuj",
            None,
            St::Plain,
            11.0,
        ) {
            a.cmds.push(Cmd::Bench(vec![k.d.root.clone()], a.bquick))
        }
    }
    let mut y = l.top() + 206.0;
    fill(&p, r4(l.left(), y, l.width(), 21.0), THEAD);
    line(&p, l.left(), y + 20.0, l.width());
    t(&p, l.left() + 12.0, y + 10.0, "Test", DIM, 11.0);
    let two = ds.len() == 2;
    let x0 = l.left() + 200.0;
    let cx = (l.width() - 200.0 - if two { 120.0 } else { 12.0 }) / n;
    for (i, &d) in ds.iter().enumerate() {
        t(&p, x0 + i as f32 * cx, y + 10.0, &elide(&a.disks[d as usize].title(), 11.0, cx - 10.0), DIM, 11.0);
    }
    if two {
        tr(&p, l.right() - 14.0, y + 10.0, "Różnica", DIM, 11.0);
    }
    y += 24.0;
    for (i, (name, sub)) in TNAME.iter().enumerate() {
        tb(&p, l.left() + 12.0, y + 14.0, name, WH, 12.0);
        t(&p, l.left() + 12.0, y + 30.0, sub, DIM, 11.0);
        let v: Vec<f32> = res.iter().map(|b| b.as_ref().and_then(|b| b.mbs[i]).unwrap_or(0.0)).collect();
        let m = v.iter().copied().fold(0.0, f32::max).max(0.001);
        for (j, b) in v.iter().enumerate() {
            let x = x0 + j as f32 * cx;
            let k = (((cx - 110.0) / 5.0) as usize).min(30);
            bar(&p, x, y + 22.0, b / m, rw(i), k, 10.0);
            tr(&p, x + cx - 14.0, y + 22.0, &menu::mbs((*b > 0.0).then_some(*b)), if *b > 0.0 { WH } else { GD }, 12.0);
        }
        if two && v[0] > 0.0 && v[1] > 0.0 {
            let k = v[0] / v[1];
            let (z, w) = if k >= 1.0 { (k, ds[1]) } else { (1.0 / k, ds[0]) };
            tr(
                &p,
                l.right() - 14.0,
                y + 22.0,
                &if z < 1.15 {
                    "podobnie".into()
                } else {
                    format!(
                        "{} {}× wolniej",
                        a.disks[w as usize].letter(),
                        if z < 10.0 { format!("{z:.1}").replace('.', ",") } else { format!("{z:.0}") }
                    )
                },
                if z > 50.0 { RM } else { TX },
                12.0,
            );
        }
        line(&p, l.left(), y + 43.0, l.width());
        y += 44.0;
    }
    let acc: Vec<String> = ds
        .iter()
        .zip(&res)
        .filter_map(|(&d, b)| {
            Some(format!("{} {:.1} ms", a.disks[d as usize].letter(), b.as_ref()?.access_ms?).replace('.', ","))
        })
        .collect();
    if !acc.is_empty() {
        t(&p, l.left() + 12.0, y + 14.0, &format!("Czas dostępu (64 KB):  {}", acc.join("   ")), TX, 12.0);
    }
    t(&p, l.left() + 12.0, y + 36.0, "Pasek jest w skali najszybszego dysku w danym teście.", DIM, 11.0);
    // wnioski
    let (x, e) = (s.left() + 20.0, s.right() - 16.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, "Co to znaczy dla plików", WH, 13.0);
    y += 26.0;
    let mut said = false;
    for (i, &d) in ds.iter().enumerate() {
        let Some(b) = &res[i] else { continue };
        let l = a.disks[d as usize].letter();
        let mut say = |ok: bool, h: String, s: &str, y: &mut f32| {
            ic(&p, if ok { Ic::Check } else { Ic::Warn }, x + 6.0, *y, if ok { AD } else { HIT }, 1.0);
            tb(&p, x + 22.0, *y, &h, WH, 12.0);
            tm(&p, x + 22.0, *y + 16.0, s, DIM, 11.0, e - x - 22.0);
            *y += 40.0;
            said = true
        };
        if let Some(v) = b.mbs[0] {
            say(
                v > 60.0,
                format!("Wideo i archiwum na {l}"),
                if v > 60.0 {
                    "odtwarzanie i kopie działają płynnie"
                } else {
                    "duże pliki będą się długo kopiować"
                },
                &mut y,
            )
        }
        if let Some(v) = b.mbs[3] {
            if v < 60.0 {
                say(false, format!("Projekty i programy na {l}"), "start i kompilacja dużo wolniejsze", &mut y)
            } else {
                say(true, format!("Projekty i programy na {l}"), "losowy odczyt jest wystarczająco szybki", &mut y)
            }
        }
        if y > s.bottom() - 260.0 {
            break;
        }
    }
    if !said {
        tm(&p, x, y, "Najpierw uruchom test.", DIM, 12.0, e - x);
        y += 22.0
    }
    line(&p, x, y, e - x);
    y += 22.0;
    if let Some((&d, b)) =
        a.ov.targets.iter().find_map(|d| Some((d, a.s.bench.get(&a.disks[*d as usize].d.root)?.first()?.mbs[1]?)))
    {
        let inn = a.ov.sum[d as usize].inn;
        if inn > 0 {
            tb(&p, x, y, &format!("Kopiowanie planu na {}", a.disks[d as usize].letter()), WH, 13.0);
            t(&p, x, y + 22.0, &format!("{} przy {}", fmt_size(inn), menu::mbs(Some(b))), TX, 12.0);
            trb(&p, e, y + 22.0, &format!("ok. {}", hour(inn as f32 / b / 1e6)), WH, 12.0);
            t(&p, x, y + 40.0, "Przy wielu drobnych plikach dłużej.", DIM, 11.0);
            y += 72.0;
        }
    }
    for &d in &ds {
        let Some(v) = a.s.bench.get(&a.disks[d as usize].d.root).filter(|v| v.len() > 1) else { continue };
        if y > s.bottom() - 110.0 {
            break;
        }
        tb(&p, x, y, &format!("Poprzednie testy {}", a.disks[d as usize].letter()), WH, 13.0);
        tr(&p, e, y, "MB/s", DIM, 11.0);
        y += 22.0;
        let best = v.iter().skip(1).filter_map(|b| b.mbs[0]).fold(0.0, f32::max);
        for (i, b) in v.iter().take(4).enumerate() {
            t(&p, x, y, &when(b.when), DIM, 12.0);
            let z = |v: Option<f32>| v.map_or("—".into(), |v| fmt_num(v as u64));
            tr(
                &p,
                e - 80.0,
                y,
                &z(b.mbs[0]),
                if i == 0 && b.mbs[0].is_some_and(|v| v < best * 0.8) { HIT } else { RD },
                12.0,
            );
            tr(&p, e, y, &z(b.mbs[1]), WR, 12.0);
            y += 18.0
        }
        y += 16.0;
    }
}
fn bench_run(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let j = a.bench.as_ref().unwrap();
    let root = j.root.trim_end_matches('\\').to_string();
    let step = (j.p.step.load(Relaxed) as usize).min(5);
    let sam = j.p.samples.lock().unwrap().clone();
    let res = j.p.result.lock().unwrap().clone();
    let (quick, el, wr) = (j.quick, j.start.elapsed().as_secs_f32(), j.p.written.load(Relaxed));
    let file = format!("{}pixtree-test.tmp", bench_dir(&j.root, a.admin));
    title(
        &p,
        r,
        Some(Ic::Gauge),
        &format!("Test dysku {root}"),
        &format!("test {}, krok {} z 6", if quick { "szybki" } else { "pełny" }, step + 1),
    );
    if button(ui, r4(r.right() - 112.0, r.top() + 5.0, 100.0, 24.0), "Stop", Some(Ic::Cross), St::Plain) {
        a.cmds.push(Cmd::BenchStop)
    }
    let (l, s) = side(&p, cut(r, 34.0), 400.0f32.min(r.width() * 0.3));
    let (x, w0) = (l.left() + 12.0, l.width() - 24.0);
    let mut y = l.top() + 24.0;
    tb(&p, x, y, TNAME[step].0, WH, 13.0);
    let total = if quick { 30.0 } else { 180.0 };
    tr(
        &p,
        x + w0,
        y,
        &if el < total { format!("zostało ok. {}", hour(total - el)) } else { "już kończę".into() },
        DIM,
        12.0,
    );
    y += 22.0;
    bar(&p, x, y, (el / total).min(0.99), WH, (w0 / 5.0) as usize, 10.0);
    y += 30.0;
    let ch = r4(x + 46.0, y, w0 - 46.0, (l.bottom() - y - 110.0).max(80.0));
    let max = sam.iter().map(|s| s.2).fold(10.0, f32::max) * 1.12;
    let u = {
        let e = 10f32.powf((max / 3.0).log10().floor());
        let k = max / 3.0 / e;
        e * if k < 1.5 {
            1.0
        } else if k < 3.5 {
            2.0
        } else if k < 7.5 {
            5.0
        } else {
            10.0
        }
    };
    t(&p, x, y - 12.0, "MB/s", DIM, 11.0);
    let mut v = 0.0;
    while v <= max {
        let gy = ch.bottom() - v / max * ch.height();
        line(&p, ch.left(), gy.round(), ch.width());
        tr(&p, ch.left() - 8.0, gy, &fmt_num(v as u64), DIM, 11.0);
        v += u
    }
    let t1 = sam.iter().map(|s| s.1).fold(5.0, f32::max).max(5.0);
    let span = t1 * 1.05;
    for (i, s) in sam.iter().enumerate() {
        let px = ch.left() + s.1 / span * ch.width();
        let prev = if i > 0 && sam[i - 1].1 <= s.1 { sam[i - 1].1 } else { 0.0 };
        let bw = ((s.1 - prev) / span * ch.width() - 1.0).clamp(1.0, 14.0);
        let h = s.2 / max * ch.height();
        fill(&p, r4(px - bw, ch.bottom() - h, bw, h), rw(s.0.min(5) as usize));
    }
    t(&p, ch.left(), ch.bottom() + 14.0, "0 s", DIM, 11.0);
    tr(&p, ch.right(), ch.bottom() + 14.0, &format!("{span:.0} s"), DIM, 11.0);
    let cur: Vec<f32> = sam.iter().filter(|s| s.0 as usize == step).map(|s| s.2).collect();
    let y = l.bottom() - 58.0;
    let f = |v: f32| menu::mbs(Some(v));
    for (i, (l, v)) in [
        ("teraz", cur.last().map_or("—".into(), |v| f(*v))),
        ("średnio", if cur.is_empty() { "—".into() } else { f(cur.iter().sum::<f32>() / cur.len() as f32) }),
        ("najwolniej", cur.iter().copied().reduce(f32::min).map_or("—".into(), f)),
        ("zapisano", fmt_size(wr)),
    ]
    .iter()
    .enumerate()
    {
        let x = x + i as f32 * w0 / 4.0;
        t(&p, x, y, l, DIM, 11.0);
        tb(&p, x, y + 22.0, v, if i == 0 { rw(step) } else { WH }, 15.0);
    }
    let (x, e) = (s.left() + 20.0, s.right() - 16.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, "Kroki", WH, 13.0);
    y += 28.0;
    for (i, (n, _)) in TNAME.iter().enumerate() {
        if i == step {
            fill(&p, r4(s.left() + 1.0, y - 12.0, s.width() - 1.0, 24.0), SELB)
        }
        let done = res.mbs[i].is_some();
        if done {
            ic(&p, Ic::Check, x + 6.0, y, AD, 1.0)
        } else if i == step {
            ic(&p, Ic::Gauge, x + 6.0, y, WH, 1.0)
        }
        t(&p, x + 24.0, y, n, if done || i == step { WH } else { DIM }, 12.0);
        tr(
            &p,
            e,
            y,
            &if done {
                menu::mbs(res.mbs[i])
            } else if i == step {
                "trwa".into()
            } else {
                "czeka".into()
            },
            if done {
                rw(i)
            } else if i == step {
                WH
            } else {
                DIM
            },
            12.0,
        );
        y += 24.0;
    }
    line(&p, x, y + 4.0, e - x);
    y += 28.0;
    tb(&p, x, y, "Bezpieczeństwo", WH, 13.0);
    for (i, l) in [
        "Test nie rusza Twoich plików.",
        "Zapis idzie do jednego pliku tymczasowego,",
        "który znika na końcu, także po Stop.",
    ]
    .iter()
    .enumerate()
    {
        t(&p, x, y + 24.0 + i as f32 * 18.0, l, TX, 12.0);
    }
    t(&p, x, y + 88.0, &format!("Plik: {file}"), DIM, 11.0);
    ic(&p, Ic::Warn, x + 6.0, y + 118.0, HIT, 1.0);
    t(&p, x + 22.0, y + 118.0, &format!("Nie kopiuj teraz nic na {root}"), WH, 12.0);
    t(&p, x + 22.0, y + 134.0, "inna praca na dysku zaniży wynik", DIM, 11.0);
}

// ---------- rozdzielanie na dyski ----------
pub const RULES: [(&str, &str); 4] =
    [("wideo i media", "Wideo"), ("kopie zapasowe", "Kopie"), ("projekty i kod", "Projekty"), ("archiwa", "Archiwum")];
/// Do której reguły pasuje folder: po nazwie, znanych plikach projektu i przeważającym typie.
pub fn class(a: &App, src: &str) -> Option<usize> {
    let n = src.rsplit('\\').next().unwrap_or("").to_lowercase();
    if n.contains("backup") || n.contains("kopi") {
        return Some(1);
    }
    let k = a.cx().at(src)?;
    let (d, i) = a.cx().real(k)?;
    let t = a.cx().tree(d);
    let proj = |i| {
        t.kids(i)
            .iter()
            .any(|&c| matches!(t.name(c), "package.json" | "Cargo.toml" | ".git" | "pyproject.toml" | "go.mod"))
    };
    if proj(i) {
        return Some(2);
    }
    let mut by = [0u64; 3];
    let mut left = 200_000;
    t.walk(i, &mut |c, n| {
        left -= 1;
        if !n.is_dir() {
            match px_tools::category(t.name(c)) {
                Cat::Video | Cat::Image | Cat::Audio => by[0] += n.size,
                Cat::Code => by[1] += n.size * 20,
                Cat::Archive => by[2] += n.size,
                _ => {}
            }
        }
        left > 0
    });
    let m = (0..3).max_by_key(|&x| by[x]).filter(|&x| by[x] > 0)?;
    Some([0, 2, 3][m])
}
/// Cel operacji po zmianie dysku: folder z reguły tego dysku albo ta sama ścieżka co dotąd.
pub fn on_disk(a: &App, o: &Op, root: &str) -> String {
    let name = o.dst.rsplit('\\').next().unwrap_or("").to_string();
    if let Some(c) = class(a, &o.src) {
        if let Some((_, d)) = a.s.rules.iter().find(|r| r.0 == RULES[c].0 && px_core::inside(&r.1, root)) {
            return format!("{}\\{name}", d.trim_end_matches('\\'));
        }
    }
    let roots = a.roots();
    let rel = disk_of(&roots, &o.dst)
        .map_or(name.as_str(), |d| o.dst[roots[d].trim_end_matches('\\').len()..].trim_start_matches('\\'));
    format!("{}\\{rel}", root.trim_end_matches('\\'))
}
fn table(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let (l, s) = side(&p, r, 400.0f32.min(r.width() * 0.4));
    let mut ids: Vec<usize> = (0..a.plan.ops.len()).filter(|&i| a.plan.ops[i].kind == Kind::Move).collect();
    ids.sort_by_key(|&i| std::cmp::Reverse(op_size(a, i)));
    title(
        &p,
        l,
        None,
        &format!("Rozdziel {} {} na dyski", ids.len(), plural(ids.len() as u64, "element", "elementy", "elementów")),
        "",
    );
    let rules = !a.s.rules.is_empty() && !ids.is_empty();
    if button(
        ui,
        r4(l.right() - 212.0, l.top() + 5.0, 200.0, 24.0),
        "Podziel według reguł",
        Some(Ic::Model),
        if rules { St::Plain } else { St::Off },
    ) {
        let new: Vec<(usize, String)> = ids
            .iter()
            .filter_map(|&i| {
                let c = class(a, &a.plan.ops[i].src)?;
                let d = &a.s.rules.iter().find(|r| r.0 == RULES[c].0 && !r.1.is_empty())?.1;
                Some((
                    i,
                    format!("{}\\{}", d.trim_end_matches('\\'), a.plan.ops[i].dst.rsplit('\\').next().unwrap_or("")),
                ))
            })
            .collect();
        a.edit_plan(|p| {
            for (i, d) in new {
                p.ops[i].dst = d
            }
            Ok(())
        });
    }
    // dyski do wyboru: wszystkie oprócz źródła
    let dd: Vec<u8> = (0..a.disks.len() as u8)
        .filter(|&d| !a.disks[d as usize].gone && a.disks[d as usize].d.root.len() <= 3)
        .collect();
    let bw = 40.0;
    let cx = [l.left() + 12.0, l.left() + l.width() * 0.46, l.left() + l.width() * 0.46 + 24.0];
    let cd = cx[2] + (dd.len() as f32) * (bw + 4.0) + 50.0 + 20.0;
    fill(&p, r4(l.left(), l.top() + 34.0, l.width(), 21.0), THEAD);
    line(&p, l.left(), l.top() + 54.0, l.width());
    let cy = l.top() + 44.0;
    t(&p, cx[0], cy, "Skąd", DIM, 11.0);
    tr(&p, cx[1], cy, "Rozmiar ▾", DIM, 11.0);
    t(&p, cx[2], cy, "Dysk", DIM, 11.0);
    t(&p, cd, cy, "Dokąd", DIM, 11.0);
    let b = cut(l, 55.0);
    let h = 22.0;
    let none = a.table_none.clone();
    let sc = scroll(a, ui, b, "table", (ids.len() + none.len()) as f32 * h + 40.0);
    let q = p.with_clip_rect(b);
    let mut y = b.top() + 3.0 - sc;
    let seg1 = |ui: &Ui, x: f32, cy: f32, l: &str, on: Option<Color32>, w0: f32, id: (usize, usize)| -> bool {
        let r = r4(x, cy - 8.0, w0, 17.0);
        let re = ui.interact(r.intersect(b), ui.scope_id().with(("tb", id)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on.is_some(), l));
        boxed(&q, r, on.unwrap_or(if re.hovered() { SOFT } else { BG }), on.unwrap_or(EDGE));
        tc(&q, r, l, if on.is_some() { HOV } else { DIM }, 11.0);
        re.clicked()
    };
    let roots = a.roots();
    for &i in &ids {
        if y > b.bottom() {
            break;
        }
        if y > b.top() - h {
            let o = a.plan.ops[i].clone();
            let to = disk_of(&roots, &o.dst).map(|d| d as u8);
            let from = disk_of(&roots, &o.src).map(|d| d as u8);
            let col = pane::disk_color(a, to);
            let cy = y + h / 2.0;
            let re = ui.interact(
                r4(l.left(), y, cx[2] - l.left() - 8.0, h).intersect(b),
                ui.scope_id().with(("tr", i)),
                Sense::click(),
            );
            if re.hovered() {
                fill(&q, r4(l.left(), y, l.width() - 10.0, h), SOFT)
            }
            ic(&q, Ic::Folder, cx[0] + 6.0, cy, col, 1.0);
            t(&q, cx[0] + 22.0, cy, &tail(&short(&o.src), ((cx[1] - cx[0] - 110.0) / (12.0 * CW)) as usize), WH, 12.0);
            tr(&q, cx[1], cy, &fmt_size(op_size(a, i)), WH, 12.0);
            for (j, &d) in dd.iter().enumerate() {
                let k = &a.disks[d as usize];
                let x = cx[2] + j as f32 * (bw + 4.0);
                if Some(d) == from {
                    t(&q, x + bw / 2.0 - 10.0, cy, "tu", GD, 11.0);
                    continue;
                }
                if seg1(ui, x, cy, &k.letter()[..1], (to == Some(d)).then_some(col), bw, (i, j)) {
                    a.cmds.push(Cmd::SetDisk(i, k.d.root.clone()))
                }
            }
            if seg1(ui, cx[2] + dd.len() as f32 * (bw + 4.0), cy, "brak", None, 46.0, (i, 99)) {
                a.table_none.push((o.src.clone(), op_size(a, i)));
                let s = o.src.clone();
                a.edit_plan(|p| {
                    p.remove(&s);
                    Ok(())
                });
                return;
            }
            tm(&q, cd, cy, &o.dst, col, 12.0, l.right() - cd - 16.0);
            if re.double_clicked() {
                reveal(a, &o.src)
            }
        }
        y += h;
    }
    for (n, (src, size)) in none.iter().enumerate() {
        let cy = y + h / 2.0;
        ic(&q, Ic::Folder, cx[0] + 6.0, cy, GREY, 1.0);
        t(&q, cx[0] + 22.0, cy, &tail(&short(src), ((cx[1] - cx[0] - 110.0) / (12.0 * CW)) as usize), DIM, 12.0);
        tr(&q, cx[1], cy, &fmt_size(*size), DIM, 12.0);
        let from = disk_of(&roots, src).map(|d| d as u8);
        for (j, &d) in dd.iter().enumerate() {
            if Some(d) == from {
                continue;
            }
            let root = a.disks[d as usize].d.root.clone();
            if seg1(ui, cx[2] + j as f32 * (bw + 4.0), cy, &root[..1], None, bw, (100_000 + n, j)) {
                let mut o = Op {
                    kind: Kind::Move,
                    src: src.clone(),
                    dst: format!("{root}{}", src.rsplit('\\').next().unwrap_or("")),
                    task: String::new(),
                };
                o.dst = on_disk(a, &o, &root);
                a.table_none.remove(n);
                a.edit_plan(|p| p.add(o));
                return;
            }
        }
        seg1(ui, cx[2] + dd.len() as f32 * (bw + 4.0), cy, "brak", Some(BAR), 46.0, (100_000 + n, 99));
        t(&q, cd, cy, "zostaje na miejscu", DIM, 12.0);
        y += h;
    }
    if ids.is_empty() && none.is_empty() {
        t(&q, l.left() + 34.0, b.top() + 24.0, "Najpierw dodaj foldery do planu przez Przenieś do.", DIM, 12.0);
    }
    // prawa strona
    let (x, e) = (s.left() + 20.0, s.right() - 20.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, "Dyski po planie", WH, 13.0);
    y += 28.0;
    for (i, d) in a.disks.iter().enumerate() {
        let m = a.ov.sum.get(i).copied().unwrap_or_default();
        if m == Sum::default() {
            continue;
        }
        let (now, _) = a.ov.free_after(i, d.d.free);
        tb(&p, x, y, &d.title(), WH, 12.0);
        let diff = now as i64 - d.d.free as i64;
        trb(
            &p,
            e,
            y,
            &format!("{}{}", if diff >= 0 { "−" } else { "+" }, fmt_size(diff.unsigned_abs())),
            if diff >= 0 { AD } else { pane::disk_color(a, Some(i as u8)) },
            12.0,
        );
        let n = ((e - x) / 5.0) as usize;
        let f = |v: u64| (n as f32 * (1.0 - v as f32 / d.d.total.max(1) as f32)).round() as usize;
        let (u0, u1) = (f(d.d.free).min(n), f(now).min(n));
        cells(&p, x, y + 18.0, 0, u0.min(u1), BAR, 10.0);
        cells(
            &p,
            x,
            y + 18.0,
            u0.min(u1),
            u0.max(u1),
            if u1 > u0 { pane::disk_color(a, Some(i as u8)) } else { AD.gamma_multiply(0.45) },
            10.0,
        );
        cells(&p, x, y + 18.0, u0.max(u1), n, OFF, 10.0);
        t(
            &p,
            x,
            y + 37.0,
            &format!("wolne {} → {}", fmt_size(d.d.free), fmt_size(now)),
            if m.inn > d.d.free + m.out { RM } else { TX },
            12.0,
        );
        y += 66.0;
    }
    y += 8.0;
    tb(&p, x, y, "Reguły podziału", WH, 13.0);
    y += 26.0;
    for (i, (n, def)) in RULES.iter().enumerate() {
        t(&p, x, y, n, TX, 12.0);
        let at = a.s.rules.iter().position(|r| r.0 == *n);
        let v = at.map(|i| a.s.rules[i].1.clone());
        let c = r4(x + 130.0, y - 11.0, e - x - 160.0, 22.0);
        let re = ui.interact(c, ui.scope_id().with(("rule", i)), Sense::click());
        boxed(&p, c, if re.hovered() { SOFT } else { BG }, EDGE);
        tm(
            &p,
            c.left() + 8.0,
            y,
            &v.clone().map_or("wybierz folder…".into(), |v| format!("→ {v}")),
            if v.is_some() { WH } else { DIM },
            12.0,
            c.width() - 14.0,
        );
        if re.clicked() {
            if let (None, Some(d)) = (at, dd.iter().find(|&&d| a.ov.targets.contains(&d))) {
                a.s.rules.push((n.to_string(), format!("{}{def}", a.disks[*d as usize].d.root)))
            }
            a.cmds.push(Cmd::PickDialog(Pick::Rule(i)))
        }
        if let Some(k) = at {
            let z = r4(e - 24.0, y - 11.0, 24.0, 22.0);
            let re = ui.interact(z, ui.scope_id().with(("rx", i)), Sense::click());
            ic(&p, Ic::Cross, z.center().x, y, if re.hovered() { WH } else { DIM }, 1.0);
            if re.clicked() {
                a.s.rules.remove(k);
            }
        }
        y += 28.0;
    }
    if button(
        ui,
        r4(x, s.bottom() - 92.0, e - x, 34.0),
        "Przejrzyj plan",
        Some(Ic::Move),
        if a.plan.ops.is_empty() { St::Off } else { St::Primary },
    ) {
        a.cmds.push(Cmd::Page(Page::Review))
    }
    if button(ui, r4(x, s.bottom() - 48.0, e - x, 28.0), "Pokaż na dyskach", Some(Ic::Columns), St::Plain) {
        for d in a.ov.targets.clone() {
            if !a.shown().contains(&d) {
                a.cmds.push(Cmd::Toggle(d))
            }
        }
        a.cmds.push(Cmd::Page(Page::Tree))
    }
}

// ---------- struktura ----------
fn structure(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    title(&p, r, Some(Ic::Model), "Struktura: TERAZ → SZKIC", "");
    t(&p, r.left() + 236.0, r.top() + 17.0, "pliki na dysku bez zmian", AD, 12.0);
    let cy = r.top() + 17.0;
    let (er, wa) = a.count_issues();
    let mut x = r.right() - 12.0;
    let b = |l: &str, i: Ic, st: St, x: &mut f32| {
        let wd = w(l, 12.0) + 40.0;
        *x -= wd;
        let c = button(ui, r4(*x, cy - 12.0, wd, 24.0), l, Some(i), st);
        *x -= 8.0;
        c
    };
    let has = if a.plan.ops.is_empty() { St::Off } else { St::Primary };
    if b("Przejrzyj plan", Ic::Move, has, &mut x) {
        a.cmds.push(Cmd::Page(Page::Review))
    }
    let s = format!("{er} {}, {wa} {}", plural(er, "błąd", "błędy", "błędów"), plural(wa, "uwaga", "uwagi", "uwag"));
    x = tr(
        &p,
        x - 6.0,
        cy,
        &s,
        if er > 0 {
            RM
        } else if wa > 0 {
            HIT
        } else {
            DIM
        },
        12.0,
    ) - 14.0;
    if b("Nowy folder", Ic::Plus, St::Plain, &mut x) {
        a.cmds.push(Cmd::NewDir(None))
    }
    if b("Cofnij", Ic::Undo, if a.undo.is_empty() { St::Off } else { St::Plain }, &mut x) {
        a.cmds.push(Cmd::Undo)
    }
    let body = cut(r, 34.0);
    let m = (body.left() + body.width() * 0.4).round();
    let src = a.shown().first().copied().unwrap_or(0);
    if a.trees[src as usize].is_none() {
        t(&p, body.left() + 34.0, body.top() + 34.0, "Najpierw przeskanuj dysk.", DIM, 12.0);
        return;
    }
    // na górze dyski źródłowe, pod nimi cele planu i reszta pokazanych
    let mut ds = vec![src];
    for d in a.ov.targets.iter().copied().chain(a.shown()) {
        if !ds.contains(&d) && a.trees[d as usize].is_some() {
            ds.push(d)
        }
    }
    let roots: Vec<Key> = ds.iter().map(|&d| (d, RKey::Real(ROOT))).collect();
    pane::tree(a, ui, Rect::from_min_max(body.min, pos2(m - 14.0, body.bottom())), ST_L, &roots[..1], false);
    let g = Rect::from_min_max(pos2(m - 14.0, body.top()), pos2(m + 14.0, body.bottom()));
    fill(&p, g, THEAD);
    pane::tree(a, ui, Rect::from_min_max(pos2(m + 14.0, body.top()), body.max), ST_R, &roots, true);
    if let Some(v) = a.views.get(&ST_L) {
        for (k, y) in &v.pos {
            if let Some(&i) = a.cx().real(*k).and_then(|r| a.ov.mark.get(&r)) {
                let (c, i2) = match a.plan.ops[i].kind {
                    Kind::Delete => (RM, Ic::Cross),
                    Kind::Rename => (RN, Ic::Edit),
                    _ => (pane::disk_color(a, a.ov.dst.get(&i).copied()), Ic::Move),
                };
                if *y > body.top() + 24.0 {
                    ic(&p, i2, m, *y, c, 1.0)
                }
            }
        }
    }
    // uwagi po sprawdzeniu, błędy na górze
    if !a.issues.is_empty() && !a.checking {
        let mut v: Vec<&px_plan::Issue> = a.issues.iter().collect();
        v.sort_by_key(|x| x.level == Level::Warn);
        let more = v.len().saturating_sub(3);
        v.truncate(3);
        let h = 34.0 + v.len() as f32 * 36.0 + if more > 0 { 18.0 } else { 0.0 };
        let c = r4(body.right() - 372.0, body.bottom() - h - 12.0, 360.0, h);
        let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, ui.scope_id().with("uwagi")));
        boxed(&p, c, PAN, EDGE2);
        tb(&p, c.left() + 12.0, c.top() + 17.0, "Uwagi po sprawdzeniu", WH, 12.0);
        for (i, x) in v.iter().enumerate() {
            let y = c.top() + 42.0 + i as f32 * 36.0;
            let (col, ico) = if x.level == Level::Error { (RM, Ic::Cross) } else { (HIT, Ic::Warn) };
            ic(&p, ico, c.left() + 20.0, y, col, 1.0);
            let name =
                x.op.and_then(|i| a.plan.ops.get(i))
                    .map(|o| format!("{}: ", o.src.rsplit('\\').next().unwrap_or("")))
                    .unwrap_or_default();
            tm(&p, c.left() + 36.0, y, &format!("{name}{}", x.title), WH, 12.0, 312.0);
            tm(&p, c.left() + 36.0, y + 15.0, &x.text, DIM, 11.0, 312.0);
        }
        if more > 0 {
            t(
                &p,
                c.left() + 36.0,
                c.bottom() - 14.0,
                &format!("i jeszcze {more}, wszystkie w przeglądzie planu"),
                DIM,
                11.0,
            );
        }
    }
    // zaznaczenie po lewej pokazuje to samo miejsce w szkicu
    if a.focus == ST_L {
        if let Some((d, i)) = a.views.get(&ST_L).and_then(|v| v.active).and_then(|k| a.cx().real(k)) {
            let to = a.cx().planned(d, i).and_then(|p| a.cx().at(&p)).unwrap_or((d, RKey::Real(i)));
            if a.views.get(&ST_R).and_then(|v| v.active) != Some(to) && a.cx().exists(to) {
                a.open_to(ST_R, to);
                let v = a.view(ST_R);
                v.active = Some(to);
                v.sel = [to].into()
            }
        }
    }
}

// ---------- ustawienia ----------
fn settings(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let l = r4(r.left(), r.top(), 230.0, r.height());
    fill(&p, l, PAN);
    fill(&p, r4(l.right(), r.top(), 1.0, r.height()), LN);
    if button(ui, r4(l.left() + 12.0, r.top() + 12.0, 206.0, 26.0), "Wróć", Some(Ic::Undo), St::Plain) {
        a.cmds.push(Cmd::Back)
    }
    tc(&p, r4(l.left(), r.top() + 42.0, 230.0, 20.0), "albo klawisz Esc", DIM, 11.0);
    for (i, (ico, n)) in [
        (Ic::Gear, "Widok"),
        (Ic::Treemap, "Treemapa"),
        (Ic::Scan, "Skanowanie"),
        (Ic::Trash, "Usuwanie"),
        (Ic::Agent, "Agenci"),
        (Ic::Refresh, "Aktualizacje"),
    ]
    .iter()
    .enumerate()
    {
        let c = r4(l.left() + 8.0, r.top() + 72.0 + i as f32 * 28.0, 214.0, 26.0);
        let re = ui.interact(c, ui.scope_id().with(("st", i)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *n));
        let on = a.settings_tab == i as u8;
        if on || re.hovered() {
            p.rect_filled(c, 3.0, if on { SELB } else { SOFT });
        }
        ic(&p, *ico, c.left() + 20.0, c.center().y, if on { WH } else { DIM }, 1.0);
        t(&p, c.left() + 38.0, c.center().y, n, if on { WH } else { TX }, 12.0);
        if re.clicked() {
            a.settings_tab = i as u8
        }
    }
    let x = l.right() + 32.0;
    let e = r.right() - 32.0;
    let mut y = r.top() + 24.0;
    let opt = |ui: &Ui, y: &mut f32, n: &str, s: &str, o: &[&str], v: usize| -> Option<usize> {
        tb(&p, x, *y + 10.0, n, WH, 12.0);
        t(&p, x, *y + 27.0, s, DIM, 11.0);
        let k = seg(ui, x + 430.0f32.min((e - x) * 0.45), *y + 18.0, o, v).0;
        line(&p, x, *y + 43.0, e - x);
        *y += 50.0;
        k
    };
    match a.settings_tab {
        0 => {
            tb(&p, x, y, "Rozmiar listy", WH, 13.0);
            y += 18.0;
            let cw = ((e - x - 32.0) / 3.0).min(368.0);
            for (i, n) in ["gęsty, wiersz 19 px", "zwykły, wiersz 24 px", "duży, wiersz 28 px"].iter().enumerate() {
                let c = r4(x + i as f32 * (cw + 16.0), y, cw, 154.0);
                let re = ui.interact(c, ui.scope_id().with(("dn", i)), Sense::click());
                re.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, a.s.dense == i as u8, *n));
                let on = a.s.dense == i as u8;
                boxed(&p, c, if on || re.hovered() { CARD } else { PAN }, if on { WH } else { EDGE });
                t(&p, c.left() + 12.0, c.top() + 17.0, n, if on { WH } else { DIM }, 11.0);
                let (h, f, sm, ind) = pane::preset(i as u8);
                for (j, (nm, pc, sz, col, d)) in [
                    ("Media", "35,3%", "21,5 GB", WH, 0.0),
                    ("AI-Video-Studio", "98,3%", "21,1 GB", MV, 1.0),
                    ("Czesci", "0,6%", "138,5 MB", MV, 1.0),
                    ("Projekty-wideo", "0,6%", "122,0 MB", WH, 1.0),
                ]
                .iter()
                .enumerate()
                {
                    let cy = c.top() + 42.0 + j as f32 * h;
                    let px = c.left() + 18.0 + d * ind;
                    if *d > 0.0 {
                        fill(
                            &p,
                            r4(
                                px - ind,
                                cy - h / 2.0 + if j == 1 { -3.0 } else { 0.0 },
                                1.0,
                                if j == 3 { h / 2.0 } else { h },
                            ),
                            GD,
                        );
                        fill(&p, r4(px - ind, cy.floor(), ind - 5.0, 1.0), GD)
                    }
                    ic(&p, if j == 0 { Ic::Minus9 } else { Ic::Plus9 }, px + 0.5, cy, TX, 1.0);
                    ic(&p, if j == 0 { Ic::Open } else { Ic::Folder }, px + 17.0, cy, *col, 1.0);
                    tm(&p, px + 29.0, cy, nm, *col, f, c.right() - 150.0 - px - 29.0);
                    tr(&p, c.right() - 96.0, cy, pc, DIM, sm);
                    tr(&p, c.right() - 14.0, cy, sz, *col, f);
                }
                if re.clicked() {
                    a.cmds.push(Cmd::Dense(i as u8))
                }
            }
            y += 176.0;
            tb(&p, x, y, "Położenie panelu planu", WH, 13.0);
            y += 16.0;
            for (i, n) in
                ["lewy górny", "prawy górny", "lewy dolny", "prawy dolny", "przypięty z boku"].iter().enumerate()
            {
                let c = r4(x + i as f32 * 144.0, y, 128.0, 70.0);
                let re = ui.interact(c, ui.scope_id().with(("pp", i)), Sense::click());
                re.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::RadioButton, true, a.s.plan_pos == i as u8, *n)
                });
                let on = a.s.plan_pos == i as u8;
                boxed(
                    &p,
                    c,
                    BG,
                    if on {
                        WH
                    } else if re.hovered() {
                        GD
                    } else {
                        EDGE
                    },
                );
                let k = [
                    (6.0, 6.0, 42.0, 28.0),
                    (80.0, 6.0, 42.0, 28.0),
                    (6.0, 36.0, 42.0, 28.0),
                    (80.0, 36.0, 42.0, 28.0),
                    (87.0, 1.0, 40.0, 68.0),
                ][i];
                fill(&p, r4(c.left() + k.0, c.top() + k.1, k.2, k.3), if on { WH } else { EDGE2 });
                t(&p, c.left(), c.bottom() + 12.0, n, if on { WH } else { DIM }, 11.0);
                if re.clicked() {
                    (a.s.plan_pos, a.s.plan_open) = (i as u8, true)
                }
            }
            y += 102.0;
            if let Some(i) = opt(
                ui,
                &mut y,
                "Rozwijanie folderów",
                "Znak przed ikoną folderu",
                &["+ i −", "trójkąty"],
                a.s.tri as usize,
            ) {
                a.s.tri = i == 1
            }
            if let Some(i) = opt(
                ui,
                &mut y,
                "Linie drzewa",
                "Łączą folder z każdym plikiem",
                &["widoczne", "delikatne"],
                a.s.soft as usize,
            ) {
                a.s.soft = i == 1
            }
            if let Some(i) = opt(
                ui,
                &mut y,
                "Nowy dysk",
                "Gdzie pojawia się po zaznaczeniu na liście",
                &["automatycznie", "zawsze obok"],
                a.s.new_disk as usize,
            ) {
                a.s.new_disk = i as u8
            }
        }
        1 => {
            if let Some(i) = opt(
                ui,
                &mut y,
                "Treemapa przy starcie",
                "Otwierasz ją ikoną na dole okna albo klawiszem M",
                &["zamknięta", "ostatnia wysokość"],
                a.s.map_start as usize,
            ) {
                a.s.map_start = i as u8
            }
            if let Some(i) = opt(
                ui,
                &mut y,
                "Kolory treemapy",
                "Plan pokazuje przenoszone i usuwane",
                &["typ pliku", "plan"],
                a.s.map_plan as usize,
            ) {
                a.s.map_plan = i == 1
            }
            for c in [
                Cat::Video,
                Cat::Image,
                Cat::Audio,
                Cat::Code,
                Cat::Archive,
                Cat::Data,
                Cat::App,
                Cat::System,
                Cat::Other,
            ] {
                ic(&p, cat_icon(c), x + 6.0, y + 12.0, cat_color(c), 1.0);
                fill(&p, r4(x + 24.0, y + 4.0, 16.0, 16.0), cat_color(c));
                t(
                    &p,
                    x + 50.0,
                    y + 12.0,
                    match c {
                        Cat::Video => "wideo",
                        Cat::Image => "obrazy",
                        Cat::Audio => "dźwięk",
                        Cat::Code => "kod",
                        Cat::Archive => "archiwa i obrazy dysków",
                        Cat::Data => "dane i bazy",
                        Cat::App => "programy i biblioteki",
                        Cat::System => "pliki systemu",
                        _ => "inne",
                    },
                    TX,
                    12.0,
                );
                y += 24.0
            }
        }
        2 => {
            if let Some(i) = opt(
                ui,
                &mut y,
                "Tryb skanowania",
                "Szybki wymaga zgody administratora i dysku NTFS",
                &["pytaj", "szybki", "zwykły"],
                a.s.scan as usize,
            ) {
                a.s.scan = i as u8
            }
            t(
                &p,
                x,
                y + 14.0,
                if a.admin {
                    "Program działa teraz z uprawnieniami administratora."
                } else {
                    "Program działa teraz bez uprawnień administratora."
                },
                DIM,
                12.0,
            );
            y += 44.0;
            tb(&p, x, y, "Dodane foldery", WH, 13.0);
            y += 24.0;
            if a.s.folders.is_empty() {
                t(&p, x, y, "Brak. Dodasz je z listy dysków.", DIM, 12.0);
            }
            for f in a.s.folders.clone() {
                t(&p, x + 24.0, y, &f, TX, 12.0);
                if cross(ui, x + 6.0, y, &f) {
                    a.s.folders.retain(|q| *q != f)
                }
                y += 22.0
            }
        }
        3 => {
            if let Some(i) = opt(
                ui,
                &mut y,
                "Klawisz Del",
                "Usuwanie na stałe zawsze wymaga przytrzymania",
                &["do Kosza", "dodaj do planu"],
                a.s.del_key as usize,
            ) {
                a.s.del_key = i as u8
            }
            if let Some(i) = opt(
                ui,
                &mut y,
                "Usuwane w planie",
                "Co robi wykonanie planu",
                &["do Kosza", "na stałe"],
                a.s.permanent as usize,
            ) {
                a.s.permanent = i == 1
            }
            if let Some(i) = opt(
                ui,
                &mut y,
                "Sprawdzanie kopii",
                "Suma kontrolna czyta plik drugi raz, ale daje pewność",
                &["suma kontrolna", "rozmiar"],
                !a.s.hash as usize,
            ) {
                a.s.hash = i == 0
            }
            y += 16.0;
            tb(&p, x, y, "Chronione przez Ciebie", WH, 13.0);
            t(&p, x, y + 20.0, "Pliki Windows i zainstalowane programy są chronione zawsze.", DIM, 11.0);
            y += 46.0;
            if a.s.protect.is_empty() {
                t(&p, x, y, "Brak. Prawy przycisk na folderze, potem Chroń przed usunięciem.", DIM, 12.0);
            }
            for f in a.s.protect.clone() {
                t(&p, x + 24.0, y, &f, TX, 12.0);
                if cross(ui, x + 6.0, y, &f) {
                    a.s.protect.retain(|q| *q != f)
                }
                y += 22.0
            }
        }
        5 => {
            use crate::update::{self, State::*};
            tb(&p, x, y, &format!("pixtree {}", update::version(update::current())), WH, 13.0);
            y += 26.0;
            if let Some(i) = opt(
                ui,
                &mut y,
                "Sprawdzaj przy starcie",
                "Tylko sprawdza. Instalacja zawsze po Twoim kliknięciu",
                &["tak", "nie"],
                !a.s.update_check as usize,
            ) {
                a.s.update_check = i == 0
            }
            y += 16.0;
            let (text, color, next) = match &a.upd {
                Idle => {
                    ("Nowe wersje przychodzą z GitHuba.".to_string(), DIM, Some(("Sprawdź teraz", Cmd::CheckUpdate)))
                }
                Checking => ("Sprawdzam…".into(), DIM, None),
                Latest => ("Masz najnowszą wersję.".into(), TX, Some(("Sprawdź ponownie", Cmd::CheckUpdate))),
                Found(n) => (
                    format!("Jest nowa wersja {}.", update::version(n.build)),
                    WH,
                    Some(("Pobierz i zainstaluj", Cmd::InstallUpdate)),
                ),
                Installing(n, _) => (format!("Pobieram {}…", update::version(*n)), WH, None),
                Ready(n) => (
                    format!("Wersja {} jest zainstalowana. Zadziała po ponownym uruchomieniu.", update::version(*n)),
                    WH,
                    Some(("Uruchom ponownie", Cmd::Restart)),
                ),
                Failed(e) => (e.clone(), HIT, Some(("Sprawdź ponownie", Cmd::CheckUpdate))),
            };
            tm(&p, x, y, &text, color, 12.0, e - x);
            if let Installing(_, total) = a.upd {
                let got = update::downloaded().min(total);
                let f = got as f32 / total.max(1) as f32;
                bar(&p, x, y + 24.0, f, WH, 60, 10.0);
                t(
                    &p,
                    x,
                    y + 44.0,
                    &format!("{:.0}%  ·  {} z {}", f * 100.0, fmt_size(got), fmt_size(total)),
                    DIM,
                    11.0,
                );
            }
            if let Some((l, c)) = next {
                if button(ui, r4(x, y + 18.0, 180.0, 28.0), l, None, St::Primary) {
                    a.cmds.push(c)
                }
            }
        }
        _ => {
            use px_agent::Access::*;
            let c = a.acfg.clone();
            let v = match c.access {
                PlanAndSearch => 0,
                SearchOnly => 1,
                Off => 2,
            };
            let mut n = c.clone();
            if let Some(i) = opt(
                ui,
                &mut y,
                "Agenci przez MCP",
                "Wykonanie planu zawsze zatwierdzasz Ty",
                &["szukanie i plan", "tylko szukanie", "wyłączone"],
                v,
            ) {
                n.access = [PlanAndSearch, SearchOnly, Off][i]
            }
            if let Some(i) = opt(
                ui,
                &mut y,
                "Praca agentów",
                "Wstrzymany agent dostaje odmowę",
                &["włączona", "wstrzymana"],
                c.paused as usize,
            ) {
                n.paused = i == 1
            }
            y += 16.0;
            tb(&p, x, y, "Jak podłączyć agenta", WH, 13.0);
            let exe = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.join("pixtree-cli.exe")))
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let cmd = format!("claude mcp add pixtree -- \"{exe}\" mcp");
            let b = r4(x, y + 18.0, (e - x).min(900.0), 30.0);
            boxed(&p, b, PAN, EDGE);
            tm(&p, b.left() + 12.0, b.center().y, &cmd, TX, 12.0, b.width() - 120.0);
            if button(ui, r4(b.right() - 92.0, b.top() + 4.0, 86.0, 22.0), "Kopiuj", Some(Ic::Copy), St::Plain) {
                ui.ctx().copy_text(cmd)
            }
            t(&p, x, y + 64.0, "Ten sam program działa w terminalu: pixtree-cli --help", DIM, 11.0);
            y += 96.0;
            tb(&p, x, y, "Zablokowani agenci", WH, 13.0);
            y += 24.0;
            if c.blocked.is_empty() {
                t(&p, x, y, "Brak.", DIM, 12.0);
            }
            for f in &c.blocked {
                t(&p, x + 24.0, y, f, TX, 12.0);
                if cross(ui, x + 6.0, y, f) {
                    a.cmds.push(Cmd::Block(f.clone()))
                }
                y += 22.0
            }
            if n != c {
                match px_agent::set_config(&n) {
                    Ok(()) => a.acfg = n,
                    Err(e) => a.note("Agenci", &e, true),
                }
            }
        }
    }
}
fn cross(ui: &Ui, x: f32, y: f32, id: &str) -> bool {
    let re = ui.interact(
        Rect::from_center_size(pos2(x, y), vec2(18.0, 18.0)),
        ui.scope_id().with(("x", id)),
        Sense::click(),
    );
    ic(ui.painter(), Ic::Cross, x, y, if re.hovered() { RM } else { DIM }, 1.0);
    re.clicked()
}

// ---------- panele pływające ----------
pub fn plan_panel(a: &mut App, ui: &Ui, area: Rect) {
    let ctx = ui.ctx().clone();
    let tasks: Vec<(String, String)> =
        a.plan.tasks.iter().filter(|t| a.plan.ops.iter().any(|o| o.task == t.0)).cloned().collect();
    let free: Vec<usize> =
        (0..a.disks.len()).filter(|&i| a.ov.sum.get(i).is_some_and(|s| *s != Sum::default())).collect();
    let nt = tasks.len().min(8);
    let empty = a.plan.ops.is_empty();
    let h = if empty {
        92.0
    } else {
        31.0 + 8.0
            + 5.0 * 19.0
            + 8.0
            + if nt > 0 { nt as f32 * 19.0 + 10.0 } else { 0.0 }
            + free.len() as f32 * 19.0
            + 44.0
    };
    let w0 = 264.0;
    let r = match a.s.plan_pos {
        0 => r4(area.left() + 12.0, area.top() + 33.0, w0, h),
        1 => r4(area.right() - w0 - 18.0, area.top() + 33.0, w0, h),
        2 => r4(area.left() + 12.0, area.bottom() - h - 12.0, w0, h),
        4 => r4(area.right() - w0, area.top(), w0, area.height()),
        _ => r4(area.right() - w0 - 18.0, area.bottom() - h - 12.0, w0, h),
    };
    egui::Area::new(egui::Id::unique("plan")).order(egui::Order::Middle).fixed_pos(r.min).constrain(false).show(
        &ctx,
        |ui| {
            ui.allocate_space(r.size());
            ui.interact(r, ui.scope_id().with("bg"), Sense::click_and_drag());
            let p = ui.painter().clone();
            boxed(&p, r, PAN, EDGE2);
            let (x, e) = (r.left() + 12.0, r.right() - 12.0);
            tb(&p, x, r.top() + 15.0, "Plan zmian", WH, 12.0);
            let link = |s: &str, right: f32| {
                let b = r4(right - w(s, 11.0), r.top() + 4.0, w(s, 11.0), 22.0);
                let re = ui.interact(b, ui.scope_id().with(s), Sense::click());
                re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s));
                t(&p, b.left(), r.top() + 15.0, s, if re.hovered() { WH } else { DIM }, 11.0);
                re.clicked()
            };
            if link("ukryj", e) {
                a.s.plan_open = false
            }
            if link(if a.s.plan_pos == 4 { "odepnij" } else { "przypnij" }, e - 46.0) {
                a.s.plan_pos = if a.s.plan_pos == 4 { 3 } else { 4 }
            }
            line(&p, r.left() + 1.0, r.top() + 30.0, w0 - 2.0);
            let mut y = r.top() + 46.0;
            if empty {
                t(&p, x, y, "Pusty. Przeciągnij folder na inny", DIM, 11.0);
                t(&p, x, y + 16.0, "dysk albo użyj prawego przycisku.", DIM, 11.0);
                return;
            }
            let mv: u64 =
                a.plan.ops.iter().enumerate().filter(|(_, o)| o.kind == Kind::Move).map(|(i, _)| op_size(a, i)).sum();
            let rm: u64 =
                a.plan.ops.iter().enumerate().filter(|(_, o)| o.kind == Kind::Delete).map(|(i, _)| op_size(a, i)).sum();
            let n = |k: Kind| a.plan.ops.iter().filter(|o| o.kind == k).count();
            let new = a.ov.virt.values().filter(|v| v.src.is_none()).count();
            let all: u64 = (0..a.trees.len())
                .filter(|&d| a.shown().contains(&(d as u8)))
                .filter_map(|d| a.trees[d].as_ref())
                .map(|t| t.get(ROOT).size)
                .sum();
            for (c, l, v) in [
                (MV, "przenoszone", fmt_size(mv)),
                (RM, "usuwane", fmt_size(rm)),
                (AD, "nowe foldery", new.to_string()),
                (RN, "zmiana nazwy", n(Kind::Rename).to_string()),
                (TX, "bez zmian", fmt_size(all.saturating_sub(mv + rm))),
            ] {
                fill(&p, r4(x, y - 4.0, 8.0, 8.0), c);
                t(&p, x + 16.0, y, l, c, 12.0);
                tr(&p, e, y, &v, WH, 12.0);
                y += 19.0
            }
            line(&p, r.left() + 1.0, y - 5.0, w0 - 2.0);
            y += 9.0;
            for (id, name) in tasks.iter().take(8) {
                let all = a.plan.ops.iter().enumerate().filter(|(_, o)| o.task == *id);
                let (c, s) = all.fold((0, 0), |x, (i, _)| (x.0 + 1, x.1 + op_size(a, i)));
                fill(&p, r4(x + 2.0, y - 2.0, 4.0, 4.0), DIM);
                tm(&p, x + 16.0, y, if name.is_empty() { id } else { name }, TX, 12.0, 130.0);
                tr(&p, e, y, &format!("{c} · {}", fmt_size(s)), DIM, 11.0);
                y += 19.0;
            }
            if nt > 0 {
                line(&p, r.left() + 1.0, y - 5.0, w0 - 2.0);
                y += 10.0
            }
            for &i in &free {
                let d = &a.disks[i];
                let (_, f) = a.ov.free_after(i, d.d.free);
                t(&p, x, y, &format!("Wolne {}", elide(&d.letter(), 12.0, 30.0)), DIM, 12.0);
                let g = |b: u64| fmt_size(b);
                trb(
                    &p,
                    e,
                    y,
                    &format!("{} → {}", g(d.d.free), g(f)),
                    if a.ov.sum[i].inn > d.d.free + a.ov.sum[i].out { RM } else { WH },
                    11.0,
                );
                y += 19.0
            }
            let by = if a.s.plan_pos == 4 { y + 4.0 } else { r.bottom() - 32.0 };
            if button(ui, r4(x, by, e - x, 24.0), "Przejrzyj plan", Some(Ic::Move), St::Primary) {
                a.cmds.push(Cmd::Page(Page::Review))
            }
        },
    );
}
pub fn agents(a: &mut App, ui: &Ui, area: Rect) {
    let ctx = ui.ctx().clone();
    let prop = a.props.first().cloned();
    let n = prop.as_ref().map_or(0, |p| p.items.len().min(((area.height() - 330.0) / 42.0).clamp(2.0, 8.0) as usize));
    let log: Vec<_> = a.alog.iter().rev().take(5).cloned().collect();
    let h = 34.0
        + if prop.is_some() { 30.0 + n as f32 * 42.0 + 80.0 } else { 34.0 }
        + 34.0
        + log.len().max(1) as f32 * 19.0
        + 44.0;
    let w0 = 468.0;
    let r = r4(area.right() - w0 - 12.0, (area.top() + 14.0).min(area.bottom() - h).max(96.0), w0, h);
    egui::Area::new(egui::Id::unique("agenci")).order(egui::Order::Middle).fixed_pos(r.min).constrain(false).show(
        &ctx,
        |ui| {
            ui.allocate_space(r.size());
            ui.interact(r, ui.scope_id().with("bg"), Sense::click_and_drag());
            let p = ui.painter().clone();
            p.add(
                egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) }
                    .as_shape(r, 3.0),
            );
            boxed(&p, r, CARD, EDGE2);
            let (x, e) = (r.left() + 12.0, r.right() - 12.0);
            ic(&p, Ic::Agent, x + 7.0, r.top() + 18.0, WH, 1.0);
            let mut y = r.top() + 18.0;
            if cross(ui, e - 4.0, y, "agenci") {
                a.agents_open = false
            }
            if let Some(q) = prop {
                let c = q.items.len() as u64;
                tb(
                    &p,
                    x + 24.0,
                    y,
                    &elide(&format!("{} proponuje {c} {}", q.who, plural(c, "zmianę", "zmiany", "zmian")), 12.0, 300.0),
                    WH,
                    12.0,
                );
                tr(
                    &p,
                    e - 18.0,
                    y,
                    &if a.props.len() > 1 { format!("1 z {}", a.props.len()) } else { when(q.when) },
                    DIM,
                    11.0,
                );
                y += 25.0;
                tm(&p, x, y, &format!("„{}”", q.reason), TX, 12.0, e - x);
                y += 17.0;
                line(&p, r.left() + 1.0, y, w0 - 2.0);
                y += 18.0;
                let z = r4(x - 4.0, y - 14.0, e - x + 8.0, n as f32 * 42.0);
                let off = scroll(a, ui, z, "prop", q.items.len() as f32 * 42.0);
                let end = z.bottom() + 14.0;
                let top = y;
                let e0 = e;
                let e = if q.items.len() > n { e - 8.0 } else { e };
                let pick = a.picks.entry(q.id.clone()).or_insert_with(|| (0..q.items.len()).collect());
                let all = p.clone();
                let p = p.with_clip_rect(z);
                for (i, it) in q.items.iter().enumerate().skip((off / 42.0) as usize).take(n + 1) {
                    let mut y = top + i as f32 * 42.0 - off;
                    let re = ui.interact(
                        r4(x, y - 11.0, e - x, 40.0).intersect(z),
                        ui.scope_id().with(("it", i)),
                        Sense::click(),
                    );
                    re.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::CheckBox, true, pick.contains(&i), &it.op.src)
                    });
                    if re.clicked() && !pick.remove(&i) {
                        pick.insert(i);
                    }
                    check(&p, x, y, pick.contains(&i));
                    let (k, c) = match it.op.kind {
                        Kind::Delete => (Ic::Cross, RM),
                        Kind::Rename => (Ic::Edit, RN),
                        Kind::NewDir => (Ic::Plus, AD),
                        _ => (Ic::Move, MV),
                    };
                    ic(&p, k, x + 28.0, y, c, 1.0);
                    t(&p, x + 44.0, y, &tail(&short(&it.op.src), 44), c, 12.0);
                    if it.size > 0 {
                        tr(&p, e, y, &fmt_size(it.size), WH, 12.0);
                    }
                    tm(
                        &p,
                        x + 44.0,
                        y + 16.0,
                        &if it.op.dst.is_empty() {
                            it.why.clone()
                        } else {
                            format!("→ {}  {}", tail(&short(&it.op.dst), 40), it.why)
                        },
                        DIM,
                        11.0,
                        e - x - 50.0,
                    );
                    re.on_hover_text(format!("{}\n{}", it.op.src, it.op.dst));
                    y += 42.0;
                    let _ = y;
                }
                let (p, e) = (all, e0);
                y = end;
                let sum: u64 = q.items.iter().enumerate().filter(|(i, _)| pick.contains(i)).map(|x| x.1.size).sum();
                tm(
                    &p,
                    x,
                    y,
                    &format!("Zaznaczone {} z {c}, {}. Dysk bez zmian do wykonania planu.", pick.len(), fmt_size(sum)),
                    TX,
                    11.0,
                    e - x,
                );
                y += 16.0;
                let mut v: Vec<usize> = pick.iter().copied().collect();
                v.sort();
                if button(
                    ui,
                    r4(x, y, 200.0, 26.0),
                    "Dodaj do planu",
                    Some(Ic::Check),
                    if v.is_empty() { St::Off } else { St::Primary },
                ) {
                    a.cmds.push(Cmd::Accept(q.id.clone(), v))
                }
                if button(ui, r4(x + 208.0, y, 100.0, 26.0), "Odrzuć", None, St::Plain) {
                    a.cmds.push(Cmd::Reject(q.id.clone()))
                }
                if button(ui, r4(x + 316.0, y, e - x - 316.0, 26.0), "Zablokuj", Some(Ic::Lock), St::Plain) {
                    a.cmds.push(Cmd::Block(q.who.clone()))
                }
                y += 40.0;
            } else {
                tb(&p, x + 24.0, y, "Agenci", WH, 12.0);
                t(&p, x, y + 28.0, "Nie ma propozycji. Agent może szukać i proponować, nie usuwać.", DIM, 11.0);
                y += 46.0;
            }
            line(&p, r.left() + 1.0, y, w0 - 2.0);
            y += 18.0;
            tb(&p, x, y, "Co robił agent", WH, 12.0);
            y += 22.0;
            if log.is_empty() {
                t(&p, x, y, "Jeszcze nic.", DIM, 12.0);
                y += 19.0
            }
            for l in log {
                t(&p, x, y, &when(l.when), DIM, 11.0);
                tm(
                    &p,
                    x + 108.0,
                    y,
                    &format!("{}: {}", l.who, l.text),
                    if l.error { RM } else { TX },
                    11.0,
                    e - x - 108.0,
                );
                y += 19.0
            }
            let acc = match a.acfg.access {
                px_agent::Access::PlanAndSearch => "szukanie i plan",
                px_agent::Access::SearchOnly => "tylko szukanie",
                px_agent::Access::Off => "wyłączone",
            };
            t(&p, x, r.bottom() - 20.0, &format!("Dostęp: {acc}"), DIM, 11.0);
            if button(
                ui,
                r4(e - 230.0, r.bottom() - 32.0, 110.0, 24.0),
                if a.acfg.paused { "Wznów" } else { "Wstrzymaj" },
                Some(if a.acfg.paused { Ic::Move } else { Ic::Pause }),
                St::Plain,
            ) {
                a.cmds.push(Cmd::PauseAgents)
            }
            if button(ui, r4(e - 112.0, r.bottom() - 32.0, 112.0, 24.0), "Ustawienia", Some(Ic::Gear), St::Plain) {
                a.settings_tab = 4;
                a.cmds.push(Cmd::Page(Page::Settings))
            }
        },
    );
    let _ = StrokeKind::Inside;
}
