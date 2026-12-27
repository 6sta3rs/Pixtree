//! Test dysków, duplikaty i typy plików.
use crate::commands::*;
use px_core::{Id, ROOT};
use px_tools::{BenchProgress, DupProgress};
use std::collections::HashSet;
use std::sync::{atomic::Ordering::Relaxed, Arc};
use std::time::Instant;

impl App {
    pub(crate) fn bench_disks(&mut self, mut r: Vec<String>, q: bool) {
        if self.bench.is_some() || r.is_empty() {
            return;
        }
        if self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
            self.note(
                tr!("Trwa wykonywanie planu", "The plan is running"),
                tr!(
                    "Test zmierzyłby prędkość kopiowania, nie dysku.",
                    "The test would measure copying speed, not the drive."
                ),
                true,
            );
            return;
        }
        let f = r.remove(0);
        self.start_bench(f, q, r)
    }
    pub(crate) fn stop_bench(&mut self) {
        if let Some(b) = &self.bench {
            b.p.cancel.store(true, Relaxed)
        }
    }
    pub fn start_bench(&mut self, root: String, quick: bool, queue: Vec<String>) {
        let p = Arc::new(BenchProgress::default());
        self.bench = Some(BenchJob { root: root.clone(), quick, p: p.clone(), start: Instant::now(), queue });
        self.page = Page::Bench;
        let dir = bench_dir(&root, self.admin);
        self.bg(move || {
            let r = px_tools::bench(&dir, quick, &p);
            Msg::Bench(root, r)
        });
    }
    pub fn want_types(&mut self, d: u8) {
        if self.types.as_ref().is_some_and(|t| t.1 == d) || self.types_job.is_some() {
            return;
        }
        let Some(t) = self.trees.get(d as usize).cloned().flatten() else { return };
        let rev = self.rev;
        self.types_job = Some((rev, d));
        self.bg(move || Msg::Types(rev, px_tools::types(&t, ROOT), px_tools::largest(&t, ROOT, 500)));
    }
    pub(crate) fn scan_duplicates(&mut self) {
        let d = self.cur();
        let Some(t) = self.trees.get(d as usize).cloned().flatten() else { return };
        let p = Arc::new(DupProgress::default());
        (self.dupjob, self.dups) = (Some((d, p.clone())), None);
        self.dupsel.clear();
        self.bg(move || {
            let v = px_tools::duplicates(&t, ROOT, 1 << 20, &p);
            Msg::Dups(p, v)
        })
    }
    pub(crate) fn select_duplicates(&mut self) {
        if let Some((d, g)) = &self.dups {
            let s: HashSet<Id> = g
                .iter()
                .flat_map(|v| v.iter().skip(1))
                .copied()
                .filter(|&i| self.prot((*d, RKey::Real(i))).is_none())
                .collect();
            self.dupsel = if self.dupsel == s { HashSet::new() } else { s }
        }
    }
}
