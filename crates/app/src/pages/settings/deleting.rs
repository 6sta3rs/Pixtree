//! Zakładka Usuwanie.
use super::*;
use eframe::egui::{Painter, Ui};

pub(super) fn tab(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) {
    let opt = options(p, x, e);
    if let Some(i) = opt(
        ui,
        &mut y,
        "Klawisz Del",
        "Usuwanie na stałe zawsze wymaga przytrzymania",
        &["do Kosza", "dodaj do planu"],
        a.s.del_key as usize,
    ) {
        a.s.del_key = i as u8
    }
    if let Some(i) = opt(
        ui,
        &mut y,
        "Usuwane w planie",
        "Co robi wykonanie planu",
        &["do Kosza", "na stałe"],
        a.s.permanent as usize,
    ) {
        a.s.permanent = i == 1
    }
    if let Some(i) = opt(
        ui,
        &mut y,
        "Sprawdzanie kopii",
        "Suma kontrolna czyta plik drugi raz, ale daje pewność",
        &["suma kontrolna", "rozmiar"],
        !a.s.hash as usize,
    ) {
        a.s.hash = i == 0
    }
    y += 16.0;
    tb(p, x, y, "Chronione przez Ciebie", WH, 13.0);
    t(p, x, y + 20.0, "Pliki Windows i zainstalowane programy są chronione zawsze.", DIM, 11.0);
    y += 46.0;
    if a.s.protect.is_empty() {
        t(p, x, y, "Brak. Prawy przycisk na folderze, potem Chroń przed usunięciem.", DIM, 12.0);
    }
    for f in a.s.protect.clone() {
        t(p, x + 24.0, y, &f, TX, 12.0);
        if cross(ui, x + 6.0, y, &f) {
            a.s.protect.retain(|q| *q != f)
        }
        y += 22.0
    }
}
