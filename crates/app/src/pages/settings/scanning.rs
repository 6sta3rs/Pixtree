//! Zakładka Skanowanie.
use super::*;
use eframe::egui::{Painter, Ui};

pub(super) fn tab(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) {
    let opt = options(p, x, e);
    if let Some(i) = opt(
        ui,
        &mut y,
        "Tryb skanowania",
        "Szybki wymaga zgody administratora i dysku NTFS",
        &["pytaj", "szybki", "zwykły"],
        a.s.scan as usize,
    ) {
        a.s.scan = i as u8
    }
    t(
        &p,
        x,
        y + 14.0,
        if a.admin {
            "Program działa teraz z uprawnieniami administratora."
        } else {
            "Program działa teraz bez uprawnień administratora."
        },
        DIM,
        12.0,
    );
    y += 44.0;
    tb(p, x, y, "Dodane foldery", WH, 13.0);
    y += 24.0;
    if a.s.folders.is_empty() {
        t(p, x, y, "Brak. Dodasz je z listy dysków.", DIM, 12.0);
    }
    for f in a.s.folders.clone() {
        t(p, x + 24.0, y, &f, TX, 12.0);
        if cross(ui, x + 6.0, y, &f) {
            a.s.folders.retain(|q| *q != f)
        }
        y += 22.0
    }
}
