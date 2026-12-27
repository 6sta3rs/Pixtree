//! Rozdzielanie przenoszonych folderów na dyski.
mod rules;

pub use rules::*;

use super::*;
use crate::icons::Ic;
use crate::pages::plan::reveal;
use crate::panes;
use eframe::egui::{self, Color32, Rect, Sense, Ui};
use px_core::fmt_size;
use px_plan::{Kind, Op};

pub(crate) fn table(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let (l, s) = side(&p, r, 400.0f32.min(r.width() * 0.4));
    let mut ids: Vec<usize> = (0..a.plan.ops.len()).filter(|&i| a.plan.ops[i].kind == Kind::Move).collect();
    ids.sort_by_key(|&i| std::cmp::Reverse(op_size(a, i)));
    title(
        &p,
        l,
        None,
        &trf!(
            "Rozdziel {} {} na dyski",
            "Split {} {} across drives",
            ids.len(),
            trn!(ids.len() as u64, "element", "elementy", "elementów"; "item", "items")
        ),
        "",
    );
    let rules = !a.s.rules.is_empty() && !ids.is_empty();
    if button(
        ui,
        r4(l.right() - 212.0, l.top() + 5.0, 200.0, 24.0),
        tr!("Podziel według reguł", "Split by rules"),
        Some(Ic::Model),
        if rules { St::Plain } else { St::Off },
    ) {
        let new: Vec<(usize, String)> = ids
            .iter()
            .filter_map(|&i| {
                let c = class(a, &a.plan.ops[i].src)?;
                let d = &a.s.rules.iter().find(|r| r.0 == RULES[c] && !r.1.is_empty())?.1;
                Some((
                    i,
                    format!("{}\\{}", d.trim_end_matches('\\'), a.plan.ops[i].dst.rsplit('\\').next().unwrap_or("")),
                ))
            })
            .collect();
        a.edit_plan(|p| {
            for (i, d) in new {
                p.ops[i].dst = d
            }
            Ok(())
        });
    }
    // dyski do wyboru: wszystkie oprócz źródła
    let dd: Vec<u8> = (0..a.disks.len() as u8)
        .filter(|&d| !a.disks[d as usize].gone && a.disks[d as usize].d.root.len() <= 3)
        .collect();
    let bw = 40.0;
    let cx = [l.left() + 12.0, l.left() + l.width() * 0.46, l.left() + l.width() * 0.46 + 24.0];
    let cd = cx[2] + (dd.len() as f32) * (bw + 4.0) + 50.0 + 20.0;
    fill(&p, r4(l.left(), l.top() + 34.0, l.width(), 21.0), THEAD);
    line(&p, l.left(), l.top() + 54.0, l.width());
    let cy = l.top() + 44.0;
    t(&p, cx[0], cy, tr!("Skąd", "From"), DIM, 11.0);
    tr(&p, cx[1], cy, tr!("Rozmiar ▾", "Size ▾"), DIM, 11.0);
    t(&p, cx[2], cy, tr!("Dysk", "Drive"), DIM, 11.0);
    t(&p, cd, cy, tr!("Dokąd", "To"), DIM, 11.0);
    let b = cut(l, 55.0);
    let h = 22.0;
    let none = a.table_none.clone();
    let sc = scroll(a, ui, b, "table", (ids.len() + none.len()) as f32 * h + 40.0);
    let q = p.with_clip_rect(b);
    let mut y = b.top() + 3.0 - sc;
    let seg1 = |ui: &Ui, x: f32, cy: f32, l: &str, on: Option<Color32>, w0: f32, id: (usize, usize)| -> bool {
        let r = r4(x, cy - 8.0, w0, 17.0);
        let re = ui.interact(r.intersect(b), ui.scope_id().with(("tb", id)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on.is_some(), l));
        boxed(&q, r, on.unwrap_or(if re.hovered() { SOFT } else { BG }), on.unwrap_or(EDGE));
        tc(&q, r, l, if on.is_some() { HOV } else { DIM }, 11.0);
        re.clicked()
    };
    let roots = a.roots();
    for &i in &ids {
        if y > b.bottom() {
            break;
        }
        if y > b.top() - h {
            let o = a.plan.ops[i].clone();
            let to = disk_of(&roots, &a.trees, &o.dst).map(|d| d as u8);
            let from = disk_of(&roots, &a.trees, &o.src).map(|d| d as u8);
            let col = panes::disk_color(a, to);
            let cy = y + h / 2.0;
            let re = ui.interact(
                r4(l.left(), y, cx[2] - l.left() - 8.0, h).intersect(b),
                ui.scope_id().with(("tr", i)),
                Sense::CLICK,
            );
            if re.hovered() {
                fill(&q, r4(l.left(), y, l.width() - 10.0, h), SOFT)
            }
            ic(&q, Ic::Folder, cx[0] + 6.0, cy, col, 1.0);
            t(&q, cx[0] + 22.0, cy, &tail(&short(&o.src), ((cx[1] - cx[0] - 110.0) / (12.0 * CW)) as usize), WH, 12.0);
            tr(&q, cx[1], cy, &fmt_size(op_size(a, i)), WH, 12.0);
            for (j, &d) in dd.iter().enumerate() {
                let k = &a.disks[d as usize];
                let x = cx[2] + j as f32 * (bw + 4.0);
                if Some(d) == from {
                    t(&q, x + bw / 2.0 - 10.0, cy, tr!("tu", "here"), GD, 11.0);
                    continue;
                }
                if seg1(ui, x, cy, &k.letter()[..1], (to == Some(d)).then_some(col), bw, (i, j)) {
                    a.cmds.push(Cmd::SetDisk(i, k.d.root.clone()))
                }
            }
            if seg1(ui, cx[2] + dd.len() as f32 * (bw + 4.0), cy, tr!("brak", "none"), None, 46.0, (i, 99)) {
                a.table_none.push((o.src.clone(), op_size(a, i)));
                let s = o.src.clone();
                a.edit_plan(|p| {
                    p.remove(&s);
                    Ok(())
                });
                return;
            }
            tm(&q, cd, cy, &o.dst, col, 12.0, l.right() - cd - 16.0);
            if re.double_clicked() {
                reveal(a, &o.src)
            }
        }
        y += h;
    }
    for (n, (src, size)) in none.iter().enumerate() {
        let cy = y + h / 2.0;
        ic(&q, Ic::Folder, cx[0] + 6.0, cy, GREY, 1.0);
        t(&q, cx[0] + 22.0, cy, &tail(&short(src), ((cx[1] - cx[0] - 110.0) / (12.0 * CW)) as usize), DIM, 12.0);
        tr(&q, cx[1], cy, &fmt_size(*size), DIM, 12.0);
        let from = disk_of(&roots, &a.trees, src).map(|d| d as u8);
        for (j, &d) in dd.iter().enumerate() {
            if Some(d) == from {
                continue;
            }
            let root = a.disks[d as usize].d.root.clone();
            if seg1(ui, cx[2] + j as f32 * (bw + 4.0), cy, &root[..1], None, bw, (100_000 + n, j)) {
                let mut o = Op {
                    kind: Kind::Move,
                    src: src.clone(),
                    dst: format!("{root}{}", src.rsplit('\\').next().unwrap_or("")),
                    task: String::new(),
                };
                o.dst = on_disk(a, &o, &root);
                a.table_none.remove(n);
                a.edit_plan(|p| p.add(o));
                return;
            }
        }
        seg1(ui, cx[2] + dd.len() as f32 * (bw + 4.0), cy, tr!("brak", "none"), Some(BAR), 46.0, (100_000 + n, 99));
        t(&q, cd, cy, tr!("zostaje na miejscu", "stays in place"), DIM, 12.0);
        y += h;
    }
    if ids.is_empty() && none.is_empty() {
        t(
            &q,
            l.left() + 34.0,
            b.top() + 24.0,
            tr!("Najpierw dodaj foldery do planu przez Przenieś do.", "First add folders to the plan with Move to."),
            DIM,
            12.0,
        );
    }
    // prawa strona
    let (x, e) = (s.left() + 20.0, s.right() - 20.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, tr!("Dyski po planie", "Drives after the plan"), WH, 13.0);
    y += 28.0;
    for (i, d) in a.disks.iter().enumerate() {
        let m = a.ov.sum.get(i).copied().unwrap_or_default();
        if m == Sum::default() {
            continue;
        }
        let (now, _) = a.ov.free_after(i, d.d.free);
        tb(&p, x, y, &d.title(), WH, 12.0);
        let diff = now as i64 - d.d.free as i64;
        trb(
            &p,
            e,
            y,
            &format!("{}{}", if diff >= 0 { "−" } else { "+" }, fmt_size(diff.unsigned_abs())),
            if diff >= 0 { AD } else { panes::disk_color(a, Some(i as u8)) },
            12.0,
        );
        let n = ((e - x) / 5.0) as usize;
        let f = |v: u64| (n as f32 * (1.0 - v as f32 / d.d.total.max(1) as f32)).round() as usize;
        let (u0, u1) = (f(d.d.free).min(n), f(now).min(n));
        cells(&p, x, y + 18.0, 0, u0.min(u1), BAR, 10.0);
        cells(
            &p,
            x,
            y + 18.0,
            u0.min(u1),
            u0.max(u1),
            if u1 > u0 { panes::disk_color(a, Some(i as u8)) } else { AD.gamma_multiply(0.45) },
            10.0,
        );
        cells(&p, x, y + 18.0, u0.max(u1), n, OFF, 10.0);
        t(
            &p,
            x,
            y + 37.0,
            &trf!("wolne {} → {}", "free {} → {}", fmt_size(d.d.free), fmt_size(now)),
            if m.inn > d.d.free + m.out { RM } else { TX },
            12.0,
        );
        y += 66.0;
    }
    y += 8.0;
    tb(&p, x, y, tr!("Reguły podziału", "Split rules"), WH, 13.0);
    y += 26.0;
    for (i, n) in RULES.iter().enumerate() {
        let (name, def) = rule_text(i);
        t(&p, x, y, name, TX, 12.0);
        let at = a.s.rules.iter().position(|r| r.0 == *n);
        let v = at.map(|i| a.s.rules[i].1.clone());
        let c = r4(x + 130.0, y - 11.0, e - x - 160.0, 22.0);
        let re = ui.interact(c, ui.scope_id().with(("rule", i)), Sense::click());
        re.widget_info(|| {
            let to = v.as_deref().unwrap_or(tr!("wybierz folder…", "choose folder…"));
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name}: {to}"))
        });
        boxed(&p, c, if re.hovered() { SOFT } else { BG }, EDGE);
        tm(
            &p,
            c.left() + 8.0,
            y,
            &v.clone().map_or(tr!("wybierz folder…", "choose folder…").into(), |v| format!("→ {v}")),
            if v.is_some() { WH } else { DIM },
            12.0,
            c.width() - 14.0,
        );
        if re.clicked() {
            if let (None, Some(d)) = (at, dd.iter().find(|&&d| a.ov.targets.contains(&d))) {
                a.s.rules.push((n.to_string(), format!("{}{def}", a.disks[*d as usize].d.root)))
            }
            a.cmds.push(Cmd::PickDialog(Pick::Rule(i)))
        }
        if let Some(k) = at {
            let z = r4(e - 24.0, y - 11.0, 24.0, 22.0);
            let re = ui.interact(z, ui.scope_id().with(("rx", i)), Sense::click());
            let l = trf!("Usuń regułę: {name}", "Remove rule: {name}");
            re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l));
            ic(&p, Ic::Cross, z.center().x, y, if re.hovered() { WH } else { DIM }, 1.0);
            if re.clicked() {
                a.s.rules.remove(k);
            }
        }
        y += 28.0;
    }
    if button(
        ui,
        r4(x, s.bottom() - 92.0, e - x, 34.0),
        tr!("Przejrzyj plan", "Review plan"),
        Some(Ic::Move),
        if a.plan.ops.is_empty() { St::Off } else { St::Primary },
    ) {
        a.cmds.push(Cmd::Page(Page::Review))
    }
    if button(
        ui,
        r4(x, s.bottom() - 48.0, e - x, 28.0),
        tr!("Pokaż na dyskach", "Show on drives"),
        Some(Ic::Columns),
        St::Plain,
    ) {
        for d in a.ov.targets.clone() {
            if !a.shown().contains(&d) {
                a.cmds.push(Cmd::Toggle(d))
            }
        }
        a.cmds.push(Cmd::Page(Page::Tree))
    }
}
