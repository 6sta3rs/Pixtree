//! Wykonanie całego planu: przygotowanie, tory i to, co robi jedna operacja.
use super::{
    bad,
    copy::drop_dirs,
    delete::{bin, destroy},
    hook,
    lanes::{say, Did, Work, LANES},
    load::weigh,
    transfer::transfer,
    Fail, Res,
};
use crate::{
    hist::BUSY,
    path::*,
    plan::{exists, follow, gone, graph},
    undo::binned,
    Exec, Kind, Level, Op, Opts, Plan, Report, Status, Step, Undo, Why,
};
use px_core::{fmt_size, tr, trf};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

/// Najpierw kopia, potem sprawdzenie, dopiero potem usunięcie oryginału. Błąd jednej operacji zatrzymuje tylko te, które od niej zależą.
pub fn execute(plan: &Plan, o: Opts, p: &Exec) -> Report {
    let t0 = Instant::now();
    let (ops, n) = (&plan.ops[..], plan.ops.len());
    *p.status.lock().unwrap() = vec![Status::Waiting; n];
    *p.current.lock().unwrap() = tr!("Sprawdzanie planu", "Checking the plan").into();
    let _busy = BUSY.read().unwrap_or_else(|e| e.into_inner()); // czeka na koniec cofania
    for c in [&p.total, &p.done, &p.files, &p.errors, &p.checked] {
        c.store(0, Relaxed)
    }
    p.went.lock().unwrap().clear();
    let g = graph(ops);
    let mut broken: Vec<Option<(Why, String)>> = vec![None; n];
    let early = p.hold.lock().unwrap().clone();
    let found =
        g.issues.iter().filter(|i| i.level == Level::Error).filter_map(|i| Some((i.op?, i.why, i.text.clone())));
    for (i, w, m) in early.into_iter().chain(found).filter(|x| x.0 < n) {
        broken[i].get_or_insert((w, m));
    }
    let old: HashSet<usize> = g.swaps.iter().map(|s| s.0).collect();
    let mut kinds = HashMap::new();
    let load: Vec<_> = (0..n)
        .map(|i| {
            if broken[i].is_some() || p.stop.load(Relaxed) {
                return Default::default();
            }
            weigh(&ops[i], g.class[i], o.permanent && !old.contains(&i), &mut kinds)
        })
        .collect();
    p.total.store(load.iter().map(|l| l.size.0).sum(), Relaxed);
    *p.jobs.lock().unwrap() = load.iter().zip(ops).map(|(l, o)| l.job(o)).collect();
    p.current.lock().unwrap().clear();
    let w = Work::new(ops, o, p, g, load);
    for (i, (why, m)) in broken.into_iter().enumerate().filter_map(|(i, b)| Some((i, b?))) {
        w.refuse(i, why, m)
    }
    std::thread::scope(|s| {
        for _ in 1..LANES.load(Relaxed).min(n) {
            s.spawn(|| w.lane());
        }
        w.lane()
    });
    drop_dirs(p);
    let mut r = w.lock();
    w.save(&mut r, true);
    let mut rep = std::mem::take(&mut r.rep);
    rep.id = r.books[2].id();
    for s in p.status.lock().unwrap().iter_mut().filter(|s| matches!(s, Status::Waiting | Status::Running)) {
        *s = Status::Skipped
    }
    rep.secs = t0.elapsed().as_secs_f32();
    rep
}
impl Work<'_> {
    /// Jedna operacja na liczniku swojego toru.
    pub(super) fn one(&self, i: usize, q: &Exec) -> Res<Did> {
        let Op { kind, dst, .. } = &self.ops[i];
        // gdzie źródło jest teraz, po już wykonanych przeniesieniach; nowy folder powstaje tam, gdzie zapisano
        let src = if *kind == Kind::NewDir {
            self.ops[i].src.clone()
        } else {
            follow(&self.ops[i].src, false, self.p.went.lock().unwrap().iter())
        };
        *q.current.lock().unwrap() = src.clone();
        if *kind != Kind::Delete && self.load[i].size != (0, 0) {
            for b in &mut self.lock().books {
                if let Some(e) = b.ahead(self.load[i].size) {
                    say(self.p, e, true)
                }
            }
        }
        hook("operacja");
        // odłączony dysk to nie to samo co brak pliku
        if let Some(d) = [&src, dst].iter().find(|d| d.get(..3).is_some_and(|r| !exists(r))) {
            let m = trf!("dysk {} nie odpowiada", "drive {} does not respond", &d[..2]);
            return Err(Fail::Msg(Why::Drive, m));
        }
        let guard = |path: &str| {
            protected(path, &[]).map_or(Ok(()), |w| {
                Err(Fail::Msg(Why::Protected, trf!("miejsce chronione, {w}: {path}", "protected, {w}: {path}")))
            })
        };
        let done = |t: String| Ok((t, 0, 0, 0));
        match kind {
            Kind::NewDir => {
                guard(&src)?;
                fs::create_dir_all(vp(&src)).map_err(|e| bad(e, &vp(&src)))?;
                self.lock().books[0].add(&src, "+", 0, Undo::Nothing, 0);
                done(trf!("Utworzono folder {src}", "Created folder {src}"))
            }
            Kind::Delete if gone(&src) => done(trf!("Już nie ma, nie trzeba usuwać: {src}", "Already gone: {src}")),
            Kind::Delete => {
                guard(&src)?;
                // stare, które ustępuje miejsca nowemu, zawsze do Kosza: zamiana ma dać się cofnąć
                let forever = self.o.permanent && !self.g.swaps.iter().any(|s| s.0 == i);
                let (b, f) = if forever {
                    let r = destroy(&src, q)?;
                    self.lock().books[1].add(&src, "", r.0, Undo::Impossible, r.0);
                    r
                } else {
                    let (r, step) = binned(&src, || bin(&src, q))?;
                    self.lock().books[2].add(&src, "", r.0, Undo::Steps(vec![step]), 0);
                    r
                };
                let t = if forever {
                    tr!("Usunięto na stałe:", "Deleted permanently:")
                } else {
                    tr!("Do Kosza:", "To Recycle Bin:")
                };
                Ok((format!("{t} {src} ({})", fmt_size(b)), b, f, if forever { b } else { 0 }))
            }
            // źródło i cel to to samo
            _ if self.g.issues.iter().any(|x| x.why == Why::Done && x.op == Some(i)) => {
                done(trf!("Zostaje na miejscu: {src}", "Stays in place: {src}"))
            }
            _ => {
                let keep = *kind == Kind::Copy;
                if !keep {
                    guard(&src)?
                }
                guard(dst)?;
                let m = transfer(&src, dst, self.o.hash, keep, q, &mut |m| {
                    let mut r = self.lock();
                    if keep {
                        return r.books[0].add(&src, dst, m.bytes, Undo::Nothing, 0);
                    }
                    let (step, freed) = (Step::Back(dst.clone(), src.clone()), if m.cross { m.bytes } else { 0 });
                    r.books[2].add(&src, dst, m.bytes, Undo::Steps(vec![step]), freed);
                    self.p.went.lock().unwrap().push((i, src.clone(), dst.clone()));
                    // usuwanie oryginału może trwać, a droga powrotna ma przetrwać awarię
                    if let Some(e) = m.cross.then(|| r.books[2].ahead(self.load[i].size)).flatten() {
                        say(self.p, e, true)
                    }
                })?;
                if let Some(t) = m.note {
                    say(self.p, t, true)
                }
                let t = if keep { tr!("Skopiowano", "Copied") } else { tr!("Przeniesiono", "Moved") };
                let files = if m.cross || keep { 0 } else { m.files };
                Ok((format!("{t}: {src} -> {dst}"), m.bytes, files, if m.cross { m.bytes } else { 0 }))
            }
        }
    }
}
