//! Wiersze drzewa: złożenie jednego panelu z nagłówka, przewijania, myszy i rysowania.
mod build;
mod columns;
mod edit;
mod empty;
mod header;
mod hits;
mod mouse;
mod note_box;
mod paint;
mod reader;
mod row_cells;
mod row_plan;
mod row_state;
mod scroll;

pub(crate) use hits::{collapse_all, expand_all, toggle, OPEN_MAX};
pub(crate) use reader::id;
#[cfg(test)]
pub(crate) use scroll::area;

use self::{build::*, columns::*, edit::*, empty::*, header::*, mouse::*, note_box::*, paint::*, scroll::*};
use crate::cards::drag_over;
use crate::panes::preset;
use crate::{commands::*, model::*, state::*, widgets::*};
use eframe::egui::{pos2, Rect, Ui};

/// Miary jednego rysowania drzewa.
#[derive(Clone, Copy)]
struct Geo {
    r: Rect,
    h: f32,
    f: f32,
    s: f32,
    ind: f32,
    c: Cols,
    vid: u8,
    after: bool,
    flat: bool,
    ro: bool,
    hits_on: bool,
    /// Najdalej w prawo położony znak rozwinięcia: dalej nazwa weszłaby na kolumnę Udział.
    max_x: f32,
}
impl Geo {
    fn exp_x(&self, row: &Row) -> f32 {
        self.lvl_x(row.depth as f32)
    }
    fn lvl_x(&self, d: f32) -> f32 {
        (self.r.left() + 14.0 + self.ind * d).min(self.max_x)
    }
    /// Lewa krawędź pola wyboru (albo kłódki) przy trafieniu. Rysowanie i mysz biorą ją stąd.
    fn check_x(&self) -> f32 {
        self.r.left() + self.c.plan.unwrap_or(self.c.size + 10.0)
    }
    /// Czy `x` trafia w pole wyboru; z kolumną Plan także w napis obok niego.
    fn on_check(&self, x: f32) -> bool {
        let from = self.check_x();
        x > from - 6.0 && x < from + if self.c.plan.is_some() { 150.0 } else { 18.0 }
    }
    /// Koniec miejsca na nazwę (początek kolumny Udział).
    fn name_end(&self) -> f32 {
        self.r.left() + self.c.bar.map_or(self.c.pct - w("100,0%", self.s) - 6.0, |b| b.0 - 10.0)
    }
}
/// Najmniejsze miejsce na nazwę i najmniejsze wcięcie poziomu.
const NAME_MIN: f32 = 90.0;
const IND_MIN: f32 = 6.0;
/// Głębokie drzewo: zwęża wcięcie (do `IND_MIN`), a znak rozwinięcia zatrzymuje przed `end`,
/// żeby nazwa nigdy nie wchodziła na kolumnę Udział. Zwraca (wcięcie, największe x znaku).
fn fit_indent(left: f32, end: f32, ind: f32, depth: u16) -> (f32, f32) {
    let max_x = (end - 29.0 - NAME_MIN).max(left + 14.0);
    let room = max_x - left - 14.0;
    let ind = if depth == 0 { ind } else { (room / depth as f32).clamp(IND_MIN.min(ind), ind) };
    (ind, max_x)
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
    build_rows(a, &mut v, vid, roots, after, flat);
    header(a, ui, r, vid, &c, &key, &mut v);
    let body = Rect::from_min_max(pos2(r.left(), r.top() + 21.0), r.max);
    let (re, ptr, hov) = scroll(a, ui, body, vid, h, &mut v);
    let hits_on = a.hits.is_some() && vid < ST_L;
    let mut g = Geo { r, h, f, s, ind, c, vid, after, flat, ro, hits_on, max_x: f32::MAX };
    let deepest = v.rows.iter().map(|r| r.depth).max().unwrap_or(0);
    (g.ind, g.max_x) = fit_indent(r.left(), g.name_end(), ind, deepest);
    mouse(a, &ctx, &re, body, &g, &mut v);
    let (hover, drop, edit_at) = paint(a, ui, body, &g, &mut v, hov);
    let p = ui.painter().with_clip_rect(body);
    if v.rows.is_empty() && flat {
        t(
            &p,
            r.left() + 34.0,
            body.top() + 24.0,
            if a.qmode == 2 {
                tr!("Nic nie zaznaczono.", "Nothing selected.")
            } else {
                tr!("Brak trafień na tym dysku.", "No matches on this drive.")
            },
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
        if a.edit.as_ref().is_some_and(|e| e.note) {
            note_box(a, ui, q, body)
        } else {
            edit(a, ui, q, f)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_box_is_where_it_is_drawn() {
        // szeroki panel z kolumną Plan i wąski bez niej
        for width in [1200.0, 400.0] {
            let c = cols(width, false, Default::default());
            assert_eq!(c.plan.is_some(), width > 600.0);
            let g = Geo {
                r: r4(50.0, 0.0, width, 300.0),
                h: 19.0,
                f: 13.0,
                s: 12.0,
                ind: 16.0,
                c,
                vid: 0,
                after: false,
                flat: true,
                ro: false,
                hits_on: true,
                max_x: f32::MAX,
            };
            assert!(g.check_x() + 12.0 < g.r.right(), "pole mieści się w panelu");
            assert!(g.on_check(g.check_x() + 6.0));
            assert!(!g.on_check(g.r.left() + 60.0), "klik w nazwę to nie klik w pole");
        }
    }
    #[test]
    fn deep_tree_never_reaches_share_column() {
        // płytkie drzewo: wcięcie bez zmian
        assert_eq!(fit_indent(0.0, 400.0, 20.0, 3).0, 20.0);
        // głębokie drzewo w wąskiej kolumnie: nazwa zawsze ma NAME_MIN miejsca
        for depth in [10u16, 30, 120] {
            let (ind, max_x) = fit_indent(0.0, 250.0, 20.0, depth);
            assert!(ind >= IND_MIN && ind <= 20.0);
            let x = (14.0 + ind * depth as f32).min(max_x);
            assert!(x + 29.0 + NAME_MIN <= 250.0, "depth {depth}: {x}");
        }
    }
}
