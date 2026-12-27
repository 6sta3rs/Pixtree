//! Typy plików i największe pliki.
use super::*;
use crate::menu;
use eframe::egui::{pos2, Rect, Role, Sense, Ui, WidgetInfo};
use px_core::{fmt_num, fmt_size};

pub(crate) fn tabs(a: &mut App, ui: &Ui, r: Rect, sel: usize, right: &str) {
    let p = ui.painter();
    fill(p, r4(r.left(), r.top(), r.width(), 34.0), PAN);
    line(p, r.left(), r.top() + 33.0, r.width());
    let (s, x) = seg(
        ui,
        r.left() + 12.0,
        r.top() + 17.0,
        &[tr!("foldery", "folders"), tr!("typy plików", "file types"), tr!("duplikaty", "duplicates")],
        sel,
    );
    if let Some(i) = s {
        a.cmds.push(Cmd::Page([Page::Tree, Page::Types, Page::Dups][i]))
    }
    if w(right, 12.0) + x + 30.0 < r.right() {
        tr(p, r.right() - 12.0, r.top() + 17.0, right, DIM, 12.0);
    }
}
pub(crate) fn types(a: &mut App, ui: &Ui, r: Rect) {
    let d = a.cur();
    tabs(a, ui, r, 1, tr!("klik w typ podświetla go w drzewie", "click a type to highlight it in the tree"));
    a.want_types(d);
    let p = ui.painter().with_clip_rect(r);
    let b = cut(r, 34.0);
    let Some((_, _, ty, big)) = a.types.take().filter(|t| t.1 == d) else {
        t(
            &p,
            b.left() + 34.0,
            b.top() + 30.0,
            if a.trees.get(d as usize).is_some_and(|t| t.is_some()) {
                tr!("Liczę typy plików…", "Counting file types…")
            } else {
                tr!("Najpierw przeskanuj dysk.", "Scan a drive first.")
            },
            DIM,
            12.0,
        );
        return;
    };
    let x1 = (b.left() + b.width() * 0.4).round();
    let (l, g) = (Rect::from_min_max(b.min, pos2(x1, b.bottom())), Rect::from_min_max(pos2(x1 + 1.0, b.top()), b.max));
    fill(&p, r4(x1, b.top(), 1.0, b.height()), LN);
    fill(&p, r4(b.left(), b.top(), b.width(), 21.0), THEAD);
    line(&p, b.left(), b.top() + 20.0, b.width());
    let cy = b.top() + 10.0;
    let n = if l.width() > 520.0 { 20 } else { 8 };
    let c = [
        l.left() + 12.0,
        l.left() + l.width() * 0.3,
        l.left() + l.width() * 0.3 + n as f32 * 5.0 + 50.0,
        l.right() - 110.0,
        l.right() - 18.0,
    ];
    for (i, s) in [(0, tr!("Typ", "Type")), (1, tr!("Udział", "Share"))] {
        t(&p, c[i], cy, s, DIM, 11.0);
    }
    for (i, s) in [(3, tr!("Rozmiar ▾", "Size ▾")), (4, tr!("Pliki", "Files"))] {
        tr(&p, c[i], cy, s, DIM, 11.0);
    }
    t(
        &p,
        g.left() + 14.0,
        cy,
        &trf!("Największe pliki na {}", "Largest files on {}", a.disks[d as usize].letter()),
        DIM,
        11.0,
    );
    let total = ty.iter().map(|t| t.size).sum::<u64>().max(1) as f32;
    let top = ty.first().map_or(1, |t| t.size).max(1) as f32;
    let h = 19.0;
    let lb = cut(l, 21.0);
    let s = scroll(a, ui, lb, "types", ty.len() as f32 * h + 6.0);
    let q = p.with_clip_rect(lb);
    for (i, x) in ty.iter().enumerate().skip((s / h) as usize).take((lb.height() / h) as usize + 2) {
        let y = lb.top() + 2.0 + i as f32 * h - s;
        let re = ui.interact(
            r4(lb.left(), y, lb.width() - 10.0, h).intersect(lb),
            ui.scope_id().with(("ty", i)),
            Sense::click(),
        );
        re.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!(".{}, {}", x.ext, fmt_size(x.size))));
        if re.hovered() {
            fill(&q, re.rect, SOFT)
        }
        let cy = y + h / 2.0;
        let k = cat_color(x.cat);
        ic(&q, cat_icon(x.cat), c[0] + 6.0, cy, k, 1.0);
        tm(
            &q,
            c[0] + 22.0,
            cy,
            &if x.ext.is_empty() { tr!("bez rozszerzenia", "no extension").to_string() } else { format!(".{}", x.ext) },
            WH,
            12.0,
            c[1] - c[0] - 28.0,
        );
        bar(&q, c[1], cy, x.size as f32 / top, k, n, 10.0);
        tr(&q, c[2], cy, &px_core::fmt_dec(format!("{:.1}%", x.size as f32 / total * 100.0)), DIM, 12.0);
        tr(&q, c[3], cy, &fmt_size(x.size), WH, 12.0);
        tr(&q, c[4], cy, &fmt_num(x.files), DIM, 12.0);
        if re.clicked() && !x.ext.is_empty() {
            a.cmds.push(Cmd::Search(format!("ext:{}", x.ext)))
        }
    }
    if let Some(tree) = a.trees.get(d as usize).cloned().flatten() {
        let gb = cut(g, 21.0);
        let s = scroll(a, ui, gb, "big", big.len() as f32 * h + 6.0);
        let q = p.with_clip_rect(gb);
        let cs = gb.left() + gb.width() * 0.46;
        for (i, &id) in big.iter().enumerate().skip((s / h) as usize).take((gb.height() / h) as usize + 2) {
            let y = gb.top() + 2.0 + i as f32 * h - s;
            let n = tree.get(id);
            let re = ui.interact(
                r4(gb.left(), y, gb.width() - 10.0, h).intersect(gb),
                ui.scope_id().with(("bg", i)),
                Sense::click(),
            );
            let k = (d, RKey::Real(id));
            let label = || format!("{}, {}", tree.path(id), fmt_size(n.size));
            re.widget_info(|| WidgetInfo::labeled(Role::Button, !n.is_gone(), label()));
            if a.views.get(&d).is_some_and(|v| v.sel.contains(&k)) {
                fill(&q, re.rect, SELB)
            } else if re.hovered() {
                fill(&q, re.rect, SOFT)
            }
            let cy = y + h / 2.0;
            let nm = tree.name(id);
            let cat = px_tools::category(nm);
            ic(&q, cat_icon(cat), gb.left() + 20.0, cy, cat_color(cat), 1.0);
            tm(&q, gb.left() + 36.0, cy, nm, if n.is_gone() { GD } else { WH }, 12.0, cs - gb.left() - 120.0);
            tr(&q, cs, cy, &fmt_size(n.size), WH, 12.0);
            let dir = tree.path(n.parent);
            t(&q, cs + 16.0, cy, &tail(&short(&dir), ((gb.right() - cs - 34.0) / (12.0 * CW)) as usize), DIM, 12.0);
            if n.is_gone() {
                continue;
            }
            if re.clicked() {
                a.select(d, k)
            }
            if re.double_clicked() {
                a.cmds.push(Cmd::Reveal(k))
            }
            if re.secondary_clicked() {
                a.select(d, k);
                if let Some(q) = re.interact_pointer_pos() {
                    a.menu = Some(menu::row_menu(a, k, q, true))
                }
            }
        }
    }
    if a.types.is_none() {
        a.types = Some((a.rev, d, ty, big))
    }
}
