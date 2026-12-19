//! Panel z drzewem: wiersze, linie, kolumny, zaznaczanie, przeciąganie i klawiatura.
use crate::{app::*, icons::Ic, kit::*, layout, menu, rows::*};
use eframe::egui::{
    self, pos2, vec2, Color32, CursorIcon, Key as K, Margin, Modifiers, Order, Painter, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextEdit, Ui,
};
use px_core::{fmt_num, fmt_size, plural, ROOT};
use px_plan::Kind;

/// (wysokość wiersza, czcionka, mała czcionka, wcięcie)
pub fn preset(d: u8) -> (f32, f32, f32, f32) {
    [(19.0, 13.0, 12.0, 16.0), (24.0, 13.0, 12.0, 20.0), (28.0, 15.0, 13.0, 22.0)][d.min(2) as usize]
}
#[derive(Clone, Copy)]
struct Cols {
    bar: Option<(f32, usize)>,
    pct: f32,
    size: f32,
    files: Option<f32>,
    plan: Option<f32>,
}
/// Najmniejsze szerokości kolumn: Folder, Udział, Rozmiar, Pliki.
const COL_MIN: [f32; 4] = [160.0, 48.0, 75.0, 60.0];
/// Szerokości przed kolumną Plan; None = kolumny nie ma.
fn widths(c: &Cols) -> [Option<f32>; 4] {
    let b = c.bar.map(|b| b.0);
    [b, b.map(|b| c.pct - b), b.map(|_| c.size - c.pct), c.files.map(|f| f - c.size)]
}
/// Domyślny układ z dodanymi szerokościami `d`, które ustawił użytkownik.
fn cols(width: f32, struct_right: bool, d: [f32; 4]) -> Cols {
    let base = default_cols(width, struct_right);
    if base.bar.is_none() {
        return base;
    } // wąski panel układa się sam
    let was = widths(&base);
    let mut v: [f32; 4] = std::array::from_fn(|i| was[i].map_or(0.0, |x| (x + d[i]).max(COL_MIN[i])));
    // za wąski panel na ustawione szerokości: ściskamy od lewej
    let mut over = v.iter().sum::<f32>() - (width - 40.0);
    for i in 0..4 {
        if was[i].is_some() && over > 0.0 {
            let cut = (v[i] - COL_MIN[i]).clamp(0.0, over);
            v[i] -= cut;
            over -= cut
        }
    }
    let pct = v[0] + v[1];
    let size = pct + v[2];
    let files = was[3].map(|_| size + v[3]);
    let gap = base.plan.map_or(0.0, |p| p - base.files.unwrap_or(base.size));
    Cols {
        bar: Some((v[0], ((v[1] - 47.0) / 5.0).clamp(0.0, 60.0) as usize)),
        pct,
        size,
        files,
        plan: base.plan.map(|_| files.unwrap_or(size) + gap),
    }
}
/// Miejsca podziału w nagłówku: (kolumna po lewej, położenie).
fn dividers(c: &Cols) -> impl Iterator<Item = (usize, f32)> {
    [c.bar.map(|b| b.0 - 8.0), c.bar.map(|_| c.pct + 8.0), c.bar.map(|_| c.size + 8.0), c.files.map(|f| f + 10.0)]
        .into_iter()
        .enumerate()
        .filter_map(|(i, x)| Some((i, x?)))
}
fn default_cols(w: f32, struct_right: bool) -> Cols {
    if struct_right && w > 620.0 {
        return Cols {
            bar: Some((w * 0.38, 11)),
            pct: w * 0.38 + 102.0,
            size: w * 0.38 + 180.0,
            files: None,
            plan: Some(w * 0.38 + 196.0),
        };
    }
    if w > 1000.0 {
        let k = (w - 1440.0).max(0.0) * 0.45;
        Cols {
            bar: Some((520.0 + k, 20)),
            pct: 668.0 + k,
            size: 756.0 + k,
            files: Some(846.0 + k),
            plan: Some(868.0 + k),
        }
    } else if w > 600.0 {
        Cols {
            bar: Some((w * 0.447, 11)),
            pct: w * 0.447 + 102.0,
            size: w * 0.447 + 180.0,
            files: None,
            plan: Some(w * 0.447 + 194.0),
        }
    } else {
        Cols { bar: None, pct: w - 112.0, size: w - 34.0, files: None, plan: None }
    }
}
pub fn disk_color(a: &App, d: Option<u8>) -> Color32 {
    d.and_then(|d| a.ov.targets.iter().position(|&x| x == d)).map_or(MV, |i| DISKS[i % DISKS.len()])
}
fn pct(f: f32) -> String {
    format!("{:.1}%", f * 100.0).replace('.', ",")
}

