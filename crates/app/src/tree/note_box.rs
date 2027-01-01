//! Okienko „uwaga dla agenta” pod wierszem: pole na kilka linii, Anuluj i Zapisz.
use super::*;
use eframe::egui::{self, Color32, Key as K, Margin, Modifiers, Order, Rect, TextEdit, Ui};

const W: f32 = 420.0;
const H: f32 = 118.0;

pub(crate) fn note_box(a: &mut App, ui: &Ui, row: Rect, body: Rect) {
    let Some(e) = &mut a.edit else { return };
    // pod wierszem, a przy dolnej krawędzi nad nim
    let x = row.left().min(body.right() - W - 8.0).max(body.left() + 8.0);
    let y = if row.bottom() + 4.0 + H > body.bottom() { row.top() - H - 4.0 } else { row.bottom() + 4.0 };
    let r = r4(x, y, W, H);
    let mut done = None;
    egui::Area::new(egui::Id::unique("note_box")).order(Order::Foreground).fixed_pos(r.min).constrain(false).show(
        ui.ctx(),
        |ui| {
            ui.allocate_space(r.size());
            let p = ui.painter().clone();
            p.add(
                egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) }
                    .as_shape(r, 8.0),
            );
            p.rect(r, 8.0, CARD, egui::Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
            // Enter zapisuje, Shift+Enter to nowa linia
            // na przycisku wybranym Tabem Enter naciska ten przycisk
            let enter = ui.ctx().text_edit_focused() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, K::Enter));
            let w = ui.put(
                r4(r.left() + 14.0, r.top() + 12.0, W - 28.0, H - 58.0),
                TextEdit::multiline(&mut e.text)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::ZERO)
                    .font(egui::FontId::proportional(14.0))
                    .text_color(WH)
                    .hint_text(tr!(
                        "Co agent ma poprawić? np. zła nazwa, zmień na Projekty",
                        "What should the agent fix? e.g. bad name, rename to Projects"
                    ))
                    .desired_width(W - 28.0),
            );
            let w = w.accessible_name(tr!("Uwaga dla agenta", "Note for the agent"));
            if std::mem::take(&mut e.fresh) {
                w.request_focus()
            }
            let by = r.bottom() - 36.0;
            let save = r4(r.right() - 104.0, by, 92.0, 26.0);
            let cancel = r4(save.left() - 90.0, by, 82.0, 26.0);
            if button(ui, cancel, tr!("Anuluj", "Cancel"), None, St::Plain) || ui.input(|i| i.key_pressed(K::Escape)) {
                done = Some(false)
            }
            if button(ui, save, tr!("Zapisz ↵", "Save ↵"), None, St::Primary) || enter {
                done = Some(true)
            }
            if !e.text.trim().is_empty() || done.is_some() {
                return;
            }
            t(
                &p,
                r.left() + 14.0,
                by + 13.0,
                tr!("Pusta uwaga usuwa obecną", "An empty note removes the current one"),
                DIM,
                11.0,
            );
        },
    );
    if let Some(ok) = done {
        a.finish_edit(ok)
    }
}
