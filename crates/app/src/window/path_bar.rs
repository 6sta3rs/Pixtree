//! Ścieżka do klikania i pole szukania.
use super::*;
use crate::{icons::Ic, menu};
use eframe::egui::{self, vec2, Margin, Rect, Sense, TextEdit, Ui};
use px_core::ROOT;

pub(crate) fn path_bar(a: &mut App, ui: &mut Ui, r: Rect) {
    let p = &ui.painter().clone();
    line(p, r.left(), TOP - 1.0, r.width());
    let cy = 107.0;
    let sw = 360.0f32.min(r.width() * 0.34);
    let s = r4(r.right() - sw - 12.0, 96.0, sw, 23.0);
    let room_end = plans_button(a, ui, p, s.left() - 40.0, cy);
    // ścieżka: każdy człon klikalny
    let k =
        a.views.get(&a.focus).and_then(|v| v.active).filter(|k| a.trees.get(k.0 as usize).is_some_and(|t| t.is_some()));
    if let Some(k) = k {
        let cx = a.cx();
        let mut chain = vec![k];
        let mut q = cx.parent(k);
        while let Some(x) = q {
            chain.push(x);
            q = cx.parent(x)
        }
        chain.reverse();
        let names: Vec<String> = chain
            .iter()
            .map(|&k| {
                let n = cx.name(k);
                if k.1 == RKey::Real(ROOT) {
                    tail(&n, 40)
                } else {
                    n
                }
            })
            .collect();
        let room = room_end - 22.0;
        let wide = |from: usize| names[from..].iter().map(|n| w(n, 12.0) + 21.0).sum::<f32>();
        let mut from = 0;
        while from + 1 < names.len() && wide(from) > room - if from > 0 { 24.0 } else { 0.0 } {
            from += 1
        }
        let mut x = 12.0;
        if from > 0 {
            x = t(p, x, cy, "… ", DIM, 12.0)
        }
        for i in from..names.len() {
            let last = i + 1 == names.len();
            let nm = elide(&names[i], 12.0, room - x);
            let re = ui.interact(r4(x, 96.0, w(&nm, 12.0), 22.0), ui.scope_id().with(("crumb", i)), Sense::click());
            re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &names[i]));
            x = t(p, x, cy, &nm, if last || re.hovered() { WH } else { DIM }, 12.0);
            if re.clicked() {
                let k = chain[i];
                let v = a.focus;
                // na płaskiej liście trafień nie ma folderów nadrzędnych
                if v < ST_L {
                    a.qmode = 0
                }
                a.select(v, k);
                a.open_to(v, k)
            }
            if !last {
                x = t(p, x + 7.0, cy, "›", GD, 12.0) + 7.0
            }
        }
    }
    // szukanie
    let on = !a.query.is_empty();
    boxed(
        p,
        s,
        PAN,
        if a.qerr.is_some() {
            RM
        } else if on {
            HIT
        } else {
            EDGE
        },
    );
    ic(p, Ic::Search, s.left() + 14.0, cy, if on { HIT } else { DIM }, 1.0);
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(s).id_salt("search"));
    let e = ui2.put(
        Rect::from_min_max(s.min + vec2(28.0, 2.0), s.max - vec2(58.0, 2.0)),
        TextEdit::singleline(&mut a.query)
            .id(egui::Id::unique("q"))
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .font(egui::FontId::monospace(12.0))
            .text_color(WH)
            .desired_width(sw - 90.0)
            .align(egui::Align2::LEFT_CENTER)
            .hint_text(
                egui::RichText::new(tr!("Szukaj plików i funkcji", "Find files and functions")).monospace().size(12.0),
            ),
    );
    let e = e.accessible_name(tr!("Szukaj plików i funkcji", "Find files and functions"));
    if std::mem::take(&mut a.qfocus) {
        e.request_focus()
    }
    if e.changed() {
        a.qenter = false
    }
    if e.has_focus() && a.page != Page::Tree && on {
        a.page = Page::Tree
    }
    if e.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        // fokus zostaje w polu od razu: Enter z następnej klatki nie może trafić w wiersz drzewa
        a.qenter = on;
        e.request_focus()
    }
    enter(a);
    if on {
        let b = r4(s.right() - 24.0, s.top(), 24.0, s.height());
        let re = ui.interact(b, ui.scope_id().with("qx"), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Wyczyść szukanie", "Clear search")));
        ic(p, Ic::Cross, b.center().x, cy, if re.hovered() { WH } else { DIM }, 1.0);
        if re.clicked() {
            a.end_search()
        }
    } else {
        tr(p, s.right() - 10.0, cy, "Ctrl+F", DIM, 11.0);
    }
}
/// Flaga z liczbą planów, a gdy plan jest otwarty: jego nazwa przed nią. Zwraca, gdzie kończy się miejsce na ścieżkę.
fn plans_button(a: &mut App, ui: &Ui, p: &egui::Painter, x: f32, cy: f32) -> f32 {
    let b = r4(x, 96.0, 32.0, 23.0);
    let re = ui.interact(b, ui.scope_id().with("plans"), Sense::click());
    re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Plany", "Plans")));
    let on = a.plans_open;
    boxed(p, b, if on || re.hovered() { SELB } else { BG }, if on { WH } else { EDGE });
    let cur = a.lib.current().map(|e| (e.name.clone(), FLAGS[e.color as usize % 8]));
    let c = cur.as_ref().map_or(if re.hovered() || on { WH } else { TX }, |c| c.1);
    ic(p, Ic::Flag, b.left() + 12.0, cy, c, 1.0);
    t(p, b.left() + 21.0, cy - 3.0, &a.lib.list.len().to_string(), DIM, 10.0);
    if re.clicked() {
        a.cmds.push(Cmd::Plans(PlanCmd::Toggle))
    }
    if on {
        crate::panels::plans_popup(a, ui, b)
    }
    if !on {
        re.on_hover_text(tr!("Plany: otwórz, utwórz, zaimportuj", "Plans: open, create, import"));
    }
    match cur {
        Some((n, c)) => {
            let nm = elide(&n, 12.0, 220.0);
            let x0 = b.left() - 10.0 - w(&nm, 12.0);
            fill(p, r4(x0 - 10.0, cy - 4.0, 3.0, 8.0), c);
            t(p, x0, cy, &nm, WH, 12.0);
            x0 - 14.0
        }
        None => b.left() - 8.0,
    }
}
/// Enter w polu szukania czeka na wynik tego, co wpisano, a potem idzie do kolejnego trafienia.
/// Gdy żaden plik nie pasuje, otwiera pierwszą funkcję, która tylko coś pokazuje.
pub(super) fn enter(a: &mut App) {
    if !a.qenter || a.qwhen.is_some() || a.query != a.qold || a.qseq != a.qdone {
        return;
    }
    a.qenter = false;
    let d = a.cur();
    let Some(h) = &a.hits else { return };
    // najpierw trafienia z bieżącego panelu, a gdy ich tam nie ma, z każdego dysku
    let here = h.list.iter().any(|h| h.0 == d);
    let v: Vec<_> = h.list.iter().filter(|h| !here || h.0 == d).collect();
    if !v.is_empty() {
        let &(d, i) = v[a.hit_at % v.len()];
        a.hit_at += 1;
        a.cmds.push(Cmd::Reveal((d, RKey::Real(i))))
    } else {
        if let Some(f) = menu::find(a, &a.query).into_iter().find(|f| menu::by_enter(&f.cmd)) {
            a.end_search();
            // obok drzewa fokus zostaje w polu, bo następny Enter otworzyłby plik
            if matches!(f.cmd, Cmd::Settings(_) | Cmd::PlanCheck) || matches!(f.cmd, Cmd::Page(p) if p != Page::Tree) {
                a.ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique("q")))
            }
            a.cmds.push(f.cmd)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{app, op};
    use px_plan::Kind;

    /// Enter po wpisaniu `q`, dla którego nie ma żadnego pliku.
    fn press(a: &mut App, q: &str) -> Vec<Cmd> {
        (a.query, a.qold, a.hits) = (q.into(), q.into(), Some(Default::default()));
        (a.qdone, a.qwhen, a.qenter) = (a.qseq, None, true);
        enter(a);
        std::mem::take(&mut a.cmds)
    }
    #[test]
    fn enter_opens_a_function_only_when_no_file_matches() {
        let (_g, mut a) = app();
        assert_eq!(press(&mut a, "duplikaty"), [Cmd::Page(Page::Dups)]);
        assert!(a.query.is_empty(), "szukanie się skończyło");
        // funkcja, która czyści plan, jest na liście, ale Enter jej nie zacznie
        a.plan.ops = vec![op(Kind::Delete, "C:\\A", "")];
        assert_eq!(menu::find(&a, "wyczysc").len(), 1);
        assert!(press(&mut a, "wyczysc").is_empty());
        // Enter wciśnięty przed końcem szukania czeka na jego wynik
        (a.query, a.qold, a.qenter, a.hits) = ("dupl".into(), "dupl".into(), true, None);
        a.qseq += 1;
        enter(&mut a);
        assert!(a.cmds.is_empty() && a.qenter);
    }
}
