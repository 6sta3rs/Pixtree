//! Panele dysków: jeden albo kilka obok siebie, ich kolory i wymiary wierszy.
mod head;
mod layout;

pub use layout::*;

use crate::cards::link;
use crate::tree::tree;
use crate::{model::*, state::*, widgets::*};
use eframe::egui::{pos2, Color32, Rect, Ui};
use head::*;
use px_core::ROOT;

/// (wysokość wiersza, czcionka, mała czcionka, wcięcie)
pub fn preset(d: u8) -> (f32, f32, f32, f32) {
    [(19.0, 13.0, 12.0, 16.0), (24.0, 13.0, 12.0, 20.0), (28.0, 15.0, 13.0, 22.0)][d.min(2) as usize]
}
pub fn disk_color(a: &App, d: Option<u8>) -> Color32 {
    d.and_then(|d| a.ov.targets.iter().position(|&x| x == d)).map_or(MV, |i| DISKS[i % DISKS.len()])
}
pub(crate) fn pct(f: f32) -> String {
    px_core::fmt_dec(format!("{:.1}%", f * 100.0))
}
/// Wszystkie panele dysków albo jeden na całość.
pub fn panes(a: &mut App, ui: &Ui, r: Rect) {
    let Some(mut l) = a.lay.take() else { return };
    // obok czatu w małym oknie mieści się tylko jeden panel: ten, w którym się pracuje
    let one = (a.chat_shown() && r.width() < 700.0 && l.leaves().len() > 1).then(|| a.cur());
    if let Some(d) = a.solo.or(one).filter(|d| l.leaves().contains(d)) {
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
pub(crate) fn pane(a: &mut App, ui: &Ui, r: Rect, d: u8, head: bool) {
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
