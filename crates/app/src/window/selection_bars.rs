//! Pasek trafień szukania i pasek działań na wielu zaznaczonych.
use super::*;
use crate::icons::Ic;
use crate::menu;
use eframe::egui::{self, pos2, Rect, Ui};
use px_core::{fmt_num, fmt_size};

pub(crate) fn hit_bar(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter();
    fill(p, r, egui::Color32::from_rgb(0x1C, 0x1A, 0x10));
    line(p, r.left(), r.bottom() - 1.0, r.width());
    let cy = r.center().y;
    if let Some(e) = &a.qerr {
        tm(p, 12.0, cy, e, RM, 12.0, r.width() - 24.0);
        return;
    }
    let Some(h) = &a.hits else {
        t(p, 12.0, cy, tr!("Szukam…", "Searching…"), DIM, 12.0);
        return;
    };
    let n = h.list.len() as u64;
    tb(
        p,
        12.0,
        cy,
        &format!(
            "{} {} · {}",
            fmt_num(n),
            trn!(n, "trafienie", "trafienia", "trafień"; "match", "matches"),
            fmt_size(h.size)
        ),
        HIT,
        12.5,
    );
    let c = a.cur();
    let free = h.free.get(&c).copied().unwrap_or(0);
    let segs = [
        tr!("reszta na szaro", "grey out the rest"),
        tr!("tylko trafienia", "matches only"),
        tr!("zaznaczone", "selected"),
    ];
    let sw: f32 = segs.iter().map(|s| (w(s, 12.0) + 18.0).round() + 4.0).sum();
    let x = r.right() - 12.0 - sw;
    let (s, _) = seg(ui, x, cy, &segs, a.qmode as usize);
    if let Some(i) = s {
        a.qmode = i as u8;
        a.rev += 1;
        for d in a.shown() {
            a.view(d).scroll = 0.0
        }
    }
    let l = trf!("Zaznacz niechronione ({})", "Select unprotected ({})", fmt_num(free as u64));
    let bw = w(&l, 12.0) + 40.0;
    if button(
        ui,
        r4(x - bw - 12.0, cy - 11.0, bw, 22.0),
        &l,
        Some(Ic::Check),
        if free > 0 { St::Plain } else { St::Off },
    ) {
        a.cmds.push(Cmd::SelectHits)
    }
}
/// Dolny pasek działań na wielu zaznaczonych.
pub(crate) fn bulk(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter();
    fill(p, r, PAN);
    line(p, r.left(), r.top(), r.width());
    let sel = a.views.get(&a.cur()).map_or(0, |v| v.sel.len());
    let v = if sel > 0 { a.targets() } else { Default::default() };
    let (s, f) = if sel > 0 { a.target_sum() } else { (0, 0) };
    let n = v.len() as u64;
    tb(
        p,
        12.0,
        r.top() + 15.0,
        &if n == 0 {
            tr!("Nic nie zaznaczono", "Nothing selected").into()
        } else {
            trf!(
                "Zaznaczone: {n} {} · {}",
                "Selected: {n} {} · {}",
                trn!(n, "element", "elementy", "elementów"; "item", "items"),
                fmt_size(s)
            )
        },
        WH,
        12.0,
    );
    let sub = match &a.hits {
        Some(h) if !h.prot.is_empty() => {
            let n = h.prot.len() as u64;
            format!(
                "{} {} ({})",
                fmt_num(n),
                trn!(
                    n,
                    "chroniony zostaje na miejscu",
                    "chronione zostają na miejscu",
                    "chronionych zostaje na miejscu";
                    "protected item stays in place",
                    "protected items stay in place"
                ),
                fmt_size(h.prot_size)
            )
        }
        _ if n > 0 => format!("{} {}", fmt_num(f), trn!(f, "plik", "pliki", "plików"; "file", "files")),
        _ => String::new(),
    };
    t(p, 12.0, r.top() + 31.0, &sub, DIM, 11.0);
    let on = n > 0;
    let y = r.top() + 9.0;
    let o = |s: St| if on { s } else { St::Off };
    let z = r.right() - 12.0;
    if button(ui, r4(z - 140.0, y, 140.0, 26.0), tr!("Usuń na stałe…", "Delete forever…"), None, o(St::Danger)) {
        if let Some(&k) = v.first() {
            let mut m = menu::row_menu(a, k, pos2(z - 250.0, y - 170.0), false);
            m.items.retain(|i| matches!(i, menu::Item::Act(a) if a.danger));
            m.confirm = true;
            a.menu = Some(m)
        }
    }
    if button(ui, r4(z - 268.0, y, 120.0, 26.0), tr!("Do Kosza", "Recycle"), Some(Ic::Trash), o(St::Plain)) {
        a.cmds.push(Cmd::Recycle)
    }
    if button(ui, r4(z - 416.0, y, 140.0, 26.0), tr!("Dodaj do planu", "Add to plan"), Some(Ic::Plus), o(St::Primary)) {
        a.cmds.push(Cmd::PlanDel)
    }
    if button(ui, r4(z - 544.0, y, 120.0, 26.0), tr!("Odznacz", "Deselect"), Some(Ic::Cross), o(St::Plain)) {
        a.cmds.push(Cmd::ClearSel)
    }
}
