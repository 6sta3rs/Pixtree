//! Pas dysków: wybór, skan, zajętość i to, gdzie jesteś.
use super::*;
use crate::icons::Ic;
use crate::menu;
use eframe::egui::{self, pos2, Rect, Sense, Ui};
use px_core::{fmt_num, fmt_size, ROOT};
use std::sync::atomic::Ordering::Relaxed;

pub(crate) fn strip(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter();
    line(p, r.left(), STRIP, r.width());
    let shown = a.shown();
    let cur = a.cur();
    // wybór dysków
    let b = r4(10.0, 36.0, 174.0, 24.0);
    let re = ui.interact(b, ui.scope_id().with("drives"), Sense::click());
    re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, tr!("Wybierz dyski", "Choose drives")));
    let open = a.menu.as_ref().is_some_and(|m| m.disks);
    boxed(p, b, if re.hovered() { EDGE } else { BTN }, if open { WH } else { EDGE });
    ic(p, Ic::Drive, 24.0, 48.0, WH, 1.0);
    let l = match shown.len() {
        0 => tr!("Wybierz dyski", "Choose drives").into(),
        1 => a.disks[shown[0] as usize].title(),
        2 => trf!(
            "{} {}: 2 dyski",
            "{} {}: 2 drives",
            a.disks[shown[0] as usize].letter(),
            a.disks[shown[1] as usize].letter().trim_end_matches(':')
        ),
        n => format!("{n} {}", trn!(n as u64, "dysk", "dyski", "dysków"; "drive", "drives")),
    };
    tm(p, 38.0, 48.0, &l, WH, 12.0, 120.0);
    ic(p, Ic::Caret, 171.0, 48.0, TX, 1.0);
    if re.clicked() {
        if open {
            a.menu = None
        } else {
            let mut m = menu::Menu::new(pos2(10.0, 62.0), vec![]);
            m.disks = true;
            a.menu = Some(m);
            a.cmds.push(Cmd::Refresh)
        }
    }
    // skan
    let Some(d) = a.disks.get(cur as usize) else { return };
    let job = d
        .job
        .as_ref()
        .map(|j| (j.start.elapsed().as_secs_f32(), j.p.bytes.load(Relaxed), j.p.files.load(Relaxed), j.load, j.mode));
    if job.is_some_and(|j| !j.3) {
        if button(ui, r4(190.0, 36.0, 84.0, 24.0), "Stop", Some(Ic::Cross), St::Plain) {
            a.cmds.push(Cmd::StopScan(cur))
        }
    } else if button(ui, r4(190.0, 36.0, 84.0, 24.0), tr!("Skanuj", "Scan"), Some(Ic::Scan), St::Plain) {
        a.cmds.push(Cmd::ScanShown(None))
    }
    let d = &a.disks[cur as usize];
    let used = d.d.total.saturating_sub(d.d.free).max(1);
    let (tx, right, f) = match (job, &a.trees[cur as usize]) {
        (Some((_, _, _, true, _)), _) => (tr!("wczytuję skan", "loading scan").into(), String::new(), 0.5),
        (Some((s, b, _, _, _)), _) => {
            let f = (b as f32 / used as f32).min(0.99);
            (
                if d.d.root.len() <= 3 {
                    trf!("skanowanie {:.0}%", "scanning {:.0}%", f * 100.0)
                } else {
                    tr!("skanowanie", "scanning").into()
                },
                px_core::fmt_dec(format!("{s:.1} s")),
                f,
            )
        }
        (None, Some(t)) => (
            if d.stale {
                tr!("skan nieaktualny, F5", "scan out of date, F5").into()
            } else {
                trf!("skan gotowy w {}", "scanned in {}", px_core::fmt_dec(format!("{:.1} s", t.secs)))
            },
            when(t.scanned_at),
            1.0,
        ),
        _ => (tr!("bez skanu", "no scan").into(), String::new(), 0.0),
    };
    t(
        p,
        10.0,
        71.0,
        &tx,
        if job.is_some() {
            WH
        } else if d.stale {
            HIT
        } else {
            DIM
        },
        11.0,
    );
    tr(p, 274.0, 71.0, &right, DIM, 11.0);
    bar(p, 10.0, 83.0, f, if job.is_some() { WH } else { GD }, 53, 5.0);
    // statystyki dysków: dwa, gdy się mieszczą, inaczej aktywny
    let list = if shown.len() == 2 && r.width() > 1200.0 { shown.clone() } else { vec![cur] };
    let mut x = 282.0;
    for i in list {
        let d = &a.disks[i as usize];
        fill(p, r4(x, 38.0, 1.0, 48.0), LN);
        ic(p, if d.d.root.len() > 3 { Ic::Folder } else { Ic::Drive }, x + 15.0, 45.0, WH, 1.0);
        tb(p, x + 28.0, 45.0, &elide(&d.title(), 12.0, 160.0), WH, 12.0);
        tr(p, x + 266.0, 45.0, &fmt_size(d.d.total), DIM, 12.0);
        bar(p, x + 8.0, 61.0, d.d.total.saturating_sub(d.d.free) as f32 / d.d.total.max(1) as f32, BAR, 52, 10.0);
        t(p, x + 8.0, 79.0, &trf!("zajęte {}", "used {}", fmt_size(d.d.total.saturating_sub(d.d.free))), TX, 12.0);
        trb(p, x + 266.0, 79.0, &trf!("wolne {}", "{} free", fmt_size(d.d.free)), WH, 12.0);
        x += 276.0;
    }
    fill(p, r4(x, 38.0, 1.0, 48.0), LN);
    // gdzie jestem
    let x = x + 9.0;
    let room = r.right() - x - 60.0;
    let sel = a.targets();
    if sel.len() > 1 {
        let s = a.target_sum().0;
        ic(p, Ic::Check, x + 6.0, 45.0, WH, 1.0);
        tb(
            p,
            x + 20.0,
            45.0,
            &format!(
                "{} {}",
                sel.len(),
                trn!(sel.len() as u64, "zaznaczony", "zaznaczone", "zaznaczonych"; "selected", "selected")
            ),
            WH,
            12.0,
        );
        t(p, x, 62.0, &fmt_size(s), TX, 12.0);
        tm(
            p,
            x,
            79.0,
            &trf!(
                "{} zajętego miejsca na {}",
                "{} of used space on {}",
                px_core::fmt_dec(format!("{:.1}%", s as f32 / used as f32 * 100.0)),
                d.letter()
            ),
            DIM,
            12.0,
            room,
        );
    } else if let Some(&k) = sel.first() {
        let cx = a.cx();
        let (s, f) = cx.size(k, false);
        ic(p, if cx.is_dir(k) { Ic::Open } else { Ic::File }, x + 6.0, 45.0, WH, 1.0);
        tb(
            p,
            x + 20.0,
            45.0,
            &elide(
                &trf!(
                    "Jesteś w: {}",
                    "You are in: {}",
                    if k.1 == RKey::Real(ROOT) { a.disks[k.0 as usize].letter() } else { cx.name(k) }
                ),
                12.0,
                room,
            ),
            WH,
            12.0,
        );
        t(
            p,
            x,
            62.0,
            &format!("{} · {} {}", fmt_size(s), fmt_num(f), trn!(f, "plik", "pliki", "plików"; "file", "files")),
            TX,
            12.0,
        );
        let l = match k.1 {
            RKey::Virt(h) => match a.ov.virt[&h].src {
                Some((d, _)) => trf!("przyjdzie z {}", "coming from {}", a.disks[d as usize].letter()),
                None => trf!("nowy folder na {}", "new folder on {}", a.disks[k.0 as usize].letter()),
            },
            RKey::Ghost(d, _) => trf!("przyjdzie z {}", "coming from {}", a.disks[d as usize].letter()),
            RKey::Real(ROOT) => {
                if d.d.root.len() > 3 { tr!("cały folder", "whole folder") } else { tr!("cały dysk", "whole drive") }
                    .into()
            }
            _ => trf!(
                "{} zajętego miejsca na {}",
                "{} of used space on {}",
                px_core::fmt_dec(format!("{:.1}%", s as f32 / used as f32 * 100.0)),
                d.letter()
            ),
        };
        tm(p, x, 79.0, &l, DIM, 12.0, room);
    }
    // dodaj dysk
    let b = r4(r.right() - 36.0, 50.0, 24.0, 24.0);
    let re = ui.interact(b, ui.scope_id().with("add"), Sense::click());
    re.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Pokaż kolejny dysk", "Show another drive"))
    });
    boxed(p, b, if re.hovered() { EDGE } else { BTN }, EDGE);
    ic(p, Ic::Plus, b.center().x, b.center().y, if re.hovered() { WH } else { TX }, 1.0);
    if re.clicked() {
        let v: Vec<menu::Item> = (0..a.disks.len() as u8)
            .filter(|d| !shown.contains(d) && !a.disks[*d as usize].gone)
            .map(|d| menu::act(Ic::Drive, &a.disks[d as usize].title(), "", Cmd::Toggle(d)))
            .chain([
                menu::Item::Sep,
                menu::act(
                    Ic::Folder,
                    tr!("Dodaj folder albo dysk sieciowy…", "Add folder or network drive…"),
                    "",
                    Cmd::PickDialog(Pick::Scan),
                ),
            ])
            .collect();
        a.menu = Some(menu::Menu::new(pos2(r.right() - 12.0, 78.0), v));
    }
}