/// Wszystkie panele dysków albo jeden na całość.
pub fn panes(a: &mut App, ui: &Ui, r: Rect) {
    let Some(mut l) = a.lay.take() else { return };
    if let Some(d) = a.solo.filter(|d| l.leaves().contains(d)) {
        a.lay = Some(l);
        pane(a, ui, r, d, true);
        return;
    }
    let n = l.leaves().len();
    let mut v = vec![];
    l.rects(r, &mut v);
    if n > 1 {
        l.handles(ui, r, 1)
    }
    a.lay = Some(l);
    for &(d, q) in &v {
        pane(a, ui, q, d, n > 1)
    }
    if n > 1 {
        link(a, ui)
    }
    drag_pane(a, ui, &v);
}
fn pane(a: &mut App, ui: &Ui, r: Rect, d: u8, head: bool) {
    let mut body = r;
    if head {
        body.min.y += 28.0;
        pane_head(a, ui, Rect::from_min_max(r.min, pos2(r.right(), body.top())), d, r)
    }
    if a.map_full && a.s.map_open {
        crate::map::draw(a, ui, body, d);
        return;
    }
    tree(a, ui, body, d, &[(d, RKey::Real(ROOT))], false);
}
fn pane_head(a: &mut App, ui: &Ui, r: Rect, d: u8, whole: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let x = &a.disks[d as usize];
    let foc = a.focus == d;
    fill(&p, r, HEAD);
    fill(&p, r4(r.left(), r.top(), r.width(), 2.0), if foc { WH } else { LN });
    line(&p, r.left(), r.bottom() - 1.0, r.width());
    let cy = r.center().y + 1.0;
    let re = ui.interact(r, ui.scope_id().with(("ph", d)), Sense::click_and_drag());
    if re.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab)
    }
    let (after, _) = a.ov.free_after(d as usize, x.d.free);
    let full = a.ov.free_after(d as usize, x.d.free).1;
    let gb = |b: u64| fmt_size(b);
    let free = if full != x.d.free {
        format!("{} → {} wolne", gb(x.d.free), gb(full))
    } else {
        format!("wolne {}", gb(after))
    };
    let many = a.shown().len() > 1;
    let mut right = r.right() - 12.0;
    if many {
        let c =
            ui.interact(r4(r.right() - 26.0, r.top(), 26.0, r.height()), ui.scope_id().with(("px", d)), Sense::click());
        c.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Zamknij panel {}", x.letter())));
        ic(&p, Ic::Cross, r.right() - 14.0, cy, if c.hovered() { WH } else { DIM }, 1.0);
        if c.clicked() {
            a.cmds.push(Cmd::Toggle(d))
        }
        right -= 16.0;
    }
    let l = tr(&p, right, cy, &free, if foc { WH } else { TX }, 12.0);
    ic(&p, if x.d.root.len() > 3 { Ic::Folder } else { Ic::Drive }, r.left() + 18.0, cy, WH, 1.0);
    let title = x.title();
    let room = l - r.left() - 46.0;
    let e = tb(&p, r.left() + 33.0, cy, &elide(&title, 12.0, room), WH, 12.0);
    if l - e > 80.0 {
        bar(
            &p,
            (e + 24.0).max(r.left() + 184.0).min(l - 60.0),
            cy,
            1.0 - x.d.free as f32 / x.d.total.max(1) as f32,
            BAR,
            10,
            10.0,
        )
    }
    if re.clicked() {
        a.focus = d
    }
    if re.double_clicked() {
        a.solo = if a.solo == Some(d) { None } else { Some(d) }
    }
    if re.secondary_clicked() {
        a.focus = d;
        let k = (d, RKey::Real(ROOT));
        if a.trees[d as usize].is_some() {
            a.select(d, k)
        }
        a.menu = re.interact_pointer_pos().map(|q| menu::disk_menu(a, d, q))
    }
    if many && re.drag_started() {
        a.drag = Some(Drag::Pane { disk: d })
    }
    let _ = whole;
}
fn drag_pane(a: &mut App, ui: &Ui, v: &[(u8, Rect)]) {
    let Some(Drag::Pane { disk }) = a.drag else { return };
    let ctx = ui.ctx();
    if ctx.input(|i| i.key_pressed(K::Escape)) {
        a.drag = None;
        return;
    }
    let Some(q) = ctx.pointer_interact_pos() else { return };
    let p = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, egui::Id::unique("dragpane")));
    if let Some((_, r)) = v.iter().find(|x| x.0 == disk) {
        p.rect(*r, 0.0, BG.gamma_multiply(0.6), Stroke::new(1.0, DIM), StrokeKind::Inside);
    }
    let to = v.iter().find(|x| x.1.contains(q) && x.0 != disk).copied();
    if let Some((d, r)) = to {
        let s = layout::side(r, q);
        p.rect(layout::side_rect(r, s), 0.0, Color32::from_white_alpha(18), Stroke::new(2.0, WH), StrokeKind::Inside);
        let c = r4(q.x + 14.0, q.y + 50.0, 300.0, 44.0);
        boxed(&p, c, CARD, EDGE2);
        tb(
            &p,
            c.left() + 12.0,
            c.top() + 14.0,
            &format!(
                "{} {}",
                a.disks[disk as usize].letter(),
                ["na lewo od", "na prawo od", "nad", "pod", "zamiana miejsc z"][s as usize].to_string()
                    + " "
                    + &a.disks[d as usize].letter()
            ),
            WH,
            12.0,
        );
        t(&p, c.left() + 12.0, c.top() + 31.0, "Krawędź: obok   Środek: zamiana", DIM, 11.0);
        if ctx.input(|i| i.pointer.any_released()) {
            a.cmds.push(Cmd::SwapLay(disk, d, s))
        }
    }
    let g = r4(q.x - 40.0, q.y - 12.0, 280.0, 26.0);
    boxed(&p, g, HEAD, WH);
    ic(&p, Ic::Drive, g.left() + 18.0, g.center().y, WH, 1.0);
    tb(&p, g.left() + 33.0, g.center().y, &a.disks[disk as usize].title(), WH, 12.0);
    ctx.set_cursor_icon(CursorIcon::Grabbing);
    if ctx.input(|i| i.pointer.any_released()) {
        a.drag = None
    }
}

fn empty(a: &mut App, ui: &Ui, r: Rect, d: u8) {
    let p = ui.painter().with_clip_rect(r);
    let x = &a.disks[d as usize];
    let (l, y) = (r.left() + 34.0, r.top() + 46.0);
    if let Some(j) = &x.job {
        use std::sync::atomic::Ordering::Relaxed;
        if j.load {
            t(&p, l, y, "Wczytuję zapisany skan…", DIM, 13.0);
            return;
        }
        let mut top = j.p.top.lock().unwrap().clone();
        top.sort_by_key(|x| std::cmp::Reverse(x.1));
        let all = j.p.bytes.load(Relaxed).max(top.iter().map(|x| x.1).sum()).max(1);
        let (h, f, s, ind) = preset(a.s.dense);
        let c = cols(r.width(), false, a.s.cols.get(&x.d.root).copied().unwrap_or_default());
        head_row(&p, r, &c, None, "Folder");
        let mut y = r.top() + 21.0 + h / 2.0;
        let row = |y: f32, depth: f32, last: bool, i: Ic, name: &str, b: u64, n: u64| {
            let x = r.left() + 14.0 + ind * depth;
            if depth > 0.0 {
                fill(&p, r4(x - ind, y - h / 2.0, 1.0, if last { h / 2.0 } else { h }), GD);
                fill(&p, r4(x - ind, y, ind + 7.0, 1.0), GD)
            }
            ic(&p, i, x + 17.0, y, WH, 1.0);
            let q = b as f32 / all as f32;
            let end = c.bar.map_or(c.pct - 50.0, |b| b.0 - 10.0) + r.left();
            tm(&p, x + 29.0, y, name, WH, f, end - x - 29.0);
            if let Some((bx, n)) = c.bar {
                bar(&p, r.left() + bx, y, q, BAR, n, 10.0)
            }
            tr(&p, r.left() + c.pct, y, &pct(q), DIM, s);
            tr(&p, r.left() + c.size, y, &fmt_size(b), WH, f);
            if let Some(fx) = c.files {
                tr(&p, r.left() + fx, y, &fmt_num(n), DIM, s);
            }
        };
        row(y, 0.0, false, Ic::Drive, &x.letter(), all, j.p.files.load(Relaxed));
        let n = top.len().min(((r.height() - 70.0) / h).max(0.0) as usize);
        for (i, (name, b, k)) in top.iter().take(n).enumerate() {
            y += h;
            row(y, 1.0, i + 1 == n, Ic::Folder, name, *b, *k)
        }
        t(&p, l, y + h + 6.0, "Wyniki pojawiają się na bieżąco.", DIM, 12.0);
        return;
    }
    let mut y = y;
    match &x.err {
        Some(e) => {
            ic(&p, Ic::Warn, l + 6.0, y, HIT, 1.0);
            tb(&p, l + 22.0, y, "Skan się nie udał", WH, 13.0);
            y += 20.0;
            tm(&p, l + 22.0, y, e, DIM, 12.0, r.right() - l - 30.0);
        }
        None => {
            tb(&p, l, y, &format!("{} nie był jeszcze skanowany", x.title()), WH, 13.0);
            y += 20.0;
            t(&p, l, y, "Skan tylko czyta, niczego nie zmienia.", DIM, 12.0);
        }
    }
    let snap = x.snap;
    if button(ui, r4(l, y + 18.0, 120.0, 26.0), "Skanuj", Some(Ic::Scan), St::Primary) {
        a.cmds.push(Cmd::Scan(d, None))
    }
    if snap && button(ui, r4(l + 128.0, y + 18.0, 190.0, 26.0), "Wczytaj ostatni skan", Some(Ic::File), St::Plain) {
        a.cmds.push(Cmd::LoadSnap(d))
    }
}
fn head_row(p: &Painter, r: Rect, c: &Cols, sort: Option<(Sort, bool)>, first: &str) {
    fill(p, r4(r.left(), r.top(), r.width(), 21.0), THEAD);
    line(p, r.left(), r.top() + 20.0, r.width());
    let (x, cy) = (r.left(), r.top() + 10.0);
    let mark = |s: Sort| match sort {
        Some((q, asc)) if q == s => {
            if asc {
                " ▴"
            } else {
                " ▾"
            }
        }
        None if s == Sort::Size => " ▾",
        _ => "",
    };
    let end = c.bar.map_or(c.pct - 50.0, |b| b.0);
    tm(p, x + 12.0, cy, &format!("{first}{}", mark(Sort::Name)), DIM, 11.0, end - 20.0);
    if let Some((b, _)) = c.bar {
        t(p, x + b, cy, "Udział", DIM, 11.0);
    }
    tr(p, x + c.size, cy, &format!("Rozmiar{}", mark(Sort::Size)), DIM, 11.0);
    if let Some(f) = c.files {
        tr(p, x + f, cy, &format!("Pliki{}", mark(Sort::Files)), DIM, 11.0);
    }
    if let Some(f) = c.plan {
        t(p, x + f, cy, "Plan", DIM, 11.0);
    }
}

