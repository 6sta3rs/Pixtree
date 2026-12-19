//! Zakładka Treemapa.
use super::*;
use eframe::egui::{Painter, Ui};
use px_tools::Cat;

pub(super) fn tab(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) {
    let opt = options(p, x, e);
    if let Some(i) = opt(
        ui,
        &mut y,
        tr!("Treemapa przy starcie", "Treemap at startup"),
        tr!("Otwierasz ją ikoną na dole okna albo klawiszem M", "Open it with the icon at the bottom or the M key"),
        &[tr!("zamknięta", "closed"), tr!("ostatnia wysokość", "last height")],
        a.s.map_start as usize,
    ) {
        a.s.map_start = i as u8
    }
    if let Some(i) = opt(
        ui,
        &mut y,
        tr!("Kolory treemapy", "Treemap colors"),
        tr!("Plan pokazuje przenoszone i usuwane", "Plan shows what is moved and deleted"),
        &[tr!("typ pliku", "file type"), "plan"],
        a.s.map_plan as usize,
    ) {
        a.s.map_plan = i == 1
    }
    for c in [Cat::Video, Cat::Image, Cat::Audio, Cat::Code, Cat::Archive, Cat::Data, Cat::App, Cat::System, Cat::Other]
    {
        ic(p, cat_icon(c), x + 6.0, y + 12.0, cat_color(c), 1.0);
        fill(p, r4(x + 24.0, y + 4.0, 16.0, 16.0), cat_color(c));
        t(
            &p,
            x + 50.0,
            y + 12.0,
            match c {
                Cat::Video => tr!("wideo", "video"),
                Cat::Image => tr!("obrazy", "images"),
                Cat::Audio => tr!("dźwięk", "audio"),
                Cat::Code => tr!("kod", "code"),
                Cat::Archive => tr!("archiwa i obrazy dysków", "archives and disk images"),
                Cat::Data => tr!("dane i bazy", "data and databases"),
                Cat::App => tr!("programy i biblioteki", "apps and libraries"),
                Cat::System => tr!("pliki systemu", "system files"),
                _ => tr!("inne", "other"),
            },
            TX,
            12.0,
        );
        y += 24.0
    }
}
