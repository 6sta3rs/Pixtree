//! Zakładka Treemapa.
use super::*;
use eframe::egui::{Painter, Ui};
use px_tools::Cat;

pub(super) fn tab(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) {
    let opt = options(p, x, e);
    if let Some(i) = opt(
        ui,
        &mut y,
        "Treemapa przy starcie",
        "Otwierasz ją ikoną na dole okna albo klawiszem M",
        &["zamknięta", "ostatnia wysokość"],
        a.s.map_start as usize,
    ) {
        a.s.map_start = i as u8
    }
    if let Some(i) = opt(
        ui,
        &mut y,
        "Kolory treemapy",
        "Plan pokazuje przenoszone i usuwane",
        &["typ pliku", "plan"],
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
                Cat::Video => "wideo",
                Cat::Image => "obrazy",
                Cat::Audio => "dźwięk",
                Cat::Code => "kod",
                Cat::Archive => "archiwa i obrazy dysków",
                Cat::Data => "dane i bazy",
                Cat::App => "programy i biblioteki",
                Cat::System => "pliki systemu",
                _ => "inne",
            },
            TX,
            12.0,
        );
        y += 24.0
    }
}
