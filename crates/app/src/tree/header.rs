//! Nagłówek kolumn: sortowanie i zmiana szerokości.
use super::columns::*;
use super::*;
use eframe::egui::{CursorIcon, Painter, Rect, Sense, Ui};

pub(crate) fn head_row(p: &Painter, r: Rect, c: &Cols, sort: Option<(Sort, bool)>, first: &str) {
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
        t(p, x + b, cy, tr!("Udział", "Share"), DIM, 11.0);
    }
    tr(p, x + c.size, cy, &format!("{}{}", tr!("Rozmiar", "Size"), mark(Sort::Size)), DIM, 11.0);
    if let Some(f) = c.files {
        tr(p, x + f, cy, &format!("{}{}", tr!("Pliki", "Files"), mark(Sort::Files)), DIM, 11.0);
    }
    if let Some(f) = c.plan {
        t(p, x + f, cy, "Plan", DIM, 11.0);
    }
}
/// Klik w nagłówek sortuje, kreski między kolumnami zmieniają szerokość.
pub(super) fn header(a: &mut App, ui: &Ui, r: Rect, vid: u8, c: &Cols, key: &String, v: &mut View) {
    let ctx = ui.ctx().clone();
    // ---- nagłówek kolumn ----
    let hr = r4(r.left(), r.top(), r.width(), 21.0);
    let first = if vid == ST_L {
        tr!("TERAZ, tylko odczyt", "NOW, read-only")
    } else if vid == ST_R {
        tr!("SZKIC, przeciągaj i zmieniaj nazwy", "DRAFT, drag and rename")
    } else if !a.plan.ops.is_empty() && a.ov.sum.get(vid as usize).is_some_and(|s| s.inn > 0) {
        tr!("Cel: stan po planie", "Target: after the plan")
    } else {
        "Folder"
    };
    head_row(&ui.painter().with_clip_rect(r), r, c, Some((v.sort, v.asc)), first);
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
    for (i, x) in dividers(c) {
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
            if let Some(w) = a.s.cols.get_mut(key) {
                w[i] = 0.0
            }
        } else if re.dragged() {
            let now = widths(c)[i].unwrap_or(0.0);
            let room = (r.width() - 40.0 - c.files.unwrap_or(c.size)).max(0.0);
            let new = (now + re.drag_delta().x).clamp(COL_MIN[i], (now + room).max(COL_MIN[i]));
            a.s.cols.entry(key.clone()).or_default()[i] =
                new - widths(&default_cols(r.width(), vid == ST_R))[i].unwrap_or(new);
        }
    }
}