/// Wiersze drzewa. `after`: stan po planie (szkic w Strukturze). Widok `ST_L` jest tylko do czytania.
pub fn tree(a: &mut App, ui: &Ui, r: Rect, vid: u8, roots: &[Key], after: bool) {
    let ro = vid == ST_L;
    let d0 = roots.first().map_or(0, |k| k.0);
    if vid < ST_L && a.trees[d0 as usize].is_none() {
        empty(a, ui, r, d0);
        return;
    }
    if vid < ST_L && a.disks[d0 as usize].job.as_ref().is_some_and(|j| !j.load) {
        empty(a, ui, r, d0);
        return;
    }
    let ctx = ui.ctx().clone();
    let (h, f, s, ind) = preset(a.s.dense);
    // szerokości kolumn są osobne dla każdego dysku (i dla stron Struktury)
    let key = if vid < ST_L { a.disks[d0 as usize].d.root.clone() } else { format!("szkic {vid}") };
    let c = cols(r.width(), vid == ST_R, a.s.cols.get(&key).copied().unwrap_or_default());
    let mut v = std::mem::take(a.view(vid));
    let flat = a.qmode > 0 && a.hits.is_some() && vid < ST_L;
    // ---- wiersze ----
    if v.rev != a.rev {
        v.rev = a.rev;
        let cx = Cx { trees: &a.trees, ov: &a.ov, plan: &a.plan };
        v.rows = if flat {
            let hits = a.hits.as_ref().unwrap();
            let total = hits.size.max(1) as f32;
            hits.list
                .iter()
                .filter(|x| x.0 == vid && (a.qmode == 1 || v.sel.contains(&(x.0, RKey::Real(x.1)))))
                .map(|&(d, i)| {
                    let n = cx.tree(d).get(i);
                    Row {
                        key: (d, RKey::Real(i)),
                        depth: 0,
                        mask: 0,
                        last: true,
                        open: false,
                        exp: false,
                        more: 0,
                        frac: n.size as f32 / total,
                        size: n.size,
                        files: n.files as u64,
                    }
                })
                .collect()
        } else {
            flatten(
                &cx,
                roots,
                &Spec {
                    open: &v.open,
                    full: &v.full,
                    sort: v.sort,
                    asc: v.asc,
                    after,
                    now: vid == ST_L,
                    hits: a.hits.as_ref().filter(|_| vid < ST_L),
                },
            )
        };
        if flat {
            match v.sort {
                Sort::Size => {}
                Sort::Files => v.rows.sort_by_key(|r| std::cmp::Reverse(r.files)),
                Sort::Name => v.rows.sort_by_cached_key(|r| cx.path(r.key).to_lowercase()),
            }
            if v.asc {
                v.rows.reverse()
            }
        }
    }
    // ---- nagłówek kolumn ----
    let hr = r4(r.left(), r.top(), r.width(), 21.0);
    let first = if vid == ST_L {
        "TERAZ, tylko odczyt"
    } else if vid == ST_R {
        "SZKIC, przeciągaj i zmieniaj nazwy"
    } else if !a.plan.ops.is_empty() && a.ov.sum.get(vid as usize).is_some_and(|s| s.inn > 0) {
        "Cel: stan po planie"
    } else {
        "Folder"
    };
    head_row(&ui.painter().with_clip_rect(r), r, &c, Some((v.sort, v.asc)), first);
    let hre = ui.interact(hr, ui.scope_id().with(("hdr", vid)), Sense::click());
    if hre.clicked() {
        let x = hre.interact_pointer_pos().map_or(0.0, |p| p.x - r.left());
        let k = if x < c.bar.map_or(c.pct - 50.0, |b| b.0) {
            Sort::Name
        } else if c.files.is_some() && x > c.size + 4.0 && x < c.files.unwrap() + 6.0 {
            Sort::Files
        } else {
            Sort::Size
        };
        if v.sort == k {
            v.asc = !v.asc
        } else {
            v.sort = k;
            v.asc = k == Sort::Name && false
        }
        a.rev += 1;
        ctx.request_repaint();
    }
    // ---- szerokości kolumn: przeciągnij kreskę w nagłówku, dwuklik przywraca ----
    for (i, x) in dividers(&c) {
        let x = r.left() + x;
        if x > r.right() - 8.0 {
            continue;
        }
        let re =
            ui.interact(r4(x - 4.0, r.top(), 8.0, 21.0), ui.scope_id().with(("col", vid, i)), Sense::click_and_drag());
        let hot = re.hovered() || re.dragged();
        if hot {
            ctx.set_cursor_icon(CursorIcon::ResizeHorizontal)
        }
        let line = r4(x, r.top() + 3.0, 1.0, if re.dragged() { r.height() - 3.0 } else { 15.0 });
        ui.painter().with_clip_rect(r).rect_filled(line, 0.0, if hot { WH } else { EDGE });
        if re.double_clicked() {
            if let Some(w) = a.s.cols.get_mut(&key) {
                w[i] = 0.0
            }
        } else if re.dragged() {
            let now = widths(&c)[i].unwrap_or(0.0);
            let room = (r.width() - 40.0 - c.files.unwrap_or(c.size)).max(0.0);
            let new = (now + re.drag_delta().x).clamp(COL_MIN[i], (now + room).max(COL_MIN[i]));
            a.s.cols.entry(key.clone()).or_default()[i] =
                new - widths(&default_cols(r.width(), vid == ST_R))[i].unwrap_or(new);
        }
    }
    // ---- przewijanie ----
    let body = Rect::from_min_max(pos2(r.left(), r.top() + 21.0), r.max);
    let max = (v.rows.len() as f32 * h + 4.0 - body.height()).max(0.0);
    let ptr = ctx.pointer_hover_pos().filter(|p| {
        body.contains(*p)
            && ctx.layer_id_at(*p).is_none_or(|l| l.order == Order::Background || l.order == Order::Tooltip)
    });
    if ptr.is_some() && a.menu.is_none() {
        let dy = ctx.input(|i| i.smooth_scroll_delta().y);
        if dy != 0.0 {
            v.scroll -= dy;
        }
    }
    if std::mem::take(&mut v.reveal) {
        if let Some(i) = v.active.and_then(|k| v.rows.iter().position(|r| r.key == k && r.more == 0)) {
            let y = i as f32 * h;
            if y < v.scroll + h || y > v.scroll + body.height() - 2.0 * h {
                v.scroll = y - body.height() / 3.0
            }
        }
    }
    v.scroll = v.scroll.clamp(0.0, max);
    // ---- wejście myszy ----
    let re = ui.interact(body, ui.scope_id().with(("tree", vid)), Sense::click_and_drag());
    let sb = r4(r.right() - 9.0, body.top(), 9.0, body.height());
    if max > 0.0 {
        let k = body.height() / (max + body.height());
        let th = (body.height() * k).max(24.0);
        let bar = ui.interact(sb, ui.scope_id().with(("sb", vid)), Sense::click_and_drag());
        if let (true, Some(q)) = (bar.dragged() || bar.clicked(), bar.interact_pointer_pos()) {
            v.scroll = ((q.y - body.top() - th / 2.0) / (body.height() - th) * max).clamp(0.0, max)
        }
        let y = body.top() + (body.height() - th) * v.scroll / max;
        ui.painter().rect_filled(
            r4(r.right() - 6.0, y, 4.0, th),
            2.0,
            if bar.hovered() || bar.dragged() { DIM } else { EDGE },
        );
    }
    let at = |y: f32| -> Option<usize> {
        let i = ((y - body.top() + v.scroll) / h).floor();
        (i >= 0.0 && (i as usize) < v.rows.len()).then_some(i as usize)
    };
    let hov = ptr.filter(|p| p.x < sb.left()).and_then(|p| at(p.y));
    let exp_x = |row: &Row| r.left() + 14.0 + ind * row.depth as f32;
    let hits_on = a.hits.is_some() && vid < ST_L;
    let mods = ctx.input(|i| i.modifiers);
    let hitp = re.interact_pointer_pos();
    if let (Some(q), true) = (hitp, re.clicked() || re.double_clicked() || re.secondary_clicked() || re.drag_started())
    {
        a.focus = vid;
        if a.edit.is_some() {
            a.finish_edit(true)
        }
        // przy przeciąganiu liczy się miejsce wciśnięcia
        let q = if re.drag_started() { ctx.input(|i| i.pointer.press_origin()).unwrap_or(q) } else { q };
        match at(q.y).map(|i| (i, v.rows[i].clone())) {
            Some((i, row)) => {
                let k = row.key;
                let ex = exp_x(&row);
                let on_exp = row.exp && (q.x - ex).abs() < 9.0;
                let cb = hits_on
                    && is_hit(a, k)
                    && c.plan.is_some_and(|p| q.x > r.left() + p - 6.0 && q.x < r.left() + p + 150.0);
                if row.more > 0 {
                    if re.clicked() {
                        v.full.insert(k);
                        a.rev += 1
                    }
                } else if on_exp && re.clicked() {
                    toggle(a, &mut v, k);
                    a.rev += 1
                } else if cb && re.clicked() {
                    if a.prot(k).is_none() {
                        if !v.sel.remove(&k) {
                            v.sel.insert(k);
                        }
                        if a.qmode == 2 {
                            a.rev += 1
                        }
                    }
                } else if re.secondary_clicked() {
                    if !v.sel.contains(&k) {
                        v.sel.clear();
                        v.sel.insert(k);
                    }
                    v.active = Some(k);
                    v.anchor = Some(k);
                    if !ro {
                        *a.view(vid) = std::mem::take(&mut v);
                        a.menu = Some(menu::row_menu(a, k, q, false));
                        v = std::mem::take(a.view(vid))
                    }
                } else if re.drag_started() && !ro {
                    if !v.sel.contains(&k) {
                        v.sel.clear();
                        v.sel.insert(k);
                        v.active = Some(k)
                    }
                    let keys = v.sel.iter().copied().filter(|k| k.1 != RKey::Real(ROOT)).collect();
                    a.drag = Some(Drag::Rows { keys, at: q, live: false })
                } else if re.double_clicked() && !on_exp {
                    if row.exp {
                        toggle(a, &mut v, k);
                        a.rev += 1
                    } else {
                        v.sel.clear();
                        v.sel.insert(k);
                        a.cmds.push(Cmd::Open)
                    }
                } else if re.clicked() {
                    if mods.shift {
                        let from =
                            v.anchor.and_then(|x| v.rows.iter().position(|r| r.key == x && r.more == 0)).unwrap_or(i);
                        if !mods.command {
                            v.sel.clear()
                        }
                        let (x, y) = (from.min(i), from.max(i));
                        v.sel.extend(v.rows[x..=y].iter().filter(|r| r.more == 0).map(|r| r.key));
                        v.active = Some(k)
                    } else if mods.command {
                        if !v.sel.remove(&k) {
                            v.sel.insert(k);
                        }
                        v.active = Some(k);
                        v.anchor = Some(k)
                    } else {
                        v.sel.clear();
                        v.sel.insert(k);
                        v.active = Some(k);
                        v.anchor = Some(k)
                    }
                }
            }
            None => {
                if re.clicked() {
                    v.sel.clear()
                }
            }
        }
        ctx.request_repaint();
    }
    // ---- rysowanie ----
    let p = ui.painter().with_clip_rect(body);
    v.pos.clear();
    v.rect = Rect2(r);
    let from = (v.scroll / h).floor() as usize;
    let n = (body.height() / h) as usize + 2;
    let guide = if a.s.soft { EDGE } else { GD };
    let (mut hover, mut drop) = (None, None);
    let dragging = matches!(a.drag, Some(Drag::Rows { live: true, .. }));
    let mut edit_at = None;
    for (i, row) in v.rows.iter().enumerate().skip(from).take(n) {
        let y = (body.top() + i as f32 * h - v.scroll).round();
        let rr = r4(r.left(), y, r.width(), h);
        let cy = y + h / 2.0;
        let k = row.key;
        let more = row.more > 0;
        if !more {
            v.pos.insert(k, cy);
        }
        let sel = !more && v.sel.contains(&k);
        let act = !more && v.active == Some(k);
        if sel || act && v.sel.is_empty() {
            fill(&p, rr, SELB)
        } else if hov == Some(i) && a.menu.is_none() {
            fill(&p, rr, HOV)
        }
        if act && a.focus == vid {
            fill(&p, r4(r.left(), y, 2.0, h), WH)
        }
        if hov == Some(i) && !more {
            hover = Some(k);
            if dragging {
                drop = Some((k, rr))
            }
        }
        let cx = a.cx();
        let x = exp_x(row);
        // linie
        if !flat {
            for l in 1..row.depth.min(126) {
                if row.mask >> l & 1 == 1 {
                    fill(&p, r4(r.left() + 14.0 + ind * (l - 1) as f32, y, 1.0, h), guide)
                }
            }
            if row.depth > 0 {
                let px = x - ind;
                fill(&p, r4(px, y, 1.0, if row.last { (h / 2.0).round() } else { h }), guide);
                let to = if more {
                    x + 8.0
                } else if row.exp {
                    x - 5.0
                } else {
                    x + 9.0
                };
                fill(&p, r4(px, cy.floor(), to - px, 1.0), guide);
            }
            if row.open && row.exp {
                fill(&p, r4(x, cy + 5.0, 1.0, h / 2.0 - 5.0 + 0.5), guide)
            }
            if row.exp {
                if a.s.tri {
                    ic(&p, if row.open { Ic::TriD } else { Ic::TriR }, x + 0.5, cy, TX, 1.0)
                } else {
                    fill(&p, r4(x - 5.0, cy - 5.0, 11.0, 11.0), BG);
                    ic(&p, if row.open { Ic::Minus9 } else { Ic::Plus9 }, x + 0.5, cy, if ro { DIM } else { TX }, 1.0)
                }
            }
        }
        // stan w planie
        let real = cx.real(k);
        let op = real
            .filter(|_| !matches!(k.1, RKey::Virt(_) | RKey::Ghost(..)))
            .and_then(|(d, i)| a.ov.op_of(cx.tree(d), d, i))
            .map(|(o, n)| (&a.plan.ops[o], o, n));
        let virt = if let RKey::Virt(x) = k.1 { a.ov.virt.get(&x) } else { None };
        let part = real.and_then(|r| a.ov.part.get(&r)).copied().unwrap_or_default();
        let dim = hits_on
            && !flat
            && !is_hit(a, k)
            && !real.is_some_and(|r| a.hits.as_ref().unwrap().up.contains(&r))
            && !under_hit(a, k);
        let hit = hits_on && is_hit(a, k);
        let prot = if hit { a.hits.as_ref().unwrap().prot.get(&real.unwrap()) } else { None };
        let dead = matches!(op, Some((o, ..)) if o.kind == Kind::Delete);
        let col = if more || dim {
            None
        } else if hit {
            Some(if prot.is_some() { DIM } else { HIT })
        } else if let Some((o, i, n)) = op {
            match o.kind {
                Kind::Move => Some(disk_color(a, a.ov.dst.get(&i).copied())),
                Kind::Copy => None,
                Kind::Delete => Some(RM),
                Kind::Rename if Some(n) == real.map(|r| r.1) => Some(RN),
                _ => None,
            }
        } else if let Some(x) = virt {
            if x.src.is_some() {
                Some(disk_color(a, Some(k.0)))
            } else {
                Some(AD)
            }
        } else if matches!(k.1, RKey::Ghost(..)) {
            Some(disk_color(a, Some(k.0)))
        } else {
            None
        };
        let (name, sizec, barc) = if more {
            (DIM, DIM, BAR)
        } else if dim {
            (GREY, GREY, Color32::from_gray(0x55))
        } else if ro {
            (col.unwrap_or(DIM), DIM, GREY)
        } else {
            (col.unwrap_or(WH), col.unwrap_or(WH), col.filter(|_| !hit).unwrap_or(BAR))
        };
        // nazwa
        let nx = if flat { r.left() + 45.0 } else { x + 29.0 };
        let end = r.left() + c.bar.map_or(c.pct - w("100,0%", s) - 6.0, |b| b.0 - 10.0);
        if more {
            tm(&p, x + 10.0, cy, &format!("pozostałe mniejsze ({})", fmt_num(row.more as u64)), DIM, f, end - x);
        } else {
            let root = row.depth == 0 && !flat && matches!(k.1, RKey::Real(_));
            let (dir, nm) = (
                cx.is_dir(k),
                if flat {
                    short(&cx.path(k))
                } else {
                    match op {
                        Some((o, _, n)) if after && o.kind == Kind::Rename && Some(n) == real.map(|r| r.1) => {
                            o.dst.rsplit('\\').next().unwrap_or("").to_string()
                        }
                        _ => cx.name(k),
                    }
                },
            );
            let i = if root {
                if nm.len() > 2 {
                    Ic::Folder
                } else {
                    Ic::Drive
                }
            } else if dir {
                if row.open {
                    Ic::Open
                } else {
                    Ic::Folder
                }
            } else {
                cat_icon(px_tools::category(&nm))
            };
            ic(&p, i, nx - 12.0, cy, name, 1.0);
            let editing = a.edit.as_ref().is_some_and(|e| e.key == k && e.view == vid);
            if editing {
                edit_at = Some(r4(nx - 3.0, y, (end - nx).clamp(120.0, 340.0), h))
            } else {
                let shown = if (flat || root) && w(&nm, f) > end - nx {
                    tail(&nm, ((end - nx) / (f * CW)) as usize)
                } else {
                    elide(&nm, f, end - nx).into_owned()
                };
                let e = if root { tb(&p, nx, cy, &shown, name, f) } else { t(&p, nx, cy, &shown, name, f) };
                if dead && !ro || dead {
                    fill(&p, r4(nx, cy.round(), e - nx, 1.0), RM)
                }
                if let Some(r) = real.filter(|_| !root) {
                    let n = cx.tree(r.0).get(r.1);
                    if n.flags & px_core::LINK != 0 && e + 60.0 < end {
                        t(&p, e + 8.0, cy, "skrót", DIM, 11.0);
                    } else if n.flags & px_core::DENIED != 0 && e + 90.0 < end {
                        t(&p, e + 8.0, cy, "brak dostępu", DIM, 11.0);
                    }
                }
            }
        }
        // liczby
        if let Some((b, n)) = c.bar {
            bar(&p, r.left() + b, cy, row.frac, barc, n, 10.0)
        }
        tr(&p, r.left() + c.pct, cy, &pct(row.frac), if dim { Color32::from_gray(0x55) } else { DIM }, s);
        tr(&p, r.left() + c.size, cy, &fmt_size(row.size), sizec, f);
        if let Some(x) = c.files {
            if row.files > 0 {
                tr(&p, r.left() + x, cy, &fmt_num(row.files), if dim { Color32::from_gray(0x55) } else { DIM }, s);
            }
        }
        // plan
        if more || dim {
            continue;
        }
        if let Some(px) = c.plan {
            let x = r.left() + px;
            let room = r.right() - 14.0 - x;
            if hit {
                if let Some(w) = prot {
                    ic(&p, Ic::Lock, x + 5.0, cy, DIM, 1.0);
                    tm(&p, x + 18.0, cy, &format!("chroniony: {w}"), DIM, s, room - 18.0);
                } else {
                    check(&p, x, cy, sel);
                    t(&p, x + 18.0, cy, if sel { "zaznaczony" } else { "można usunąć" }, if sel { WH } else { DIM }, s);
                }
            } else if let Some((o, i, n)) = op {
                let del = part.rm;
                match o.kind {
                    Kind::Delete => {
                        t(&p, x, cy, "× usuń", RM, s);
                    }
                    Kind::Rename if Some(n) == real.map(|r| r.1) => {
                        tm(&p, x, cy, &format!("nazwa → {}", o.dst.rsplit('\\').next().unwrap_or("")), RN, s, room);
                    }
                    Kind::Rename => {}
                    _ => {
                        let dst = cx.planned(real.unwrap().0, real.unwrap().1).unwrap_or_default();
                        let cl = disk_color(a, a.ov.dst.get(&i).copied());
                        let tx = if del > 0 { format!("usuń {}", fmt_size(del)) } else { String::new() };
                        let m = room - if del > 0 { w(&tx, s) + 14.0 } else { 0.0 };
                        let a = if o.kind == Kind::Copy { "kopia →" } else { "→" };
                        let e = t(
                            &p,
                            x,
                            cy,
                            &format!(
                                "{a} {}",
                                tail(&dst, ((m / (s * CW)) as usize).saturating_sub(a.chars().count() + 1))
                            ),
                            cl,
                            s,
                        );
                        if del > 0 {
                            t(&p, e + 14.0, cy, &tx, RM, s);
                        }
                    }
                }
            } else if let Some(q) = virt {
                match q.src {
                    Some((d, i)) => {
                        let o = cx.tree(d).path(i);
                        tm(
                            &p,
                            x,
                            cy,
                            &format!("← {}", tail(&o, ((room / (s * CW)) as usize).saturating_sub(2))),
                            disk_color(a, Some(k.0)),
                            s,
                            room,
                        );
                    }
                    None => {
                        t(&p, x, cy, "+ nowy folder", AD, s);
                    }
                }
            } else if !matches!(k.1, RKey::Ghost(..)) {
                if after && row.size == 0 && part.mv > 0 {
                    t(&p, x, cy, "pusty po przeniesieniu", DIM, s);
                } else if !after && !ro {
                    plan_sum(&p, x, cy, part, s, room)
                }
            }
        } else {
            // wąski panel: sam znak
            let gx = r.left() + c.size + 16.0;
            if hit {
                if prot.is_some() {
                    ic(&p, Ic::Lock, gx, cy, DIM, 1.0)
                } else {
                    check(&p, gx - 6.0, cy, sel)
                }
            } else if let Some((o, i, _)) = op.filter(|_| !ro) {
                match o.kind {
                    Kind::Delete => ic(&p, Ic::Cross, gx, cy, RM, 1.0),
                    Kind::Rename => ic(&p, Ic::Edit, gx, cy, RN, 1.0),
                    _ => {
                        let dd = a.ov.dst.get(&i).copied();
                        let l = dd.map(|d| a.disks[d as usize].letter()).filter(|l| l.ends_with(':'));
                        t(
                            &p,
                            gx - 8.0,
                            cy,
                            &format!("→{}", l.map_or(String::new(), |l| l[..1].to_string())),
                            disk_color(a, dd),
                            s,
                        );
                    }
                }
            } else if let Some(q) = virt {
                match q.src {
                    Some((d, _)) => {
                        let l = a.disks[d as usize].letter();
                        t(
                            &p,
                            gx - 8.0,
                            cy,
                            &format!("←{}", if l.ends_with(':') { &l[..1] } else { "" }),
                            disk_color(a, Some(k.0)),
                            s,
                        );
                    }
                    None => ic(&p, Ic::Plus, gx, cy, AD, 1.0),
                }
            }
        }
    }
    if v.rows.is_empty() && flat {
        t(
            &p,
            r.left() + 34.0,
            body.top() + 24.0,
            if a.qmode == 2 { "Nic nie zaznaczono." } else { "Brak trafień na tym dysku." },
            DIM,
            12.0,
        );
    }
    let alive = ptr.is_some();
    a.views.insert(vid, v);
    if alive {
        a.hover = hover
    }
    // ---- upuszczanie ----
    if let (Some((k, rr)), false) = (drop, ro) {
        drag_over(a, ui, k, rr)
    }
    if let Some(q) = edit_at {
        edit(a, ui, q, f)
    }
}
/// Zwinięcie odznacza to, co przestaje być widoczne.
fn toggle(a: &App, v: &mut View, k: Key) {
    if !v.open.remove(&k) {
        v.open.insert(k);
        return;
    }
    let cx = a.cx();
    v.sel.retain(|&s| {
        let mut p = cx.parent(s);
        while let Some(x) = p {
            if x == k {
                return false;
            }
            p = cx.parent(x)
        }
        true
    });
}
fn is_hit(a: &App, k: Key) -> bool {
    if let (Some(h), RKey::Real(i)) = (&a.hits, k.1) {
        h.ids.contains(&(k.0, i))
    } else {
        false
    }
}
fn under_hit(a: &App, k: Key) -> bool {
    let cx = a.cx();
    let mut p = cx.parent(k);
    while let Some(x) = p {
        if is_hit(a, x) {
            return true;
        }
        p = cx.parent(x)
    }
    false
}
pub fn plan_sum(p: &Painter, x: f32, cy: f32, s: Part, size: f32, room: f32) {
    let mut v = vec![];
    if s.mv > 0 {
        v.push(format!("przenieś {}", fmt_size(s.mv)))
    }
    if s.rm > 0 {
        v.push(format!("usuń {}", fmt_size(s.rm)))
    }
    if !v.is_empty() {
        tm(p, x, cy, &v.join("  "), DIM, size, room);
    }
}
fn edit(a: &mut App, ui: &Ui, r: Rect, f: f32) {
    let Some(e) = &mut a.edit else { return };
    let mut ok = None;
    egui::Area::new(egui::Id::unique("edit")).order(Order::Middle).fixed_pos(r.min).constrain(false).show(
        ui.ctx(),
        |ui| {
            boxed(ui.painter(), r, BG, RN);
            let w = ui.put(
                r.shrink2(vec2(4.0, 1.0)),
                TextEdit::singleline(&mut e.text)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::ZERO)
                    .font(egui::FontId::monospace(f))
                    .text_color(WH)
                    .desired_width(r.width() - 8.0)
                    .align(egui::Align2::LEFT_CENTER),
            );
            if std::mem::take(&mut e.fresh) {
                w.request_focus();
                let mut s = egui::text_edit::TextEditState::load(ui.ctx(), w.id).unwrap_or_default();
                s.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(e.text.chars().count()),
                )));
                s.store(ui.ctx(), w.id)
            } else if ui.input(|i| i.key_pressed(K::Escape)) {
                ok = Some(false)
            } else if w.lost_focus() {
                ok = Some(true)
            }
        },
    );
    if let Some(o) = ok {
        a.finish_edit(o)
    }
}

