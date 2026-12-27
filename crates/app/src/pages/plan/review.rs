//! Przegląd planu przed wykonaniem.
use super::*;
use crate::icons::Ic;
use crate::menu;
use eframe::egui::{Rect, Sense, Ui};
use px_core::fmt_size;
use px_plan::{Kind, Level};

pub(crate) fn review(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let (l, s) = side(&p, r, 400.0f32.min(r.width() * 0.42));
    let n = |k: Kind| a.plan.ops.iter().filter(|o| o.kind == k).count() as u64;
    let (mv, rm, rest) = (n(Kind::Move), n(Kind::Delete), n(Kind::Copy) + n(Kind::Rename) + n(Kind::NewDir));
    let mut what = vec![];
    if mv > 0 {
        what.push(format!("{mv} {}", trn!(mv, "przeniesienie", "przeniesienia", "przeniesień"; "move", "moves")))
    }
    if rm > 0 {
        what.push(format!("{rm} {}", trn!(rm, "usunięcie", "usunięcia", "usunięć"; "deletion", "deletions")))
    }
    if rest > 0 {
        what.push(format!(
            "{rest} {}",
            trn!(rest, "inna zmiana", "inne zmiany", "innych zmian"; "other change", "other changes")
        ))
    }
    let te = title(
        &p,
        l,
        None,
        &trf!(
            "Przegląd planu: {}",
            "Plan review: {}",
            if what.is_empty() { tr!("pusty", "empty").into() } else { what.join(", ") }
        ),
        "",
    );
    // ten sam plan jako drzewa obu dysków
    let (pick, _) = seg(ui, te + 24.0, l.top() + 17.0, &[tr!("Lista", "List"), tr!("Na dyskach", "On drives")], 0);
    if pick == Some(1) {
        a.show_plan();
        a.cmds.push(Cmd::Page(Page::Tree))
    }
    let mut order: Vec<usize> = (0..a.plan.ops.len()).collect();
    order.sort_by_key(|&i| (a.plan.ops[i].kind == Kind::Delete, std::cmp::Reverse(op_size(a, i))));
    let rows: Vec<_> = order
        .iter()
        .map(|&i| {
            let o = a.plan.ops[i].clone();
            let is = a.issues.iter().filter(|x| x.op == Some(i)).min_by_key(|x| x.level == Level::Warn);
            let (st, c, ic) = match is {
                Some(x) if x.level == Level::Error => (x.title.clone(), RM, Ic::Cross),
                Some(x) => (x.title.clone(), HIT, Ic::Warn),
                None if o.kind == Kind::Delete => (tr!("usuwane", "delete").into(), RM, Ic::Trash),
                None => (tr!("gotowy", "ready").into(), AD, Ic::Check),
            };
            (o, op_size(a, i), st, c, ic)
        })
        .collect();
    if rows.is_empty() {
        tm(
            &p,
            l.left() + 34.0,
            l.top() + 70.0,
            tr!("Plan jest pusty.", "The plan is empty."),
            WH,
            12.0,
            l.width() - 46.0,
        );
        tm(
            &p,
            l.left() + 34.0,
            l.top() + 90.0,
            tr!("W drzewie kliknij folder prawym przyciskiem.", "Right-click a folder in the tree."),
            DIM,
            12.0,
            l.width() - 46.0,
        );
    } else if let Some((i, rc)) = op_rows(a, ui, cut(l, 34.0), "rev", &rows) {
        let src = a.plan.ops[order[i]].src.clone();
        if rc {
            if let Some(k) = a.cx().at(&src) {
                let d = k.0;
                a.show(d);
                a.select(d, k);
                let at = ui.ctx().pointer_interact_pos().unwrap_or(l.center());
                a.menu = Some(menu::Menu::new(
                    at,
                    vec![
                        menu::act(Ic::Open, tr!("Pokaż w drzewie", "Show in tree"), "", Cmd::Reveal(k)),
                        menu::act(Ic::Undo, tr!("Wycofaj z planu", "Remove from plan"), "", Cmd::PlanRemove),
                    ],
                ))
            } else {
                let at = ui.ctx().pointer_interact_pos().unwrap_or(l.center());
                a.menu = Some(menu::Menu::new(
                    at,
                    vec![menu::act(Ic::Undo, tr!("Wycofaj z planu", "Remove from plan"), "", Cmd::PlanDrop(src))],
                ))
            }
        } else {
            reveal(a, &src)
        }
    }
    // prawa strona
    let (x, e) = (s.left() + 20.0, s.right() - 20.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, tr!("Po wykonaniu", "After running"), WH, 13.0);
    y += 26.0;
    for (i, d) in a.disks.iter().enumerate() {
        let q = a.ov.sum.get(i).copied().unwrap_or_default();
        if q == Sum::default() {
            continue;
        }
        let (now, full) = a.ov.free_after(i, d.d.free);
        let after = if a.s.permanent { full } else { now };
        t(&p, x, y, &trf!("{} wolne", "{} free", d.letter()), DIM, 12.0);
        trb(
            &p,
            e,
            y,
            &format!("{} → {}", fmt_size(d.d.free), fmt_size(after)),
            if q.inn > d.d.free + q.out { RM } else { WH },
            12.0,
        );
        y += 19.0;
        if !a.s.permanent && q.del > 0 {
            t(&p, x, y, tr!("po opróżnieniu Kosza", "after emptying Recycle Bin"), DIM, 12.0);
            tr(&p, e, y, &fmt_size(full), TX, 12.0);
            y += 19.0
        }
    }
    y += 12.0;
    let (er, wa) = a.count_issues();
    let foot = s.bottom() - 100.0;
    if er + wa > 0 {
        tb(
            &p,
            x,
            y,
            &if er > 0 {
                trf!("Błędy ({er}) i uwagi ({wa})", "Errors ({er}) and warnings ({wa})")
            } else {
                trf!("Uwagi ({wa})", "Warnings ({wa})")
            },
            WH,
            13.0,
        );
        // błędy blokują wykonanie: jednym kliknięciem wycofuje z planu wszystkie błędne pozycje (Ctrl+Z przywraca)
        let bad: Vec<String> = a
            .issues
            .iter()
            .filter(|i| i.level == Level::Error)
            .filter_map(|i| i.op.and_then(|o| a.plan.ops.get(o)).map(|o| o.src.clone()))
            .collect();
        if !bad.is_empty()
            && button(
                ui,
                r4(e - 150.0, y - 11.0, 150.0, 22.0),
                &trf!("Wycofaj błędne ({})", "Remove errors ({})", bad.len()),
                Some(Ic::Undo),
                St::Plain,
            )
        {
            a.cmds.push(Cmd::DropOps(bad))
        }
        y += 22.0;
        let room = ((foot - 200.0 - y) / 34.0).max(1.0) as usize;
        let mut is: Vec<_> = a.issues.iter().collect();
        is.sort_by_key(|i| i.level == Level::Warn);
        for i in is.iter().take(room) {
            let c = if i.level == Level::Error { RM } else { HIT };
            ic(&p, if i.level == Level::Error { Ic::Cross } else { Ic::Warn }, x + 6.0, y, c, 1.0);
            let name =
                i.op.and_then(|o| a.plan.ops.get(o)).map(|o| o.src.rsplit('\\').next().unwrap_or("").to_string());
            let src = i.op.and_then(|o| a.plan.ops.get(o)).map(|o| o.src.clone());
            // przycisk Wycofaj przy każdej pozycji z planu; reszta wiersza pokazuje ją w drzewie
            let w = if src.is_some() { 74.0 } else { 0.0 };
            tm(
                &p,
                x + 22.0,
                y,
                &name.map_or(i.title.clone(), |n| format!("{n}: {}", i.title)),
                WH,
                12.0,
                e - x - 26.0 - w,
            );
            tm(&p, x + 22.0, y + 15.0, &i.text, DIM, 11.0, e - x - 26.0 - w);
            if let Some(s) = &src {
                if button(ui, r4(e - 70.0, y - 3.0, 70.0, 22.0), tr!("Wycofaj", "Remove"), None, St::Plain) {
                    a.cmds.push(Cmd::DropOps(vec![s.clone()]))
                }
            }
            let re = ui
                .interact(r4(x, y - 9.0, e - x - w, 32.0), ui.scope_id().with(("iss", y as i32)), Sense::click())
                .on_hover_text(&i.text);
            re.widget_info(|| {
                eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Button, true, format!("{}: {}", i.title, i.text))
            });
            if re.clicked() {
                if let Some(o) = i.op {
                    a.cmds.push(a.cx().at(&a.plan.ops[o].src).map_or(Cmd::UnknownOp, Cmd::Reveal))
                }
            }
            y += 34.0;
        }
        if is.len() > room {
            t(&p, x + 22.0, y, &trf!("i {} więcej", "and {} more", is.len() - room), DIM, 11.0);
            y += 20.0
        }
        y += 8.0;
    }
    tb(&p, x, y, tr!("Sprawdzanie kopii", "Copy check"), WH, 13.0);
    if let (Some(i), _) =
        seg(ui, x, y + 26.0, &[tr!("suma kontrolna", "checksum"), tr!("rozmiar", "size")], !a.s.hash as usize)
    {
        a.s.hash = i == 0
    }
    t(
        &p,
        x,
        y + 50.0,
        tr!("Oryginał znika dopiero po sprawdzeniu kopii.", "The original goes only after the copy is verified."),
        DIM,
        11.0,
    );
    y += 78.0;
    tb(&p, x, y, tr!("Usuwane foldery", "Deleted folders"), WH, 13.0);
    if let (Some(i), _) = seg(
        ui,
        x,
        y + 26.0,
        &[tr!("do Kosza", "to Recycle Bin"), tr!("na stałe", "permanently")],
        a.s.permanent as usize,
    ) {
        a.s.permanent = i == 1
    }
    let del: u64 = a.ov.sum.iter().map(|s| s.del).sum();
    t(
        &p,
        x,
        y + 50.0,
        &if a.s.permanent {
            trf!("Najpierw zniknie {}, nieodwracalnie.", "{} will go first, with no way to undo.", fmt_size(del))
        } else {
            trf!(
                "W Koszu nadal zajmują {}, do opróżnienia.",
                "Still take {} in Recycle Bin until emptied.",
                fmt_size(del)
            )
        },
        if a.s.permanent { RM } else { DIM },
        11.0,
    );
    let go = !a.checking && !a.plan.ops.is_empty() && er == 0 && a.exec.as_ref().is_none_or(|e| e.report.is_some());
    if button(
        ui,
        r4(x, foot + 10.0, e - x, 34.0),
        if a.checking { tr!("Sprawdzam plan…", "Checking plan…") } else { tr!("Wykonaj plan", "Run plan") },
        Some(Ic::Move),
        if go { St::Primary } else { St::Off },
    ) {
        a.cmds.push(Cmd::Execute)
    }
    if button(ui, r4(x, foot + 54.0, e - x, 28.0), tr!("Wróć do edycji", "Back to editing"), Some(Ic::Undo), St::Plain)
    {
        a.show_plan();
        a.cmds.push(Cmd::Page(Page::Tree))
    }
}
