//! Ekrany poza drzewem i to, z czego są złożone.
mod bench;
mod duplicates;
mod history;
mod plan;
mod settings;
mod start;
mod structure;
mod table;
mod types;

pub(crate) use bench::bench_report;
pub(crate) use plan::{op_size, whole, wrap};
pub(crate) use settings::tabs;
pub(crate) use table::{on_disk, RULES};

use self::{
    bench::bench,
    duplicates::dups,
    history::history,
    plan::{exec, result, review},
    settings::settings,
    start::start,
    structure::structure,
    table::table,
    types::types,
};
use crate::{commands::*, icons::Ic, model::*, state::*, widgets::*};
use eframe::egui::{pos2, Painter, Rect, Sense, Ui};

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
pub(crate) fn scroll(a: &mut App, ui: &Ui, r: Rect, name: &'static str, total: f32) -> f32 {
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
            Sense::CLICK | Sense::DRAG,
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
pub(crate) fn title(p: &Painter, r: Rect, i: Option<Ic>, s: &str, sub: &str) -> f32 {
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
pub(crate) fn cut(r: Rect, top: f32) -> Rect {
    Rect::from_min_max(pos2(r.left(), r.top() + top), r.max)
}
pub(crate) fn side(p: &Painter, r: Rect, w: f32) -> (Rect, Rect) {
    let x = (r.right() - w).round();
    let s = Rect::from_min_max(pos2(x, r.top()), r.max);
    fill(p, s, PAN);
    fill(p, r4(x, r.top(), 1.0, r.height()), LN);
    (Rect::from_min_max(r.min, pos2(x, r.bottom())), s)
}
pub(crate) fn hour(s: f32) -> String {
    let s = s.max(0.0) as u64;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min", (s + 30) / 60)
    } else {
        format!("{} h {} min", s / 3600, s % 3600 / 60)
    }
}