// ---------- karty i połączenia ----------
pub struct Line(pub &'static str, pub String, pub Color32);
pub fn card(ctx: &egui::Context, at: Pos2, title: &str, right: &str, lines: &[Line], edge: Color32, below: f32) {
    let p = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, egui::Id::unique("karta")));
    let w0 =
        lines.iter().map(|l| w(&l.1, 12.0)).fold(w(title, 12.0) + w(right, 12.0) + 20.0 - 58.0, f32::max) + 58.0 + 26.0;
    let win = ctx.content_rect();
    let s = vec2(w0.clamp(300.0, win.width() - 20.0), 34.0 + lines.len() as f32 * 18.0 + 6.0);
    let mut q = at;
    if q.y + s.y > win.bottom() - 26.0 {
        q.y = at.y - s.y - below
    }
    q.x = q.x.min(win.right() - s.x - 6.0).max(4.0);
    let r = Rect::from_min_size(q.round(), s);
    p.rect(r, 2.0, Color32::from_rgb(0x1A, 0x1A, 0x1A), Stroke::new(1.0, edge), StrokeKind::Inside);
    fill(&p, r4(r.left(), r.top(), 3.0, s.y), edge);
    tb(&p, r.left() + 14.0, r.top() + 17.0, title, WH, 12.0);
    trb(&p, r.right() - 12.0, r.top() + 17.0, right, WH, 12.0);
    for (i, l) in lines.iter().enumerate() {
        let y = r.top() + 40.0 + i as f32 * 18.0;
        t(&p, r.left() + 14.0, y, l.0, DIM, 12.0);
        tm(&p, r.left() + 70.0, y, &l.1, l.2, 12.0, s.x - 82.0);
    }
}
/// Skąd i dokąd: wiersze źródła i celu dla wskazanego miejsca.
fn pair(a: &App, k: Key) -> Option<(Vec<Key>, Vec<Key>)> {
    let cx = a.cx();
    match k.1 {
        RKey::Virt(h) => {
            let v = a.ov.virt.get(&h)?;
            let src = match v.src {
                Some((d, i)) => vec![(d, RKey::Real(i))],
                None => {
                    a.ov.place
                        .iter()
                        .filter(|(_, q)| px_core::inside(&a.ov.virt[q].path, &v.path))
                        .map(|(s, _)| (s.0, RKey::Real(s.1)))
                        .collect()
                }
            };
            Some((src, vec![k]))
        }
        RKey::Ghost(d, i) => Some((vec![(d, RKey::Real(i))], vec![k])),
        RKey::Real(i) => {
            let (_, n) = a.ov.op_of(cx.tree(k.0), k.0, i)?;
            let h = a.ov.place.get(&(k.0, n))?;
            Some((vec![(k.0, RKey::Real(n))], vec![(a.ov.virt[h].disk, RKey::Virt(*h))]))
        }
    }
}
fn link(a: &mut App, ui: &Ui) {
    if a.menu.is_some() || a.drag.is_some() || a.map_full {
        return;
    }
    let Some(k) = a.hover else { return };
    let Some((src, dst)) = pair(a, k) else { return };
    let ctx = ui.ctx();
    let cx = a.cx();
    let shown = a.shown();
    // wiersz schowany w zwiniętym folderze: pokazujemy najbliższy widoczny
    let find = |k: Key| -> Option<(Rect, f32)> {
        if !shown.contains(&k.0) {
            return None;
        }
        let v = a.views.get(&k.0)?;
        let mut q = Some(k);
        while let Some(x) = q {
            if let Some(y) = v.pos.get(&x) {
                return Some((v.rect.0, *y));
            }
            q = cx.parent(x)
        }
        None
    };
    let color = disk_color(a, dst.first().map(|d| d.0));
    let p = ctx.layer_painter(egui::LayerId::new(Order::Middle, egui::Id::unique("link")));
    let h = preset(a.s.dense).0;
    let s: Vec<_> = src.iter().take(60).filter_map(|&k| find(k)).collect();
    let e: Vec<_> = dst.iter().filter_map(|&k| find(k)).collect();
    for (r, y) in s.iter().chain(&e) {
        if r.top() + 21.0 < *y {
            p.rect_stroke(
                r4(r.left() + 1.0, y - h / 2.0, r.width() - 3.0, h),
                0.0,
                Stroke::new(1.0, WH.gamma_multiply(0.85)),
                StrokeKind::Inside,
            );
        }
    }
    if let Some((er, ey)) = e.first() {
        for (sr, sy) in &s {
            if sr == er {
                continue;
            }
            let right = sr.center().x < er.center().x;
            let (x1, x2) = if right { (sr.right() - 1.0, er.left()) } else { (sr.left(), er.right() - 1.0) };
            let mid = if (x1 - x2).abs() < 8.0 {
                (x1 + x2) / 2.0
            } else if right {
                x1 + 2.0
            } else {
                x1 - 2.0
            };
            for (u, v) in
                [(pos2(x1, *sy), pos2(mid, *sy)), (pos2(mid, *sy), pos2(mid, *ey)), (pos2(mid, *ey), pos2(x2, *ey))]
            {
                p.line_segment([u, v], Stroke::new(2.0, color));
            }
        }
    }
    // karta
    let (size, files) = cx.size(dst[0], false);
    let mut l = vec![];
    let to = cx.path(dst[0]);
    let new = matches!(dst[0].1, RKey::Virt(h) if a.ov.virt[&h].src.is_none());
    let from = || -> Vec<Line> {
        let mut v = vec![];
        if src.len() == 1 {
            v.push(Line("skąd", cx.path(src[0]), TX))
        } else {
            v.push(Line(
                "skąd",
                format!("{} {}", src.len(), plural(src.len() as u64, "element", "elementy", "elementów")),
                TX,
            ));
            for k in src.iter().take(6) {
                v.push(Line("", format!("{}  {}", tail(&cx.path(*k), 60), fmt_size(cx.size(*k, true).0)), TX))
            }
            if src.len() > 6 {
                v.push(Line("", format!("i {} więcej", src.len() - 6), DIM))
            }
        }
        v
    };
    let there = Line("dokąd", format!("{to}{}", if new { "  (nowy folder)" } else { "" }), color);
    if k == dst[0] {
        l.push(there);
        l.extend(from())
    } else {
        l.extend(from());
        l.push(there)
    }
    if let RKey::Real(i) = src.first().map_or(RKey::Virt(0), |k| k.1) {
        if src.len() == 1 {
            if let Some(p) = a.ov.part.get(&(src[0].0, i)).filter(|p| p.rm > 0) {
                l.push(Line("usuń", format!("{} w środku nie jedzie dalej", fmt_size(p.rm)), RM))
            }
        }
    }
    let dd = dst[0].0 as usize;
    let free = a.disks[dd].d.free;
    let (aft, _) = a.ov.free_after(dd, free);
    l.push(Line(
        "wolne",
        format!("{} → {} na {} po całym planie", fmt_size(free), fmt_size(aft), a.disks[dd].letter()),
        TX,
    ));
    if files > 0 {
        l.push(Line("pliki", fmt_num(files), DIM))
    }
    if let Some(q) = ctx.pointer_hover_pos() {
        card(ctx, q + vec2(18.0, 14.0), &cx.name(dst[0]), &fmt_size(size), &l, color, 34.0)
    }
}
fn drag_over(a: &mut App, ui: &Ui, k: Key, rr: Rect) {
    let Some(Drag::Rows { keys, .. }) = &a.drag else { return };
    let keys = keys.clone();
    let ctx = ui.ctx();
    let cx = a.cx();
    let to = if cx.is_dir(k) { k } else { cx.parent(k).unwrap_or(k) };
    let dir = cx.path(to).trim_end_matches('\\').to_string();
    let bad = keys.iter().any(|&x| px_core::inside(&dir, &cx.path(x)));
    let d = to.0 as usize;
    let sizes: u64 = keys.iter().map(|&x| cx.size(x, true).0).sum();
    let col = if bad {
        RM
    } else {
        let i = a.ov.targets.iter().position(|&t| t as usize == d).unwrap_or(a.ov.targets.len());
        DISKS[i % DISKS.len()]
    };
    let p = ctx.layer_painter(egui::LayerId::new(Order::Middle, egui::Id::unique("drop")));
    p.rect_stroke(rr.shrink(0.5), 0.0, Stroke::new(1.0, col), StrokeKind::Inside);
    let one = keys.len() == 1;
    let title = if one {
        cx.name(keys[0])
    } else {
        format!("{} {}", keys.len(), plural(keys.len() as u64, "element", "elementy", "elementów"))
    };
    let mut l = vec![];
    if one {
        let k = keys[0];
        match (k.1, cx.real(k)) {
            (RKey::Virt(_), Some((d, i))) => {
                l.push(Line("skąd", cx.tree(d).path(i), TX));
                l.push(Line("było", cx.path(k), DIM))
            }
            (_, Some((d, i))) => {
                l.push(Line("skąd", cx.tree(d).path(i), TX));
                if let Some(o) = cx.planned(d, i) {
                    l.push(Line("było", o, DIM))
                }
            }
            _ => {}
        }
    }
    if bad {
        l.push(Line("dokąd", "folder nie może trafić do samego siebie".into(), RM))
    } else {
        l.push(Line("dokąd", if one { format!("{dir}\\{title}") } else { format!("{dir}\\") }, col));
        let (now, _) = a.ov.free_after(d, a.disks[d].d.free);
        // to, co już miało trafić na ten dysk, nie zajmie miejsca drugi raz
        let here: u64 = keys.iter().filter(|x| x.0 as usize == d).map(|&x| cx.size(x, true).0).sum();
        let need = sizes - here.min(sizes);
        l.push(if need <= now {
            Line("miejsce", format!("zmieści się, zostanie {}", fmt_size(now - need)), AD)
        } else {
            Line("miejsce", format!("brakuje {}", fmt_size(need - now)), RM)
        });
    }
    if let Some(q) = ctx.pointer_hover_pos() {
        card(ctx, q + vec2(18.0, 14.0), &title, &fmt_size(sizes), &l, col, 34.0)
    }
    ctx.set_cursor_icon(if bad { CursorIcon::NoDrop } else { CursorIcon::Grabbing });
    if ctx.input(|i| i.pointer.any_released()) {
        if !bad {
            a.cmds.push(Cmd::DragTo(keys, to))
        }
        a.drag = None
    }
}
/// Wołane raz na klatkę po panelach: start i koniec przeciągania wierszy.
pub fn drag_end(a: &mut App, ctx: &egui::Context) {
    let (pos, rel, esc) = ctx.input(|i| (i.pointer.interact_pos(), i.pointer.any_released(), i.key_pressed(K::Escape)));
    if let Some(Drag::Rows { at, live, keys, .. }) = &mut a.drag {
        if let Some(p) = pos {
            if (p - *at).length() > 6.0 {
                *live = true
            }
        }
        if rel || esc || keys.is_empty() {
            a.drag = None
        }
    }
}

