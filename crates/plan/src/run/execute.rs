//! Wykonanie całego planu.
use super::{
    bad,
    delete::{bin, destroy},
    hook,
    list::measure,
    transfer::transfer,
    wait, Fail, Res,
};
use crate::{
    hist::{Book, BUSY},
    path::*,
    plan::{graph, vol_of},
    sys, Exec, Kind, Level, Op, Opts, Plan, Report, Status, Undo,
};
use px_core::{fmt_size, inside, tr, trf};
use std::collections::HashSet;
use std::fs;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

/// Najpierw kopia, potem sprawdzenie, dopiero potem usunięcie oryginału. Błąd jednej operacji nie przerywa reszty.
pub fn execute(plan: &Plan, o: Opts, p: &Exec) -> Report {
    let t0 = Instant::now();
    let (ops, n) = (&plan.ops, plan.ops.len());
    let mut rep = Report::default();
    let say = |t: String, e: bool| p.log.lock().unwrap().push((sys::clock(), t, e));
    let set = |i: usize, s: Status| p.status.lock().unwrap()[i] = s;
    *p.status.lock().unwrap() = vec![Status::Waiting; n];
    *p.current.lock().unwrap() = tr!("Sprawdzanie planu", "Checking the plan").into();
    let _busy = BUSY.read().unwrap_or_else(|e| e.into_inner()); // czeka na koniec cofania
    for c in [&p.total, &p.done, &p.files, &p.errors] {
        c.store(0, Relaxed)
    }
    let g = graph(ops);
    let mut broken: Vec<Option<String>> = vec![None; n];
    for i in &g.issues {
        if let (Level::Error, Some(k)) = (&i.level, i.op) {
            broken[k].get_or_insert(i.text.clone());
        }
    }
    let fail = |i: usize, m: String, rep: &mut Report| {
        p.errors.fetch_add(1, Relaxed);
        say(trf!("Błąd: {m}", "Error: {m}"), true);
        rep.failed.push((ops[i].src.clone(), m.clone()));
        set(i, Status::Failed(m));
    };
    let weight: Vec<(u64, u64)> = ops.iter().enumerate().map(|(i, o)| {
        if broken[i].is_some() || p.stop.load(Relaxed) { return (0, 0) }
        match o.kind {
            Kind::NewDir => (0, 0),
            Kind::Move | Kind::Rename if matches!((vol_of(&o.src), vol_of(&o.dst)), (Some(a), Some(b)) if a.id == b.id) => (0, 0),
            _ => measure(&o.src),
        }
    }).collect();
    p.total.store(weight.iter().map(|w| w.0).sum(), Relaxed);
    let (mut ok, mut went): (HashSet<usize>, Vec<(String, String)>) = Default::default();
    let mut books: Vec<Book> = (0..4).map(|_| Book::new(tr!("Ty", "You"))).collect(); // kopie i foldery, usunięte na stałe, Kosz, przeniesienia
    for (i, b) in broken.iter().enumerate() {
        if let Some(m) = b {
            fail(i, m.clone(), &mut rep)
        }
    }
    for &i in g.order.iter().filter(|&&i| broken[i].is_none()) {
        if p.pause.load(Relaxed) {
            *p.current.lock().unwrap() = tr!("Pauza", "Paused").into()
        }
        if wait(p).is_err() {
            break;
        }
        if let Some(&j) = g.hard[i].iter().find(|j| !ok.contains(j)) {
            fail(
                i,
                trf!(
                    "pominięto {}, bo nie udała się wcześniejsza operacja na {}",
                    "skipped {}, because an earlier operation on {} failed",
                    ops[i].src,
                    ops[j].src
                ),
                &mut rep,
            );
            continue;
        }
        set(i, Status::Running);
        // gdzie źródło jest teraz, po już wykonanych przeniesieniach
        let src = went
            .iter()
            .fold(ops[i].src.clone(), |s, (a, b)| if inside(&s, a) { format!("{b}{}", &s[a.len()..]) } else { s });
        let Op { kind, dst, .. } = &ops[i];
        *p.current.lock().unwrap() = src.clone();
        let base = p.done.load(Relaxed);
        if *kind != Kind::Delete && weight[i] != (0, 0) {
            for b in &mut books {
                if let Some(e) = b.ahead(weight[i]) {
                    say(e, true)
                }
            }
        }
        hook("operacja");
        let guard = |path: &str| {
            protected(path, &[])
                .map_or(Ok(()), |w| Err(Fail::Msg(trf!("miejsce chronione, {w}: {path}", "protected, {w}: {path}"))))
        };
        // (opis, bajty, pliki do doliczenia, zwolnione miejsce)
        let r: Res<(String, u64, u64, u64)> = (|| match kind {
            Kind::NewDir => {
                guard(&src)?;
                fs::create_dir_all(vp(&src)).map_err(|e| bad(e, &vp(&src)))?;
                books[0].add(&src, "+", 0, Undo::Nothing, 0);
                Ok((trf!("Utworzono folder {src}", "Created folder {src}"), 0, 0, 0))
            }
            Kind::Delete => {
                guard(&src)?;
                let (b, f) = if o.permanent { destroy(&src, p)? } else { bin(&src, p)? };
                if o.permanent {
                    books[1].add(&src, "", b, Undo::Impossible, b)
                } else {
                    books[2].add(&src, "", b, Undo::Restore(vec![src.clone()]), 0)
                }
                Ok((
                    format!(
                        "{} {src} ({})",
                        if o.permanent {
                            tr!("Usunięto na stałe:", "Deleted permanently:")
                        } else {
                            tr!("Do Kosza:", "To Recycle Bin:")
                        },
                        fmt_size(b)
                    ),
                    b,
                    f,
                    if o.permanent { b } else { 0 },
                ))
            }
            _ => {
                let keep = *kind == Kind::Copy;
                if !keep {
                    guard(&src)?
                }
                guard(dst)?;
                let m = transfer(&src, dst, o.hash, keep, p)?;
                let freed = if m.cross { m.bytes } else { 0 };
                if keep {
                    books[0].add(&src, dst, m.bytes, Undo::Nothing, 0)
                } else {
                    books[3].add(&src, dst, m.bytes, Undo::MoveBack(vec![(dst.clone(), src.clone())]), freed);
                    went.push((src.clone(), dst.clone()));
                }
                if let Some(t) = m.note {
                    say(t, true)
                }
                Ok((
                    format!(
                        "{}: {src} -> {dst}",
                        if keep { tr!("Skopiowano", "Copied") } else { tr!("Przeniesiono", "Moved") }
                    ),
                    m.bytes,
                    if m.cross || keep { 0 } else { m.files },
                    freed,
                ))
            }
        })();
        let mut real = weight[i].0;
        match r {
            Ok((t, b, f, freed)) => {
                rep.done += 1;
                rep.freed += freed;
                real = b;
                ok.insert(i);
                p.files.fetch_add(f, Relaxed);
                say(t, false);
                set(i, Status::Done);
            }
            Err(Fail::Msg(m)) => fail(i, m, &mut rep),
            Err(Fail::Stopped) => {
                say(
                    trf!("Zatrzymano: {src}. Oryginał jest nietknięty", "Stopped: {src}. The original is untouched"),
                    true,
                );
                set(i, Status::Skipped)
            }
        }
        // rozmiary mogły się zmienić od początku (np. usunięty wcześniej podfolder)
        p.total.fetch_add(real, Relaxed);
        p.total.fetch_sub(weight[i].0, Relaxed);
        p.done.store(base + real, Relaxed);
        for b in &mut books {
            if let Some(e) = b.tick() {
                say(e, true)
            }
        }
    }
    for b in &mut books {
        if let Some(e) = b.flush() {
            say(e, true)
        }
    }
    for s in p.status.lock().unwrap().iter_mut().filter(|s| **s == Status::Waiting) {
        *s = Status::Skipped
    }
    p.current.lock().unwrap().clear();
    rep.secs = t0.elapsed().as_secs_f32();
    rep
}
