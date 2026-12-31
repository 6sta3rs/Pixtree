//! Do kogo należy klawiatura i po których wierszach drzewa wolno chodzić.
use crate::{commands::*, model::*, state::*, tree};
use eframe::egui;

/// Kolejność ma znaczenie: wyższy zabiera klawisze niższym.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Owner {
    /// okno dialogowe: wszystkie klawisze, także Esc
    Dialog,
    /// menu, okienko planów, edycja w wierszu: same obsługują Esc i Enter
    Popup,
    /// pole tekstowe: skróty bez Ctrl to zwykłe pisanie
    Field,
    /// przycisk wybrany Tabem: Enter, spacja i strzałki są jego
    Button,
    Tree,
}
pub(super) fn owner(a: &App, ctx: &egui::Context) -> Owner {
    let on_tree = on_tree(ctx, a.views.keys().copied());
    // okienko planów rysuje się tylko tam, gdzie jest pasek ścieżki
    let plans = a.plans_open && !matches!(a.page, Page::Start | Page::Settings);
    let popup = a.edit.is_some() || a.menu.is_some() || plans;
    pick(dialog(a).is_some(), popup, ctx.text_edit_focused(), on_tree)
}
/// Klik w drzewo nie daje fokusu, więc „nikt nie ma fokusu” też znaczy drzewo.
fn on_tree(ctx: &egui::Context, mut views: impl Iterator<Item = u8>) -> bool {
    ctx.memory(|m| m.focused()).is_none_or(|f| views.any(|v| tree::id(v) == f))
}
fn pick(dialog: bool, popup: bool, typing: bool, on_tree: bool) -> Owner {
    match (dialog, popup, typing, on_tree) {
        (true, ..) => Owner::Dialog,
        (_, true, ..) => Owner::Popup,
        (_, _, true, _) => Owner::Field,
        (.., false) => Owner::Button,
        _ => Owner::Tree,
    }
}
/// Otwarte okno dialogowe: polecenie, które je zamyka.
pub(super) fn dialog(a: &App) -> Option<Cmd> {
    if a.import.is_some() {
        return Some(Cmd::Plans(PlanCmd::ImportCancel));
    }
    // okno klucza rysuje tylko zakładka AI
    (a.key_dlg.is_some() && a.page == Page::Settings && a.settings_tab == 5).then_some(Cmd::Ai(AiCmd::KeyClose))
}
/// Prawdziwy wiersz elementu. Wiersz „pozostałe mniejsze” ma klucz swojego folderu, więc się nie liczy.
pub(super) fn row_of(rows: &[Row], k: Key) -> Option<usize> {
    rows.iter().position(|r| r.key == k && r.more == 0)
}
/// Dokąd prowadzi ruch o `mv`: najbliższy prawdziwy wiersz w kierunku ruchu, a gdy go nie ma, w przeciwnym.
pub(super) fn step(rows: &[Row], at: Option<usize>, mv: isize) -> Option<usize> {
    let last = rows.len().checked_sub(1)?;
    let to = at.map_or(0, |i| (i as isize).saturating_add(mv).clamp(0, last as isize) as usize);
    let real = |i: &usize| rows[*i].more == 0;
    let (down, up) = (to..=last, (0..=to).rev());
    if mv > 0 {
        down.chain(up).find(real)
    } else {
        up.chain(down).find(real)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::*;
    use eframe::egui::{pos2, Event, Key, Modifiers, Pos2};
    fn rows(more: &[u32]) -> Vec<Row> {
        let row = |(i, &more): (usize, &u32)| Row {
            key: (0, RKey::Real(if more > 0 { 0 } else { i as u32 })),
            depth: 0,
            mask: 0,
            last: true,
            open: false,
            exp: false,
            more,
            frac: 0.0,
            size: 0,
            files: 0,
        };
        more.iter().enumerate().map(row).collect()
    }
    const END: isize = isize::MAX / 2;
    #[test]
    fn step_never_stops_on_smaller_items() {
        let v = rows(&[0, 0, 0, 7, 7]);
        for mv in [1, 5, END] {
            assert_eq!(step(&v, Some(2), mv), Some(2));
        }
        assert_eq!(step(&v, Some(0), END), Some(2));
        assert_eq!(step(&v, Some(2), -1), Some(1));
        assert_eq!(step(&v, Some(2), -END), Some(0));
        // wiersz w środku listy omijany w obie strony
        let v = rows(&[0, 7, 7, 0]);
        assert_eq!((step(&v, Some(0), 1), step(&v, Some(3), -1)), (Some(3), Some(0)));
    }
    #[test]
    fn step_gives_up_without_real_rows() {
        for mv in [1, -1, END, -END] {
            assert_eq!(step(&rows(&[7, 7]), None, mv), None);
            assert_eq!(step(&rows(&[7, 7]), Some(1), mv), None);
            assert_eq!(step(&[], None, mv), None);
        }
    }
    #[test]
    fn parent_must_be_on_the_list() {
        // na liście jest tylko „pozostałe mniejsze” folderu 0, a nie on sam
        let v = rows(&[7, 0]);
        assert_eq!(row_of(&v, (0, RKey::Real(0))), None);
        assert_eq!(row_of(&v, (0, RKey::Real(1))), Some(1));
    }
    /// Jedna klatka: przycisk nad drzewem i ewentualnie okno dialogowe z własnym przyciskiem.
    fn frame(ctx: &egui::Context, events: Vec<Event>, modal: bool) -> (Owner, bool, bool) {
        let (mut own, mut hit, mut hit2) = (Owner::Tree, false, false);
        let screen = r4(0.0, 0.0, 400.0, 300.0);
        let out = ctx.run_ui(egui::RawInput { events, screen_rect: Some(screen), ..Default::default() }, |ui| {
            own = pick(modal, false, ctx.text_edit_focused(), on_tree(ctx, [0].into_iter()));
            hit = button(ui, r4(10.0, 10.0, 80.0, 24.0), "Skanuj", None, St::Plain);
            tree::area(ui, r4(0.0, 50.0, 400.0, 250.0), 0);
            if modal {
                egui::Area::new(egui::Id::unique("okno")).order(egui::Order::Foreground).show(ctx, |ui| {
                    ctx.memory_mut(|m| m.set_modal_layer(ui.layer_id()));
                    hit2 = button(ui, r4(150.0, 100.0, 80.0, 24.0), "Anuluj", None, St::Plain);
                });
            }
        });
        out.drop_without_applying_deltas();
        (own, hit, hit2)
    }
    fn key(key: Key) -> Vec<Event> {
        let e = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        vec![e(true), e(false)]
    }
    fn click(at: Pos2) -> [Vec<Event>; 2] {
        let b = |pressed| Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        [vec![Event::PointerMoved(at), b(true)], vec![b(false)]]
    }
    #[test]
    fn tab_moves_the_keyboard_between_button_and_tree() {
        let ctx = egui::Context::default();
        let go = |e, modal| frame(&ctx, e, modal);
        assert_eq!(go(vec![], false).0, Owner::Tree);
        go(key(Key::Tab), false);
        // Enter jest przycisku i naprawdę go naciska
        assert_eq!(go(key(Key::Enter), false), (Owner::Button, true, false));
        // klik w wiersz oddaje klawiaturę drzewu
        for e in click(pos2(200.0, 150.0)) {
            go(e, false);
        }
        assert_eq!(go(key(Key::Enter), false), (Owner::Tree, false, false));
        // Tab na drzewo: strzałki zostają w nim, a nie skaczą na przycisk powyżej
        go(key(Key::Tab), false);
        go(key(Key::Tab), false);
        go(vec![], false);
        assert!(ctx.memory(|m| m.has_focus(tree::id(0))));
        go(key(Key::ArrowUp), false);
        assert_eq!(go(vec![], false).0, Owner::Tree);
        assert!(ctx.memory(|m| m.has_focus(tree::id(0))));
    }
    #[test]
    fn tab_stays_inside_the_dialog() {
        let ctx = egui::Context::default();
        frame(&ctx, vec![], false);
        frame(&ctx, key(Key::Tab), false); // fokus na przycisku pod spodem
        frame(&ctx, vec![], true);
        frame(&ctx, vec![], true);
        for _ in 0..3 {
            frame(&ctx, key(Key::Tab), true);
            let (own, under, inside) = frame(&ctx, key(Key::Enter), true);
            assert_eq!((own, under), (Owner::Dialog, false));
            assert!(inside || ctx.memory(|m| m.focused()).is_none());
        }
    }
    #[test]
    fn dialog_beats_everything() {
        assert_eq!(pick(true, true, true, false), Owner::Dialog);
        assert_eq!(pick(false, true, true, false), Owner::Popup);
        assert_eq!(pick(false, false, true, false), Owner::Field);
        assert_eq!(pick(false, false, false, false), Owner::Button);
        assert_eq!(pick(false, false, false, true), Owner::Tree);
    }
}
