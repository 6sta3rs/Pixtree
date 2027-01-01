//! Raz na klatkę: odebrać wyniki, przeliczyć nakładkę planu, pilnować zapisu.
use crate::map::MapState;
use crate::system::update;
use crate::{model::*, state::*, work::*};
use px_core::Tree;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

impl App {
    pub fn tick(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            self.on_msg(m)
        }
        if self.dirty {
            self.rebuild()
        }
        self.archive_tick();
        self.start_waiting();
        // wyjście ze Struktury: klawisze mają znów dotyczyć widocznego panelu
        if self.page != Page::Struct && self.focus >= ST_L {
            self.focus = self.shown().first().copied().unwrap_or(0)
        }
        // po każdej skończonej operacji plan na dysku zawiera już tylko resztę
        if let Some(e) = self.exec.as_mut().filter(|e| e.report.is_none()) {
            e.eta.tick(e.start.elapsed().as_secs_f64(), &e.p, e.o.hash);
            let st = e.p.status.lock().unwrap().clone();
            let n = st.iter().filter(|s| **s == px_plan::Status::Done).count();
            if n != e.saved && st.len() == e.plan.ops.len() {
                e.saved = n;
                let _ = e.plan.left(&st, &e.p.went.lock().unwrap()).save(&plan_file());
            }
        }
        if self.query != self.qold {
            self.qold = self.query.clone();
            self.qwhen = Some(Instant::now());
        }
        if let Some(t) = self.qwhen {
            if t.elapsed().as_millis() > 180 {
                self.qwhen = None;
                self.run_search()
            } else {
                self.ctx.request_repaint_after(std::time::Duration::from_millis(60))
            }
        }
        if self.polled.elapsed().as_millis() > 1000 {
            self.polled = Instant::now();
            let old = std::mem::replace(&mut self.props, px_agent::proposals());
            self.notes = px_agent::notes(); // ponytail: plik czytany co sekundę; mały, więc tanio
            if self.outside().any(|x| !old.iter().any(|y| y.id == x.id)) {
                self.agents_open = true
            }
            for x in &self.props {
                self.picks.entry(x.id.clone()).or_insert_with(|| (0..x.items.len()).collect());
            }
            if self.agents_open {
                self.alog = px_agent::log_tail(6)
            }
            let j = serde_json::to_string(&self.s).unwrap_or_default();
            if j != self.saved_json {
                self.saved_json = j;
                self.s.save();
                px_plan::set_protected(self.s.protect.clone())
            }
        }
        if self.drives_at.elapsed().as_secs() > 10
            && self.exec.as_ref().is_none_or(|e| e.report.is_some())
            && self.bench.is_none()
        {
            self.refresh_drives()
        }
        if self.toast.as_ref().is_some_and(|t| t.until < Instant::now()) {
            self.toast = None
        }
        let busy = matches!(self.upd, update::State::Installing(..))
            || self.boot.is_some()
            || self.deleting
            || self.archiving()
            || self.disks.iter().any(|d| d.job.is_some())
            || self.bench.is_some()
            || self.dupjob.is_some()
            || self.waiting.is_some()
            || self.exec.as_ref().is_some_and(|e| e.report.is_none());
        self.ctx.request_repaint_after(std::time::Duration::from_millis(if busy { 120 } else { 1000 }));
    }
    pub(crate) fn rebuild(&mut self) {
        self.dirty = false;
        self.rev += 1;
        self.trev = self.rev;
        self.ov = Overlay::build(&self.plan, &self.roots(), &self.trees);
        if self.plan_reveal && (self.plan.ops.is_empty() || self.show_plan()) {
            self.plan_reveal = false
        }
        // sprawdzanie zagląda na dysk, więc nie może blokować okna
        self.issues.clear();
        self.cards.clear();
        self.forget_sizes();
        self.checking = !self.plan.ops.is_empty();
        if self.checking {
            let (plan, trees, rev) = (self.plan.clone(), self.trees.clone(), self.trev);
            self.bg(move || {
                let t: Vec<&Tree> = trees.iter().flatten().map(|t| &**t).collect();
                let v = plan.validate(&t);
                let ties = px_plan::Ties::new(&plan.ops);
                let cards = crate::planning::problems::review(&plan.ops, &v, &ties);
                Msg::Issues(rev, v, cards, ties)
            });
        }
        let cx = Cx { trees: &self.trees, ov: &self.ov, plan: &self.plan };
        for v in self.views.values_mut() {
            let ok = |k: &Key| cx.trees.get(k.0 as usize).is_some_and(|t| t.is_some()) && cx.exists(*k);
            v.sel.retain(|k| ok(k));
            if v.active.is_some_and(|k| !ok(&k)) {
                v.active = None
            }
            if v.anchor.is_some_and(|k| !ok(&k)) {
                v.anchor = None
            }
        }
        if self.hover.is_some_and(|k| !cx.trees.get(k.0 as usize).is_some_and(|t| t.is_some()) || !cx.exists(k)) {
            self.hover = None
        }
        if let Some(h) = &mut self.hits {
            let t = &self.trees;
            h.list.retain(|(d, i)| t[*d as usize].as_ref().is_some_and(|t| !t.get(*i).is_gone()));
        }
    }
    /// Drzewo dysku zostaje podmienione: wszystko, co pamięta numery jego węzłów, przestaje obowiązywać.
    pub(crate) fn swapped(&mut self, d: u8) {
        self.epoch += 1;
        self.qseq += 1;
        self.disks[d as usize].map = MapState::default();
        if self.dupjob.as_ref().is_some_and(|j| j.0 == d) {
            if let Some(j) = self.dupjob.take() {
                j.1.cancel.store(true, Relaxed)
            }
        }
        if self.dups.as_ref().is_some_and(|g| g.0 == d) {
            self.dups = None;
            self.dupsel.clear()
        }
        (self.types, self.types_job, self.hits, self.drag, self.edit, self.hover, self.menu) =
            (None, None, None, None, None, None, None);
        self.held.clear();
        self.cache = Default::default();
        for u in &mut self.undo {
            if let Und::History(_, v) = u {
                v.retain(|x| x.0 != d)
            }
        }
        if !self.query.is_empty() {
            self.qwhen = Some(Instant::now())
        }
        self.dirty = true;
    }
}
