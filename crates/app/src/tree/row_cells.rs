//! Nazwa wiersza i liczby: udział, rozmiar, pliki.
use super::row_state::RowState;
use super::*;
use crate::icons::Ic;
use crate::panes::pct;
use eframe::egui::{Color32, Painter, Rect};
use px_core::{fmt_num, fmt_size};
use px_plan::Kind;

#[allow(clippy::too_many_arguments)]
pub(super) fn row_cells(
    a: &App,
    cx: &Cx,
    p: &Painter,
    g: &Geo,
    row: &Row,
    st: &RowState,
    y: f32,
    x: f32,
    edit_at: &mut Option<Rect>,
) {
    let Geo { r, h, f, s, c, vid, after, flat, ro, .. } = *g;
    let RowState { real, op, dim, dead, name, sizec, barc, .. } = *st;
    let (k, more, cy) = (row.key, row.more > 0, y + h / 2.0);
    // nazwa
    let nx = if flat { r.left() + 45.0 } else { x + 29.0 };
    let end = g.name_end();
    if more {
        tm(
            p,
            x + 10.0,
            cy,
            &trf!("pozostałe mniejsze ({})", "smaller items ({})", fmt_num(row.more as u64)),
            DIM,
            f,
            end - x,
        );
    } else {
        let root = row.depth == 0 && !flat && matches!(k.1, RKey::Real(_));
        let (dir, nm) = (
            cx.is_dir(k),
            if flat {
                short(&cx.path(k))
            } else {
                match op {
                    Some((o, _, n)) if after && o.kind == Kind::Rename && Some(n) == real.map(|r| r.1) => {
                        o.dst.rsplit('\\').next().unwrap_or("").to_string()
                    }
                    _ => cx.name(k),
                }
            },
        );
        let i = if root {
            if nm.len() > 2 {
                Ic::Folder
            } else {
                Ic::Drive
            }
        } else if dir {
            if row.open {
                Ic::Open
            } else {
                Ic::Folder
            }
        } else {
            cat_icon(px_tools::category(&nm))
        };
        ic(p, i, nx - 12.0, cy, name, 1.0);
        let editing = a.edit.as_ref().is_some_and(|e| e.key == k && e.view == vid);
        // uwaga dla agenta: okienko pod wierszem, nazwa zostaje widoczna
        let note = editing && a.edit.as_ref().is_some_and(|e| e.note);
        if editing {
            *edit_at = Some(r4(nx - 3.0, y, (end - nx).clamp(120.0, 340.0), h))
        }
        if !editing || note {
            let shown = if (flat || root) && w(&nm, f) > end - nx {
                tail(&nm, ((end - nx) / (f * CW)) as usize)
            } else {
                elide(&nm, f, end - nx).into_owned()
            };
            let e = if root { tb(p, nx, cy, &shown, name, f) } else { t(p, nx, cy, &shown, name, f) };
            if dead && !ro || dead {
                fill(p, r4(nx, cy.round(), e - nx, 1.0), RM)
            }
            if let Some(r) = real.filter(|_| !root) {
                let n = cx.tree(r.0).get(r.1);
                let note = if a.notes.is_empty() { None } else { a.note_at(&cx.tree(r.0).path(r.1)) };
                if let Some(q) = note.filter(|_| e + 40.0 < end) {
                    let (txt, col) = if q.answer.is_empty() {
                        (trf!("uwaga: {}", "note: {}", q.text), HIT)
                    } else {
                        (format!("agent: {}", q.answer), AD)
                    };
                    tm(p, e + 8.0, cy, &txt, col, 11.0, end - e - 8.0);
                } else if n.flags & px_core::LINK != 0 && e + 60.0 < end {
                    t(p, e + 8.0, cy, tr!("skrót", "link"), DIM, 11.0);
                } else if n.flags & px_core::DENIED != 0 && e + 90.0 < end {
                    t(p, e + 8.0, cy, tr!("brak dostępu", "no access"), DIM, 11.0);
                }
            }
        }
    }
    // liczby
    if let Some((b, n)) = c.bar {
        bar(p, r.left() + b, cy, row.frac, barc, n, 10.0)
    }
    tr(p, r.left() + c.pct, cy, &pct(row.frac), if dim { Color32::from_gray(0x55) } else { DIM }, s);
    tr(p, r.left() + c.size, cy, &fmt_size(row.size), sizec, f);
    if let Some(x) = c.files {
        if row.files > 0 {
            tr(p, r.left() + x, cy, &fmt_num(row.files), if dim { Color32::from_gray(0x55) } else { DIM }, s);
        }
    }
}
