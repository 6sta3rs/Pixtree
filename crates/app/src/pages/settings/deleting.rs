//! Zakładka Usuwanie.
use super::*;
use eframe::egui::{Painter, Ui};

pub(super) fn tab(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) {
    let opt = options(p, x, e);
    if let Some(i) = opt(
        ui,
        &mut y,
        tr!("Klawisz Del", "Del key"),
        tr!("Usuwanie na stałe zawsze wymaga przytrzymania", "Permanent deletion always requires holding the button"),
        &[tr!("do Kosza", "to Recycle Bin"), tr!("dodaj do planu", "add to plan")],
        a.s.del_key as usize,
    ) {
        a.s.del_key = i as u8
    }
    if let Some(i) = opt(
        ui,
        &mut y,
        tr!("Usuwane w planie", "Deletions in the plan"),
        tr!("Co robi wykonanie planu", "What running the plan does"),
        &[tr!("do Kosza", "to Recycle Bin"), tr!("na stałe", "permanently")],
        a.s.permanent as usize,
    ) {
        a.s.permanent = i == 1
    }
    if let Some(i) = opt(
        ui,
        &mut y,
        tr!("Sprawdzanie kopii", "Copy check"),
        tr!("Suma kontrolna czyta plik drugi raz, ale daje pewność", "A checksum reads the file again, but makes sure"),
        &[tr!("suma kontrolna", "checksum"), tr!("rozmiar", "size")],
        !a.s.hash as usize,
    ) {
        a.s.hash = i == 0
    }
    y += 16.0;
    tb(p, x, y, tr!("Chronione przez Ciebie", "Protected by you"), WH, 13.0);
    t(
        p,
        x,
        y + 20.0,
        tr!(
            "Pliki Windows i zainstalowane programy są chronione zawsze.",
            "Windows files and installed programs are always protected."
        ),
        DIM,
        11.0,
    );
    y += 46.0;
    if a.s.protect.is_empty() {
        t(
            p,
            x,
            y,
            tr!(
                "Brak. Prawy przycisk na folderze, potem Chroń przed usunięciem.",
                "None. Right-click a folder, then Protect from deletion."
            ),
            DIM,
            12.0,
        );
    }
    for f in a.s.protect.clone() {
        t(p, x + 24.0, y, &f, TX, 12.0);
        if cross(ui, x + 6.0, y, &f, &trf!("Usuń z listy: {f}", "Remove from list: {f}")) {
            a.s.protect.retain(|q| *q != f);
            a.protect_changed()
        }
        y += 22.0
    }
}
