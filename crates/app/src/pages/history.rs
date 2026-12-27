//! Historia zmian z cofaniem.
use super::*;
use crate::icons::Ic;
use eframe::egui::{Rect, Ui};
use px_core::fmt_size;

pub(crate) fn history(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    title(
        &p,
        r,
        Some(Ic::Undo),
        tr!("Historia", "History"),
        tr!("co program zrobił na dyskach", "what the program did on your drives"),
    );
    let w0 = r.width();
    let c = [12.0, 170.0, 290.0, w0 * 0.69, w0 * 0.7 + 10.0].map(|x| x + r.left());
    let y = r.top() + 44.0;
    for (i, l) in [tr!("Kiedy", "When"), tr!("Kto", "Who"), tr!("Co", "What")].iter().enumerate() {
        t(&p, c[i], y, l, DIM, 11.0);
    }
    tr(&p, c[3], y, tr!("Zwolnione", "Freed"), DIM, 11.0);
    t(&p, c[4], y, tr!("Cofanie", "Undo"), DIM, 11.0);
    line(&p, r.left(), r.top() + 54.0, w0);
    let b = cut(r, 55.0);
    let h: Vec<_> = {
        let mut v = a.hist.clone();
        v.sort_by_key(|e| std::cmp::Reverse(e.id));
        v
    };
    if h.is_empty() {
        t(
            &p,
            r.left() + 34.0,
            b.top() + 30.0,
            tr!(
                "Jeszcze nic tu nie ma. Wpis pojawi się po pierwszej zmianie.",
                "Nothing here yet. An entry appears after the first change."
            ),
            DIM,
            12.0,
        );
        return;
    }
    let s = scroll(a, ui, b, "hist", h.len() as f32 * 34.0);
    let p = p.with_clip_rect(b);
    for (i, e) in h.iter().enumerate() {
        let y = b.top() + i as f32 * 34.0 - s;
        if y > b.bottom() || y < b.top() - 34.0 {
            continue;
        }
        let cy = y + 17.0;
        t(&p, c[0], cy, &when(e.when), TX, 12.0);
        // w dzienniku zostaje "Ty"/"You" z języka, w którym zrobiono zmianę
        let who = match e.who.as_str() {
            "Ty" | "You" => tr!("Ty", "You"),
            w => crate::panels::agent_name(w),
        };
        t(&p, c[1], cy, &elide(who, 12.0, 112.0), TX, 12.0);
        let tx = e.text.replace(&home(), "~");
        let (head, rest) = tx.split_once(": ").unwrap_or(("", &tx));
        let v: Vec<&str> = rest.split(" -> ").collect();
        let max = (((c[3] - c[2] - 90.0) / w("0", 12.0)) as usize)
            .saturating_sub(head.chars().count() + 2 + (v.len() - 1) * 3)
            / v.len();
        let v: Vec<String> = v.iter().map(|x| tail(x, max)).collect(); // koniec ścieżki mówi więcej niż początek
        tm(
            &p,
            c[2],
            cy,
            &if head.is_empty() { v.join(" → ") } else { format!("{head}: {}", v.join(" → ")) },
            WH,
            12.0,
            c[3] - c[2] - 90.0,
        );
        tr(&p, c[3], cy, &if e.freed > 0 { fmt_size(e.freed) } else { "–".into() }, TX, 12.0);
        match &e.undo {
            px_plan::Undo::Steps(_) | px_plan::Undo::MoveBack(_) | px_plan::Undo::Restore(_) => {
                if button(
                    ui,
                    r4(c[4], y + 5.0, 106.0, 24.0),
                    if match &e.undo {
                        px_plan::Undo::Steps(v) => v.iter().all(|s| matches!(s, px_plan::Step::Bin(..))),
                        u => matches!(u, px_plan::Undo::Restore(_)),
                    } {
                        tr!("Przywróć", "Restore")
                    } else {
                        tr!("Cofnij", "Undo")
                    },
                    Some(Ic::Undo),
                    St::Plain,
                ) {
                    a.cmds.push(Cmd::HistUndo(e.id))
                }
            }
            u => {
                t(
                    &p,
                    c[4],
                    cy,
                    match u {
                        px_plan::Undo::Impossible => tr!("nie da się cofnąć", "can't undo"),
                        px_plan::Undo::Undone => tr!("cofnięte", "undone"),
                        _ => tr!("nic do cofnięcia", "nothing to undo"),
                    },
                    DIM,
                    12.0,
                );
            }
        }
        line(&p, r.left(), y + 33.0, w0);
    }
}
