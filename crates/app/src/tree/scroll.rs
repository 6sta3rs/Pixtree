//! Przewijanie drzewa, pasek przewijania i wiersz pod kursorem.
use super::*;
use eframe::egui::{self, Order, Pos2, Rect, Sense, Ui};

/// Numer wiersza na wysokości `y`.
pub(super) fn row_at(v: &View, body: Rect, h: f32, y: f32) -> Option<usize> {
    let i = ((y - body.top() + v.scroll) / h).floor();
    (i >= 0.0 && (i as usize) < v.rows.len()).then_some(i as usize)
}
/// Obszar wierszy. Wybrany Tabem dostaje strzałki: chodzą po wierszach, zamiast przenosić fokus na sąsiedni przycisk.
pub(crate) fn area(ui: &Ui, body: Rect, vid: u8) -> egui::Response {
    let re = ui.interact(body, id(vid), Sense::click_and_drag());
    if re.has_focus() {
        let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.ctx().memory_mut(|m| m.set_focus_lock_filter(re.id, arrows))
    }
    re
}
/// Zwraca: obszar listy, kursor nad listą i najechany wiersz.
pub(super) fn scroll(
    a: &mut App,
    ui: &Ui,
    body: Rect,
    vid: u8,
    h: f32,
    v: &mut View,
) -> (egui::Response, Option<Pos2>, Option<usize>) {
    let ctx = ui.ctx().clone();
    // ---- przewijanie ----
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
    let re = area(ui, body, vid);
    if re.gained_focus() {
        a.focus = vid
    }
    let sb = r4(body.right() - 9.0, body.top(), 9.0, body.height());
    if max > 0.0 {
        let k = body.height() / (max + body.height());
        let th = (body.height() * k).max(24.0);
        let bar = ui.interact(sb, ui.scope_id().with(("sb", vid)), Sense::CLICK | Sense::DRAG);
        if let (true, Some(q)) = (bar.dragged() || bar.clicked(), bar.interact_pointer_pos()) {
            v.scroll = ((q.y - body.top() - th / 2.0) / (body.height() - th) * max).clamp(0.0, max)
        }
        let y = body.top() + (body.height() - th) * v.scroll / max;
        ui.painter().rect_filled(
            r4(body.right() - 6.0, y, 4.0, th),
            2.0,
            if bar.hovered() || bar.dragged() { DIM } else { EDGE },
        );
    }
    let hov = ptr.filter(|p| p.x < sb.left()).and_then(|p| row_at(v, body, h, p.y));
    (re, ptr, hov)
}
