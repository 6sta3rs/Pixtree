//! Panel planu zmian.
use crate::pages;
use crate::{commands::*, icons::Ic, model::*, state::*, widgets::*};
use eframe::egui::{self, Rect, Sense, Ui};
use pages::op_size;
use px_core::{fmt_size, ROOT};
use px_plan::Kind;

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
            ui.interact(r, ui.scope_id().with("bg"), Sense::CLICK | Sense::DRAG);
            let p = ui.painter().clone();
            boxed(&p, r, PAN, EDGE2);
            let (x, e) = (r.left() + 12.0, r.right() - 12.0);
            tb(&p, x, r.top() + 15.0, tr!("Plan zmian", "Change plan"), WH, 12.0);
            let link = |s: &str, right: f32| {
                let b = r4(right - w(s, 11.0), r.top() + 4.0, w(s, 11.0), 22.0);
                let re = ui.interact(b, ui.scope_id().with(s), Sense::click());
                re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s));
                t(&p, b.left(), r.top() + 15.0, s, if re.hovered() { WH } else { DIM }, 11.0);
                re.clicked()
            };
            if link(tr!("ukryj", "hide"), e) {
                a.s.plan_open = false
            }
            if link(if a.s.plan_pos == 4 { tr!("odepnij", "unpin") } else { tr!("przypnij", "pin") }, e - 46.0) {
                a.s.plan_pos = if a.s.plan_pos == 4 { 3 } else { 4 }
            }
            line(&p, r.left() + 1.0, r.top() + 30.0, w0 - 2.0);
            let mut y = r.top() + 46.0;
            if empty {
                t(&p, x, y, tr!("Pusty. Przeciągnij folder na inny", "Empty. Drag a folder onto another"), DIM, 11.0);
                t(
                    &p,
                    x,
                    y + 16.0,
                    tr!("dysk albo użyj prawego przycisku.", "drive or use the right button."),
                    DIM,
                    11.0,
                );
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
                (MV, tr!("przenoszone", "moving"), fmt_size(mv)),
                (RM, tr!("usuwane", "deleting"), fmt_size(rm)),
                (AD, tr!("nowe foldery", "new folders"), new.to_string()),
                (RN, tr!("zmiana nazwy", "renames"), n(Kind::Rename).to_string()),
                (TX, tr!("bez zmian", "unchanged"), fmt_size(all.saturating_sub(mv + rm))),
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
                t(&p, x, y, &trf!("Wolne {}", "Free {}", elide(&d.letter(), 12.0, 30.0)), DIM, 12.0);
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
            if button(
                ui,
                r4(x, by, e - x, 24.0),
                tr!("Przejrzyj plan (lista)", "Review plan (list)"),
                Some(Ic::Move),
                St::Primary,
            ) {
                a.cmds.push(Cmd::Page(Page::Review))
            }
        },
    );
}
