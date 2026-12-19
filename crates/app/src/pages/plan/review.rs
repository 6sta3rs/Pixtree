//! Przegląd planu przed wykonaniem.
use super::*;
use crate::icons::Ic;
use crate::menu;
use eframe::egui::{Rect, Sense, Ui};
use px_core::{fmt_size, plural};
use px_plan::{Kind, Level};

pub(crate) fn review(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let (l, s) = side(&p, r, 400.0f32.min(r.width() * 0.42));
    let n = |k: Kind| a.plan.ops.iter().filter(|o| o.kind == k).count() as u64;
    let (mv, rm, rest) = (n(Kind::Move), n(Kind::Delete), n(Kind::Copy) + n(Kind::Rename) + n(Kind::NewDir));
    let mut what = vec![];
    if mv > 0 {
        what.push(format!("{mv} {}", plural(mv, "przeniesienie", "przeniesienia", "przeniesień")))
    }
    if rm > 0 {
        what.push(format!("{rm} {}", plural(rm, "usunięcie", "usunięcia", "usunięć")))
    }
    if rest > 0 {
        what.push(format!("{rest} {}", plural(rest, "inna zmiana", "inne zmiany", "innych zmian")))
    }
    title(
        &p,
        l,
        None,
        &format!("Przegląd planu: {}", if what.is_empty() { "pusty".into() } else { what.join(", ") }),
        "",
    );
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
                None if o.kind == Kind::Delete => ("usuwane".into(), RM, Ic::Trash),
                None => ("gotowy".into(), AD, Ic::Check),
            };
            (o, op_size(a, i), st, c, ic)
        })
        .collect();
    if rows.is_empty() {
        tm(&p, l.left() + 34.0, l.top() + 70.0, "Plan jest pusty.", WH, 12.0, l.width() - 46.0);
        tm(
            &p,
            l.left() + 34.0,
            l.top() + 90.0,
            "W drzewie kliknij folder prawym przyciskiem.",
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
                        menu::act(Ic::Open, "Pokaż w drzewie", "", Cmd::Reveal(k)),
                        menu::act(Ic::Undo, "Wycofaj z planu", "", Cmd::PlanRemove),
                    ],
                ))
            } else {
                let at = ui.ctx().pointer_interact_pos().unwrap_or(l.center());
                a.menu = Some(menu::Menu::new(at, vec![menu::act(Ic::Undo, "Wycofaj z planu", "", Cmd::PlanDrop(src))]))
            }
        } else {
            reveal(a, &src)
        }
    }
    // prawa strona
    let (x, e) = (s.left() + 20.0, s.right() - 20.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, "Po wykonaniu", WH, 13.0);
    y += 26.0;
    for (i, d) in a.disks.iter().enumerate() {
        let q = a.ov.sum.get(i).copied().unwrap_or_default();
        if q == Sum::default() {
            continue;
        }
        let (now, full) = a.ov.free_after(i, d.d.free);
        let after = if a.s.permanent { full } else { now };
        t(&p, x, y, &format!("{} wolne", d.letter()), DIM, 12.0);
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
            t(&p, x, y, "po opróżnieniu Kosza", DIM, 12.0);
            tr(&p, e, y, &fmt_size(full), TX, 12.0);
            y += 19.0
        }
    }
    y += 12.0;
    let (er, wa) = a.count_issues();
    let foot = s.bottom() - 100.0;
    if er + wa > 0 {
        tb(&p, x, y, &if er > 0 { format!("Błędy ({er}) i uwagi ({wa})") } else { format!("Uwagi ({wa})") }, WH, 13.0);
        y += 22.0;
        let room = ((foot - 200.0 - y) / 34.0).max(1.0) as usize;
        let mut is: Vec<_> = a.issues.iter().collect();
        is.sort_by_key(|i| i.level == Level::Warn);
        for i in is.iter().take(room) {
            let c = if i.level == Level::Error { RM } else { HIT };
            ic(&p, if i.level == Level::Error { Ic::Cross } else { Ic::Warn }, x + 6.0, y, c, 1.0);
            let name =
                i.op.and_then(|o| a.plan.ops.get(o)).map(|o| o.src.rsplit('\\').next().unwrap_or("").to_string());
            tm(&p, x + 22.0, y, &name.map_or(i.title.clone(), |n| format!("{n}: {}", i.title)), WH, 12.0, e - x - 22.0);
            tm(&p, x + 22.0, y + 15.0, &i.text, DIM, 11.0, e - x - 22.0);
            let re = ui
                .interact(r4(x, y - 9.0, e - x, 32.0), ui.scope_id().with(("iss", y as i32)), Sense::click())
                .on_hover_text(&i.text);
            if re.clicked() {
                if let Some(o) = i.op {
                    a.cmds.push(a.cx().at(&a.plan.ops[o].src).map_or(Cmd::UnknownOp, Cmd::Reveal))
                }
            }
            y += 34.0;
        }
        if is.len() > room {
            t(&p, x + 22.0, y, &format!("i {} więcej", is.len() - room), DIM, 11.0);
            y += 20.0
        }
        y += 8.0;
    }
    tb(&p, x, y, "Sprawdzanie kopii", WH, 13.0);
    if let (Some(i), _) = seg(ui, x, y + 26.0, &["suma kontrolna", "rozmiar"], !a.s.hash as usize) {
        a.s.hash = i == 0
    }
    t(&p, x, y + 50.0, "Oryginał znika dopiero po sprawdzeniu kopii.", DIM, 11.0);
    y += 78.0;
    tb(&p, x, y, "Usuwane foldery", WH, 13.0);
    if let (Some(i), _) = seg(ui, x, y + 26.0, &["do Kosza", "na stałe"], a.s.permanent as usize) {
        a.s.permanent = i == 1
    }
    let del: u64 = a.ov.sum.iter().map(|s| s.del).sum();
    t(
        &p,
        x,
        y + 50.0,
        &if a.s.permanent {
            format!("{} zniknie bez możliwości cofnięcia.", fmt_size(del))
        } else {
            format!("W Koszu nadal zajmują {}, do opróżnienia.", fmt_size(del))
        },
        if a.s.permanent { RM } else { DIM },
        11.0,
    );
    let go = !a.checking && !a.plan.ops.is_empty() && er == 0 && a.exec.as_ref().is_none_or(|e| e.report.is_some());
    if button(
        ui,
        r4(x, foot + 10.0, e - x, 34.0),
        if a.checking { "Sprawdzam plan…" } else { "Wykonaj plan" },
        Some(Ic::Move),
        if go { St::Primary } else { St::Off },
    ) {
        a.cmds.push(Cmd::Execute)
    }
    if button(ui, r4(x, foot + 54.0, e - x, 28.0), "Wróć do edycji", Some(Ic::Undo), St::Plain) {
        a.cmds.push(Cmd::Page(Page::Tree))
    }
}
