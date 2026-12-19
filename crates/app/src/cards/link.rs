//! Kreska i karta łączące źródło z celem w dwóch panelach.
use super::*;
use crate::panes::{disk_color, preset};
use crate::{model::*, state::*, widgets::*};
use eframe::egui::{self, pos2, vec2, Order, Rect, Stroke, StrokeKind, Ui};
use px_core::{fmt_num, fmt_size};

/// Skąd i dokąd: wiersze źródła i celu dla wskazanego miejsca.
pub(crate) fn pair(a: &App, k: Key) -> Option<(Vec<Key>, Vec<Key>)> {
    let cx = a.cx();
    match k.1 {
        RKey::Virt(h) => {
            let v = a.ov.virt.get(&h)?;
            let src = match v.src {
                Some((d, i)) => vec![(d, RKey::Real(i))],
                None => {
                    a.ov.place
                        .iter()
                        .filter(|(_, q)| px_core::inside(&a.ov.virt[q].path, &v.path))
                        .map(|(s, _)| (s.0, RKey::Real(s.1)))
                        .collect()
                }
            };
            Some((src, vec![k]))
        }
        RKey::Ghost(d, i) => Some((vec![(d, RKey::Real(i))], vec![k])),
        RKey::Real(i) => {
            let (_, n) = a.ov.op_of(cx.tree(k.0), k.0, i)?;
            let h = a.ov.place.get(&(k.0, n))?;
            Some((vec![(k.0, RKey::Real(n))], vec![(a.ov.virt[h].disk, RKey::Virt(*h))]))
        }
    }
}
pub(crate) fn link(a: &mut App, ui: &Ui) {
    if a.menu.is_some() || a.drag.is_some() || a.map_full {
        return;
    }
    let Some(k) = a.hover else { return };
    let Some((src, dst)) = pair(a, k) else { return };
    let ctx = ui.ctx();
    let cx = a.cx();
    let shown = a.shown();
    // wiersz schowany w zwiniętym folderze: pokazujemy najbliższy widoczny
    let find = |k: Key| -> Option<(Rect, f32)> {
        if !shown.contains(&k.0) {
            return None;
        }
        let v = a.views.get(&k.0)?;
        let mut q = Some(k);
        while let Some(x) = q {
            if let Some(y) = v.pos.get(&x) {
                return Some((v.rect.0, *y));
            }
            q = cx.parent(x)
        }
        None
    };
    let color = disk_color(a, dst.first().map(|d| d.0));
    let p = ctx.layer_painter(egui::LayerId::new(Order::Middle, egui::Id::unique("link")));
    let h = preset(a.s.dense).0;
    let s: Vec<_> = src.iter().take(60).filter_map(|&k| find(k)).collect();
    let e: Vec<_> = dst.iter().filter_map(|&k| find(k)).collect();
    for (r, y) in s.iter().chain(&e) {
        if r.top() + 21.0 < *y {
            p.rect_stroke(
                r4(r.left() + 1.0, y - h / 2.0, r.width() - 3.0, h),
                0.0,
                Stroke::new(1.0, WH.gamma_multiply(0.85)),
                StrokeKind::Inside,
            );
        }
    }
    if let Some((er, ey)) = e.first() {
        for (sr, sy) in &s {
            if sr == er {
                continue;
            }
            let right = sr.center().x < er.center().x;
            let (x1, x2) = if right { (sr.right() - 1.0, er.left()) } else { (sr.left(), er.right() - 1.0) };
            let mid = if (x1 - x2).abs() < 8.0 {
                (x1 + x2) / 2.0
            } else if right {
                x1 + 2.0
            } else {
                x1 - 2.0
            };
            for (u, v) in
                [(pos2(x1, *sy), pos2(mid, *sy)), (pos2(mid, *sy), pos2(mid, *ey)), (pos2(mid, *ey), pos2(x2, *ey))]
            {
                p.line_segment([u, v], Stroke::new(2.0, color));
            }
        }
    }
    // karta
    let (size, files) = cx.size(dst[0], false);
    let mut l = vec![];
    let to = cx.path(dst[0]);
    let new = matches!(dst[0].1, RKey::Virt(h) if a.ov.virt[&h].src.is_none());
    let from = || -> Vec<Line> {
        let mut v = vec![];
        if src.len() == 1 {
            v.push(Line(tr!("skąd", "from"), cx.path(src[0]), TX))
        } else {
            v.push(Line(
                tr!("skąd", "from"),
                format!(
                    "{} {}",
                    src.len(),
                    trn!(src.len() as u64, "element", "elementy", "elementów"; "item", "items")
                ),
                TX,
            ));
            for k in src.iter().take(6) {
                v.push(Line("", format!("{}  {}", tail(&cx.path(*k), 60), fmt_size(cx.size(*k, true).0)), TX))
            }
            if src.len() > 6 {
                v.push(Line("", trf!("i {} więcej", "and {} more", src.len() - 6), DIM))
            }
        }
        v
    };
    let there = Line(
        tr!("dokąd", "to"),
        format!("{to}{}", if new { tr!("  (nowy folder)", "  (new folder)") } else { "" }),
        color,
    );
    if k == dst[0] {
        l.push(there);
        l.extend(from())
    } else {
        l.extend(from());
        l.push(there)
    }
    if let RKey::Real(i) = src.first().map_or(RKey::Virt(0), |k| k.1) {
        if src.len() == 1 {
            if let Some(p) = a.ov.part.get(&(src[0].0, i)).filter(|p| p.rm > 0) {
                l.push(Line(
                    tr!("usuń", "delete"),
                    trf!("{} w środku nie jedzie dalej", "{} inside is not carried over", fmt_size(p.rm)),
                    RM,
                ))
            }
        }
    }
    let dd = dst[0].0 as usize;
    let free = a.disks[dd].d.free;
    let (aft, _) = a.ov.free_after(dd, free);
    l.push(Line(
        tr!("wolne", "free"),
        trf!(
            "{} → {} na {} po całym planie",
            "{} → {} on {} after the whole plan",
            fmt_size(free),
            fmt_size(aft),
            a.disks[dd].letter()
        ),
        TX,
    ));
    if files > 0 {
        l.push(Line(tr!("pliki", "files"), fmt_num(files), DIM))
    }
    if let Some(q) = ctx.pointer_hover_pos() {
        card(ctx, q + vec2(18.0, 14.0), &cx.name(dst[0]), &fmt_size(size), &l, color, 34.0)
    }
}
