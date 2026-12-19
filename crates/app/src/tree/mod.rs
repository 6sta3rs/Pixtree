//! Wiersze drzewa: złożenie jednego panelu z nagłówka, przewijania, myszy i rysowania.
mod build;
mod columns;
mod edit;
mod empty;
mod header;
mod hits;
mod mouse;
mod paint;
mod row_cells;
mod row_plan;
mod row_state;
mod scroll;

pub(crate) use hits::toggle;

use self::{build::*, columns::*, edit::*, empty::*, header::*, mouse::*, paint::*, scroll::*};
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
}
impl Geo {
    fn exp_x(&self, row: &Row) -> f32 {
        self.r.left() + 14.0 + self.ind * row.depth as f32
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
    build_rows(a, &mut v, vid, roots, after, flat);
    header(a, ui, r, vid, &c, &key, &mut v);
    let body = Rect::from_min_max(pos2(r.left(), r.top() + 21.0), r.max);
    let (re, ptr, hov) = scroll(a, ui, body, vid, h, &mut v);
    let hits_on = a.hits.is_some() && vid < ST_L;
    let g = Geo { r, h, f, s, ind, c, vid, after, flat, ro, hits_on };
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
        edit(a, ui, q, f)
    }
}
