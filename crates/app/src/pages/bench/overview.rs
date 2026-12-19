//! Wyniki testów, porównanie i wnioski.
use super::{run::bench_run, *};
use crate::icons::Ic;
use crate::menu;
use crate::pages::*;
use eframe::egui::{Rect, Ui};
use px_core::{fmt_num, fmt_size};

pub(crate) fn bench(a: &mut App, ui: &Ui, r: Rect) {
    if a.bench.is_some() {
        return bench_run(a, ui, r);
    }
    let p = ui.painter().with_clip_rect(r);
    title(&p, r, Some(Ic::Gauge), tr!("Wydajność dysków", "Drive speed"), "");
    let mut ds: Vec<u8> = a.shown().into_iter().filter(|&d| a.disks[d as usize].d.root.len() <= 3).collect();
    for d in 0..a.disks.len() as u8 {
        if !ds.contains(&d) && a.disks[d as usize].d.root.len() <= 3 && !a.disks[d as usize].gone {
            ds.push(d)
        }
    }
    ds.truncate(4);
    let cy = r.top() + 17.0;
    let mut x = r.right() - 12.0;
    let any = ds.iter().any(|&d| a.s.bench.contains_key(&a.disks[d as usize].d.root));
    if button(
        ui,
        r4(x - 136.0, cy - 12.0, 136.0, 24.0),
        tr!("Zapisz raport", "Save report"),
        Some(Ic::File),
        if any { St::Plain } else { St::Off },
    ) {
        a.cmds.push(Cmd::PickDialog(Pick::Report))
    }
    x -= 146.0;
    if button(
        ui,
        r4(x - 160.0, cy - 12.0, 160.0, 24.0),
        tr!("Testuj wszystkie", "Test all drives"),
        Some(Ic::Gauge),
        if ds.is_empty() { St::Off } else { St::Primary },
    ) {
        a.cmds.push(Cmd::Bench(ds.iter().map(|&d| a.disks[d as usize].d.root.clone()).collect(), a.bquick))
    }
    x -= 420.0;
    if let (Some(i), _) = seg(
        ui,
        x,
        cy,
        &[tr!("szybki test, 30 s", "quick test, 30 s"), tr!("pełny, 3 min", "full, 3 min")],
        !a.bquick as usize,
    ) {
        a.bquick = i == 0
    }
    let (l, s) = side(&p, cut(r, 34.0), 400.0f32.min(r.width() * 0.3));
    let pad = 12.0;
    let n = ds.len().max(1) as f32;
    let cw = ((l.width() - pad * (n + 1.0)) / n).min(508.0);
    let res: Vec<Option<px_tools::BenchResult>> =
        ds.iter().map(|&d| a.s.bench.get(&a.disks[d as usize].d.root).and_then(|b| b.first()).cloned()).collect();
    for (i, &d) in ds.iter().enumerate() {
        let k = &a.disks[d as usize];
        let c = r4(l.left() + pad + i as f32 * (cw + pad), l.top() + 12.0, cw, 178.0);
        let low = cw < 400.0; // przycisk nie mieści się obok tekstu
        boxed(&p, c, PAN, EDGE);
        ic(&p, Ic::Drive, c.left() + 19.0, c.top() + 20.0, WH, 1.0);
        tb(&p, c.left() + 34.0, c.top() + 20.0, &elide(&k.title(), 12.0, cw - 190.0), WH, 12.0);
        let b = &res[i];
        if let Some(b) = b.as_ref().filter(|_| !low) {
            tr(&p, c.right() - 12.0, c.top() + 20.0, &format!("test {}", when(b.when)), DIM, 11.0);
        }
        let hx = c.left() + cw * 0.5;
        for (x, l, v, col) in [
            (c.left() + 14.0, tr!("ODCZYT", "READ"), b.as_ref().and_then(|b| b.mbs[0]), RD),
            (hx, tr!("ZAPIS", "WRITE"), b.as_ref().and_then(|b| b.mbs[1]), WR),
        ] {
            t(&p, x, c.top() + 46.0, l, DIM, 10.0);
            tb(
                &p,
                x,
                c.top() + 69.0,
                &menu::mbs(v),
                if v.is_some() { col } else { GD },
                if cw > 380.0 { 20.0 } else { 15.0 },
            );
        }
        line(&p, c.left() + 1.0, c.top() + 92.0, cw - 2.0);
        for (j, (l, v)) in [
            ("model", k.d.model.clone()),
            (tr!("typ", "type"), k.kind()),
            (
                tr!("system plików", "file system"),
                trf!("{}, klaster {} KB", "{}, {} KB cluster", k.d.fs, k.d.cluster / 1024),
            ),
        ]
        .iter()
        .enumerate()
        {
            let y = c.top() + 108.0 + j as f32 * 18.0;
            t(&p, c.left() + 14.0, y, l, DIM, 11.0);
            tm(
                &p,
                c.left() + 120.0,
                y,
                if v.is_empty() { tr!("nieznany", "unknown") } else { v },
                TX,
                11.0,
                cw - 130.0,
            );
        }
        if button_sz(
            ui,
            r4(c.right() - 92.0, if low { c.top() + 8.0 } else { c.bottom() - 29.0 }, 82.0, 21.0),
            tr!("Testuj", "Test"),
            None,
            St::Plain,
            11.0,
        ) {
            a.cmds.push(Cmd::Bench(vec![k.d.root.clone()], a.bquick))
        }
    }
    let mut y = l.top() + 206.0;
    fill(&p, r4(l.left(), y, l.width(), 21.0), THEAD);
    line(&p, l.left(), y + 20.0, l.width());
    t(&p, l.left() + 12.0, y + 10.0, "Test", DIM, 11.0);
    let two = ds.len() == 2;
    let x0 = l.left() + 200.0;
    let cx = (l.width() - 200.0 - if two { 120.0 } else { 12.0 }) / n;
    for (i, &d) in ds.iter().enumerate() {
        t(&p, x0 + i as f32 * cx, y + 10.0, &elide(&a.disks[d as usize].title(), 11.0, cx - 10.0), DIM, 11.0);
    }
    if two {
        tr(&p, l.right() - 14.0, y + 10.0, tr!("Różnica", "Difference"), DIM, 11.0);
    }
    y += 24.0;
    for (i, (name, sub)) in tname().iter().enumerate() {
        tb(&p, l.left() + 12.0, y + 14.0, name, WH, 12.0);
        t(&p, l.left() + 12.0, y + 30.0, sub, DIM, 11.0);
        let v: Vec<f32> = res.iter().map(|b| b.as_ref().and_then(|b| b.mbs[i]).unwrap_or(0.0)).collect();
        let m = v.iter().copied().fold(0.0, f32::max).max(0.001);
        for (j, b) in v.iter().enumerate() {
            let x = x0 + j as f32 * cx;
            let k = (((cx - 110.0) / 5.0) as usize).min(30);
            bar(&p, x, y + 22.0, b / m, rw(i), k, 10.0);
            tr(&p, x + cx - 14.0, y + 22.0, &menu::mbs((*b > 0.0).then_some(*b)), if *b > 0.0 { WH } else { GD }, 12.0);
        }
        if two && v[0] > 0.0 && v[1] > 0.0 {
            let k = v[0] / v[1];
            let (z, w) = if k >= 1.0 { (k, ds[1]) } else { (1.0 / k, ds[0]) };
            tr(
                &p,
                l.right() - 14.0,
                y + 22.0,
                &if z < 1.15 {
                    tr!("podobnie", "similar").into()
                } else {
                    trf!(
                        "{} {}× wolniej",
                        "{} {}× slower",
                        a.disks[w as usize].letter(),
                        if z < 10.0 { px_core::fmt_dec(format!("{z:.1}")) } else { format!("{z:.0}") }
                    )
                },
                if z > 50.0 { RM } else { TX },
                12.0,
            );
        }
        line(&p, l.left(), y + 43.0, l.width());
        y += 44.0;
    }
    let acc: Vec<String> = ds
        .iter()
        .zip(&res)
        .filter_map(|(&d, b)| {
            Some(px_core::fmt_dec(format!("{} {:.1} ms", a.disks[d as usize].letter(), b.as_ref()?.access_ms?)))
        })
        .collect();
    if !acc.is_empty() {
        t(
            &p,
            l.left() + 12.0,
            y + 14.0,
            &trf!("Czas dostępu (64 KB):  {}", "Access time (64 KB):  {}", acc.join("   ")),
            TX,
            12.0,
        );
    }
    t(
        &p,
        l.left() + 12.0,
        y + 36.0,
        tr!(
            "Pasek jest w skali najszybszego dysku w danym teście.",
            "Bars are scaled to the fastest drive in each test."
        ),
        DIM,
        11.0,
    );
    // wnioski
    let (x, e) = (s.left() + 20.0, s.right() - 16.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, tr!("Co to znaczy dla plików", "What it means for your files"), WH, 13.0);
    y += 26.0;
    let mut said = false;
    for (i, &d) in ds.iter().enumerate() {
        let Some(b) = &res[i] else { continue };
        let l = a.disks[d as usize].letter();
        let mut say = |ok: bool, h: String, s: &str, y: &mut f32| {
            ic(&p, if ok { Ic::Check } else { Ic::Warn }, x + 6.0, *y, if ok { AD } else { HIT }, 1.0);
            tb(&p, x + 22.0, *y, &h, WH, 12.0);
            tm(&p, x + 22.0, *y + 16.0, s, DIM, 11.0, e - x - 22.0);
            *y += 40.0;
            said = true
        };
        if let Some(v) = b.mbs[0] {
            say(
                v > 60.0,
                trf!("Wideo i archiwum na {l}", "Video and archives on {l}"),
                if v > 60.0 {
                    tr!("odtwarzanie i kopie działają płynnie", "playback and copies run smoothly")
                } else {
                    tr!("duże pliki będą się długo kopiować", "large files will copy slowly")
                },
                &mut y,
            )
        }
        if let Some(v) = b.mbs[3] {
            if v < 60.0 {
                say(
                    false,
                    trf!("Projekty i programy na {l}", "Projects and apps on {l}"),
                    tr!("start i kompilacja dużo wolniejsze", "startup and builds much slower"),
                    &mut y,
                )
            } else {
                say(
                    true,
                    trf!("Projekty i programy na {l}", "Projects and apps on {l}"),
                    tr!("losowy odczyt jest wystarczająco szybki", "random reads are fast enough"),
                    &mut y,
                )
            }
        }
        if y > s.bottom() - 260.0 {
            break;
        }
    }
    if !said {
        tm(&p, x, y, tr!("Najpierw uruchom test.", "Run a test first."), DIM, 12.0, e - x);
        y += 22.0
    }
    line(&p, x, y, e - x);
    y += 22.0;
    if let Some((&d, b)) =
        a.ov.targets.iter().find_map(|d| Some((d, a.s.bench.get(&a.disks[*d as usize].d.root)?.first()?.mbs[1]?)))
    {
        let inn = a.ov.sum[d as usize].inn;
        if inn > 0 {
            tb(
                &p,
                x,
                y,
                &trf!("Kopiowanie planu na {}", "Copying the plan to {}", a.disks[d as usize].letter()),
                WH,
                13.0,
            );
            t(&p, x, y + 22.0, &trf!("{} przy {}", "{} at {}", fmt_size(inn), menu::mbs(Some(b))), TX, 12.0);
            trb(&p, e, y + 22.0, &trf!("ok. {}", "about {}", hour(inn as f32 / b / 1e6)), WH, 12.0);
            t(&p, x, y + 40.0, tr!("Przy wielu drobnych plikach dłużej.", "Longer with many small files."), DIM, 11.0);
            y += 72.0;
        }
    }
    for &d in &ds {
        let Some(v) = a.s.bench.get(&a.disks[d as usize].d.root).filter(|v| v.len() > 1) else { continue };
        if y > s.bottom() - 110.0 {
            break;
        }
        tb(&p, x, y, &trf!("Poprzednie testy {}", "Earlier tests {}", a.disks[d as usize].letter()), WH, 13.0);
        tr(&p, e, y, "MB/s", DIM, 11.0);
        y += 22.0;
        let best = v.iter().skip(1).filter_map(|b| b.mbs[0]).fold(0.0, f32::max);
        for (i, b) in v.iter().take(4).enumerate() {
            t(&p, x, y, &when(b.when), DIM, 12.0);
            let z = |v: Option<f32>| v.map_or("—".into(), |v| fmt_num(v as u64));
            tr(
                &p,
                e - 80.0,
                y,
                &z(b.mbs[0]),
                if i == 0 && b.mbs[0].is_some_and(|v| v < best * 0.8) { HIT } else { RD },
                12.0,
            );
            tr(&p, e, y, &z(b.mbs[1]), WR, 12.0);
            y += 18.0
        }
        y += 16.0;
    }
}
