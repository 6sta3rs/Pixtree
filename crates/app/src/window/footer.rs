//! Stopka: przełączniki widoków i podpowiedź albo ścieżka.
use super::*;
use crate::icons::Ic;
use crate::{commands::AiCmd, menu, panes};
use eframe::egui::{self, Rect, Sense, Ui};

pub(crate) fn footer(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter();
    let y = r.bottom() - FOOT;
    fill(p, r4(r.left(), y, r.width(), FOOT), PAN);
    line(p, r.left(), y, r.width());
    let cy = y + 12.5;
    let mut x = r.right() - 12.0;
    let page = a.page;
    let np = a.outside().count();
    let mut all = vec![
        (
            "Plan".to_string(),
            Ic::Panel,
            page == Page::Tree && a.s.plan_open && !a.map_full
                || matches!(page, Page::Review | Page::Exec | Page::Result | Page::Table),
            Cmd::PlanPanel,
        ),
        (tr!("Treemapa", "Treemap").into(), Ic::Treemap, page == Page::Tree && a.s.map_open, Cmd::Map),
        (tr!("Kolumny", "Columns").into(), Ic::Columns, page == Page::Tree && a.shown().len() > 1, Cmd::Columns),
        (
            tr!("Struktura", "Structure").into(),
            Ic::Model,
            page == Page::Struct,
            Cmd::Page(if page == Page::Struct { Page::Tree } else { Page::Struct }),
        ),
        (tr!("Zapytaj AI", "Ask AI").into(), Ic::Agent, a.chat_shown(), Cmd::Ai(AiCmd::Chat(None))),
    ];
    // tylko cudze propozycje: te z rozmowy są w rozmowie
    if np > 0 {
        all.push((trf!("Propozycje {np}", "Proposals {np}"), Ic::Check, a.agents_open, Cmd::Agents))
    }
    for (l, i, on, c) in all {
        let bw = w(&l, 12.0) + 34.0;
        let b = r4(x - bw, y + 2.0, bw, 20.0);
        let re = ui.interact(b, ui.scope_id().with(("ft", i as u8)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &l));
        if on || re.hovered() {
            p.rect_filled(b, 3.0, if on { SELB } else { SOFT });
        }
        let c2 = if i == Ic::Check {
            HIT
        } else if on || re.hovered() {
            WH
        } else {
            DIM
        };
        ic(p, i, b.left() + 13.0, cy, c2, 1.0);
        t(p, b.left() + 25.0, cy, &l, c2, 12.0);
        if re.clicked() {
            a.cmds.push(c)
        }
        x -= bw + 4.0;
    }
    let room = x - 24.0;
    if let Some(n) = &a.del_now {
        let q = a.del_queue.len();
        let l = format!(
            "{} {} · {} s{}",
            if n.forever {
                tr!("Usuwam na stałe:", "Deleting permanently:")
            } else {
                tr!("Przenoszę do Kosza:", "Moving to Recycle Bin:")
            },
            n.label,
            n.at.elapsed().as_secs(),
            if q > 0 { trf!(" · w kolejce {q}", " · {q} queued") } else { String::new() }
        );
        ic(p, Ic::Trash, 20.0, cy, RM, 1.0);
        tm(p, 32.0, cy, &l, RM, 12.0, room - 20.0);
        return;
    }
    if let Some(d) = a.shown().into_iter().find(|&d| a.disks[d as usize].job.as_ref().is_some_and(|j| !j.load)) {
        let c = a.disks[d as usize].job.as_ref().unwrap().p.current.lock().unwrap().clone();
        let l = tr!("Czytam: ", "Reading: ");
        t(p, 12.0, cy, &format!("{l}{}", tail(&c, (room / (12.0 * CW)) as usize - l.len())), TX, 12.0);
        return;
    }
    if page == Page::Tree && a.hover.is_none() && a.hits.as_ref().is_some_and(|h| h.list.is_empty()) {
        let f = menu::find(a, &a.query).into_iter().find(|f| menu::by_enter(&f.cmd));
        let esc = tr!("Esc: zamknij szukanie", "Esc: close search");
        tm(p, 12.0, cy, &f.map_or(esc.into(), |f| format!("Enter: {}   {esc}", f.label)), DIM, 12.0, room);
        return;
    }
    // panel planu widać tylko w drzewie, a zlecony start może ruszyć z każdej strony
    if let Some(l) = a.waiting.as_ref().and_then(|_| a.held_up()).filter(|_| page != Page::Review) {
        ic(p, Ic::Pause, 20.0, cy, HIT, 1.0);
        tm(p, 32.0, cy, &format!("Plan: {l}"), HIT, 12.0, room - 20.0);
        return;
    }
    let hint = match page {
        Page::Tree if !a.query.is_empty() && a.hover.is_none() => Some(tr!(
            "Enter: pierwsze trafienie   Spacja: zaznacz   Esc: zamknij szukanie",
            "Enter: first match   Space: select   Esc: close search"
        )),
        Page::Tree if a.map_full && a.hover.is_none() => Some(tr!(
            "Dwuklik: wejdź   Backspace: wyżej   Kółko: przybliż   Przeciągnij: zaznacz ramką",
            "Double-click: open   Backspace: up   Wheel: zoom   Drag: box select"
        )),
        Page::Struct if a.hover.is_none() => Some(tr!(
            "Przeciągnij, żeby przenieść   F2: zmień nazwę   Ctrl+N: nowy folder   Del: usuń w planie",
            "Drag to move   F2: rename   Ctrl+N: new folder   Del: delete in plan"
        )),
        Page::Review => Some(tr!(
            "Dwuklik pokazuje pozycję w drzewie, prawy przycisk wycofuje ją z planu",
            "Double-click shows the item in the tree, right-click removes it from the plan"
        )),
        Page::Exec => Some(tr!(
            "Oryginały są usuwane dopiero po sprawdzeniu kopii",
            "Originals are removed only after the copy is verified"
        )),
        Page::Result => Some(tr!(
            "Raport jest w Historii. Cofnięcie przenosi foldery z powrotem",
            "The report is in History. Undo moves the folders back"
        )),
        Page::History => Some(tr!(
            "Historia obejmuje tylko zmiany zrobione w pixtree",
            "History only covers changes made in pixtree"
        )),
        Page::Types | Page::Dups => Some(tr!("~ oznacza Twój folder użytkownika", "~ means your user folder")),
        Page::Table => Some(tr!(
            "Litera wybiera dysk, brak zostawia folder na miejscu",
            "A letter picks the drive, none leaves the folder in place"
        )),
        Page::Bench => Some(if a.bench.is_some() {
            tr!("Esc zatrzymuje test", "Esc stops the test")
        } else {
            tr!(
                "Wartości są zmierzone przez pixtree na Twoich dyskach",
                "Values were measured by pixtree on your drives"
            )
        }),
        _ => None,
    };
    if let Some(h) = hint {
        tm(p, 12.0, cy, h, DIM, 12.0, room);
        return;
    }
    let k = a
        .hover
        .or_else(|| a.views.get(&a.focus).and_then(|v| v.active))
        .filter(|k| a.trees.get(k.0 as usize).is_some_and(|t| t.is_some()));
    let Some(k) = k else { return };
    let cx = a.cx();
    let here = cx.path(k);
    let (from, arrow, to, c) = match k.1 {
        RKey::Real(i) => match cx.planned(k.0, i) {
            Some(t) => {
                let d = a.ov.op_of(cx.tree(k.0), k.0, i).and_then(|o| a.ov.dst.get(&o.0).copied());
                (here, "→", t, panes::disk_color(a, d))
            }
            None => (here, "", String::new(), TX),
        },
        _ => match cx.real(k) {
            Some((d, i)) => (here, "←", cx.tree(d).path(i), panes::disk_color(a, Some(k.0))),
            None => (here, "", tr!("nowy folder w planie", "new folder in the plan").into(), AD),
        },
    };
    let half = if to.is_empty() { room } else { (room * 0.5).max(room - w(&to, 12.0) - 40.0) };
    let x = t(p, 12.0, cy, &tail(&from, (half / (12.0 * CW)) as usize), WH, 12.0);
    let x = t(p, x + 14.0, cy, arrow, DIM, 12.0);
    t(p, x + 14.0, cy, &tail(&to, ((room - x) / (12.0 * CW)).max(0.0) as usize), c, 12.0);
}
