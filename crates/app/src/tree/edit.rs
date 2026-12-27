//! Pole zmiany nazwy w wierszu.
use super::*;
use eframe::egui::{self, vec2, Key as K, Margin, Order, Rect, TextEdit, Ui};

pub(crate) fn edit(a: &mut App, ui: &Ui, r: Rect, f: f32) {
    let Some(e) = &mut a.edit else { return };
    let mut ok = None;
    egui::Area::new(egui::Id::unique("edit")).order(Order::Middle).fixed_pos(r.min).constrain(false).show(
        ui.ctx(),
        |ui| {
            boxed(ui.painter(), r, BG, RN);
            let w = ui
                .put(
                    r.shrink2(vec2(4.0, 1.0)),
                    TextEdit::singleline(&mut e.text)
                        .frame(egui::Frame::NONE)
                        .margin(Margin::ZERO)
                        .font(egui::FontId::monospace(f))
                        .text_color(WH)
                        .desired_width(r.width() - 8.0)
                        .align(egui::Align2::LEFT_CENTER),
                )
                .accessible_name(tr!("Nowa nazwa", "New name"));
            if std::mem::take(&mut e.fresh) {
                w.request_focus();
                let mut s = egui::text_edit::TextEditState::load(ui.ctx(), w.id).unwrap_or_default();
                s.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(e.text.chars().count()),
                )));
                s.store(ui.ctx(), w.id)
            } else if ui.input(|i| i.key_pressed(K::Escape)) {
                ok = Some(false)
            } else if w.lost_focus() {
                ok = Some(true)
            }
        },
    );
    if let Some(o) = ok {
        a.finish_edit(o)
    }
}