/// Skróty klawiszowe. Pole tekstowe ma pierwszeństwo.
pub fn keys(a: &mut App, ctx: &egui::Context) {
    let typing = ctx.text_edit_focused();
    let m = |c, s, al| Modifiers { command: c, ctrl: c, shift: s, alt: al, ..Default::default() };
    let hit = |md: Modifiers, k: K| ctx.input_mut(|i| i.consume_key(md, k));
    if hit(m(true, false, false), K::F) {
        a.qfocus = true;
        if a.page != Page::Types {
            a.page = Page::Tree
        }
    }
    if a.edit.is_some() && !typing && hit(Modifiers::NONE, K::Escape) {
        a.edit = None
    }
    if a.edit.is_some() || a.menu.is_some() {
        return;
    }
    for (md, k, c) in [
        (m(true, false, false), K::O, Cmd::PickDialog(Pick::Scan)),
        (m(true, false, false), K::P, Cmd::Page(Page::Review)),
        (m(true, false, false), K::B, Cmd::Page(Page::Bench)),
        (m(true, false, false), K::H, Cmd::Page(Page::History)),
        (m(false, false, false), K::F5, Cmd::ScanShown(None)),
        (m(false, false, false), K::F11, Cmd::MapFull),
        (m(true, false, false), K::Num1, Cmd::Page(Page::Tree)),
        (m(true, false, false), K::Num2, Cmd::Columns),
        (m(true, false, false), K::Num3, Cmd::Page(Page::Struct)),
        (m(true, false, false), K::Num4, Cmd::Page(Page::Types)),
    ] {
        if hit(md, k) {
            a.cmds.push(c)
        }
    }
    if hit(Modifiers::NONE, K::Escape) {
        if a.drag.is_some() {
            a.drag = None
        } else if !a.query.is_empty() {
            a.end_search();
            ctx.memory_mut(|m| {
                if let Some(f) = m.focused() {
                    m.surrender_focus(f)
                }
            })
        } else if a.page != Page::Tree && a.page != Page::Start {
            if a.bench.is_some() {
                a.cmds.push(Cmd::BenchStop)
            } else if a.page != Page::Exec {
                a.cmds.push(Cmd::Back)
            }
        } else if a.map_full {
            a.map_full = false
        } else if a.views.get(&a.focus).is_some_and(|v| v.sel.len() > 1) {
            a.cmds.push(Cmd::ClearSel)
        } else if let Some(d) = a.shown().into_iter().find(|&d| a.disks[d as usize].job.is_some()) {
            a.cmds.push(Cmd::StopScan(d))
        }
        return;
    }
    if typing {
        return;
    }
    if hit(m(true, false, false), K::Z) {
        a.cmds.push(Cmd::Undo)
    }
    if !matches!(a.page, Page::Tree | Page::Struct) {
        return;
    }
    for (md, k, c) in [
        (m(true, false, false), K::E, Cmd::Explorer),
        (m(true, false, false), K::T, Cmd::Terminal),
        (m(true, true, false), K::C, Cmd::CopyPath),
        (m(false, false, true), K::Enter, Cmd::Props),
    ] {
        if hit(md, k) {
            a.cmds.push(c)
        }
    }
    // panel TERAZ w Strukturze jest tylko do oglądania
    if a.focus != ST_L {
        for (md, k, c) in [
            (m(false, false, false), K::F6, Cmd::PickDialog(Pick::Move)),
            (m(false, false, false), K::F2, Cmd::Rename),
            (m(true, false, false), K::N, Cmd::NewDir(None)),
            (m(true, false, false), K::W, Cmd::Toggle(a.cur())),
            (m(false, false, false), K::P, Cmd::PlanDel),
        ] {
            if hit(md, k) {
                a.cmds.push(c)
            }
        }
    }
    // ctrl+c dociera jako zdarzenie kopiowania
    if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) && !a.targets().is_empty() {
        a.cmds.push(Cmd::CopyPath)
    }
    if hit(Modifiers::NONE, K::M) {
        let t = a.active_real();
        if a.s.map_open || t.is_none() {
            a.cmds.push(Cmd::Map)
        } else if let Some((d, i)) = t {
            a.cmds.push(Cmd::MapZoom(d, i))
        }
    }
    let f = a.focus;
    // Windows zamienia Shift+Del na zdarzenie "wytnij"
    let del = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::SHIFT, K::Delete)
                || i.modifiers.shift && i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
            i.consume_key(Modifiers::NONE, K::Delete),
        )
    });
    if f != ST_L {
        if del.0
            && a.chosen()
            && !a.deleting
            && !a.targets().is_empty()
            && a.targets().iter().all(|k| matches!(k.1, RKey::Real(_)) && k.1 != RKey::Real(ROOT))
        {
            let k = a.targets()[0];
            let v = &a.views[&f];
            let at = pos2(v.rect.0.left() + 180.0, v.pos.get(&k).copied().unwrap_or(200.0));
            let mut x = menu::row_menu(a, k, at, false);
            x.items.retain(|i| matches!(i, menu::Item::Act(a) if a.danger));
            x.confirm = true;
            a.menu = Some(x)
        }
        if del.1 && !a.deleting {
            a.cmds.push(if a.s.del_key == 1 || f == ST_R { Cmd::PlanDel } else { Cmd::Recycle })
        }
    }
    if a.map_full {
        if hit(Modifiers::NONE, K::Backspace) {
            a.cmds.push(Cmd::MapUp)
        }
        return;
    }
    if !a.views.contains_key(&f) {
        return;
    }
    let (h, ..) = preset(a.s.dense);
    let mut v = std::mem::take(a.view(f));
    let at = v.active.and_then(|k| v.rows.iter().position(|r| r.key == k && r.more == 0));
    let page = (v.rect.0.height().max(0.0) / h) as isize - 3;
    let shift = ctx.input(|i| i.modifiers.shift);
    let mv = ctx.input_mut(|i| {
        let mut k = |x: K| i.consume_key(Modifiers::NONE, x) || i.consume_key(Modifiers::SHIFT, x);
        if k(K::ArrowDown) {
            1
        } else if k(K::ArrowUp) {
            -1
        } else if k(K::PageDown) {
            page
        } else if k(K::PageUp) {
            -page
        } else if k(K::Home) {
            isize::MIN / 2
        } else if k(K::End) {
            isize::MAX / 2
        } else {
            0
        }
    });
    if mv != 0 && !v.rows.is_empty() {
        let mut to = at.map_or(0, |i| (i as isize).saturating_add(mv).clamp(0, v.rows.len() as isize - 1) as usize);
        while v.rows[to].more > 0 {
            if mv > 0 && to + 1 < v.rows.len() {
                to += 1
            } else if to > 0 {
                to -= 1
            } else {
                break;
            }
        }
        let k = v.rows[to].key;
        if shift {
            let x = v.anchor.and_then(|x| v.rows.iter().position(|r| r.key == x)).unwrap_or(to);
            v.sel = v.rows[x.min(to)..=x.max(to)].iter().filter(|r| r.more == 0).map(|r| r.key).collect()
        } else {
            v.sel.clear();
            v.sel.insert(k);
            v.anchor = Some(k)
        }
        v.active = Some(k);
        let y = to as f32 * h;
        let bh = v.rect.0.height() - 21.0;
        if y < v.scroll {
            v.scroll = y
        } else if y + h * 1.5 > v.scroll + bh {
            v.scroll = y + h * 1.5 - bh
        }
    }
    if let Some(row) = at.map(|i| v.rows[i].clone()) {
        let k = row.key;
        if hit(Modifiers::NONE, K::ArrowRight) && row.exp {
            if !row.open {
                v.open.insert(k);
                a.rev += 1
            }
        }
        if hit(Modifiers::NONE, K::ArrowLeft) {
            if row.open {
                toggle(a, &mut v, k);
                a.rev += 1
            } else if let Some(p) = a.cx().parent(k) {
                v.active = Some(p);
                v.sel = [p].into();
                v.reveal = true
            }
        }
        if hit(Modifiers::NONE, K::Enter) {
            if row.exp {
                toggle(a, &mut v, k);
                a.rev += 1
            } else {
                a.cmds.push(Cmd::Open)
            }
        }
        if hit(Modifiers::NONE, K::Space) && a.prot(k).is_none() {
            if !v.sel.remove(&k) {
                v.sel.insert(k);
            }
        }
    }
    a.views.insert(f, v);
}
