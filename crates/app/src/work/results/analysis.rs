//! Wyniki: szukanie, typy plików, duplikaty, test dysku.
use crate::{model::*, state::*};
use px_core::{Id, ROOT};
use px_tools::{BenchResult, DupProgress, TypeRow};
use std::sync::{atomic::Ordering::Relaxed, Arc};

impl App {
    pub(crate) fn got_hits(&mut self, seq: u64, r: Result<Hits, String>) {
        if seq != self.qseq {
            return;
        }
        self.qdone = seq;
        match r {
            Ok(h) => {
                self.qerr = None;
                for d in self.shown() {
                    let up: Vec<Key> =
                        h.show.iter().filter(|u| u.0 == d).take(3000).map(|u| (d, RKey::Real(u.1))).collect();
                    let v = self.view(d);
                    if v.saved.is_none() {
                        v.saved = Some(v.open.clone())
                    }
                    v.open = up.into_iter().collect();
                    v.open.insert((d, RKey::Real(ROOT)));
                    v.scroll = 0.0;
                    // pasek działań ma dotyczyć tylko tego, co zaznaczono po wyszukaniu
                    v.sel.clear();
                }
                self.hits = Some(h);
                self.hit_at = 0;
            }
            Err(e) => {
                self.hits = None;
                self.qerr = Some(e)
            }
        }
        self.rev += 1;
    }
    pub(crate) fn got_types(&mut self, rev: u64, t: Vec<TypeRow>, l: Vec<Id>) {
        if let Some((r, d)) = self.types_job.take() {
            if r == rev {
                self.types = Some((rev, d, t, l))
            }
        }
    }
    pub(crate) fn got_dups(&mut self, p: Arc<DupProgress>, mut v: Vec<Vec<Id>>) {
        if let Some((d, _)) = self.dupjob.take_if(|j| Arc::ptr_eq(&j.1, &p)) {
            self.dupsel.clear();
            if let Some(t) = &self.trees[d as usize] {
                for g in &mut v {
                    g.retain(|&i| t.alive(i))
                }
            }
            v.retain(|g| g.len() > 1);
            self.dups = Some((d, v))
        }
    }
    pub(crate) fn got_bench(&mut self, root: String, r: Result<BenchResult, String>) {
        let job = self.bench.take();
        match r {
            Ok(b) => {
                let v = self.s.bench.entry(root).or_default();
                v.insert(0, b);
                v.truncate(8)
            }
            Err(e) => {
                if !job.as_ref().is_some_and(|j| j.p.cancel.load(Relaxed)) {
                    self.note(tr!("Test dysku się nie udał", "The drive test failed"), &e, true)
                }
            }
        }
        if let Some(mut j) = job {
            if !j.p.cancel.load(Relaxed) && !j.queue.is_empty() {
                let r = j.queue.remove(0);
                self.start_bench(r, j.quick, j.queue)
            }
        }
    }
}
