//! Panel planu zmian: ostatnie zmiany, sumy i jeden przycisk do sprawdzenia planu.
use super::{leaf, look, more};
use crate::pages::op_size;
use crate::{commands::*, icons::Ic, model::*, state::*, widgets::*};
use eframe::egui::{self, Color32, Rect, Sense, Ui};
use px_core::fmt_size;
use px_plan::Kind;

pub(crate) const PLAN_W: f32 = 300.0;

/// Przypięty panel zabiera miejsce drzewu tylko w szerokim oknie; w wąskim pływa jak odpięty.
pub(crate) fn pinned(a: &App, width: f32) -> bool {
    a.s.plan_open && a.s.plan_pos == 4 && width > 900.0
}
/// Jeden wiersz panelu; wysokość i rysowanie biorą się z tej samej listy.
enum L {
    Sep,
    Op(usize),
    More(usize, usize),
    Sum(Color32, &'static str, String),
    Task(String, String),
    Free(usize),
}
fn height(v: &[L]) -> f32 {
    v.iter().map(|l| if matches!(l, L::Sep) { 10.0 } else { 19.0 }).sum()
}
fn lines(a: &App, ops: usize, rest: bool) -> Vec<L> {
    let all = &a.plan.ops;
    let hid = &all[..all.len().saturating_sub(ops)];
    let mut v: Vec<L> = (hid.len()..all.len()).rev().map(L::Op).collect();
    if !hid.is_empty() {
        v.push(L::More(hid.len(), hid.iter().filter(|o| o.kind == Kind::Delete).count()))
    }
    if !rest {
        return v;
    }
    v.push(L::Sep);
    let sum = |k: Kind| -> u64 { (0..all.len()).filter(|&i| all[i].kind == k).map(|i| op_size(a, i)).sum() };
    let new = a.ov.virt.values().filter(|v| v.src.is_none()).count();
    let ren = all.iter().filter(|o| o.kind == Kind::Rename).count();
    for (n, c, l, s) in [
        (sum(Kind::Move), MV, tr!("przenoszone", "moving"), true),
        (sum(Kind::Copy), MV, tr!("kopiowane", "copying"), true),
        (sum(Kind::Delete), RM, tr!("usuwane", "deleting"), true),
        (new as u64, AD, tr!("nowe foldery", "new folders"), false),
        (ren as u64, RN, tr!("zmiana nazwy", "renames"), false),
    ] {
        if n > 0 {
            v.push(L::Sum(c, l, if s { fmt_size(n) } else { n.to_string() }))
        }
    }
    let mut left = 0;
    for (id, name) in &a.plan.tasks {
        let its = all.iter().enumerate().filter(|(_, o)| o.task == *id);
        let (c, s) = its.fold((0, 0), |x, (i, _)| (x.0 + 1, x.1 + op_size(a, i)));
        if c > 0 && left < 4 {
            left += 1;
            v.push(L::Task(if name.is_empty() { id } else { name }.clone(), format!("{c} · {}", fmt_size(s))))
        }
    }
    let moved = |i: &usize| a.ov.sum.get(*i).is_some_and(|s| *s != Sum::default());
    let free = |i: &usize| fmt_size(a.disks[*i].d.free) != fmt_size(a.ov.free_after(*i, a.disks[*i].d.free).1);
    v.extend((0..a.disks.len()).filter(|i| moved(i) && free(i)).map(L::Free));
    v
}
/// Najwięcej, co zmieści się w `room`: najpierw odpadają sumy, potem zmiany; przycisk i liczba ukrytych nigdy.
fn fit(a: &App, room: f32) -> Vec<L> {
    let tries = [(5, true), (5, false), (3, false), (1, false)].map(|(n, r)| lines(a, n, r));
    let last = tries.len() - 1;
    tries.into_iter().enumerate().find(|(i, v)| *i == last || height(v) <= room).map(|x| x.1).unwrap_or_default()
}
/// Zwraca miejsce, które panel zajął.
pub fn plan_panel(a: &mut App, ui: &Ui, area: Rect) -> Rect {
    const AROUND: f32 = 31.0 + 8.0 + 19.0 + 44.0;
    let ctx = ui.ctx().clone();
    let empty = a.plan.ops.is_empty();
    let list = if empty { vec![] } else { fit(a, area.height() - AROUND - 45.0) };
    let h = if empty { 92.0 } else { AROUND + height(&list) };
    let (w0, pin) = (PLAN_W, pinned(a, area.width()));
    let r = match a.s.plan_pos {
        _ if pin => r4(area.right() - w0, area.top(), w0, area.height()),
        0 => r4(area.left() + 12.0, area.top() + 33.0, w0, h),
        1 => r4(area.right() - w0 - 18.0, area.top() + 33.0, w0, h),
        2 => r4(area.left() + 12.0, area.bottom() - h - 12.0, w0, h),
        _ => r4(area.right() - w0 - 18.0, area.bottom() - h - 12.0, w0, h),
    };
    egui::Area::new(egui::Id::unique("plan")).order(egui::Order::Middle).fixed_pos(r.min).constrain(false).show(
        &ctx,
        |ui| {
            ui.allocate_space(r.size());
            ui.interact(r, ui.scope_id().with("bg"), Sense::CLICK | Sense::DRAG);
            let p = ui.painter().clone();
            boxed(&p, r, PAN, EDGE2);
            let (x, e) = (r.left() + 12.0, r.right() - 12.0);
            let n = a.plan.ops.len() as u64;
            let what = trn!(n, "zmiana", "zmiany", "zmian"; "change", "changes");
            let title = if empty {
                tr!("Plan zmian", "Change plan").to_string()
            } else {
                trf!("Plan: {n} {what}", "Plan: {n} {what}")
            };
            tb(&p, x, r.top() + 15.0, &title, WH, 12.0);
            let link = |s: &str, right: f32| {
                let b = r4(right - w(s, 11.0), r.top() + 4.0, w(s, 11.0), 22.0);
                let re = ui.interact(b, ui.scope_id().with(s), Sense::click());
                re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s));
                t(&p, b.left(), r.top() + 15.0, s, if re.hovered() { WH } else { DIM }, 11.0);
                re.clicked()
            };
            let hide = tr!("ukryj", "hide");
            if link(hide, e) {
                a.s.plan_open = false
            }
            let pos = if a.s.plan_pos == 4 { tr!("odepnij", "unpin") } else { tr!("przypnij", "pin") };
            if link(pos, e - w(hide, 11.0) - 16.0) {
                a.s.plan_pos = if a.s.plan_pos == 4 { 3 } else { 4 }
            }
            line(&p, r.left() + 1.0, r.top() + 30.0, w0 - 2.0);
            let mut y = r.top() + 46.0;
            if empty {
                t(&p, x, y, tr!("Pusty. Przeciągnij folder na inny", "Empty. Drag a folder onto another"), DIM, 11.0);
                let l = tr!("dysk albo użyj prawego przycisku.", "drive or use the right button.");
                t(&p, x, y + 16.0, l, DIM, 11.0);
                return;
            }
            for l in &list {
                match l {
                    L::Sep => {
                        line(&p, r.left() + 1.0, y - 5.0, w0 - 2.0);
                        y += 10.0;
                        continue;
                    }
                    L::Op(i) => op(a, ui, r4(x, y - 9.5, e - x, 19.0), *i),
                    L::More(n, del) => {
                        t(&p, x + 20.0, y, &more(*n, *del), if *del > 0 { RM } else { DIM }, 12.0);
                    }
                    L::Sum(c, l, v) => {
                        fill(&p, r4(x + 2.0, y - 4.0, 8.0, 8.0), *c);
                        t(&p, x + 20.0, y, l, TX, 12.0);
                        tr(&p, e, y, v, WH, 12.0);
                    }
                    L::Task(name, v) => {
                        fill(&p, r4(x + 4.0, y - 2.0, 4.0, 4.0), DIM);
                        tm(&p, x + 20.0, y, name, TX, 12.0, e - x - 32.0 - w(v, 11.0));
                        tr(&p, e, y, v, DIM, 11.0);
                    }
                    L::Free(i) => {
                        let (d, s) = (&a.disks[*i], a.ov.sum[*i]);
                        let l = trf!("Wolne {}", "Free {}", elide(&d.letter(), 12.0, 60.0));
                        t(&p, x, y, &l, DIM, 12.0);
                        let v = format!("{} → {}", fmt_size(d.d.free), fmt_size(a.ov.free_after(*i, d.d.free).1));
                        trb(&p, e, y, &v, if s.inn > d.d.free + s.out { RM } else { WH }, 11.0);
                    }
                }
                y += 19.0
            }
            let wait = a.waiting.as_ref().and_then(|_| a.held_up());
            let rest = tr!("pliki bez zmian, dopóki nie wykonasz", "files stay as they are until you run it");
            tm(&p, x, y, wait.unwrap_or(rest), if wait.is_some() { WH } else { AD }, 11.0, e - x);
            let by = if pin { y + 16.0 } else { r.bottom() - 36.0 };
            if a.waiting.is_some() {
                let l = tr!("Nie czekaj, odwołaj start", "Cancel the start");
                if button(ui, r4(x, by, e - x, 26.0), l, Some(Ic::Cross), St::Plain) {
                    a.cmds.push(Cmd::NoWait)
                }
                return;
            }
            let l = format!("{}  Ctrl+P", tr!("Sprawdź plan", "Check plan"));
            if button(ui, r4(x, by, e - x, 26.0), &l, Some(Ic::Check), St::Primary) {
                a.cmds.push(Cmd::PlanCheck)
            }
        },
    );
    r
}
/// Jedna zmiana z krzyżykiem, który wycofuje ją z planu.
fn op(a: &mut App, ui: &Ui, r: Rect, i: usize) {
    let p = ui.painter();
    let (o, cy) = (&a.plan.ops[i], r.center().y);
    let (icon, col) = look(o.kind);
    let size = Some(op_size(a, i)).filter(|&s| s > 0).map(fmt_size).unwrap_or_default();
    let full = if o.dst.is_empty() { o.src.clone() } else { format!("{} → {}", o.src, o.dst) };
    let re = ui.interact(r, ui.scope_id().with(("op", i)), Sense::hover());
    re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{full} {size}")));
    re.on_hover_text(&full);
    ic(p, icon, r.left() + 6.0, cy, col, 1.0);
    let end = r.right() - 24.0;
    tm(p, r.left() + 20.0, cy, leaf(&o.src), col, 12.0, end - w(&size, 12.0) - 10.0 - r.left() - 20.0);
    tr(p, end, cy, &size, WH, 12.0);
    let b = Rect::from_min_max(egui::pos2(r.right() - 20.0, r.top()), r.max);
    let x = ui.interact(b, ui.scope_id().with(("op x", i)), Sense::click());
    let l = trf!("Wycofaj z planu: {}", "Remove from plan: {}", leaf(&o.src));
    x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l));
    ic(p, Ic::Cross, r.right() - 6.0, cy, if x.hovered() { WH } else { DIM }, 1.0);
    if x.clicked() {
        a.cmds.push(Cmd::DropOps(vec![o.src.clone()]))
    }
}
