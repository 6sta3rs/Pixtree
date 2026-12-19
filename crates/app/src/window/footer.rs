//! Stopka: przełączniki widoków i podpowiedź albo ścieżka.
use super::*;
use crate::icons::Ic;
use crate::panes;
use eframe::egui::{self, Rect, Sense, Ui};

pub(crate) fn footer(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter();
    let y = r.bottom() - FOOT;
    fill(p, r4(r.left(), y, r.width(), FOOT), PAN);
    line(p, r.left(), y, r.width());
    let cy = y + 12.5;
    let mut x = r.right() - 12.0;
    let page = a.page;
    let np = a.props.len();
    for (l, i, on, c) in [
        (
            "Plan".to_string(),
            Ic::Panel,
            page == Page::Tree && a.s.plan_open && !a.map_full
                || matches!(page, Page::Review | Page::Exec | Page::Result | Page::Table),
            Cmd::PlanPanel,
        ),
        ("Treemapa".into(), Ic::Treemap, page == Page::Tree && a.s.map_open, Cmd::Map),
        ("Kolumny".into(), Ic::Columns, page == Page::Tree && a.shown().len() > 1, Cmd::Columns),
        (
            "Struktura".into(),
            Ic::Model,
            page == Page::Struct,
            Cmd::Page(if page == Page::Struct { Page::Tree } else { Page::Struct }),
        ),
        (if np > 0 { format!("Agenci {np}") } else { "Agenci".into() }, Ic::Agent, a.agents_open, Cmd::Agents),
    ] {
        let bw = w(&l, 12.0) + 34.0;
        let b = r4(x - bw, y + 2.0, bw, 20.0);
        let re = ui.interact(b, ui.scope_id().with(("ft", i as u8)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &l));
        if on || re.hovered() {
            p.rect_filled(b, 3.0, if on { SELB } else { SOFT });
        }
        let c2 = if np > 0 && i == Ic::Agent {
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
    if let Some(d) = a.shown().into_iter().find(|&d| a.disks[d as usize].job.as_ref().is_some_and(|j| !j.load)) {
        let c = a.disks[d as usize].job.as_ref().unwrap().p.current.lock().unwrap().clone();
        t(p, 12.0, cy, &format!("Czytam: {}", tail(&c, (room / (12.0 * CW)) as usize - 8)), TX, 12.0);
        return;
    }
    let hint = match page {
        Page::Tree if !a.query.is_empty() && a.hover.is_none() => {
            Some("Enter: pierwsze trafienie   Spacja: zaznacz   Esc: zamknij szukanie")
        }
        Page::Tree if a.map_full && a.hover.is_none() => {
            Some("Dwuklik: wejdź   Backspace: wyżej   Kółko: przybliż   Przeciągnij: zaznacz ramką")
        }
        Page::Struct if a.hover.is_none() => {
            Some("Przeciągnij, żeby przenieść   F2: zmień nazwę   Ctrl+N: nowy folder   Del: usuń w planie")
        }
        Page::Review => Some("Dwuklik pokazuje pozycję w drzewie, prawy przycisk wycofuje ją z planu"),
        Page::Exec => Some("Oryginały są usuwane dopiero po sprawdzeniu kopii"),
        Page::Result => Some("Raport jest w Historii. Cofnięcie przenosi foldery z powrotem"),
        Page::History => Some("Historia obejmuje tylko zmiany zrobione w pixtree"),
        Page::Types | Page::Dups => Some("~ oznacza Twój folder użytkownika"),
        Page::Table => Some("Litera wybiera dysk, brak zostawia folder na miejscu"),
        Page::Bench => Some(if a.bench.is_some() {
            "Esc zatrzymuje test"
        } else {
            "Wartości są zmierzone przez pixtree na Twoich dyskach"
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
            None => (here, "", "nowy folder w planie".into(), AD),
        },
    };
    let half = if to.is_empty() { room } else { (room * 0.5).max(room - w(&to, 12.0) - 40.0) };
    let x = t(p, 12.0, cy, &tail(&from, (half / (12.0 * CW)) as usize), WH, 12.0);
    let x = t(p, x + 14.0, cy, arrow, DIM, 12.0);
    t(p, x + 14.0, cy, &tail(&to, ((room - x) / (12.0 * CW)).max(0.0) as usize), c, 12.0);
}
