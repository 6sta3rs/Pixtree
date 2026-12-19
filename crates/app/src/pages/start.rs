//! Ekran startowy: wybór dysków i sposobu skanowania.
use super::*;
use crate::icons::Ic;
use eframe::egui::{self, pos2, Color32, Painter, Rect, Sense, Stroke, Ui};
use px_core::fmt_size;

pub(crate) fn start(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let list: Vec<u8> = (0..a.disks.len() as u8).filter(|&d| !a.disks[d as usize].gone).collect();
    let y = scroll(a, ui, r, "start", 430.0 + list.len() as f32 * 58.0);
    let wd = 638.0f32.min(r.width() - 40.0);
    let x = (r.left() + (r.width() - wd) / 2.0).round();
    let mut y = r.top() + 80.0 - y;
    logo(&p, x, y, 48.0);
    tb(&p, x + 62.0, y + 24.0, "pixtree", WH, 24.0);
    y += 88.0;
    tb(&p, x, y, tr!("Które dyski przeskanować?", "Which drives should be scanned?"), WH, 15.0);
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
    y += 30.0;
    tb(&p, x, y, tr!("Sposób skanowania", "How to scan"), WH, 15.0);
    y += 18.0;
    for (i, (l, s)) in [
        (
            tr!("Szybki", "Fast"),
            if a.admin {
                tr!(
                    "Czyta tabelę plików NTFS. Program ma już zgodę administratora.",
                    "Reads the NTFS file table. The program already has administrator rights."
                )
            } else {
                tr!(
                    "Czyta tabelę plików NTFS. Windows zapyta o zgodę administratora.",
                    "Reads the NTFS file table. Windows will ask for administrator permission."
                )
            },
        ),
        (
            tr!("Zwykły", "Normal"),
            tr!(
                "Bez zgody administratora i bez części folderów systemowych. Dysk talerzowy: kilka minut.",
                "No administrator permission, skips some system folders. Hard disk: a few minutes."
            ),
        ),
    ]
    .iter()
    .enumerate()
    {
        let c = r4(x, y, wd, 50.0);
        let re = ui.interact(c, ui.scope_id().with(("sm", i)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, a.start_mode == i as u8, *l));
        let on = a.start_mode == i as u8;
        boxed(&p, c, if on || re.hovered() { CARD } else { BG }, if on { WH } else { EDGE });
        p.circle_stroke(pos2(x + 20.0, c.center().y), 6.0, Stroke::new(1.0, if on { WH } else { DIM }));
        if on {
            p.circle_filled(pos2(x + 20.0, c.center().y), 3.0, WH);
        }
        tb(&p, x + 42.0, y + 17.0, l, WH, 12.0);
        tm(&p, x + 42.0, y + 35.0, s, DIM, 11.0, wd - 50.0);
        if re.clicked() {
            a.start_mode = i as u8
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
    let bw = (wd - 20.0) / 3.0;
    if button(ui, r4(x, y, bw, 32.0), &l, Some(Ic::Scan), if sel.is_empty() { St::Off } else { St::Primary }) {
        a.cmds.push(Cmd::ScanShown(Some(a.start_mode == 0)))
    }
    if button(ui, r4(x + bw + 10.0, y, bw, 32.0), tr!("Wybierz folder…", "Choose folder…"), Some(Ic::Folder), St::Plain)
    {
        a.cmds.push(Cmd::PickDialog(Pick::Scan))
    }
    let snap: Vec<u8> = sel.iter().copied().filter(|&d| a.disks[d as usize].snap).collect();
    if button(
        ui,
        r4(x + 2.0 * bw + 20.0, y, bw, 32.0),
        tr!("Wczytaj ostatni skan", "Load last scan"),
        Some(Ic::File),
        if snap.is_empty() { St::Off } else { St::Plain },
    ) {
        for d in snap {
            a.cmds.push(Cmd::LoadSnap(d))
        }
    }
}
pub fn logo(p: &Painter, x: f32, y: f32, s: f32) {
    let u = s / 16.0;
    let q = |a: f32, b: f32, c: f32, d: f32, k: Color32| fill(p, r4(x + a * u, y + b * u, c * u, d * u), k);
    for (a, b, c, d) in [
        (0.0, 0.0, 16.0, 1.5),
        (0.0, 14.5, 16.0, 1.5),
        (0.0, 0.0, 1.5, 16.0),
        (14.5, 0.0, 1.5, 16.0),
        (8.0, 0.0, 1.5, 16.0),
        (0.0, 10.0, 8.0, 1.5),
        (8.0, 6.0, 8.0, 1.5),
    ] {
        q(a, b, c, d, WH)
    }
    q(2.5, 2.5, 4.5, 6.5, MV);
    q(10.5, 2.5, 3.0, 2.5, Color32::from_rgb(0xFF, 0x4D, 0xB8));
    q(2.5, 12.5, 4.5, 1.0, HIT);
    q(10.5, 8.5, 3.0, 5.0, AD);
}
