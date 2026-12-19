//! Panel bez drzewa: postęp skanu albo zachęta do skanowania.
use super::*;
use crate::icons::Ic;
use crate::panes::{pct, preset};
use eframe::egui::{Rect, Ui};
use px_core::{fmt_num, fmt_size};

pub(crate) fn empty(a: &mut App, ui: &Ui, r: Rect, d: u8) {
    let p = ui.painter().with_clip_rect(r);
    let x = &a.disks[d as usize];
    let (l, y) = (r.left() + 34.0, r.top() + 46.0);
    if let Some(j) = &x.job {
        use std::sync::atomic::Ordering::Relaxed;
        if j.load {
            t(&p, l, y, tr!("Wczytuję zapisany skan…", "Loading the saved scan…"), DIM, 13.0);
            return;
        }
        let mut top = j.p.top.lock().unwrap().clone();
        top.sort_by_key(|x| std::cmp::Reverse(x.1));
        let all = j.p.bytes.load(Relaxed).max(top.iter().map(|x| x.1).sum()).max(1);
        let (h, f, s, ind) = preset(a.s.dense);
        let c = cols(r.width(), false, a.s.cols.get(&x.d.root).copied().unwrap_or_default());
        head_row(&p, r, &c, None, "Folder");
        let mut y = r.top() + 21.0 + h / 2.0;
        let row = |y: f32, depth: f32, last: bool, i: Ic, name: &str, b: u64, n: u64| {
            let x = r.left() + 14.0 + ind * depth;
            if depth > 0.0 {
                fill(&p, r4(x - ind, y - h / 2.0, 1.0, if last { h / 2.0 } else { h }), GD);
                fill(&p, r4(x - ind, y, ind + 7.0, 1.0), GD)
            }
            ic(&p, i, x + 17.0, y, WH, 1.0);
            let q = b as f32 / all as f32;
            let end = c.bar.map_or(c.pct - 50.0, |b| b.0 - 10.0) + r.left();
            tm(&p, x + 29.0, y, name, WH, f, end - x - 29.0);
            if let Some((bx, n)) = c.bar {
                bar(&p, r.left() + bx, y, q, BAR, n, 10.0)
            }
            tr(&p, r.left() + c.pct, y, &pct(q), DIM, s);
            tr(&p, r.left() + c.size, y, &fmt_size(b), WH, f);
            if let Some(fx) = c.files {
                tr(&p, r.left() + fx, y, &fmt_num(n), DIM, s);
            }
        };
        row(y, 0.0, false, Ic::Drive, &x.letter(), all, j.p.files.load(Relaxed));
        let n = top.len().min(((r.height() - 70.0) / h).max(0.0) as usize);
        for (i, (name, b, k)) in top.iter().take(n).enumerate() {
            y += h;
            row(y, 1.0, i + 1 == n, Ic::Folder, name, *b, *k)
        }
        t(&p, l, y + h + 6.0, tr!("Wyniki pojawiają się na bieżąco.", "Results appear as they come."), DIM, 12.0);
        return;
    }
    let mut y = y;
    match &x.err {
        Some(e) => {
            ic(&p, Ic::Warn, l + 6.0, y, HIT, 1.0);
            tb(&p, l + 22.0, y, tr!("Skan się nie udał", "The scan failed"), WH, 13.0);
            y += 20.0;
            tm(&p, l + 22.0, y, e, DIM, 12.0, r.right() - l - 30.0);
        }
        None => {
            tb(&p, l, y, &trf!("{} nie był jeszcze skanowany", "{} has not been scanned yet", x.title()), WH, 13.0);
            y += 20.0;
            t(
                &p,
                l,
                y,
                tr!("Skan tylko czyta, niczego nie zmienia.", "Scanning only reads, it changes nothing."),
                DIM,
                12.0,
            );
        }
    }
    let snap = x.snap;
    if button(ui, r4(l, y + 18.0, 120.0, 26.0), tr!("Skanuj", "Scan"), Some(Ic::Scan), St::Primary) {
        a.cmds.push(Cmd::Scan(d, None))
    }
    if snap
        && button(
            ui,
            r4(l + 128.0, y + 18.0, 190.0, 26.0),
            tr!("Wczytaj ostatni skan", "Load last scan"),
            Some(Ic::File),
            St::Plain,
        )
    {
        a.cmds.push(Cmd::LoadSnap(d))
    }
}
