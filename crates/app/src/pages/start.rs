//! Ekran startowy: wybór dysków i sposobu skanowania.
use super::*;
use crate::icons::Ic;
use eframe::egui::{self, pos2, Painter, Rect, Sense, Stroke, Ui};
use px_core::fmt_size;

pub(crate) fn start(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let list: Vec<u8> = (0..a.disks.len() as u8).filter(|&d| !a.disks[d as usize].gone).collect();
    let y = scroll(a, ui, r, "start", 400.0 + list.len() as f32 * 58.0);
    let wd = 638.0f32.min(r.width() - 40.0);
    let x = (r.left() + (r.width() - wd) / 2.0).round();
    let mut y = r.top() + 80.0 - y;
    tb(&p, x, y, tr!("Zobacz, co zajmuje miejsce", "See what takes up space"), WH, 24.0);
    y += 32.0;
    let l = tr!("Skan tylko czyta. Nie zmienia Twoich plików.", "A scan only reads. It does not change your files.");
    t(&p, x, y, l, TX, 13.0);
    y += 16.0;
    if list.is_empty() {
        t(
            &p,
            x,
            y + 30.0,
            tr!(
                "Szukam dysków… Uśpiony dysk może potrzebować kilku sekund.",
                "Looking for drives… A sleeping drive may need a few seconds."
            ),
            DIM,
            12.0,
        );
        y += 34.0
    }
    y += 18.0;
    for &d in &list {
        let k = &a.disks[d as usize];
        let c = r4(x, y, wd, 50.0);
        let re = ui.interact(c, ui.scope_id().with(("sd", d)), Sense::click());
        let on = a.start_sel.contains(&k.d.root);
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, k.title()));
        boxed(&p, c, if on || re.hovered() { CARD } else { BG }, if on { WH } else { EDGE });
        check(&p, x + 14.0, c.center().y, on);
        ic(&p, if k.d.root.len() > 3 { Ic::Folder } else { Ic::Drive }, x + 46.0, y + 17.0, WH, 1.0);
        tb(&p, x + 62.0, y + 17.0, &elide(&k.title(), 12.0, wd * 0.45), WH, 12.0);
        let model = [
            k.d.model.as_str(),
            k.d.fs.as_str(),
            if k.snap { tr!("jest zapisany skan", "has a saved scan") } else { "" },
        ]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ");
        tm(&p, x + 62.0, y + 35.0, &model, DIM, 11.0, wd - 250.0);
        let n = 50.min(((wd - 380.0) / 5.0) as usize);
        bar(
            &p,
            x + wd - 14.0 - n as f32 * 5.0,
            y + 17.0,
            1.0 - k.d.free as f32 / k.d.total.max(1) as f32,
            BAR,
            n,
            10.0,
        );
        tr(
            &p,
            x + wd - 14.0,
            y + 35.0,
            &trf!("wolne {} z {}", "{} free of {}", fmt_size(k.d.free), fmt_size(k.d.total)),
            TX,
            11.0,
        );
        if re.clicked() {
            let root = k.d.root.clone();
            if !a.start_sel.remove(&root) {
                a.start_sel.insert(root);
            }
        }
        y += 58.0;
    }
    y += 14.0;
    let sel = a.start_list();
    let l = match sel.len() {
        0 => tr!("Wybierz dysk", "Choose a drive").to_string(),
        1 => trf!("Skanuj {}", "Scan {}", elide(&a.disks[sel[0] as usize].letter(), 12.0, 90.0)),
        n => trf!("Skanuj {n} {}", "Scan {n} {}", trn!(n as u64, "dysk", "dyski", "dysków"; "drive", "drives")),
    };
    let snap: Vec<u8> = sel.iter().copied().filter(|&d| a.disks[d as usize].snap).collect();
    let k = if snap.is_empty() { 2.0 } else { 3.0 };
    let bw = (wd - 10.0 * (k - 1.0)) / k;
    let at = |i: f32| r4(x + i * (bw + 10.0), y, bw, 36.0);
    if button(ui, at(0.0), &l, Some(Ic::Scan), if sel.is_empty() { St::Off } else { St::Primary }) {
        a.cmds.push(Cmd::ScanShown(Some(a.start_mode == 0)))
    }
    if button(ui, at(1.0), tr!("Wybierz folder…", "Choose folder…"), Some(Ic::Folder), St::Plain) {
        a.cmds.push(Cmd::PickDialog(Pick::Scan))
    }
    if !snap.is_empty() && button(ui, at(2.0), tr!("Wczytaj ostatni skan", "Load last scan"), Some(Ic::File), St::Plain)
    {
        for d in snap {
            a.cmds.push(Cmd::LoadSnap(d))
        }
    }
    y += 58.0;
    fast(a, ui, &p, x, y, wd);
    y += 40.0;
    line(&p, x, y, wd);
    y += 32.0;
    for (i, (l, s)) in [
        (
            tr!("Znajdź", "Find"),
            tr!("Największe foldery są na górze listy.", "The largest folders are at the top of the list."),
        ),
        (
            tr!("Zaplanuj", "Plan"),
            tr!("Przeciągnij folder na inny dysk albo zapytaj AI.", "Drag a folder to another drive or ask AI."),
        ),
        (
            tr!("Sprawdź i wykonaj", "Check and run"),
            tr!("Zobaczysz problemy przed startem. Przeniesienia cofniesz.", "See problems first. You can undo moves."),
        ),
    ]
    .iter()
    .enumerate()
    {
        p.circle_stroke(pos2(x + 9.0, y), 9.0, Stroke::new(1.0, DIM));
        tc(&p, r4(x, y - 9.0, 18.0, 18.0), &(i + 1).to_string(), WH, 11.0);
        tb(&p, x + 30.0, y, l, WH, 12.0);
        tm(&p, x + 180.0, y, s, DIM, 12.0, wd - 180.0);
        y += 32.0
    }
}
/// Jedno pole wyboru zamiast dwóch sposobów; obok zawsze stoi, co ten wybór oznacza.
fn fast(a: &mut App, ui: &Ui, p: &Painter, x: f32, cy: f32, wd: f32) {
    let on = a.start_mode == 0;
    let l = tr!("Szybki skan całego dysku", "Fast scan of the whole drive");
    let why = match (on, a.admin) {
        (true, false) => tr!("Windows zapyta o zgodę administratora", "Windows will ask for administrator permission"),
        (true, true) => tr!("program ma już zgodę administratora", "the program already has administrator rights"),
        _ => {
            tr!("bez niego wolniej i bez części folderów systemowych", "without it: slower, skips some system folders")
        }
    };
    let re = ui.interact(r4(x, cy - 12.0, wd, 24.0), ui.scope_id().with("fast"), Sense::click());
    re.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, format!("{l}. {why}")));
    check(p, x, cy, on);
    let e = t(p, x + 20.0, cy, l, if re.hovered() { WH } else { TX }, 12.0);
    tm(p, e, cy, &format!(" · {why}"), DIM, 12.0, x + wd - e);
    if re.clicked() {
        a.start_mode = on as u8
    }
}
