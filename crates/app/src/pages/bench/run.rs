//! Trwający test dysku.
use super::*;
use crate::icons::Ic;
use crate::menu;
use crate::pages::*;
use eframe::egui::{Rect, Ui};
use px_core::{fmt_num, fmt_size};
use std::sync::atomic::Ordering::Relaxed;

pub(crate) fn bench_run(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let j = a.bench.as_ref().unwrap();
    let root = j.root.trim_end_matches('\\').to_string();
    let step = (j.p.step.load(Relaxed) as usize).min(5);
    let sam = j.p.samples.lock().unwrap().clone();
    let res = j.p.result.lock().unwrap().clone();
    let (quick, el, wr) = (j.quick, j.start.elapsed().as_secs_f32(), j.p.written.load(Relaxed));
    let file = format!("{}pixtree-test.tmp", bench_dir(&j.root, a.admin));
    title(
        &p,
        r,
        Some(Ic::Gauge),
        &format!("Test dysku {root}"),
        &format!("test {}, krok {} z 6", if quick { "szybki" } else { "pełny" }, step + 1),
    );
    if button(ui, r4(r.right() - 112.0, r.top() + 5.0, 100.0, 24.0), "Stop", Some(Ic::Cross), St::Plain) {
        a.cmds.push(Cmd::BenchStop)
    }
    let (l, s) = side(&p, cut(r, 34.0), 400.0f32.min(r.width() * 0.3));
    let (x, w0) = (l.left() + 12.0, l.width() - 24.0);
    let mut y = l.top() + 24.0;
    tb(&p, x, y, TNAME[step].0, WH, 13.0);
    let total = if quick { 30.0 } else { 180.0 };
    tr(
        &p,
        x + w0,
        y,
        &if el < total { format!("zostało ok. {}", hour(total - el)) } else { "już kończę".into() },
        DIM,
        12.0,
    );
    y += 22.0;
    bar(&p, x, y, (el / total).min(0.99), WH, (w0 / 5.0) as usize, 10.0);
    y += 30.0;
    let ch = r4(x + 46.0, y, w0 - 46.0, (l.bottom() - y - 110.0).max(80.0));
    let max = sam.iter().map(|s| s.2).fold(10.0, f32::max) * 1.12;
    let u = {
        let e = 10f32.powf((max / 3.0).log10().floor());
        let k = max / 3.0 / e;
        e * if k < 1.5 {
            1.0
        } else if k < 3.5 {
            2.0
        } else if k < 7.5 {
            5.0
        } else {
            10.0
        }
    };
    t(&p, x, y - 12.0, "MB/s", DIM, 11.0);
    let mut v = 0.0;
    while v <= max {
        let gy = ch.bottom() - v / max * ch.height();
        line(&p, ch.left(), gy.round(), ch.width());
        tr(&p, ch.left() - 8.0, gy, &fmt_num(v as u64), DIM, 11.0);
        v += u
    }
    let t1 = sam.iter().map(|s| s.1).fold(5.0, f32::max).max(5.0);
    let span = t1 * 1.05;
    for (i, s) in sam.iter().enumerate() {
        let px = ch.left() + s.1 / span * ch.width();
        let prev = if i > 0 && sam[i - 1].1 <= s.1 { sam[i - 1].1 } else { 0.0 };
        let bw = ((s.1 - prev) / span * ch.width() - 1.0).clamp(1.0, 14.0);
        let h = s.2 / max * ch.height();
        fill(&p, r4(px - bw, ch.bottom() - h, bw, h), rw(s.0.min(5) as usize));
    }
    t(&p, ch.left(), ch.bottom() + 14.0, "0 s", DIM, 11.0);
    tr(&p, ch.right(), ch.bottom() + 14.0, &format!("{span:.0} s"), DIM, 11.0);
    let cur: Vec<f32> = sam.iter().filter(|s| s.0 as usize == step).map(|s| s.2).collect();
    let y = l.bottom() - 58.0;
    let f = |v: f32| menu::mbs(Some(v));
    for (i, (l, v)) in [
        ("teraz", cur.last().map_or("—".into(), |v| f(*v))),
        ("średnio", if cur.is_empty() { "—".into() } else { f(cur.iter().sum::<f32>() / cur.len() as f32) }),
        ("najwolniej", cur.iter().copied().reduce(f32::min).map_or("—".into(), f)),
        ("zapisano", fmt_size(wr)),
    ]
    .iter()
    .enumerate()
    {
        let x = x + i as f32 * w0 / 4.0;
        t(&p, x, y, l, DIM, 11.0);
        tb(&p, x, y + 22.0, v, if i == 0 { rw(step) } else { WH }, 15.0);
    }
    let (x, e) = (s.left() + 20.0, s.right() - 16.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, "Kroki", WH, 13.0);
    y += 28.0;
    for (i, (n, _)) in TNAME.iter().enumerate() {
        if i == step {
            fill(&p, r4(s.left() + 1.0, y - 12.0, s.width() - 1.0, 24.0), SELB)
        }
        let done = res.mbs[i].is_some();
        if done {
            ic(&p, Ic::Check, x + 6.0, y, AD, 1.0)
        } else if i == step {
            ic(&p, Ic::Gauge, x + 6.0, y, WH, 1.0)
        }
        t(&p, x + 24.0, y, n, if done || i == step { WH } else { DIM }, 12.0);
        tr(
            &p,
            e,
            y,
            &if done {
                menu::mbs(res.mbs[i])
            } else if i == step {
                "trwa".into()
            } else {
                "czeka".into()
            },
            if done {
                rw(i)
            } else if i == step {
                WH
            } else {
                DIM
            },
            12.0,
        );
        y += 24.0;
    }
    line(&p, x, y + 4.0, e - x);
    y += 28.0;
    tb(&p, x, y, "Bezpieczeństwo", WH, 13.0);
    for (i, l) in [
        "Test nie rusza Twoich plików.",
        "Zapis idzie do jednego pliku tymczasowego,",
        "który znika na końcu, także po Stop.",
    ]
    .iter()
    .enumerate()
    {
        t(&p, x, y + 24.0 + i as f32 * 18.0, l, TX, 12.0);
    }
    t(&p, x, y + 88.0, &format!("Plik: {file}"), DIM, 11.0);
    ic(&p, Ic::Warn, x + 6.0, y + 118.0, HIT, 1.0);
    t(&p, x + 22.0, y + 118.0, &format!("Nie kopiuj teraz nic na {root}"), WH, 12.0);
    t(&p, x + 22.0, y + 134.0, "inna praca na dysku zaniży wynik", DIM, 11.0);
}
