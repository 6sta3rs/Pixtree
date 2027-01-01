//! Zakładka Menu Windows: wpisy pixtree pod prawym przyciskiem w Eksploratorze.
use super::*;
use eframe::egui::{Painter, Ui};

pub(super) fn tab(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) {
    let on = px_plan::in_explorer();
    if let Some(i) = options(p, x, e)(
        ui,
        &mut y,
        tr!("Kompresowanie w menu Windows", "Compress in the Windows menu"),
        tr!("Prawy przycisk na pulpicie i w Eksploratorze", "Right-click on the desktop and in Explorer"),
        &[tr!("wyłączone", "off"), tr!("włączone", "on")],
        on as usize,
    ) {
        if on != (i == 1) {
            a.err(tr!("Menu Windows", "Windows menu"), px_plan::set_in_explorer(i == 1))
        }
    }
    y += 14.0;
    for l in [
        tr!("Na plikach i folderach: „Kompresuj w pixtree”.", "On files and folders: “Compress with pixtree”."),
        tr!(
            "Na archiwach .pxt: „Wypakuj w pixtree”, także po dwukliku.",
            "On .pxt archives: “Extract with pixtree”, also on double-click."
        ),
        tr!(
            "W Windows 11 wpisy są pod „Pokaż więcej opcji”.",
            "In Windows 11 the entries are under “Show more options”."
        ),
        tr!("Wyłączenie usuwa wszystkie wpisy.", "Turning this off removes all entries."),
    ] {
        tm(p, x, y, l, TX, 12.0, e - x);
        y += 20.0
    }
}
