//! Zakładka Widok.
use super::*;
use crate::icons::Ic;
use crate::panes;
use eframe::egui::{self, Painter, Sense, Ui};

pub(super) fn tab(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) {
    let opt = options(p, x, e);
    tb(p, x, y, "Rozmiar listy", WH, 13.0);
    y += 18.0;
    let cw = ((e - x - 32.0) / 3.0).min(368.0);
    for (i, n) in ["gęsty, wiersz 19 px", "zwykły, wiersz 24 px", "duży, wiersz 28 px"].iter().enumerate() {
        let c = r4(x + i as f32 * (cw + 16.0), y, cw, 154.0);
        let re = ui.interact(c, ui.scope_id().with(("dn", i)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, a.s.dense == i as u8, *n));
        let on = a.s.dense == i as u8;
        boxed(p, c, if on || re.hovered() { CARD } else { PAN }, if on { WH } else { EDGE });
        t(p, c.left() + 12.0, c.top() + 17.0, n, if on { WH } else { DIM }, 11.0);
        let (h, f, sm, ind) = panes::preset(i as u8);
        for (j, (nm, pc, sz, col, d)) in [
            ("Media", "35,3%", "21,5 GB", WH, 0.0),
            ("AI-Video-Studio", "98,3%", "21,1 GB", MV, 1.0),
            ("Czesci", "0,6%", "138,5 MB", MV, 1.0),
            ("Projekty-wideo", "0,6%", "122,0 MB", WH, 1.0),
        ]
        .iter()
        .enumerate()
        {
            let cy = c.top() + 42.0 + j as f32 * h;
            let px = c.left() + 18.0 + d * ind;
            if *d > 0.0 {
                fill(
                    &p,
                    r4(px - ind, cy - h / 2.0 + if j == 1 { -3.0 } else { 0.0 }, 1.0, if j == 3 { h / 2.0 } else { h }),
                    GD,
                );
                fill(p, r4(px - ind, cy.floor(), ind - 5.0, 1.0), GD)
            }
            ic(p, if j == 0 { Ic::Minus9 } else { Ic::Plus9 }, px + 0.5, cy, TX, 1.0);
            ic(p, if j == 0 { Ic::Open } else { Ic::Folder }, px + 17.0, cy, *col, 1.0);
            tm(p, px + 29.0, cy, nm, *col, f, c.right() - 150.0 - px - 29.0);
            tr(p, c.right() - 96.0, cy, pc, DIM, sm);
            tr(p, c.right() - 14.0, cy, sz, *col, f);
        }
        if re.clicked() {
            a.cmds.push(Cmd::Dense(i as u8))
        }
    }
    y += 176.0;
    tb(p, x, y, "Położenie panelu planu", WH, 13.0);
    y += 16.0;
    for (i, n) in ["lewy górny", "prawy górny", "lewy dolny", "prawy dolny", "przypięty z boku"].iter().enumerate() {
        let c = r4(x + i as f32 * 144.0, y, 128.0, 70.0);
        let re = ui.interact(c, ui.scope_id().with(("pp", i)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, a.s.plan_pos == i as u8, *n));
        let on = a.s.plan_pos == i as u8;
        boxed(
            &p,
            c,
            BG,
            if on {
                WH
            } else if re.hovered() {
                GD
            } else {
                EDGE
            },
        );
        let k = [
            (6.0, 6.0, 42.0, 28.0),
            (80.0, 6.0, 42.0, 28.0),
            (6.0, 36.0, 42.0, 28.0),
            (80.0, 36.0, 42.0, 28.0),
            (87.0, 1.0, 40.0, 68.0),
        ][i];
        fill(p, r4(c.left() + k.0, c.top() + k.1, k.2, k.3), if on { WH } else { EDGE2 });
        t(p, c.left(), c.bottom() + 12.0, n, if on { WH } else { DIM }, 11.0);
        if re.clicked() {
            (a.s.plan_pos, a.s.plan_open) = (i as u8, true)
        }
    }
    y += 102.0;
    if let Some(i) =
        opt(ui, &mut y, "Rozwijanie folderów", "Znak przed ikoną folderu", &["+ i −", "trójkąty"], a.s.tri as usize)
    {
        a.s.tri = i == 1
    }
    if let Some(i) =
        opt(ui, &mut y, "Linie drzewa", "Łączą folder z każdym plikiem", &["widoczne", "delikatne"], a.s.soft as usize)
    {
        a.s.soft = i == 1
    }
    if let Some(i) = opt(
        ui,
        &mut y,
        "Nowy dysk",
        "Gdzie pojawia się po zaznaczeniu na liście",
        &["automatycznie", "zawsze obok"],
        a.s.new_disk as usize,
    ) {
        a.s.new_disk = i as u8
    }
}
