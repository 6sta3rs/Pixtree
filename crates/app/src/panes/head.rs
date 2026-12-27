//! Nagłówek panelu i przeciąganie panelu w inne miejsce.
use super::layout;
use crate::menu;
use crate::{commands::*, icons::Ic, model::*, state::*, widgets::*};
use eframe::egui::{self, Color32, CursorIcon, Key as K, Order, Rect, Sense, Stroke, StrokeKind, Ui};
use px_core::{fmt_size, ROOT};

pub(crate) fn pane_head(a: &mut App, ui: &Ui, r: Rect, d: u8, whole: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let x = &a.disks[d as usize];
    let foc = a.focus == d;
    fill(&p, r, HEAD);
    fill(&p, r4(r.left(), r.top(), r.width(), 2.0), if foc { WH } else { LN });
    line(&p, r.left(), r.bottom() - 1.0, r.width());
    let cy = r.center().y + 1.0;
    let re = ui.interact(r, ui.scope_id().with(("ph", d)), Sense::CLICK | Sense::DRAG);
    if re.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab)
    }
    let (after, _) = a.ov.free_after(d as usize, x.d.free);
    let full = a.ov.free_after(d as usize, x.d.free).1;
    let gb = |b: u64| fmt_size(b);
    let free = if full != x.d.free {
        trf!("{} → {} wolne", "{} → {} free", gb(x.d.free), gb(full))
    } else {
        trf!("wolne {}", "{} free", gb(after))
    };
    let many = a.shown().len() > 1;
    let mut right = r.right() - 12.0;
    if many {
        let c =
            ui.interact(r4(r.right() - 26.0, r.top(), 26.0, r.height()), ui.scope_id().with(("px", d)), Sense::click());
        c.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, trf!("Zamknij panel {}", "Close pane {}", x.letter()))
        });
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
pub(crate) fn drag_pane(a: &mut App, ui: &Ui, v: &[(u8, Rect)]) {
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
                [
                    tr!("na lewo od", "left of"),
                    tr!("na prawo od", "right of"),
                    tr!("nad", "above"),
                    tr!("pod", "below"),
                    tr!("zamiana miejsc z", "swaps with"),
                ][s as usize]
                    .to_string()
                    + " "
                    + &a.disks[d as usize].letter()
            ),
            WH,
            12.0,
        );
        t(
            &p,
            c.left() + 12.0,
            c.top() + 31.0,
            tr!("Krawędź: obok   Środek: zamiana", "Edge: beside   Center: swap"),
            DIM,
            11.0,
        );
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
