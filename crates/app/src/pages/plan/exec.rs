//! Trwające wykonywanie planu.
use super::*;
use crate::icons::Ic;
use eframe::egui::{Rect, Ui};
use px_core::{fmt_num, fmt_size};
use px_plan::{Kind, Status};
use std::sync::atomic::Ordering::Relaxed;

pub(crate) fn exec(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let Some(e) = &mut a.exec else {
        t(&p, r.left() + 34.0, r.top() + 40.0, tr!("Nic się teraz nie wykonuje.", "Nothing is running."), DIM, 12.0);
        return;
    };
    let now = e.p.now();
    let (tot, done, files, err) = (e.p.total.load(Relaxed), now.done, now.files, e.p.errors.load(Relaxed));
    let st = e.p.status.lock().unwrap().clone();
    let cur = now.lanes.first().map_or(e.p.current.lock().unwrap().clone(), |l| l.current.clone());
    let log: Vec<_> = e.p.log.lock().unwrap().iter().rev().take(20).cloned().collect();
    let el = e.start.elapsed().as_secs_f32();
    // prędkość z ostatnich 5 sekund
    if e.speed.last().is_none_or(|s| el - s.0 > 0.5) {
        e.speed.push((el, done));
        if e.speed.len() > 11 {
            e.speed.remove(0);
        }
    }
    let (f, l) = (e.speed[0], *e.speed.last().unwrap());
    let v = if l.0 > f.0 { (l.1.saturating_sub(f.1)) as f32 / (l.0 - f.0) } else { 0.0 };
    let (paused, stop) = (e.p.pause.load(Relaxed), e.p.stop.load(Relaxed));
    let job = e.p.clone();
    let ops = e.plan.ops.clone();
    let (lft, s) = side(&p, r, 400.0f32.min(r.width() * 0.42));
    let n = st.iter().filter(|s| matches!(s, Status::Done | Status::Failed(..) | Status::Skipped)).count();
    let x = lft.left() + 12.0;
    let w0 = lft.width() - 24.0;
    tb(
        &p,
        x,
        r.top() + 17.0,
        &trf!(
            "{} {} z {}",
            "{} {} of {}",
            if paused { tr!("Wstrzymane na", "Paused at") } else { tr!("Wykonuję", "Running") },
            (n + 1).min(ops.len()),
            ops.len()
        ),
        WH,
        13.0,
    );
    trb(&p, x + w0, r.top() + 17.0, &trf!("{} z {}", "{} of {}", fmt_size(done), fmt_size(tot)), WH, 12.0);
    bar(
        &p,
        x,
        r.top() + 36.0,
        if tot > 0 { done as f32 / tot as f32 } else { n as f32 / ops.len().max(1) as f32 },
        WH,
        (w0 / 5.0) as usize,
        10.0,
    );
    tm(&p, x, r.top() + 54.0, &tail(&cur, (w0 / (12.0 * CW)) as usize), DIM, 12.0, w0);
    let rows: Vec<_> = ops
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let (t, c, ic) = match st.get(i) {
                Some(Status::Done) => (
                    if matches!(o.kind, Kind::Move | Kind::Copy) {
                        tr!("sprawdzony", "verified")
                    } else {
                        tr!("gotowe", "done")
                    }
                    .to_string(),
                    AD,
                    Ic::Check,
                ),
                Some(Status::Running) => (tr!("trwa", "running").into(), WH, Ic::Move),
                Some(Status::Failed(_, e)) => (e.clone(), RM, Ic::Cross),
                Some(Status::Skipped) => (tr!("pominięty", "skipped").into(), DIM, Ic::Cross),
                _ => (tr!("czeka", "waiting").into(), DIM, Ic::Move),
            };
            (o.clone(), op_size(a, i), t, c, ic)
        })
        .collect();
    op_rows(a, ui, cut(lft, 68.0), "exec", &rows);
    let (x, e) = (s.left() + 20.0, s.right() - 20.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, tr!("Teraz", "Now"), WH, 13.0);
    y += 26.0;
    for (l, v, c) in [
        (
            tr!("prędkość", "speed"),
            if v > 0.0 { format!("{} MB/s", fmt_num((v / 1e6) as u64)) } else { "—".into() },
            WH,
        ),
        (
            tr!("zostało", "left"),
            if v > 1e5 { trf!("ok. {}", "about {}", hour((tot - done.min(tot)) as f32 / v)) } else { "—".into() },
            WH,
        ),
        (tr!("skopiowane pliki", "files copied"), fmt_num(files), WH),
        (tr!("błędy", "errors"), err.to_string(), if err > 0 { RM } else { WH }),
        (tr!("trwa", "elapsed"), hour(el), WH),
    ] {
        t(&p, x, y, l, DIM, 12.0);
        tr(&p, e, y, &v, c, 12.0);
        y += 19.0
    }
    y += 14.0;
    tb(&p, x, y, tr!("Dziennik", "Log"), WH, 13.0);
    y += 24.0;
    for (h, l, bad) in log {
        if y > s.bottom() - 150.0 {
            break;
        }
        t(&p, x, y, &h, DIM, 12.0);
        tm(&p, x + 72.0, y, &l, if bad { RM } else { TX }, 12.0, e - x - 72.0);
        y += 19.0
    }
    let b = s.bottom();
    t(
        &p,
        x,
        b - 124.0,
        tr!("Po zatrzymaniu oryginał bieżącego folderu", "If stopped, the current folder's original"),
        DIM,
        11.0,
    );
    t(
        &p,
        x,
        b - 108.0,
        tr!("zostaje na miejscu, a niepełna kopia znika.", "stays in place and the partial copy is removed."),
        DIM,
        11.0,
    );
    if button(
        ui,
        r4(x, b - 90.0, e - x, 32.0),
        if paused { tr!("Wznów", "Resume") } else { tr!("Wstrzymaj", "Pause") },
        Some(if paused { Ic::Move } else { Ic::Pause }),
        if stop { St::Off } else { St::Plain },
    ) {
        job.pause.store(!paused, Relaxed)
    }
    if button(
        ui,
        r4(x, b - 50.0, e - x, 32.0),
        if stop { tr!("Zatrzymuję…", "Stopping…") } else { tr!("Zatrzymaj", "Stop") },
        Some(Ic::Cross),
        if stop { St::Off } else { St::Plain },
    ) {
        job.stop.store(true, Relaxed);
        job.pause.store(false, Relaxed)
    }
}
