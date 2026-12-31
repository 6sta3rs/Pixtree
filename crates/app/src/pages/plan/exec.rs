//! Trwające wykonywanie planu.
use super::*;
use crate::planning::eta::{ends, span, Before};
use px_core::fmt_num;
use px_plan::{Lane, Status};
use std::sync::atomic::Ordering::Relaxed;

pub(crate) fn exec(a: &mut App, ui: &Ui, r: Rect) {
    let r = steps(a, ui, r, 2, 0);
    let p = ui.painter().with_clip_rect(r);
    let Some(e) = &a.exec else {
        t(&p, r.left() + 34.0, r.top() + 40.0, tr!("Nic się teraz nie wykonuje.", "Nothing is running."), DIM, 12.0);
        return;
    };
    let job = e.p.clone();
    let now = job.now();
    let (total, err) = (job.total.load(Relaxed), job.errors.load(Relaxed));
    let st = job.status.lock().unwrap().clone();
    let start = job.current.lock().unwrap().clone();
    let log: Vec<_> = job.log.lock().unwrap().iter().rev().take(20).cloned().collect();
    let (paused, stop) = (job.pause.load(Relaxed), job.stop.load(Relaxed));
    let (left, part, run, before) = (e.eta.left, e.eta.part, e.eta.run, e.before.clone());
    let el = e.start.elapsed().as_secs_f32();
    let (l, s) = side(&p, r, 400.0f32.min(r.width() * 0.42));
    // najpierw to, o co pyta czekający człowiek: ile jeszcze i o której
    let head = if stop {
        tr!("Zatrzymuję…", "Stopping…").to_string()
    } else if paused {
        tr!("Wstrzymane", "Paused").into()
    } else {
        match left {
            Some(s) if part < 1.0 => {
                let (a, b) = ends(s);
                let at = if a == b { a } else { format!("{a}–{b}") };
                trf!("Zostało {}, koniec {at}", "{} left, ends {at}", span(s))
            }
            _ => tr!("Obliczam, ile zostało…", "Working out the time left…").into(),
        }
    };
    let (x, w0) = (l.left() + 12.0, l.width() - 24.0);
    let size = trf!("{} z {}", "{} of {}", fmt_size(now.done.min(total)), fmt_size(total));
    tb(&p, x, r.top() + 19.0, &elide(&head, 13.0, w0 - w(&size, 12.0) - 16.0), WH, 13.0);
    if total > 0 {
        trb(&p, x + w0, r.top() + 19.0, &size, WH, 12.0);
    }
    let n = st.iter().filter(|s| matches!(s, Status::Done | Status::Failed(..) | Status::Skipped)).count();
    let f = if part > 0.0 { part } else { n as f32 / st.len().max(1) as f32 };
    bar(&p, x, r.top() + 38.0, f, WH, (w0 / 5.0) as usize, 10.0);
    let all = st.len();
    let cur = match &now.lanes[..] {
        [] => start,
        [q] => trf!("Gotowe {n} z {all}, teraz: {}", "Done {n} of {all}, now: {}", q.current),
        v => trf!("Gotowe {n} z {all}, naraz trwają {}", "Done {n} of {all}, {} at once", v.len()),
    };
    tm(&p, x, r.top() + 57.0, &tail(&cur, (w0 / (12.0 * CW)) as usize), DIM, 12.0, w0);
    let rows = rows(&e.plan.ops, &e.sizes, &st, &job.jobs.lock().unwrap(), &now.lanes, e.o.hash);
    op_rows(a, ui, cut(l, 72.0), "exec", &rows);
    let (x, e) = (s.left() + 20.0, s.right() - 20.0);
    let mut y = s.top() + 24.0;
    tb(&p, x, y, tr!("Teraz", "Now"), WH, 13.0);
    y += 26.0;
    let speed = if run > 5.0 && now.done > 0 { now.done as f64 / run / 1e6 } else { 0.0 };
    let guess = match before {
        Before::About(s, _) => span(s),
        _ => String::new(),
    };
    for (l, v, c) in [
        (
            tr!("średnia prędkość", "average speed"),
            if speed >= 1.0 { format!("{} MB/s", fmt_num(speed as u64)) } else { String::new() },
            WH,
        ),
        (tr!("minęło", "elapsed"), hour(el), WH),
        (tr!("szacunek przed startem", "estimate before the start"), guess, WH),
        (tr!("gotowe pliki", "files done"), fmt_num(now.files), WH),
        (tr!("błędy", "errors"), err.to_string(), if err > 0 { RM } else { WH }),
    ] {
        if !v.is_empty() {
            t(&p, x, y, l, DIM, 12.0);
            tr(&p, e, y, &v, c, 12.0);
            y += 19.0
        }
    }
    y += 14.0;
    let end = s.bottom() - 150.0;
    if y + 24.0 < end && !log.is_empty() {
        tb(&p, x, y, tr!("Dziennik", "Log"), WH, 13.0);
        y += 24.0;
    }
    for (h, l, bad) in log {
        if y > end {
            break;
        }
        t(&p, x, y, &h, DIM, 12.0);
        tm(&p, x + 72.0, y, &l, if bad { RM } else { TX }, 12.0, e - x - 72.0);
        y += 19.0
    }
    let b = s.bottom();
    let safe = [
        tr!("Zatrzymanie jest bezpieczne: oryginał zostaje,", "Stopping is safe: the original stays"),
        tr!("a niepełna kopia znika.", "and the partial copy is removed."),
    ];
    t(&p, x, b - 124.0, safe[0], DIM, 11.0);
    t(&p, x, b - 108.0, safe[1], DIM, 11.0);
    let off = if stop { St::Off } else { St::Plain };
    let (l, i) = if paused { (tr!("Wznów", "Resume"), Ic::Move) } else { (tr!("Wstrzymaj", "Pause"), Ic::Pause) };
    if button(ui, r4(x, b - 90.0, e - x, 32.0), l, Some(i), off) {
        job.pause.store(!paused, Relaxed)
    }
    let l = if stop { tr!("Zatrzymuję…", "Stopping…") } else { tr!("Zatrzymaj", "Stop") };
    if button(ui, r4(x, b - 50.0, e - x, 32.0), l, Some(Ic::Cross), off) {
        job.stop.store(true, Relaxed);
        job.pause.store(false, Relaxed)
    }
}
type Row = (Op, u64, String, Color32, Ic);
/// Trwające na górze, reszta w kolejności planu.
fn rows(ops: &[Op], sizes: &[u64], st: &[Status], jobs: &[px_plan::Job], lanes: &[Lane], hash: bool) -> Vec<Row> {
    let mut order: Vec<usize> = (0..ops.len()).collect();
    order.sort_by_key(|&i| st.get(i) != Some(&Status::Running));
    let row = |i: usize| {
        let (o, all) = (&ops[i], jobs.get(i).map_or(0, |j| j.bytes));
        let (t, c, ic) = match st.get(i) {
            Some(Status::Running) => {
                let part = |n: u64| (n.min(all) * 100).checked_div(all).unwrap_or(0);
                let l = match lanes.iter().find(|l| l.op == i) {
                    Some(l) if all == 0 || l.done == 0 && l.checked == 0 => tr!("trwa", "running").to_string(),
                    Some(_) if o.kind == Kind::Delete => tr!("usuwam", "deleting").into(),
                    // sprawdzanie zwykle trwa dłużej niż samo kopiowanie, więc nie może wyglądać na zastój
                    Some(l) if l.done >= all && hash => {
                        trf!("sprawdzam {}%", "checking {}%", part(l.checked))
                    }
                    Some(l) => trf!("kopiuję {}%", "copying {}%", part(l.done)),
                    None => tr!("trwa", "running").into(),
                };
                (l, WH, Ic::Move)
            }
            Some(s @ (Status::Done | Status::Failed(..) | Status::Skipped)) => finished(o, s),
            _ => (tr!("czeka", "waiting").into(), DIM, Ic::Pause),
        };
        (o.clone(), sizes.get(i).copied().unwrap_or(0), t, c, ic)
    };
    order.into_iter().map(row).collect()
}
/// Stan zakończonej operacji, taki sam w trakcie i w wyniku.
pub(super) fn finished(o: &Op, s: &Status) -> (String, Color32, Ic) {
    match s {
        Status::Done if matches!(o.kind, Kind::Move | Kind::Copy) => {
            (tr!("sprawdzone", "verified").into(), AD, Ic::Check)
        }
        Status::Done => (tr!("gotowe", "done").into(), AD, Ic::Check),
        // powód jest na karcie i w dzienniku
        Status::Failed(px_plan::Why::Held, _) => (tr!("czeka na inną", "waits").into(), DIM, Ic::Pause),
        Status::Failed(..) => (tr!("nie udało się", "failed").into(), RM, Ic::Cross),
        _ => (tr!("pominięte", "skipped").into(), DIM, Ic::Cross),
    }
}
