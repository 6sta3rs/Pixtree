//! Rysowanie widocznych wierszy: tło, linie drzewa i komórki.
use super::*;
use super::{reader::describe, row_cells::*, row_plan::*, row_state::*};
use crate::icons::Ic;
use eframe::egui::{Color32, Painter, Rect, Ui};

/// Zwraca: wskazany wiersz, cel przeciągania i miejsce na pole zmiany nazwy.
pub(super) fn paint(
    a: &App,
    ui: &Ui,
    body: Rect,
    g: &Geo,
    v: &mut View,
    hov: Option<usize>,
) -> (Option<Key>, Option<(Key, Rect)>, Option<Rect>) {
    let Geo { r, h, vid, flat, .. } = *g;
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
        let x = g.exp_x(row);
        if !flat {
            lines(a, &p, g, row, y, x, guide)
        }
        let st = row_state(a, &cx, g, k, more);
        row_cells(a, &cx, &p, g, row, &st, y, x, &mut edit_at);
        // plan
        if more || st.dim {
            continue;
        }
        row_plan(a, &cx, &p, g, row, &st, cy, sel);
    }
    let shown = v.rows.iter().enumerate().skip(from).take(n);
    let rect = |i: usize| r4(r.left(), (body.top() + i as f32 * h - v.scroll).round(), r.width(), h);
    let name = |row: &Row| if flat { short(&a.cx().path(row.key)) } else { a.cx().name(row.key) };
    let current = a.focus == vid && a.menu.is_none();
    describe(ui, body, vid, v, current, shown.map(|(i, row)| (row, rect(i))), name);
    (hover, drop, edit_at)
}
/// Linie łączące folder z zawartością i znak rozwinięcia.
fn lines(a: &App, p: &Painter, g: &Geo, row: &Row, y: f32, x: f32, guide: Color32) {
    let Geo { h, ro, .. } = *g;
    let (cy, more) = (y + h / 2.0, row.more > 0);
    for l in 1..row.depth.min(126) {
        if row.mask >> l & 1 == 1 {
            fill(p, r4(g.lvl_x((l - 1) as f32), y, 1.0, h), guide)
        }
    }
    if row.depth > 0 {
        let px = g.lvl_x(row.depth as f32 - 1.0);
        fill(p, r4(px, y, 1.0, if row.last { (h / 2.0).round() } else { h }), guide);
        let to = if more {
            x + 8.0
        } else if row.exp {
            x - 5.0
        } else {
            x + 9.0
        };
        fill(p, r4(px, cy.floor(), to - px, 1.0), guide);
    }
    if row.open && row.exp {
        fill(p, r4(x, cy + 5.0, 1.0, h / 2.0 - 5.0 + 0.5), guide)
    }
    if row.exp {
        if a.s.tri {
            ic(p, if row.open { Ic::TriD } else { Ic::TriR }, x + 0.5, cy, TX, 1.0)
        } else {
            fill(p, r4(x - 5.0, cy - 5.0, 11.0, 11.0), BG);
            ic(p, if row.open { Ic::Minus9 } else { Ic::Plus9 }, x + 0.5, cy, if ro { DIM } else { TX }, 1.0)
        }
    }
}
