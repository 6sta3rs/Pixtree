//! Ustawienia: lista zakładek po lewej i wspólny wiersz z przełącznikiem.
mod agents;
mod ai;
mod deleting;
mod explorer;
mod lang;
mod scanning;
mod treemap;
mod updates;
mod view;

use super::*;
use crate::icons::Ic;
use eframe::egui::{self, Painter, Rect, Sense, Ui};

/// Zakładki po kolei: numer jest w `settings_tab` i w `Cmd::Settings`.
pub(crate) fn tabs() -> [(Ic, &'static str); 8] {
    [
        (Ic::Gear, tr!("Widok", "View")),
        (Ic::Flag, tr!("Język", "Language")),
        (Ic::Treemap, tr!("Treemapa", "Treemap")),
        (Ic::Scan, tr!("Skanowanie", "Scanning")),
        (Ic::Trash, tr!("Usuwanie", "Deleting")),
        (Ic::Agent, tr!("AI i agenci", "AI and agents")),
        (Ic::Refresh, tr!("Aktualizacje", "Updates")),
        (Ic::Archive, tr!("Menu Windows", "Windows menu")),
    ]
}
pub(super) fn settings(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let l = r4(r.left(), r.top(), 230.0, r.height());
    fill(&p, l, PAN);
    fill(&p, r4(l.right(), r.top(), 1.0, r.height()), LN);
    if button(ui, r4(l.left() + 12.0, r.top() + 12.0, 206.0, 26.0), tr!("Wróć", "Back"), Some(Ic::Undo), St::Plain) {
        a.cmds.push(Cmd::Back)
    }
    tc(&p, r4(l.left(), r.top() + 42.0, 230.0, 20.0), tr!("albo klawisz Esc", "or press Esc"), DIM, 11.0);
    for (i, (ico, n)) in tabs().iter().enumerate() {
        let c = r4(l.left() + 8.0, r.top() + 72.0 + i as f32 * 28.0, 214.0, 26.0);
        let re = ui.interact(c, ui.scope_id().with(("st", i)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *n));
        let on = a.settings_tab == i as u8;
        if on || re.hovered() {
            p.rect_filled(c, 3.0, if on { SELB } else { SOFT });
        }
        ic(&p, *ico, c.left() + 20.0, c.center().y, if on { WH } else { DIM }, 1.0);
        t(&p, c.left() + 38.0, c.center().y, n, if on { WH } else { TX }, 12.0);
        if re.clicked() {
            a.settings_tab = i as u8
        }
    }
    let x = l.right() + 32.0;
    let e = r.right() - 32.0;
    let y = r.top() + 24.0;
    match a.settings_tab {
        0 => view::tab(a, ui, &p, x, e, y),
        1 => lang::tab(a, ui, &p, x, e, y),
        2 => treemap::tab(a, ui, &p, x, e, y),
        3 => scanning::tab(a, ui, &p, x, e, y),
        4 => deleting::tab(a, ui, &p, x, e, y),
        6 => updates::tab(a, ui, &p, x, e, y),
        7 => explorer::tab(a, ui, &p, x, e, y),
        _ => {
            let y = ai::section(a, ui, &p, x, e, y);
            agents::tab(a, ui, &p, x, e, y)
        }
    }
}
/// Nazwa, opis i przełącznik; zwraca wybraną teraz pozycję.
fn options<'a>(
    p: &'a Painter,
    x: f32,
    e: f32,
) -> impl Fn(&Ui, &mut f32, &str, &str, &[&str], usize) -> Option<usize> + 'a {
    move |ui: &Ui, y: &mut f32, n: &str, s: &str, o: &[&str], v: usize| -> Option<usize> {
        tb(p, x, *y + 10.0, n, WH, 12.0);
        t(p, x, *y + 27.0, s, DIM, 11.0);
        // w wąskim oknie przełącznik ustępuje opisowi
        let sx = (x + 430.0f32.min((e - x) * 0.45)).max(x + w(n, 12.0).max(w(s, 11.0)) + 16.0);
        let k = seg(ui, sx, *y + 18.0, o, v).0;
        line(p, x, *y + 43.0, e - x);
        *y += 50.0;
        k
    }
}
