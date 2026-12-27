//! Zakładka Skanowanie.
use super::*;
use eframe::egui::{Painter, Ui};

pub(super) fn tab(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) {
    let opt = options(p, x, e);
    if let Some(i) = opt(
        ui,
        &mut y,
        tr!("Tryb skanowania", "Scan mode"),
        tr!("Szybki wymaga zgody administratora i dysku NTFS", "Fast needs administrator permission and an NTFS drive"),
        &[tr!("pytaj", "ask"), tr!("szybki", "fast"), tr!("zwykły", "normal")],
        a.s.scan as usize,
    ) {
        a.s.scan = i as u8
    }
    t(
        &p,
        x,
        y + 14.0,
        if a.admin {
            tr!(
                "Program działa teraz z uprawnieniami administratora.",
                "The program is running with administrator rights."
            )
        } else {
            tr!(
                "Program działa teraz bez uprawnień administratora.",
                "The program is running without administrator rights."
            )
        },
        DIM,
        12.0,
    );
    y += 44.0;
    tb(p, x, y, tr!("Dodane foldery", "Added folders"), WH, 13.0);
    y += 24.0;
    if a.s.folders.is_empty() {
        t(p, x, y, tr!("Brak. Dodasz je z listy dysków.", "None. Add them from the drive list."), DIM, 12.0);
    }
    for f in a.s.folders.clone() {
        t(p, x + 24.0, y, &f, TX, 12.0);
        if cross(ui, x + 6.0, y, &f, &trf!("Usuń z listy: {f}", "Remove from list: {f}")) {
            a.s.folders.retain(|q| *q != f)
        }
        y += 22.0
    }
}
