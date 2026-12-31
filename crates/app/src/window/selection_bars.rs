//! Pasek trafień szukania i pasek działań na wielu zaznaczonych.
use super::*;
use crate::icons::Ic;
use crate::menu;
use eframe::egui::{self, pos2, Rect, Ui};
use px_core::{fmt_num, fmt_size};

/// Zwraca swoją wysokość: w wąskim oknie filtry schodzą do drugiego rzędu.
pub(crate) fn hit_bar(a: &mut App, ui: &Ui, body: Rect) -> f32 {
    const ROW: f32 = 33.0;
    let p = ui.painter();
    let funs = menu::find(a, &a.query);
    let c = a.cur();
    let (n, free) = a.hits.as_ref().map_or((0, 0), |h| (h.list.len() as u64, h.free.get(&c).copied().unwrap_or(0)));
    let (l, col) = match (&a.qerr, &a.hits) {
        (Some(e), _) => (e.clone(), RM),
        (_, None) => (tr!("Szukam…", "Searching…").into(), DIM),
        (_, Some(h)) => {
            let what = trn!(n, "plik", "pliki", "plików"; "file", "files");
            let hit = trn!(n, "trafienie", "trafienia", "trafień"; "match", "matches");
            (if n == 0 { format!("0 {what}") } else { format!("{} {hit} · {}", fmt_num(n), fmt_size(h.size)) }, HIT)
        }
    };
    let segs = [
        tr!("reszta na szaro", "grey out the rest"),
        tr!("tylko trafienia", "matches only"),
        tr!("zaznaczone", "selected"),
    ];
    let sw: f32 = segs.iter().map(|s| (w(s, 12.0) + 18.0).round() + 4.0).sum();
    let all = trf!("Zaznacz niechronione ({})", "Select unprotected ({})", fmt_num(free as u64));
    let all = if sw + w(&all, 12.0) + 76.0 > body.width() {
        trf!("Zaznacz ({})", "Select ({})", fmt_num(free as u64))
    } else {
        all
    };
    let bw = w(&all, 12.0) + 40.0;
    let head = tr!("Funkcje:", "Functions:");
    let fw = |f: &menu::Act| w(&f.label, 12.0) + 52.0;
    let mut left = 24.0 + w(&l, 12.5);
    if !funs.is_empty() {
        left += 12.0 + w(head, 12.0) + funs.iter().map(|f| fw(f) + 8.0).sum::<f32>()
    }
    let two = n > 0 && left + sw + bw + 36.0 > body.width();
    let r = r4(body.left(), body.top(), body.width(), if two { 2.0 * ROW } else { ROW });
    fill(p, r, egui::Color32::from_rgb(0x1C, 0x1A, 0x10));
    line(p, r.left(), r.bottom() - 1.0, r.width());
    let cy = r.top() + ROW / 2.0;
    if a.qerr.is_some() {
        tm(p, 12.0, cy, &l, col, 12.0, r.width() - 24.0);
    } else {
        tb(p, 12.0, cy, &l, col, 12.5);
    }
    if a.qerr.is_none() && !funs.is_empty() {
        let mut x = 24.0 + w(&l, 12.5);
        t(p, x, cy, head, DIM, 12.0);
        x += w(head, 12.0) + 10.0;
        // strzałkę Enter ma tylko ta funkcja, którą Enter naprawdę zacznie
        let first = funs.iter().position(|f| a.hits.is_some() && n == 0 && menu::by_enter(&f.cmd));
        for (i, f) in funs.iter().enumerate() {
            let q = r4(x, cy - 11.0, fw(f), 22.0);
            if q.right() > r.right() - 4.0 {
                break;
            }
            let l = if first == Some(i) { format!("{} ↵", f.label) } else { f.label.clone() };
            if button(ui, q, &l, f.ic, St::Plain) {
                a.end_search();
                a.cmds.push(f.cmd.clone())
            }
            x = q.right() + 8.0
        }
    }
    // zero plików: nie ma czego filtrować ani zaznaczać
    if n == 0 {
        return r.height();
    }
    let cy = r.bottom() - ROW / 2.0;
    let x = r.right() - 12.0 - sw;
    let (s, _) = seg(ui, x, cy, &segs, a.qmode as usize);
    if let Some(i) = s {
        a.qmode = i as u8;
        a.rev += 1;
        for d in a.shown() {
            a.view(d).scroll = 0.0
        }
    }
    let on = if free > 0 { St::Plain } else { St::Off };
    if button(ui, r4(x - bw - 12.0, cy - 11.0, bw, 22.0), &all, Some(Ic::Check), on) {
        a.cmds.push(Cmd::SelectHits)
    }
    r.height()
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
    let small = r.width() < 820.0; // obok czatu
    tb(
        p,
        12.0,
        r.top() + 15.0,
        &if n == 0 {
            tr!("Nic nie zaznaczono", "Nothing selected").into()
        } else {
            let l = trn!(n, "element", "elementy", "elementów"; "item", "items");
            let l = format!("{n} {l} · {}", fmt_size(s));
            if small {
                l
            } else {
                trf!("Zaznaczone: {l}", "Selected: {l}")
            }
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
    tm(p, 12.0, r.top() + 31.0, &sub, DIM, 11.0, r.width() - if small { 440.0 } else { 570.0 });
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
    // w wąskim pasku zostają działania; odznacza też Esc
    if !small && button(ui, r4(z - 544.0, y, 120.0, 26.0), tr!("Odznacz", "Deselect"), Some(Ic::Cross), o(St::Plain)) {
        a.cmds.push(Cmd::ClearSel)
    }
}
